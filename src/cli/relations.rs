//! `trk relation`, `docs/specs/issues.md#named-relations`.
use super::{
    Exit,
    issues::{READ, current},
    session::Session,
};
use crate::{
    rules::{self, RelationEdit, Tracker},
    tracker::AttemptKey,
};
use clap::Args;
use serde_json::json;

#[derive(Args)]
#[command(after_help = "Examples:\n  trk relation implements --inverse \"implemented by\"\n  trk set 17 --relates implements=9")]
pub struct Relation {
    /// A new or existing one. Without it, lists them
    name: Option<String>,
    /// What the other end is called. Without it, both ends say the same
    #[arg(long, value_name = "NAME", requires = "name")]
    inverse: Option<String>,
    /// The issue that has it waits for the other one
    #[arg(long, requires_all = ["name", "inverse"])]
    blocks: bool,
    /// Another name. The earlier one still finds it
    #[arg(long, value_name = "NAME", requires = "name")]
    rename: Option<String>,
    /// Do not use it any more. Its issues stay related, or blocked, without the name
    #[arg(long, requires = "name", conflicts_with = "restore")]
    remove: bool,
    /// Use a removed one again
    #[arg(long, requires = "name")]
    restore: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

impl Relation {
    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let Some(name) = &self.name else {
            let age = s.refresh(READ)?;
            let tracker = s.tracker()?;
            if self.json {
                current(&age)?;
                let row = |(key, info): (&String, &rules::RelationName)| json!({"name": tracker.relation_word(key, false), "inverse": info.inverse, "blocks": info.blocks});
                return Ok(json!(tracker.relation_names().filter(|(_, info)| !info.removed).map(row).collect::<Vec<_>>()).to_string());
            }
            let list: String = tracker.relation_names().filter(|(_, info)| !info.removed).map(|(key, _)| line(&tracker, key)).collect();
            return Ok(age
                + if list.is_empty() {
                    "no relations with a name of their own. Define one: trk relation implements --inverse \"implemented by\"\n"
                } else {
                    &list
                });
        };
        let edit = RelationEdit {
            inverse: self.inverse.clone(),
            blocks: self.blocks,
            rename: self.rename.clone(),
            removed: self.remove.then_some(true).or(self.restore.then_some(false)),
        };
        // A repetition after a lost reply must not take back what somebody else has changed since.
        let attempt = AttemptKey::v1(&s.context.by(), json!(["relation", name, edit.inverse, edit.blocks, edit.rename, edit.removed]), None);
        let (_, attempt) = s.once_on("relation", &attempt, |copy, context| rules::edit_relation(copy, context, name, &edit), |_| format!("relation {name}"))?;
        let tracker = s.tracker()?;
        // An earlier name still leads there, and a removed one has only its key.
        let now = self.rename.as_deref().unwrap_or(name);
        let Ok((key, _)) = tracker.relation(now) else {
            let uses = s.copy_all()?.iter().filter(|issue| issue.named.iter().any(|n| tracker.is_relation(n, now))).count();
            return Ok(super::reply(&format!("{now} is removed. {uses} issues had it and keep the plain relation"), attempt));
        };
        Ok(super::reply(line(&tracker, &key).trim_end(), attempt))
    }
}

fn line(tracker: &Tracker, key: &str) -> String {
    let info = tracker.relation_names().find(|(name, _)| *name == key).map(|(_, info)| info).expect("just listed");
    let note = match (&info.inverse, info.blocks) {
        (_, true) => "  (blocks: the first waits for the second)",
        (None, _) => "  (both ends)",
        _ => "",
    };
    format!("{}{note}\n", info.words(tracker, key))
}
