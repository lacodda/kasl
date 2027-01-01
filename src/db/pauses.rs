//! Database operations for tracking pause periods.
//!
//! Manages the storage and retrieval of pause records during work sessions:
//! absences detected automatically by the activity monitor, and ones the user
//! recorded by hand because the monitor could not see them.
//!
//! ## Usage
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::db::pauses::Pauses;
//!
//! let pauses = Pauses::new()?;
//! pauses.insert_start()?;
//! pauses.insert_end()?; // completes the most recent open pause
//! # Ok(())
//! # }
//! ```

use crate::db::day_bounds::DayBounds;
use crate::db::db::Db;
use crate::db::trash::{self, Kind};
use crate::db::workdays::Workday;
use crate::libs::config::Config;
use crate::libs::pause::{Pause, SCREEN_LOCK};
use anyhow::{Context, Result};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeDelta};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use std::sync::Arc;

// An open pause has end IS NULL; duration is stored in seconds on close.
// `seen` is the last moment the watcher that opened the pause was seen in it.
// An open row with `protected` set is a pause taken by hand (`kasl pause`): it
// belongs to the person, and no watcher closes it as one of its own (ADR 0025).
const SCHEMA_PAUSES: &str = "CREATE TABLE IF NOT EXISTS pauses (
    id INTEGER NOT NULL PRIMARY KEY,
    start TIMESTAMP NOT NULL,
    end TIMESTAMP,
    duration INTEGER,
    protected INTEGER NOT NULL DEFAULT 0,
    reason TEXT,
    seen TIMESTAMP,
    work INTEGER NOT NULL DEFAULT 0,
    held INTEGER NOT NULL DEFAULT 0,
    source TEXT
)";

const INSERT_PAUSE: &str = "INSERT INTO pauses (start) VALUES (datetime(CURRENT_TIMESTAMP, 'localtime'))";

const INSERT_PAUSE_WITH_TIME: &str = "INSERT INTO pauses (start) VALUES (?1)";

/// The newest pause a watcher opened and has not closed.
const SELECT_LAST_PAUSE: &str = "SELECT id, start FROM pauses WHERE end IS NULL AND protected = 0 ORDER BY id DESC LIMIT 1";

/// The newest open pause a watcher began at or after a moment.
const SELECT_OPEN_PAUSE_SINCE: &str = "SELECT start FROM pauses WHERE end IS NULL AND protected = 0 AND start >= ?1 ORDER BY id DESC LIMIT 1";

/// The pause taken by hand and not ended yet.
const SELECT_BY_HAND: &str = "SELECT id, start, reason, work, held FROM pauses WHERE end IS NULL AND protected = 1 ORDER BY id DESC LIMIT 1";

/// Opens a pause taken by hand.
const INSERT_BY_HAND: &str = "INSERT INTO pauses (start, protected, reason, work, held) VALUES (?1, 1, ?2, ?3, ?4)";

/// Select every pause begun between two moments, the open ones too.
///
/// Ordered chronologically. An open pause is read up to where it is known to
/// last (see [`Pauses::get_daily_pauses`]), and duration filtering is
/// performed in Rust after merging consecutive pauses, so no threshold is
/// applied here.
const SELECT_DAILY_PAUSES: &str = "SELECT id, start, end, duration, protected, seen, reason, work, source
    FROM pauses WHERE datetime(start) >= ?1 AND datetime(start) < ?2 ORDER BY start ASC, id ASC";

/// Every pause a watcher opened and nobody closed, oldest first, with the last
/// moment it was seen.
const SELECT_OPEN_PAUSES: &str = "SELECT id, start, seen FROM pauses WHERE end IS NULL AND protected = 0 ORDER BY start ASC, id ASC";

/// Closes one open pause at a stated moment.
const CLOSE_PAUSE_AT: &str = "UPDATE pauses SET end = ?1, duration = ?2 WHERE id = ?3 AND end IS NULL";

/// Marks the newest pause a watcher has open as seen now.
const UPDATE_PAUSE_SEEN: &str = "UPDATE pauses SET seen = datetime(CURRENT_TIMESTAMP, 'localtime')
    WHERE id = (SELECT id FROM pauses WHERE end IS NULL AND protected = 0 ORDER BY id DESC LIMIT 1)";

/// Notes on the newest pause a watcher has open that the screen is locked.
const UPDATE_PAUSE_LOCKED: &str =
    "UPDATE pauses SET source = ?1 WHERE id = (SELECT id FROM pauses WHERE end IS NULL AND protected = 0 ORDER BY id DESC LIMIT 1)";

/// Drops the newest pause a watcher has open.
const DELETE_OPEN_PAUSE: &str = "DELETE FROM pauses WHERE id = (SELECT id FROM pauses WHERE end IS NULL AND protected = 0 ORDER BY id DESC LIMIT 1)";

/// Insert a complete manual pause with explicit start, end and duration.
///
/// Used by `kasl pauses add`, where the user states when they were away
/// instead of the monitor detecting it. `protected` decides whether the
/// record is exempt from threshold filtering and merging.
const INSERT_MANUAL_PAUSE: &str = "INSERT INTO pauses (start, end, duration, protected, reason, work, source) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";

/// A pause taken by hand and ended sooner than this was a slip, not a pause.
pub const SHORTEST_BY_HAND: TimeDelta = TimeDelta::minutes(1);

/// Pause table access. The connection sits behind a mutex because the
/// monitor thread and user commands write concurrently.
pub struct Pauses {
    pub conn: Arc<Mutex<Connection>>,
    pub min_duration: Option<String>,
    pub max_duration: Option<String>,
}

impl Pauses {
    /// Opens the database and ensures the pauses table exists.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::db::pauses::Pauses;
    ///
    /// let pauses = Pauses::new()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn new() -> Result<Pauses> {
        let db_conn = Db::new()?.conn;
        db_conn.execute(SCHEMA_PAUSES, [])?;

        Ok(Pauses {
            conn: Arc::new(Mutex::new(db_conn)),
            min_duration: None,
            max_duration: None,
        })
    }

    pub fn set_min_duration(&self, min_duration: u64) -> Self {
        let min_duration_secs = (min_duration * 60) as i64; // Convert minutes to seconds
        Self {
            conn: self.conn.clone(),
            min_duration: Some(min_duration_secs.to_string()),
            max_duration: None,
        }
    }

    pub fn set_max_duration(&self, max_duration: u64) -> Self {
        let max_duration_secs = (max_duration * 60) as i64; // Convert minutes to second
        Self {
            conn: self.conn.clone(),
            min_duration: None,
            max_duration: Some(max_duration_secs.to_string()),
        }
    }

    /// Merges consecutive pauses separated only by an insignificant work gap.
    ///
    /// The activity monitor can split a single, effectively continuous break into
    /// several adjacent pause records separated by brief bursts of activity (a
    /// stray mouse move, a few seconds of typing). Because a duration threshold is
    /// applied per-record, some of these segments may individually fall below the
    /// threshold and be discarded, even though together they form one long pause.
    /// Merging such chains before filtering ensures they are treated as a single
    /// pause.
    ///
    /// Two pauses are merged when the gap between the end of one and the start of
    /// the next does not exceed `max_gap_secs` (a work interval shorter than this
    /// is not considered meaningful work). The merged pause keeps the earliest
    /// start, the latest end, and its duration is recomputed as `end - start`.
    ///
    /// The input is expected to be sorted chronologically by start time.
    /// Protected pauses never participate in merging: they were stated by the
    /// user with explicit bounds, so absorbing them into a neighbour (or
    /// absorbing a neighbour into them) would falsify what the user recorded.
    pub(crate) fn merge_consecutive_pauses(pauses: Vec<Pause>, max_gap_secs: i64) -> Vec<Pause> {
        let mut merged: Vec<Pause> = Vec::with_capacity(pauses.len());

        for pause in pauses {
            if pause.protected {
                merged.push(pause);
                continue;
            }

            if let Some(last) = merged.last_mut()
                && !last.protected
                && last.work == pause.work
                && let Some(last_end) = last.end
            {
                // Merge when the work gap between the pauses is small enough
                // (contiguous, overlapping, or a negligible burst of activity).
                let gap = (pause.start - last_end).num_seconds();
                if gap <= max_gap_secs {
                    let new_end = match pause.end {
                        Some(end) => Some(end.max(last_end)),
                        None => Some(last_end),
                    };
                    last.end = new_end;
                    last.reason = last.reason.take().or(pause.reason);
                    last.source = last.source.take().or(pause.source);
                    if let Some(end) = last.end {
                        last.duration = Some(TimeDelta::seconds((end - last.start).num_seconds()));
                    }
                    continue;
                }
            }
            merged.push(pause);
        }

        merged
    }

    /// Returns the active duration threshold in seconds, if any is configured.
    ///
    /// Positive value with `min` semantics is expressed through `min_duration`,
    /// `max` semantics through `max_duration`. Only one of them is ever set.
    fn duration_threshold_seconds(&self) -> Option<i64> {
        self.min_duration.as_ref().or(self.max_duration.as_ref()).and_then(|d| d.parse::<i64>().ok())
    }

    /// Opens a pause at the current time; `insert_end` closes it later.
    ///
    /// ```rust,no_run
    /// # use kasl::db::pauses::Pauses;
    /// # fn main() -> anyhow::Result<()> {
    /// let pauses = Pauses::new()?;
    /// pauses.insert_start()?; // Pause started at current time
    /// # Ok(())
    /// # }
    /// ```
    pub fn insert_start(&self) -> rusqlite::Result<()> {
        let conn_guard = self.conn.lock();
        conn_guard.execute(INSERT_PAUSE, [])?;
        Ok(())
    }

    /// Opens a pause at a stated local time (imports, corrections).
    ///
    /// ```rust,no_run
    /// # use kasl::db::pauses::Pauses;
    /// use chrono::NaiveDateTime;
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// let pauses = Pauses::new()?;
    /// let start_time = NaiveDateTime::parse_from_str(
    ///     "2025-01-15 14:30:00",
    ///     "%Y-%m-%d %H:%M:%S"
    /// )?;
    /// pauses.insert_start_with_time(start_time)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn insert_start_with_time(&self, start_time: NaiveDateTime) -> Result<()> {
        let conn_guard = self.conn.lock();
        conn_guard.execute(INSERT_PAUSE_WITH_TIME, [stamp(start_time)])?;
        Ok(())
    }

    /// Closes the most recent open pause now; see [`Pauses::insert_end_at`].
    ///
    /// ```rust,no_run
    /// # use kasl::db::pauses::Pauses;
    /// # fn main() -> anyhow::Result<()> {
    /// let pauses = Pauses::new()?;
    /// pauses.insert_start()?;
    /// // ... user is inactive for 5 minutes ...
    /// pauses.insert_end()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn insert_end(&self) -> Result<()> {
        self.insert_end_at(Local::now().naive_local())
    }

    /// Closes the most recent pause a watcher opened at a stated local time,
    /// computing its duration; a no-op when none is open.
    ///
    /// A pause never ends before it began, whatever a clock set back says.
    pub fn insert_end_at(&self, end: NaiveDateTime) -> Result<()> {
        let conn_guard = self.conn.lock();
        let open = conn_guard
            .query_row(SELECT_LAST_PAUSE, [], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
            .optional()
            .context("cannot read the open pause")?;
        if let Some((id, start)) = open {
            let start = read_moment(&start).with_context(|| format!("the start of pause {id} is not a time: '{start}'"))?;
            let end = end.max(start);
            conn_guard.execute(CLOSE_PAUSE_AT, params![stamp(end), (end - start).num_seconds(), id])?;
        }
        Ok(())
    }

    /// Records a pause that was over before anyone could open it: the machine
    /// slept through it.
    pub fn insert_whole(&self, start: NaiveDateTime, end: NaiveDateTime) -> Result<()> {
        self.insert_manual(start, (end - start).max(TimeDelta::zero()), false, None)?;
        Ok(())
    }

    /// Records a complete pause stated by the user, with explicit bounds.
    ///
    /// Unlike monitor-detected pauses, which are opened by `insert_start` and
    /// closed later by `insert_end`, a manual pause is written in one shot: the
    /// user knows when they left and how long they were gone. No placement is
    /// inferred and no time is invented.
    pub fn insert_manual(&self, start: NaiveDateTime, duration: TimeDelta, protected: bool, reason: Option<&str>) -> Result<i64> {
        self.insert_stated(&Pause {
            protected,
            reason: reason.map(str::to_string),
            ..Pause::detected(0, start, Some(start + duration), Some(duration))
        })
    }

    /// [`Pauses::insert_manual`] with everything a pause can say: whether it
    /// was work, and which product recorded it. The id is given by the database.
    pub fn insert_stated(&self, pause: &Pause) -> Result<i64> {
        let end = pause.end.context("a pause recorded whole has an end")?;
        let conn_guard = self.conn.lock();
        conn_guard.execute(
            INSERT_MANUAL_PAUSE,
            params![
                stamp(pause.start),
                stamp(end),
                pause.duration.unwrap_or(end - pause.start).num_seconds(),
                pause.protected as i64,
                pause.reason,
                pause.work as i64,
                pause.source,
            ],
        )?;
        Ok(conn_guard.last_insert_rowid())
    }

    /// Returns the pause that contradicts one stated for the given time range,
    /// if any exists.
    ///
    /// A `kept` pause is a person's word against what the watcher saw, so only
    /// another stated pause contradicts it; the minutes it shares with detected
    /// ones become its own ([`stated_first`]). One that is not kept is held to
    /// every pause of the day.
    pub fn find_overlapping(&self, start: NaiveDateTime, end: NaiveDateTime, kept: bool) -> Result<Option<Pause>> {
        let pauses = self.get_daily_pauses(self.day_of(start)?)?;
        Ok(pauses
            .into_iter()
            .filter(|pause| !kept || pause.protected)
            .find(|pause| pause.end.is_some_and(|pause_end| pause.start < end && start < pause_end)))
    }

    /// The pause the day shows under `id`, with the records it was read from;
    /// `None` when there is no such record.
    ///
    /// A break the watcher saw as three quiets with a stray key between them is
    /// shown as one pause under the first one's id. Whoever removes it means
    /// the break they were shown, not a third of it.
    pub fn shown(&self, id: i32) -> Result<Option<Shown>> {
        let record: Option<(String, Option<String>)> = {
            let conn_guard = self.conn.lock();
            conn_guard
                .query_row("SELECT start, end FROM pauses WHERE id = ?1", [id], |row| Ok((row.get(0)?, row.get(1)?)))
                .optional()
                .with_context(|| format!("cannot read pause {id}"))?
        };
        let Some((start, end)) = record else { return Ok(None) };
        let start = read_moment(&start).with_context(|| format!("the start of pause {id} is not a time: '{start}'"))?;

        // A record the day shows under another id, or not at all - part of a
        // break, or open with nobody seen in it - is only itself.
        let day = self.get_daily_pauses(self.day_of(start)?)?;
        let Some(pause) = day.into_iter().find(|pause| pause.id == id) else {
            let pause = Pause::detected(id, start, end.as_deref().and_then(read_moment), None);
            return Ok(Some(Shown { pause, records: vec![id] }));
        };
        if pause.protected {
            return Ok(Some(Shown { pause, records: vec![id] }));
        }

        let conn_guard = self.conn.lock();
        let mut stmt = conn_guard.prepare("SELECT id FROM pauses WHERE protected = 0 AND start BETWEEN ?1 AND ?2 ORDER BY id")?;
        let mut records = stmt
            .query_map(params![stamp(pause.start), stamp(pause.end.unwrap_or(pause.start))], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<i32>>>()
            .with_context(|| format!("cannot read what pause {id} is made of"))?;
        if !records.contains(&id) {
            records.push(id);
        }
        Ok(Some(Shown { pause, records }))
    }

    /// The day a pause begun at `start` is of.
    fn day_of(&self, start: NaiveDateTime) -> Result<NaiveDate> {
        Ok(DayBounds::read_in(&self.conn.lock())?.of(start))
    }

    /// Opens a pause taken by hand, now (`kasl pause`).
    pub fn begin_by_hand(&self, pause: &ByHand) -> Result<i64> {
        let conn_guard = self.conn.lock();
        conn_guard
            .execute(INSERT_BY_HAND, params![stamp(pause.start), pause.reason, pause.work as i64, pause.held as i64])
            .context("cannot open the pause")?;
        Ok(conn_guard.last_insert_rowid())
    }

    /// The pause taken by hand and not ended yet.
    ///
    /// The watcher asks once a look, which is every second: an index of the
    /// open rows alone answers it (migration 26).
    pub fn by_hand(&self) -> Result<Option<ByHand>> {
        let conn_guard = self.conn.lock();
        conn_guard
            .query_row(SELECT_BY_HAND, [], |row| {
                Ok(ByHand {
                    id: row.get(0)?,
                    start: row.get(1)?,
                    reason: row.get(2)?,
                    work: row.get::<_, i64>(3)? != 0,
                    held: row.get::<_, i64>(4)? != 0,
                })
            })
            .optional()
            .context("cannot read the pause taken by hand")
    }

    /// Says anew why the pause taken by hand is on, and whether it is work.
    pub fn restate_by_hand(&self, pause: &ByHand) -> Result<()> {
        let conn_guard = self.conn.lock();
        conn_guard
            .execute(
                "UPDATE pauses SET reason = ?1, work = ?2, held = ?3 WHERE id = ?4",
                params![pause.reason, pause.work as i64, pause.held as i64, pause.id],
            )
            .context("cannot change the pause")?;
        Ok(())
    }

    /// Writes a stated pause anew where it stands: its times, its reason, and
    /// whether it was work.
    pub fn restate(&self, pause: &Pause) -> Result<()> {
        let end = pause.end.context("a pause changed whole has an end")?;
        let conn_guard = self.conn.lock();
        conn_guard
            .execute(
                "UPDATE pauses SET start = ?1, end = ?2, duration = ?3, reason = ?4, work = ?5 WHERE id = ?6 AND protected = 1",
                params![
                    stamp(pause.start),
                    stamp(end),
                    (end - pause.start).num_seconds(),
                    pause.reason,
                    pause.work as i64,
                    pause.id
                ],
            )
            .context("cannot change the pause")?;
        Ok(())
    }

    /// Ends a pause taken by hand, and returns how long it was.
    ///
    /// `None` for one shorter than [`SHORTEST_BY_HAND`], which leaves nothing
    /// behind: a key pressed twice is not a pause.
    pub fn end_by_hand(&self, pause: &ByHand, end: NaiveDateTime) -> Result<Option<TimeDelta>> {
        let end = end.max(pause.start);
        let length = TimeDelta::seconds((end - pause.start).num_seconds());
        let conn_guard = self.conn.lock();
        if length < SHORTEST_BY_HAND {
            conn_guard.execute("DELETE FROM pauses WHERE id = ?1 AND end IS NULL", [pause.id])?;
            return Ok(None);
        }
        conn_guard.execute(CLOSE_PAUSE_AT, params![stamp(end), length.num_seconds(), pause.id])?;
        Ok(Some(length))
    }

    /// Returns the date's pauses, which are the ones begun between its bounds
    /// ([`DayBounds`]): fetched chronologically, merged across insignificant
    /// gaps, then filtered by the configured threshold (see the comments in
    /// the body for the exact rules).
    ///
    /// An open pause is read as ending where it is known to last
    /// ([`open_until`]): the running watcher's pause now, so a break counts as
    /// a break while it runs - in the report, the status line and everything
    /// else that reads a day - and one a watcher that is gone left open where
    /// that watcher was last seen in it. Every pause returned has an end.
    ///
    /// ```rust,no_run
    /// # use kasl::db::pauses::Pauses;
    /// use chrono::Local;
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// // Get pauses of 10 minutes or longer
    /// let pauses = Pauses::new()?.set_min_duration(10);
    /// let today = Local::now().date_naive();
    ///
    /// let significant_pauses = pauses.get_daily_pauses(today)?;
    /// for pause in significant_pauses {
    ///     println!("Pause: {:?} - {:?}", pause.start, pause.end);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_daily_pauses(&self, date: NaiveDate) -> Result<Vec<Pause>> {
        let date_str = date.format("%Y-%m-%d").to_string();
        let rows = {
            let conn_guard = self.conn.lock();
            let bounds = DayBounds::read_in(&conn_guard)?;
            // Fetch every pause of the date, ordered chronologically.
            let mut stmt = conn_guard.prepare(SELECT_DAILY_PAUSES)?;
            // The moments go through rusqlite's own conversion, as the
            // workdays do: a fraction of a second or a `T` is read, anything
            // else is an error naming the column rather than a panic.
            let rows = stmt.query_map([stamp(bounds.begins(date)), stamp(bounds.ends(date))], |row| {
                Ok(Row {
                    id: row.get(0)?,
                    start: row.get(1)?,
                    end: row.get(2)?,
                    duration: row.get::<_, Option<i64>>(3).ok().flatten().unwrap_or(0),
                    protected: row.get::<_, i64>(4).unwrap_or(0) != 0,
                    seen: row.get(5)?,
                    reason: row.get(6)?,
                    work: row.get::<_, i64>(7)? != 0,
                    source: row.get(8)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<Row>>>()
                .with_context(|| format!("cannot read the pauses of {date_str}"))?
        };

        // An open pause is read up to where it is known to last. Whose it is
        // takes a look at the running watcher, so that is asked only when
        // there is an open pause to judge.
        let now = Local::now().naive_local();
        let mut live_since: Option<Option<NaiveDateTime>> = None;
        let pauses: Vec<Pause> = rows
            .into_iter()
            .filter_map(|row| {
                let (end, duration) = match row.end {
                    Some(end) => (end, TimeDelta::seconds(row.duration)),
                    // Taken by hand: on until its owner ends it, watched or not.
                    None if row.protected => (now.max(row.start), (now - row.start).max(TimeDelta::zero())),
                    None => {
                        let live = *live_since.get_or_insert_with(crate::libs::daemon::running_since);
                        let until = open_until(row.start, row.seen, live, now);
                        // Never seen past its start: nothing is known of it.
                        if until <= row.start {
                            return None;
                        }
                        (until, until - row.start)
                    }
                };
                Some(Pause {
                    id: row.id,
                    start: row.start,
                    end: Some(end),
                    duration: Some(duration),
                    protected: row.protected,
                    reason: row.reason,
                    work: row.work,
                    source: row.source,
                })
            })
            .collect();
        let pauses = stated_first(pauses);

        // Merge consecutive pauses separated only by an insignificant gap so that
        // a chain of adjacent pauses (split by a stray input) is treated as a
        // single continuous pause before filtering. The tolerance is the small,
        // dedicated `pause_merge_gap` setting (in seconds): genuine work periods
        // between pauses are longer than this and remain separate.
        let monitor = Config::read().unwrap_or_default().monitor.unwrap_or_default();
        let max_gap_secs = i64::try_from(monitor.pause_merge_gap).unwrap_or(i64::MAX);
        let pauses = Self::merge_consecutive_pauses(pauses, max_gap_secs);

        // Apply the configured duration threshold to the merged pauses.
        //
        // Protected pauses bypass the `min_duration` threshold entirely: the user
        // stated them deliberately, so a short manual entry must not be filtered
        // away. The `max_duration` filter is used to isolate *short* pauses for
        // productivity accounting, so protected records are excluded from it —
        // they are accounted for as real, long-form absences.
        let pauses = match (&self.min_duration, &self.max_duration) {
            (Some(_), _) => {
                let min = self.duration_threshold_seconds().unwrap_or(0);
                pauses
                    .into_iter()
                    .filter(|p| p.protected || p.duration.map(|d| d.num_seconds()).unwrap_or(0) >= min)
                    .collect()
            }
            (_, Some(_)) => {
                let max = self.duration_threshold_seconds().unwrap_or(0);
                pauses
                    .into_iter()
                    .filter(|p| !p.protected && p.duration.map(|d| d.num_seconds()).unwrap_or(0) < max)
                    .collect()
            }
            _ => pauses,
        };

        Ok(pauses)
    }

    /// When the pause the running watcher has open began; `None` when it has none.
    ///
    /// `since` is when that watcher started ([`crate::libs::daemon::running_since`]).
    /// A pause opened before it was left open by a watcher that is gone - a
    /// row that stays open for good - and says nothing about now. Stamps are
    /// whole seconds while `since` is not, so the comparison allows the second
    /// the watcher started in.
    pub fn open_since(&self, since: NaiveDateTime) -> Result<Option<NaiveDateTime>> {
        let floor = stamp(since - TimeDelta::seconds(1));
        let conn_guard = self.conn.lock();
        let start = conn_guard
            .query_row(SELECT_OPEN_PAUSE_SINCE, [&floor], |row| row.get::<_, NaiveDateTime>(0))
            .optional()
            .context("cannot read the open pause")?;
        Ok(start)
    }

    /// The pauses a watcher that is gone left open: every open pause but the
    /// one the running watcher has open, oldest first.
    ///
    /// `live_since` is when the running watcher started
    /// ([`crate::libs::daemon::running_since`]); `None` when none runs, and
    /// then every open pause was left by one that is gone.
    ///
    /// A row whose start is not a time is not among them: it cannot be closed
    /// where it was last seen, and `kasl doctor` names it.
    pub fn left_open(&self, live_since: Option<NaiveDateTime>) -> Result<Vec<LeftOpen>> {
        let conn_guard = self.conn.lock();
        Ok(left_open_in(&conn_guard, live_since)?.left)
    }

    /// Closes the pauses a watcher that is gone left open, each where it was
    /// last seen in it; returns how many.
    ///
    /// A watcher killed mid-pause - a shutdown during lunch, an installer, a
    /// crash - never closes its row, and nothing else would: the next watcher
    /// starts active and closes only the pause it opens. Closed at the last
    /// moment the watcher was seen in it, the pause keeps what is known of it
    /// and claims nothing about the time after: a row from before `seen` was
    /// recorded closes at its start, which is what every report read it as.
    pub fn close_left_open(&self, live_since: Option<NaiveDateTime>) -> Result<usize> {
        let left = self.left_open(live_since)?;
        let conn_guard = self.conn.lock();
        let mut closed = 0;
        for pause in &left {
            closed += conn_guard.execute(CLOSE_PAUSE_AT, params![stamp(pause.until), (pause.until - pause.start).num_seconds(), pause.id])?;
        }
        Ok(closed)
    }

    /// Notes that the watcher is still in its open pause, now.
    ///
    /// The monitor calls it while a pause lasts, so a pause its watcher never
    /// got to close still says how long it was seen ([`Pauses::close_left_open`]).
    pub fn mark_seen(&self) -> Result<()> {
        let conn_guard = self.conn.lock();
        conn_guard.execute(UPDATE_PAUSE_SEEN, []).context("cannot mark the open pause as seen")?;
        Ok(())
    }

    /// Notes on the watcher's open pause that the screen is locked.
    pub fn mark_locked(&self) -> Result<()> {
        let conn_guard = self.conn.lock();
        conn_guard
            .execute(UPDATE_PAUSE_LOCKED, [SCREEN_LOCK])
            .context("cannot note the locked screen")?;
        Ok(())
    }

    /// Takes the watcher's open pause back: it was over before it was one.
    pub fn forget_open(&self) -> Result<()> {
        let conn_guard = self.conn.lock();
        conn_guard.execute(DELETE_OPEN_PAUSE, []).context("cannot drop the open pause")?;
        Ok(())
    }

    /// Fetches daily pauses and keeps only the portions inside the workday bounds.
    ///
    /// Drops pauses entirely before `workday.start` or after `workday.end`, and
    /// clips straddling pauses to `[workday.start, workday.end]`.
    pub fn get_workday_pauses(&self, workday: &Workday) -> Result<Vec<Pause>> {
        let pauses = self.get_daily_pauses(workday.date)?;
        Ok(filter_pauses_to_workday(pauses, workday))
    }

    /// Deletes one pause by id. The row goes to the trash, where
    /// `kasl undo` finds it.
    ///
    /// ```rust,no_run
    /// # use kasl::db::pauses::Pauses;
    /// # fn main() -> anyhow::Result<()> {
    /// let pauses = Pauses::new()?;
    /// pauses.delete(123)?; // Delete pause with ID 123
    /// # Ok(())
    /// # }
    /// ```
    pub fn delete(&self, id: i32) -> Result<()> {
        self.delete_many(&[id])?;
        Ok(())
    }

    /// Deletes several pauses as one operation of the trash, so `kasl undo`
    /// puts them back together; unknown ids are not counted, an empty slice
    /// is a no-op.
    ///
    /// ```rust,no_run
    /// # use kasl::db::pauses::Pauses;
    /// # fn main() -> anyhow::Result<()> {
    /// let pauses = Pauses::new()?;
    /// let ids_to_delete = vec![101, 102, 103];
    /// let deleted_count = pauses.delete_many(&ids_to_delete)?;
    /// println!("Deleted {} pause records", deleted_count);
    /// # Ok(())
    /// # }
    /// ```
    pub fn delete_many(&self, ids: &[i32]) -> Result<usize> {
        let ids: Vec<i64> = ids.iter().map(|id| i64::from(*id)).collect();
        let conn_guard = self.conn.lock();
        trash::remove(&conn_guard, Kind::Pause, &ids)
    }
}

/// Gives the minutes a stated pause shares with detected ones to the stated one.
///
/// What a person said about a stretch of the day stands over what the watcher
/// made of it: a course read without touching a key is one pause of learning,
/// not that and three quiets inside it. The stored rows stay as they were
/// recorded; only the reading is settled, so removing the stated pause brings
/// the detected ones back whole (ADR 0025).
///
/// A detected pause cut in two is two pauses with one id.
pub(crate) fn stated_first(pauses: Vec<Pause>) -> Vec<Pause> {
    let stated: Vec<(NaiveDateTime, NaiveDateTime)> = pauses
        .iter()
        .filter(|pause| pause.protected)
        .filter_map(|pause| pause.end.map(|end| (pause.start, end)))
        .collect();
    if stated.is_empty() {
        return pauses;
    }

    let mut settled = Vec::with_capacity(pauses.len());
    for pause in pauses {
        let touched = |end: NaiveDateTime| stated.iter().any(|(from, to)| *from < end && pause.start < *to);
        let Some(end) = pause.end.filter(|end| !pause.protected && touched(*end)) else {
            settled.push(pause);
            continue;
        };
        let mut left = vec![(pause.start, end)];
        for (from, to) in &stated {
            left = left
                .into_iter()
                .flat_map(|(start, end)| [(start, end.min(*from)), (start.max(*to), end)])
                .filter(|(start, end)| start < end)
                .collect();
        }
        settled.extend(left.into_iter().map(|(start, end)| Pause {
            start,
            end: Some(end),
            duration: Some(end - start),
            ..pause.clone()
        }));
    }
    settled.sort_by_key(|pause| pause.start);
    settled
}

/// Keeps only pause portions that fall inside the workday time bounds.
///
/// - Drops pauses that end at or before `workday.start`
/// - Drops open-ended pauses that start before `workday.start`
/// - Drops pauses that start at or after `workday.end` (when end is set)
/// - Clips straddling pauses to `[workday.start, workday.end]` and recomputes duration
pub fn filter_pauses_to_workday(pauses: Vec<Pause>, workday: &Workday) -> Vec<Pause> {
    let work_start = workday.start;
    let work_end = workday.end;

    pauses
        .into_iter()
        .filter_map(|mut pause| {
            if let Some(end) = pause.end {
                if end <= work_start {
                    return None;
                }
            } else if pause.start < work_start {
                return None;
            }

            if let Some(work_end) = work_end
                && pause.start >= work_end
            {
                return None;
            }

            if pause.start < work_start {
                pause.start = work_start;
            }
            if let (Some(end), Some(work_end)) = (pause.end, work_end)
                && end > work_end
            {
                pause.end = Some(work_end);
            }
            if let Some(end) = pause.end {
                if end <= pause.start {
                    return None;
                }
                pause.duration = Some(end - pause.start);
            }

            Some(pause)
        })
        .collect()
}

/// [`Pauses::left_open`] on a connection of its own - read-only will do, as
/// `kasl doctor` opens one - whatever the schema's age: a database not yet
/// brought to the version that notes `seen` reads every open pause as never seen.
///
/// One row that cannot be read does not hide the others: it is named.
pub fn left_open_in(conn: &Connection, live_since: Option<NaiveDateTime>) -> Result<OpenPauses> {
    let has_seen: bool = conn
        .query_row("SELECT EXISTS (SELECT 1 FROM pragma_table_info('pauses') WHERE name = 'seen')", [], |row| {
            row.get(0)
        })
        .context("cannot read the pauses table")?;
    let sql = if has_seen {
        SELECT_OPEN_PAUSES
    } else {
        "SELECT id, start, NULL FROM pauses WHERE end IS NULL ORDER BY start ASC, id ASC"
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
        .context("cannot read the open pauses")?;

    let mut open = OpenPauses::default();
    for (id, start, seen) in rows {
        let Some(start) = read_moment(&start) else {
            open.unreadable.push(id);
            continue;
        };
        if live_since.is_some_and(|since| opened_by(start, since)) {
            continue;
        }
        let seen = seen.as_deref().and_then(read_moment);
        open.left.push(LeftOpen {
            id,
            start,
            until: seen.unwrap_or(start).max(start),
        });
    }
    Ok(open)
}

/// A moment as every table of the day keeps it: local time, whole seconds.
pub(crate) fn stamp(moment: NaiveDateTime) -> String {
    moment.format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Reads a stored local moment, whichever kasl wrote it; `None` when it is none.
///
/// The first releases wrote RFC 3339, `2025-06-20T21:17:07.66+02:00`. The time
/// in front of the offset is what the clock on the wall showed, which is what
/// every other row holds, so the offset is dropped, not converted: turned into
/// today's zone, a day recorded in another one would move away from its own
/// workday.
pub(crate) fn read_moment(text: &str) -> Option<NaiveDateTime> {
    if let Ok(moment) = DateTime::parse_from_rfc3339(text) {
        return Some(moment.naive_local());
    }
    ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M"]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(text, format).ok())
}

/// One row of `pauses` as it is stored.
struct Row {
    id: i32,
    start: NaiveDateTime,
    end: Option<NaiveDateTime>,
    duration: i64,
    protected: bool,
    seen: Option<NaiveDateTime>,
    reason: Option<String>,
    work: bool,
    source: Option<String>,
}

/// A pause taken by hand that is still on (`kasl pause`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ByHand {
    pub id: i64,
    pub start: NaiveDateTime,
    pub reason: Option<String>,
    /// Time away that is work all the same ([`Pause::work`]).
    pub work: bool,
    /// Lasts until `kasl resume`, whatever the keyboard does meanwhile.
    pub held: bool,
}

/// A pause as a day shows it, and the records behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub pause: Pause,
    pub records: Vec<i32>,
}

/// The open pauses no running watcher has open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenPauses {
    /// The ones that can be closed, oldest first.
    pub left: Vec<LeftOpen>,
    /// The ids of rows whose start is not a time.
    pub unreadable: Vec<i64>,
}

/// A pause a watcher that is gone left open, and where it was last seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOpen {
    pub id: i64,
    pub start: NaiveDateTime,
    /// The last moment its watcher was seen in it; its start when never.
    pub until: NaiveDateTime,
}

/// Whether the watcher that started at `since` opened a pause that began at
/// `start` (ADR 0012).
///
/// The watcher writes its PID file before its monitor sees an event, so
/// everything it records is stamped at or after that moment. Stamps are whole
/// seconds while `since` is not, so the second the watcher started in counts.
fn opened_by(start: NaiveDateTime, since: NaiveDateTime) -> bool {
    start >= since - TimeDelta::seconds(1)
}

/// Where an open pause is known to last.
///
/// The pause the running watcher has open (it started at `live_since`) is
/// going on now. One a watcher that is gone left open lasted as long as that
/// watcher was seen in it: `seen`, or its start when it never was - nothing is
/// known of the time after, and a report counts it as it counts any time no
/// watcher saw.
///
/// ```rust
/// use chrono::NaiveDate;
/// use kasl::db::pauses::open_until;
///
/// let at = |h, m| NaiveDate::from_ymd_opt(2026, 12, 9).unwrap().and_hms_opt(h, m, 0).unwrap();
/// // The running watcher started at 09:00 and opened this pause at 12:00.
/// assert_eq!(open_until(at(12, 0), None, Some(at(9, 0)), at(12, 25)), at(12, 25));
/// // A watcher that is gone was last seen in its pause at 11:20.
/// assert_eq!(open_until(at(11, 0), Some(at(11, 20)), Some(at(13, 0)), at(13, 30)), at(11, 20));
/// ```
pub fn open_until(start: NaiveDateTime, seen: Option<NaiveDateTime>, live_since: Option<NaiveDateTime>, now: NaiveDateTime) -> NaiveDateTime {
    if live_since.is_some_and(|since| opened_by(start, since)) {
        return now.max(start);
    }
    seen.unwrap_or(start).max(start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn workday(start: &str, end: Option<&str>) -> Workday {
        Workday {
            id: 1,
            date: NaiveDate::from_ymd_opt(2026, 7, 29).unwrap(),
            start: NaiveDateTime::parse_from_str(start, "%Y-%m-%d %H:%M:%S").unwrap(),
            end: end.map(|e| NaiveDateTime::parse_from_str(e, "%Y-%m-%d %H:%M:%S").unwrap()),
        }
    }

    fn pause(id: i32, start: &str, end: &str) -> Pause {
        let start = NaiveDateTime::parse_from_str(start, "%Y-%m-%d %H:%M:%S").unwrap();
        let end = NaiveDateTime::parse_from_str(end, "%Y-%m-%d %H:%M:%S").unwrap();
        Pause::detected(id, start, Some(end), Some(end - start))
    }

    fn stated(id: i32, start: &str, end: &str) -> Pause {
        Pause {
            protected: true,
            ..pause(id, start, end)
        }
    }

    /// Start and end of each, as `HH:MM-HH:MM`.
    fn spans(pauses: &[Pause]) -> Vec<String> {
        pauses
            .iter()
            .map(|pause| format!("{}-{}", pause.start.format("%H:%M"), pause.end.unwrap().format("%H:%M")))
            .collect()
    }

    #[test]
    fn what_a_person_said_takes_its_minutes_from_what_was_seen() {
        let day = vec![
            pause(1, "2026-07-29 10:00:00", "2026-07-29 11:00:00"),
            stated(2, "2026-07-29 10:20:00", "2026-07-29 10:40:00"),
            pause(3, "2026-07-29 12:00:00", "2026-07-29 12:30:00"),
            stated(4, "2026-07-29 12:10:00", "2026-07-29 13:00:00"),
            pause(5, "2026-07-29 12:40:00", "2026-07-29 12:50:00"),
            pause(6, "2026-07-29 15:00:00", "2026-07-29 15:30:00"),
        ];
        let settled = stated_first(day);
        assert_eq!(
            spans(&settled),
            ["10:00-10:20", "10:20-10:40", "10:40-11:00", "12:00-12:10", "12:10-13:00", "15:00-15:30"]
        );
        assert_eq!(settled.iter().map(|pause| pause.id).collect::<Vec<_>>(), [1, 2, 1, 3, 4, 6]);
        assert!(settled.iter().all(|pause| pause.duration == pause.end.map(|end| end - pause.start)));
    }

    #[test]
    fn a_day_nobody_said_anything_about_reads_as_it_was_recorded() {
        // An imported or merged pause may hold a duration that is not its
        // length; with nothing stated over it, it stays what it was.
        let odd = Pause {
            duration: Some(TimeDelta::minutes(7)),
            ..pause(1, "2026-07-29 10:00:00", "2026-07-29 11:00:00")
        };
        assert_eq!(stated_first(vec![odd.clone()]), std::slice::from_ref(&odd));
        let elsewhere = stated(2, "2026-07-29 14:00:00", "2026-07-29 14:10:00");
        assert_eq!(stated_first(vec![odd.clone(), elsewhere.clone()]), [odd, elsewhere]);
    }

    #[test]
    fn a_meeting_is_not_merged_into_the_break_beside_it() {
        let meeting = Pause {
            work: true,
            ..pause(1, "2026-07-29 10:00:00", "2026-07-29 11:00:00")
        };
        let coffee = pause(2, "2026-07-29 11:00:05", "2026-07-29 11:15:00");
        assert_eq!(Pauses::merge_consecutive_pauses(vec![meeting, coffee], 60).len(), 2);
    }

    #[test]
    fn drops_pauses_entirely_before_workday_start() {
        let wd = workday("2026-07-29 10:04:30", None);
        let pauses = vec![pause(1, "2026-07-29 10:02:23", "2026-07-29 10:04:26")];
        let filtered = filter_pauses_to_workday(pauses, &wd);
        assert!(filtered.is_empty());
    }

    #[test]
    fn drops_pauses_entirely_after_workday_end() {
        let wd = workday("2026-07-29 10:00:00", Some("2026-07-29 18:00:00"));
        let pauses = vec![pause(1, "2026-07-29 18:30:00", "2026-07-29 18:45:00")];
        let filtered = filter_pauses_to_workday(pauses, &wd);
        assert!(filtered.is_empty());
    }

    #[test]
    fn clips_pause_that_straddles_workday_start() {
        let wd = workday("2026-07-29 10:00:00", Some("2026-07-29 18:00:00"));
        let pauses = vec![pause(1, "2026-07-29 09:50:00", "2026-07-29 10:10:00")];
        let filtered = filter_pauses_to_workday(pauses, &wd);
        assert_eq!(filtered.len(), 1);
        assert_eq!(
            filtered[0].start,
            NaiveDateTime::parse_from_str("2026-07-29 10:00:00", "%Y-%m-%d %H:%M:%S").unwrap()
        );
        assert_eq!(
            filtered[0].end.unwrap(),
            NaiveDateTime::parse_from_str("2026-07-29 10:10:00", "%Y-%m-%d %H:%M:%S").unwrap()
        );
        assert_eq!(filtered[0].duration.unwrap().num_minutes(), 10);
    }

    #[test]
    fn a_stored_moment_reads_as_the_clock_on_the_wall_whoever_wrote_it() {
        let at = NaiveDate::from_ymd_opt(2025, 6, 20).unwrap().and_hms_opt(21, 17, 7).unwrap();
        for text in [
            "2025-06-20 21:17:07",
            "2025-06-20T21:17:07.661213600+02:00",
            "2025-06-20T21:17:07-04:00",
            "2025-06-20 21:17:07.661",
            "2025-06-20T21:17:07",
        ] {
            assert_eq!(read_moment(text).map(stamp), Some(stamp(at)), "{text}");
        }
        assert_eq!(read_moment("lunch"), None);
        assert_eq!(read_moment(""), None);
    }

    #[test]
    fn keeps_pause_fully_inside_workday() {
        let wd = workday("2026-07-29 10:00:00", Some("2026-07-29 18:00:00"));
        let pauses = vec![pause(1, "2026-07-29 12:00:00", "2026-07-29 12:20:00")];
        let filtered = filter_pauses_to_workday(pauses, &wd);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].duration.unwrap().num_minutes(), 20);
    }
}
