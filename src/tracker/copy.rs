//! This machine's copy of the shared records, `docs/specs/storage.md#local-copy`. It is replaceable while the shared data is intact.

use crate::rules::{View, damaged};
use crate::storage::{Backend, Change, Delta, Error, Result, Revision};
use rusqlite::{Connection, ErrorCode, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Part of the file name, so versions of the program with different layouts do not disturb each other.
const FORMAT: u32 = 2;

/// The columns behind `record` are computed from it. They let a command find open issues and sub-issues without reading everything.
const SCHEMA: &str = "
    CREATE TABLE state (only INTEGER PRIMARY KEY CHECK (only = 1), revision TEXT, synced INTEGER NOT NULL);
    INSERT INTO state VALUES (1, NULL, 0);
    CREATE TABLE records (
        path TEXT PRIMARY KEY,
        record TEXT NOT NULL,
        number INTEGER AS (json_extract(record, '$.number')) STORED,
        id TEXT AS (json_extract(record, '$.id')) STORED,
        parent INTEGER AS (json_extract(record, '$.parent')) STORED,
        open INTEGER AS (path LIKE 'issues/%' AND json_extract(record, '$.completed') IS NULL AND json_extract(record, '$.canceled') IS NULL) STORED
    ) WITHOUT ROWID;
    CREATE TABLE changed (path TEXT PRIMARY KEY) WITHOUT ROWID;
    CREATE INDEX records_open ON records (number) WHERE open;
    CREATE INDEX records_by_id ON records (id) WHERE id IS NOT NULL;
    CREATE INDEX records_by_parent ON records (parent, number) WHERE parent IS NOT NULL;
    PRAGMA user_version = 2;
";

const MARK_ALL: &str = "INSERT OR IGNORE INTO changed SELECT path FROM records";

const COPY_ADVICE: &str = "Keep this copy if the shared records might be damaged";

/// RP-11. Store the earlier version in the same transaction that removes it from ordinary reads.
/// Install this only on a deletion. Every client inserting a replacement ends the previous lifetime.
const REMEMBER: &str = "
    CREATE TABLE IF NOT EXISTS displaced (path TEXT PRIMARY KEY, record TEXT NOT NULL) WITHOUT ROWID;
    CREATE TRIGGER IF NOT EXISTS forget_displaced AFTER INSERT ON records
        BEGIN DELETE FROM displaced WHERE path = NEW.path; END;
";

pub struct Copy {
    file: Connection,
    path: PathBuf,
}

impl Copy {
    /// Opens the copy in `folder`, or starts an empty one. Several processes may use it at once.
    pub fn open(folder: &Path) -> Result<Self> {
        let path = folder.join(format!("copy-{FORMAT}.db"));
        let file = open_file(folder, &path, SCHEMA)?;
        Ok(Self { file, path })
    }

    /// Read the old evidence before synchronization can replace it. A preview must not initialize a new copy.
    pub(crate) fn prior(folder: &Path) -> Result<Option<Self>> {
        let path = folder.join(format!("copy-{FORMAT}.db"));
        if !path.try_exists().map_err(|e| Error::Denied(format!("cannot inspect the previous copy: {e}")))? {
            return Ok(None);
        }
        let file = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| describe(&path, &e, "Preserve this copy and check it before converting"))?;
        Ok(Some(Self { file, path }))
    }

    /// A copy without a file, for a single use.
    pub fn in_memory() -> Self {
        let path = PathBuf::from(":memory:");
        Self { file: prepare(&path, SCHEMA).expect("needs only memory"), path }
    }

    /// Another number after somebody else has stored something in it. It takes no process and a few microseconds.
    pub fn stamp(&self) -> Result<i64> {
        self.checked(stamp(&self.file))
    }

    fn checked<T>(&self, result: rusqlite::Result<T>) -> Result<T> {
        result.map_err(|e| describe(&self.path, &e, COPY_ADVICE))
    }

    /// Lets `read` see one state, even while other processes update the copy.
    pub fn snapshot<T>(&self, read: impl FnOnce(&Self) -> Result<T>) -> Result<T> {
        let transaction = self.checked(self.file.unchecked_transaction())?;
        let result = read(self)?;
        self.checked(transaction.commit())?;
        Ok(result)
    }

    /// Check for a cache miss without deserializing a selected issue twice.
    pub fn contains(&self, path: &str) -> Result<bool> {
        self.checked(self.file.query_row("SELECT EXISTS(SELECT 1 FROM records WHERE path = ?1)", [path], |row| row.get(0)))
    }

    /// The state this copy shows, or `None` before the first sync.
    pub fn revision(&self) -> Result<Option<Revision>> {
        self.checked(self.file.query_row("SELECT revision FROM state", [], |row| row.get::<_, Option<String>>(0))).map(|r| r.map(Revision))
    }

    /// Gets the newest state. Afterwards the copy is at least as new as the shared state was when this was called.
    pub fn sync(&mut self, backend: &dyn Backend) -> Result<()> {
        loop {
            let known = self.revision()?;
            let Delta { revision, complete, changes } = backend.sync(known.as_ref())?;
            // If another process was faster, its state may be older than ours, and only the backend can compare them. So ask again.
            if self.store(known.as_ref(), complete, &changes, &revision)? {
                return Ok(());
            }
        }
    }

    /// Syncs unless that happened less than `age` ago.
    pub fn refresh(&mut self, backend: &dyn Backend, age: Duration) -> Result<()> {
        match self.age()? {
            Some(actual) if actual < age && !backend.moves_with_checkout() => Ok(()),
            _ => self.sync(backend),
        }
    }

    /// The time since the last sync. `None` if there was none, or if the clock was set back since.
    pub fn age(&self) -> Result<Option<Duration>> {
        let synced = self.checked(self.file.query_row("SELECT synced FROM state", [], |row| row.get::<_, i64>(0)))?;
        Ok(u64::try_from(now() - synced).ok().filter(|_| synced > 0).map(Duration::from_millis))
    }

    /// Forgets when it was synced, because the tracker is somewhere else now. The next read asks there.
    pub fn outdate(&self) -> Result<()> {
        self.checked(self.file.execute("UPDATE state SET synced = 0", []).map(drop))
    }

    /// Adds our own accepted change, so that the next read shows it without a sync.
    pub(super) fn accepted(&mut self, base: &Revision, changes: &[Change], revision: &Revision) -> Result<()> {
        // If another process has moved the copy since, it already contains our change: nobody else's can follow directly on `base`.
        self.store(Some(base), false, changes, revision).map(drop)
    }

    /// Moves the copy from `known` to `revision`. Does nothing and returns `false` if it is no longer at `known`.
    fn store(&mut self, known: Option<&Revision>, complete: bool, changes: &[Change], revision: &Revision) -> Result<bool> {
        let path = self.path.clone();
        let mut work = || {
            let transaction = self.file.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let current: Option<String> = transaction.query_row("SELECT revision FROM state", [], |row| row.get(0))?;
            if current.as_ref() != known.map(|r| &r.0) {
                return Ok(false);
            }
            if complete {
                if known.is_some() {
                    // A complete replacement need not share any history with our previous store (ST-11).
                    transaction.execute_batch("DROP TRIGGER IF EXISTS forget_displaced; DROP TABLE IF EXISTS displaced;")?;
                }
                transaction.execute(MARK_ALL, [])?;
                transaction.execute("DELETE FROM records", [])?;
            } else if changes.iter().any(|change| change.record.is_none()) {
                transaction.execute_batch(REMEMBER)?;
            }
            {
                let mut mark = transaction.prepare_cached("INSERT OR IGNORE INTO changed VALUES (?1)")?;
                let mut put = transaction.prepare_cached("INSERT INTO records (path, record) VALUES (?1, ?2) ON CONFLICT (path) DO UPDATE SET record = ?2")?;
                let mut delete = transaction.prepare_cached("DELETE FROM records WHERE path = ?1")?;
                for change in changes {
                    mark.execute([&change.path])?;
                    match &change.record {
                        Some(record) => put.execute(params![change.path, record.to_string()])?,
                        None => {
                            if !complete && change.path.starts_with("issues/") {
                                transaction.execute("INSERT OR REPLACE INTO displaced SELECT path, record FROM records WHERE path = ?1", [&change.path])?;
                            }
                            delete.execute([&change.path])?
                        }
                    };
                }
            }
            transaction.execute("UPDATE state SET revision = ?1, synced = ?2", params![revision.0, now()])?;
            transaction.commit()?;
            Ok(true)
        };
        work().map_err(|e| describe(&path, &e, COPY_ADVICE))
    }

    pub fn exists(folder: &Path) -> bool {
        folder.join(format!("copy-{FORMAT}.db")).exists()
    }

    /// Lets the next [`Self::follow`] see every record.
    pub fn mark_all(&mut self) -> Result<()> {
        self.checked(self.file.execute(MARK_ALL, [])).map(drop)
    }

    /// Hands over what has changed since the last call, as it is now. What fails is handed over again next time.
    pub fn follow(&mut self, mut each: impl FnMut(&str, Option<&Value>) -> std::io::Result<()>) -> Result<()> {
        if self.checked(self.file.query_row("SELECT NOT EXISTS (SELECT * FROM changed)", [], |row| row.get(0)))? {
            return Ok(());
        }
        // Other processes wait until this is done, so that none hands over something older later.
        let transaction = self.file.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e| describe(&self.path, &e, COPY_ADVICE))?;
        let mut work = || -> rusqlite::Result<()> {
            let mut query = transaction.prepare("SELECT path, record FROM changed LEFT JOIN records USING (path)")?;
            let mut done = transaction.prepare("DELETE FROM changed WHERE path = ?1")?;
            let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<Vec<(String, Option<String>)>>>()?;
            for (path, record) in rows {
                if each(&path, record.and_then(|record| serde_json::from_str(&record).ok()).as_ref()).is_ok() {
                    done.execute([&path])?;
                }
            }
            Ok(())
        };
        work().and_then(|()| transaction.commit()).map_err(|e| describe(&self.path, &e, COPY_ADVICE))
    }

    /// Recovery candidates only. A complete replacement and a new record at the same path both invalidate the old evidence.
    pub(crate) fn displaced(&self) -> Result<BTreeMap<String, Value>> {
        if self.checked(self.file.table_exists(None, "displaced"))? { self.pairs("SELECT path, record FROM displaced") } else { Ok(BTreeMap::new()) }
    }

    /// Everything. With many issues this takes noticeably longer than the other reads.
    pub fn records(&self) -> Result<BTreeMap<String, Value>> {
        self.pairs("SELECT path, record FROM records")
    }

    fn pairs(&self, sql: &str) -> Result<BTreeMap<String, Value>> {
        let rows = self
            .file
            .prepare(sql)
            .and_then(|mut query| query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<Vec<(String, String)>>>());
        self.checked(rows)?.into_iter().map(|(path, record)| Ok((path, self.parse(&record)?))).collect()
    }

    fn list(&self, query: &str, parameters: impl rusqlite::Params) -> Result<Vec<Value>> {
        let rows = self.file.prepare_cached(query).and_then(|mut query| query.query_map(parameters, text)?.collect::<rusqlite::Result<Vec<_>>>());
        self.checked(rows)?.iter().map(|record| self.parse(record)).collect()
    }

    /// Issues that a condition holds for. One whose content names another number would take that issue's place, so the command stops.
    fn issues(&self, condition: &str, parameters: impl rusqlite::Params) -> Result<Vec<Value>> {
        let wrong = "path LIKE 'issues/%' AND (number IS NULL OR number <= 0 OR path != 'issues/' || number)";
        let query = format!("SELECT record, CASE WHEN {wrong} THEN path END FROM records WHERE {condition} ORDER BY number");
        let read = |row: &rusqlite::Row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?));
        let rows = self.file.prepare_cached(&query).and_then(|mut query| query.query_map(parameters, read)?.collect::<rusqlite::Result<Vec<_>>>());
        let checked = |(record, wrong): (String, Option<String>)| match wrong {
            Some(path) => Err(Error::Denied(damaged(&path.replace("issues/", "issue ")))),
            None => self.parse(&record),
        };
        self.checked(rows)?.into_iter().map(checked).collect()
    }

    fn parse(&self, record: &str) -> Result<Value> {
        serde_json::from_str(record).map_err(|e| Error::Denied(format!("{}: {e}", self.path.display())))
    }
}

impl View for Copy {
    fn record(&self, path: &str) -> Result<Option<Value>> {
        Ok(self.list("SELECT record FROM records WHERE path = ?1", [path])?.pop())
    }

    fn all_issues(&self) -> Result<Vec<Value>> {
        self.issues("path LIKE 'issues/%'", [])
    }

    fn with_run(&self, id: &str) -> Result<Vec<Value>> {
        // RP-08. json_each returns a string as bare SQL text. Applying ->> to it fails even for an unrelated run.
        self.issues(
            "path LIKE 'issues/%' AND EXISTS (SELECT 1 FROM json_each(record,'$.runs') AS r WHERE CASE WHEN r.type='object' THEN r.value->>'id' END = ?1)",
            [id],
        )
    }

    fn open_issues(&self) -> Result<Vec<Value>> {
        self.issues("open", [])
    }

    fn children(&self, parent: u64) -> Result<Vec<Value>> {
        self.issues("parent = ?1", [parent.cast_signed()])
    }

    fn with_id(&self, id: &str) -> Result<Vec<Value>> {
        self.issues("id = ?1 AND path LIKE 'issues/%'", [id])
    }

    fn highest_number(&self) -> Result<u64> {
        let sql = "SELECT coalesce(max(cast(substr(path,8) AS INTEGER)),0) FROM records WHERE path GLOB 'issues/[0-9]*'";
        self.checked(self.file.query_row(sql, [], |row| row.get::<_, i64>(0))).map(i64::cast_unsigned)
    }

    fn allocations_match(&self, tracker: &crate::rules::Tracker) -> Result<bool> {
        // Only the path is authoritative here. Do not fetch issue bodies or depend on their health.
        let mut query = self.checked(self.file.prepare("SELECT cast(substr(path,8) AS INTEGER) FROM records WHERE path GLOB 'issues/[0-9]*'"))?;
        let numbers = self.checked(query.query_map([], |row| row.get::<_, i64>(0)))?;
        for row in numbers {
            if !tracker.was_issued(self.checked(row)?.cast_unsigned()) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn missing_references(&self) -> Result<Vec<u64>> {
        // TR-10. Project only the targets in rules::allocation::references, including those on closed issues.
        let sql = "WITH targets(n) AS (
                       SELECT parent FROM records WHERE path LIKE 'issues/%' AND parent IS NOT NULL
                       UNION ALL SELECT record->>'duplicate_of' FROM records WHERE path LIKE 'issues/%'
                       UNION ALL SELECT j.value FROM records r, json_each(r.record,'$.blocked_by') j WHERE r.path LIKE 'issues/%'
                       UNION ALL SELECT j.value FROM records r, json_each(r.record,'$.related') j WHERE r.path LIKE 'issues/%'
                       UNION ALL SELECT target.value
                           FROM records r, json_each(r.record,'$.history') event,
                               json_each(CASE WHEN event.type = 'object' THEN event.value END) side,
                               json_each(CASE WHEN side.type IN ('integer','array') THEN side.value END) target
                           WHERE r.path LIKE 'issues/%' AND side.key IN ('from','to')
                             AND CASE WHEN event.type = 'object' THEN event.value->>'field' END IN (
                                 CASE side.type WHEN 'integer' THEN 'parent' ELSE 'blocked_by' END,
                                 CASE side.type WHEN 'integer' THEN 'duplicate_of' ELSE 'related' END
                             ) AND target.type = 'integer'
                   )
                   SELECT DISTINCT n FROM targets WHERE typeof(n) = 'integer' AND n > 0 AND n < ?1
                   AND NOT EXISTS (SELECT 1 FROM records WHERE path = 'issues/' || n) ORDER BY n";
        let mut query = self.checked(self.file.prepare(sql))?;
        let numbers = self.checked(query.query_map([(crate::rules::HIGHEST - 1).cast_signed()], |row| row.get::<_, i64>(0)))?;
        numbers.map(|row| self.checked(row).map(i64::cast_unsigned)).collect()
    }

    fn creation_records(&self, key: &str, ids: &[String]) -> Result<Vec<Value>> {
        self.issues(
            "path LIKE 'issues/%' AND (id IN (SELECT value FROM json_each(?1)) OR record->>'$.creation_plan.key'=?2)",
            params![serde_json::json!(ids).to_string(), key],
        )
    }

    fn accepted_request(&self, request: &str) -> Result<Option<String>> {
        // The text search first, because hardly any record holds the request, and only that one has to be taken apart.
        let sql = "WITH holders AS MATERIALIZED (SELECT record FROM records WHERE path LIKE 'issues/%' AND instr(record, ?1))
                   SELECT event.value->>'$.edits' FROM holders, json_each(holders.record, '$.history') AS event WHERE event.value->>'$.request' = ?1
                   UNION ALL
                   SELECT substr(answer.value->>'$.command', length(?1) + 2)
                       FROM holders, json_each(holders.record, '$.tracker_questions.entries') AS question, json_each(question.value, '$.answers') AS answer
                       WHERE substr(answer.value->>'$.command', 1, length(?1) + 1) = ?1 || ':'
                   UNION ALL
                   SELECT substr(comment.value->>'$.request', length(?1) + 2) FROM holders, json_each(holders.record, '$.comments') AS comment
                       WHERE substr(comment.value->>'$.request', 1, length(?1) + 1) = ?1 || ':'
                   LIMIT 1";
        self.checked(self.file.query_row(sql, [request], |row| row.get::<_, Option<String>>(0)).optional()).map(Option::flatten)
    }

    fn identities_complete(&self, tracker: &crate::rules::Tracker) -> Result<bool> {
        let next = tracker.next;
        if tracker.last_issued() + 1 != next {
            return Ok(false);
        }
        // Check the projected identities without deserializing every issue and its history.
        let sql = "SELECT CASE WHEN number > 0 AND number < ?1 AND path = 'issues/' || number
                         AND json_type(record, '$.number') = 'integer' AND json_type(record, '$.id') = 'text'
                         THEN number END, id FROM records WHERE path LIKE 'issues/%'";
        let mut query = self.checked(self.file.prepare(sql))?;
        let ids = self.checked(query.query_map([next.cast_signed()], |row| Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, Option<String>>(1)?))))?;
        let mut unique = std::collections::BTreeSet::new();
        for row in ids {
            let (Some(number), Some(id)) = self.checked(row)? else { return Ok(false) };
            if !tracker.was_issued(number.cast_unsigned()) || !crate::rules::known_id(&id, number.cast_unsigned()) || !unique.insert(id) {
                return Ok(false);
            }
        }
        Ok(unique.len() as u64 == tracker.issued_count() && self.missing_references()?.is_empty())
    }
}

fn text(row: &rusqlite::Row) -> rusqlite::Result<String> {
    row.get(0)
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}

/// Opens a database in `folder`, creating both if needed. Several processes may do this at the same moment.
pub(super) fn open_file(folder: &Path, path: &Path, schema: &str) -> Result<Connection> {
    let failed = |e: std::io::Error| Error::Denied(format!("{}: {e}", folder.display()));
    fs::create_dir_all(folder).map_err(failed)?;
    // Setting up needs the file exclusively. The system releases the lock when its holder dies.
    let lock = File::options().create(true).truncate(false).write(true).open(folder.join("setup.lock")).map_err(failed)?;
    lock.lock().map_err(failed)?;
    prepare(path, schema).map_err(|e| describe(path, &e, "Move it away to start with a new one"))
}

/// Changes by this very connection do not count, <https://sqlite.org/pragma.html#pragma_data_version>.
pub(super) fn stamp(file: &Connection) -> rusqlite::Result<i64> {
    file.query_row("PRAGMA data_version", [], |row| row.get(0))
}

fn prepare(path: &Path, schema: &str) -> rusqlite::Result<Connection> {
    let file = Connection::open(path)?;
    file.busy_timeout(Duration::from_secs(20))?;
    if file.query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))? == 0 {
        // WAL lets others read during a write. It is stored in the file.
        file.execute_batch(&format!("PRAGMA journal_mode = WAL; BEGIN; {schema} COMMIT;"))?;
    }
    // Losing the last update in a power failure is fine for a copy, a damaged file is not.
    file.execute_batch("PRAGMA synchronous = NORMAL;")?;
    Ok(file)
}

pub(super) fn describe(path: &Path, error: &rusqlite::Error, advice: &str) -> Error {
    let reason = format!("{}: {error}", path.display());
    match error.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Error::Unreachable(reason),
        _ => Error::Denied(format!("{reason}. {advice}")),
    }
}
