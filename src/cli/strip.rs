//! The strip with the current issues that the add-ons in `integrations` draw at the prompt of an agent. Its words are put together here, so
//! that an add-on only draws them and all agents show the same.
use super::{Exit, issues, session::Session};
use crate::rules::{self, Issue, Tracker, state};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const MOST: usize = 5;
/// The stages in the order of the strip, with their sign and how the heading and the rest call them.
const STAGES: [(&str, &str, &str); 5] =
    [("asked", "!", "waiting for you"), ("working", "◼", "in progress"), ("open", "◻", "open"), ("review", "◆", "in review"), ("finished", "✔", "done")];
const ASKED: usize = 0;
const WORKING: usize = 1;
const OPEN: usize = 2;
/// Handed over. For the agent that is finished, and for a person it is not done (the owner asked about 73 of 74 done, 2027-01-02).
const REVIEW: usize = 3;
const DONE: usize = 4;

/// What the session works on and, with a view, its open issues as well. It reads only the copy in this clone: a display must not become a
/// request to the server.
pub fn strip(view: Option<&str>) -> Result<String, Exit> {
    let s = Session::open()?;
    s.offline()?;
    s.snapshot(|tracker| {
        let own = s.session_issues(&tracker)?;
        // A mistyped view must not hide what the session works on.
        let words = view.filter(|name| !name.trim().is_empty() && !name.contains(['"', '\\'])).map(|name| format!("--view \"{name}\""));
        let viewed = words.and_then(|words| issues::listed(&s, &tracker, &words).ok()).map(|listed| listed.numbers).unwrap_or_default();
        let all = s.copy_all()?;
        let fits = |i: &Issue| own.contains(&i.number) || viewed.contains(&i.number) && i.state != state::BACKLOG;
        let stage = |i: &Issue| match rules::stage(&tracker, i) {
            "finished" if i.is_open() => REVIEW,
            key => STAGES.iter().position(|(one, ..)| *one == key).unwrap_or(OPEN),
        };
        let mut shown: Vec<(usize, &Issue)> = all.iter().filter(|i| fits(i)).map(|i| (stage(i), i)).collect();
        // What was finished last is what somebody looks for, and the rest in the order of the numbers.
        let late = |i: &Issue| std::cmp::Reverse(i.completed.or(i.canceled).unwrap_or(i.updated));
        shown.sort_by_key(|(stage, issue)| (*stage, (*stage >= REVIEW).then(|| late(issue)), issue.number));
        let whose = if viewed.is_empty() { "this session".to_owned() } else { format!("this session and {}", view.unwrap_or_default().trim()) };
        Ok(draw(&tracker, &all, &shown, &whose).to_string())
    })
}

fn draw(tracker: &Tracker, all: &[Issue], shown: &[(usize, &Issue)], whose: &str) -> Value {
    let named = |stage: usize| shown.iter().filter(move |(its, _)| *its == stage).map(|(_, issue)| tracker.name(issue.number)).collect::<Vec<_>>();
    // A list of finished work only would stay for the rest of the session and look like something to do.
    if shown.iter().all(|(stage, _)| *stage >= REVIEW) {
        return json!({"heading": null, "lines": [], "more": null, "working": []});
    }
    let lines: Vec<_> = shown.iter().take(MOST).map(|(stage, issue)| json!({"stage": STAGES[*stage].0, "text": line(tracker, shown, *stage, issue)})).collect();
    json!({"heading": heading(tracker, all, shown, &named(ASKED), whose), "lines": lines, "more": more(shown), "working": named(WORKING)})
}

/// A bare number made a person ask what it was (2026-12-31), so it begins with the name of what waits, and says whose issues it counts.
fn heading(tracker: &Tracker, all: &[Issue], shown: &[(usize, &Issue)], asked: &[String], whose: &str) -> String {
    let count = |stage| shown.iter().filter(|(its, _)| *its == stage).count();
    let mut parts = vec!["trk".to_owned()];
    match asked {
        [] => {}
        [one] => parts.push(format!("{one} waits for you")),
        [first, others @ ..] => parts.push(format!("{first} and {} more wait for you", others.len())),
    }
    let counted: Vec<_> = (WORKING..=DONE).filter(|stage| count(*stage) > 0).map(|stage| format!("{} {}", count(stage), STAGES[stage].2)).collect();
    parts.extend((!counted.is_empty()).then(|| format!("{whose}: {}", counted.join(", "))));
    // That of a finished issue would only distract from the one that is worked on.
    let mut milestones = BTreeMap::new();
    for milestone in shown.iter().filter(|(stage, _)| *stage < REVIEW).filter_map(|(_, issue)| tracker.milestone(issue.milestone?)) {
        milestones.entry(milestone.number).or_insert(milestone);
    }
    let progress: Vec<_> = milestones
        .values()
        .map(|milestone| {
            let (done, issues) = rules::milestone_progress(tracker, all, milestone.number);
            let title = if milestones.len() == 1 { format!(" {}", milestone.title) } else { String::new() };
            format!("{} {done}/{issues}{title}", milestone.name())
        })
        .collect();
    parts.extend((!progress.is_empty()).then(|| progress.join(", ")));
    parts.join(" · ")
}

fn line(tracker: &Tracker, shown: &[(usize, &Issue)], stage: usize, issue: &Issue) -> String {
    let unfinished = |number: &&u64| shown.iter().any(|(stage, other)| *stage < REVIEW && other.number == **number);
    let blockers: Vec<_> = issue.blocked_by.iter().filter(unfinished).map(|number| tracker.name(*number)).collect();
    let waits = if stage == OPEN && !blockers.is_empty() { format!(" › waits for {}", blockers.join(", ")) } else { String::new() };
    format!("{} {} {}{waits}", STAGES[stage].1, tracker.name(issue.number), issue.title)
}

/// What has no line of its own, by its stage.
fn more(shown: &[(usize, &Issue)]) -> Option<String> {
    let rest = shown.get(MOST..).filter(|rest| !rest.is_empty())?;
    let count = |stage| rest.iter().filter(|(its, _)| *its == stage).count();
    let kinds: Vec<_> = (0..STAGES.len()).filter(|stage| count(*stage) > 0).map(|stage| format!("{} {}", count(stage), STAGES[stage].2)).collect();
    Some(if kinds.len() > 1 { format!("… +{} issues ({})", rest.len(), kinds.join(", ")) } else { format!("… +{}", kinds[0]) })
}
