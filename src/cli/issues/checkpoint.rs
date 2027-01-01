//! Explicit confirmation of a local progress selection (NF-01 through NF-04).

use super::{Exit, Session, handover::validated};
use crate::{
    cli::session::here,
    rules::{NoteInput, progress::Outcome},
    tracker::{self, Checkpoint, Pending, Shared},
};
use std::fmt::Write;

const EMPTY: &str = "No pending notes\n";

pub(crate) fn flush() -> Result<String, Exit> {
    let project = here()?;
    let name = project.active()?.to_owned();
    let entry = project.trackers.get(&name).ok_or_else(|| format!("unknown tracker {name}"))?;
    // Opening a session can already consult the backend or ask Git for a default member.
    let own = project.local_folder(&entry.key);
    let quiet = Pending::quiet(&own, None)? && Shared::last(&own).map_or(Ok(true), |folder| Pending::quiet(&folder, None))?;
    if quiet && Shared::is_settled(&own, &entry.settings) {
        return Ok(EMPTY.to_owned() + &Shared::left_behind(&own).map_or_else(String::new, |why| why + "\n"));
    }
    let mut s = Session::of(project, &name)?;
    deliver(&mut s, None)
}

pub(super) fn unsaved(mut error: Exit) -> Exit {
    if error.code != 2 {
        error.reason = format!("note not saved by this call. {}", error.reason);
    }
    error
}

fn intent(s: &Session, input: Option<&NoteInput>) -> String {
    let note = input.map(|NoteInput { issue, plan, tick, met, text, next, seen: _, uncertain_description: _ }| {
        (&s.context.member, &s.context.agent, issue, plan, tick, met, text, next)
    });
    tracker::digest(&("checkpoint-v1", &s.name, &s.entry.key, None::<&str>, note))
}

pub(super) fn deliver(s: &mut Session, input: Option<NoteInput>) -> Result<String, Exit> {
    let combined = input.is_some();
    let before = |error| if combined { unsaved(error) } else { error };
    let key = intent(s, input.as_ref());
    let _guard = s.pending.checkpoint_lock().map_err(Exit::from).map_err(before)?;
    let checkpoint = if let Some(prior) = s.pending.checkpoint(&key, None).map_err(Exit::from).map_err(before)? {
        prior
    } else {
        let prepared = if let Some(input) = input {
            let (held, note, _) = validated(s, input, false).map_err(unsaved)?;
            Some((held, serde_json::to_value(note).expect("serializable note")))
        } else {
            None
        };
        let only = prepared.as_ref().map(|(held, _)| held.run.as_str());
        let append = prepared.as_ref().map(|(held, note)| (held, note));
        let stored = s.pending.freeze(&key, None, append, || s.queued_for(only)).map_err(before)?;
        let Some(stored) = stored else { return Ok(EMPTY.to_owned() + &Shared::left_behind(&s.own).map_or_else(String::new, |why| why + "\n")) };
        stored
    };
    confirm(s, &checkpoint, combined).map_err(|mut error| {
        let saved = if combined { "Saved locally. " } else { "" };
        error.reason = if error.code == 3 {
            format!("{saved}Delivery unconfirmed. Repeat this command")
        } else {
            format!(
                "{saved}Delivery refused. {}. Keep this clone and repeat the original command after resolving the problem",
                error.reason.trim_end_matches('.')
            )
        };
        error
    })
}

fn confirm(s: &mut Session, checkpoint: &Checkpoint, combined: bool) -> Result<String, Exit> {
    let missing = s.pending.acknowledged(checkpoint)?;
    let results = s.send_notes(&checkpoint.groups, &missing)?;
    let reply = summary(s, &results, combined);
    s.checkpoint_reply(checkpoint, reply)
}

fn summary(s: &Session, results: &[Outcome], combined: bool) -> String {
    let mut out = String::new();
    if combined {
        let note = results.last().expect("a combined checkpoint always includes its own note");
        let mut parts = Vec::new();
        if let Some((met, total)) = note.plan {
            parts.push(format!("plan {met}/{total}"));
        }
        if let Some((met, total)) = note.criteria {
            parts.push(format!("done when {met}/{total}"));
        }
        if parts.is_empty() {
            parts.push("noted".into());
        }
        let _ = write!(out, "{} {}, ", s.issue_name(note.issue), parts.join(", "));
    }
    if !combined || results.len() > 1 {
        let _ = write!(out, "{} ", results.len());
    }
    out.push_str("confirmed");
    let mut reported = std::collections::BTreeSet::new();
    for result in results {
        if let Some(skipped) = &result.skipped
            && reported.insert((result.issue, skipped))
        {
            let _ = write!(out, ", {} saved as comment, {skipped} skipped", s.issue_name(result.issue));
        }
    }
    out.push('\n');
    out
}
