//! What needs somebody today, `docs/specs/cli.md#what-needs-somebody`. Not what has gone well or badly so far, which is for `trk stats`.
use super::{Actor, Category, Context, Issue, Proposed, Time, View, decide::items, entered, overview::observe, records::state, work::Work};
use crate::storage::Result;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub const KINDS: [(&str, &str); 7] = [
    ("overdue", "overdue"),
    ("waiting", "waiting for a person"),
    ("abandoned", "claimed or in progress, but nothing happens"),
    ("blocked", "blocked"),
    ("unsupplied", "going on without a canceled prerequisite"),
    ("unowned", "in progress without an assignee"),
    ("unchecked", "planned without \"done when\" points"),
];

#[derive(Debug, PartialEq, Serialize)]
pub struct Finding {
    /// The first of [`KINDS`].
    pub kind: &'static str,
    #[serde(skip)]
    pub number: u64,
    pub name: String,
    pub title: String,
    pub detail: String,
    /// In its state.
    pub seconds: Option<u64>,
}

#[derive(Default, Serialize)]
pub struct Problems {
    /// Of these open issues. Those in Backlog count only if somebody has asked something there.
    pub looked_at: usize,
    /// Each counted once, however much there is to say about it.
    pub issues: usize,
    pub findings: Vec<Finding>,
    /// Who has how many issues in progress and in review.
    pub people: BTreeMap<String, BTreeMap<String, usize>>,
    /// Where the issues that need something belong.
    pub milestones: BTreeMap<String, usize>,
    pub labels: BTreeMap<String, usize>,
}

/// `since` is the instant before which something counts as abandoned, `today` the day it is for this tracker.
pub fn problems(view: &dyn View, context: &Context, since: Time, today: &str, proposed: &[Proposed], wanted: impl Fn(&Issue) -> bool) -> Result<Problems> {
    observe(view, context, |work| {
        let waiting = items(work, proposed, &wanted)?;
        // What nobody has planned needs nobody, unless somebody has to decide whether to plan it.
        let idle: BTreeSet<_> =
            work.tracker.states.iter().filter(|s| s.category == Category::Backlog && s.actor != Actor::Person).map(|s| s.key.clone()).collect();
        let planned = |issue: &Issue| !idle.contains(&issue.state);
        let numbers: Vec<_> = work.open()?.iter().filter(|(_, i)| planned(i) && wanted(i)).map(|(n, _)| *n).collect();
        let mut looked: BTreeSet<_> = numbers.iter().copied().collect();
        looked.extend(waiting.iter().map(|item| item.issue).filter(|n| work.is_open(*n)));
        let mut found = Problems { looked_at: looked.len(), ..Problems::default() };
        for item in waiting {
            let detail = item.detail(&work.tracker);
            found.findings.push(Finding { kind: "waiting", number: item.issue, name: item.name, title: item.text, detail, seconds: item.seconds });
        }
        for (number, title, event) in super::milestones::to_close(work.view, &work.tracker, &wanted)? {
            let (detail, seconds) = (format!("{} proposes to close it", event.by), Some(context.now.0.saturating_sub(event.at.0)));
            found.findings.push(Finding { kind: "waiting", number: 0, name: format!("M{number}"), title, detail, seconds });
        }
        for number in numbers {
            let issue = work.issue(number)?.clone();
            let mut add = |kind: &'static str, detail: String| {
                let seconds = entered(&issue).map(|at| context.now.0.saturating_sub(at.0));
                found.findings.push(Finding { kind, number, name: work.name(number), title: issue.title.clone(), detail, seconds });
            };
            let category = work.category(&issue.state)?;
            if super::overdue(&issue, today) {
                add("overdue", super::due(&issue, today).unwrap_or_default());
            }
            if let Some(why) = quiet(work, context, since, &issue).map(|quiet| quiet.text(&issue)) {
                // Whoever takes it over has to find out everything again.
                add("abandoned", if issue.progress.is_empty() { format!("{why}, without a plan or notes") } else { why });
            }
            if category == Category::Started && issue.assignee.is_none() {
                add("unowned", work.tracker.state_name(&issue.state).to_owned());
            }
            if category == Category::Unstarted && issue.criteria.is_empty() && !issue.batch {
                add("unchecked", work.tracker.state_name(&issue.state).to_owned());
            }
            if category == Category::Started {
                if let Some(person) = &issue.assignee {
                    *found.people.entry(person.clone()).or_default().entry(work.tracker.state_name(&issue.state).to_owned()).or_default() += 1;
                }
                continue;
            }
            let (mut waits, mut gone) = (Vec::new(), Vec::new());
            for blocker in &issue.blocked_by {
                let name = work.name(*blocker);
                if !work.exists(*blocker)? {
                    waits.push(format!("{name}, which does not exist"));
                    continue;
                }
                let other = work.issue(*blocker)?.clone();
                let state = work.tracker.state_name(&other.state);
                if other.is_open() {
                    waits.push(format!("{name} {state}{}", if idle.contains(&other.state) { ", which nobody has planned" } else { "" }));
                } else if other.completed.is_none() && other.duplicate_of.is_none() {
                    gone.push(format!("{name} {state}"));
                }
            }
            for (kind, names) in [("blocked", waits), ("unsupplied", gone)] {
                if !names.is_empty() {
                    let seconds = entered(&issue).map(|at| context.now.0.saturating_sub(at.0));
                    let detail = format!("{} {}", if kind == "blocked" { "waits for" } else { "was to wait for" }, names.join(", "));
                    found.findings.push(Finding { kind, number, name: work.name(number), title: issue.title.clone(), detail, seconds });
                }
            }
        }
        let place = |f: &Finding| KINDS.iter().position(|(kind, _)| *kind == f.kind);
        // Longest first, because that is what somebody looks for here. What waits for a person has its own order already.
        found.findings.sort_by_key(|f| (place(f), (f.kind != "waiting").then_some((std::cmp::Reverse(f.seconds), f.number))));
        let numbers: BTreeSet<_> = found.findings.iter().map(|f| f.number).filter(|n| work.is_open(*n)).collect();
        found.issues = numbers.len();
        for number in numbers {
            let (milestone, labels) = (work.issue(number)?.milestone, work.issue(number)?.labels.clone());
            let labels: Vec<_> = work.tracker.label_names(&labels).into_iter().map(str::to_owned).collect();
            *found.milestones.entry(milestone.map_or("none".into(), |m| format!("M{m}"))).or_default() += 1;
            labels.into_iter().for_each(|label| *found.labels.entry(label).or_default() += 1);
        }
        Ok(found)
    })
}

/// The same for each issue that somebody holds, without everything else that a report needs.
pub fn quiet_claims(view: &dyn View, context: &Context, since: Time) -> Result<BTreeMap<u64, Quiet>> {
    observe(view, context, |work| {
        let open: Vec<Issue> = work.open()?.into_values().cloned().collect();
        Ok(open.iter().filter_map(|issue| Some((issue.number, quiet(work, context, since, issue)?))).collect())
    })
}

/// Why nothing seems to happen although it is in progress.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quiet {
    Unclaimed,
    PastDeadline,
    /// Whoever holds it has stored nothing for this many hours.
    Hours(u64),
}

impl Quiet {
    fn text(self, issue: &Issue) -> String {
        let holder = issue.run().map_or_else(String::new, |run| format!("{} on {}", run.member, run.machine));
        match self {
            Self::Unclaimed => "nobody has claimed it".into(),
            Self::PastDeadline => format!("{holder} has passed its deadline"),
            Self::Hours(hours) => format!("{holder} has stored nothing for {hours}h"),
        }
    }
}

fn quiet(work: &Work, context: &Context, since: Time, issue: &Issue) -> Option<Quiet> {
    if issue.state != state::IN_PROGRESS {
        return None;
    }
    // The parts of a batch have no run of their own.
    let Some(run) = issue.run() else {
        let part = issue.parent.is_some_and(|p| work.is_open(p));
        return (!part).then_some(Quiet::Unclaimed);
    };
    if run.deadline.is_some_and(|at| at < context.now) {
        return Some(Quiet::PastDeadline);
    }
    (issue.updated < since).then(|| Quiet::Hours(context.now.0.saturating_sub(issue.updated.0) / 3600))
}
