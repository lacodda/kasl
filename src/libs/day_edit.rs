//! A recorded day as something to put right: when it began and ended, what it
//! was made of, and what a correction of one stretch does to the record.
//!
//! `kasl day edit` shows the stretches and asks; what may be said about them,
//! and what becomes of the rows, is decided here.
//!
//! Nothing the watcher saw is changed or deleted. A correction is a stated
//! pause put over it, as `kasl pauses add --keep` puts one, and taking that
//! back shows what was seen again.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::libs::day_edit::{Row, Timeline};
//!
//! let today = chrono::Local::now().date_naive();
//! if let Some(day) = Timeline::read(today)? {
//!     for row in &day.rows {
//!         println!("{} - {}", row.start(), row.end());
//!     }
//! }
//! # Ok(())
//! # }
//! ```

use crate::db::day_bounds::{self, DayBounds};
use crate::db::pauses::{ByHand, Pauses};
use crate::db::workdays::Workdays;
use crate::libs::by_hand;
use crate::libs::config::{Config, MonitorConfig};
use crate::libs::pause::Pause;
use crate::libs::report::{DayWork, calculate_work_intervals, workday_end_time};
use anyhow::{Result, bail};
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike};

/// What is left of a pause the watcher saw, when it is made shorter, is worth
/// a word from this long on.
const LEAST_LEFT_OVER: Duration = Duration::minutes(1);

/// A day as the report counts it, stretch by stretch.
#[derive(Debug, Clone)]
pub struct Timeline {
    pub date: NaiveDate,
    pub start: NaiveDateTime,
    /// The end on record; `None` for a day still going on, or never ended.
    pub ended: Option<NaiveDateTime>,
    /// Where the day ends for the report: `ended`, now, or the last activity seen.
    pub until: NaiveDateTime,
    /// What the report adds up for the day.
    pub worked: Duration,
    /// In order of time; time away that was work follows the stretch it is in.
    pub rows: Vec<Row>,
    /// Whether it is the day it is now.
    pub today: bool,
    bounds: DayBounds,
}

/// One stretch of a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Work {
        start: NaiveDateTime,
        end: NaiveDateTime,
        /// Whether the report counts it: `false` under `monitor.min_work_interval`.
        counted: bool,
    },
    Away {
        pause: Pause,
        /// Taken by hand and not over yet.
        on: bool,
    },
}

impl Row {
    pub fn start(&self) -> NaiveDateTime {
        match self {
            Row::Work { start, .. } => *start,
            Row::Away { pause, .. } => pause.start,
        }
    }

    pub fn end(&self) -> NaiveDateTime {
        match self {
            Row::Work { end, .. } => *end,
            Row::Away { pause, .. } => pause.end.unwrap_or(pause.start),
        }
    }
}

/// A stretch as somebody typed it: `13:00-13:45`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Typed {
    pub from: NaiveTime,
    pub to: NaiveTime,
}

/// `9:05` or `09:05`.
pub fn clock(text: &str) -> Result<NaiveTime, String> {
    let text = text.trim();
    NaiveTime::parse_from_str(text, "%H:%M").map_err(|_| format!("'{text}' is not a time - expected HH:MM"))
}

/// `13:00-13:45`, with or without spaces around the dash. `23:30-00:30` reads
/// too: which days go on past midnight is the day's to say.
pub fn stretch(text: &str) -> Result<Typed, String> {
    let (from, to) = text
        .split_once(['-', '\u{2013}'])
        .ok_or_else(|| format!("'{}' is not a stretch of time - expected HH:MM-HH:MM", text.trim()))?;
    let typed = Typed {
        from: clock(from)?,
        to: clock(to)?,
    };
    if typed.to == typed.from {
        return Err(not_after(typed));
    }
    Ok(typed)
}

fn not_after(typed: Typed) -> String {
    format!("{} is not after {}", typed.to.format("%H:%M"), typed.from.format("%H:%M"))
}

impl Timeline {
    /// Reads the day as `kasl report` counts it; `None` when nothing was recorded.
    pub fn read(date: NaiveDate) -> Result<Option<Timeline>> {
        let Some(workday) = Workdays::new()?.fetch(date)? else {
            return Ok(None);
        };
        let monitor = monitor()?;
        let bounds = DayBounds::read()?;
        let until = workday_end_time(&workday, &Pauses::new()?.get_workday_pauses(&workday)?, &bounds);
        let pauses = Pauses::new()?.set_min_duration(monitor.min_pause_duration).get_workday_pauses(&workday)?;
        let on = Pauses::new()?.by_hand()?.map(|on| on.id);

        let intervals = calculate_work_intervals(&workday, until, &pauses).into_iter();
        let work = intervals.filter(|interval| interval.start < until).map(|interval| Row::Work {
            start: interval.start,
            end: interval.end,
            counted: !interval.is_short(monitor.min_work_interval),
        });
        let mut rows: Vec<Row> = work.collect();
        // The night after a day nobody ended is a pause up to the next morning:
        // the day was over where it began.
        let of_the_day = pauses.into_iter().filter(|pause| pause.start < until).map(|pause| {
            let end = pause.end.unwrap_or(until).min(until);
            Pause {
                end: Some(end),
                duration: Some(end - pause.start),
                ..pause
            }
        });
        rows.extend(of_the_day.map(|pause| Row::Away {
            on: on == Some(i64::from(pause.id)),
            pause,
        }));
        // A meeting from the first minute of a stretch comes after the stretch.
        rows.sort_by_key(|row| (row.start(), matches!(row, Row::Away { .. })));

        Ok(Some(Timeline {
            date,
            start: workday.start,
            ended: workday.end,
            until,
            worked: DayWork::of(&workday, &monitor)?.work,
            rows,
            today: date == bounds.of(by_hand::this_second()),
            bounds,
        }))
    }

    /// The moments `typed` stands for, when it is said about `row`.
    ///
    /// A record keeps seconds and nobody types them, so a minute some stretch
    /// begins or ends in means that very moment: `13:45` after a pause that
    /// ended at 13:45:20 begins there, not twenty seconds inside it.
    ///
    /// Refused outside the day, and over another pause somebody stated.
    pub fn place(&self, row: &Row, typed: Typed) -> Result<(NaiveDateTime, NaiveDateTime), String> {
        let minute = Duration::minutes(1);
        let clock = |time: NaiveTime, after: NaiveDateTime| self.bounds.at_after(self.date, time, after);
        let from = self
            .edge(typed.from, row.start())
            .max()
            .unwrap_or_else(|| clock(typed.from, self.start - minute));
        let to = self.edge(typed.to, row.end()).min().unwrap_or_else(|| clock(typed.to, from));
        if to <= from {
            return Err(not_after(typed));
        }
        if from < self.start || to > self.until {
            return Err(format!("the day is {} - {}", self.start.format("%H:%M"), self.until.format("%H:%M")));
        }
        let own = match row {
            Row::Away { pause, .. } if pause.protected => Some(pause.id),
            _ => None,
        };
        for other in &self.rows {
            if let Row::Away { pause, .. } = other
                && pause.protected
                && Some(pause.id) != own
                && other.start() < to
                && from < other.end()
            {
                return Err(format!("{} is there already", said(pause)));
            }
        }
        Ok((from, to))
    }

    /// The moments in the minute `typed` where something begins or ends: only
    /// `own`, when it is one of them.
    fn edge(&self, typed: NaiveTime, own: NaiveDateTime) -> impl Iterator<Item = NaiveDateTime> {
        let named = move |moment: &NaiveDateTime| same_minute(moment.time(), typed);
        let is_own = named(&own);
        let others = self.rows.iter().flat_map(|row| [row.start(), row.end()]).chain([self.start, self.until]);
        others.chain([own]).filter(named).filter(move |moment| !is_own || *moment == own)
    }
}

/// What a correction came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Corrected {
    /// The stretch as it stands now.
    pub pause: Pause,
    /// What the pause no longer covers, and counts as work since.
    pub worked: Vec<(NaiveDateTime, NaiveDateTime)>,
}

/// Records that somebody was away from `from` to `to`; a reason in
/// `monitor.work_reasons` makes it work.
pub fn away(from: NaiveDateTime, to: NaiveDateTime, reason: &str) -> Result<Pause> {
    let reason = by_hand::worded(reason);
    let work = monitor()?.counts_as_work(reason.as_deref());
    let mut pause = Pause {
        protected: true,
        reason,
        work,
        ..Pause::detected(0, from, Some(to), Some(to - from))
    };
    pause.id = i32::try_from(Pauses::new()?.insert_stated(&pause)?)?;
    Ok(pause)
}

/// Says why `pause` was, or with nothing in `reason` takes the reason off.
///
/// The reason decides whether it was work, unless somebody has marked it as
/// work without one that does.
pub fn say_why(pause: &Pause, on: bool, reason: &str) -> Result<Corrected> {
    let monitor = monitor()?;
    let marked = pause.work && !monitor.counts_as_work(pause.reason.as_deref());
    let reason = by_hand::worded(reason);
    let work = marked || monitor.counts_as_work(reason.as_deref());
    restate(pause, on, Pause { reason, work, ..pause.clone() })
}

/// Says that `pause` was work, or was not, whatever its reason.
pub fn count_as_work(pause: &Pause, on: bool, work: bool) -> Result<Corrected> {
    restate(pause, on, Pause { work, ..pause.clone() })
}

/// Says when `pause` really was.
pub fn move_to(pause: &Pause, from: NaiveDateTime, to: NaiveDateTime) -> Result<Corrected> {
    let anew = Pause {
        start: from,
        end: Some(to),
        duration: Some(to - from),
        ..pause.clone()
    };
    restate(pause, false, anew)
}

/// Takes a stated pause back: what the watcher saw there shows again.
pub fn take_back(pause: &Pause) -> Result<()> {
    Pauses::new()?.delete(pause.id)
}

/// Writes `anew` in the place of `pause`.
///
/// A stated one is changed where it is. One the watcher saw is left alone, and
/// the correction is stated over it; the minutes a shorter one gives up are
/// stated as work, since somebody has just said that they were.
fn restate(pause: &Pause, on: bool, anew: Pause) -> Result<Corrected> {
    let pauses = Pauses::new()?;
    if on {
        pauses.restate_by_hand(&ByHand {
            id: i64::from(pause.id),
            start: anew.start,
            reason: anew.reason.clone(),
            work: anew.work,
            held: pauses.by_hand()?.is_some_and(|on| on.held),
        })?;
        return Ok(Corrected { pause: anew, worked: vec![] });
    }
    if pause.protected {
        pauses.restate(&anew)?;
        return Ok(Corrected { pause: anew, worked: vec![] });
    }

    let mut stated = Pause {
        protected: true,
        // The watcher's word for how it knew says nothing of what a person says.
        source: None,
        ..anew
    };
    stated.id = i32::try_from(pauses.insert_stated(&stated)?)?;
    let (Some(old), Some(new)) = (pause.end, stated.end) else {
        return Ok(Corrected { pause: stated, worked: vec![] });
    };
    let worked: Vec<_> = [(pause.start, stated.start.min(old)), (new.max(pause.start), old)]
        .into_iter()
        .filter(|(from, to)| *to - *from >= LEAST_LEFT_OVER)
        .collect();
    for (from, to) in &worked {
        pauses.insert_stated(&Pause {
            protected: true,
            work: true,
            ..Pause::detected(0, *from, Some(*to), Some(*to - *from))
        })?;
    }
    Ok(Corrected { pause: stated, worked })
}

/// What saying the times of a day anew came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Times {
    pub start: NaiveDateTime,
    pub end: Option<NaiveDateTime>,
    /// The times on record before; `None` when nothing was recorded.
    pub before: Option<(NaiveDateTime, Option<NaiveDateTime>)>,
}

impl Times {
    /// Whether anything is different by the clock.
    pub fn changed(&self) -> bool {
        self.before != Some((self.start, self.end))
    }

    /// Whether the day has an end it did not have.
    pub fn ended(&self) -> bool {
        self.end.is_some() && self.before.is_none_or(|(_, end)| end.is_none())
    }
}

/// What the record of `date` would say with these times, or why it cannot;
/// what is not said stays as it is.
///
/// A minute the record already has keeps its seconds.
fn times(date: NaiveDate, start: Option<NaiveTime>, end: Option<NaiveTime>) -> Result<Times> {
    let now = by_hand::this_second();
    let bounds = DayBounds::read()?;
    let today = bounds.of(now);
    if date > today {
        bail!("{date} has not begun yet");
    }
    let known = Workdays::new()?.fetch(date)?;
    let said = |typed: Option<NaiveTime>, known: Option<NaiveDateTime>, after: NaiveDateTime| match (typed, known) {
        (Some(typed), Some(known)) if same_minute(known.time(), typed) => Some(known),
        (Some(typed), _) => Some(bounds.at_after(date, typed, after)),
        (None, known) => known,
    };
    let Some(start) = said(start, known.as_ref().map(|day| day.start), NaiveDateTime::MIN) else {
        bail!("nothing was recorded on {date}: say when it began, with --start");
    };
    let anew = said(end, known.as_ref().and_then(|day| day.end), start);
    if known.is_none() && anew.is_none() && date != today {
        bail!("nothing was recorded on {date}: say when it ended as well, with --end");
    }

    let last = anew.unwrap_or(now);
    if last > now || (date == today && start > now) {
        bail!("it is {} now: nothing later can be recorded", now.format("%H:%M"));
    }
    // An open day of the past ends where activity was last seen, wherever that is.
    if anew.is_some() && start >= last {
        // Typed for this morning, when it was still the evening before.
        if start.date() != date {
            bail!(
                "{date} begins at {}, and {} before that is the day before's",
                bounds.begins(date).format("%H:%M"),
                start.format("%H:%M")
            );
        }
        bail!("a day that begins at {} cannot end at {}", start.format("%H:%M"), last.format("%H:%M"));
    }

    Ok(Times {
        start,
        end: anew,
        before: known.as_ref().map(|day| (day.start, day.end)),
    })
}

/// Whether [`set_times`] would take these times, for a prompt that asks again.
pub fn check_times(date: NaiveDate, start: Option<NaiveTime>, end: Option<NaiveTime>) -> Result<(), String> {
    times(date, start, end).map(drop).map_err(|error| error.to_string())
}

/// Says when `date` began and ended; what is not said stays as it is.
///
/// A day nothing was recorded on is recorded, given both its times - or only
/// the first, when it is today and goes on.
pub fn set_times(date: NaiveDate, start: Option<NaiveTime>, end: Option<NaiveTime>) -> Result<Times> {
    let times = times(date, start, end)?;
    if !times.changed() {
        return Ok(times);
    }
    let mut workdays = Workdays::new()?;
    workdays.insert_start(date)?;
    workdays.update_start(date, times.start)?;
    if let Some(end) = times.end {
        // As `kasl end` has it: there is nothing left to come back to.
        if date == day_bounds::today()? {
            let pauses = Pauses::new()?;
            if let Some(on) = pauses.by_hand()? {
                pauses.end_by_hand(&on, end)?;
            }
        }
        workdays.update_end(date, Some(end))?;
    }
    Ok(times)
}

/// Opens an ended day again.
pub fn reopen(date: NaiveDate) -> Result<()> {
    Workdays::new()?.update_end(date, None)
}

/// `13:00 - 13:45: lunch`.
pub fn said(pause: &Pause) -> String {
    let end = pause.end.unwrap_or(pause.start);
    format!("{} - {}{}", pause.start.format("%H:%M"), end.format("%H:%M"), by_hand::aside(pause))
}

fn monitor() -> Result<MonitorConfig> {
    Ok(Config::read()?.monitor.unwrap_or_default())
}

fn same_minute(one: NaiveTime, other: NaiveTime) -> bool {
    (one.hour(), one.minute()) == (other.hour(), other.minute())
}
