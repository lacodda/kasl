//! The day's nudges already given, so a restarted watcher does not repeat one.
//!
//! A row is a kind of nudge and what it was about: the day left open, the day
//! whose report was not sent, the week summed up. The break's nudge repeats by
//! design and is counted by the watcher as it goes, not here.

use crate::db::db::Db;
use anyhow::Result;
use chrono::{Duration, Local, NaiveDateTime};
use rusqlite::{Connection, params};

pub(crate) const SCHEMA_NUDGES: &str = "CREATE TABLE IF NOT EXISTS nudges (
    kind TEXT NOT NULL,
    about TEXT NOT NULL,
    shown_at TIMESTAMP NOT NULL,
    PRIMARY KEY (kind, about)
)";

/// How long a row is kept. Nothing is nudged about a day older than a week.
const KEEP_DAYS: i64 = 60;

const INSERT: &str = "INSERT OR IGNORE INTO nudges (kind, about, shown_at) VALUES (?1, ?2, ?3)";
const EXISTS: &str = "SELECT EXISTS (SELECT 1 FROM nudges WHERE kind = ?1 AND about = ?2)";
const DELETE_OLD: &str = "DELETE FROM nudges WHERE shown_at < ?1";

/// Access to the nudges given.
pub struct Nudges {
    conn: Connection,
}

impl Nudges {
    pub fn new() -> Result<Self> {
        Ok(Self { conn: Db::new()?.conn })
    }

    /// Whether this one was given already.
    pub fn given(&self, kind: &str, about: &str) -> Result<bool> {
        Ok(self.conn.query_row(EXISTS, params![kind, about], |row| row.get(0))?)
    }

    /// Notes that it was, and forgets the ones nobody will ask about again.
    pub fn give(&mut self, kind: &str, about: &str) -> Result<()> {
        let now: NaiveDateTime = Local::now().naive_local();
        self.conn.execute(INSERT, params![kind, about, now])?;
        self.conn.execute(DELETE_OLD, params![now - Duration::days(KEEP_DAYS)])?;
        Ok(())
    }
}
