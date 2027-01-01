//! Work-interval math for the daily report: the day sliced at its
//! pauses, short-interval filtering, and the end-time fallbacks.
//!
//! ```rust
//! use kasl::libs::report::{calculate_work_intervals, filter_short_intervals, workday_end_time, WorkInterval};
//! use kasl::db::{day_bounds::DayBounds, workdays::Workday};
//! use kasl::libs::{config::MonitorConfig, pause::Pause};
//! use chrono::Local;
//!
//! let workday = Workday {
//!     id: 1,
//!     date: Local::now().date_naive(),
//!     start: Local::now().naive_local(),
//!     end: Some(Local::now().naive_local()),
//! };
//!
//! let pauses: Vec<Pause> = vec![/* pause data */];
//! let bounds = DayBounds::midnight(&MonitorConfig::default());
//! let end = workday_end_time(&workday, &pauses, &bounds);
//! let intervals = calculate_work_intervals(&workday, end, &pauses);
//!
//! // Filter short intervals for cleaner reporting
//! let (filtered_intervals, filter_info) = filter_short_intervals(&intervals, 30);
//! ```

use crate::libs::effort::DayWent;
use crate::libs::pause::Pause;
use crate::{
    db::{day_bounds::DayBounds, workdays::Workday},
    libs::productivity::Productivity,
};
use anyhow::Result;
use chrono::{Duration, NaiveDate, NaiveDateTime};

/// One uninterrupted stretch of work between pauses (or day bounds).
#[derive(Debug, Clone)]
pub struct WorkInterval {
    /// Workday start, or the end of the previous pause.
    pub start: NaiveDateTime,

    /// Start of the next pause, or the workday end.
    pub end: NaiveDateTime,

    /// `end - start`.
    pub duration: Duration,

    /// Index (into the original pause list) of the pause that ended this
    /// interval; `None` for the day's final interval.
    pub pause_after: Option<usize>,
}

impl WorkInterval {
    /// True when the interval is under `min_minutes`.
    ///
    /// ```rust
    /// use kasl::libs::report::WorkInterval;
    /// use chrono::{Duration, Local};
    ///
    /// let start_time = Local::now().naive_local();
    /// let interval = WorkInterval {
    ///     start: start_time,
    ///     end: start_time + Duration::minutes(20),
    ///     duration: Duration::minutes(20),
    ///     pause_after: Some(1),
    /// };
    ///
    /// assert_eq!(interval.is_short(30), true);  // 20 < 30
    /// assert_eq!(interval.is_short(15), false); // 20 >= 15
    /// ```
    pub fn is_short(&self, min_minutes: u64) -> bool {
        self.duration < Duration::minutes(min_minutes as i64)
    }
}

/// What fell under the short-interval threshold, and which pauses would
/// have to go to merge the fragments back together.
#[derive(Debug)]
pub struct ShortIntervalsInfo {
    pub count: usize,

    /// Combined length of all short intervals.
    pub total_duration: Duration,

    /// `(index in the original interval list, interval)` pairs.
    pub intervals: Vec<(usize, WorkInterval)>,

    /// Pause indices whose removal would merge each short interval into
    /// its predecessor; empty when only display filtering was requested.
    pub pauses_to_remove: Vec<usize>,
}

/// The moment the day effectively ends: the recorded end; else "now"
/// for today (guarded so a start ahead of the clock cannot make the day
/// negative); else, for an unclosed past day, the last observed pause
/// end - falling back to the start rather than stretching to "now".
///
/// A look at the machine in the small hours does not move that end: after
/// midnight only a stretch of work the report counts does.
///
/// `pauses` must be every pause of the day, whatever its length. For an
/// unclosed past day the end is the last moment activity was seen, and the
/// end of a two-minute pause is as good a sighting as the end of a lunch:
/// given only the long pauses, an evening worked between short breaks
/// vanishes from the day.
pub fn workday_end_time(workday: &Workday, pauses: &[Pause], bounds: &DayBounds) -> chrono::NaiveDateTime {
    if let Some(end) = workday.end {
        return end;
    }

    let now = chrono::Local::now().naive_local();
    // Only while the day is still today, and only if the clock has actually
    // passed the start: a workday timestamped slightly ahead of the clock - a
    // DST shift, a corrected system time - would otherwise yield an end before
    // the start, and every duration computed from it would go negative.
    if workday.date == bounds.of(now) && now > workday.start {
        return now;
    }

    // A past day that was never closed: fall back to the last thing we
    // observed. A pause that runs into the next day - the watcher's night,
    // from the last keystroke of the evening to the first of the morning -
    // was ended by the next day's activity, not this one's, so the day's last
    // sign of work is where that pause began. Work time is the same either
    // way, since a pause is no work; the end is what changes, and the end is
    // what is written down and handed to plugins.
    let over = bounds.ends(workday.date);
    let seen = pauses
        .iter()
        .filter_map(|pause| pause.end.map(|end| if end >= over { pause.start } else { end }))
        .max();
    let Some(seen) = seen else { return workday.start };
    before_the_last_looks(seen, workday, pauses, bounds).max(workday.start)
}

/// Goes back from the last moment somebody was `seen` past every look at the
/// machine after midnight: a stretch too short for the report, with a pause it
/// does count before it.
///
/// An evening that ended at six is not one that went on until two because of a
/// message read in the night.
fn before_the_last_looks(mut seen: NaiveDateTime, workday: &Workday, pauses: &[Pause], bounds: &DayBounds) -> NaiveDateTime {
    let Some(midnight) = bounds.small_hours(workday.date) else {
        return seen;
    };
    let mut away: Vec<(NaiveDateTime, NaiveDateTime)> = pauses
        .iter()
        .filter(|pause| !pause.work)
        .filter_map(|pause| pause.end.map(|end| (pause.start, end)))
        .filter(|(start, end)| *end - *start >= bounds.least_pause())
        .collect();
    away.sort_unstable();
    for (left, back) in away.into_iter().rev().filter(|(_, back)| *back < bounds.ends(workday.date)) {
        if back < midnight || seen - back >= bounds.least_work() {
            break;
        }
        seen = left;
    }
    seen
}

/// Slices the workday at its completed pauses into work intervals, up to `end`.
///
/// Pauses without an end are skipped, and so is time away that counts as work
/// ([`Pause::work`]); the rest are processed in chronological order, and the
/// tail interval runs to `end` - the day's [`workday_end_time`], taken from
/// every pause of the day. It is an argument rather than worked out here from
/// `pauses`, because the pauses a day is sliced at (the long ones) are not the
/// ones its end is seen in (all of them), and deriving one from the other cut
/// evenings off unclosed days.
///
/// ```rust
/// use kasl::libs::report::calculate_work_intervals;
/// use kasl::db::workdays::Workday;
/// use kasl::libs::pause::Pause;
/// use chrono::{Local, Duration};
///
/// let start_time = Local::now().naive_local();
/// let end_time = start_time + Duration::hours(8);
/// let lunch_start = start_time + Duration::hours(4);
/// let lunch_end = lunch_start + Duration::minutes(30);
/// let lunch_duration = Duration::minutes(30);
///
/// let workday = Workday {
///     id: 1,
///     date: start_time.date(),
///     start: start_time,
///     end: Some(end_time),
/// };
///
/// let pauses = vec![
///     Pause::detected(1, lunch_start, Some(lunch_end), Some(lunch_duration)),
/// ];
///
/// let intervals = calculate_work_intervals(&workday, end_time, &pauses);
/// println!("Generated {} work intervals", intervals.len());
/// ```
pub fn calculate_work_intervals(workday: &Workday, end_time: NaiveDateTime, pauses: &[Pause]) -> Vec<WorkInterval> {
    // Initialize interval collection and current time tracker
    let mut intervals = vec![];
    let mut current_time = workday.start;

    // Filter out incomplete pauses and sort chronologically
    // Only pauses with both start and end times can create work intervals
    let mut complete_pauses: Vec<(usize, &Pause)> = pauses.iter().enumerate().filter(|(_, pause)| pause.end.is_some() && !pause.work).collect();

    // Sort pauses by start time to ensure chronological processing
    complete_pauses.sort_by_key(|(_, pause)| pause.start);

    // Process each pause to create work intervals
    for (original_idx, pause) in complete_pauses {
        // Create work interval before this pause (if there's time)
        if current_time < pause.start {
            intervals.push(WorkInterval {
                start: current_time,
                end: pause.start,
                duration: pause.start - current_time,
                pause_after: Some(original_idx),
            });
        }

        // Move current time to the end of the pause - never back, when one
        // stated pause lies inside another.
        if let Some(pause_end) = pause.end {
            current_time = current_time.max(pause_end);
        }
    }

    // Add the final work interval after the last pause, if it lasts a second:
    // a pause going on now ends at the moment it was read, a hair before the
    // day's end was, and that hair is no interval.
    if end_time - current_time >= Duration::seconds(1) {
        intervals.push(WorkInterval {
            start: current_time,
            end: end_time,
            duration: end_time - current_time,
            pause_after: None, // No pause after the final interval
        });
    }

    intervals
}

/// Finds intervals under the threshold and the pauses whose removal
/// would merge them away; `None` when there are none.
///
/// ```rust
/// use kasl::libs::report::{analyze_short_intervals, WorkInterval};
///
/// let intervals = vec![/* work intervals */];
/// let min_duration = 30; // 30-minute minimum
///
/// match analyze_short_intervals(&intervals, min_duration) {
///     Some(analysis) => {
///         println!("Found {} short intervals", analysis.count);
///         println!("Total fragmented time: {:?}", analysis.total_duration);
///         println!("Optimization: remove pauses {:?}", analysis.pauses_to_remove);
///     },
///     None => {
///         println!("No short intervals detected - work patterns are optimal");
///     }
/// }
/// ```
///
pub fn analyze_short_intervals(intervals: &[WorkInterval], min_minutes: u64) -> Option<ShortIntervalsInfo> {
    // Collect all intervals that fall below the minimum duration threshold
    let mut short_intervals = Vec::new();
    let mut total_duration = Duration::zero();
    let mut pauses_to_remove = Vec::new();

    // Analyze each interval for duration and optimization opportunities
    for (idx, interval) in intervals.iter().enumerate() {
        if interval.is_short(min_minutes) {
            // Record this short interval for analysis
            short_intervals.push((idx, interval.clone()));
            total_duration += interval.duration;

            // Identify optimization opportunity: remove the pause that created this interval
            // To remove a short interval, we need to remove the pause before it
            // (which connects it to the previous interval)
            if idx > 0 {
                // Get the pause that created this interval by ending the previous one
                if let Some(pause_idx) = intervals[idx - 1].pause_after {
                    pauses_to_remove.push(pause_idx);
                }
            }
        }
    }

    // Return analysis results only if short intervals were found
    if short_intervals.is_empty() {
        None
    } else {
        Some(ShortIntervalsInfo {
            count: short_intervals.len(),
            total_duration,
            intervals: short_intervals,
            pauses_to_remove,
        })
    }
}

/// Splits intervals into (kept, dropped-as-short) at display time - the
/// database is never modified by this filter.
///
/// ```rust
/// use kasl::libs::report::{calculate_work_intervals, filter_short_intervals, workday_end_time};
/// use kasl::db::{day_bounds::DayBounds, workdays::Workday};
/// use kasl::libs::pause::Pause;
/// use chrono::Local;
///
/// let workday = Workday {
///     id: 1,
///     date: Local::now().date_naive(),
///     start: Local::now().naive_local(),
///     end: Some(Local::now().naive_local()),
/// };
/// let pauses: Vec<Pause> = vec![];
///
/// let bounds = DayBounds::midnight(&kasl::libs::config::MonitorConfig::default());
/// let intervals = calculate_work_intervals(&workday, workday_end_time(&workday, &pauses, &bounds), &pauses);
/// let (filtered, info) = filter_short_intervals(&intervals, 30);
///
/// if let Some(info) = info {
///     println!("Filtered {} short intervals", info.count);
/// }
/// ```
pub fn filter_short_intervals(intervals: &[WorkInterval], min_minutes: u64) -> (Vec<WorkInterval>, Option<ShortIntervalsInfo>) {
    let mut filtered_intervals = Vec::new();
    let mut short_intervals = Vec::new();
    let mut total_duration = Duration::zero();

    for (idx, interval) in intervals.iter().enumerate() {
        if interval.is_short(min_minutes) {
            // This is a short interval - add to filtered list
            short_intervals.push((idx, interval.clone()));
            total_duration += interval.duration;
        } else {
            // This interval meets minimum duration - keep it
            filtered_intervals.push(interval.clone());
        }
    }

    let filtered_info = if short_intervals.is_empty() {
        None
    } else {
        Some(ShortIntervalsInfo {
            count: short_intervals.len(),
            total_duration,
            intervals: short_intervals,
            pauses_to_remove: Vec::new(), // Not needed for display filtering
        })
    };

    (filtered_intervals, filtered_info)
}

/// Returns `(displayed duration, productivity)` for the report: the
/// duration sums the (already filtered) intervals, while productivity
/// comes from the central [`Productivity`] calculation so every command
/// shows the same figure.
///
/// ```rust,no_run
/// # fn f() -> anyhow::Result<()> {
/// use kasl::libs::report::{report_with_intervals, WorkInterval};
/// use kasl::libs::formatter::format_duration;
/// use kasl::db::workdays::Workday;
/// use chrono::Local;
///
/// let workday = Workday {
///     id: 1,
///     date: Local::now().date_naive(),
///     start: Local::now().naive_local(),
///     end: Some(Local::now().naive_local()),
/// };
/// let filtered_intervals: Vec<WorkInterval> = vec![];
///
/// let (duration, productivity) = report_with_intervals(&workday, &filtered_intervals)?;
/// println!("Work time: {}, Productivity: {:.1}%", format_duration(&duration), productivity);
/// # Ok(())
/// # }
/// ```
pub fn report_with_intervals(workday: &Workday, intervals: &[WorkInterval]) -> Result<(Duration, f64)> {
    // Calculate filtered duration based on provided intervals (for display purposes)
    let filtered_duration = intervals.iter().fold(Duration::zero(), |acc, interval| acc + interval.duration);

    // Use centralized productivity module for consistent, comprehensive calculation
    let productivity = Productivity::new(workday)?.calculate_productivity();

    Ok((filtered_duration, productivity))
}

/// What one recorded day comes to: the intervals a report counts, their sum,
/// and productivity against the configured minimum.
///
/// The one place a day's work time is worked out. The daily report, the week
/// and the month all read their days through it, so no two of them can
/// disagree about how long a day was.
pub struct DayWork {
    /// The intervals between long pauses, short ones already left out.
    pub intervals: Vec<WorkInterval>,
    /// The sum of `intervals`.
    pub work: Duration,
    pub productivity: f64,
    /// The configured minimum.
    pub threshold: f64,
    /// Whether the day is below the minimum yet - see [`Productivity::is_below_threshold`].
    pub below_threshold: bool,
    /// The short intervals `intervals` leaves out.
    pub dropped: Option<ShortIntervalsInfo>,
    /// The time away somebody gave a reason for, by reason.
    pub away: Vec<Away>,
}

/// The time one reason took on a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Away {
    /// `None` for time marked as work with no reason given.
    pub reason: Option<String>,
    /// Counted as work: nothing was taken off the day for it.
    pub work: bool,
    pub time: Duration,
}

/// Adds up the pauses that say why, one entry a reason, longest first.
///
/// `Lunch` and `lunch` are one reason, under the spelling met first. A pause
/// nobody explained is no entry: the table of intervals already shows it.
pub fn away(pauses: &[Pause]) -> Vec<Away> {
    let mut reasons: Vec<Away> = Vec::new();
    for pause in pauses.iter().filter(|pause| pause.work || pause.reason.is_some()) {
        let time = pause.duration.unwrap_or_default();
        let same =
            |known: &&mut Away| known.work == pause.work && known.reason.as_deref().map(str::to_lowercase) == pause.reason.as_deref().map(str::to_lowercase);
        match reasons.iter_mut().find(same) {
            Some(known) => known.time += time,
            None => reasons.push(Away {
                reason: pause.reason.clone(),
                work: pause.work,
                time,
            }),
        }
    }
    reasons.sort_by_key(|away| std::cmp::Reverse(away.time));
    reasons
}

impl DayWork {
    /// Works out the day: ended at the last activity any pause saw, sliced
    /// at its long pauses (manual ones always count), short intervals
    /// dropped, productivity from [`Productivity`].
    pub fn of(workday: &Workday, monitor: &crate::libs::config::MonitorConfig) -> Result<DayWork> {
        use crate::db::pauses::Pauses;
        // The end is seen in every pause; the day is sliced at the long ones -
        // detected pauses above the threshold plus any manual pauses the user
        // recorded (protected records bypass the threshold).
        let end = workday_end_time(workday, &Pauses::new()?.get_workday_pauses(workday)?, &DayBounds::read()?);
        let long_pauses = Pauses::new()?.set_min_duration(monitor.min_pause_duration).get_workday_pauses(workday)?;
        let all_intervals = calculate_work_intervals(workday, end, &long_pauses);
        let (intervals, dropped) = filter_short_intervals(&all_intervals, monitor.min_work_interval);
        let work = intervals.iter().fold(Duration::zero(), |sum, interval| sum + interval.duration);
        let gauge = Productivity::new(workday)?;

        Ok(DayWork {
            intervals,
            work,
            productivity: gauge.calculate_productivity(),
            threshold: gauge.config.min_productivity_threshold,
            below_threshold: gauge.is_below_threshold(),
            dropped,
            away: away(&long_pauses),
        })
    }
}

/// Everything `kasl report` says about one day, read once for every way of printing it.
///
/// The table and `--json` are two renderings of this, not two readings of the
/// database, so they cannot disagree about a day.
pub struct DayReport {
    pub date: NaiveDate,
    /// `None` for a day nothing was recorded on.
    pub workday: Option<Workday>,
    /// The intervals the report counts, short ones already left out.
    pub intervals: Vec<WorkInterval>,
    /// The sum of `intervals`.
    pub work: Duration,
    pub productivity: Option<f64>,
    /// The configured minimum, when there is a day to hold to it.
    pub threshold: Option<f64>,
    /// Whether the day is below the minimum yet - see [`Productivity::is_below_threshold`].
    pub below_threshold: bool,
    /// The short intervals `intervals` leaves out.
    pub dropped: Option<ShortIntervalsInfo>,
    pub tasks: Vec<crate::libs::task::Task>,
    pub inbox: crate::db::inbox::InboxCounts,
    /// The tracker the day was imported from; `None` for a day kasl recorded itself.
    pub imported_from: Option<crate::libs::import::Source>,
    /// The time away somebody gave a reason for, by reason.
    pub away: Vec<Away>,
    /// What was written of the day.
    pub note: Option<String>,
}

impl DayReport {
    /// Reads the day as `kasl report` shows it.
    pub fn read(date: NaiveDate) -> Result<DayReport> {
        use crate::db::{day_notes::DayNotes, db::Db, imports, inbox::Inbox, tasks::Tasks, workdays::Workdays};
        use crate::libs::{config::Config, task::TaskFilter};

        let tasks = Tasks::new()?.fetch(TaskFilter::Date(date))?;
        let inbox = Inbox::new()?.counts()?;
        let note = DayNotes::new()?.get(date)?;
        let Some(workday) = Workdays::new()?.fetch(date)? else {
            return Ok(DayReport {
                date,
                workday: None,
                intervals: Vec::new(),
                work: Duration::zero(),
                productivity: None,
                threshold: None,
                below_threshold: false,
                dropped: None,
                tasks,
                inbox,
                imported_from: None,
                away: Vec::new(),
                note,
            });
        };
        let imported_from = imports::source_of(&Db::new()?.conn, date)?;

        let day = DayWork::of(&workday, &Config::read()?.monitor.unwrap_or_default())?;

        Ok(DayReport {
            date,
            intervals: day.intervals,
            work: day.work,
            productivity: Some(day.productivity),
            threshold: Some(day.threshold),
            below_threshold: day.below_threshold,
            dropped: day.dropped,
            tasks,
            inbox,
            workday: Some(workday),
            imported_from,
            away: day.away,
            note,
        })
    }

    /// What its work went on, where somebody said how long a task took.
    pub fn went(&self) -> Result<Option<DayWent>> {
        let chains: Vec<i32> = self
            .tasks
            .iter()
            .filter(|task| task.spent.is_some())
            .filter_map(crate::libs::task::Task::chain)
            .collect();
        let before = crate::db::tasks::Tasks::new()?.spent_before(&chains, self.date)?;
        Ok(DayWent::of(&self.tasks, &self.away, self.work, &before))
    }

    /// `7h 40m worked, 82% productive, 5 tasks (3 done)`: the day in one line.
    ///
    /// `None` for a day nothing was recorded on.
    pub fn sentence(&self) -> Option<String> {
        self.workday.as_ref()?;
        let mut said = vec![format!("{} worked", crate::libs::formatter::format_span(&self.work))];
        if let Some(productivity) = self.productivity {
            said.push(format!("{productivity:.0}% productive"));
        }
        let done = self.tasks.iter().filter(|task| task.is_done()).count();
        said.push(crate::libs::task::tasks_said(self.tasks.len(), done));
        Some(said.join(", "))
    }

    /// The day as `--json` prints it.
    pub fn to_json(&self) -> crate::libs::json::Day {
        use crate::libs::json;
        json::Day {
            date: self.date,
            workday: self.workday.as_ref().map(|workday| json::Workday {
                start: workday.start,
                end: workday.end,
            }),
            intervals: self.intervals.iter().map(json::Interval::from).collect(),
            work_seconds: json::seconds(&self.work),
            productivity: self.productivity.map(json::percent),
            below_threshold: self.below_threshold,
            dropped: self
                .dropped
                .as_ref()
                .map(|dropped| json::Dropped {
                    count: dropped.count,
                    seconds: json::seconds(&dropped.total_duration),
                })
                .unwrap_or_default(),
            tasks: self.tasks.iter().map(json::Task::from).collect(),
            inbox: self.inbox.into(),
            imported_from: self.imported_from.map(|source| source.key()),
            away: self
                .away
                .iter()
                .map(|away| json::Away {
                    reason: away.reason.as_deref().map(|reason| crate::libs::anon::reason(reason).into_owned()),
                    work: away.work,
                    seconds: json::seconds(&away.time),
                })
                .collect(),
            note: self.note.as_deref().map(|note| crate::libs::anon::note(note).into_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, NaiveDate, NaiveDateTime};

    fn at(date: NaiveDate, h: u32, m: u32) -> NaiveDateTime {
        date.and_hms_opt(h, m, 0).unwrap()
    }

    fn workday(date: NaiveDate, start_h: u32, end: Option<NaiveDateTime>) -> Workday {
        Workday {
            id: 1,
            date,
            start: at(date, start_h, 0),
            end,
        }
    }

    fn pause(date: NaiveDate, from: (u32, u32), to: (u32, u32)) -> Pause {
        let start = at(date, from.0, from.1);
        let end = at(date, to.0, to.1);
        Pause::detected(1, start, Some(end), Some(end - start))
    }

    fn midnight() -> DayBounds {
        DayBounds::midnight(&crate::libs::config::MonitorConfig::default())
    }

    #[test]
    fn recorded_end_is_used_as_is() {
        let date = NaiveDate::from_ymd_opt(2025, 8, 22).unwrap();
        let end = at(date, 18, 0);
        let wd = workday(date, 9, Some(end));
        assert_eq!(workday_end_time(&wd, &[], &midnight()), end);
    }

    #[test]
    fn unclosed_past_day_ends_at_last_pause_not_now() {
        // Regression: "now" as the fallback stretched an unclosed August day
        // across every hour since, reporting thousands of hours.
        let date = NaiveDate::from_ymd_opt(2025, 8, 22).unwrap();
        let wd = workday(date, 9, None);
        let pauses = [pause(date, (12, 0), (12, 30)), pause(date, (16, 0), (16, 43))];

        let end = workday_end_time(&wd, &pauses, &midnight());

        assert_eq!(end, at(date, 16, 43));
        assert!(end - wd.start < Duration::hours(24));
    }

    /// The night's pause ends with the next morning's first keystroke; that is
    /// the next day's activity, and an unclosed day does not end there.
    ///
    /// Found on the owner's data: with the watcher running overnight, every
    /// unclosed day ended at the next morning's start, and `report --send
    /// --last` would have written that down.
    #[test]
    fn a_pause_into_the_next_date_ends_the_day_where_it_began() {
        let date = NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
        let next = date.succ_opt().unwrap();
        let wd = workday(date, 9, None);
        let evening = pause(date, (18, 0), (18, 20));
        let night = Pause::detected(2, at(date, 21, 51), Some(at(next, 4, 7)), Some(at(next, 4, 7) - at(date, 21, 51)));

        assert_eq!(workday_end_time(&wd, &[evening.clone(), night], &midnight()), at(date, 21, 51));
        assert_eq!(
            workday_end_time(&wd, &[evening], &midnight()),
            at(date, 18, 20),
            "a pause within the day still ends where it ended"
        );
    }

    /// Days that go on until three in the morning, from `date` on.
    fn until_three(date: NaiveDate) -> DayBounds {
        let mut bounds = midnight();
        assert!(bounds.hold_from(date, "03:00:00".parse().unwrap()));
        bounds
    }

    #[test]
    fn a_look_in_the_night_is_not_where_the_day_ended() {
        let date = NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
        let next = date.succ_opt().unwrap();
        let wd = workday(date, 9, None);
        let bounds = until_three(date);
        let away = |from: NaiveDateTime, to: NaiveDateTime| Pause::detected(1, from, Some(to), Some(to - from));
        let evening = at(date, 18, 0);

        // Three minutes at one in the morning, a minute of quiet in them.
        let looked = [
            away(evening, at(next, 1, 0)),
            away(at(next, 1, 1), at(next, 1, 2)),
            away(at(next, 1, 3), at(next, 9, 0)),
        ];
        assert_eq!(workday_end_time(&wd, &looked, &bounds), evening);
        // The machine was off by the time the watcher would have noticed.
        assert_eq!(workday_end_time(&wd, &looked[..1], &bounds), evening);

        // Back after supper, and at it until half past one.
        let worked = [
            away(evening, at(date, 23, 40)),
            away(at(next, 0, 20), at(next, 0, 50)),
            away(at(next, 1, 30), at(next, 9, 0)),
        ];
        assert_eq!(workday_end_time(&wd, &worked, &bounds), at(next, 1, 30));

        // Short quiets do not cut a night's work into looks.
        let typing = [
            away(evening, at(next, 0, 10)),
            away(at(next, 0, 15), at(next, 0, 17)),
            away(at(next, 0, 22), at(next, 0, 24)),
            away(at(next, 0, 29), at(next, 9, 0)),
        ];
        assert_eq!(workday_end_time(&wd, &typing, &bounds), at(next, 0, 29));

        // And before midnight a look counts as it always has.
        let late = [away(evening, at(date, 23, 0)), away(at(date, 23, 3), at(next, 9, 0))];
        assert_eq!(workday_end_time(&wd, &late, &bounds), at(date, 23, 3));
    }

    #[test]
    fn unclosed_past_day_without_pauses_collapses_to_start() {
        let date = NaiveDate::from_ymd_opt(2025, 8, 22).unwrap();
        let wd = workday(date, 9, None);
        assert_eq!(workday_end_time(&wd, &[], &midnight()), wd.start);
    }

    #[test]
    fn unclosed_today_never_ends_before_it_starts() {
        // A start slightly ahead of the clock - DST, a corrected system time -
        // must not produce a negative-length day, which read as 0% productivity.
        let now = chrono::Local::now().naive_local();
        let wd = workday(now.date(), 0, None);
        let wd = Workday {
            start: now + Duration::hours(2),
            ..wd
        };

        let end = workday_end_time(&wd, &[], &midnight());

        assert!(end >= wd.start, "end {end} precedes start {}", wd.start);
    }

    #[test]
    fn unclosed_today_still_runs_to_now() {
        let today = chrono::Local::now().naive_local();
        let wd = workday(today.date(), 0, None);

        let end = workday_end_time(&wd, &[], &midnight());

        // Ongoing day: end tracks the current moment rather than a past pause.
        assert!((end - today).num_seconds().abs() < 5);
    }
}
