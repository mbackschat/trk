//! What a member follows, `docs/specs/mine.md`. It lies outside the repository, so nobody else sees it, and it neither changes nor claims an issue.
use super::copy::{describe, open_file};
use crate::{rules::Read, storage::Result};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

const SCHEMA: &str = "
    CREATE TABLE followed (
        member TEXT NOT NULL, what TEXT NOT NULL, team TEXT NOT NULL, place INTEGER NOT NULL, events INTEGER NOT NULL, comments INTEGER NOT NULL, waiting INTEGER NOT NULL,
        PRIMARY KEY (member, what)
    );
    PRAGMA user_version = 2;
";

pub struct Focus {
    file: Connection,
    path: PathBuf,
    member: String,
}

pub struct Followed {
    /// The number of an issue, or `view:` and the name of a view.
    pub what: String,
    /// The list, empty for none.
    pub list: String,
    pub read: Read,
    /// Whether it waited for something when its member last looked.
    pub waiting: bool,
}

/// How much of an issue its follower knows.
#[derive(Clone, Debug)]
pub struct Seen {
    pub what: String,
    pub events: u32,
    pub comments: u32,
    pub waiting: bool,
}

impl Focus {
    pub fn open(folder: &Path, member: &str) -> Result<Self> {
        let path = folder.join("focus.db");
        Ok(Self { file: open_file(folder, &path, SCHEMA)?, path, member: member.into() })
    }

    fn checked<T>(&self, result: rusqlite::Result<T>) -> Result<T> {
        result.map_err(|e| describe(&self.path, &e, "Move it away to start with an empty list"))
    }

    /// Lists in the order in which they were begun.
    pub fn list(&self) -> Result<Vec<Followed>> {
        let all = || {
            let mut query = self.file.prepare(
                "SELECT what, team, events, comments, waiting FROM followed AS f WHERE member = ?1
                 ORDER BY team <> '', (SELECT min(place) FROM followed WHERE member = ?1 AND team = f.team), place",
            )?;
            let row = |r: &rusqlite::Row| Ok(Followed { what: r.get(0)?, list: r.get(1)?, read: Read::To(r.get(2)?, r.get(3)?), waiting: r.get(4)? });
            query.query_map([&self.member], row)?.collect()
        };
        self.checked(all())
    }

    /// In the given order. Without a list and without `first`, what is followed already keeps its place.
    pub fn follow(&self, items: &[Seen], list: Option<&str>, first: bool) -> Result<()> {
        let all = || {
            let tx = self.file.unchecked_transaction()?;
            let edge = if first { "min(place) - ?2" } else { "max(place) + 1" };
            let start: i64 = tx.query_row(
                &format!("SELECT coalesce({edge}, 0) FROM followed WHERE member = ?1 AND ?2 >= 0"),
                params![self.member, items.len().cast_signed()],
                |r| r.get(0),
            )?;
            for (place, item) in (start..).zip(items) {
                tx.execute(
                    "INSERT INTO followed VALUES (?1, ?2, ?3, ?4, ?5, ?8, ?9) ON CONFLICT DO UPDATE
                     SET place = iif(?6, excluded.place, place), team = iif(?7, excluded.team, team)",
                    params![
                        self.member,
                        item.what,
                        list.unwrap_or_default(),
                        place,
                        item.events,
                        first || list.is_some(),
                        list.is_some(),
                        item.comments,
                        item.waiting
                    ],
                )?;
            }
            tx.commit()
        };
        self.checked(all())
    }

    /// Returns what was there.
    pub fn stop(&self, items: &[String], list: Option<&str>) -> Result<usize> {
        let all = || {
            let tx = self.file.unchecked_transaction()?;
            let mut gone = 0;
            for what in items {
                gone += tx.execute("DELETE FROM followed WHERE member = ?1 AND what = ?2", [&self.member, what])?;
            }
            if let Some(list) = list.filter(|_| items.is_empty()) {
                gone += tx.execute("DELETE FROM followed WHERE member = ?1 AND team = ?2", [self.member.as_str(), list])?;
            }
            tx.commit()?;
            Ok(gone)
        };
        self.checked(all())
    }

    pub fn rename(&self, list: &str, to: &str) -> Result<usize> {
        self.checked(self.file.execute("UPDATE followed SET team = ?3 WHERE member = ?1 AND team = ?2", [&self.member, list, to]))
    }

    pub fn looked(&self, seen: &[Seen]) -> Result<()> {
        let all = || {
            let tx = self.file.unchecked_transaction()?;
            for item in seen {
                // Two terminals can look at the same moment, and the later one has seen more.
                tx.execute(
                    "UPDATE followed SET events = max(events, ?3), comments = max(comments, ?4), waiting = ?5 WHERE member = ?1 AND what = ?2",
                    params![self.member, item.what, item.events, item.comments, item.waiting],
                )?;
            }
            tx.commit()
        };
        self.checked(all())
    }
}
