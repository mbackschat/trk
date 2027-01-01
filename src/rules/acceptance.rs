//! What an agent cannot call done by itself, `docs/specs/issues.md#accepting-work`.
//!
//! Every change passes here, so neither another command nor a plan, an import or an undo is a way around it. People are only told.
use super::{Category, Rule, refuse, state, work::Work};
use std::collections::BTreeSet;

/// The labels that leave the acceptance of an issue to a person, as people read them.
pub(super) fn marks(work: &mut Work, number: u64) -> Rule<BTreeSet<String>> {
    let mut labels = work.issue(number)?.labels.clone();
    if work.issue(number)?.batch {
        // Accepting a batch accepts what is in it.
        for part in work.children(number)? {
            labels.extend(work.issue(part)?.labels.clone());
        }
    }
    let marked = labels.iter().filter(|key| work.tracker.label_info(key).is_some_and(|info| info.accepted_by_person));
    Ok(marked.map(|key| work.tracker.label_name(key).to_owned()).collect())
}

pub(super) fn check(work: &mut Work) -> Rule<()> {
    if work.context.agent.is_none() {
        return Ok(());
    }
    for number in work.edited() {
        let before = work.before(number).expect("it was edited").clone();
        let now = work.issue(number)?.clone();
        let name = work.name(number);
        let is_mark = |key: &&String| work.tracker.label_info(key).is_some_and(|info| info.accepted_by_person);
        if let Some(lost) = before.labels.difference(&now.labels).find(is_mark) {
            return refuse(format!(
                "only a person takes the label {} from {name}, because it says that only a person accepts it",
                work.tracker.label_name(lost)
            ));
        }
        let done = before.is_open() && work.category(&now.state)? == Category::Completed;
        // What is in Merging was accepted before, and nobody gets there without the same check.
        let accepted = (done && before.state != state::MERGING) || (now.state == state::MERGING && before.state != state::MERGING);
        let batch = now.parent.filter(|batch| work.before(*batch).is_some_and(|b| b.batch && b.is_open()) && !work.is_open(*batch));
        if accepted
            && batch.is_none()
            && let Some(mark) = marks(work, number)?.first()
        {
            return refuse(format!(
                "only a person accepts {name}, because of its label {mark}. Leave it in {} for them",
                work.tracker.state_name(state::REVIEW)
            ));
        }
        if done && now.duplicate_of.is_none() {
            work.children(number)?;
            let open = work.open_children(number);
            if !open.is_empty() {
                return refuse(format!(
                    "{name} still has open parts: {}. Finish them first, or take out what does not belong to it: trk set ID --parent none. Only a person closes it as it is",
                    work.names(open)
                ));
            }
        }
    }
    Ok(())
}
