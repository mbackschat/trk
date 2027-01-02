//! Stable identities for interrupted CLI commands. See CL-31 and ST-12.

use crate::{
    rules::{Edit, MilestoneEdit, Moment, New, Reply, Voice},
    tracker::AttemptKey,
};
use serde_json::{Map, Value, json};

// Destructuring is exhaustive so that a new option needs an explicit compatibility decision.
// Only these original fields participate in the installed client's legacy lookup, in this order.
macro_rules! delta {
    ($value:ident, $ty:ident { $($field:ident),+ $(,)? } $(, $extra:ident)* $(; $ignored:ident)*) => {{
        let $ty { $($field,)* $($extra,)* $($ignored: _,)* } = $value;
        let empty = $ty::default();
        let mut changed = Map::new();
        $(
            if $field != &empty.$field {
                changed.insert(stringify!($field).to_owned(), json!($field));
            }
        )*
        $(
            if $extra != &empty.$extra {
                changed.insert(stringify!($extra).to_owned(),json!($extra));
            }
        )*
        let legacy = [$(format!("{}: {:?}", stringify!($field), $field)),*].join(", ");
        (Value::Object(changed), format!("{} {{ {legacy} }}", stringify!($ty)))
    }};
}

fn fields(edit: &Edit) -> (Value, String) {
    delta!(
        edit,
        Edit {
            title,
            description,
            criteria,
            add_criteria,
            remove_criteria,
            marks,
            points,
            state,
            priority,
            assignee,
            add_labels,
            remove_labels,
            milestone,
            parent,
            batch,
            blocked_by,
            not_blocked_by,
            blocks,
            not_blocks,
            relates,
            not_relates,
            duplicate_of,
            links,
            passage,
            restore,
            base,
        },
        replace_labels,
        not_links,
        not_duplicate,
        was,
        despite,
        estimate,
        due,
        confirm,
        template,
        lead,
        files,
        names,
        not_names,
        snooze,
        comment,
        project,
        sprint,
        place;
        // Who asks is no part of what is asked.
        held;
        by_rule
    )
}

/// A comment that brings files along or refers to another one.
pub fn comment_with(number: u64, text: &str, remark: &crate::rules::Remark, files: &crate::rules::FileEdit, by: &str) -> AttemptKey {
    let crate::rules::Remark { to, edit, open, on, read: _ } = remark;
    let mut words = vec![json!("comment"), json!(number), json!(text), json!(files)];
    if !remark.is_plain() {
        words.push(json!([to, edit, open, on]));
    }
    AttemptKey::v1(by, json!(words), None)
}

pub fn undo(numbers: &[u64], only: &[Moment], by: &str) -> AttemptKey {
    // Without it, and with one, the words stay as earlier versions have written them.
    let words = match only {
        [] => json!(["undo", numbers]),
        [only] => json!(["undo", numbers, only]),
        several => json!(["undo", numbers, several]),
    };
    AttemptKey::v1(by, words, None)
}

/// What a new issue gets, apart from its title and sub-issues.
fn wishes(New { id: _, title: _, children: _, batch: _, from, every, edit }: &New) -> (Value, String) {
    let (mut changes, old) = fields(edit);
    if let Some(source) = from {
        changes["from_comment"] = json!(source);
    }
    if let Some(every) = every {
        changes["every"] = json!(every);
    }
    (changes, old)
}

/// The claim belongs to one session, so the same words of another one are another wish.
pub fn create_and_claim(new: &New, by: &str, session: Option<&str>) -> AttemptKey {
    AttemptKey::v1(by, json!(["new-claim", new.title, wishes(new).0, session]), None)
}

pub fn create(new: &New, by: &str) -> AttemptKey {
    let (changes, old) = wishes(new);
    let New { title, children, batch, .. } = new;
    let command = if *batch { "batch" } else { "new" };
    let legacy = format!("New {{ id: \"\", title: {title:?}, children: {children:?}, batch: {batch}, edit: {old} }} {by}");
    AttemptKey::v1(by, json!([command, title, children, changes]), Some(&legacy))
}

pub fn set(numbers: &[u64], edit: &Edit, by: &str) -> AttemptKey {
    let (changes, old) = fields(edit);
    let legacy = (edit.replace_labels.is_none() && edit.not_links.is_empty()).then(|| format!("set {numbers:?} {old} {by}"));
    AttemptKey::v1(by, json!(["set", numbers, changes]), legacy.as_deref())
}

pub fn edit(number: u64, edit: &Edit, by: &str) -> AttemptKey {
    let (changes, old) = fields(edit);
    let key = AttemptKey::v1(by, json!(["edit", number, changes]), Some(&format!("edit {number} {old} {by}")));
    if edit.base.is_some() { key.for_draft() } else { key }
}

pub fn milestone(number: u64, edit: &MilestoneEdit, by: &str) -> AttemptKey {
    let (changes, old) = delta!(edit, MilestoneEdit { title, description, closed }, due, before, archived, removed, project, propose, evidence);
    // Earlier versions did not know the others, so one of their attempts cannot have meant this.
    let before = MilestoneEdit { due: None, before: None, archived: None, removed: None, project: None, propose: None, evidence: None, ..edit.clone() };
    let legacy = (before == *edit).then(|| format!("milestone {number} {old} {by}"));
    AttemptKey::v1(by, json!(["milestone", number, changes]), legacy.as_deref())
}

/// `anywhere` means that the queue of the repository was switched off for this claim.
pub fn next(number: Option<u64>, take_over: bool, by: &str, session: Option<String>, scope: &crate::rules::LabelScope, anywhere: bool) -> AttemptKey {
    if scope.restricted() {
        return AttemptKey::v1(by, json!(["next", number, take_over, session, scope]), None);
    }
    if anywhere {
        return AttemptKey::v1(by, json!(["next", number, take_over, session, "anywhere"]), None);
    }
    let which = number.map_or_else(|| "Next".to_owned(), |n| format!("Number({n})"));
    let legacy = format!("next {which} {take_over} {by} {session:?}");
    AttemptKey::v1(by, json!(["next", number, take_over, session]), Some(&legacy))
}

/// Another summary is another handover. The session belongs to it, because only the same one goes on with the claim.
pub fn finish_and_claim((numbers, summary, wanted): (&[u64], &str, Option<u64>), by: &str, session: Option<String>) -> AttemptKey {
    AttemptKey::v1(by, json!(["finish-next", numbers, summary, session, wanted]), None)
}

pub fn ask(number: u64, text: &str, blocking: bool, told: Option<&str>, by: &str) -> AttemptKey {
    if let Some(told) = told {
        return AttemptKey::v1(by, json!(["ask-told", number, text, told]), None);
    }
    // The last place once named somebody else's claim. Without it, an interrupted question of an earlier version would be asked twice.
    AttemptKey::v1(by, json!(["ask", number, text, blocking, null]), None)
}

pub fn answer_question(number: u64, position: usize, reply: &Reply, by: &str) -> AttemptKey {
    let command = match reply.voice {
        Voice::Own => "answer-question",
        Voice::Told => "answer-question-told",
        Voice::Confirm => "answer-question-confirmed",
    };
    AttemptKey::v1(by, json!([command, number, position, reply.revise, reply.text]), None)
}

pub fn single(command: &str, number: u64, text: Option<&str>, by: &str, name: &str) -> AttemptKey {
    let legacy = format!("{command} {number} {} {by}", text.unwrap_or_default());
    let key = AttemptKey::v1(by, json!([command, number, text]), Some(&legacy));
    // CL-31. The old key joined text and actor with an unescaped space. Either field could have supplied the extra word.
    if text.is_some_and(|t| t.contains(' ') || by.contains(' ')) {
        let detail = if command == "release" { "--history" } else { "--comments" };
        return key.refuse_previous(format!(
            "an older client joined the input and author ambiguously. Check trk show {name} {detail} --fresh before deciding on a new change"
        ));
    }
    key
}
