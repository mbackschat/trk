//! Closing parents and sub-issues with each other, as far as a project wants it, `docs/specs/issues.md#closing-a-family`.
use super::{Rule, refuse, work::Work};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Both are off until a person turns them on. A batch has rules of its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Families {
    /// The last open sub-issue closes its parent.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub close_parents: bool,
    /// A parent that is done closes what is open below it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub close_children: bool,
    /// Not even a person accepts work with open points.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strict: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Families {
    pub(super) fn is_usual(&self) -> bool {
        *self == Self::default()
    }
}

/// Closes what follows from the issues that this change has closed. `strict` refuses the whole change if something below still needs somebody.
/// Without it, as when an undo closes a parent again, that stays open and the parent says so.
pub(super) fn settle(work: &mut Work, strict: bool) -> Rule<()> {
    if work.tracker.families.is_usual() {
        return Ok(());
    }
    let mut closed = work.just_closed();
    while let Some(number) = closed.pop() {
        let issue = work.issue(number)?.clone();
        if work.tracker.families.close_children && issue.completed.is_some() && !issue.batch {
            work.children(number)?;
            let below = work.open_children(number);
            let mut reasons = Vec::new();
            for child in &below {
                reasons.extend(needed(work, *child, &below)?);
            }
            if reasons.is_empty() {
                for child in below {
                    work.close_after(child, true, number)?;
                    closed.push(child);
                }
            } else if strict {
                return refuse(format!("{} is not closed with what is below it: {}", work.name(number), reasons.join(". ")));
            } else {
                let text = format!("This is done, but what is below it stays open: {}.", reasons.join(". "));
                if !work.has_comment(number, &text)? {
                    work.comment(number, &text)?;
                }
            }
        }
        let Some(parent) = issue.parent.filter(|_| work.tracker.families.close_parents) else { continue };
        // A missing parent is damage for trk doctor, and no reason to keep finished work open.
        if !work.exists(parent)? || !work.issue(parent)?.is_open() || work.issue(parent)?.batch {
            continue;
        }
        let children = work.children(parent)?;
        // Its own points, questions and claim are not settled by those below it. Then it waits for somebody as an ordinary issue.
        if !work.open_children(parent).is_empty() || needed(work, parent, &[])?.is_some() {
            continue;
        }
        let mut done = false;
        for child in children {
            done |= work.issue(child)?.completed.is_some();
        }
        work.close_after(parent, done, number)?;
        closed.push(parent);
    }
    Ok(())
}

/// Why somebody still has to look at an open issue. `together` close in the same step.
fn needed(work: &mut Work, number: u64, together: &[u64]) -> Rule<Option<String>> {
    let name = work.name(number);
    let issue = work.issue(number)?.clone();
    if let Some(run) = issue.run() {
        return Ok(Some(format!("{} works on {name}", run.member)));
    }
    if issue.criteria.iter().any(|point| !point.done) || !super::common::open(work, number)?.is_empty() {
        return Ok(Some(format!("{name} has \"done when\" points that are not met")));
    }
    if work.context.agent.is_some() && !super::acceptance::marks(work, number)?.is_empty() {
        return Ok(Some(format!("only a person accepts {name}")));
    }
    if let Some(question) = issue.blocking_question() {
        return Ok(Some(super::Obstacle::Question(question).text(&work.tracker, number, usize::MAX)));
    }
    if issue.batch {
        let parts = work.unfinished_children(number)?;
        if !parts.is_empty() {
            return Ok(Some(format!("batch {name} still has {}", work.names(parts))));
        }
    }
    for blocker in issue.blocked_by {
        if !together.contains(&blocker) && work.exists(blocker)? && work.issue(blocker)?.is_open() {
            return Ok(Some(format!("{name} waits for {}", work.name(blocker))));
        }
    }
    Ok(None)
}
