//! What every command needs: the active tracker, its local copy, the waiting notes and who is asking.

use super::{Exit, show};
use crate::{
    project::{self, Entry, Project},
    rules::{self, Context, Decision, Issue, Note, RunRef, Time, Tracker, View, Waiting, state},
    storage::{self, Backend, Error},
    tracker::{Attempt, AttemptKey, Copy, Failure, Held, Pending, Repository, Request, Shared, Shown, attempted, execute},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

/// Changes that follow each other within this time could have been one.
const STREAK: Duration = Duration::from_secs(60);
const LIMIT: Duration = Duration::from_secs(60);

/// A qualified or bare positive issue number, including in an interrupted handover.
pub(super) fn issue_number<'a>(text: &'a str, default_key: &'a str) -> Option<(&'a str, u64)> {
    let text = text.trim();
    let (key, digits) = text.rsplit_once('-').unwrap_or((default_key, text));
    digits.parse().ok().filter(|n| *n > 0).map(|n| (key, n))
}

/// Evidence carried with an error until the CLI has delivered it. Opening the file only on this path keeps ordinary commands cheap.
#[derive(Debug)]
pub(super) enum Notice {
    Seen { folder: PathBuf, reader: String, fields: Vec<(u64, Shown)> },
    Retire(Box<Attempt>),
}

impl Notice {
    pub fn deliver(self, print: impl FnOnce() -> Option<bool>) -> Result<bool, Exit> {
        match self {
            Self::Seen { folder, reader, fields } => Ok(Pending::open(&folder)?.deliver(&reader, &fields, print)?),
            Self::Retire(attempt) => {
                let delivered = print() == Some(true);
                if delivered {
                    attempt.done();
                }
                Ok(delivered)
            }
        }
    }
}

/// Where an issue holds the words that this command said itself, which are no news to its claim. Another session of the same member can say
/// the same words, even in this second (CL-35).
fn own_words(copy: &dyn View, context: &Context, run: &RunRef, text: &str, issue: &Issue, repeated: bool) -> storage::Result<Option<usize>> {
    let text = text.trim();
    if repeated {
        // A repetition after a lost reply.
        let started = issue.runs.iter().find(|r| r.id == run.id && issue.number == run.issue).map(|r| r.started);
        return Ok(started.and_then(|started| issue.comments.iter().rposition(|c| c.at >= started && c.by == context.by() && c.text == text)));
    }
    let said = issue.comments.last().is_some_and(|last| last.text == text && last.by == context.by());
    let before = if said { copy.record(&format!("issues/{}", issue.number))? } else { None };
    let grown = before.is_some_and(|before| before["comments"].as_array().map_or(0, Vec::len) < issue.comments.len());
    Ok(grown.then(|| issue.comments.len() - 1))
}

/// What a reply told a claim, to be noted once it has arrived.
struct News {
    held: Held,
    /// How many comments of each issue it then knows.
    comments: BTreeMap<u64, usize>,
    /// Parts that are no longer in the batch. Their feedback has arrived, and what others say there later is not for this claim.
    left: Vec<u64>,
}

/// The confirmed result identifies both the detached parts and the exact positions of outgoing comments.
pub(super) struct Concluded {
    pub issues: Vec<Issue>,
    pub(super) outgoing: BTreeMap<u64, usize>,
}

impl Concluded {
    /// The summary of a handover is no news to the run that wrote it, also when the command is repeated.
    pub(super) fn know_handovers(&mut self, run: &RunRef, summary: &str) {
        for issue in &self.issues {
            if let Some(index) = issue.handover_index(run, summary) {
                self.outgoing.insert(issue.number, index);
            }
        }
    }
}

pub struct Session {
    pub project: Project,
    pub name: String,
    pub entry: Entry,
    pub backend: Arc<dyn Backend>,
    pub copy: Copy,
    pub pending: Pending,
    pub context: Context,
    /// Claims, waiting notes and interrupted commands, perhaps those of another repository with the same tracker.
    pub folder: PathBuf,
    /// What belongs to this repository alone.
    pub own: PathBuf,
    shared: Shared,
    /// The last refresh did not reach the tracker and has left the copy as it was.
    pub is_cut_off: bool,
}

impl Session {
    pub fn open() -> Result<Self, Exit> {
        let project = here()?;
        if project.trackers.is_empty() {
            return Err(super::nearby::no_tracker(&project).into());
        }
        let name = project.active()?.to_owned();
        Self::of(project, &name)
    }

    pub fn of(project: Project, name: &str) -> Result<Self, Exit> {
        let entry = project.trackers.get(name).cloned().ok_or_else(|| format!("there is no tracker \"{name}\". Available: {}", project.names()))?;
        let backend = Arc::from(project.open(name, &entry.settings)?);
        let (own, context) = (project.local_folder(&entry.key), context(&project)?);
        let shared = Shared::of(&own, (&project.clone_folder(), &project.root), &entry.settings, &project::data_folder())?;
        let pending = Pending::open(&shared.folder)?;
        // Missing figures must not stop any work.
        let context = Context { used: pending.used().unwrap_or_default(), ..context };
        let copy = Copy::open(&project.copy_folder(&entry))?;
        if shared.moved {
            copy.outdate()?;
        }
        let mut s = Self { copy, pending, name: name.into(), project, entry, backend, context, folder: shared.folder.clone(), own, shared, is_cut_off: false };
        if let Some(copied) = s.shared.unchecked() {
            s.sort_out(&copied)?;
        }
        Ok(s)
    }

    /// After a change of the address: a tracker that has moved knows the claims that were copied along, and another one does not.
    fn sort_out(&mut self, copied: &[(String, i64)]) -> Result<(), Exit> {
        // Out of reach, the next command tries it again.
        if self.copy.sync(&*self.backend).is_err() {
            return Ok(());
        }
        for held in self.pending.held()? {
            // One that was made here since is newer than any copy.
            let Some((_, newest)) = copied.iter().rfind(|(run, _)| *run == held.run) else { continue };
            if !self.known(held.issue)?.is_some_and(|issue| issue.runs.iter().any(|run| run.id == held.run)) {
                self.pending.leave_out(&held.run, *newest)?;
            }
        }
        self.shared.checked();
        Ok(())
    }

    /// Why a claim of another repository does not count here yet, as a further sentence.
    pub fn alone(&self) -> String {
        self.shared.waits.as_ref().map(|why| format!(". {why}")).unwrap_or_default()
    }

    /// For a session that stays open and only reads in between: no other command waits for it.
    pub fn release(&mut self) {
        self.shared.release();
    }

    /// Whether claims and waiting notes lie elsewhere by now.
    pub fn is_outdated(&self) -> bool {
        self.shared.is_outdated()
    }

    /// The other repositories of this computer whose sessions share their claims with this one.
    pub fn repositories(&self) -> Vec<Repository> {
        Shared::repositories(&self.own)
    }

    pub fn issue_name(&self, number: u64) -> String {
        format!("{}-{number}", self.entry.key)
    }

    /// Reads `17`, `pay-17` or `PAY-17`.
    pub fn number(&self, text: &str) -> Result<u64, Exit> {
        let text = text.trim();
        let (key, number) = issue_number(text, &self.entry.key)
            .ok_or_else(|| Exit::usage(format!("\"{text}\" is not an issue number like {}{}", self.issue_name(17), self.titled(text))))?;
        if key.eq_ignore_ascii_case(&self.entry.key) {
            return Ok(number);
        }
        match self.project.trackers.iter().find(|(_, e)| e.key.eq_ignore_ascii_case(key)) {
            Some((other, _)) => Err(format!("{text} is in \"{other}\", active is \"{}\"", self.name).into()),
            None => Err(format!("{text} is not in this tracker. Its numbers look like {}", self.issue_name(number)).into()),
        }
    }

    /// The issues somebody may have meant by a title. Only named and never chosen, because a wrong guess would change another issue.
    fn titled(&self, text: &str) -> String {
        const MOST: usize = 5;
        let text = text.to_lowercase();
        if text.chars().count() < 3 {
            return String::new();
        }
        // Damage elsewhere only costs the suggestion.
        let mut found: Vec<_> = self.copy_all().unwrap_or_default().into_iter().filter(|issue| issue.title.to_lowercase().contains(&text)).collect();
        found.sort_by_key(|issue| (!issue.is_open(), issue.number));
        if found.is_empty() {
            return String::new();
        }
        let names: Vec<_> =
            found.iter().take(MOST).map(|i| format!("{} {}", self.issue_name(i.number), i.title.chars().take(60).collect::<String>())).collect();
        let more = if found.len() > MOST { format!(" and {} more, see trk ls \"{text}\"", found.len() - MOST) } else { String::new() };
        format!(". Titles with it: {}{more}", names.join("; "))
    }

    pub fn numbers(&self, texts: &[String]) -> Result<Vec<u64>, Exit> {
        texts.iter().map(|t| self.number(t)).collect()
    }

    /// The instant a period begins that was typed as a length or a day.
    pub fn since(&self, text: &str) -> Result<rules::Time, Exit> {
        super::edit::typed_day(text).map_or_else(|| self.context.now.since(text).map_err(Exit::usage), Ok)
    }

    /// Syncs if the copy is older than `age`. If that fails and there is a copy, it returns a line that says how old the data is.
    pub fn refresh(&mut self, age: Duration) -> Result<String, Exit> {
        // A move closes the old place first. A copy that has seen this says nothing about the new one, however recent it is.
        let age = if self.tracker().is_ok_and(|tracker| tracker.moved_to.is_some()) { Duration::ZERO } else { age };
        let age = if self.copy.age()?.is_some_and(|old| self.shared.is_overtaken(old)) { Duration::ZERO } else { age };
        self.is_cut_off = false;
        match self.copy.refresh(&*self.backend, age) {
            Ok(()) => Ok(self.remark()),
            Err(Error::Unreachable(reason)) if self.copy.revision()?.is_some() => {
                self.is_cut_off = true;
                Ok(format!("(data is {} old, tracker not reachable: {reason})\n", self.age()?))
            }
            Err(error) => Err(error.into()),
        }
    }

    /// How old the local copy is.
    pub fn age(&self) -> Result<String, Exit> {
        Ok(self.copy.age()?.map_or("an unknown time".into(), |a| match a.as_secs() {
            seconds if seconds < 120 => format!("{seconds} seconds"),
            seconds if seconds < 7_200 => format!("{} minutes", seconds / 60),
            seconds => format!("{} hours", seconds / 3_600),
        }))
    }

    pub(super) fn copy_seconds(&self) -> Result<Option<u64>, Exit> {
        Ok(self.copy.age()?.map(|age| age.as_secs()))
    }

    /// What the copy says without asking anybody, however old it is.
    pub fn offline(&self) -> Result<String, Exit> {
        if self.copy.revision()?.is_none() {
            return Err("this clone has no copy of the tracker yet. Run it once without --offline".into());
        }
        Ok(format!("(data is {} old)\n", self.age()?))
    }

    /// What this session has claimed and what became of it, with the parts of its batches (CT-01). An issue that went back to the others is
    /// not its own any more.
    pub(super) fn session_issues(&self, tracker: &Tracker) -> Result<std::collections::BTreeSet<u64>, Exit> {
        let session = project::session().ok_or_else(|| Exit::usage("--session needs the ID of an agent session, for example in TRK_SESSION"))?;
        // A claim that ended elsewhere stays in the list of this clone until the next one, so the issue decides.
        let held: Vec<_> = self.pending.held()?.into_iter().filter(|held| held.session.as_ref() == Some(&session)).map(|held| held.run).collect();
        let worked = self.pending.worked(&session)?;
        if held.is_empty() && worked.is_empty() {
            return Ok(std::collections::BTreeSet::new());
        }
        let issues = self.copy_all()?;
        let working = |i: &Issue| i.runs.last().is_some_and(|run| run.ended.is_none() && held.contains(&run.id));
        let over = |i: &Issue| worked.contains(&i.number) && matches!(rules::stage(tracker, i), "finished" | "asked");
        let mut own: std::collections::BTreeSet<u64> = issues.iter().filter(|i| working(i) || over(i)).map(|i| i.number).collect();
        let batches: Vec<u64> = issues.iter().filter(|i| i.batch && own.contains(&i.number)).map(|i| i.number).collect();
        own.extend(issues.iter().filter(|i| i.parent.is_some_and(|parent| batches.contains(&parent))).map(|i| i.number));
        Ok(own)
    }

    /// One read transaction pins both the tracker settings and every requested issue.
    pub fn snapshot<T>(&self, read: impl FnOnce(Tracker) -> Result<T, Exit>) -> Result<T, Exit> {
        self.copy.snapshot(|_| Ok(self.tracker().and_then(read)))?
    }

    /// Missing IDs may have been created since the previous read, including on an otherwise warm copy.
    pub fn refresh_for(&mut self, numbers: &[u64], fresh: bool) -> Result<String, Exit> {
        for number in numbers {
            if !self.copy.contains(&format!("issues/{number}"))? {
                // Without the tracker, nobody knows whether the issue exists.
                self.copy.sync(&*self.backend)?;
                return Ok(self.remark());
            }
        }
        self.refresh(if fresh { Duration::ZERO } else { super::issues::READ })
    }

    /// For checks of a change that is not stored yet: it would be refused on an older state, whatever the rules say.
    pub fn refresh_to_change(&mut self) -> Result<(), Exit> {
        self.copy.sync(&*self.backend)?;
        self.backend.remark().map_or(Ok(()), |why| Err(why.into()))
    }

    fn remark(&self) -> String {
        self.backend.remark().map_or_else(String::new, |why| format!("({why})\n"))
    }

    /// What this repository takes from the tracker, unless the command says otherwise.
    pub fn queue(&self, no_queue: bool) -> Result<Option<rules::Queue>, Exit> {
        if no_queue { Ok(None) } else { super::views::queue(&self.project, &self.entry) }
    }

    /// The tracker's settings as known here.
    pub fn tracker(&self) -> Result<Tracker, Exit> {
        let record = self.copy.record("tracker")?.ok_or("there is no tracker yet. Create one with trk init")?;
        let tracker = rules::settings(record)?;
        match wrong_key(&self.entry.key, &json!(tracker.key)) {
            Some(reason) => Err(reason.into()),
            None => Ok(tracker),
        }
    }

    /// One policy lookup per collection, and only if a record could carry a question journal.
    pub(super) fn decoder(&self) -> impl FnMut(Value) -> Result<Issue, Exit> + '_ {
        let mut enabled = None;
        move |record| {
            let name = record["number"].as_u64().map_or("an issue".into(), |number| self.issue_name(number));
            let mut issue: Issue = serde_json::from_value(record).map_err(|_| rules::damaged(&name))?;
            issue.read_questions::<Exit>(|| {
                if let Some(active) = enabled {
                    return Ok(active);
                }
                let active = self.tracker()?.has_questions();
                enabled = Some(active);
                Ok(active)
            })?;
            Ok(issue)
        }
    }

    pub fn known(&self, number: u64) -> Result<Option<Issue>, Exit> {
        let issue = self.copy.record(&format!("issues/{number}"))?.map(self.decoder()).transpose()?;
        match issue {
            Some(issue) if issue.number != number => Err(rules::damaged(&self.issue_name(number)).into()),
            issue => Ok(issue),
        }
    }

    /// What a session has claimed from this clone and, as far as is known here, still holds. An ended claim stays noted for a repeated command.
    pub fn holds(&self, session: Option<&str>) -> Result<Vec<Held>, Exit> {
        let mut live = Vec::new();
        for held in self.pending.held()?.into_iter().filter(|held| held.session.as_deref() == session) {
            if self.known(held.issue)?.is_some_and(|issue| issue.run().is_some_and(|run| run.id == held.run)) {
                live.push(held);
            }
        }
        Ok(live)
    }

    /// An issue as known here. Syncs once if it is not known.
    pub fn issue(&mut self, number: u64) -> Result<Issue, Exit> {
        if let Some(issue) = self.known(number)? {
            return Ok(issue);
        }
        self.copy.sync(&*self.backend)?;
        self.known(number)?.ok_or_else(|| rules::missing(&self.issue_name(number)).into())
    }

    pub fn children(&self, parent: u64) -> Result<Vec<Issue>, Exit> {
        let mut children: Vec<Issue> = self.copy.children(parent)?.into_iter().map(self.decoder()).collect::<Result<_, _>>()?;
        children.sort_by_key(|issue| rules::placed(issue, rules::Within::Parent));
        Ok(children)
    }

    /// Runs a command until its change is stored or refused. Notes that wait here are shared along with it.
    pub fn confirm<T>(
        &mut self,
        id: &str,
        rules: impl FnMut(&dyn View, &Context) -> storage::Result<Decision<T>>,
        describe: impl Fn(&T) -> String,
    ) -> Result<T, Failure> {
        self.submit(Request::New(id), &[], rules, describe).map(|result| result.expect("no earlier process"))
    }

    /// Plan validation and replay never publish unrelated pending notes (BC-02).
    pub fn publish_plan(&mut self, rules: impl FnMut(&Copy, &Context) -> storage::Result<Decision<rules::Created>>) -> Result<rules::Created, Failure> {
        let result = self
            .execute_request(Request::New(&uuid::Uuid::new_v4().to_string()), rules, |result| format!("{} issues created", result.issues.len()))
            .map(|r| r.expect("a new submission"))?;
        if !result.replayed {
            let _ = self.share();
        }
        Ok(result)
    }

    fn submit<T>(
        &mut self,
        request: Request<'_>,
        included: &[(RunRef, Vec<Waiting>)],
        mut rules: impl FnMut(&dyn View, &Context) -> storage::Result<Decision<T>>,
        describe: impl Fn(&T) -> String,
    ) -> Result<Option<T>, Failure> {
        // Everything else that waits in this clone travels in the same publication, because each one costs a push (BU-51).
        let mut others = self.pending.snapshot(|| self.queued()).ok().and_then(Result::ok).unwrap_or_default();
        others.retain(|(run, _)| included.iter().all(|(own, _)| own.id != run.id));
        // A stale proposal can become a no-op on retry. Only a stored change carried its notes (IS-15).
        let mut sent = false;
        let mut along = false;
        let result = self.execute_request(
            request,
            |copy, context| {
                (sent, along) = (false, false);
                // The notes come first: the change may end the run they belong to. Whatever keeps them from being stored, such as damage in
                // an issue that this command does not touch, must not stop it. They stay here then.
                let notes = match rules::progress::share_all(copy, context, &others, &BTreeSet::new()) {
                    Ok(Decision::Change(notes, _)) => notes,
                    _ => Vec::new(),
                };
                let decision = rules(&rules::Overlay { view: copy, changes: &notes }, context)?;
                let (mut changes, result) = match decision {
                    Decision::Change(changes, result) => {
                        sent = true;
                        (changes, result)
                    }
                    // Perhaps only a waiting note fulfils the command. Then its success depends on this note being stored.
                    Decision::Nothing(result) if !notes.is_empty() => (Vec::new(), result),
                    _ => return Ok(decision),
                };
                along = !notes.is_empty();
                let carried: Vec<_> = notes.into_iter().filter(|note| changes.iter().all(|c| c.path != note.path)).collect();
                changes.extend(carried);
                Ok(Decision::Change(changes, result))
            },
            describe,
        );
        if sent && matches!(result, Ok(Some(_))) {
            self.pending.acknowledge(included).map_err(|e| Failure::Unknown(e.to_string()))?;
        }
        if along && matches!(result, Ok(Some(_))) {
            // They are stored, and their receipts keep a repetition from storing them again.
            let _ = self.pending.acknowledge(&others);
        }
        if matches!(result, Ok(Some(_)) | Err(Failure::Refused(_))) {
            // The command's own result stands. Whatever cannot be shared now stays here for the next command.
            let _ = self.share();
        }
        result
    }

    fn execute_request<T>(
        &mut self,
        request: Request<'_>,
        mut rules: impl FnMut(&Copy, &Context) -> storage::Result<Decision<T>>,
        describe: impl Fn(&T) -> String,
    ) -> Result<Option<T>, Failure> {
        let (context, key) = (&self.context, &self.entry.key);
        let checked = |copy: &Copy, context: &Context| match copy.record("tracker")?.and_then(|t| wrong_key(key, &t["key"])) {
            Some(reason) => Ok(Decision::Refuse(reason.into())),
            None => rules(copy, context),
        };
        let result = execute(&*self.backend, &mut self.copy, request, LIMIT, crate::tracker::at_revision(context, Time::now, checked), describe);
        if !matches!(result, Err(Failure::Refused(_))) {
            self.shared.changed();
        }
        result
    }

    /// Tells an agent once that it works issue by issue. Each such change is a call and a push, and in our own tracker 259 of 438 pushes
    /// followed the one before within five seconds (2026-12-29). On standard error, so that no script reads it as a part of the reply.
    pub(super) fn advise(&self, command: &str, issues: usize, advice: &str) {
        // Without a session nobody can tell whether two changes belong together.
        let Some(session) = project::session().filter(|_| self.context.agent.is_some()) else { return };
        let file = self.folder.join("streak");
        let recent = file.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age < STREAK));
        let mark = format!("{session} {command} ");
        let known = std::fs::read_to_string(&file).ok().filter(|_| recent && issues == 1);
        let count = 1 + known.and_then(|text| text.strip_prefix(&mark)?.parse::<u32>().ok()).unwrap_or_default();
        // Losing the count costs a hint, nothing else.
        let _ = std::fs::write(&file, format!("{mark}{}", if issues == 1 { count } else { 0 }));
        if issues == 1 && count == 3 {
            eprintln!("{advice}");
        }
    }

    /// For a rule that takes its records from elsewhere and not from the given view. Notes sent along would be overwritten by it, so they
    /// follow in a publication of their own.
    pub fn exactly<T>(&mut self, rules: impl FnMut(&Copy, &Context) -> storage::Result<Decision<T>>, describe: impl Fn(&T) -> String) -> Result<T, Failure> {
        let id = uuid::Uuid::new_v4().to_string();
        let result = self.execute_request(Request::New(&id), rules, describe)?.expect("a new request");
        let _ = self.share();
        Ok(result)
    }

    /// Like `confirm`, for changes that the rules recognize when they are repeated.
    pub fn change<T>(&mut self, rules: impl FnMut(&dyn View, &Context) -> storage::Result<Decision<T>>, describe: impl Fn(&T) -> String) -> Result<T, Failure> {
        self.confirm(&uuid::Uuid::new_v4().to_string(), rules, describe)
    }

    /// The rule includes this exact queue in the handover, so a successful write already confirms it.
    pub(super) fn conclude(
        &mut self,
        run: &RunRef,
        waiting: &[Waiting],
        text: &str,
        mut decide: impl FnMut(&dyn View, &Context) -> storage::Result<Decision<Vec<Issue>>>,
        describe: impl Fn() -> String,
    ) -> Result<Concluded, Failure> {
        let id = uuid::Uuid::new_v4().to_string();
        let mut outgoing = BTreeMap::new();
        let capture = |copy: &dyn View, context: &Context| {
            let result = decide(copy, context)?;
            outgoing.clear();
            if let Decision::Change(_, issues) | Decision::Nothing(issues) = &result {
                let repeated = matches!(result, Decision::Nothing(_));
                for issue in issues {
                    outgoing.extend(own_words(copy, context, run, text, issue, repeated)?.map(|index| (issue.number, index)));
                }
            }
            Ok(result)
        };
        let issues = self.submit(Request::New(&id), &[(run.clone(), waiting.to_vec())], capture, |_| describe())?.expect("new request");
        Ok(Concluded { issues, outgoing })
    }

    /// Like `confirm`, for changes that would undo what others did since if they were applied again. `None` means that the same command was
    /// interrupted before and is stored already. The attempt is done once the reply is out.
    pub fn once<T>(
        &mut self,
        number: u64,
        key: &AttemptKey,
        rules: impl FnMut(&dyn View, &Context) -> storage::Result<Decision<T>>,
        describe: impl Fn(&T) -> String,
    ) -> Result<(Option<T>, Attempt), Exit> {
        self.once_on(&format!("show {}", self.issue_name(number)), key, rules, describe)
    }

    /// Like `once`, for something that `trk look` shows.
    pub fn once_on<T>(
        &mut self,
        look: &str,
        key: &AttemptKey,
        rules: impl FnMut(&dyn View, &Context) -> storage::Result<Decision<T>>,
        describe: impl Fn(&T) -> String,
    ) -> Result<(Option<T>, Attempt), Exit> {
        let mut rules = rules;
        self.once_with(look, key, |copy, context, _| rules(copy, context), describe)
    }

    /// The callback can bind evidence inside the snapshot that first evaluated the command.
    pub fn once_with<T>(
        &mut self,
        look: &str,
        key: &AttemptKey,
        rules: impl FnMut(&dyn View, &Context, &Attempt) -> storage::Result<Decision<T>>,
        describe: impl Fn(&T) -> String,
    ) -> Result<(Option<T>, Attempt), Exit> {
        self.recorded(look, key, None, rules, describe)
    }

    /// A rule ending a known run can deliver that run's notes as part of its own conditional change (IS-15).
    pub fn recorded<T>(
        &mut self,
        look: &str,
        key: &AttemptKey,
        included: Option<(&RunRef, &[Waiting])>,
        mut rules: impl FnMut(&dyn View, &Context, &Attempt) -> storage::Result<Decision<T>>,
        describe: impl Fn(&T) -> String,
    ) -> Result<(Option<T>, Attempt), Exit> {
        let attempt = self.attempt(key)?;
        if attempt.repeated && attempt.tracker != self.name {
            // CL-07. The new tracker lacks the receipt. Losing this warning must not turn the next retry into a new mutation.
            return Err(Exit {
                code: 1,
                reason: format!("the tracker has moved. The result is unknown. Check trk {look} before you repeat this command"),
                notice: Some(Notice::Retire(Box::new(attempt))),
            });
        }
        let included: Vec<_> = included.into_iter().map(|(run, notes)| (run.clone(), notes.to_vec())).collect();
        let result = self.submit(Request::Recorded(&attempt), &included, |copy, context| rules(copy, context, &attempt), describe);
        // LG-04. A conflict at this revision cannot have proposed a write there. A stale proposal against an older revision cannot win now.
        if let Err(Failure::Refused(refusal)) = &result
            && refusal.shown == [rules::Correction::Labels]
        {
            return Err(Exit { code: 1, reason: refusal.reason.clone(), notice: Some(Notice::Retire(Box::new(attempt))) });
        }
        attempt.settle(result).map_err(|error| match error {
            Failure::History => format!("the history no longer shows whether this was stored. Inspect trk {look} before deciding on a new change").into(),
            other => self.failure(other),
        })
    }

    pub fn attempt(&self, key: &AttemptKey) -> Result<Attempt, Exit> {
        Ok(Attempt::start_key(&self.folder, key, &self.name)?)
    }

    /// A terminal has no agent session. Separate members sharing a clone without changing claim ownership (CL-24).
    fn reader(&self) -> String {
        project::session().unwrap_or_else(|| format!("\0{}", self.context.member))
    }

    /// Remembers what this session has been told about an issue.
    pub fn told(&mut self, number: u64, shown: &Shown) -> Result<(), Exit> {
        Ok(self.pending.show(number, &self.reader(), shown)?)
    }

    pub fn has_read(&mut self, number: u64, description: &str) -> Result<(), Exit> {
        self.told(number, &Shown { description: Some(description.into()), ..Shown::default() })
    }

    pub fn claim_notice(&self, issue: u64, run: String, reason: String) -> Exit {
        self.notice(reason.into(), vec![(issue, Shown { run: Some(run), ..Shown::default() })])
    }

    /// Several claims that the caller has to know of before it can call them ended.
    pub fn claim_notices(&self, claims: Vec<(u64, String)>, reason: String) -> Exit {
        self.notice(reason.into(), claims.into_iter().map(|(issue, run)| (issue, Shown { run: Some(run), ..Shown::default() })).collect())
    }

    pub fn deliver(&mut self, text: &str, fields: &[(u64, Shown)]) -> Result<bool, Exit> {
        Ok(self.pending.deliver(&self.reader(), fields, || super::write_reply(text, 0))?)
    }

    /// Retain the attempt when the pipe closes or the local read evidence cannot be confirmed.
    pub fn present(&mut self, text: &str, fields: Vec<(u64, Shown)>, attempt: Option<Attempt>) -> Result<String, Exit> {
        if self.deliver(text, &fields)?
            && let Some(attempt) = attempt
        {
            attempt.done();
        }
        Ok(String::new())
    }

    pub fn notice(&self, mut error: Exit, fields: Vec<(u64, Shown)>) -> Exit {
        error.notice = Some(Notice::Seen { folder: self.folder.clone(), reader: self.reader(), fields });
        error
    }

    pub fn failure(&self, error: Failure) -> Exit {
        match error {
            Failure::Refused(refusal) => self.refusal(refusal),
            other => other.into(),
        }
    }

    /// The decision carries the exact correction, even if sharing a queued note has already advanced the copy.
    pub fn refusal(&self, mut refusal: rules::Refusal) -> Exit {
        use rules::Correction;
        let shown = std::mem::take(&mut refusal.shown);
        let mut error = Exit::from(refusal);
        if shown.is_empty() {
            return error;
        }
        let fields = shown
            .into_iter()
            .filter_map(|correction| {
                Some(match correction {
                    Correction::Labels => return None,
                    Correction::Answers(number, answers) => (number, Shown { answers, ..Shown::default() }),
                    Correction::Claim(number, run) => (number, Shown { run: Some(run), ..Shown::default() }),
                    Correction::Description(number, text) => (number, Shown { description: Some(text), ..Shown::default() }),
                    Correction::Criteria(number, texts) => (number, Shown { criteria: Some(texts), ..Shown::default() }),
                    Correction::Project(key, text) => (super::projects::place(&key), Shown { description: Some(text), ..Shown::default() }),
                    Correction::Milestone(number, text) => (super::milestones::place(number), Shown { description: Some(text), ..Shown::default() }),
                })
            })
            .collect();
        error.notice = Some(Notice::Seen { folder: self.folder.clone(), reader: self.reader(), fields });
        error
    }

    pub fn replacement_base(&self, number: u64, read: impl FnOnce() -> String) -> Result<String, Exit> {
        let shown = self.last_told(number)?;
        if shown.uncertain_description {
            return Err(format!("an earlier reply was interrupted. Read the description with {} before replacing it", read()).into());
        }
        Ok(shown.description.unwrap_or_default())
    }

    pub fn for_correction(&self, number: u64) -> Result<Shown, Exit> {
        Ok(self.pending.for_correction(number, &self.reader())?)
    }

    pub fn last_told(&self, number: u64) -> Result<Shown, Exit> {
        Ok(self.pending.shown(number, &self.reader())?)
    }

    /// Whether a run comes from an interrupted claim in this clone, and if so whether it matches this invocation.
    pub fn interrupted(&self, run: &str, key: Option<&AttemptKey>) -> Option<bool> {
        attempted(&self.folder, run, key)
    }

    pub fn waiting(&self, run: &str) -> Result<Vec<Waiting>, Exit> {
        self.pending
            .of(run)?
            .into_iter()
            .map(|n| {
                let note = Note::from_pending(n.note).ok_or_else(|| {
                    format!("cannot read pending note {}. Keep this clone and use a compatible release or restore the original note", n.number)
                })?;
                if note.owner().is_none_or(|owner| owner.id != run) {
                    return Err(format!("cannot identify the author of pending note {}. Keep this clone and reconcile the original note", n.number).into());
                }
                Ok(Waiting { number: n.number, note })
            })
            .collect()
    }

    pub(super) fn queued(&self) -> Result<Vec<(RunRef, Vec<Waiting>)>, Exit> {
        self.queued_for(None)
    }
    pub(super) fn queued_for(&self, only: Option<&str>) -> Result<Vec<(RunRef, Vec<Waiting>)>, Exit> {
        let held = self.pending.held()?;
        let mut selected = Vec::new();
        for id in self.pending.runs()?.into_iter().filter(|id| only.is_none_or(|own| own == id)) {
            let notes = self.waiting(&id)?;
            let Some(run) = notes.first().and_then(|n| n.note.owner()).cloned() else { return Err("cannot verify pending notes. Keep this clone".into()) };
            if !held.iter().any(|h| h.run == id && h.issue == run.issue) || notes.iter().any(|n| n.note.owner() != Some(&run)) {
                return Err("pending notes have no matching claim. Keep this clone and reconcile the original run".into());
            }
            selected.push((run, notes));
        }
        Ok(selected)
    }

    /// One conditional publication for all notes this sender may deliver (NF-03).
    pub fn share(&mut self) -> Result<(), Exit> {
        let groups = self.pending.snapshot(|| self.queued())??;
        if !groups.is_empty() {
            self.send_notes(&groups, &BTreeSet::new())?;
        }
        Ok(())
    }

    pub(super) fn send_notes(&mut self, groups: &[(RunRef, Vec<Waiting>)], acknowledged: &BTreeSet<u64>) -> Result<Vec<rules::progress::Outcome>, Exit> {
        let name = self.issue_name(groups[0].0.issue);
        let id = uuid::Uuid::new_v4().to_string();
        let outcomes = self
            .execute_request(Request::New(&id), |copy, context| rules::progress::share_all(copy, context, groups, acknowledged), |_| format!("{name} notes"))?
            .expect("new request");
        self.pending.acknowledge(groups)?;
        Ok(outcomes)
    }

    /// The claims made from this clone that an issue belongs to, the best match last.
    pub fn claims_on<'a>(&self, issue: &Issue, claims: &'a [Held]) -> Result<Vec<&'a Held>, Exit> {
        // The parent of an ordinary child does not own it. Only a live batch beats an unrelated claim or an old run (CL-35).
        let batch = match issue.parent.filter(|p| claims.iter().any(|h| h.issue == *p)) {
            Some(parent) => self.known(parent)?.filter(|p| p.batch),
            None => None,
        };
        let parent_run = batch.as_ref().and_then(Issue::run);
        let departed = issue.departure_run();
        let rank = |h: &Held| match () {
            () if issue.run().is_some_and(|run| run.id == h.run) => 4,
            () if parent_run.is_some_and(|run| run.id == h.run) || departed == Some(&h.run) => 3,
            () if h.issue == issue.number => 2,
            // A stuck sub-issue has left its batch and is only related to it, but the command that did this may be repeated.
            () if issue.parent == Some(h.issue) || issue.related.contains(&h.issue) => 1,
            () => 0,
        };
        let mut found: Vec<_> = claims.iter().filter(|h| rank(h) > 0).collect();
        found.sort_by_key(|h| rank(h));
        Ok(found)
    }

    /// What to do with an issue nobody works on. `trk next` helps only if it is ready for an agent.
    pub fn unclaimed(&mut self, number: u64) -> Result<String, Exit> {
        let (name, tracker, issue) = (self.issue_name(number), self.tracker()?, self.issue(number)?);
        let now = tracker.state_name(&issue.state);
        Ok(match issue.state.as_str() {
            state::TODO => format!("{name} is not claimed. Claim it with trk next {name}{}", self.alone()),
            state::BACKLOG => format!(
                "{name} is in {now}, so nobody works on it yet. A person reads it before planning it: put questions there with trk set {name} --description"
            ),
            state::NEEDS_ATTENTION => {
                let open: Vec<_> = issue.criteria.iter().enumerate().filter(|(_, point)| !point.done).map(|(i, _)| (i + 1).to_string()).collect();
                let met = if open.is_empty() { String::new() } else { format!(" --met {}", open.join(",")) };
                format!(
                    "{name} is in {now} and waits for a person. Add to it with trk comment {name}. Once that is settled and the work is done: trk set {name} --state {}{met} --comment \"what changed\"",
                    state::REVIEW
                )
            }
            _ => format!("{name} is in {now} and not claimed. Add to it with trk comment {name}"),
        })
    }

    /// The runs that this session may speak for.
    pub fn runs(&self) -> Result<Vec<String>, Exit> {
        let claims = self.pending.held()?;
        Ok(claims.iter().filter_map(|held| Self::allowed(&[held])).map(|run| run.id).collect())
    }

    /// The runs that this very session has claimed. Unlike [`Self::runs`] without those whose session is unknown, such as the claim of a person.
    pub fn own_runs(&self) -> Result<Vec<String>, Exit> {
        let session = project::session();
        Ok(self.pending.held()?.into_iter().filter(|held| session.is_some() && held.session == session).map(|held| held.run).collect())
    }

    fn allowed(claims: &[&Held]) -> Option<RunRef> {
        let session = project::session();
        claims.iter().rfind(|h| h.session.is_none() || session.is_none() || h.session == session).map(|held| RunRef { id: held.run.clone(), issue: held.issue })
    }

    /// Questions may stop unclaimed work. Bind a live claim only from the caller's own local evidence.
    pub fn active_run(&self, number: u64) -> Result<Option<RunRef>, Exit> {
        let Some(issue) = self.known(number)? else { return Ok(None) };
        let owner = if issue.run().is_some() {
            Some(issue)
        } else if let Some(parent) = issue.parent {
            self.known(parent)?.filter(|i| i.batch)
        } else {
            None
        };
        let Some(owner) = owner else { return Ok(None) };
        let claims = self.pending.held()?;
        Ok(Self::allowed(&self.claims_on(&owner, &claims)?).filter(|r| owner.run().is_some_and(|active| active.id == r.id)))
    }

    /// The claim this session may write to. A person at the terminal may write to all of this clone.
    /// Several claims end together, with the notes that wait for them (HM-01). The entries name the claim and the words of each issue.
    pub(super) fn conclude_all(
        &mut self,
        included: &[(RunRef, Vec<Waiting>)],
        entries: &[(&RunRef, &str)],
        mut decide: impl FnMut(&dyn View, &Context) -> storage::Result<Decision<Vec<Issue>>>,
    ) -> Result<Vec<(RunRef, Concluded)>, Failure> {
        let id = uuid::Uuid::new_v4().to_string();
        let mut own = Vec::new();
        let capture = |copy: &dyn View, context: &Context| {
            let result = decide(copy, context)?;
            own.clear();
            if let Decision::Change(_, issues) | Decision::Nothing(issues) = &result {
                for (issue, (run, text)) in issues.iter().zip(entries) {
                    let before = copy.record(&format!("issues/{}", run.issue))?;
                    let ended = |i: &Value| i["runs"].as_array().is_some_and(|runs| runs.iter().any(|r| r["id"] == *run.id && !r["ended"].is_null()));
                    let repeated = before.as_ref().is_some_and(ended);
                    own.push(own_words(copy, context, run, text, issue, repeated)?.or_else(|| issue.handover_index(run, text)));
                }
            }
            Ok(result)
        };
        let issues = self.submit(Request::New(&id), included, capture, |issues| format!("{} issues finished", issues.len()))?.expect("new request");
        let mut concluded: Vec<(RunRef, Concluded)> = Vec::new();
        for ((issue, index), (run, _)) in issues.into_iter().zip(own).zip(entries) {
            let place = concluded.iter().position(|(known, _)| known.id == run.id).unwrap_or_else(|| {
                concluded.push(((*run).clone(), Concluded { issues: Vec::new(), outgoing: BTreeMap::new() }));
                concluded.len() - 1
            });
            let done = &mut concluded[place].1;
            done.outgoing.extend(index.map(|index| (issue.number, index)));
            done.issues.push(issue);
        }
        Ok(concluded)
    }

    pub fn run_of(&mut self, number: u64) -> Result<RunRef, Exit> {
        let claims = self.pending.held()?;
        let issue = self.issue(number)?;
        let all = self.claims_on(&issue, &claims)?;
        if let Some(run) = Self::allowed(&all) {
            return Ok(run);
        }
        if let Some(other) = all.last() {
            let (claimed, issue) = (self.issue_name(other.issue), other.issue);
            let reason = format!(
                "{claimed} is claimed by another session on this computer. Stop working on it. If that session has ended: trk next {claimed} --take-over"
            );
            if let Some(run) = self.issue(issue)?.run() {
                return Err(self.claim_notice(issue, run.id.clone(), reason));
            }
            return Err(reason.into());
        }
        let name = self.issue_name(number);
        Err(match self.issue(number)?.run() {
            Some(run) if self.interrupted(&run.id, None).is_some() => format!(
                "{name} was claimed by a trk next on this computer that was interrupted. Repeat it, or if its session has ended: trk next {name} --take-over"
            )
            .into(),
            Some(run) => format!("{name} is held by {} on {}, not from this clone{}", run.member, run.machine, self.alone()).into(),
            None => self.unclaimed(number)?.into(),
        })
    }

    /// What the agent has been shown counts as known to it.
    pub fn seen(&mut self, held: &mut Held, comments: BTreeMap<u64, usize>) -> Result<(), Exit> {
        if held.session != project::session() {
            return Ok(());
        }
        let before = held.seen.clone();
        for (number, count) in comments {
            // A summary identifies the part but cannot acknowledge its comments or undo an earlier delivery.
            let previous = held.seen.entry(number).or_default();
            *previous = (*previous).max(count);
        }
        if held.seen != before {
            self.pending.observed(held)?;
        }
        Ok(())
    }

    /// The same reply also shows the issue that was claimed with the handover. Says whether all of it has arrived.
    pub(super) fn with_news_and_claim(
        &mut self,
        run: &RunRef,
        sent: &Concluded,
        mut out: String,
        (text, mut shown): (String, Vec<(u64, Shown)>),
    ) -> Result<bool, Exit> {
        let news = self.collect_news(run, Some(sent), None, &mut out, &mut shown)?;
        let delivered = self.deliver(&format!("{out}\n{text}"), &shown)?;
        if let Some(news) = news.filter(|_| delivered) {
            self.told_news(news)?;
        }
        Ok(delivered)
    }

    /// Include progress on parts detached by this command, even when the batch no longer contains them.
    pub(super) fn with_news(&mut self, run: &RunRef, sent: Option<&Concluded>, mut out: String) -> Result<String, Exit> {
        let mut shown = Vec::new();
        let Some(news) = self.collect_news(run, sent, None, &mut out, &mut shown)? else { return Ok(out) };
        if self.deliver(&out, &shown)? {
            self.told_news(news)?;
        }
        Ok(String::new())
    }

    /// The same for a command whose attempt stays open until the reply has arrived.
    /// One reply for several claims. Each learns what is new for it only once the whole reply has arrived.
    pub(super) fn with_news_of(&mut self, concluded: &[(RunRef, Concluded)], mut out: String) -> Result<String, Exit> {
        let (mut shown, mut told) = (Vec::new(), Vec::new());
        for (run, done) in concluded {
            told.extend(self.collect_news(run, Some(done), None, &mut out, &mut shown)?);
        }
        if self.deliver(&out, &shown)? {
            for news in told {
                self.told_news(news)?;
            }
        }
        Ok(String::new())
    }

    pub(super) fn with_news_once(&mut self, run: &RunRef, mut out: String, attempt: Attempt) -> Result<String, Exit> {
        let mut shown = Vec::new();
        let Some(news) = self.collect_news(run, None, None, &mut out, &mut shown)? else { return Ok(super::reply(&out, attempt)) };
        if self.deliver(&out, &shown)? {
            attempt.done();
            self.told_news(news)?;
        }
        Ok(String::new())
    }

    fn told_news(&mut self, News { mut held, comments, left }: News) -> Result<(), Exit> {
        self.seen(&mut held, comments)?;
        if held.session == project::session() && !left.is_empty() {
            self.pending.parts_left(&held.run, &left)?;
        }
        Ok(())
    }

    /// Confirms only after the whole reply has reached this reader, even when it contains news from several runs.
    pub(super) fn checkpoint_reply(&mut self, checkpoint: &crate::tracker::Checkpoint, mut out: String) -> Result<String, Exit> {
        let (mut shown, mut delivered) = (Vec::new(), Vec::new());
        let ids = checkpoint.groups.iter().flat_map(|(_, notes)| notes.iter().map(Waiting::identity)).collect();
        for (run, _) in &checkpoint.groups {
            delivered.extend(self.collect_news(run, None, Some(&ids), &mut out, &mut shown)?);
        }
        if self.deliver(&out, &shown)? {
            for news in delivered {
                self.told_news(news)?;
            }
            self.pending.received(checkpoint)?;
        }
        Ok(String::new())
    }

    /// `checkpoint` holds the notes that were just confirmed. A comment that preserves one of them is no news.
    fn collect_news(
        &self,
        run: &RunRef,
        sent: Option<&Concluded>,
        checkpoint: Option<&BTreeSet<String>>,
        out: &mut String,
        shown: &mut Vec<(u64, Shown)>,
    ) -> Result<Option<News>, Exit> {
        let Some(held) = self.pending.held()?.into_iter().find(|h| h.run == run.id) else { return Ok(None) };
        let Some(main) = self.known(run.issue)? else { return Ok(None) };
        if checkpoint.is_some() && (held.session != project::session() || main.run().is_none_or(|r| r.id != run.id)) {
            return Ok(None);
        }
        let mut children = if main.batch { self.children(run.issue)? } else { Vec::new() };
        let inside: BTreeSet<u64> = children.iter().map(|i| i.number).chain([main.number]).collect();
        // Whatever took a part out of the batch, what was said about it before still reaches the claim once (CL-35).
        let left: Vec<u64> = held.seen.keys().copied().filter(|n| !inside.contains(n)).collect();
        for number in sent.iter().flat_map(|s| s.issues.iter().map(|i| i.number)).chain(left.iter().copied()) {
            if !children.iter().any(|i| i.number == number) && number != main.number {
                children.extend(self.known(number)?);
            }
        }
        let mut comments = BTreeMap::new();
        for issue in std::iter::once(&main).chain(&children) {
            comments.insert(issue.number, issue.comments.len());
            let name = self.issue_name(issue.number);
            let new_part = inside.contains(&issue.number) && issue.number != run.issue && !held.seen.contains_key(&issue.number);
            if new_part {
                *out += &format!("new in this batch: {name} {}\n{}", issue.title, show::task(issue));
                *out += &super::questions::latest(&name, issue);
                shown.push(super::issues::requirements(issue));
            } else if issue.questions().iter().any(|q| !q.answers.is_empty()) {
                let known = self.for_correction(issue.number)?;
                let mut news = String::new();
                let answers = issue.show_decisions(&name, Some(&known.answers), &mut news);
                if !answers.is_empty() {
                    *out += news.trim_start_matches('\n');
                    out.push('\n');
                    shown.push((issue.number, Shown { answers, ..Shown::default() }));
                }
            }
            // A part outside the batch that is not noted any more has been told completely.
            let unknown = if inside.contains(&issue.number) { 0 } else { usize::MAX };
            let seen = held.seen.get(&issue.number).copied().unwrap_or(unknown);
            let own = sent.and_then(|s| s.outgoing.get(&issue.number));
            let said = issue.said();
            for (index, comment) in issue.comments.iter().enumerate().skip(seen) {
                if Some(&index) == own || comment.departure_of(run) || checkpoint.is_some_and(|ids| comment.delivery_ids().any(|id| ids.contains(id))) {
                    continue;
                }
                // Corrected again since, it follows with its latest text.
                if let Some(said) = said.iter().find(|said| said.last == index + 1) {
                    let what = if said.edited.is_some() { "corrected" } else { "new" };
                    // `new comment PAY-17/C3 …` can be copied into the reply. Without a number yet, only the issue is known.
                    let text = show::comment(said);
                    *out += &format!("{what} comment {name}{}{text}\n", if text.starts_with('C') { "/" } else { " " });
                }
            }
        }
        comments.retain(|n, _| inside.contains(n));
        Ok(Some(News { held, comments, left }))
    }
}

pub fn here() -> Result<Project, Exit> {
    let folder = std::env::current_dir().map_err(|e| format!("the current folder cannot be read: {e}"))?;
    Ok(Project::find(&folder)?)
}

pub fn context(project: &Project) -> Result<Context, Exit> {
    Ok(Context { now: Time::now()?, member: project::member(&project.root)?, agent: project::agent(), machine: project::machine(), used: BTreeMap::new() })
}

/// Another key means that the configuration points at somebody else's tracker.
pub fn wrong_key(expected: &str, stored: &Value) -> Option<String> {
    // Anything else is damaged, and the rules say so.
    let stored = stored.as_str()?;
    (stored != expected).then(|| format!("the configuration expects a tracker with the key {expected}, but this one has {stored}"))
}
