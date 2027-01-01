//! Check one revision and publish only a previously approved mapping (TR-08, TR-11 through TR-13).
use super::{
    Exit, count,
    session::{context, here},
};
use crate::{
    project::Project,
    storage::Error,
    tracker::{
        Attempt, Copy, Decisions, Pending, Shared,
        upgrade::{Applied, LabelMapping, Snapshot},
    },
};
use clap::Args;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// This clone only. A shared revision cannot prove that every workstation is quiescent.
pub(super) fn local(project: &Project, key: &str) -> Result<Vec<String>, Exit> {
    let own = project.local_folder(key);
    let mut problems = Vec::new();
    // What several repositories share waits for each of them.
    let folders: Vec<_> = [Some(own.clone()), Shared::last(&own)].into_iter().flatten().collect();
    let (mut attempts, mut drafts, mut notes, mut unconfirmed) = (false, false, 0, 0);
    for folder in &folders {
        let ((interrupted, texts), (waiting, replies)) = (Attempt::outstanding(folder)?, Pending::outstanding(folder)?);
        (attempts, drafts, notes, unconfirmed) = (attempts || interrupted, drafts || texts, notes + waiting, unconfirmed + replies);
    }
    if attempts {
        problems.push("interrupted command. Reconcile it in this clone".into());
    }
    if drafts {
        problems.push("saved edit or draft. Finish the edit in this clone. Publish or discard the drafts that trk draft lists".into());
    }
    let deciding = Decisions::outstanding(&own)?;
    if !deciding.is_empty() {
        // A screen shows only those of its own member, whose name can have changed here.
        problems.push(format!("collected decisions of {}. Send them or take them back in trk tui under that name", deciding.join(", ")));
    }
    if notes != 0 {
        problems.push(if notes == 1 {
            "1 pending note. Share it from this clone".into()
        } else {
            format!("{notes} pending notes. Share them from this clone")
        });
    }
    if unconfirmed != 0 {
        let noun = if unconfirmed == 1 { "reply" } else { "replies" };
        problems.push(format!(
            "{unconfirmed} interrupted {noun}. Reread the affected issues or milestones, or repeat the pending checkpoint in the original session"
        ));
    }
    Ok(problems)
}

#[derive(Args)]
pub struct Upgrade {
    /// Show every blocker and the proposed label groups
    #[arg(long)]
    details: bool,
    /// Include the full revision and record digest as JSON
    #[arg(long)]
    json: bool,
    /// Preview a format-2 conversion with the exact label groups from a JSON file
    #[arg(long, value_name = "FILE")]
    map: Option<PathBuf>,
    /// Apply the approved preview or confirm an interrupted submission
    #[arg(long,requires_all=["map","backup"],value_name="TOKEN")]
    apply: Option<String>,
    /// Write or verify the original private backup
    #[arg(long, requires = "apply", value_name = "FILE")]
    backup: Option<PathBuf>,
}

fn read_mapping(path: &Path) -> Result<LabelMapping, Exit> {
    let bytes = fs::read(path).map_err(|e| Exit::usage(format!("cannot read label mapping: {e}")))?;
    let invalid = |e: serde_json::Error| Exit::usage(format!("invalid label mapping at line {} column {}. Check label_groups", e.line(), e.column()));
    let mut input = serde_json::Deserializer::from_slice(&bytes);
    let mapping = LabelMapping::read(&mut input).map_err(invalid)?;
    input.end().map_err(invalid)?;
    Ok(mapping)
}

fn blockers(project: &Project, key: &str, snapshot: &Snapshot) -> Result<Vec<String>, Exit> {
    let mut found = local(project, key)?;
    let folder = project.trackers.values().find(|entry| entry.key == key).map_or_else(|| project.local_folder(key), |entry| project.copy_folder(entry));
    if let Some(copy) = Copy::prior(&folder)? {
        found.extend(copy.snapshot(|copy| {
            let previous = copy.records()?;
            let mut problems = snapshot.contradictions(&previous);
            if copy.revision()?.as_ref() == Some(snapshot.revision()) {
                problems.extend(crate::rules::upgrade::disagreements(snapshot.records(), &previous));
            }
            Ok(problems)
        })?);
    }
    Ok(found)
}

impl Upgrade {
    pub fn run(self) -> Result<String, Exit> {
        let Self { map, details, json, apply, backup } = self;
        let mapping = map.as_deref().map(read_mapping).transpose()?;
        let project = here()?;
        let name = project.active()?;
        let entry = &project.trackers[name];
        let key = &entry.key;
        let backend = project.open(name, &entry.settings)?;
        let snapshot = Snapshot::capture(&*backend)?;
        let who = context(&project)?;
        let target = LabelMapping::TARGET;
        if let (Some(mapping), Some(token), Some(path)) = (&mapping, apply, backup) {
            let plan = snapshot.approved(key, &who, mapping, &token, &path)?;
            let result = plan.apply_at(&*backend, &snapshot, &path, || {
                let problems = blockers(&project, key, &snapshot).map_err(|e| Error::Denied(e.reason))?;
                if let Some(reason) = problems.into_iter().next() {
                    return Err(Error::Denied(reason));
                }
                Ok(())
            })?;
            let outcome = match result {
                Applied::Stored => "stored",
                Applied::AlreadyStored => "already_stored",
            };
            return Ok(if json {
                json!({"key":key,"format":target,"outcome":outcome}).to_string()
            } else {
                format!("{key} format {target} {}", outcome.replace('_', " "))
            });
        }
        let (report, plan) = if let Some(mapping) = &mapping {
            let (mut report, plan) = snapshot.classify(key, &who, mapping)?;
            report.problems.extend(blockers(&project, key, &snapshot)?);
            report.problems.extend(snapshot.contradictions(&backend.removed()?));
            (report, plan)
        } else {
            let mut report = snapshot.inspect(key, &who)?;
            report.problems.extend(local(&project, key)?);
            (report, None)
        };
        let blocked = report.problems.len();
        let token = plan.as_ref().filter(|_| blocked == 0).map(|p| p.token());
        let summary = mapping.as_ref().map(|m| (m.label_groups.len(), m.label_groups.iter().map(|g| g.labels.len()).sum::<usize>()));
        let revision = snapshot.revision();
        if json {
            let mut row = json!(report);
            row["revision"] = json!(revision);
            row["digest"] = json!(snapshot.digest());
            row["blocked"] = json!(blocked);
            if let Some((groups, grouped)) = summary {
                row["target"] = json!(target);
                row["label_groups"] = json!(groups);
                row["labels_in_groups"] = json!(grouped);
                if details {
                    row["mapping"] = json!(mapping)
                }
                if let Some(token) = token {
                    row["token"] = json!(token)
                }
            }
            if details {
                row["problems"] = json!(report.problems);
            }
            return Ok(row.to_string());
        }
        let mut out = if let Some((groups, grouped)) = summary
            && !details
        {
            format!(
                "{key} format {} at {:.12} to {target}, {}, {}, {grouped} of {} labels in them",
                report.format,
                revision.0,
                count(report.issues, "issue"),
                count(groups, "label group"),
                report.labels
            )
        } else {
            format!(
                "{} format {} at {}\n{} ({} closed), next {}-{}, {}, {}, {}",
                report.key,
                report.format,
                revision.0,
                count(report.issues, "issue"),
                report.closed,
                report.key,
                report.next,
                count(report.labels, "label"),
                count(report.milestones, "milestone"),
                count(report.members, "member")
            )
        };
        if let Some((groups, grouped)) = summary
            && details
        {
            out += &format!("\nTo format {target}: {}, {} in them", count(groups, "label group"), count(grouped, "label"));
            out += &format!("\n{}", json!(mapping));
        }
        if let Some(token) = token {
            out += &format!("\nPause writers and check other clones. Repeat with --apply {token} --backup FILE");
        } else if blocked == 0 {
            out.push_str("\nNo blockers here. Check other clones before any upgrade.");
        } else {
            out.push('\n');
            out.push_str(&count(blocked, "blocking check"));
            for problem in report.problems.iter().take(if details { blocked } else { 1 }) {
                out += &format!("\n- {problem}");
            }
            if !details && blocked > 1 {
                let how = if mapping.is_some() { "Repeat with --details" } else { "Run trk upgrade --details" };
                out += &format!("\n{} more. {how}", blocked - 1);
            }
        }
        Ok(out)
    }
}
