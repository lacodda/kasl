//! What the watcher leaves behind about its own life: when it last started,
//! whether a person stopped it, and how it crashed.
//!
//! A watcher that is not running cannot say why, so it says so in advance:
//! the keeper that runs it (see [`crate::libs::keeper`]) writes down every
//! crash, `kasl watch --stop` writes down a stop by hand, and every watcher
//! writes down its start. From that, [`absence`] tells a command why nothing
//! is being recorded - stopped on purpose, crashed, or simply not started -
//! and `kasl doctor` shows the last crash in the watcher's own words.
//!
//! The record is a small JSON file in the data directory, not a table: a
//! database that cannot be opened is one of the things that kills a watcher,
//! and its crash has to be written down all the same.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::libs::watcher_record::{self, Absence};
//!
//! match watcher_record::absence() {
//!     None => println!("the watcher is running"),
//!     Some(Absence::Crashed(crash)) => println!("it crashed: {}", crash.summary()),
//!     Some(other) => println!("not running: {other:?}"),
//! }
//! # Ok(())
//! # }
//! ```

use crate::libs::daemon;
use crate::libs::data_storage::DataStorage;
use crate::libs::messages::Message;
use crate::libs::output;
use anyhow::Result;
use chrono::{Local, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The record's file in the data directory.
pub const RECORD_FILE: &str = "kasl-watch.json";

/// How many crashes the record keeps; the oldest go first.
const KEPT_CRASHES: usize = 20;

/// How many bytes of a crashed watcher's last words are kept.
const REASON_LIMIT: usize = 4000;

/// One time the watcher ended with a failure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Crash {
    /// When it ended, local time.
    pub at: NaiveDateTime,
    /// How it ended: `exit code 101`, `killed by signal 11`, `ended with an error`.
    pub exit: String,
    /// What it said last: the error it ended on, or the last lines it wrote.
    pub reason: String,
    /// The keeper stopped starting it again: it crashed too often in a row.
    #[serde(default)]
    pub gave_up: bool,
}

impl Crash {
    /// A crash at `at`, its reason cut to what is worth keeping.
    pub fn new(at: NaiveDateTime, exit: impl Into<String>, reason: &str, gave_up: bool) -> Self {
        Self {
            at: whole_seconds(at),
            exit: exit.into(),
            reason: tail(reason.trim(), REASON_LIMIT),
            gave_up,
        }
    }

    /// The line of the reason that says the most: a panic's message, an
    /// error line, or the last thing written.
    pub fn summary(&self) -> String {
        let lines: Vec<&str> = self.reason.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        let telling = lines
            .iter()
            .rev()
            .find(|line| line.contains("panicked at") || line.starts_with("error:"))
            .or_else(|| lines.last())
            .copied()
            .unwrap_or("");
        if telling.is_empty() { self.exit.clone() } else { telling.to_string() }
    }
}

/// The watcher's record, as the file holds it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// When a watcher last started, however it was started.
    #[serde(default)]
    pub started_at: Option<NaiveDateTime>,
    /// When a person last stopped it with `kasl watch --stop`.
    #[serde(default)]
    pub stopped_by_hand_at: Option<NaiveDateTime>,
    /// Why the watcher does not hear the key in `hotkeys.pause`; none when it
    /// does, or when there is no such key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkey: Option<String>,
    /// The latest crashes, oldest first.
    #[serde(default)]
    pub crashes: Vec<Crash>,
}

impl Record {
    /// Reads the record; a missing or unreadable file is an empty record.
    ///
    /// Unreadable is not an error on purpose: this is read on the way out of
    /// every command, and a half-written file must not fail a report.
    pub fn read() -> Record {
        path()
            .ok()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Writes the record whole: into a file beside it, then over it, so a
    /// reader never sees half of one.
    fn write(&self) -> Result<()> {
        let path = path()?;
        let partial = path.with_extension("json.partial");
        std::fs::write(&partial, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&partial, &path)?;
        Ok(())
    }

    /// The last crash.
    pub fn last_crash(&self) -> Option<&Crash> {
        self.crashes.last()
    }

    /// Why a watcher that is not running is not running, from the record alone.
    ///
    /// Whatever happened last explains it: a stop by hand after the last
    /// start, or a crash after it. Neither means it ended with the session
    /// or the machine, or was killed - nothing it could write down.
    pub fn explain(&self) -> Absence {
        let Some(started) = self.started_at else {
            return Absence::NeverStarted;
        };
        let stopped = self.stopped_by_hand_at.filter(|at| *at >= started);
        let crashed = self.last_crash().filter(|crash| crash.at >= started);
        match (stopped, crashed) {
            (Some(stopped), Some(crash)) if crash.at > stopped => Absence::Crashed(crash.clone()),
            (Some(stopped), _) => Absence::StoppedByHand(stopped),
            (None, Some(crash)) => Absence::Crashed(crash.clone()),
            (None, None) => Absence::Ended,
        }
    }
}

/// Why no watcher is running.
#[derive(Debug, Clone, PartialEq)]
pub enum Absence {
    /// No watcher has ever run with this data directory.
    NeverStarted,
    /// `kasl watch --stop` stopped it, at this moment.
    StoppedByHand(NaiveDateTime),
    /// It crashed and was not started again.
    Crashed(Crash),
    /// It ended without a word: with the session, the machine, or a kill.
    Ended,
}

/// Why no watcher is running; `None` while one is.
pub fn absence() -> Option<Absence> {
    if daemon::is_running() {
        return None;
    }
    Some(Record::read().explain())
}

/// Says, on stderr, that no watcher is running and why; says nothing while one runs.
///
/// One line at the end of a command at a terminal: soft, because the command
/// did what it was asked, and there, because a watcher that is not running
/// is a day that is not being recorded - which otherwise shows only in the
/// evening's report.
pub fn tell_if_not_running() {
    let Some(absence) = absence() else {
        return;
    };
    let message = match absence {
        Absence::NeverStarted => Message::WatcherOffNeverStarted,
        Absence::StoppedByHand(at) => Message::WatcherOffStoppedByHand(when(at, now())),
        Absence::Crashed(crash) => Message::WatcherOffCrashed(when(crash.at, now())),
        Absence::Ended => Message::WatcherOff,
    };
    output::emit_aside(output::Kind::Warning, &message);
}

/// A moment as a person reads it next to now: the time alone today, the date
/// and time before.
pub fn when(at: NaiveDateTime, now: NaiveDateTime) -> String {
    if at.date() == now.date() {
        at.format("%H:%M").to_string()
    } else {
        at.format("%Y-%m-%d %H:%M").to_string()
    }
}

/// Notes that a watcher has started: the stop by hand, if any, is over.
pub fn started(at: NaiveDateTime) -> Result<()> {
    let mut record = Record::read();
    record.started_at = Some(whole_seconds(at));
    record.write()
}

/// Notes that a person stopped the watcher.
pub fn stopped_by_hand(at: NaiveDateTime) -> Result<()> {
    let mut record = Record::read();
    record.stopped_by_hand_at = Some(whole_seconds(at));
    record.write()
}

/// Notes why the running watcher has no hotkey, or that nothing is wrong with it.
pub fn hotkey(trouble: Option<String>) -> Result<()> {
    let mut record = Record::read();
    if record.hotkey == trouble {
        return Ok(());
    }
    record.hotkey = trouble;
    record.write()
}

/// Writes a crash down, keeping the latest [`KEPT_CRASHES`].
pub fn crashed(crash: Crash) -> Result<()> {
    let mut record = Record::read();
    record.crashes.push(crash);
    let excess = record.crashes.len().saturating_sub(KEPT_CRASHES);
    record.crashes.drain(..excess);
    record.write()
}

/// The record's path.
pub fn path() -> Result<PathBuf> {
    DataStorage::new().get_path(RECORD_FILE)
}

/// Now, to the second, as the record stores moments.
pub fn now() -> NaiveDateTime {
    whole_seconds(Local::now().naive_local())
}

fn whole_seconds(at: NaiveDateTime) -> NaiveDateTime {
    at.with_nanosecond(0).unwrap_or(at)
}

/// The last `limit` bytes of `text`, cut at a character boundary.
///
/// The end is what is kept: a crash's cause is the last thing it wrote.
fn tail(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut start = text.len() - limit;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 3).unwrap().and_hms_opt(hour, minute, 0).unwrap()
    }

    fn crash(hour: u32, minute: u32) -> Crash {
        Crash::new(
            at(hour, minute),
            "exit code 101",
            "thread 'main' panicked at src/libs/monitor.rs:10:5:\nboom",
            false,
        )
    }

    #[test]
    fn a_record_with_no_start_has_never_run() {
        assert_eq!(Record::default().explain(), Absence::NeverStarted);
    }

    #[test]
    fn whatever_happened_last_explains_the_absence() {
        let started = Record {
            started_at: Some(at(9, 0)),
            ..Default::default()
        };
        assert_eq!(started.explain(), Absence::Ended);

        let crashed = Record {
            crashes: vec![crash(11, 0)],
            ..started.clone()
        };
        assert!(matches!(crashed.explain(), Absence::Crashed(c) if c.at == at(11, 0)));

        let stopped_after = Record {
            stopped_by_hand_at: Some(at(12, 0)),
            ..crashed.clone()
        };
        assert_eq!(stopped_after.explain(), Absence::StoppedByHand(at(12, 0)));

        let crashed_after = Record {
            stopped_by_hand_at: Some(at(10, 0)),
            ..crashed
        };
        assert!(matches!(crashed_after.explain(), Absence::Crashed(_)));
    }

    #[test]
    fn what_happened_before_the_last_start_explains_nothing() {
        // A crash yesterday, a stop by hand before lunch, then a new start:
        // a watcher gone now went some other way.
        let record = Record {
            started_at: Some(at(13, 0)),
            stopped_by_hand_at: Some(at(12, 0)),
            crashes: vec![crash(8, 0)],
            ..Record::default()
        };
        assert_eq!(record.explain(), Absence::Ended);
    }

    #[test]
    fn the_summary_is_the_panic_or_the_error_not_the_noise_after_it() {
        let panic = Crash::new(
            at(9, 0),
            "exit code 101",
            "thread 'tokio-runtime-worker' panicked at src/libs/inbox.rs:42:9:\nindex out of bounds\nnote: run with `RUST_BACKTRACE=1`",
            false,
        );
        assert_eq!(panic.summary(), "thread 'tokio-runtime-worker' panicked at src/libs/inbox.rs:42:9:");

        let error = Crash::new(
            at(9, 0),
            "exit code 1",
            "Monitor is running\nerror: the input listener stopped: MissingDisplayError",
            false,
        );
        assert_eq!(error.summary(), "error: the input listener stopped: MissingDisplayError");

        let silent = Crash::new(at(9, 0), "killed by signal 11", "", false);
        assert_eq!(silent.summary(), "killed by signal 11");
    }

    #[test]
    fn a_long_reason_keeps_its_end() {
        let long = format!("{}the cause", "x".repeat(REASON_LIMIT * 2));
        let kept = Crash::new(at(9, 0), "exit code 1", &long, false).reason;
        assert_eq!(kept.len(), REASON_LIMIT);
        assert!(kept.ends_with("the cause"));
        // Cut inside a multi-byte character, the cut moves to the next boundary.
        assert!(tail(&"é".repeat(10), 5).chars().all(|c| c == 'é'));
    }

    #[test]
    fn a_moment_today_is_its_time_and_an_earlier_one_has_its_date() {
        assert_eq!(when(at(14, 2), at(18, 0)), "14:02");
        let yesterday = at(14, 2) - chrono::Duration::days(1);
        assert_eq!(when(yesterday, at(9, 0)), "2026-12-02 14:02");
    }

    #[test]
    fn moments_are_kept_to_the_second() {
        let precise = at(9, 0).with_nanosecond(123_456_789).unwrap();
        assert_eq!(Crash::new(precise, "x", "", false).at, at(9, 0));
    }
}
