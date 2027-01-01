//! `trk tui`: finds the tracker and hands its facts to the screen, `docs/specs/screen.md`.
use super::{
    Exit, bulk, commits, decisions,
    edit::{self, Edit},
    issues, milestones, questions,
    session::{Session, here},
};
use crate::{
    project,
    rules::{self, Decision, Issue, Overlay, Time, View, progress},
    tracker::{Collected, Decided, Decisions, Shared, Standing},
    tui::{self, Delivery, Evidence, Known, Order, Sections, Shown, Source, Theme, Undoable},
    work::{Commit, Desk, Detail, Split},
};
use std::{collections::BTreeSet, time::Duration};

/// After this long without news, whoever works on something is shown as quiet, as in `trk status --problems`.
const QUIET: &str = "7d";
/// What was closed after that is still in sight.
const RECENT: &str = "7d";

pub fn run(silent: bool) -> Result<String, Exit> {
    if project::agent().is_some() {
        return Err(Exit::usage(
            "trk tui is a screen for people. For you: trk next claims work, trk mine shows yours, trk ls finds issues, trk status --problems says what waits for a person",
        ));
    }
    // What is wrong with the project is said before the screen opens.
    let mut s = Session::open()?;
    s.refresh(Duration::MAX)?;
    s.tracker()?;
    drop(s);
    // https://no-color.org: any value but an empty one.
    let color = std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty());
    // Whoever selects text more often than they click.
    let without_mouse = std::env::var("TRK_MOUSE").is_ok_and(|value| matches!(value.to_lowercase().as_str(), "off" | "0" | "no" | "false"));
    let left = tui::run(Commands::default, Theme { color }, silent, !without_mouse)?;
    let stored = match left.stored.as_slice() {
        [] => String::new(),
        [one] => format!("Stored before this closed: {one}\n"),
        several => format!("Stored before this closed:\n{}\n", several.iter().map(|one| format!("  {one}")).collect::<Vec<_>>().join("\n")),
    };
    let kept = match left.decisions {
        0 => String::new(),
        1 => format!("1 decision is not stored yet. It is kept here, and {} in trk tui stores it\n", tui::sign(tui::Act::SendNow)),
        n => format!("{n} decisions are not stored yet. They are kept here, and {} in trk tui stores them\n", tui::sign(tui::Act::SendNow)),
    };
    let running =
        left.running.map(|issue| format!("Nobody knows yet whether your last change of issue {issue} was stored. Look with trk show {issue} --fresh\n"));
    Ok(stored + &kept + &running.unwrap_or_default())
}

/// Keeps the tracker open, because opening it asks Git for the name of the person. It opens it anew after a fetch and an edit, so a changed
/// configuration or a moved tracker is noticed.
#[derive(Default)]
struct Commands {
    open: Option<Open>,
}

struct Open {
    session: Session,
    decisions: Decisions,
    /// The stamps of the local copy, of the waiting notes and of the collected decisions before they were read last.
    seen: (i64, i64, i64),
}

impl Open {
    fn new(session: Session) -> Result<Self, Exit> {
        let mut open = Self { decisions: Decisions::open(&session.own, &session.context.member)?, session, seen: (0, 0, 0) };
        open.seen = open.stamps()?;
        open.session.release();
        Ok(open)
    }

    fn stamps(&self) -> Result<(i64, i64, i64), Exit> {
        Ok((self.session.copy.stamp()?, self.session.pending.stamp()?, self.decisions.stamp()?))
    }

    /// The desk with the notes that wait here, as if they were delivered (UI-05), and why some are missing.
    fn desk<T>(&self, ask: impl FnOnce(&Desk, &str) -> Result<T, Exit>) -> Result<T, Exit> {
        let s = &self.session;
        let queue = s.queue(false)?;
        // Before the copy: a note that is delivered in between is then in both, and its receipt keeps it from counting twice.
        let (waiting, unread) = match s.pending.snapshot(|| s.queued())? {
            Ok(waiting) => (waiting, None),
            Err(exit) => (Vec::new(), Some(exit.reason)),
        };
        s.snapshot(|tracker| {
            let (changes, refused) = match progress::foreseen(&s.copy, &s.context, &waiting) {
                Ok(changes) => (changes, None),
                Err(error) => (Vec::new(), Some(error.to_string())),
            };
            let view = Overlay { view: &s.copy, changes: &changes };
            let issues = view.all_issues()?.into_iter().map(s.decoder()).collect::<Result<_, _>>()?;
            let mut desk = Desk::new(&view, &s.context, tracker, issues, queue.as_ref())?;
            desk.unsent = waiting.iter().map(|(run, notes)| (run.issue, notes.len())).collect();
            ask(&desk, &unread.or(refused).unwrap_or_default())
        })
    }
}

/// Whether this changes what is planned and not what has happened or was said. Nothing typed is lost if it is refused at once.
fn plans(decided: &Decided) -> bool {
    !["state", "duplicate_of", "snooze", "answers"].iter().any(|field| decided.row.contains_key(*field))
}

impl Open {
    /// Judges a new plan on what this computer knows, together with what was planned before and is not sent yet. A loop or a closed milestone is
    /// so refused while the person still looks at it, and not five seconds later.
    fn check(&self, instead_of: &[u64], decided: &[Decided]) -> Result<(), Exit> {
        if !decided.iter().any(plans) {
            return Ok(());
        }
        let waiting = self.decisions.all()?.into_iter().filter(|one| one.standing == Standing::Waiting && !instead_of.contains(&one.number));
        let mut all: Vec<Decided> = waiting.map(|one| one.decision).filter(plans).collect();
        // What was refused by now for other reasons is no fault of the new one.
        if self.judged(&all)?.is_some() {
            all.clear();
        }
        all.extend(decided.iter().filter(|one| plans(one)).cloned());
        self.judged(&all)?.map_or(Ok(()), |why| Err(why.into()))
    }

    fn judged(&self, decided: &[Decided]) -> Result<Option<String>, Exit> {
        if decided.is_empty() {
            return Ok(None);
        }
        let named: Vec<_> = decided.iter().enumerate().map(|(place, one)| (format!("new{place}"), one.issue, &one.row)).collect();
        for part in named.chunks(rules::MOST_EDITS) {
            let edits = rules::Edits::read(&rules::joined("check", part))?;
            if let Decision::Refuse(refusal) = rules::set_many(&self.session.copy, &self.session.context, &edits, true)? {
                return Ok(Some(refusal.entries.first().map_or(refusal.reason, |(name, why)| {
                    // A new issue has only the name that it was given above.
                    let new = part.iter().any(|(own, issue, _)| own == name && issue.is_none());
                    format!("{}: {why}", if new { "the new issue" } else { name })
                })));
            }
        }
        Ok(None)
    }
}

impl Commands {
    fn open(&mut self, anew: bool) -> Result<&mut Open, Exit> {
        if anew || self.open.as_ref().is_some_and(|open| open.session.is_outdated()) {
            self.open = None;
        }
        if self.open.is_none() {
            self.open = Some(Open::new(Session::open()?)?);
        }
        Ok(self.open.as_mut().expect("opened above"))
    }

    fn shown(&mut self, anew: bool, filter: &str) -> Result<Shown, Exit> {
        let open = self.open(anew)?;
        // First the stamps: what is stored while we read is then read again.
        open.seen = open.stamps()?;
        open.session.context.now = Time::now()?;
        let s = &open.session;
        let quiet = s.context.now.since(QUIET).map_err(Exit::usage)?;
        let recent = s.context.now.since(RECENT).map_err(Exit::usage)?;
        let (collected, drafts) = (open.decisions.all()?, open.decisions.drafts()?);
        open.desk(|desk, missing| {
            let (chosen, wrong) = match (!filter.is_empty()).then(|| issues::listed(s, &desk.tracker, filter)).transpose() {
                Ok(chosen) => (chosen, None),
                Err(exit) => (None, Some(exit.reason)),
            };
            let issues::Listed { numbers: chosen, is_sorted, words } = chosen.unwrap_or_default();
            let numbers: BTreeSet<u64> = chosen.iter().copied().collect();
            let fits = |issue: &Issue| numbers.contains(&issue.number);
            let is_next = |issue: &Issue| desk.tracker.state(&issue.state).is_some_and(|state| state.category == rules::Category::Unstarted);
            let mut decisions = desk.decisions(&decisions::proposed(s, &desk.tracker)?)?;
            // What was refused has to be decided again, also if the issue asks for nothing any more.
            let listed = |number: &u64| decisions.sections.iter().flat_map(|section| &section.rows).any(|row| row.issue.number == *number);
            let refused = collected.iter().filter(|one| matches!(one.standing, Standing::Refused(_))).filter_map(|one| one.decision.issue);
            let refused: BTreeSet<u64> = refused.filter(|number| !listed(number)).collect();
            if let Some(section) = decisions.sections.first_mut() {
                section.rows.extend(desk.rows(refused)?);
            }
            let milestones = desk.milestones()?;
            let mut work = desk.issues(Issue::is_open, Split::State)?;
            work.sections.extend(Some(desk.closed(recent)?).filter(|section| !section.rows.is_empty()));
            // Asked only if a date is shown, because it can take a process. Without an answer the date alone is shown.
            let planned = desk.all().any(|issue| issue.is_open() && issue.due.is_some());
            let dated = planned || milestones.iter().any(|progress| progress.milestone.closed.is_none() && progress.milestone.due.is_some());
            let today = dated.then(|| issues::planning::today(s, &desk.tracker).ok()).flatten();
            Ok(Shown {
                now: s.context.now,
                decisions,
                claims: desk.claims(quiet)?,
                work,
                next: desk.next(),
                order: desk.issues(is_next, Split::Priority)?,
                sprints: desk.issues(Issue::is_open, Split::Sprint)?,
                fits: desk.issues(fits, Split::State)?,
                found: None,
                by: Sections::default(),
                sectioned: None,
                rank: chosen.iter().enumerate().filter(|_| is_sorted).map(|(place, number)| (*number, place)).collect(),
                words,
                figures: desk.figures(),
                member: s.context.member.clone(),
                milestones,
                loose: desk.loose()?,
                today,
                filter: filter.to_owned(),
                wrong,
                remark: missing.to_owned(),
                options: issues::choosing(s, &desk.tracker),
                tracker: desk.tracker.clone(),
                issues: desk
                    .all()
                    .map(|issue| Known {
                        number: issue.number,
                        title: issue.title.clone(),
                        open: issue.is_open(),
                        state: issue.state.clone(),
                        parent: issue.parent,
                        milestone: issue.milestone,
                        labels: issue.labels.clone(),
                        assignee: issue.assignee.clone(),
                    })
                    .collect(),
                collected,
                drafts,
                editor: editor_name(),
            })
        })
    }
}

/// The program that opens an issue, without its folder and options. Asked once, because it can take a process of Git.
fn editor_name() -> String {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let first = || Some(project::editor().split_whitespace().next()?.rsplit('/').next()?.to_owned());
    NAME.get_or_init(|| first().unwrap_or_default()).clone()
}

impl Source for Commands {
    fn changed(&mut self) -> bool {
        // What cannot be opened is tried again with the next fetch.
        self.open.as_ref().is_some_and(|open| open.stamps().map_or(true, |now| now != open.seen))
    }

    fn load(&mut self, anew: bool, filter: &str) -> Result<Shown, String> {
        self.shown(anew, filter).map_err(|exit| {
            self.open = None;
            exit.reason
        })
    }

    fn issue(&mut self, number: u64) -> Result<Option<Detail>, String> {
        self.open(false).and_then(|open| open.desk(|desk, _| Ok(desk.issue(number)?))).map_err(|exit| exit.reason)
    }

    fn edit(&mut self, number: u64) -> Result<String, String> {
        edit::edit(Edit::by_hand(number)).map_err(|exit| exit.reason)
    }

    fn fetch() -> Result<String, String> {
        let remark = Session::open().and_then(|mut s| s.refresh(Duration::ZERO)).map_err(|exit| exit.reason)?;
        Ok(remark.trim().trim_matches(['(', ')']).to_owned())
    }

    fn decide(&mut self, screen: &str, instead_of: &[u64], decided: &[Decided], texts: &[String]) -> Result<Vec<Collected>, String> {
        let keep = |open: &mut Open| {
            open.check(instead_of, decided)?;
            open.decisions.replace(screen, Time::now()?, instead_of, decided, texts)?;
            Ok(open.decisions.all()?)
        };
        self.open(false).and_then(keep).map_err(|exit| exit.reason)
    }

    fn send(screen: Option<&str>) -> Result<Option<Delivery>, String> {
        let send = |mut s: Session| {
            let decisions = Decisions::open(&s.own, &s.context.member)?;
            bulk::send(&mut s, &decisions, screen)
        };
        Session::open().and_then(send).map_err(|exit| exit.reason)
    }

    fn keep(&mut self, place: &str, text: &str) -> Result<(), String> {
        self.open(false).and_then(|open| Ok(open.decisions.draft(place, text)?)).map_err(|exit| exit.reason)
    }

    fn alike(&mut self, title: &str) -> Vec<u64> {
        const MOST: usize = 3;
        let all = self.open(false).and_then(|open| open.session.copy_all()).unwrap_or_default();
        rules::alike(&all, title, None).iter().take(MOST).map(|one| one.number).collect()
    }

    fn undoable(&mut self, numbers: &[u64]) -> Result<Undoable, String> {
        let look = |open: &mut Open| {
            let (s, mut found) = (&open.session, Undoable { changes: Vec::new(), left: Vec::new() });
            let held = s.runs()?;
            for number in numbers {
                match rules::undo(&s.copy, &s.context, &[*number], &held, &[])? {
                    Decision::Refuse(refusal) => found.left.push((*number, refusal.reason)),
                    Decision::Change(_, undone) | Decision::Nothing(undone) => {
                        let words = |one: &rules::Undone| format!("{} of {}", one.fields.join(", "), super::show::Zone::Local.moment(one.change.0));
                        found.changes.extend(undone.iter().map(|one| (*number, one.change, words(one))));
                    }
                }
            }
            match found.left.first().filter(|_| found.changes.is_empty()) {
                Some((_, why)) => Err(Exit::from(why.clone())),
                None => Ok(found),
            }
        };
        self.open(false).and_then(look).map_err(|exit| exit.reason)
    }

    fn run(order: &Order) -> Result<String, String> {
        let done = match order {
            Order::Undo { changes } => {
                let (issues, only): (Vec<String>, Vec<rules::Moment>) = changes.iter().map(|(issue, change)| (issue.to_string(), *change)).unzip();
                issues::undone(&issues, &only)
            }
            Order::Release { issue, run } => issues::released(&issue.to_string(), Some(run)),
            Order::Ask { issue, text } => questions::asking(&issue.to_string(), text),
            Order::Document { issue, question, path } => decisions::proposing(&issue.to_string(), *question, None, path),
            Order::Milestone { number, edit } => return milestones::planned(*number, edit).map_err(|exit| exit.reason),
        };
        // The screen shows it, and a command that is given again there is a new wish.
        let (out, attempt) = done.map_err(|exit| exit.reason)?;
        attempt.done();
        Ok(out)
    }

    fn commits() -> Evidence {
        let mut found = Evidence::default();
        // Without a Git history there is no evidence of this kind, which is no fault.
        let read = |project: project::Project| {
            let entry = project.trackers.get(project.active()?).ok_or("no tracker")?;
            let beside = commits::Beside::of(&project.root, entry, BTreeSet::new());
            let others = Shared::repositories(&project.local_folder(&entry.key));
            Ok((commits::read_all(&project.root, &entry.key, &others)?.0, beside.elsewhere(None), beside.unmerged()))
        };
        let (all, elsewhere, unmerged) = here().and_then(read).unwrap_or_default();
        found.unmerged = unmerged;
        found.elsewhere = elsewhere.into_iter().map(|(number, one)| (number, one.words())).collect();
        for commit in all {
            for number in commit.issues.keys() {
                let one = Commit {
                    hash: commit.hash.clone(),
                    day: commit.day.clone(),
                    subject: commit.subject.clone(),
                    reverted_by: commit.reverted_by.clone(),
                    repository: commit.repository.clone(),
                    unpushed: commit.unpushed,
                };
                found.commits.entry(*number).or_default().push(one);
            }
        }
        found
    }
}
