//! Checking and repairing what somebody broke without `trk`, `docs/specs/repair.md`.

use super::{
    Exit,
    session::{Session, wrong_key},
};
use crate::{
    rules::{self, Decision, Found, Traces},
    storage::{Change, Command, Error},
    tracker::Copy,
};
use clap::Args;
use std::collections::BTreeMap;

#[derive(Args)]
pub struct Doctor {
    /// Repair what was found. Nothing is deleted without being shown
    #[arg(long)]
    repair: bool,
    /// Approve exactly the older issue versions offered by this clone
    #[arg(long, requires = "repair", value_name = "TOKEN")]
    from_copy: Option<String>,
    /// Show what differs from the same tracker in another version of the project, such as feature. Changes nothing
    #[arg(long, value_name = "VERSION", conflicts_with_all = ["repair", "restore", "accept_lost"])]
    compare: Option<String>,
    /// Put a deleted tracker back from this clone's copy. Only if a person has checked that it was deleted
    #[arg(long, conflicts_with = "repair")]
    restore: bool,
    /// Give an issue a new ID because no copy has the original. Only if a person has checked that nothing was created twice
    #[arg(long, value_name = "ID", conflicts_with_all = ["repair", "restore"])]
    accept_lost: Option<String>,
}

pub fn doctor(args: &Doctor) -> Result<String, Exit> {
    let mut s = Session::open()?;
    if let Some(other) = &args.compare {
        let found = s.backend.versions(other)?;
        if [&found.here, &found.there].iter().any(|records| records.get("tracker").is_some_and(rules::of_another_version)) {
            return Err(rules::ANOTHER_VERSION.into());
        }
        let lines = rules::compare(&found.here, &found.there);
        return Ok(std::iter::once(found.relation).chain(lines).collect::<Vec<_>>().join("\n"));
    }
    if args.repair
        && let Some(done) = s.backend.rewrite()?
    {
        return Ok(done);
    }
    match s.copy.sync(&*s.backend) {
        Err(Error::Denied(reason)) => return gone(&mut s, &reason, args.restore),
        result => result?,
    }
    if let Some(why) = s.backend.remark() {
        return Err(format!("{why}. Its files here are complete").into());
    }
    if args.restore {
        return Err("the tracker is there, so there is nothing to restore. Check it with trk doctor".into());
    }
    // The copy only has what a sync notices, and somebody may have changed the storage in another way.
    let mut fresh = Copy::in_memory();
    fresh.sync(&*s.backend)?;
    if fresh.revision()? != s.copy.revision()? {
        s.copy.sync(&*s.backend)?;
    }
    let records = fresh.records()?;
    let (revision, known, mut displaced) = s.copy.snapshot(|copy| Ok((copy.revision()?, copy.records()?, copy.displaced()?)))?;
    if records.get("tracker").is_some_and(rules::of_another_version) {
        return Err(rules::ANOTHER_VERSION.into());
    }
    if let Some(reason) = records.get("tracker").and_then(|t| wrong_key(&s.entry.key, &t["key"])) {
        return Err(reason.into());
    }
    let lost = rules::without_original_id(&records);
    let mut traces = Traces::default();
    let comparable = fresh.revision()? == revision;
    if comparable {
        traces.unnoticed = records.iter().filter(|(path, record)| known.get(*path) != Some(record)).map(|(path, _)| path.clone()).collect();
        for path in known.keys().filter(|path| !records.contains_key(*path)) {
            // Even when the revision agrees, this clone cannot rule out other changes made without trk (RP-11).
            traces.removed.insert(path.clone(), serde_json::Value::Null);
        }
    }
    for path in rules::unreadable(&records).into_iter().chain(lost) {
        traces.earlier.insert(path.clone(), s.backend.earlier(&path)?);
    }
    // RP-15. A deletion can be the only trace after older settings were restored.
    for (path, record) in s.backend.removed()? {
        if records.contains_key(&path) {
            continue;
        }
        traces.removed.insert(path, record);
    }
    displaced.retain(|path, _| comparable && traces.removed.get(path).is_some_and(serde_json::Value::is_null));
    for path in rules::unreadable(&displaced) {
        displaced.remove(&path);
    }
    for path in rules::unreadable(&traces.removed) {
        let mut earlier = s.backend.earlier(&path)?;
        if traces.removed[&path].is_null()
            && comparable
            && let Some(previous) = known.get(&path).or_else(|| displaced.get(&path))
        {
            earlier.push(previous.clone());
        }
        traces.earlier.insert(path, earlier);
    }
    // A newer revision displaced these versions. Do not silently restore an older identity or claim.
    if !displaced.is_empty() {
        if let Decision::Refuse(reason) = rules::repair(&records, &s.context, &traces)? {
            return Err(reason.into());
        }
        let token = crate::tracker::digest(&("trk-displaced-v1", &s.name, s.context.by(), &revision, &records, &displaced));
        if args.from_copy.as_ref() != Some(&token) {
            let names = displaced.values().filter_map(|record| record["number"].as_u64()).map(|n| s.issue_name(n)).collect::<Vec<_>>().join(", ");
            return Err(format!("{names} missing. Newer changes may be lost. To restore a trusted copy: trk doctor --repair --from-copy {token}").into());
        }
    } else if args.from_copy.is_some() {
        return Err("the earlier copy no longer applies. Check trk doctor before repairing".into());
    }
    if let Some(id) = &args.accept_lost {
        let number = s.number(id)?;
        let versions = traces.earlier.get(&format!("issues/{number}")).into_iter().flatten();
        if versions.filter_map(|v| v["id"].as_str()).any(|id| rules::known_id(id, number)) {
            return Err(format!("{} can get its original ID back: trk doctor --repair", s.issue_name(number)).into());
        }
        let id = uuid::Uuid::new_v4().to_string();
        s.change(|copy, context| rules::accept_lost(copy, context, number, &id), |()| "accept a lost ID".into())?;
        return Ok(format!("{} has a new ID", s.issue_name(number)));
    }
    let list = |lines: &[String]| lines.iter().map(|line| format!("\n- {line}")).collect::<String>();
    if args.repair {
        let revision = fresh.revision()?;
        let Found { repaired, mut left, noticed } = s.exactly(
            |copy, context| {
                if copy.revision()? != revision {
                    return Ok(Decision::Refuse("the tracker changed during the check. Run trk doctor again".into()));
                }
                // RP-11. The warm copy can be the only trace of a deletion. Plan from the fresh view and publish every difference together.
                rules::repair(&records, context, &traces)
            },
            |_| "repair".into(),
        )?;
        let lost = without_content(&s, true)?;
        left.extend(lost);
        let mut out = if repaired.is_empty() { "nothing to repair".into() } else { format!("repaired:{}", list(&repaired)) };
        if !left.is_empty() {
            out += &format!("\nleft for a person:{}", list(&left));
        }
        out += &list(&noticed);
        return Ok(out);
    }
    let Found { repaired, mut left, noticed } = match rules::repair(&records, &s.context, &traces)? {
        Decision::Change(_, found) | Decision::Nothing(found) => found,
        Decision::Refuse(reason) => return Err(reason.into()),
    };
    left.extend(without_content(&s, false)?);
    if repaired.is_empty() && left.is_empty() {
        let noticed = [noticed, elsewhere(&s, &records), super::markdown_files::same_numbers(&s.project.root, &s.entry.key)].concat();
        return Ok(format!("no problems in {} issues{}", records.len() - 1, list(&noticed)));
    }
    let mut out = String::from("the tracker has problems");
    if !repaired.is_empty() {
        out += &format!(". trk doctor --repair would do this:{}", list(&repaired));
    }
    if !left.is_empty() {
        out += &format!("\nOnly a person can decide:{}", list(&left));
    }
    Err(out.into())
}

/// Attachments whose content the shared storage has lost. With `repair`, those that this clone has a copy of are stored again.
fn without_content(s: &Session, repair: bool) -> Result<Vec<String>, Exit> {
    // Records that nobody can read are reported by the check itself. They must not end it.
    if !s.tracker().is_ok_and(|tracker| tracker.has_attachments()) {
        return Ok(Vec::new());
    }
    let issues: Vec<rules::Issue> = s.copy.records()?.into_values().filter_map(|record| serde_json::from_value(record).ok()).collect();
    let mut missing = s.backend.missing_files(&issues.iter().flat_map(|issue| issue.files().map(|file| file.sha256.clone())).collect())?;
    if repair && !missing.is_empty() {
        let names: Vec<_> = missing.iter().cloned().collect();
        let found: Vec<_> = names.iter().cloned().zip(s.backend.get_files(&names)?).filter_map(|(name, content)| Some((name, content?))).collect();
        s.backend.put_files(&found, true)?;
        missing.retain(|name| !found.iter().any(|(there, _)| there == name));
    }
    let mut lines = Vec::new();
    for issue in issues {
        for file in issue.files().filter(|file| missing.contains(&file.sha256)) {
            let name = s.issue_name(issue.number);
            lines.push(format!(
                "{name}: the content of {} {} is lost. Attach the file again, run trk doctor --repair in a clone that has fetched it, or give it up: trk files {name} {} --remove",
                file.id, file.name, file.id
            ));
        }
    }
    Ok(lines)
}

/// References of open issues to files that this checkout does not have, because they were moved or belong to another version.
fn elsewhere(s: &Session, records: &BTreeMap<String, serde_json::Value>) -> Vec<String> {
    const MOST: usize = 10;
    let (mut found, mut pinned) = (Vec::new(), Vec::new());
    for issue in records.values().filter_map(|record| serde_json::from_value::<rules::Issue>(record.clone()).ok()).filter(rules::Issue::is_open) {
        for link in issue.links.iter().filter(|link| link.kind == "other") {
            let path = link.url.split('#').next().unwrap_or_default();
            let file = path.rsplit_once('/').is_some_and(|(_, name)| name.contains('.'));
            // One with a revision, docs/a.md@1f3c, means that version, wherever the file is now.
            if let Some((path, revision)) =
                path.rsplit_once('@').filter(|(path, rev)| !path.contains(':') && rev.len() >= 4 && rev.chars().all(|c| c.is_ascii_hexdigit()))
            {
                pinned.push((issue.number, link.url.clone(), format!("{revision}:./{}", path.trim_start_matches("./"))));
                continue;
            }
            if file && !path.contains([':', '@']) && !path.starts_with(['/', '~']) && !s.project.root.join(path).exists() {
                let name = s.issue_name(issue.number);
                found.push(format!(
                    "{name} refers to {path}, which this checkout does not have. If it was moved: trk set {name} --not-link {:?} --link NEW",
                    link.url
                ));
            }
        }
    }
    let there = super::commits::have(&s.project.root, pinned.iter().map(|(_, _, object)| object.as_str()));
    for ((number, url, _), _) in pinned.iter().zip(there).filter(|(_, there)| !there) {
        found.push(format!("{} refers to {url}, but this clone has no such file at that revision. Fetch it, or correct the link", s.issue_name(*number)));
    }
    let more = found.len().saturating_sub(MOST);
    found.truncate(MOST);
    found.extend((more > 0).then(|| format!("{more} more references of this kind")));
    found
}

/// The tracker is not where the settings say. Wrong settings look the same as a deleted tracker, and putting it back would then split the team.
fn gone(s: &mut Session, reason: &str, restore: bool) -> Result<String, Exit> {
    let records = s.copy.records()?;
    if !records.contains_key("tracker") {
        return Err(format!("{reason}\nThis clone has no copy of it. Look in another clone that has used it: trk doctor").into());
    }
    let count = records.len() - 1;
    if let Some(key) = records["tracker"]["key"].as_str().filter(|key| *key != s.entry.key) {
        return Err(format!("{reason}\nThis clone's copy is of another tracker, with the key {key}. Look in another clone: trk doctor").into());
    }
    let tracker = rules::settings(records["tracker"].clone())?;
    if crate::storage::is_in_checkout(&s.entry.settings) {
        // What was committed is complete, and a copy put back would become a second tracker with the same numbers.
        return Err(format!("{reason}\nIf the files were committed, take the folder from that commit").into());
    }
    if !restore {
        return Err(format!(
            "{reason}\nThis clone has a copy with {count} issues, {} old. Ask a person. If the tracker was deleted and the settings are right: trk doctor --restore, in the clone with the newest copy",
            s.age()?
        )
        .into());
    }
    if let Some(name) = tracker.copy_problem(&records) {
        return Err(format!("{name} is inconsistent in this copy. Restore from a complete copy").into());
    }
    tracker.check_copy_originals(&records)?;
    let records: Vec<_> = records.into_iter().map(|(path, record)| Change::put(path, record)).collect();
    let age = s.age()?;
    s.backend.create(&records, &Command { id: uuid::Uuid::new_v4().to_string(), summary: format!("restore {}", s.entry.key) })?;
    s.copy.sync(&*s.backend)?;
    Ok(format!("restored {count} issues from the copy in this clone, which was {age} old. Later changes by others are lost, so tell them"))
}
