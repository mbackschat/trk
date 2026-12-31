//! A single logical snapshot anchors inspection, backup and one conditional transition (ST-14).
use super::digest;
pub use crate::rules::upgrade::{Inventory, LabelMapping};
use crate::{
    rules::{self, Context},
    storage::{Backend, Change, Command, Error, Outcome, Result, Revision},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{BufReader, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

/// All logical records and the exact revision that supplied them, independently of local caches.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    revision: Revision,
    records: BTreeMap<String, Value>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Applied {
    Stored,
    AlreadyStored,
}

/// A checked mapping tied to a single revision. It cannot be rebased on a concurrent change.
pub struct Prepared {
    source: Snapshot,
    settings: Value,
    token: String,
}

fn backup_error(e: std::io::Error) -> Error {
    Error::Denied(format!("cannot verify upgrade backup: {e}"))
}

impl Snapshot {
    pub fn capture(backend: &dyn Backend) -> Result<Self> {
        let delta = backend.sync(None)?;
        if !delta.complete {
            return Err(Error::Denied("a complete tracker revision is required".into()));
        }
        let mut records = BTreeMap::new();
        for change in delta.changes {
            let Some(record) = change.record else {
                return Err(Error::Denied("incomplete tracker snapshot".into()));
            };
            if records.insert(change.path, record).is_some() {
                return Err(Error::Denied("a record occurs twice in the snapshot".into()));
            }
        }
        Ok(Self { revision: delta.revision, records })
    }

    pub fn revision(&self) -> &Revision {
        &self.revision
    }

    pub fn records(&self) -> &BTreeMap<String, Value> {
        &self.records
    }

    pub fn digest(&self) -> String {
        digest(self)
    }

    pub fn inspect(&self, key: &str, context: &Context) -> Result<Inventory> {
        rules::upgrade::inspect(&self.records, key, context)
    }

    pub fn plan(&self, key: &str, context: &Context, format: u32, mapping: &Value) -> Result<Prepared> {
        if format == LabelMapping::TARGET {
            let map = LabelMapping::read(mapping).map_err(|_| Error::Denied("invalid label mapping".into()))?;
            return self.mapped(key, context, &map);
        }
        let token = digest(&("trk-upgrade-v1", self.digest(), format, mapping));
        let settings = rules::upgrade::transition(&self.records, key, context, format, mapping, &token)?;
        Ok(Prepared { source: self.clone(), settings, token })
    }

    fn approval(&self, mapping: &LabelMapping) -> String {
        digest(&("trk-upgrade-v1", self.digest(), LabelMapping::TARGET, mapping))
    }

    pub(crate) fn classify(&self, key: &str, context: &Context, mapping: &LabelMapping) -> Result<(Inventory, Option<Prepared>)> {
        let token = self.approval(mapping);
        let (report, settings) = rules::upgrade::inventory(&self.records, key, context, Some((mapping, &token)))?;
        Ok((report, settings.map(|settings| Prepared { source: self.clone(), settings, token })))
    }

    fn mapped(&self, key: &str, context: &Context, mapping: &LabelMapping) -> Result<Prepared> {
        let (report, plan) = self.classify(key, context, mapping)?;
        plan.ok_or_else(|| Error::Denied(report.problems.into_iter().next().expect("blocked mapping")))
    }

    /// The backup is only a possible source. Recompute the approval retained outside it before using any settings.
    pub(crate) fn approved(&self, key: &str, context: &Context, mapping: &LabelMapping, token: &str, backup: &Path) -> Result<Prepared> {
        let saved = if backup.try_exists().map_err(backup_error)? { Some(Self::read_backup(backup)?) } else { None };
        let source = saved.as_ref().unwrap_or(self);
        if source.approval(mapping) != token {
            return Err(Error::Denied("mapping, source or backup differs from the preview. Check the original backup and approval".into()));
        }
        source.mapped(key, context, mapping)
    }

    /// Positive evidence can invalidate even an explicit declaration of unused numbers (TR-12).
    pub(crate) fn contradictions(&self, previous: &BTreeMap<String, Value>) -> Vec<String> {
        rules::upgrade::contradictions(&self.records, previous)
    }

    /// Check a private record backup against a digest retained separately from the file.
    pub fn restore(path: &Path, expected: &str) -> Result<Self> {
        let saved = Self::read_backup(path)?;
        if saved.digest() != expected {
            return Err(Error::Denied("upgrade backup differs from the preview".into()));
        }
        Ok(saved)
    }

    fn read_backup(path: &Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path).map_err(backup_error)?;
        let metadata = file.metadata().map_err(backup_error)?;
        if !metadata.is_file() || metadata.mode() & 0o077 != 0 {
            return Err(Error::Denied("expected a private, regular upgrade backup".into()));
        }
        serde_json::from_reader(BufReader::new(&file)).map_err(|_| Error::Denied("cannot read the upgrade backup".into()))
    }

    fn backup(&self, path: &Path) -> Result<()> {
        match OpenOptions::new().write(true).create_new(true).mode(0o600).open(path) {
            Ok(mut file) => {
                let data = serde_json::to_vec(self).expect("only JSON data");
                file.write_all(&data).map_err(backup_error)?;
                file.sync_all().map_err(backup_error)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(backup_error(e)),
        }
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        File::open(parent).and_then(|dir| dir.sync_all()).map_err(backup_error)?;
        Self::restore(path, &self.digest())?;
        Ok(())
    }
}

impl Prepared {
    pub fn token(&self) -> &str {
        &self.token
    }

    fn stored(&self, snapshot: &Snapshot) -> bool {
        snapshot.records.get("tracker").is_some_and(|record| rules::upgrade::stored(record, &self.settings, &self.token))
    }

    /// Recheck the local recovery state just before the conditional write. Callers must also pause
    /// writers in participating clones. A revision cannot fence work that hasn't reached the store.
    pub fn apply(&self, backend: &dyn Backend, token: &str, backup: &Path, local: impl FnOnce() -> Result<()>) -> Result<Applied> {
        if token != self.token {
            return Err(Error::Denied("the upgrade differs from the approved preview".into()));
        }
        let latest = Snapshot::capture(backend)?;
        self.apply_at(backend, &latest, backup, local)
    }

    pub(crate) fn apply_at(&self, backend: &dyn Backend, latest: &Snapshot, backup: &Path, local: impl FnOnce() -> Result<()>) -> Result<Applied> {
        if self.stored(latest) {
            Snapshot::restore(backup, &self.source.digest())?;
            return Ok(Applied::AlreadyStored);
        }
        if latest != &self.source {
            return Err(Error::Denied("the tracker changed. Preview the upgrade again".into()));
        }
        if let Some(reason) = latest.contradictions(&backend.removed()?).into_iter().next() {
            return Err(Error::Denied(reason));
        }
        local()?;
        self.source.backup(backup)?;
        let token = &self.token;
        let command = Command { id: format!("upgrade-{token}"), summary: "Upgrade tracker settings".into() };
        let result = backend.republish(self.source.revision(), &[Change::put("tracker", self.settings.clone())], &command)?;
        let current =
            Snapshot::capture(backend).map_err(|e| Error::Unreachable(format!("cannot verify the upgrade. Retry with the same approval and backup: {e}")))?;
        if let Outcome::Accepted(revision) = &result
            && current.revision() == revision
        {
            let mut expected = self.source.records.clone();
            expected.insert("tracker".into(), self.settings.clone());
            if current.records != expected {
                return Err(Error::Unreachable("stored upgrade differs from the preview. Keep the backup and inspect the shared records".into()));
            }
            return Ok(Applied::Stored);
        }
        if self.stored(&current) {
            return Ok(Applied::AlreadyStored);
        }
        if result == Outcome::Stale {
            return Err(Error::Denied("the tracker changed. Preview the upgrade again".into()));
        }
        Err(Error::Unreachable("upgrade unconfirmed. Retry with the same approval and backup".into()))
    }
}
