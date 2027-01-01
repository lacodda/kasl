//! Which day a moment belongs to.
//!
//! Work after midnight belongs to the day it was begun in. A day runs from its
//! boundary - `monitor.day_boundary`, three in the morning unless said
//! otherwise - to the next day's, so an evening that ended at half past one is
//! one evening, and `kasl end` at that hour ends the day it is meant for.
//!
//! Every question of the kind "what day is it", "is this pause of that day"
//! is asked here, of one answer:
//!
//! * **What was recorded stays what it was.** The boundary is kept with the
//!   date it holds from: days recorded while it was midnight go on being read
//!   from midnight to midnight, and a new one holds from the next date on, so
//!   no report already sent changes (ADR 0038).
//! * **A day still being worked at its boundary goes on**, an hour at a time.
//!   The watcher says so ([`DayBounds::put_off`]), and everything that reads
//!   the day reads it with that hour.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::db::day_bounds::{self, DayBounds};
//!
//! let bounds = DayBounds::read()?;
//! let now = chrono::Local::now().naive_local();
//! println!("It is the day of {}, until {}", bounds.of(now), bounds.ends(bounds.of(now)));
//! assert_eq!(day_bounds::today()?, bounds.of(now));
//! # Ok(())
//! # }
//! ```

use crate::db::db::Db;
use crate::libs::config::{Config, MonitorConfig};
use anyhow::{Context, Result};
use chrono::{Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use rusqlite::{Connection, params};
use std::collections::BTreeMap;
use tracing::debug;

/// `begins` is `HH:MM`. A row with `only_this` set is about its date alone; any
/// other holds from its date until the next one.
pub(crate) const SCHEMA_DAY_BOUNDS: &str = "CREATE TABLE IF NOT EXISTS day_bounds (
    date TEXT NOT NULL,
    begins TEXT NOT NULL,
    only_this INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (date, only_this)
)";

/// The latest hour a day can begin at. Somebody who works nights sleeps until
/// the afternoon, and past noon "the day before" stops meaning anything.
const LATEST: NaiveTime = NaiveTime::from_hms_opt(12, 0, 0).expect("noon is a time");

/// How long after the boundary it is still night: who looks at the machine then
/// has not begun the day.
const NIGHT_GOES_ON: TimeDelta = TimeDelta::hours(2);

const CLOCK: &str = "%H:%M";

/// Where every day begins and ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayBounds {
    /// The hour days begin at, from the date it holds from.
    from: BTreeMap<NaiveDate, NaiveTime>,
    /// The days that begin later than that, since the one before went on.
    put_off: BTreeMap<NaiveDate, NaiveTime>,
    /// The shortest pause the report counts.
    least_pause: TimeDelta,
    /// The shortest stretch of work the report counts.
    least_work: TimeDelta,
}

/// The day it is now.
pub fn today() -> Result<NaiveDate> {
    Ok(DayBounds::read()?.of(Local::now().naive_local()))
}

/// The day `moment` belongs to.
pub fn day_of(moment: NaiveDateTime) -> Result<NaiveDate> {
    Ok(DayBounds::read()?.of(moment))
}

/// `03:00`, as `monitor.day_boundary` spells it.
pub fn boundary(text: &str) -> Result<NaiveTime, String> {
    let time = NaiveTime::parse_from_str(text.trim(), CLOCK).map_err(|_| format!("'{text}' is not a time - expected HH:MM"))?;
    if time > LATEST {
        return Err(format!("{text} is after noon, and a day begins by then"));
    }
    Ok(time)
}

impl DayBounds {
    pub fn read() -> Result<DayBounds> {
        DayBounds::read_in(&Db::new()?.conn)
    }

    /// The bounds as an open database has them.
    ///
    /// A boundary that was changed in the configuration is written down here,
    /// by whoever asks first, to hold from the next date on.
    pub fn read_in(conn: &Connection) -> Result<DayBounds> {
        let monitor = Config::read().unwrap_or_default().monitor.unwrap_or_default();
        let mut bounds = DayBounds::midnight(&monitor);
        let mut stmt = conn.prepare_cached("SELECT date, begins, only_this FROM day_bounds")?;
        let rows = stmt.query_map([], |row| Ok((row.get::<_, NaiveDate>(0)?, row.get::<_, String>(1)?, row.get::<_, bool>(2)?)))?;
        for row in rows {
            let (date, begins, only_this) = row.context("cannot read where the days begin")?;
            let begins = boundary(&begins).map_err(|error| anyhow::anyhow!("the beginning of {date} does not read: {error}"))?;
            if only_this { &mut bounds.put_off } else { &mut bounds.from }.insert(date, begins);
        }

        // One that does not read changes nothing; `kasl config` names it.
        if let Ok(wanted) = boundary(&monitor.day_boundary)
            && let Some(tomorrow) = Local::now().date_naive().succ_opt()
            && bounds.hold_from(tomorrow, wanted)
            && let Err(error) = bounds.keep(conn, tomorrow)
        {
            // It is read the same way until it can be written down.
            debug!("the day's new boundary is not kept yet: {error:#}");
        }
        Ok(bounds)
    }

    /// Every day from midnight to midnight.
    pub fn midnight(monitor: &MonitorConfig) -> DayBounds {
        let minutes = |minutes: u64| TimeDelta::minutes(i64::try_from(minutes).unwrap_or(i64::MAX / 60_000));
        DayBounds {
            from: BTreeMap::new(),
            put_off: BTreeMap::new(),
            least_pause: minutes(monitor.min_pause_duration),
            least_work: minutes(monitor.min_work_interval),
        }
    }

    /// Has days begin at `begins` from `date` on; `false` when they do already.
    pub fn hold_from(&mut self, date: NaiveDate, begins: NaiveTime) -> bool {
        if self.hour(date) == begins {
            return false;
        }
        self.from.remove(&date);
        // Back to what held before is no change.
        if self.hour(date) != begins {
            self.from.insert(date, begins);
        }
        true
    }

    /// Writes down what holds from `date`.
    fn keep(&self, conn: &Connection, date: NaiveDate) -> Result<()> {
        match self.from.get(&date) {
            Some(begins) => conn.execute(
                "INSERT INTO day_bounds (date, begins) VALUES (?1, ?2) ON CONFLICT (date, only_this) DO UPDATE SET begins = excluded.begins",
                params![date, begins.format(CLOCK).to_string()],
            )?,
            None => conn.execute("DELETE FROM day_bounds WHERE date = ?1 AND only_this = 0", [date])?,
        };
        Ok(())
    }

    /// Lets the day before `date` go on for an hour more, and returns when
    /// `date` begins now; `None` when it is noon and a day begins whatever
    /// goes on.
    pub fn put_off(&mut self, conn: &Connection, date: NaiveDate) -> Result<Option<NaiveDateTime>> {
        let begins = (self.begins(date) + TimeDelta::hours(1)).time();
        if begins > LATEST {
            return Ok(None);
        }
        conn.execute(
            "INSERT INTO day_bounds (date, begins, only_this) VALUES (?1, ?2, 1) ON CONFLICT (date, only_this) DO UPDATE SET begins = excluded.begins",
            params![date, begins.format(CLOCK).to_string()],
        )
        .with_context(|| format!("cannot put off the beginning of {date}"))?;
        self.put_off.insert(date, begins);
        Ok(Some(self.begins(date)))
    }

    /// The hour the boundary stands at on `date`.
    fn hour(&self, date: NaiveDate) -> NaiveTime {
        self.from.range(..=date).next_back().map_or(NaiveTime::MIN, |(_, begins)| *begins)
    }

    /// When `date` begins.
    pub fn begins(&self, date: NaiveDate) -> NaiveDateTime {
        let hour = self.hour(date);
        date.and_time(self.put_off.get(&date).map_or(hour, |later| hour.max(*later)))
    }

    /// When `date` ends, which is when the next day begins.
    pub fn ends(&self, date: NaiveDate) -> NaiveDateTime {
        date.succ_opt().map_or(NaiveDateTime::MAX, |next| self.begins(next))
    }

    /// The day `moment` belongs to.
    pub fn of(&self, moment: NaiveDateTime) -> NaiveDate {
        let date = moment.date();
        if moment < self.begins(date) { date.pred_opt().unwrap_or(date) } else { date }
    }

    /// The moment of `date` at which a clock shows `time`: `00:30` of a Monday
    /// is half an hour after its midnight.
    pub fn at(&self, date: NaiveDate, time: NaiveTime) -> NaiveDateTime {
        let moment = date.and_time(time);
        if moment < self.begins(date) { moment + Days::new(1) } else { moment }
    }

    /// The moment of `date` after `start` at which a clock shows `time`, or the
    /// one before it when the day is over by then.
    ///
    /// The two differ on a day with the same hour in it twice: the one a later
    /// boundary holds from the morning after.
    pub fn at_after(&self, date: NaiveDate, time: NaiveTime, start: NaiveDateTime) -> NaiveDateTime {
        let moment = self.at(date, time);
        let later = moment + Days::new(1);
        if moment <= start && later < self.ends(date) { later } else { moment }
    }

    /// Whether `moment` is in the night, when somebody at the machine may have
    /// come to look something up, and a day begins only with work.
    pub fn is_night(&self, moment: NaiveDateTime) -> bool {
        moment < moment.date().and_time(self.hour(moment.date())) + NIGHT_GOES_ON
    }

    /// The midnight a day goes on past; `None` for one that ends there.
    pub fn small_hours(&self, date: NaiveDate) -> Option<NaiveDateTime> {
        let midnight = date.succ_opt()?.and_time(NaiveTime::MIN);
        (midnight < self.ends(date)).then_some(midnight)
    }

    /// The shortest pause the report counts.
    pub fn least_pause(&self) -> TimeDelta {
        self.least_pause
    }

    /// The shortest stretch of work the report counts.
    pub fn least_work(&self) -> TimeDelta {
        self.least_work
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
    }

    fn clock(text: &str) -> NaiveTime {
        NaiveTime::parse_from_str(text, CLOCK).unwrap()
    }

    /// Midnight until Wednesday the 14th, four in the morning from then on.
    fn moved() -> DayBounds {
        let mut bounds = DayBounds::midnight(&MonitorConfig::default());
        assert!(bounds.hold_from(day("2026-10-14"), clock("04:00")));
        bounds
    }

    #[test]
    fn work_after_midnight_belongs_to_the_day_before() {
        let bounds = moved();
        assert_eq!(bounds.of(at("2026-10-15 01:30")), day("2026-10-14"));
        assert_eq!(bounds.of(at("2026-10-15 03:59")), day("2026-10-14"));
        assert_eq!(bounds.of(at("2026-10-15 04:00")), day("2026-10-15"));
        assert_eq!(bounds.of(at("2026-10-15 23:59")), day("2026-10-15"));
    }

    #[test]
    fn what_was_recorded_before_keeps_its_midnight() {
        let bounds = moved();
        assert_eq!(bounds.of(at("2026-10-13 01:30")), day("2026-10-13"));
        // The evening before the change goes on past midnight already.
        assert_eq!(bounds.of(at("2026-10-14 01:30")), day("2026-10-13"));
        assert_eq!(bounds.begins(day("2026-10-13")), at("2026-10-13 00:00"));
        assert_eq!(bounds.ends(day("2026-10-13")), at("2026-10-14 04:00"));
        assert_eq!(bounds.ends(day("2026-10-12")), at("2026-10-13 00:00"));
    }

    #[test]
    fn every_moment_belongs_to_the_one_day_that_holds_it() {
        let mut bounds = moved();
        bounds.hold_from(day("2026-10-17"), clock("11:00"));
        bounds.hold_from(day("2026-10-19"), clock("00:00"));
        bounds.put_off.insert(day("2026-10-15"), clock("06:00"));
        let mut moment = at("2026-10-11 00:00");
        while moment < at("2026-10-22 00:00") {
            let date = bounds.of(moment);
            assert!(bounds.begins(date) <= moment && moment < bounds.ends(date), "{moment} is not in {date}");
            moment += TimeDelta::minutes(30);
        }
    }

    #[test]
    fn a_boundary_said_and_taken_back_leaves_nothing() {
        let mut bounds = moved();
        let before = bounds.clone();
        assert!(!bounds.hold_from(day("2026-10-20"), clock("04:00")));
        assert!(bounds.hold_from(day("2026-10-20"), clock("06:00")));
        assert!(bounds.hold_from(day("2026-10-20"), clock("05:00")));
        assert!(bounds.hold_from(day("2026-10-20"), clock("04:00")));
        assert_eq!(bounds, before);
    }

    #[test]
    fn a_time_typed_for_a_day_is_the_one_inside_it() {
        let bounds = moved();
        let monday = day("2026-10-19");
        assert_eq!(bounds.at(monday, clock("14:00")), at("2026-10-19 14:00"));
        assert_eq!(bounds.at(monday, clock("00:30")), at("2026-10-20 00:30"));
        assert_eq!(bounds.at(day("2026-10-12"), clock("00:30")), at("2026-10-12 00:30"));

        // The last day that begins at midnight has one in the morning twice.
        let twice = day("2026-10-13");
        assert_eq!(bounds.at_after(twice, clock("01:00"), at("2026-10-13 14:00")), at("2026-10-14 01:00"));
        assert_eq!(bounds.at_after(twice, clock("01:00"), at("2026-10-13 00:10")), at("2026-10-13 01:00"));
        // And a day without it is not stretched to have it.
        assert_eq!(
            bounds.at_after(day("2026-10-12"), clock("01:00"), at("2026-10-12 14:00")),
            at("2026-10-12 01:00")
        );
        assert_eq!(bounds.at_after(monday, clock("13:00"), at("2026-10-19 14:00")), at("2026-10-19 13:00"));
    }

    #[test]
    fn a_day_put_off_is_kept_and_stops_at_noon() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute(SCHEMA_DAY_BOUNDS, []).unwrap();
        let mut bounds = moved();
        let friday = day("2026-10-16");
        assert_eq!(bounds.put_off(&conn, friday).unwrap(), Some(at("2026-10-16 05:00")));
        assert_eq!(bounds.of(at("2026-10-16 04:20")), day("2026-10-15"));
        assert_eq!(bounds.of(at("2026-10-17 04:20")), day("2026-10-17"), "only that one");
        for _ in 0..7 {
            assert!(bounds.put_off(&conn, friday).unwrap().is_some());
        }
        assert_eq!(bounds.begins(friday), at("2026-10-16 12:00"));
        assert_eq!(bounds.put_off(&conn, friday).unwrap(), None);
        let kept: String = conn
            .query_row("SELECT begins FROM day_bounds WHERE only_this = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, "12:00");
    }

    #[test]
    fn the_night_ends_two_hours_after_the_boundary() {
        let bounds = moved();
        assert!(bounds.is_night(at("2026-10-15 00:10")));
        assert!(bounds.is_night(at("2026-10-15 05:59")));
        assert!(!bounds.is_night(at("2026-10-15 06:00")));
        assert!(!bounds.is_night(at("2026-10-15 23:00")));
        assert_eq!(bounds.small_hours(day("2026-10-14")), Some(at("2026-10-15 00:00")));
        assert_eq!(bounds.small_hours(day("2026-10-12")), None, "a day to midnight has none");
    }

    #[test]
    fn a_day_begins_by_noon() {
        assert_eq!(boundary("04:00"), Ok(clock("04:00")));
        assert_eq!(boundary(" 12:00 "), Ok(clock("12:00")));
        assert!(boundary("12:01").unwrap_err().contains("after noon"));
        assert!(boundary("four").unwrap_err().contains("not a time"));
    }
}
