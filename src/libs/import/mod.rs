//! Importing the history of another time tracker: Toggl Track or Clockify.
//!
//! A newcomer arrives with months of entries in another tracker, and the
//! first week of kasl should not be empty: with the history in, `kasl sum`
//! and `kasl report` have weeks to show, and kasl's own days something to be
//! compared with.
//!
//! Three steps, each its own module:
//!
//! 1. [`entries`] reads the export - a detailed report saved as CSV - into
//!    time entries, whichever tracker wrote it and in whatever date format.
//! 2. [`plan`] turns the entries into kasl's days: a workday, the pauses
//!    between entries, tasks with their tags; and says which dates it leaves
//!    out and why.
//! 3. [`import`] writes the plan in one transaction, beside an `imports` row
//!    every imported workday names - or, for `--dry-run`, writes nothing.
//!
//! An import is safe to run twice: a day kasl already holds anything of is
//! left as it is, so the second run of the same file adds nothing.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::db::db::Db;
//! use kasl::libs::import::{self, entries};
//! use chrono::{Duration, Local};
//!
//! let text = entries::decode(&std::fs::read("toggl.csv")?)?;
//! let export = entries::read(&text, &entries::Options::default())?;
//! let mut db = Db::new()?;
//! let today = Local::now().date_naive();
//! let done = import::import(&mut db.conn, &export, "toggl.csv", today, Duration::seconds(60), false)?;
//! println!("{} days imported", done.plan.days.len());
//! # Ok(())
//! # }
//! ```

pub mod entries;
pub mod plan;

use crate::db::day_bounds::DayBounds;
use crate::db::pauses::stamp;
use crate::libs::effort;
use anyhow::{Context, Result};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use entries::Export;
use plan::Plan;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use std::collections::{BTreeSet, HashMap};

/// The trackers kasl imports from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Toggl,
    Clockify,
}

impl Source {
    /// How the source is stored and printed in JSON: `toggl`, `clockify`.
    pub fn key(self) -> &'static str {
        match self {
            Source::Toggl => "toggl",
            Source::Clockify => "clockify",
        }
    }

    /// The tracker's own name, for a sentence.
    pub fn name(self) -> &'static str {
        match self {
            Source::Toggl => "Toggl Track",
            Source::Clockify => "Clockify",
        }
    }

    pub fn from_key(key: &str) -> Option<Source> {
        [Source::Toggl, Source::Clockify].into_iter().find(|source| source.key() == key)
    }
}

/// What an import did, or with `--dry-run` would do.
#[derive(Debug, Clone)]
pub struct Imported {
    pub plan: Plan,
    /// Tags the import made, or would make: the ones kasl did not have.
    pub new_tags: Vec<String>,
    /// Whether anything was written.
    pub written: bool,
}

const MOMENT: &str = "%Y-%m-%d %H:%M:%S";

/// Every moment something is recorded at between two others.
const SELECT_RECORDED_MOMENTS: &str = "SELECT datetime(start) FROM pauses WHERE datetime(start) >= ?1 AND datetime(start) < ?2
    UNION SELECT datetime(timestamp) FROM tasks WHERE datetime(timestamp) >= ?1 AND datetime(timestamp) < ?2";

/// Imports an export's entries, or with `dry_run` only works out what it would import.
///
/// The dates kasl holds are read and the days written in one transaction,
/// taken before either, so a watcher writing at the same moment cannot slip
/// a record into a day between the check and the write. `file` is stored as
/// it is given: the caller passes the file's name, not its path.
pub fn import(conn: &mut Connection, export: &Export, file: &str, today: NaiveDate, pause: Duration, dry_run: bool) -> Result<Imported> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let bounds = DayBounds::read_in(&tx)?;
    let days = export.entries.iter().map(|entry| bounds.of(entry.start));
    let recorded = match (days.clone().min(), days.max()) {
        (Some(from), Some(to)) => recorded_dates(&tx, &bounds, from, to)?,
        _ => BTreeSet::new(),
    };
    let plan = plan::plan(&export.entries, today, &recorded, pause, &bounds);
    let new_tags = new_tags(&tx, &plan)?;

    let written = !dry_run && !plan.days.is_empty();
    if written {
        write(&tx, export.source, file, &plan)?;
        tx.commit().context("cannot save the imported days")?;
    }
    Ok(Imported { plan, new_tags, written })
}

/// The dates between `from` and `to` kasl holds anything on.
fn recorded_dates(tx: &Transaction, bounds: &DayBounds, from: NaiveDate, to: NaiveDate) -> Result<BTreeSet<NaiveDate>> {
    let mut workdays = tx.prepare("SELECT date FROM workdays WHERE date BETWEEN ?1 AND ?2")?;
    let mut dates = workdays
        .query_map([from, to], |row| row.get::<_, NaiveDate>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()
        .context("cannot read the dates kasl already holds")?;
    let mut recorded = tx.prepare(SELECT_RECORDED_MOMENTS)?;
    let moments = recorded.query_map([stamp(bounds.begins(from)), stamp(bounds.ends(to))], |row| row.get::<_, NaiveDateTime>(0))?;
    for moment in moments {
        dates.insert(bounds.of(moment.context("cannot read what kasl already holds")?));
    }
    Ok(dates)
}

/// The tags the plan names, in the order it names them, each once.
fn tags_of(plan: &Plan) -> Vec<&str> {
    let mut tags: Vec<&str> = Vec::new();
    for tag in plan.tasks.iter().flat_map(|task| &task.tags) {
        if !tags.contains(&tag.as_str()) {
            tags.push(tag);
        }
    }
    tags
}

fn new_tags(tx: &Transaction, plan: &Plan) -> Result<Vec<String>> {
    let mut statement = tx.prepare("SELECT EXISTS (SELECT 1 FROM tags WHERE name = ?1)")?;
    let mut new = Vec::new();
    for tag in tags_of(plan) {
        if !statement.query_row([tag], |row| row.get::<_, bool>(0))? {
            new.push(tag.to_string());
        }
    }
    Ok(new)
}

/// Writes the plan's days, pauses and tasks, in the spellings the watcher and the commands write.
fn write(tx: &Transaction, source: Source, file: &str, plan: &Plan) -> Result<()> {
    tx.execute(
        "INSERT INTO imports (source, file, imported_at) VALUES (?1, ?2, ?3)",
        params![source.key(), file, Local::now().naive_local().format(MOMENT).to_string()],
    )?;
    let import = tx.last_insert_rowid();

    for day in &plan.days {
        tx.execute(
            "INSERT INTO workdays (date, start, end, import_id) VALUES (?1, ?2, ?3, ?4)",
            params![
                day.date.format("%Y-%m-%d").to_string(),
                day.start.format(MOMENT).to_string(),
                day.end.format(MOMENT).to_string(),
                import
            ],
        )?;
        // Detected pauses, not ones recorded by hand: the gaps between
        // entries are judged by the thresholds every day is judged by.
        for pause in &day.pauses {
            tx.execute(
                "INSERT INTO pauses (start, end, duration, protected, reason) VALUES (?1, ?2, ?3, 0, NULL)",
                params![
                    pause.start.format(MOMENT).to_string(),
                    pause.end.format(MOMENT).to_string(),
                    (pause.end - pause.start).num_seconds()
                ],
            )?;
        }
    }

    let mut tag_ids: HashMap<&str, i64> = HashMap::new();
    for tag in tags_of(plan) {
        tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [tag])?;
        let id: Option<i64> = tx.query_row("SELECT id FROM tags WHERE name = ?1", [tag], |row| row.get(0)).optional()?;
        tag_ids.insert(tag, id.context("a tag just made is not there")?);
    }

    // A task is a chain of daily rows; the chain is named by its first row's id.
    for task in &plan.tasks {
        let mut chain: Option<i64> = None;
        for day in &task.rows {
            // Under half a minute is no time worth a column.
            let spent = ((day.spent.num_seconds() + 30) / 60).clamp(0, i64::from(effort::MAX_SPENT));
            tx.execute(
                "INSERT INTO tasks (task_id, timestamp, name, comment, completeness, excluded_from_search, issue_key, spent_minutes)
                 VALUES (?1, ?2, ?3, '', 100, 0, NULL, NULLIF(?4, 0))",
                params![chain, day.at.format(MOMENT).to_string(), task.name, spent],
            )?;
            let id = tx.last_insert_rowid();
            if chain.is_none() {
                tx.execute("UPDATE tasks SET task_id = ?1 WHERE id = ?1", [id])?;
                for tag in &task.tags {
                    tx.execute(
                        "INSERT OR IGNORE INTO task_tags (task_id, tag_id) VALUES (?1, ?2)",
                        params![id, tag_ids[tag.as_str()]],
                    )?;
                }
                chain = Some(id);
            }
        }
    }
    Ok(())
}
