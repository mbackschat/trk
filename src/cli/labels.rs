//! Define the tracker vocabulary and show the result without reading each group separately.
use super::{
    Exit,
    issues::{READ, current},
    session::Session,
};
use crate::{
    rules::{self, Issue, LabelMode, Retirement, Tracker},
    tracker::AttemptKey,
};
use clap::Args;
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Args)]
pub struct Labels {
    /// New or existing labels, or one label group. Without any, lists all
    names: Vec<String>,
    /// Put these labels, existing or new, into this label group
    #[arg(long, value_name = "NAME")]
    group: Option<String>,
    /// Allow one or several choices
    #[arg(long, value_parser = ["multi", "single"], requires = "group")]
    mode: Option<String>,
    /// What it stands for, or '' for nothing
    #[arg(long, value_name = "TEXT", conflicts_with = "group")]
    description: Option<String>,
    /// Give a label or a label group another name. Issues keep it, and the earlier name still finds it
    #[arg(long, value_name = "NAME", conflicts_with = "group")]
    rename: Option<String>,
    /// Not for further issues. Those that have it keep it
    #[arg(long, conflicts_with_all = ["group", "restore"])]
    archive: bool,
    /// Who accepts issues with this label. Only a person decides that
    #[arg(long, value_name = "WHO", value_parser = ["person", "anyone"], conflicts_with = "group")]
    accepted_by: Option<String>,
    /// Use an archived one again
    #[arg(long, conflicts_with = "group")]
    restore: bool,
    /// Preview: give its issues this label instead
    #[arg(long, value_name = "NAME", conflicts_with_all = ["group", "delete", "description", "rename", "archive", "restore", "accepted_by"])]
    merge_into: Option<String>,
    /// Preview: take it from its issues
    #[arg(long, conflicts_with_all = ["group", "description", "rename", "archive", "restore", "accepted_by"])]
    delete: bool,
    /// Do what the preview with this approval has shown. Only for a person, and for good
    #[arg(long, value_name = "APPROVAL")]
    apply: Option<String>,
    /// Free labels and label groups with their assignment rules
    #[arg(long)]
    json: bool,
}

impl Labels {
    pub fn reading(&self) -> bool {
        self.group.is_none() && self.names.is_empty() && !self.edits() && !self.retires() && self.apply.is_none()
    }

    fn edits(&self) -> bool {
        self.description.is_some() || self.rename.is_some() || self.archive || self.restore || self.accepted_by.is_some()
    }

    fn retires(&self) -> bool {
        self.delete || self.merge_into.is_some()
    }

    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        if self.reading() {
            let age = s.refresh(READ)?;
            if self.json {
                current(&age)?;
            }
            let out = catalog(&s.tracker()?, self.json);
            return Ok(age + &out);
        }
        if self.apply.is_some() && !self.retires() {
            return Err(Exit::usage("--apply goes with --merge-into or --delete"));
        }
        if self.edits() || self.retires() {
            let [name] = self.names.as_slice() else { return Err(Exit::usage("name one label or label group, such as trk label api --rename web")) };
            return if self.edits() { self.edit(&mut s, name) } else { self.retire(&mut s, name) };
        }
        let mode = self.mode.as_deref().map(|m| if m == "single" { LabelMode::Single } else { LabelMode::Multi });
        let key = AttemptKey::v1(&s.context.by(), json!(["label", self.group, mode, self.names]), None);
        let (tracker, attempt) = s.once_on(
            "label",
            &key,
            |copy, context| rules::define_labels(copy, context, self.group.as_deref(), mode, &self.names),
            |_| format!("labels {}", self.group.as_deref().unwrap_or(&self.names.join(", "))),
        )?;
        let out = match tracker {
            None if self.json => catalog(&s.tracker()?, true),
            None => "labels already stored by the earlier command. Check trk label".into(),
            Some(t) if !self.json && self.group.is_some() => {
                let (name, g) = t.group(self.group.as_deref().expect("group")).expect("stored above");
                let mode = mode_name(g.mode);
                let unit = if g.labels.len() == 1 { "label" } else { "labels" };
                format!("{name} ({mode}): {} {unit}", g.labels.len())
            }
            Some(t) => catalog(&t, self.json),
        };
        Ok(super::reply(&out, attempt))
    }
}

impl Labels {
    fn edit(&self, s: &mut Session, name: &str) -> Result<String, Exit> {
        let edit = rules::LabelEdit {
            rename: self.rename.clone(),
            description: self.description.clone(),
            archived: (self.archive || self.restore).then_some(self.archive),
            accepted_by_person: self.accepted_by.as_deref().map(|who| who == "person"),
        };
        let key = AttemptKey::v1(&s.context.by(), json!(["label edit", name, edit.rename, edit.description, edit.archived, edit.accepted_by_person]), None);
        let (_, attempt) = s.once_on("label", &key, |copy, context| rules::edit_label(copy, context, name, &edit), |_| format!("label {name}"))?;
        let tracker = s.tracker()?;
        if self.json {
            return Ok(super::reply(&catalog(&tracker, true), attempt));
        }
        // Somebody can have retired it since an earlier try.
        let now = self.rename.as_deref().unwrap_or(name);
        let line = match tracker.group(now) {
            Some((group, g)) => group_line(&tracker, group, g),
            None => tracker.label(now).map(|key| described(&tracker, &key))?,
        };
        Ok(super::reply(&line, attempt))
    }

    fn retire(&self, s: &mut Session, name: &str) -> Result<String, Exit> {
        let into = self.merge_into.as_deref();
        if let Some(approval) = &self.apply {
            let key = AttemptKey::v1(&s.context.by(), json!(["label retire", name, into, approval]), None);
            let done = |impact: &Retirement| format!("label {} retired", impact.label);
            let (impact, attempt) = s.once_on("label", &key, |copy, context| rules::retire_label(copy, context, name, into, approval), done)?;
            let out = match impact {
                None => "already done by the earlier command. Check trk label".into(),
                Some(impact) if self.json => json!(impact).to_string(),
                Some(impact) => effect(&impact, if impact.into.is_some() { "merged" } else { "deleted" }),
            };
            return Ok(super::reply(&out, attempt));
        }
        let age = s.refresh(std::time::Duration::ZERO)?;
        current(&age)?;
        let impact = rules::label_impact(&s.copy, &s.context, name, into)?;
        let views = views(&s.tracker()?, name)?;
        if self.json {
            let mut out = json!(impact);
            out["views"] = json!(views);
            return Ok(out.to_string());
        }
        let mut out = effect(&impact, "nothing is changed yet");
        if !views.is_empty() {
            out += &format!("\nviews that name it and will be refused: {}. Change them in .trk/config.toml", views.join(", "));
        }
        match &impact.approval {
            None => out += &format!("\nnot possible: {}", impact.obstacles.join("; ")),
            Some(approval) => {
                let how = into.map_or_else(|| "--delete".into(), |into| format!("--merge-into {}", rules::word(into)));
                out += &format!("\nFor good, by a person: trk label {} {how} --apply {approval}", rules::word(name));
            }
        }
        Ok(age + &out)
    }
}

fn effect(impact: &Retirement, done: &str) -> String {
    let n = |n: usize| if n == 1 { "1 issue".to_owned() } else { format!("{n} issues") };
    let mut out = match &impact.into {
        Some(into) => format!("{} into {into}, {done}: {} ({} closed), {} had both", impact.label, n(impact.issues), impact.closed, impact.both),
        None => format!("{}, {done}: {} ({} closed), {} left without a label", impact.label, n(impact.issues), impact.closed, impact.unlabeled),
    };
    if let Some(group) = &impact.group {
        out += &format!(", and the label group {group} ends with it");
    }
    out
}

/// Saved views of this project with an option that means this label.
fn views(tracker: &Tracker, name: &str) -> Result<Vec<String>, Exit> {
    let key = tracker.label(name)?;
    let project = super::session::here()?;
    let mut names = project.settings("views");
    names.sort();
    names.dedup();
    let means = |word: &str| tracker.label(word).is_ok_and(|other| other == key);
    names.retain(|view| {
        let options = project.list("views", view).flatten().unwrap_or_default();
        options.iter().enumerate().any(|(i, option)| {
            let about = option.contains("label") || i > 0 && options[i - 1].contains("label");
            about && option.split([',', '=']).any(means)
        })
    });
    Ok(names)
}

fn mode_name(mode: LabelMode) -> &'static str {
    match mode {
        LabelMode::Single => "single",
        LabelMode::Multi => "multi",
    }
}

fn catalog(tracker: &Tracker, json: bool) -> String {
    let free = tracker.free_labels();
    if json {
        let groups: BTreeMap<_, _> = tracker.groups().map(|(name, g)| (name, json!({"mode": g.mode, "labels": tracker.label_names(&g.labels)}))).collect();
        let mut out = json!({"free": tracker.label_names(&free), "label_groups": groups});
        let details = details(tracker);
        if !details.is_empty() {
            out["details"] = json!(details);
        }
        return out.to_string();
    }
    let mut out: Vec<_> = free.iter().map(|key| described(tracker, key)).collect();
    for (name, g) in tracker.groups() {
        out.push(group_line(tracker, name, g));
        let told = g.labels.iter().filter(|key| tracker.label_info(key).is_some_and(|info| !info.description.is_empty()));
        out.extend(told.map(|key| format!("  {}", described(tracker, key))));
    }
    if out.is_empty() { "no labels yet. Add one with trk label NAME".into() } else { out.join("\n") }
}

/// Only what a name alone does not say, and only for those that have it.
fn details(tracker: &Tracker) -> BTreeMap<String, serde_json::Value> {
    let keys = tracker.labels.iter().chain(tracker.groups().map(|(name, _)| name));
    keys.filter_map(|key| {
        let info = tracker.label_info(key)?;
        let name = tracker.label_name(key);
        let mut row = serde_json::Map::new();
        let mut former = info.former.clone();
        if name != key {
            former.insert(key.clone());
        }
        if !info.description.is_empty() {
            row.insert("description".into(), json!(info.description));
        }
        if !former.is_empty() {
            row.insert("former".into(), json!(former));
        }
        if info.archived {
            row.insert("archived".into(), json!(true));
        }
        if info.accepted_by_person {
            row.insert("accepted_by".into(), json!("person"));
        }
        Some((name.to_owned(), row.into()))
    })
    .collect()
}

fn marked(tracker: &Tracker, key: &str) -> String {
    let info = tracker.label_info(key);
    let person = if info.is_some_and(|info| info.accepted_by_person) { " (accepted by a person)" } else { "" };
    format!("{}{person}{}", tracker.label_name(key), if info.is_some_and(|info| info.archived) { " (archived)" } else { "" })
}

fn described(tracker: &Tracker, key: &str) -> String {
    let text = tracker.label_info(key).map_or("", |info| &info.description);
    format!("{}{}{text}", marked(tracker, key), if text.is_empty() { "" } else { "  " })
}

fn group_line(tracker: &Tracker, name: &str, g: &rules::LabelGroup) -> String {
    let info = tracker.label_info(name);
    let archived = if info.is_some_and(|info| info.archived) { ", archived" } else { "" };
    let text = info.filter(|info| !info.description.is_empty()).map(|info| format!("  {}", info.description)).unwrap_or_default();
    let labels: Vec<_> = g.labels.iter().map(|key| marked(tracker, key)).collect();
    format!("{name} ({}{archived}): {}{text}", mode_name(g.mode), labels.join(", "))
}

/// Confirm assignments only when they were part of the change, including an explicit clear.
pub fn confirmation(tracker: &Tracker, issue: &Issue, changed: bool) -> String {
    if !changed || tracker.groups().next().is_none() {
        return String::new();
    }
    let labels = if issue.labels.is_empty() { "none".into() } else { tracker.label_names(&issue.labels).into_iter().collect::<Vec<_>>().join(", ") };
    format!("labels {labels}\n")
}
