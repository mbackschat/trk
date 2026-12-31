//! A tracker in one file, `docs/specs/sqlite-backend.md`.

use super::{Backend, Change, Command, Delta, Error, MISSING, Outcome, Place, Result, Revision, check_files, check_path, text};
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    ops::{Deref, DerefMut},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime},
};
use uuid::Uuid;

const DAILY_COPIES: usize = 7;
/// Longer than any command takes between storing a content and naming it in a record.
const UNNAMED: Duration = Duration::from_secs(60 * 60);

/// `n` counts accepted commands. The random `tag` tells a revision apart from one with the same count in a restored or different file.
const SCHEMA: &str = "
    CREATE TABLE commands (n INTEGER PRIMARY KEY, tag TEXT NOT NULL, id TEXT NOT NULL, summary TEXT NOT NULL, at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ')));
    CREATE INDEX commands_by_id ON commands (id);
    CREATE TABLE records (path TEXT PRIMARY KEY, record TEXT, n INTEGER NOT NULL) WITHOUT ROWID;
    CREATE INDEX records_by_n ON records (n);
";

pub struct Sqlite {
    path: PathBuf,
    connection: Mutex<Option<Open>>,
}

struct Open {
    connection: Connection,
    /// Which file it is, to notice when somebody replaces it, for example with a daily copy.
    file: (u64, u64),
}

impl Sqlite {
    pub fn open(settings: &Map<String, Value>, place: &Place) -> Result<Self> {
        let path = match (text(settings, "path")?, text(settings, "key")?) {
            (Some(path), _) => match (path.strip_prefix("~/"), std::env::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => place.directory.join(path),
            },
            (None, Some(key)) => place.data.join(format!("{}.db", key.to_lowercase())),
            (None, None) => return Err(Error::Denied("the tracker needs a \"key\" or a \"path\"".into())),
        };
        Ok(Self::at(path))
    }

    fn publish(&self, base: &Revision, changes: &[Change], command: &Command, refresh: bool) -> Result<Outcome> {
        let mut connection = self.connect()?;
        self.daily_copy(&connection)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(error)?;
        let newest = newest(&transaction)?;
        if newest != *base {
            return Ok(Outcome::Stale);
        }
        let n = split(&newest).expect("our own revision").0 + 1;
        let revision = store(&transaction, n, changes, command)?;
        if refresh {
            // RP-11, ST-14. A direct edit can predate our revision without advancing the row's change number.
            transaction.execute("UPDATE records SET n = ?1 WHERE n <> ?1", [n]).map_err(error)?;
        }
        Ok(if transaction.commit().is_ok() { Outcome::Accepted(revision) } else { Outcome::Unknown })
    }

    pub fn at(path: PathBuf) -> Self {
        Self { path, connection: Mutex::new(None) }
    }

    /// Opens the file on first use and never creates it, so a wrong path cannot look like an empty tracker.
    fn connect(&self) -> Result<Connected<'_>> {
        let mut guard = self.connection.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let Ok(found) = fs::metadata(&self.path) else {
            return Err(Error::Denied(format!("no tracker at {}. {MISSING}", self.path.display())));
        };
        let file = (found.dev(), found.ino());
        if guard.as_ref().is_none_or(|open| open.file != file) {
            let connection = Connection::open_with_flags(&self.path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(error)?;
            connection.busy_timeout(Duration::from_secs(20)).map_err(error)?;
            // FULL waits for the disk on every commit. On macOS only fullfsync makes the drive write its own cache.
            connection.execute_batch("PRAGMA synchronous = FULL; PRAGMA fullfsync = ON;").map_err(error)?;
            *guard = Some(Open { connection, file });
        }
        Ok(Connected(guard))
    }

    /// Contents lie beside the database: in it, each daily copy would hold them again.
    fn files(&self) -> PathBuf {
        let mut name = self.path.clone().into_os_string();
        name.push(".files");
        name.into()
    }

    /// The contents of attachments that are there.
    pub(super) fn file_names(&self) -> Result<BTreeSet<String>> {
        let entries = match fs::read_dir(self.files()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
            Err(error) => return Err(file_error(&self.files(), &error)),
        };
        let names = entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
        Ok(names.filter(|name| check_files([name]).is_ok()).collect())
    }

    fn copy_name(&self, day: &str) -> PathBuf {
        let mut name = self.path.clone().into_os_string();
        name.push(format!(".{day}.copy"));
        name.into()
    }

    /// Saves the file as it is before the first change of the day.
    fn daily_copy(&self, connection: &Connection) -> Result<()> {
        let day: String = connection.query_row("SELECT date('now')", [], |row| row.get(0)).map_err(error)?;
        let copy = self.copy_name(&day);
        if copy.exists() {
            return Ok(());
        }
        let partial = self.copy_name(&format!("{day}-{}", Uuid::new_v4().simple()));
        connection.execute("VACUUM INTO ?1", [partial.to_string_lossy()]).map_err(error)?;
        fs::rename(&partial, &copy).map_err(|e| file_error(&copy, &e))?;

        let folder = self.path.parent().unwrap_or(Path::new("."));
        let prefix = format!("{}.", self.path.file_name().unwrap_or_default().to_string_lossy());
        let complete = |name: &str| name.strip_prefix(&prefix).and_then(|rest| rest.strip_suffix(".copy")).is_some_and(|day| day.len() == 10);
        let mut copies: Vec<_> = fs::read_dir(folder)
            .map_err(|e| file_error(folder, &e))?
            .filter_map(|entry| Some(entry.ok()?.file_name().to_string_lossy().into_owned()))
            .filter(|name| complete(name))
            .collect();
        copies.sort();
        for old in copies.iter().rev().skip(DAILY_COPIES) {
            fs::remove_file(folder.join(old)).map_err(|e| file_error(folder, &e))?;
        }
        Ok(())
    }
}

/// The open connection, locked for one operation.
struct Connected<'a>(MutexGuard<'a, Option<Open>>);

impl Deref for Connected<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.0.as_ref().expect("only made when open").connection
    }
}

impl DerefMut for Connected<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.0.as_mut().expect("only made when open").connection
    }
}

impl Backend for Sqlite {
    fn place(&self) -> Result<String> {
        Ok(self.path.display().to_string())
    }

    fn create(&self, records: &[Change], command: &Command) -> Result<Revision> {
        let exists = || Error::Denied(format!("there is already a tracker at {}", self.path.display()));
        if self.path.exists() {
            return Err(exists());
        }
        let folder = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder).map_err(|e| file_error(folder, &e))?;
        // A connection to a deleted file removes the files beside it by name when it closes, which must not happen to the new ones.
        *self.connection.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        // SQLite would apply what a deleted file has left behind to the new one. Nothing says that it is worthless, so it is only moved away.
        for end in ["-wal", "-shm"] {
            let mut left = self.path.clone().into_os_string();
            left.push(end);
            if Path::new(&left).exists() {
                let mut away = left.clone();
                away.push(format!(".{}.old", Uuid::new_v4().simple()));
                fs::rename(&left, &away).map_err(|e| file_error(Path::new(&left), &e))?;
            }
        }
        // Built beside the final place and linked there, so nobody sees half a tracker and nobody's file is replaced.
        // WAL lets others read during a write. It is stored in the file and set here, because changing it later needs the file exclusively.
        let partial = self.copy_name(&format!("new-{}", Uuid::new_v4().simple()));
        let build = || {
            let mut connection = Connection::open(&partial).map_err(error)?;
            connection.execute_batch(&format!("PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; PRAGMA fullfsync = ON; {SCHEMA}")).map_err(error)?;
            let transaction = connection.transaction().map_err(error)?;
            let revision = store(&transaction, 1, records, command)?;
            transaction.commit().map_err(error)?;
            connection.close().map_err(|(_, e)| error(e))?;
            fs::hard_link(&partial, &self.path).map_err(|e| if self.path.exists() { exists() } else { file_error(&self.path, &e) })?;
            Ok(revision)
        };
        let result = build();
        let _ = fs::remove_file(&partial);
        result
    }

    fn sync(&self, since: Option<&Revision>) -> Result<Delta> {
        let mut connection = self.connect()?;
        let transaction = connection.transaction().map_err(error)?;
        let revision = newest(&transaction)?;
        let known = match since.and_then(split) {
            Some((n, tag)) => transaction
                .query_row("SELECT n FROM commands WHERE n = ?1 AND tag = ?2", params![n, tag], |row| row.get::<_, i64>(0))
                .optional()
                .map_err(error)?,
            None => None,
        };
        let mut query =
            transaction.prepare_cached("SELECT path, record FROM records WHERE n > ?1 AND (record IS NOT NULL OR ?1 > 0) ORDER BY path").map_err(error)?;
        let rows = query.query_map([known.unwrap_or(0)], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))).map_err(error)?;
        let mut changes = Vec::new();
        for row in rows {
            let (path, record) = row.map_err(error)?;
            let record = record.map(|r| super::content(&r));
            changes.push(Change { path, record });
        }
        Ok(Delta { revision, complete: known.is_none(), changes })
    }

    fn commit(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome> {
        self.publish(base, changes, command, false)
    }

    fn republish(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome> {
        self.publish(base, changes, command, true)
    }

    fn removed(&self) -> Result<BTreeMap<String, Value>> {
        let connection = self.connect()?;
        let mut query = connection.prepare_cached("SELECT path FROM records WHERE record IS NULL").map_err(error)?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, Value::Null))).map_err(error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(error)
    }

    fn find(&self, command_id: &str) -> Result<Option<Revision>> {
        self.connect()?.query_row("SELECT n, tag FROM commands WHERE id = ?1", [command_id], revision).optional().map_err(error)
    }

    fn put_files(&self, files: &[(String, Vec<u8>)], _now: bool) -> Result<()> {
        check_files(files.iter().map(|(name, _)| name))?;
        drop(self.connect()?);
        let folder = self.files();
        let failed = |e: std::io::Error| file_error(&folder, &e);
        if !folder.exists() {
            fs::create_dir_all(&folder).map_err(failed)?;
            fs::set_permissions(&folder, std::os::unix::fs::PermissionsExt::from_mode(0o700)).map_err(failed)?;
        }
        let mut ready = Vec::new();
        for (name, content) in files {
            let partial = folder.join(format!("{}.new", Uuid::new_v4().simple()));
            let stored = fs::File::create(&partial).and_then(|mut file| std::io::Write::write_all(&mut file, content).and_then(|()| file.sync_all()));
            stored.inspect_err(|_| drop(fs::remove_file(&partial))).map_err(failed)?;
            ready.push((partial, folder.join(name)));
        }
        // A cleanup looks at the age of a content and then deletes it. Nothing may take its place in between.
        let mut connection = self.connect()?;
        let _alone = connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(error)?;
        for (partial, place) in ready {
            // Also renews the time of one that is there, which keeps it from being cleaned up before a record names it.
            fs::rename(&partial, &place).inspect_err(|_| drop(fs::remove_file(&partial))).map_err(failed)?;
        }
        fs::File::open(&folder).and_then(|folder| folder.sync_all()).map_err(failed)
    }

    fn get_files(&self, names: &[String]) -> Result<Vec<Option<Vec<u8>>>> {
        check_files(names)?;
        let read = |name: &String| match fs::read(self.files().join(name)) {
            Ok(content) => Ok(Some(content)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(file_error(&self.files(), &error)),
        };
        names.iter().map(read).collect()
    }

    fn missing_files(&self, names: &BTreeSet<String>) -> Result<BTreeSet<String>> {
        check_files(names)?;
        Ok(names.iter().filter(|name| !self.files().join(name).is_file()).cloned().collect())
    }

    fn keep_files(&self, base: &Revision, names: &BTreeSet<String>) -> Result<Option<usize>> {
        let mut connection = self.connect()?;
        // Nobody else can name a content while this is held.
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate).map_err(error)?;
        if newest(&transaction)? != *base {
            return Ok(None);
        }
        let mut gone = 0;
        let (n, _) = split(base).ok_or_else(|| Error::Denied("unreadable revision".into()))?;
        for entry in fs::read_dir(self.files()).into_iter().flatten().flatten() {
            let age = entry.metadata().ok().and_then(|m| SystemTime::now().duration_since(m.modified().ok()?).ok());
            let kept = entry.file_name().to_str().is_some_and(|name| names.contains(name));
            if !kept && age.is_some_and(|age| age > UNNAMED) {
                fs::remove_file(entry.path()).map_err(|e| file_error(&entry.path(), &e))?;
                gone += 1;
            }
        }
        if gone > 0 {
            // Whoever has decided on the old state to name one of them has to look again.
            store(&transaction, n + 1, &[], &Command { id: Uuid::new_v4().to_string(), summary: format!("remove {gone} unused files") })?;
            transaction.commit().map_err(error)?;
        }
        Ok(Some(gone))
    }

    fn compact(&self) -> Result<Option<String>> {
        let connection = self.connect()?;
        let size = || fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let before = size();
        connection.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);").map_err(error)?;
        Ok(Some(format!("{} KiB before, {} KiB now", before / 1024, size() / 1024)))
    }
}

fn store(transaction: &Transaction, n: i64, changes: &[Change], command: &Command) -> Result<Revision> {
    let tag = Uuid::new_v4().simple().to_string()[..12].to_owned();
    transaction.execute("INSERT INTO commands (n, tag, id, summary) VALUES (?1, ?2, ?3, ?4)", params![n, tag, command.id, command.summary]).map_err(error)?;
    let mut write = transaction
        .prepare_cached("INSERT INTO records (path, record, n) VALUES (?1, ?2, ?3) ON CONFLICT (path) DO UPDATE SET record = ?2, n = ?3")
        .map_err(error)?;
    for change in changes {
        check_path(&change.path)?;
        write.execute(params![change.path, change.record.as_ref().map(Value::to_string), n]).map_err(error)?;
    }
    Ok(Revision(format!("{n}-{tag}")))
}

fn revision(row: &rusqlite::Row) -> rusqlite::Result<Revision> {
    Ok(Revision(format!("{}-{}", row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
}

fn newest(connection: &Connection) -> Result<Revision> {
    connection.query_row("SELECT n, tag FROM commands ORDER BY n DESC LIMIT 1", [], revision).map_err(error)
}

fn split(revision: &Revision) -> Option<(i64, &str)> {
    let (n, tag) = revision.0.split_once('-')?;
    Some((n.parse().ok()?, tag))
}

fn error(error: rusqlite::Error) -> Error {
    let code = error.sqlite_error().map_or(0, |e| e.extended_code.get());
    let reason = format!("tracker file: {error} (SQLite code {code})");
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked | ErrorCode::DiskFull | ErrorCode::SystemIoFailure) => Error::Unreachable(reason),
        _ => Error::Denied(reason),
    }
}

fn file_error(path: &Path, error: &std::io::Error) -> Error {
    Error::Denied(format!("{}: {error}", path.display()))
}
