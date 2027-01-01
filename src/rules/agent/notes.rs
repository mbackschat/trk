//! Progress of a claimed issue, and what its numbers mean.
use super::{covered, describe};
use crate::{
    rules::{
        Context, Correction, Decision, Issue, Item, Refusal, RunRef, View, decide,
        progress::{Source, deliver},
        refuse,
    },
    storage::Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Progress as an agent enters it, with items by number.
#[derive(Clone, Debug, Default)]
pub struct NoteInput {
    pub issue: u64,
    pub plan: Option<Vec<String>>,
    pub tick: Vec<usize>,
    pub met: Vec<usize>,
    pub text: Option<String>,
    pub next: Option<String>,
    /// The criteria as the agent has seen them, which `met` counts in.
    pub seen: Option<Vec<String>>,
    /// A correction must restore both texts after an interrupted read (CL-27).
    pub uncertain_description: bool,
}

/// Progress as it waits on the machine. Criteria are named by their text, because a person may change their order before it arrives.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Note {
    pub issue: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tick: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub met: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A note with the number it has on its machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waiting {
    pub number: u64,
    pub note: Note,
}

impl Note {
    fn proposed_plan(&self) -> Option<Vec<Item>> {
        self.plan.as_ref().map(|plan| plan.iter().map(|text| Item::new(text.clone(), false)).collect())
    }

    /// Apply only the effects authorized at delivery (NF-04).
    pub fn apply(&self, issue: &mut Issue) {
        let progress = &mut issue.progress;
        if let Some(plan) = self.proposed_plan() {
            progress.plan = plan;
        }
        for item in &self.tick {
            if let Some(item) = progress.plan.get_mut(item.wrapping_sub(1)) {
                item.done = true;
            }
        }
        for criterion in issue.criteria.iter_mut().filter(|c| self.met.contains(&c.text)) {
            criterion.done = true;
        }
        if let Some(text) = &self.text
            && progress.notes.last() != Some(text)
        {
            progress.notes.push(text.clone());
        }
        if let Some(next) = &self.next {
            progress.next.clone_from(next);
        }
    }
}

impl Note {
    /// Reject unreadable input before attempting delivery (ST-13).
    pub fn from_pending(value: Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        let note: Self = serde_json::from_value(value).ok()?;
        (note.issue > 0 && !note.tick.contains(&0) && note != Self { issue: note.issue, ..Self::default() }).then_some(note)
    }

    /// For a run that may no longer write progress.
    pub fn in_words(&self) -> String {
        let mark = |n: usize| if self.tick.contains(&n) { "x" } else { " " };
        let plan =
            self.plan.as_ref().map(|plan| plan.iter().enumerate().map(|(i, t)| format!("[{}]{} {t}", mark(i + 1), i + 1)).collect::<Vec<_>>().join("  "));
        let ticked: Vec<_> =
            self.tick.iter().filter(|_| plan.is_none()).map(|n| self.source.as_ref().and_then(|s| s.step(*n)).unwrap_or_else(|| n.to_string())).collect();
        let named = |name: &str, text: String| Some(text).filter(|t| !t.is_empty()).map(|t| format!("{name}: {t}"));
        [
            self.text.clone(),
            plan.map(|p| if p.is_empty() { "clear plan".to_owned() } else { format!("plan: {p}") }),
            named("done in the plan", ticked.join(", ")),
            named("met", self.met.join(", ")),
            self.next.as_ref().map(|n| if n.is_empty() { "clear next step".to_owned() } else { format!("next: {n}") }),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("; ")
    }
}

/// Checks a note against the state known here, including notes that still wait. Returns what to keep and the issue as it will look.
pub fn note(view: &dyn View, context: &Context, run: &RunRef, waiting: &[Waiting], input: &NoteInput) -> Result<Decision<(Note, Issue)>> {
    let decision = decide(view, context, |work| {
        covered(work, run, input.issue)?;
        if waiting.is_empty() {
            crate::rules::progress::unique_run(work, run)?;
        } else {
            deliver(work, run, waiting)?;
        }
        let clean = |text: &String| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
        let mut note = Note {
            issue: input.issue,
            source: None,
            plan: input.plan.as_ref().map(|plan| plan.iter().filter_map(clean).collect()),
            tick: input.tick.clone(),
            text: input.text.as_ref().and_then(clean),
            next: input.next.as_ref().map(|t| t.trim().to_owned()),
            met: Vec::new(),
        };
        let name = work.name(input.issue);
        let issue = work.issue(input.issue)?;
        if note.plan.is_none()
            && !note.tick.is_empty()
            && waiting.iter().rev().filter(|w| w.note.issue == input.issue).find_map(|w| w.note.same_plan(issue)) == Some(false)
        {
            return refuse(format!(
                "the plan of {name} changed. Check it with trk show {name} --fresh before marking steps: {}",
                numbered(&issue.progress.plan)
            ));
        }
        let steps = note.plan.as_ref().map_or(issue.progress.plan.len(), Vec::len);
        if let Some(wrong) = note.tick.iter().find(|n| **n == 0 || **n > steps) {
            return refuse(match steps {
                0 => format!("{name} has no plan yet. Set one with --plan \"step\" --plan \"step\""),
                _ => format!("the plan of {name} has no item {wrong}: {}", numbered(note.proposed_plan().as_deref().unwrap_or(&issue.progress.plan))),
            });
        }
        note.met = points(issue, &name, &input.met, input.seen.as_deref()).map_err(|mut refusal| {
            if input.uncertain_description && !refusal.shown.is_empty() {
                describe(&mut refusal.reason, &mut refusal.shown, &name, issue);
            }
            refusal
        })?;
        if note == (Note { issue: input.issue, ..Note::default() }) {
            return refuse("nothing to note. Give a text, --plan, --tick, --met or --next");
        }
        note.source = Some(Source::capture(work, run, &note)?);
        let issue = work.issue(input.issue)?;
        note.apply(issue);
        Ok((note, issue.clone()))
    })?;
    // The changes are not stored from here: the note waits on this machine and arrives with `share`.
    Ok(match decision {
        Decision::Change(_, result) => Decision::Nothing(result),
        other => other,
    })
}

/// Show saved marks in both ordinary replies and corrective lists (CL-24).
pub fn numbered(list: &[Item]) -> String {
    saved_marks(list, &[])
}

/// A refusal rolls back marks supplied with finish. Earlier notes still count (CL-32).
pub(super) fn saved_marks(list: &[Item], submitted: &[usize]) -> String {
    list.iter()
        .enumerate()
        .map(|(i, item)| {
            let number = i + 1;
            let mark = if item.done && !submitted.contains(&number) { "x" } else { " " };
            format!("[{mark}]{number} {}", item.text)
        })
        .collect::<Vec<_>>()
        .join("  ")
}

pub fn texts(issue: &Issue) -> Vec<String> {
    issue.criteria.iter().map(|c| c.text.clone()).collect()
}

/// The texts of the criteria with these numbers. They count in the list that the writer has `seen`: somebody may have removed one since, and
/// then the same number means another point.
pub fn points(issue: &Issue, name: &str, numbers: &[usize], seen: Option<&[String]>) -> std::result::Result<Vec<String>, Refusal> {
    if numbers.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(reason) = crate::rules::people::ambiguity(name, &issue.criteria) {
        return Err(reason.into());
    }
    let now = texts(issue);
    if let Some(previous) = seen
        && crate::rules::people::duplicate(previous.iter().map(String::as_str)).is_some()
    {
        let reason = format!("the earlier order of {name} had a repeated criterion. Check this order: {}", numbered(&issue.criteria));
        return Err(Refusal { shown: vec![Correction::Criteria(issue.number, now)], ..reason.into() });
    }
    let text = |number: &usize| match seen.unwrap_or_default().get(number.wrapping_sub(1)) {
        _ if now.is_empty() => Err(format!("{name} has no \"done when\" points, so leave out --met")),
        Some(text) if now.contains(text) => Ok(text.clone()),
        Some(text) => Err(format!("number {number} was \"{text}\" when you saw {name}, and that is gone: {}", numbered(&issue.criteria))),
        None if *number > 0 && *number <= now.len() => {
            Err(format!("number {number} was not in the list you saw for {name}. Check this order: {}", numbered(&issue.criteria)))
        }
        None => Err(format!("{name} has no number {number}: {}", numbered(&issue.criteria))),
    };
    numbers
        .iter()
        .map(text)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|reason| Refusal { shown: vec![Correction::Criteria(issue.number, now)], ..reason.into() })
}

/// Stores the waiting notes of a run. Notes of a run that lost its claim become a comment.
pub fn share(view: &dyn View, context: &Context, run: &RunRef, waiting: &[Waiting]) -> Result<Decision<()>> {
    decide(view, context, |work| deliver(work, run, waiting))
}
