//! Inbox toasts the quiet hours hold back, kept until they end.
//!
//! In the database rather than in the poller's memory, because the quiet hours
//! people ask for are evenings, and an evening usually ends with the machine
//! switched off. One row per issue: by morning the last word about it is the
//! one that matters, with one exception - what a rule calls urgent is not
//! talked down by a smaller change that came after it.

use crate::db::db::Db;
use anyhow::Result;
use chrono::{Local, NaiveDateTime};
use rusqlite::{Connection, OptionalExtension, params};

pub(crate) const SCHEMA_HELD_TOASTS: &str = "CREATE TABLE IF NOT EXISTS held_toasts (
    issue_key TEXT NOT NULL PRIMARY KEY,
    kind TEXT NOT NULL,
    detail TEXT,
    held_at TIMESTAMP NOT NULL
)";

const SELECT_ONE: &str = "SELECT kind, detail FROM held_toasts WHERE issue_key = ?1";
const SELECT_ALL: &str = "SELECT issue_key, kind, detail FROM held_toasts ORDER BY held_at, rowid";
const DELETE_ALL: &str = "DELETE FROM held_toasts";
const REPLACE: &str = "INSERT INTO held_toasts (issue_key, kind, detail, held_at) VALUES (?1, ?2, ?3, ?4)
    ON CONFLICT(issue_key) DO UPDATE SET kind = excluded.kind, detail = excluded.detail, held_at = excluded.held_at";

/// What there was to say about an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    New,
    /// It moved: the change in words.
    Changed(String),
    /// It left the inbox.
    Gone,
    /// It was resolved while its task is still open.
    Resolved,
    /// A rule calls it urgent: the rule's name.
    Urgent(String),
    /// Its snooze ran out.
    Snoozed,
}

impl Held {
    fn parts(&self) -> (&'static str, Option<&str>) {
        match self {
            Held::New => ("new", None),
            Held::Changed(change) => ("changed", Some(change)),
            Held::Gone => ("gone", None),
            Held::Resolved => ("resolved", None),
            Held::Urgent(rule) => ("urgent", Some(rule)),
            Held::Snoozed => ("snoozed", None),
        }
    }

    /// `None` for a kind this kasl does not know: a newer one wrote it.
    fn from_parts(kind: &str, detail: Option<String>) -> Option<Self> {
        Some(match kind {
            "new" => Held::New,
            "changed" => Held::Changed(detail.unwrap_or_default()),
            "gone" => Held::Gone,
            "resolved" => Held::Resolved,
            "urgent" => Held::Urgent(detail.unwrap_or_default()),
            "snoozed" => Held::Snoozed,
            _ => return None,
        })
    }

    /// Whether this is worth more than what came `after` it.
    ///
    /// An issue nobody has heard of is still new after it changes, and an
    /// urgent one still urgent; either gives way to the issue having left.
    fn outlasts(&self, after: &Held) -> bool {
        match self {
            Held::Urgent(_) => matches!(after, Held::New | Held::Changed(_) | Held::Snoozed),
            Held::New => matches!(after, Held::Changed(_) | Held::Snoozed),
            _ => false,
        }
    }
}

/// Access to the held toasts.
pub struct HeldToasts {
    conn: Connection,
}

impl HeldToasts {
    pub fn new() -> Result<Self> {
        Ok(Self { conn: Db::new()?.conn })
    }

    /// Keeps a toast about `key`, or the one already kept when that says more.
    pub fn hold(&mut self, key: &str, what: &Held) -> Result<()> {
        let kept: Option<(String, Option<String>)> = self.conn.query_row(SELECT_ONE, params![key], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
        if let Some((kind, detail)) = kept
            && Held::from_parts(&kind, detail).is_some_and(|kept| kept.outlasts(what))
        {
            return Ok(());
        }
        let (kind, detail) = what.parts();
        let now: NaiveDateTime = Local::now().naive_local();
        self.conn.execute(REPLACE, params![key, kind, detail, now])?;
        Ok(())
    }

    /// Takes everything kept, in the order it came, leaving nothing behind.
    pub fn take(&mut self) -> Result<Vec<(String, Held)>> {
        let tx = self.conn.transaction()?;
        let rows: Vec<(String, String, Option<String>)> = tx
            .prepare(SELECT_ALL)?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if !rows.is_empty() {
            tx.execute(DELETE_ALL, [])?;
        }
        tx.commit()?;
        Ok(rows
            .into_iter()
            .filter_map(|(key, kind, detail)| Held::from_parts(&kind, detail).map(|held| (key, held)))
            .collect())
    }
}
