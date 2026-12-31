//! Files attached to an issue, `docs/specs/issues.md#attachments`. An issue names each content by its digest and never holds it.
use super::{Issue, Rule, Time, View, refuse, work::Work};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attachment {
    /// A1, A2 and so on. Never given again in its issue, also after a removal, so that a reference cannot get another target.
    pub id: String,
    pub name: String,
    /// The media type.
    #[serde(rename = "type")]
    pub kind: String,
    pub size: u64,
    pub sha256: String,
    pub at: Time,
    pub by: String,
    /// What it is on the duplicate it came from, like 17/A1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<Time>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A file as its author hands it in.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NewFile {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub size: u64,
    pub sha256: String,
}

/// By ID. Restoring needs the content, which the caller has to look for.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct FileEdit {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<NewFile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub restore: Vec<String>,
}

pub static NO_FILES: FileEdit = FileEdit { add: Vec::new(), remove: Vec::new(), restore: Vec::new() };

impl super::Tracker {
    /// Whether there has ever been one.
    pub fn has_attachments(&self) -> bool {
        self.policy.as_ref().is_some_and(|policy| policy.attachments)
    }
}

impl Issue {
    /// Those that nobody has removed.
    pub fn files(&self) -> impl Iterator<Item = &Attachment> {
        self.attachments.iter().filter(|a| a.removed.is_none())
    }

    /// Also without regard to case, and with a word on what there is.
    pub fn file(&self, id: &str) -> Result<&Attachment, String> {
        self.attachments.iter().find(|a| a.id.eq_ignore_ascii_case(id)).ok_or_else(|| {
            let known: Vec<_> = self.files().map(|a| format!("{} {}", a.id, a.name)).collect();
            format!("there is no attachment {id}. Attached: {}", if known.is_empty() { "nothing".into() } else { known.join(", ") })
        })
    }

    /// What a change has done to them, for the history. The metadata itself stays on the issue.
    pub(super) fn file_ids(&self) -> Vec<String> {
        self.files().map(|a| format!("{} {}", a.id, a.name)).collect()
    }
}

/// The contents that issues still need.
pub fn needed(view: &dyn View) -> crate::storage::Result<BTreeSet<String>> {
    let live = |row: &Value| -> Vec<String> {
        let list = row["attachments"].as_array().into_iter().flatten();
        list.filter(|a| a["removed"].is_null()).filter_map(|a| a["sha256"].as_str()).map(str::to_owned).collect()
    };
    Ok(view.all_issues()?.iter().flat_map(live).collect())
}

pub(super) fn next_id(issue: &Issue) -> String {
    let highest = issue.attachments.iter().filter_map(|a| a.id.strip_prefix('A')?.parse::<u64>().ok()).max();
    format!("A{}", highest.unwrap_or(0) + 1)
}

/// Whether the issue has all files that a repeated command brings.
pub(super) fn has(work: &mut Work, number: u64, edit: &FileEdit) -> Rule<bool> {
    let issue = work.issue(number)?;
    Ok(edit.add.iter().all(|file| issue.files().any(|a| a.sha256 == file.sha256 && a.name == file.name)))
}

/// The ID of each added file, in the given order.
pub(super) fn apply(work: &mut Work, number: u64, edit: &FileEdit) -> Rule<Vec<String>> {
    if *edit == FileEdit::default() {
        return Ok(Vec::new());
    }
    let name = work.name(number);
    // Older programs would move a tracker without the contents, so they have to stop here.
    match &mut work.tracker.policy {
        Some(policy) => policy.attachments = true,
        None => return refuse("attachments need trk upgrade"),
    }
    let (now, by) = (work.context.now, work.context.by());
    let issue = work.issue(number)?;
    for id in edit.remove.iter().chain(&edit.restore) {
        issue.file(id).map_err(|why| super::Stop::from(format!("{name}: {why}")))?;
    }
    for file in &mut issue.attachments {
        let named = |ids: &[String]| ids.iter().any(|id| id.eq_ignore_ascii_case(&file.id));
        if named(&edit.remove) {
            file.removed.get_or_insert(now);
        } else if named(&edit.restore) {
            file.removed = None;
        }
    }
    let mut ids = Vec::new();
    for file in &edit.add {
        // Whatever somebody attaches to the original itself stays when a duplicate leaves.
        issue.taken.iter_mut().for_each(|taken| _ = taken.files.remove(&file.sha256));
        // Handed in again, for example after a lost reply, it is the same.
        let known = issue.files().find(|a| a.sha256 == file.sha256 && a.name == file.name).map(|a| a.id.clone());
        ids.push(match known {
            Some(id) => id,
            None => {
                let NewFile { name, kind, size, sha256 } = file.clone();
                let new = Attachment { id: next_id(issue), name, kind, size, sha256, at: now, by: by.clone(), from: None, removed: None, other: Map::new() };
                issue.attachments.push(new);
                issue.attachments.last().expect("just added").id.clone()
            }
        });
    }
    Ok(ids)
}

const REFERENCE: &str = "](attachment:";

/// The same text for another issue, which does not have these files. It says where they are.
pub(super) fn of_another(text: &str, issue_name: &str) -> String {
    let mut parts = text.split(REFERENCE);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (id, rest) = part.split_once(')').unwrap_or((part, ""));
        let numbered = id.strip_prefix('A').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        out += &if numbered { format!("] ({id} of {issue_name}){rest}") } else { format!("{REFERENCE}{part}") };
    }
    out
}

/// Puts the ID where a text refers to a file of the same submission by its name, as in `[the error](attachment:error.png)`.
pub(super) fn resolve(issue: &Issue, issue_name: &str, text: &str, files: &[NewFile], ids: &[String]) -> Rule<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(REFERENCE) {
        let (before, target) = rest.split_at(at + REFERENCE.len());
        out += before;
        let Some(end) = target.find([')', '\n']).filter(|end| target[*end..].starts_with(')')) else {
            rest = target;
            continue;
        };
        let wanted = target[..end].trim_matches(['<', '>']).replace("%20", " ");
        rest = &target[end..];
        let numbered = wanted.strip_prefix(['A', 'a']).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let mut found: Vec<&String> = files.iter().zip(ids).filter(|(file, _)| file.name == wanted).map(|(_, id)| id).collect();
        found.dedup();
        match found[..] {
            [id] => out += id,
            [_, _, ..] => {
                return refuse(format!("several files of this command are called {wanted}. Name them apart: --attach before=PATH --attach after=PATH"));
            }
            [] if numbered => out += &issue.file(&wanted).map_err(|why| super::Stop::from(format!("{issue_name}: {why}")))?.id,
            // With files at hand, an unknown name is a typing error. Otherwise it can be a text about attachments.
            [] if !files.is_empty() && !wanted.contains('/') => {
                let names: Vec<_> = files.iter().map(|f| f.name.as_str()).collect();
                return refuse(format!("the text refers to attachment:{wanted}, but this command attaches {}", names.join(", ")));
            }
            [] => out += &target[..end],
        }
    }
    Ok(out + rest)
}
