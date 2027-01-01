//! Notes that wait on this machine for the next shared write, `docs/specs/storage.md#confirmed-and-pending`.

use super::copy::{describe, open_file, stamp};
use crate::{
    storage::{Error, Result},
    usage::{Count, Tokens},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// `last` outlives the notes, so a number is never given twice.
const SCHEMA: &str = "
    CREATE TABLE notes (number INTEGER PRIMARY KEY, run TEXT NOT NULL, note TEXT NOT NULL);
    CREATE TABLE last (only INTEGER PRIMARY KEY CHECK (only = 1), number INTEGER NOT NULL);
    INSERT INTO last VALUES (1, 0);
    CREATE TABLE held (run TEXT PRIMARY KEY, issue INTEGER NOT NULL, session TEXT, seen TEXT NOT NULL);
    CREATE TABLE shown (issue INTEGER, session TEXT, description TEXT, run TEXT, criteria TEXT, at INTEGER NOT NULL, PRIMARY KEY (issue, session));
    PRAGMA user_version = 1;
";

const WORKED: &str = "CREATE TABLE IF NOT EXISTS worked (session TEXT, issue INTEGER, at INTEGER NOT NULL, PRIMARY KEY (session, issue));";

/// Which sessions have their tokens counted, and what each run has used since it was claimed (BU-80). An older trk leaves both alone.
const USED: &str = "
    CREATE TABLE IF NOT EXISTS counted (session TEXT PRIMARY KEY, at INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS used (run TEXT PRIMARY KEY, input INTEGER NOT NULL, cached INTEGER NOT NULL, output INTEGER NOT NULL);
";

/// From which folders notes were brought along, and the last one of each.
const BROUGHT: &str = "CREATE TABLE IF NOT EXISTS brought (origin TEXT PRIMARY KEY, newest INTEGER NOT NULL);";

fn check_version(version: u64) -> Result<()> {
    match version {
        1..=4 => Ok(()),
        _ => Err(Error::Denied("pending work needs another version of trk. Keep this clone".into())),
    }
}

// The first two generations used one terminal receipt. A newer member key begins with NUL, impossible in an environment variable.
// Keep all six trigger names so that opening the same clone with either older generation cannot restore its deleting triggers.
fn install_receipts(file: &Connection) -> rusqlite::Result<u64> {
    let installed = || {
        file.query_row(
            "SELECT user_version,
                (SELECT count(*) FROM sqlite_schema WHERE type='trigger' AND name IN ('interrupted_text','interrupted_projection')) = 2,
                EXISTS(SELECT 1 FROM pragma_table_info('receipts') WHERE name='answers')
             FROM pragma_user_version",
            [],
            |row| Ok((row.get::<_, i64>(0)?.cast_unsigned(), row.get::<_, bool>(1)?, row.get::<_, bool>(2)?)),
        )
    };
    let (version, guarded, answers) = installed()?;
    if version != 1 && (version != 2 || (guarded && answers)) {
        return Ok(version);
    }
    let tx = rusqlite::Transaction::new_unchecked(file, TransactionBehavior::Immediate)?;
    let (current, guarded, answers) = installed()?;
    if current == 1 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS receipts (
            issue INTEGER, session TEXT, description TEXT, run TEXT, criteria TEXT, at INTEGER NOT NULL, ticket TEXT,
            PRIMARY KEY (issue, session)
        );
        ALTER TABLE receipts ADD COLUMN uncertain INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE receipts ADD COLUMN pending_text INTEGER NOT NULL DEFAULT 1;",
        )?;
        for (name, table, terminal) in [("legacy", "shown", false), ("terminal_old", "shown", true), ("terminal", "receipts", true)] {
            let (when, affected) = if terminal { ("WHEN NEW.session=''", "session>'' AND session<char(1)") } else { ("", "session=NEW.session") };
            for event in ["insert", "update"] {
                tx.execute_batch(&format!(
                    "DROP TRIGGER IF EXISTS {name}_{event};
                    CREATE TRIGGER {name}_{event} AFTER {event} ON {table} {when} BEGIN
                        UPDATE receipts SET criteria='[]', description=NULL, uncertain=1, ticket=NULL,
                            run=CASE WHEN run IS NOT NULL OR NEW.run IS NOT NULL THEN '' END
                        WHERE issue=NEW.issue AND {affected};
                    END;"
                ))?;
            }
        }
        tx.execute_batch("PRAGMA user_version=2;")?;
    }
    if matches!(current, 1 | 2) && !guarded {
        // CL-27. A direct replacement can come from an older writer that never declares whether it will show
        // text. From that point, even the previous writer's projection may be followed by a lost full reply.
        tx.execute_batch(
            "UPDATE receipts SET uncertain=1 WHERE description IS NULL;
             CREATE TRIGGER IF NOT EXISTS interrupted_text AFTER UPDATE OF ticket ON receipts
             WHEN OLD.ticket IS NOT NULL AND NEW.ticket IS NOT NULL AND OLD.ticket<>NEW.ticket
                  AND NEW.description IS NULL AND NOT NEW.uncertain AND (OLD.pending_text OR OLD.description IS NOT NULL)
             BEGIN
                 UPDATE receipts SET uncertain=1 WHERE issue=NEW.issue AND session=NEW.session;
             END;
             CREATE TRIGGER IF NOT EXISTS interrupted_projection AFTER UPDATE OF ticket ON receipts
             WHEN OLD.ticket IS NOT NULL AND NEW.ticket IS NOT NULL AND OLD.ticket<>NEW.ticket
                  AND NOT OLD.pending_text
             BEGIN
                 UPDATE receipts SET uncertain=1, pending_text=1 WHERE issue=NEW.issue AND session=NEW.session;
             END;",
        )?;
    }
    if matches!(current, 1 | 2) && !answers {
        tx.execute_batch("ALTER TABLE receipts ADD COLUMN answers TEXT;")?;
    }
    tx.commit()?;
    Ok(if current == 1 { 2 } else { current })
}

/// A missing table in a protected queue means lost evidence. Only a genuinely older queue can start empty.
fn check_seals(file: &Connection, version: u64) -> Result<bool> {
    let damaged = || Error::Denied("cannot verify pending notes. Keep this clone and restore the original pending database".into());
    let checkpoints = file
        .query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='checkpoints')", [], |row| row.get::<_, bool>(0))
        .map_err(|_| damaged())?;
    if checkpoints != (version == 4) {
        return Err(damaged());
    }
    let objects: i64 = file
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE (type='table' AND name='note_seals')
              OR (type='trigger' AND name='sealed_note' AND tbl_name='notes')",
            [],
            |row| row.get(0),
        )
        .map_err(|_| damaged())?;
    if objects == 0 && version < 3 {
        return Ok(false);
    }
    if objects != 2
        || file
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM note_seals s LEFT JOIN notes n ON n.number=s.number AND n.run=s.run
             LEFT JOIN held h ON h.run=s.run WHERE n.number IS NULL OR h.run IS NULL)",
                [],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|_| damaged())?
    {
        return Err(damaged());
    }
    Ok(true)
}

/// Notes and claims of this clone. Unlike the copy, this file is the only place that holds the notes until they are shared.
pub struct Pending {
    file: Connection,
    path: PathBuf,
}

type Groups = Vec<(crate::rules::RunRef, Vec<crate::rules::Waiting>)>;

pub(crate) struct Checkpoint {
    pub groups: Groups,
    intent: String,
    seal: String,
}

/// A claim made from this clone.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub run: String,
    pub issue: u64,
    /// The agent session that made the claim, if it is known. Several can work in one clone.
    pub session: Option<String>,
    /// How many comments of each issue the agent has been shown.
    pub seen: BTreeMap<u64, usize>,
}

/// What an agent session was told last about an issue. Several can work in one clone, and none knows what another was told.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub description: Option<String>,
    /// A partial read cannot acknowledge an unseen deletion after an interrupted reply (CL-27).
    pub uncertain_description: bool,
    /// The claim of somebody else that it was told about.
    pub run: Option<String>,
    /// The texts of its "done when" points. Commands name them by the number they had there.
    pub criteria: Option<Vec<String>>,
    /// The delivered decisions, keyed by their one-based question positions.
    pub answers: BTreeMap<usize, String>,
}

/// Longer than any session. Without a limit, the texts of all issues would pile up once per session.
const REMEMBERED: Duration = Duration::from_secs(30 * 24 * 3600);

/// Numbers order entries in this database only. The shared record confirms the exact content (NF-03).
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub number: u64,
    pub note: Value,
}

/// Distinguish a slow pipe from a crashed writer. Only another reply about the same issue for this session checks the lock.
struct Reply {
    path: PathBuf,
    _owner: std::fs::File,
}

impl Reply {
    fn start(database: &Path, ticket: &str) -> Result<Self> {
        let path = database.with_file_name(format!("reply-{ticket}"));
        let failed = |e| Error::Denied(format!("cannot protect the reply at {}: {e}", path.display()));
        let file = std::fs::File::create_new(&path).map_err(failed)?;
        file.lock().map_err(failed)?;
        Ok(Self { path, _owner: file })
    }

    fn check_interrupted(database: &Path, ticket: &str) -> Result<()> {
        let id = uuid::Uuid::parse_str(ticket).map_err(|_| Error::Denied("invalid reply marker".into()))?;
        let path = database.with_file_name(format!("reply-{id}"));
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(Error::Denied(format!("cannot check the earlier reply at {}: {e}", path.display()))),
        };
        file.try_lock().map_err(|_| Error::Denied("this session is still receiving an earlier reply. Wait for it before repeating the command".into()))?;
        drop(std::fs::remove_file(path));
        Ok(())
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        drop(std::fs::remove_file(&self.path));
    }
}

impl Pending {
    /// Count work without creating, upgrading or clearing this clone's local records during a preview.
    pub fn outstanding(folder: &Path) -> Result<(u64, u64)> {
        let (notes, replies, checkpoints) = Self::inspect(folder, None)?;
        Ok((notes, replies + checkpoints))
    }

    /// The empty fast path must not consult even the default member or the configured backend (NF-02).
    pub(crate) fn quiet(folder: &Path, scope: Option<&str>) -> Result<bool> {
        let (notes, _, checkpoints) = Self::inspect(folder, scope)?;
        Ok(notes == 0 && checkpoints == 0)
    }

    /// The number of the note that was stored last in this folder, delivered or not.
    pub(super) fn newest(folder: &Path) -> Result<i64> {
        let path = folder.join("pending.db");
        let read = || {
            Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?
                .query_row("SELECT number FROM last WHERE only=1", [], |row| row.get(0))
        };
        read().map_err(|e| describe(&path, &e, "Its notes stay where they are"))
    }

    /// Takes claims and waiting notes along to another folder. Of a folder that `home` is a copy of, only what came after that note. Doing it
    /// twice changes nothing. The notes keep their numbers, which are part of their receipts: one that had arrived before its reply was lost
    /// is so confirmed and not stored again. Returns what keeps it from being done.
    pub(super) fn bring(from: &Path, home: &Path, after: i64) -> Result<Option<&'static str>> {
        if Self::inspect(from, None)?.2 > 0 {
            return Ok(Some("a delivery was interrupted there. Repeat trk flush there"));
        }
        Self::follow(from, home, after).map(|()| None)
    }

    /// The same, also after an interrupted delivery, because nobody can repeat that at an address that is gone.
    pub(super) fn follow(from: &Path, home: &Path, after: i64) -> Result<()> {
        let path = from.join("pending.db");
        if !path.exists() {
            return Ok(());
        }
        Self::inspect(from, None)?;
        let origin = from.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let problem = |e: rusqlite::Error| describe(&path, &e, "Its claims stay where they are");
        let old = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(problem)?;
        let new = Self::open(home)?;
        new.checked(new.file.execute_batch(WORKED).and_then(|()| new.file.execute_batch(USED)).and_then(|()| new.file.execute_batch(BROUGHT)))?;
        let waiting = Self { file: old, path: path.clone() };
        let old = &waiting.file;
        let tx = new.checked(rusqlite::Transaction::new_unchecked(&new.file, TransactionBehavior::Immediate))?;
        for (table, columns) in
            [("held", "run,issue,session,seen"), ("worked", "session,issue,at"), ("counted", "session,at"), ("used", "run,input,cached,output")]
        {
            let there: bool = old.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name = ?1)", [table], |row| row.get(0)).map_err(problem)?;
            if !there {
                continue;
            }
            let count = columns.split(',').count();
            let mut query = old.prepare(&format!("SELECT {columns} FROM {table}")).map_err(problem)?;
            let rows = query
                .query_map([], |row| (0..count).map(|at| row.get::<_, rusqlite::types::Value>(at)).collect::<rusqlite::Result<Vec<_>>>())
                .map_err(problem)?;
            let places = vec!["?"; count].join(",");
            for row in rows {
                let row = row.map_err(problem)?;
                new.checked(tx.execute(&format!("INSERT OR IGNORE INTO {table} ({columns}) VALUES ({places})"), rusqlite::params_from_iter(row)))?;
            }
        }
        let known: Option<i64> = new.checked(tx.query_row("SELECT newest FROM brought WHERE origin = ?1", [&origin], |row| row.get(0)).optional())?;
        let (after, newest) = (known.unwrap_or(after), Self::newest(from)?);
        for held in waiting.held()? {
            for note in waiting.of(&held.run)?.into_iter().filter(|note| note.number.cast_signed() > after) {
                new.save(&tx, &held, &note.note, Some(note.number))?;
            }
        }
        new.checked(tx.execute("INSERT OR REPLACE INTO brought VALUES (?1, ?2)", params![origin, newest]))?;
        new.checked(tx.commit())
    }

    /// The last note that was brought along from a folder of this name.
    pub(super) fn brought(home: &Path, origin: &str) -> Result<Option<i64>> {
        let new = Self::open(home)?;
        new.checked(new.file.execute_batch(BROUGHT))?;
        new.checked(new.file.query_row("SELECT newest FROM brought WHERE origin = ?1", [origin], |row| row.get(0)).optional())
    }

    fn inspect(folder: &Path, scope: Option<&str>) -> Result<(u64, u64, u64)> {
        let path = folder.join("pending.db");
        let problem = |e: rusqlite::Error| describe(&path, &e, "Keep the original pending notes and check the client version");
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((0, 0, 0)),
            Ok(m) if m.is_file() => {}
            _ => return Err(Error::Denied("cannot inspect pending notes. Keep the original file and check access".into())),
        }
        let file = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(problem)?;
        let tx = file.unchecked_transaction().map_err(problem)?;
        let read = |sql| tx.query_row(sql, [], |row| row.get::<_, i64>(0)).map(i64::cast_unsigned).map_err(problem);
        let version = read("PRAGMA user_version")?;
        check_version(version)?;
        check_seals(&tx, version)?;
        let count = |sql| tx.query_row(sql, [scope], |row| row.get::<_, i64>(0)).map(i64::cast_unsigned).map_err(problem);
        let notes = count("SELECT COUNT(*) FROM notes WHERE ?1 IS NULL OR run=?1")?;
        let checkpoints = if version == 4 { Self::checkpoints(&tx, scope)?.len() as u64 } else { 0 };
        let replies = if read("SELECT COUNT(*) FROM sqlite_schema WHERE name='receipts'")? == 0 {
            0
        } else {
            read("SELECT COUNT(*) FROM receipts WHERE ticket IS NOT NULL")?
        };
        Ok((notes, replies, checkpoints))
    }

    pub fn open(folder: &Path) -> Result<Self> {
        let path = folder.join("pending.db");
        let file = open_file(folder, &path, SCHEMA)?;
        let pending = Self { file, path };
        // A note is reported as saved, so it must survive a power failure.
        pending.checked(pending.file.execute_batch("PRAGMA synchronous = FULL; PRAGMA fullfsync = ON;"))?;
        pending.checked(install_receipts(&pending.file))?;
        let protected = pending.snapshot(|| {
            let version = pending.version()?.cast_unsigned();
            check_version(version)?;
            check_seals(&pending.file, version)
        })??;
        if !protected {
            // A sender that already opened the old schema must not delete new rows by watermark (NF-03).
            let tx = pending.checked(rusqlite::Transaction::new_unchecked(&pending.file, TransactionBehavior::Immediate))?;
            pending.checked(tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS note_seals(number INTEGER PRIMARY KEY, run TEXT NOT NULL, digest TEXT NOT NULL);
                 CREATE TRIGGER IF NOT EXISTS sealed_note BEFORE DELETE ON notes
                 WHEN EXISTS(SELECT 1 FROM note_seals WHERE number=OLD.number)
                 BEGIN SELECT RAISE(ABORT,'pending note needs exact confirmation'); END;",
            ))?;
            pending.checked(tx.commit())?;
        }
        Ok(pending)
    }

    fn checked<T>(&self, result: rusqlite::Result<T>) -> Result<T> {
        result.map_err(|e| describe(&self.path, &e, "It holds notes that were not shared yet"))
    }

    /// Keep the local claims and waiting notes stable while the CLI renders one selection.
    /// Another number after another command has stored or delivered a note.
    pub fn stamp(&self) -> Result<i64> {
        self.checked(stamp(&self.file))
    }

    pub fn snapshot<T>(&self, read: impl FnOnce() -> T) -> Result<T> {
        let tx = self.checked(self.file.unchecked_transaction())?;
        // A deferred transaction is pinned by its first read. Pin before the copy, so publishing cannot remove a note from both snapshots.
        self.checked(tx.query_row("SELECT number FROM last WHERE only=1", [], |_| Ok(())))?;
        let result = read();
        self.checked(tx.commit())?;
        Ok(result)
    }

    /// Serialize only explicit checkpoint commands. Ordinary notes may still arrive while a publication is outstanding.
    pub(crate) fn checkpoint_lock(&self) -> Result<std::fs::File> {
        use std::os::unix::fs::OpenOptionsExt;
        let path = self.path.with_file_name("checkpoint.lock");
        let file = std::fs::File::options()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
            .map_err(|e| Error::Denied(format!("cannot protect the checkpoint: {e}")))?;
        file.try_lock().map_err(|_| Error::Denied("a checkpoint is still in progress in this clone. Let it finish before retrying".into()))?;
        Ok(file)
    }

    /// The selection is durable even if automatic delivery already acknowledged its local rows.
    pub(crate) fn checkpoint(&self, intent: &str, scope: Option<&str>) -> Result<Option<Checkpoint>> {
        if self.version()? < 4 {
            return Ok(None);
        }
        Ok(Self::checkpoints(&self.file, scope)?.into_iter().find(|c| c.intent == intent))
    }

    /// Check the envelope before filtering. A damaged intent or scope must not make an old checkpoint disappear.
    fn checkpoints(file: &Connection, scope: Option<&str>) -> Result<Vec<Checkpoint>> {
        let damaged = || Error::Denied("cannot verify the interrupted checkpoint. Keep this clone and restore its original pending database".into());
        let mut query = file.prepare("SELECT intent,scope,selection,seal FROM checkpoints").map_err(|_| damaged())?;
        let rows = query
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?)))
            .map_err(|_| damaged())?;
        let mut pending = Vec::new();
        for row in rows {
            let (intent, owner, raw, seal) = row.map_err(|_| damaged())?;
            if seal != super::digest(&(&intent, &owner, &raw)) {
                return Err(damaged());
            }
            if scope.is_some() && scope != owner.as_deref() {
                continue;
            }
            let groups: Groups = serde_json::from_str(&raw).map_err(|_| damaged())?;
            if groups.is_empty()
                || groups
                    .iter()
                    .any(|(run, notes)| owner.as_ref().is_some_and(|id| *id != run.id) || notes.is_empty() || notes.iter().any(|n| n.note.owner() != Some(run)))
            {
                return Err(damaged());
            }
            pending.push(Checkpoint { groups, seal, intent });
        }
        Ok(pending)
    }

    fn version(&self) -> Result<i64> {
        self.checked(self.file.query_row("PRAGMA user_version", [], |row| row.get(0)))
    }

    /// NF-04. Selecting outside this transaction could include a later note, or miss a note acknowledged by a second sender.
    pub(crate) fn freeze<E: From<Error>>(
        &self,
        intent: &str,
        scope: Option<&str>,
        append: Option<(&Held, &Value)>,
        select: impl FnOnce() -> std::result::Result<Groups, E>,
    ) -> std::result::Result<Option<Checkpoint>, E> {
        let tx = self.checked(rusqlite::Transaction::new_unchecked(&self.file, TransactionBehavior::Immediate))?;
        if let Some((held, note)) = append {
            self.save(&tx, held, note, None)?;
        }
        let groups = select()?;
        if groups.is_empty() {
            if append.is_some() {
                return Err(Error::Denied("cannot confirm the note's original run. Check the claim".into()).into());
            }
            if self.version()? == 4
                && self.checked(tx.query_row("SELECT EXISTS(SELECT 1 FROM checkpoints WHERE ?1 IS NULL OR scope=?1)", [scope], |row| row.get::<_, bool>(0)))?
            {
                return Err(Error::Denied("an earlier checkpoint is unconfirmed. Repeat its original command in the original session".into()).into());
            }
            return Ok(None);
        }
        if self.version()? < 4 {
            self.checked(tx.execute_batch(
                "CREATE TABLE checkpoints(intent TEXT PRIMARY KEY NOT NULL, scope TEXT, selection TEXT NOT NULL, seal TEXT NOT NULL);
                PRAGMA user_version=4;",
            ))?;
        }
        let raw = serde_json::to_string(&groups).expect("serializable pending notes");
        let seal = super::digest(&(intent, scope, &raw));
        self.checked(tx.execute("INSERT INTO checkpoints VALUES(?1,?2,?3,?4)", params![intent, scope, raw, seal]))?;
        self.checked(tx.commit())?;
        Ok(Some(Checkpoint { groups, seal, intent: intent.to_owned() }))
    }

    pub(crate) fn received(&self, checkpoint: &Checkpoint) -> Result<()> {
        if self.checked(self.file.execute("DELETE FROM checkpoints WHERE intent=?1 AND seal=?2", params![checkpoint.intent, checkpoint.seal]))? != 1 {
            return Err(Error::Denied("the checkpoint receipt changed. Keep this clone and check its pending database".into()));
        }
        Ok(())
    }

    /// An absent local row can only report an existing shared confirmation. It can never become new work after history loss.
    pub(crate) fn acknowledged(&self, checkpoint: &Checkpoint) -> Result<std::collections::BTreeSet<u64>> {
        let mut missing = std::collections::BTreeSet::new();
        let mut query = self.checked(
            self.file.prepare("SELECT n.run,n.note,s.digest FROM notes n LEFT JOIN note_seals s ON n.number=s.number AND n.run=s.run WHERE n.number=?1"),
        )?;
        for (run, notes) in &checkpoint.groups {
            for row in notes {
                let found: Option<(String, String, Option<String>)> =
                    self.checked(query.query_row([row.number.cast_signed()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional())?;
                let expected = serde_json::to_value(&row.note).expect("serializable pending note");
                match found {
                    Some((id, raw, Some(seal)))
                        if id == run.id
                            && serde_json::from_str::<Value>(&raw).ok().as_ref() == Some(&expected)
                            && seal == super::digest(&(row.number, &id, &expected)) => {}
                    None => {
                        missing.insert(row.number);
                    }
                    _ => return Err(Error::Denied(format!("pending note {} changed. Keep this clone and check the original contents", row.number))),
                }
            }
        }
        Ok(missing)
    }

    /// Store the progress and its route in the same full-sync transaction (NF-03).
    pub(crate) fn enqueue(&self, held: &Held, note: &Value) -> Result<u64> {
        let tx = self.checked(rusqlite::Transaction::new_unchecked(&self.file, TransactionBehavior::Immediate))?;
        let number = self.save(&tx, held, note, None)?;
        self.checked(tx.commit())?;
        Ok(number)
    }

    /// `number` is the one that it has had in another folder.
    fn save(&self, tx: &rusqlite::Transaction<'_>, held: &Held, note: &Value, number: Option<u64>) -> Result<u64> {
        let current: Option<i64> = self.checked(tx.query_row("SELECT issue FROM held WHERE run=?1", [&held.run], |r| r.get(0)).optional())?;
        if current.is_some_and(|n| n.cast_unsigned() != held.issue) {
            return Err(Error::Denied("a different claim has this run. Keep the pending notes and check the original tracker".into()));
        }
        self.checked(tx.execute("INSERT OR IGNORE INTO held VALUES (?1,?2,?3,'{}')", params![held.run, held.issue.cast_signed(), held.session]))?;
        // They come from the clock, so two folders have hardly ever the same one.
        let taken = |number: &u64| tx.query_row("SELECT EXISTS(SELECT 1 FROM notes WHERE number = ?1)", [number.cast_signed()], |row| row.get::<_, bool>(0));
        let kept = match number {
            Some(number) if !self.checked(taken(&number))? => Some(number),
            _ => None,
        };
        let number = if let Some(number) = kept {
            self.checked(tx.execute("UPDATE last SET number = max(number, ?1)", [number.cast_signed()]))?;
            self.checked(tx.execute("INSERT INTO notes VALUES (?1,?2,?3)", params![number.cast_signed(), held.run, note.to_string()]))?;
            number
        } else {
            self.checked(Self::insert(tx, &held.run, note))?
        };
        let seal = super::digest(&(number, &held.run, note));
        self.checked(tx.execute("INSERT INTO note_seals VALUES (?1,?2,?3)", params![number.cast_signed(), held.run, seal]))?;
        if self.version()? < 3 {
            self.checked(tx.execute_batch("PRAGMA user_version=3;"))?;
        }
        Ok(number)
    }

    fn insert(tx: &Connection, run: &str, note: &Value) -> rusqlite::Result<u64> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_micros()).unwrap_or(0));
        let number: i64 = tx.query_row("UPDATE last SET number = max(number + 1, ?1) RETURNING number", [now], |row| row.get(0))?;
        tx.execute("INSERT INTO notes VALUES (?1,?2,?3)", params![number, run, note.to_string()])?;
        Ok(number.cast_unsigned())
    }

    pub fn add(&mut self, run: &str, note: &Value) -> Result<u64> {
        let tx = self.checked(rusqlite::Transaction::new_unchecked(&self.file, TransactionBehavior::Immediate))?;
        let n = self.checked(Self::insert(&tx, run, note))?;
        self.checked(tx.commit())?;
        Ok(n)
    }

    /// The waiting notes of a run, oldest first.
    pub fn of(&self, run: &str) -> Result<Vec<Note>> {
        let rows = self
            .file
            .prepare_cached(
                "SELECT n.number,n.note,s.digest FROM notes n LEFT JOIN note_seals s ON n.number=s.number AND s.run=n.run WHERE n.run=?1 ORDER BY n.number",
            )
            .and_then(|mut q| q.query_map([run], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<(i64, String, Option<String>)>>>());
        self.checked(rows)?
            .into_iter()
            .map(|(number, data, seal)| {
                let number = number.cast_unsigned();
                let note: Value = serde_json::from_str(&data).map_err(|e| Error::Denied(format!("cannot read pending note {number}: {e}. Keep this clone")))?;
                if seal.as_ref().is_some_and(|v| *v != super::digest(&(number, run, &note))) || seal.is_none() && note.get("source").is_some() {
                    return Err(Error::Denied(format!("cannot verify pending note {number}. Keep this clone and restore the original note")));
                }
                Ok(Note { number, note })
            })
            .collect()
    }

    /// A concurrent acknowledgement is harmless. A changed row or an arrival outside the selection is never consumed.
    pub(crate) fn acknowledge(&self, groups: &[(crate::rules::RunRef, Vec<crate::rules::Waiting>)]) -> Result<()> {
        if groups.iter().all(|(_, rows)| rows.is_empty()) {
            return Ok(());
        }
        let tx = self.checked(rusqlite::Transaction::new_unchecked(&self.file, TransactionBehavior::Immediate))?;
        for (run, rows) in groups {
            for row in rows {
                let stored: Option<(String, String)> = self.checked(
                    tx.query_row("SELECT run,note FROM notes WHERE number=?1", [row.number.cast_signed()], |r| Ok((r.get(0)?, r.get(1)?))).optional(),
                )?;
                let Some((owner, data)) = stored else { continue };
                let expected = serde_json::to_value(&row.note).expect("serializable note");
                let seal = super::digest(&(row.number, &run.id, &expected));
                if owner != run.id
                    || serde_json::from_str::<Value>(&data).ok().as_ref() != Some(&expected)
                    || self.checked(
                        tx.execute("DELETE FROM note_seals WHERE number=?1 AND run=?2 AND digest=?3", params![row.number.cast_signed(), run.id, seal]),
                    )? != 1
                {
                    return Err(Error::Denied(format!("pending note {} changed. Keep this clone and check its contents", row.number)));
                }
                self.checked(tx.execute("DELETE FROM notes WHERE number=?1", [row.number.cast_signed()]))?;
            }
        }
        self.checked(tx.commit())?;
        Ok(())
    }

    /// Registers a newly acquired claim.
    pub fn hold(&mut self, held: &Held) -> Result<()> {
        let seen = serde_json::to_string(&held.seen).expect("a map of numbers");
        let result = self.file.execute("INSERT OR REPLACE INTO held VALUES (?1, ?2, ?3, ?4)", params![held.run, held.issue.cast_signed(), held.session, seen]);
        self.checked(result)?;
        // A handover forgets the claim, but the session still wants to see what became of it (CT-01). An older trk leaves this table alone.
        let Some(session) = &held.session else { return Ok(()) };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_micros()).unwrap_or(0));
        let result = self.file.execute_batch(WORKED).and_then(|()| {
            self.file.execute("INSERT OR REPLACE INTO worked VALUES (?1, ?2, ?3)", params![session, held.issue.cast_signed(), now])?;
            self.file.execute("DELETE FROM worked WHERE at < ?1", [now - i64::try_from(REMEMBERED.as_micros()).unwrap_or(i64::MAX)])?;
            // A run that nobody counts from here on would show too little, so nothing is known about it then.
            self.file.execute_batch(USED)?;
            self.file.execute("DELETE FROM used WHERE run = ?1 AND NOT EXISTS (SELECT 1 FROM counted WHERE session = ?2)", params![held.run, session])?;
            self.file.execute("INSERT OR IGNORE INTO used SELECT ?1, 0, 0, 0 FROM counted WHERE session = ?2", params![held.run, session])
        });
        self.checked(result).map(drop)
    }

    /// Adds what a session has used since the last report to its live runs, in equal parts. A run that it held before its first report
    /// is left out, because its beginning is not known. Only the caller knows which are live: an ended one stays here for a repeated command.
    pub fn spend(&mut self, session: &str, live: &[String], [input, cached, output]: [u64; 3]) -> Result<()> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_micros()).unwrap_or(0));
        let write = || {
            self.file.execute_batch(USED)?;
            let tx = self.file.unchecked_transaction()?;
            tx.execute("INSERT OR REPLACE INTO counted VALUES (?1, ?2)", params![session, now])?;
            tx.execute("DELETE FROM counted WHERE at < ?1", [now - i64::try_from(REMEMBERED.as_micros()).unwrap_or(i64::MAX)])?;
            let runs = tx
                .prepare("SELECT run FROM used JOIN held USING (run) WHERE held.session = ?1 ORDER BY run")?
                .query_map([session], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let runs: Vec<_> = runs.into_iter().filter(|run| live.contains(run)).collect();
            for (index, run) in runs.iter().enumerate() {
                let (count, index) = (runs.len() as u64, index as u64);
                let [input, cached, output] = [input, cached, output].map(|all| (all / count + u64::from(index < all % count)).cast_signed());
                tx.execute(
                    "UPDATE used SET input = input + ?2, cached = cached + ?3, output = output + ?4 WHERE run = ?1",
                    params![run, input, cached, output],
                )?;
            }
            tx.commit()
        };
        self.checked(write())
    }

    pub fn used(&self) -> Result<BTreeMap<String, Tokens>> {
        let known = self.file.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='used')", [], |row| row.get::<_, bool>(0));
        if !self.checked(known)? {
            return Ok(BTreeMap::new());
        }
        let count = |n: i64| Count::Exact(n.cast_unsigned());
        let rows = self.file.prepare_cached("SELECT run, input, cached, output FROM used").and_then(|mut query| {
            let row = |row: &rusqlite::Row| Ok((row.get(0)?, Tokens { input: count(row.get(1)?), cached: count(row.get(2)?), output: count(row.get(3)?) }));
            query.query_map([], row)?.collect::<rusqlite::Result<_>>()
        });
        self.checked(rows)
    }

    /// What a session has claimed, also after it handed the issue over.
    pub fn worked(&self, session: &str) -> Result<Vec<u64>> {
        let known = self.file.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='worked')", [], |row| row.get::<_, bool>(0));
        if !self.checked(known)? {
            return Ok(Vec::new());
        }
        let rows = self
            .file
            .prepare_cached("SELECT issue FROM worked WHERE session=?1 ORDER BY at")
            .and_then(|mut query| query.query_map([session], |row| Ok(row.get::<_, i64>(0)?.cast_unsigned()))?.collect::<rusqlite::Result<Vec<_>>>());
        self.checked(rows)
    }

    /// A slow reply cannot resurrect a forgotten claim or overrule another delivered reply (CL-35).
    /// Forgets parts that are no longer in the batch of a claim. If one comes back, it is new to its worker.
    pub fn parts_left(&self, run: &str, parts: &[u64]) -> Result<()> {
        let tx = self.checked(rusqlite::Transaction::new_unchecked(&self.file, TransactionBehavior::Immediate))?;
        let saved: Option<String> = self.checked(tx.query_row("SELECT seen FROM held WHERE run=?1", [run], |r| r.get(0)).optional())?;
        if let Some(mut seen) = saved.and_then(|text| serde_json::from_str::<BTreeMap<u64, usize>>(&text).ok()) {
            seen.retain(|number, _| !parts.contains(number));
            let seen = serde_json::to_string(&seen).expect("a map of numbers");
            self.checked(tx.execute("UPDATE held SET seen=?1 WHERE run=?2", params![seen, run]))?;
        }
        self.checked(tx.commit())
    }

    pub fn observed(&self, held: &Held) -> Result<()> {
        let tx = self.checked(rusqlite::Transaction::new_unchecked(&self.file, TransactionBehavior::Immediate))?;
        let key = params![held.run, held.issue.cast_signed(), held.session];
        let saved: Option<String> =
            self.checked(tx.query_row("SELECT seen FROM held WHERE run=?1 AND issue=?2 AND session IS ?3", key, |r| r.get(0)).optional())?;
        if let Some(saved) = saved {
            let mut merged: BTreeMap<u64, usize> = serde_json::from_str(&saved).unwrap_or_default();
            for (&number, &count) in &held.seen {
                let prior = merged.entry(number).or_default();
                *prior = (*prior).max(count);
            }
            let seen = serde_json::to_string(&merged).expect("a map of numbers");
            self.checked(tx.execute("UPDATE held SET seen=?1 WHERE run=?2", params![seen, held.run]))?;
        }
        self.checked(tx.commit())
    }

    /// Leaves out a claim that was copied along and its notes up to this number, because this tracker does not know it. They are kept where they
    /// were copied from.
    pub fn leave_out(&self, run: &str, newest: i64) -> Result<()> {
        let tx = self.checked(rusqlite::Transaction::new_unchecked(&self.file, TransactionBehavior::Immediate))?;
        let sealed: bool = self.checked(tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='note_seals')", [], |row| row.get(0)))?;
        if sealed {
            self.checked(tx.execute("DELETE FROM note_seals WHERE run = ?1 AND number <= ?2", params![run, newest]))?;
        }
        self.checked(tx.execute("DELETE FROM notes WHERE run = ?1 AND number <= ?2", params![run, newest]))?;
        self.checked(tx.execute("DELETE FROM held WHERE run = ?1 AND NOT EXISTS (SELECT 1 FROM notes WHERE run = ?1)", [run]))?;
        // An interrupted delivery of these notes belongs to the other tracker too.
        if self.version()? == 4 {
            for checkpoint in Self::checkpoints(&tx, None)?.iter().filter(|one| one.groups.iter().any(|(of, _)| of.id == run)) {
                self.checked(tx.execute("DELETE FROM checkpoints WHERE intent = ?1", [&checkpoint.intent]))?;
            }
        }
        self.checked(tx.commit())
    }

    pub fn held(&self) -> Result<Vec<Held>> {
        let rows = self.file.prepare_cached("SELECT run, issue, session, seen FROM held ORDER BY rowid").and_then(|mut query| {
            query.query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)?, row.get(2)?, row.get::<_, String>(3)?)))?.collect::<rusqlite::Result<Vec<_>>>()
        });
        let read = |(run, issue, session, seen): (String, i64, Option<String>, String)| Held {
            run,
            issue: issue.cast_unsigned(),
            session,
            seen: serde_json::from_str(&seen).unwrap_or_default(),
        };
        Ok(self.checked(rows)?.into_iter().map(read).collect())
    }

    /// Forgets a claim, unless notes of it still wait: they could not be delivered without it.
    pub fn let_go(&mut self, run: &str) -> Result<()> {
        let result = self.file.execute("DELETE FROM held WHERE run = ?1 AND NOT EXISTS (SELECT 1 FROM notes WHERE run = ?1)", [run]).and_then(|_| {
            self.file.execute_batch(USED)?;
            self.file.execute("DELETE FROM used WHERE run NOT IN (SELECT run FROM held)", [])
        });
        self.checked(result).map(drop)
    }

    /// A caller already knows submitted values, so no reply or intermediate commit is needed.
    pub fn show(&mut self, issue: u64, session: &str, shown: &Shown) -> Result<()> {
        let tx = self.checked(self.file.unchecked_transaction())?;
        let ticket = uuid::Uuid::new_v4().to_string();
        self.reserve(session, [(issue, shown)], &ticket)?;
        self.confirm(session, [(issue, shown)], &ticket)?;
        self.checked(tx.commit())
    }

    /// Keep a durable uncertainty marker across output without holding a writer while a pipe drains. A missing receipt (`None`)
    /// leaves the marker in place because either numbering may now be in use (CL-24).
    pub fn deliver(&mut self, session: &str, fields: &[(u64, Shown)], print: impl FnOnce() -> Option<bool>) -> Result<bool> {
        if fields.is_empty() {
            return Ok(print().unwrap_or(false));
        }
        let ticket = uuid::Uuid::new_v4().to_string();
        let tx = self.checked(self.file.unchecked_transaction())?;
        self.reserve(session, fields.iter().map(|(issue, shown)| (*issue, shown)), &ticket)?;
        let _reply = Reply::start(&self.path, &ticket)?;
        self.checked(tx.commit())?;
        let Some(delivered) = print() else { return Ok(false) };
        let tx = self.checked(self.file.unchecked_transaction())?;
        let visible = fields.iter().filter(|_| delivered).map(|(issue, shown)| (*issue, shown));
        self.confirm(session, visible, &ticket)?;
        self.checked(tx.commit())?;
        Ok(delivered)
    }

    fn reserve<'a>(&self, session: &str, fields: impl IntoIterator<Item = (u64, &'a Shown)>, ticket: &str) -> Result<()> {
        // A claim and its requirements can be two entries for the same issue. Losing an unchanged or omitted description cannot undo a prior read.
        let mut issues = BTreeMap::new();
        for (number, shown) in fields {
            let text = issues.entry(number).or_insert(None);
            if shown.description.is_some() {
                *text = shown.description.as_deref();
            }
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let seconds = |d: Duration| i64::try_from(d.as_secs()).unwrap_or(0);
        let expired = seconds(now.saturating_sub(REMEMBERED));
        self.checked(self.file.execute("DELETE FROM receipts WHERE at < ?1", [expired]))?;
        self.checked(self.file.execute("DELETE FROM shown WHERE at < ?1", [expired]))?;
        let mut current = self.checked(self.file.prepare("SELECT ticket FROM receipts WHERE issue=?1 AND session=?2 AND ticket IS NOT NULL"))?;
        let mut reserve = self.checked(self.file.prepare(
            "INSERT INTO receipts (issue,session,run,criteria,at,ticket,uncertain,pending_text) VALUES (?1,?2,
               (SELECT run FROM shown WHERE issue=?1 AND session=?2),
               (SELECT CASE WHEN criteria IS NOT NULL THEN '[]' END FROM shown WHERE issue=?1 AND session=?2),?3,?4,
               EXISTS(SELECT 1 FROM shown WHERE issue=?1 AND session=?2),?5 IS NOT NULL)
             ON CONFLICT DO UPDATE SET
               pending_text=?5 IS NOT NULL AND ?5 IS NOT description, at=excluded.at, ticket=excluded.ticket
             WHERE ticket IS NULL",
        ))?;
        for (issue, description) in issues {
            let previous = current.query_row(params![issue.cast_signed(), session], |row| row.get::<_, String>(0)).optional();
            if let Some(other) = self.checked(previous)?
                && other != ticket
            {
                Reply::check_interrupted(&self.path, &other)?;
                // Retire the dead reply inside the reservation transaction. A known projection cannot change
                // the description. Direct ticket replacements remain conservative for older clients (CL-27).
                self.checked(self.file.execute(
                    "UPDATE receipts SET description=CASE WHEN NOT pending_text THEN description END,
                     uncertain=uncertain OR pending_text, criteria='[]',run='',ticket=NULL
                     WHERE issue=?1 AND session=?2",
                    params![issue.cast_signed(), session],
                ))?;
            }
            self.checked(reserve.execute(params![issue.cast_signed(), session, seconds(now), ticket, description]))?;
        }
        Ok(())
    }

    fn confirm<'a>(&self, session: &str, fields: impl IntoIterator<Item = (u64, &'a Shown)>, ticket: &str) -> Result<()> {
        let mut write = self.checked(self.file.prepare(
            "UPDATE receipts SET description=coalesce(?1,description), uncertain=CASE WHEN ?1 IS NULL THEN uncertain ELSE 0 END,
             run=coalesce(?2,run), criteria=coalesce(?3,criteria),
             answers=CASE WHEN ?7 IS NULL THEN answers ELSE json_patch(coalesce(answers,'{}'),?7) END
             WHERE issue=?4 AND session=?5 AND ticket=?6",
        ))?;
        for (issue, shown) in fields {
            let criteria = shown.criteria.as_ref().map(|texts| serde_json::json!(texts).to_string());
            let answers = (!shown.answers.is_empty()).then(|| serde_json::json!(shown.answers).to_string());
            if self.checked(write.execute(params![shown.description, shown.run, criteria, issue.cast_signed(), session, ticket, answers]))? != 1 {
                return Err(Error::Denied("overlapping replies for this session. Read the issue again with trk show before using numbers".into()));
            }
        }
        self.checked(self.file.execute("UPDATE receipts SET ticket=NULL,pending_text=1 WHERE session=?1 AND ticket=?2", params![session, ticket]))?;
        Ok(())
    }

    pub fn shown(&self, issue: u64, session: &str) -> Result<Shown> {
        self.read_evidence(issue, session, false)
    }

    /// The caller can supply a correction in the refusal itself. An interrupted read proves nothing.
    pub(crate) fn for_correction(&self, issue: u64, session: &str) -> Result<Shown> {
        self.read_evidence(issue, session, true)
    }

    fn read_evidence(&self, issue: u64, session: &str, can_correct: bool) -> Result<Shown> {
        // A confirmed description from an older writer is evidence too. Only the new writer can clear the flag.
        let row = self.file.query_row(
            "SELECT description,run,criteria,ticket,uncertain AND description IS NULL,answers FROM receipts WHERE issue=?1 AND session=?2
             UNION ALL SELECT NULL,run,CASE WHEN criteria IS NOT NULL THEN '[]' END,NULL,1,NULL FROM shown WHERE issue=?1 AND session=?2 LIMIT 1",
            params![issue.cast_signed(), session],
            |row| {
                let criteria = row.get::<_, Option<String>>(2)?.map(|texts| serde_json::from_str(&texts).unwrap_or_default());
                let answers = row
                    .get::<_, Option<String>>(5)?
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()
                    .map_err(|e| rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e)))?
                    .unwrap_or_default();
                let shown = Shown { description: row.get(0)?, run: row.get(1)?, criteria, uncertain_description: row.get(4)?, answers };
                Ok((shown, row.get::<_, Option<String>>(3)?))
            },
        );
        match self.checked(row.optional())? {
            Some((shown, Some(ticket))) if can_correct => {
                Reply::check_interrupted(&self.path, &ticket)?;
                // Only confirmation writes answers, so this ticket could not have changed them.
                Ok(Shown { uncertain_description: true, answers: shown.answers, ..Shown::default() })
            }
            Some((_, Some(_))) => Err(Error::Denied("an earlier reply was interrupted. Read it with trk show or trk milestone and try again".into())),
            Some((shown, None)) => Ok(shown),
            None => Ok(Shown::default()),
        }
    }

    /// The runs with waiting notes.
    pub fn runs(&self) -> Result<Vec<String>> {
        let rows = self
            .file
            .prepare_cached("SELECT DISTINCT run FROM notes ORDER BY run")
            .and_then(|mut query| query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<_>>>());
        self.checked(rows)
    }

    /// Forgets the notes of a run up to and including `number`. Call this only after the shared state has accepted them.
    pub fn delivered(&mut self, run: &str, number: u64) -> Result<()> {
        let result = self.file.execute("DELETE FROM notes WHERE run = ?1 AND number <= ?2", params![run, number.cast_signed()]);
        self.checked(result).map(drop)
    }
}
