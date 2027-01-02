//! What an agent reports about claimed work: notes, questions, the handover and its figures.
use super::{
    About, NOTE, READ, Read, about, changed, checkpoint,
    claiming::{again, claim_reply, forget_ended, nothing, relative_deadline, with_parts},
};
use crate::{
    cli::{Exit, commits, intent, session::Session, show, text},
    project,
    rules::{self, Decision, Handover, Issue, Mark, NoteInput, RunRef, Tracker},
    tracker::Held,
};
use clap::Args;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Args)]
pub struct Note {
    /// The issue, for example 17
    pub id: String,
    /// What a successor needs to know. - reads standard input
    text: Option<String>,
    /// Read the text from a file
    #[arg(long, value_name = "PATH")]
    file: Option<PathBuf>,
    /// Set the checklist: one item per line or per option. - reads standard input
    #[arg(long, value_name = "ITEMS", allow_hyphen_values = true)]
    plan: Vec<String>,
    /// Items of the plan that are done
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    tick: Vec<usize>,
    /// "Done when" points that are met
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    met: Vec<Mark>,
    /// The next step, in one line
    #[arg(long, allow_hyphen_values = true)]
    next: Option<String>,
    /// Save locally and confirm this run’s pending notes at the backend
    #[arg(long)]
    pub flush: bool,
}

#[derive(Args)]
pub struct Finish {
    /// Issues, then what changed and how it was checked. - reads standard input
    #[arg(required = true, value_name = "ID... SUMMARY")]
    words: Vec<String>,
    /// Read the summary from a file
    #[arg(long, value_name = "PATH")]
    file: Option<PathBuf>,
    /// "Done when" points that are met
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    pub met: Vec<Mark>,
    /// The pull request
    #[arg(long, value_name = "URL")]
    pub pr: Option<String>,
    /// Also claim the next issue, or this one
    #[arg(long, value_name = "ID", num_args = 0..=1)]
    next: Option<Option<String>>,
    /// Evidence, also as NAME=PATH
    #[arg(long, value_name = "PATH")]
    pub attach: Vec<String>,
}

pub fn note(args: Note) -> Result<String, Exit> {
    let flush = args.flush;
    let prepared = prepare(args);
    let (mut s, input) = if flush { prepared.map_err(checkpoint::unsaved)? } else { prepared? };
    if flush {
        return checkpoint::deliver(&mut s, Some(input));
    }
    let number = input.issue;
    let (held, note, issue) = validated(&mut s, input, true)?;
    let run = RunRef { id: held.run.clone(), issue: held.issue };
    s.pending.enqueue(&held, &serde_json::to_value(&note).map_err(|e| e.to_string())?)?;
    let mut parts = Vec::new();
    if note.plan.is_some() || !note.tick.is_empty() {
        parts.push(format!("plan {}", show::ratio(&issue.progress.plan)));
    }
    if !note.met.is_empty() {
        parts.push(format!("done when {}", show::ratio(&issue.criteria)));
    }
    if parts.is_empty() {
        parts.push("noted".into());
    }
    s.with_news(&run, None, format!("{} {}\n", s.issue_name(number), parts.join(", ")))
}

fn prepare(args: Note) -> Result<(Session, NoteInput), Exit> {
    let s = Session::open()?;
    let number = s.number(&args.id)?;
    let common = Mark::common(&args.met);
    if let Some(point) = common.first() {
        // A note can wait on this computer, and such a point counts for the work as it is when it is handed over.
        return Err(format!("P{point} holds for every issue and is confirmed with the handover: trk finish {} \"summary\" --met P{point}", args.id).into());
    }
    let mut plan = Vec::new();
    for item in args.plan {
        plan.extend(text(Some(item), None)?.unwrap_or_default().lines().map(str::to_owned));
    }
    let input = NoteInput {
        issue: number,
        plan: Some(plan).filter(|p| !p.is_empty()),
        tick: args.tick,
        seen: None,
        uncertain_description: false,
        met: Mark::own(&args.met),
        text: text(args.text, args.file)?,
        next: args.next,
    };
    Ok((s, input))
}

pub(super) fn validated(s: &mut Session, mut input: NoteInput, incidental: bool) -> Result<(Held, rules::Note, Issue), Exit> {
    let number = input.issue;
    if !input.met.is_empty() {
        let shown = s.for_correction(number)?;
        input.seen = shown.criteria;
        input.uncertain_description = shown.uncertain_description;
    }
    s.refresh(NOTE)?;
    let run = s.run_of(number)?;
    let waiting = s.waiting(&run.id)?;
    let mut decision = rules::note(&s.copy, &s.context, &run, &waiting, &input)?;
    if matches!(decision, Decision::Refuse(_)) {
        // An old copy may be the reason.
        s.copy.sync(&*s.backend)?;
        decision = rules::note(&s.copy, &s.context, &run, &waiting, &input)?;
    }
    let (mut note, issue) = match decision {
        Decision::Nothing(result) | Decision::Change(_, result) => result,
        Decision::Refuse(reason) => {
            // The run may be over. What it noted before still reaches the others.
            if incidental {
                let _ = s.share();
            }
            return Err(s.refusal(reason));
        }
    };
    note.identify(uuid::Uuid::new_v4().to_string());
    let held = Held { run: run.id.clone(), issue: run.issue, session: project::session(), seen: BTreeMap::new() };
    Ok((held, note, issue))
}

impl Finish {
    pub fn valid_targets(count: usize, met: &[Mark]) -> Result<(), Exit> {
        if count > 1 && !met.is_empty() {
            return Err(Exit::usage("--met counts the points of one issue. For several with points of their own: trk finish-many -"));
        }
        Ok(())
    }

    /// `--next` stands in any place, so what follows it can be the issue or the summary that is missing otherwise.
    fn sorted_out(mut self) -> Self {
        let wanted = usize::from(self.file.is_none()) + 1;
        if self.words.len() < wanted
            && let Some(taken) = self.next.as_mut().and_then(Option::take)
        {
            if is_issue(&taken) && self.words.first().is_none_or(|word| !is_issue(word)) {
                self.words.insert(0, taken);
            } else if is_issue(&taken) {
                // Two issues and no summary.
                self.next = Some(Some(taken));
            } else {
                self.words.push(taken);
            }
        }
        self
    }

    /// The issues and the summary. `read` turns a text that stands for standard input into its content.
    pub fn read(&self, read: impl FnOnce(String) -> String) -> Result<(Vec<String>, String), String> {
        let mut ids = self.words.clone();
        if let Some(path) = &self.file {
            return std::fs::read_to_string(path).map(|summary| (ids, summary)).map_err(|e| format!("{}: {e}", path.display()));
        }
        let last = ids.pop().unwrap_or_default();
        // Two numbers without a text would otherwise finish one issue with the other's number as its summary.
        if ids.is_empty() || is_issue(&last) {
            return Err(format!("say what changed and how you checked it: trk finish {} \"summary\"", if last.is_empty() { "ID" } else { &last }));
        }
        Ok((ids, read(last)))
    }
}

/// `17` and `PAY-17`.
fn is_issue(word: &str) -> bool {
    word.rsplit('-').next().is_some_and(|digits| digits.parse::<u64>().is_ok()) && !word.contains(' ')
}

pub fn finish(args: Finish) -> Result<String, Exit> {
    let args = args.sorted_out();
    let mut s = Session::open()?;
    let mut input = Ok(None);
    let (words, summary) = args
        .read(|last| {
            input = text(Some(last), None);
            input.as_mut().ok().and_then(Option::take).unwrap_or_default()
        })
        .map_err(Exit::usage)?;
    input?;
    let (numbers, summary) = (s.numbers(&words)?, summary);
    let Some(first) = numbers.first() else { return Err(Exit::usage("name the issue to finish")) };
    Finish::valid_targets(numbers.len(), &args.met)?;
    let run = match s.run_of(*first) {
        Ok(run) => run,
        // The claim of another session in this clone has made it forget this one, so a repeated handover ends here.
        Err(error) if args.next.is_some() && error.notice.is_none() => {
            let more = holds(&s)?.map(|holds| format!(". {holds}")).unwrap_or_default();
            return Err(Exit { reason: error.reason + &more, ..error });
        }
        Err(error) => return Err(error),
    };
    let waiting = s.waiting(&run.id)?;
    let names = numbers.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
    let Read { descriptions, answers, seen } = Read::before(&s, &numbers, &run)?;
    let files = crate::cli::files::attach(&s, &args.attach)?;
    let handover = Handover {
        summary: &summary,
        met: &args.met,
        seen: &seen,
        descriptions: &descriptions,
        answers: &answers,
        checking: false,
        pr: args.pr.as_deref(),
        files: &files,
    };
    let decide = |copy: &dyn rules::View, context: &rules::Context| rules::finish(copy, context, &run, &waiting, &numbers, handover);
    if let Some(wanted) = &args.next {
        let wanted = wanted.as_deref().map(|id| s.number(id)).transpose()?;
        return finish_and_claim(&mut s, &run, &waiting, (&numbers, &summary, wanted), decide);
    }
    let mut done = s.conclude(&run, &waiting, &summary, decide, || format!("{names} finished")).map_err(|error| s.failure(error))?;
    done.know_handovers(&run, &summary);
    let out = changed(&s, &done.issues)? + &commits::after(&s, &done.issues.iter().collect::<Vec<_>>());
    let reply = s.with_news(&run, Some(&done), out)?;
    s.advise(
        "finish",
        numbers.len(),
        "3 handovers one by one. Small issues take two calls together: trk next ID ID ID, a commit for each, trk finish-many - (trk guide plans)",
    );
    Ok(reply)
}

/// Two pushes for each issue of a queue become one (CL-61).
fn finish_and_claim(
    s: &mut Session,
    run: &rules::RunRef,
    waiting: &[rules::Waiting],
    (numbers, summary, wanted): (&[u64], &str, Option<u64>),
    finish: impl Fn(&dyn rules::View, &rules::Context) -> crate::storage::Result<Decision<Vec<Issue>>>,
) -> Result<String, Exit> {
    let names = numbers.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
    if !numbers.contains(&run.issue) {
        let batch = s.issue_name(run.issue);
        return Err(Exit::usage(format!("{batch} is still yours. Go on with its parts, and add --next when you finish {batch}")));
    }
    if wanted.is_none() {
        again(s)?;
    }
    let (queue, key) = (s.queue(false)?, s.entry.key.clone());
    let mut attempt = s.attempt(&intent::finish_and_claim((numbers, summary, wanted), &s.context.by(), project::session()))?;
    // Judged anew if somebody else was faster, so the last one counts. It is the one that was stored.
    let following = std::cell::RefCell::new(None);
    let decide = |copy: &dyn rules::View, context: &rules::Context| {
        let next = (attempt.id.as_str(), attempt.repeated, wanted);
        let decision = rules::finish_and_claim(copy, context, run, next, queue.as_ref(), |view| finish(view, context))?;
        Ok(decision.map(|(issues, found)| {
            following.replace(Some(found));
            issues
        }))
    };
    let describe = || match &*following.borrow() {
        Some(rules::Following::Claimed(claimed)) => format!("{names} finished, {key}-{} claimed", claimed.issue.number),
        _ => format!("{names} finished"),
    };
    let result = s.conclude(run, waiting, summary, decide, describe);
    let mut done;
    (done, attempt) = attempt.settle(result).map_err(|error| s.failure(error))?;
    done.know_handovers(run, summary);
    let out = changed(s, &done.issues)? + &commits::after(s, &done.issues.iter().collect::<Vec<_>>());
    let mut claim = None;
    let mut shown = Vec::new();
    let text = match following.into_inner().expect("judged before it was stored") {
        rules::Following::Claimed(claimed) => {
            let held = Held { run: attempt.id.clone(), issue: claimed.issue.number, session: project::session(), seen: BTreeMap::new() };
            s.pending.hold(&held)?;
            let (text, comments) = claim_reply(s, &claimed, &mut shown)?;
            claim = Some((held, comments));
            text + &commits::before(s, &with_parts(&claimed))?
        }
        rules::Following::Nothing(_) if again(s)? => "an issue has come again: trk next\n".into(),
        rules::Following::Nothing(scope) => nothing(s, queue.as_ref(), &scope)? + "\n",
        rules::Following::Kept(reason) => reason + "\n",
        rules::Following::Before => before(s, run)?,
    };
    if s.with_news_and_claim(run, &done, out, (text, shown))? {
        if let Some((mut held, comments)) = claim {
            s.seen(&mut held, comments)?;
        }
        attempt.done();
        // The finished one stays known for a repetition.
        forget_ended(s, &run.id)?;
    }
    Ok(String::new())
}

/// A client can lose a reply that has arrived here. The agent must neither claim another issue nor search for the one it holds (CL-80).
pub(super) fn before(s: &Session, run: &rules::RunRef) -> Result<String, Exit> {
    if let Some(holds) = holds(s)? {
        return Ok(format!("handed over before. {holds}\n"));
    }
    let all = s.copy_all()?;
    let Some((issue, _)) = rules::claimed_with(&all, run) else {
        return Ok("handed over before, and this session holds no issue. trk next claims the next one\n".into());
    };
    let now = match issue.run() {
        Some(holder) => format!("{} holds it now", holder.member),
        None => format!("is now in {}", s.tracker()?.state_name(&issue.state)),
    };
    Ok(format!("handed over before. {} was claimed with it and {now}. trk next claims the next one\n", s.issue_name(issue.number)))
}

/// What this session has claimed from this clone and not given back, by what it has noted itself and not by who looks like it.
pub(super) fn holds(s: &Session) -> Result<Option<String>, Exit> {
    let names: Vec<_> = s.holds(project::session().as_deref())?.iter().map(|held| s.issue_name(held.issue)).collect();
    Ok((!names.is_empty()).then(|| format!("This session holds {}: trk show {}", names.join(", "), names.join(" "))))
}

/// The request that hands over all of them. Each has the names of its points, also of those common to all issues, so that none is looked up or
/// forgotten. Those of a batch are met once, with the batch.
pub(super) fn handover_request<'a>(tracker: &Tracker, issues: impl Iterator<Item = (&'a Issue, bool)>) -> String {
    let entry = |(issue, is_part): (&Issue, bool)| {
        let common = tracker.common_for(issue, is_part).map(|point| format!("\"{}\"", point.name()));
        let points = (1..=issue.criteria.len()).map(|n| n.to_string()).chain(common).collect::<Vec<_>>().join(",");
        let met = if points.is_empty() { points } else { format!(",\"met\":[{points}]") };
        format!("{{\"id\":{},\"summary\":\"...\"{met}}}", issue.number)
    };
    format!("echo '{{\"issues\":[{}]}}' | trk finish-many -", issues.map(entry).collect::<Vec<_>>().join(","))
}

#[derive(Args)]
pub struct Stuck {
    #[command(flatten)]
    about: About,
    /// It needs no person, only time, such as a build: 30m, 8h, 2d or a date. Then trk next offers it again
    #[arg(long, value_name = "TIME")]
    until: Option<String>,
}

pub fn stuck(args: Stuck) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let until = args.until.map(|text| crate::cli::edit::typed_day(&text).map_or(text, |day| day.to_string()));
    let until =
        until.map(|text| s.context.now.until(&text).and_then(|time| time.ok_or_else(|| "--until needs a time".into()))).transpose().map_err(Exit::usage)?;
    let (number, reason) = about(&s, "stuck", args.about)?;
    let run = s.run_of(number)?;
    let waiting = s.waiting(&run.id)?;
    let name = s.issue_name(number);
    let stop = |copy: &dyn rules::View, context: &rules::Context| match until {
        Some(until) => rules::later(copy, context, &run, &waiting, (number, &reason), until),
        None => rules::stuck(copy, context, &run, &waiting, number, &reason),
    };
    let mut result = s.conclude(&run, &waiting, &reason, stop, || format!("{name} stuck"))?;
    if let Some(i) = result.issues[0].departure(&run, &reason) {
        result.outgoing.insert(number, i);
    }
    let issues = &result.issues;
    let mut out = changed(&s, issues)?;
    if let Some(until) = issues[0].snoozed.filter(|_| until.is_some()) {
        out = format!("{}, waits until {}. trk next claims another\n", out.trim_end(), show::moment(until));
    }
    if number != run.issue {
        let who = if issues.len() > 1 { "they" } else { "it" };
        out += &format!("{who} left the batch, go on with the rest of {}\n", s.issue_name(run.issue));
    }
    out += &commits::unpushed(&s, issues.iter().map(|issue| issue.number));
    s.with_news(&run, Some(&result), out)
}

#[derive(Args)]
pub struct Facts {
    id: String,
    #[arg(long)]
    run: String,
    /// JSON with model, effort, sessions, messages or tokens
    #[arg(long, default_value = "{}")]
    facts: String,
    /// The new deadline, from now
    #[arg(long)]
    minutes_left: Option<u64>,
}

/// Adds to a run what only the program knows that has started its agent.
/// Without a session nobody could say which claims it belongs to.
pub fn spent(session: Option<String>, tokens: [u64; 3]) -> Result<String, Exit> {
    let session = session.ok_or_else(|| Exit::usage("trk spent needs the ID of the session in TRK_SESSION"))?;
    let mut s = Session::open()?;
    let live: Vec<_> = s.holds(Some(&session))?.into_iter().map(|held| held.run).collect();
    s.pending.spend(&session, &live, tokens)?;
    Ok(String::new())
}

pub fn record(args: &Facts) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (number, name) = (s.number(&args.id)?, args.id.clone());
    let facts = serde_json::from_str(&args.facts).map_err(|e| Exit::usage(format!("--facts: {e}")))?;
    let deadline = relative_deadline(s.context.now, args.minutes_left, 60, "--minutes-left")?;
    s.change(|copy, context| rules::record(copy, context, number, &args.run, &facts, deadline(context.now)?), |()| format!("{name} run recorded"))?;
    Ok(format!("{name} run recorded"))
}

/// Shows or decides where finished work goes.
pub fn finish_state(wanted: Option<&str>) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let mut age = String::new();
    let tracker = match wanted {
        Some(wanted) => s.change(|copy, context| rules::set_finish_state(copy, context, wanted), |_| "finish state".into())?,
        None => {
            age = s.refresh(READ)?;
            s.tracker()?
        }
    };
    Ok(format!("{age}finished work goes to {}", tracker.state_name(&tracker.finish_state)))
}
