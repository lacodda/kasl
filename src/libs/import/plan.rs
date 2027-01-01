//! Turning time entries into kasl's days: a workday, its pauses, its tasks.
//!
//! A day is the entries that started on its date. The workday runs from the
//! first entry's start to the last one's end, and a gap between entries is a
//! pause when it is as long as the pause the watcher would have noticed
//! (`monitor.pause_threshold`): what a gap shorter than that holds, a watcher
//! would have counted as work, and so does the import. From there an
//! imported day is judged as any day - the long pauses slice it, the short
//! ones count against its productivity - so a week from another tracker and
//! a week kasl watched are measured with one rule.
//!
//! A task is one description in one project, worked on over any number of
//! days: one chain, one row on each day it has entries, at the time the
//! first of them began. Its project and its tags become its tags. An entry
//! with no description is named by its tracker task, or else its project;
//! one with none of them adds its time to the day and no task.
//!
//! Some days are not imported, and the plan says which and why: a day that
//! is not over yet belongs to the watcher, and a day kasl already holds
//! anything of - a workday, a pause, a task - stays as kasl has it, so no
//! day is ever half one tracker's and half another's.

use super::entries::Entry;
use crate::db::day_bounds::DayBounds;
use crate::db::pauses::Pauses;
use crate::db::workdays::Workday;
use crate::libs::config::MonitorConfig;
use crate::libs::pause::Pause;
use crate::libs::report::{calculate_work_intervals, filter_short_intervals};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What an import would write, and what it leaves out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// In date order.
    pub days: Vec<Day>,
    /// In the order they were first worked on.
    pub tasks: Vec<Task>,
    /// In date order.
    pub skipped: Vec<Skipped>,
}

/// One imported workday.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub date: NaiveDate,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub pauses: Vec<Gap>,
    /// How many of the file's entries made it.
    pub entries: usize,
}

impl Day {
    /// The work `kasl report` will count on the day once it is written.
    ///
    /// The report's own steps, on the pauses before they are stored: merged
    /// across a negligible burst of work, the long ones slicing the day, the
    /// intervals too short to count left out. The preview and every report
    /// after the import then show one number for the day.
    pub fn work(&self, monitor: &MonitorConfig) -> Duration {
        let pauses: Vec<Pause> = self
            .pauses
            .iter()
            .map(|gap| Pause::detected(0, gap.start, Some(gap.end), Some(gap.end - gap.start)))
            .collect();
        let shortest = i64::try_from(monitor.min_pause_duration)
            .ok()
            .and_then(Duration::try_minutes)
            .unwrap_or(Duration::MAX);
        let long: Vec<Pause> = Pauses::merge_consecutive_pauses(pauses, i64::try_from(monitor.pause_merge_gap).unwrap_or(i64::MAX))
            .into_iter()
            .filter(|pause| pause.duration.is_some_and(|length| length >= shortest))
            .collect();
        let workday = Workday {
            id: 0,
            date: self.date,
            start: self.start,
            end: Some(self.end),
        };
        let intervals = calculate_work_intervals(&workday, self.end, &long);
        let (counted, _) = filter_short_intervals(&intervals, monitor.min_work_interval);
        counted.iter().fold(Duration::zero(), |work, interval| work + interval.duration)
    }
}

/// A gap between entries long enough to be a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
}

/// One task, with a row on each day it was worked on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub name: String,
    /// The project first, then the entries' tags, each once.
    pub tags: Vec<String>,
    /// The days it was worked on, in date order.
    pub rows: Vec<TaskDay>,
}

/// One day of a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskDay {
    /// When its first entry of the day began.
    pub at: NaiveDateTime,
    /// What its entries of the day add up to.
    pub spent: Duration,
}

/// A date the file has entries on that is not imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skipped {
    pub date: NaiveDate,
    pub why: Why,
    pub entries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Today or later: a day is imported once it is over, and today belongs to the watcher.
    NotOver,
    /// kasl already holds a workday, a pause or a task on that date.
    Recorded,
}

/// What a task is named, when its entry names anything at all.
fn task_name(entry: &Entry) -> Option<&str> {
    [&entry.description, &entry.task, &entry.project]
        .into_iter()
        .find(|name| !name.is_empty())
        .map(String::as_str)
}

/// Works out the days and tasks the entries make.
///
/// `recorded` are the dates kasl already holds anything on; `pause` is the
/// shortest gap the watcher would have recorded as a pause; an entry is of the
/// day it began in.
pub fn plan(entries: &[Entry], today: NaiveDate, recorded: &BTreeSet<NaiveDate>, pause: Duration, bounds: &DayBounds) -> Plan {
    let mut by_date: BTreeMap<NaiveDate, Vec<&Entry>> = BTreeMap::new();
    for entry in entries {
        by_date.entry(bounds.of(entry.start)).or_default().push(entry);
    }

    let mut plan = Plan::default();
    let mut kept: Vec<&Entry> = Vec::new();
    for (date, mut day) in by_date {
        let why = if date >= today {
            Some(Why::NotOver)
        } else if recorded.contains(&date) {
            Some(Why::Recorded)
        } else {
            None
        };
        if let Some(why) = why {
            plan.skipped.push(Skipped { date, why, entries: day.len() });
            continue;
        }
        day.sort_by_key(|entry| (entry.start, entry.end));
        plan.days.push(workday(date, &day, pause));
        kept.extend(day);
    }

    plan.tasks = tasks(&kept, bounds);
    plan
}

/// The workday the entries of one date make: their span, and the gaps in it long enough to be pauses.
///
/// `entries` are in start order; overlapping and touching entries are one stretch of work.
fn workday(date: NaiveDate, entries: &[&Entry], pause: Duration) -> Day {
    let start = entries[0].start;
    let mut end = entries[0].end;
    let mut pauses = Vec::new();
    for entry in &entries[1..] {
        if entry.start > end && entry.start - end >= pause {
            pauses.push(Gap { start: end, end: entry.start });
        }
        end = end.max(entry.end);
    }
    Day {
        date,
        start,
        end,
        pauses,
        entries: entries.len(),
    }
}

/// The tasks the kept entries name, each with one row per day.
///
/// `entries` are in date order and in start order within a date, so the
/// first entry of a task on a date is its earliest there.
fn tasks(entries: &[&Entry], bounds: &DayBounds) -> Vec<Task> {
    let mut tasks: Vec<Task> = Vec::new();
    let mut found: HashMap<(&str, &str), (usize, NaiveDate)> = HashMap::new();
    for entry in entries {
        let Some(name) = task_name(entry) else {
            continue;
        };
        let date = bounds.of(entry.start);
        let day = TaskDay {
            at: entry.start,
            spent: entry.end - entry.start,
        };
        let at = match found.get_mut(&(name, entry.project.as_str())) {
            Some((at, last)) => {
                if *last != date {
                    tasks[*at].rows.push(day);
                    *last = date;
                } else if let Some(row) = tasks[*at].rows.last_mut() {
                    row.spent += day.spent;
                }
                *at
            }
            None => {
                found.insert((name, entry.project.as_str()), (tasks.len(), date));
                let tags = if entry.project.is_empty() { Vec::new() } else { vec![entry.project.clone()] };
                tasks.push(Task {
                    name: name.to_string(),
                    tags,
                    rows: vec![day],
                });
                tasks.len() - 1
            }
        };
        for tag in &entry.tags {
            if !tasks[at].tags.contains(tag) {
                tasks[at].tags.push(tag.clone());
            }
        }
    }
    tasks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
    }

    fn entry(description: &str, project: &str, start: &str, end: &str) -> Entry {
        Entry {
            start: at(start),
            end: at(end),
            description: description.into(),
            project: project.into(),
            task: String::new(),
            tags: Vec::new(),
        }
    }

    const MINUTE: Duration = Duration::minutes(1);

    fn plan_of(entries: &[Entry]) -> Plan {
        plan(entries, date("2026-12-01"), &BTreeSet::new(), MINUTE, &midnight())
    }

    fn midnight() -> DayBounds {
        DayBounds::midnight(&MonitorConfig::default())
    }

    #[test]
    fn an_entry_after_midnight_is_of_the_evening_it_began_in() {
        let entries = [
            entry("A", "", "2026-11-03 20:00", "2026-11-03 23:50"),
            entry("B", "", "2026-11-04 00:20", "2026-11-04 01:30"),
            entry("A", "", "2026-11-04 09:00", "2026-11-04 12:00"),
        ];
        let mut bounds = midnight();
        bounds.hold_from(date("2026-11-01"), "03:00:00".parse().unwrap());
        let plan = plan(&entries, date("2026-12-01"), &BTreeSet::new(), MINUTE, &bounds);
        let days: Vec<_> = plan.days.iter().map(|day| (day.date, day.end)).collect();
        assert_eq!(
            days,
            [(date("2026-11-03"), at("2026-11-04 01:30")), (date("2026-11-04"), at("2026-11-04 12:00"))]
        );
        assert_eq!(plan.tasks[0].rows.len(), 2, "A was worked on in both days");
    }

    #[test]
    fn a_day_spans_its_entries_and_its_gaps_are_its_pauses() {
        let plan = plan_of(&[
            entry("Lunch is a gap", "Web", "2026-11-03 13:00", "2026-11-03 17:30"),
            entry("Morning", "Web", "2026-11-03 09:00", "2026-11-03 12:15"),
        ]);
        let day = &plan.days[0];
        assert_eq!((day.start, day.end), (at("2026-11-03 09:00"), at("2026-11-03 17:30")));
        assert_eq!(
            day.pauses,
            [Gap {
                start: at("2026-11-03 12:15"),
                end: at("2026-11-03 13:00")
            }]
        );
        assert_eq!(day.work(&MonitorConfig::default()), Duration::minutes(3 * 60 + 15 + 4 * 60 + 30));
    }

    #[test]
    fn the_work_of_a_day_is_what_the_report_will_count() {
        // A five-minute gap is a short pause: recorded, and counted as work
        // by the report; a ten-minute stretch between two long pauses is too
        // short to count at the default minimum.
        let day = &plan_of(&[
            entry("A", "", "2026-11-03 09:00", "2026-11-03 10:00"),
            entry("B", "", "2026-11-03 10:05", "2026-11-03 11:00"),
            entry("C", "", "2026-11-03 11:30", "2026-11-03 11:38"),
            entry("D", "", "2026-11-03 12:30", "2026-11-03 13:00"),
        ])
        .days[0];
        assert_eq!(day.pauses.len(), 3);
        assert_eq!(day.work(&MonitorConfig::default()), Duration::minutes(2 * 60 + 30));
    }

    #[test]
    fn a_gap_shorter_than_the_watcher_would_notice_is_work() {
        let mut entries = vec![
            entry("A", "", "2026-11-03 09:00", "2026-11-03 10:00"),
            entry("B", "", "2026-11-03 10:00", "2026-11-03 11:00"),
            entry("C", "", "2026-11-03 11:00", "2026-11-03 12:00"),
        ];
        // Thirty seconds between B and C: under the minute the watcher waits.
        entries[2].start += Duration::seconds(30);
        let day = &plan_of(&entries).days[0];
        assert!(day.pauses.is_empty(), "{:?}", day.pauses);
        assert_eq!(day.work(&MonitorConfig::default()), Duration::hours(3));
    }

    #[test]
    fn overlapping_entries_are_one_stretch_of_work() {
        let day = &plan_of(&[
            entry("A", "", "2026-11-03 09:00", "2026-11-03 11:00"),
            entry("B", "", "2026-11-03 10:00", "2026-11-03 10:30"),
            entry("C", "", "2026-11-03 11:30", "2026-11-03 12:00"),
        ])
        .days[0];
        assert_eq!(
            day.pauses,
            [Gap {
                start: at("2026-11-03 11:00"),
                end: at("2026-11-03 11:30")
            }]
        );
        assert_eq!(day.end, at("2026-11-03 12:00"));
    }

    #[test]
    fn today_and_recorded_days_are_left_out_and_said() {
        let recorded = BTreeSet::from([date("2026-11-04")]);
        let plan = plan(
            &[
                entry("A", "", "2026-11-03 09:00", "2026-11-03 10:00"),
                entry("A", "", "2026-11-04 09:00", "2026-11-04 10:00"),
                entry("A", "", "2026-12-01 09:00", "2026-12-01 10:00"),
                entry("A", "", "2026-12-01 11:00", "2026-12-01 12:00"),
            ],
            date("2026-12-01"),
            &recorded,
            MINUTE,
            &midnight(),
        );
        assert_eq!(plan.days.iter().map(|day| day.date).collect::<Vec<_>>(), [date("2026-11-03")]);
        assert_eq!(
            plan.skipped,
            [
                Skipped {
                    date: date("2026-11-04"),
                    why: Why::Recorded,
                    entries: 1
                },
                Skipped {
                    date: date("2026-12-01"),
                    why: Why::NotOver,
                    entries: 2
                },
            ]
        );
        // A task's rows are on the imported days only.
        assert_eq!(plan.tasks[0].rows.iter().map(|row| row.at).collect::<Vec<_>>(), [at("2026-11-03 09:00")]);
    }

    #[test]
    fn a_task_is_one_description_in_one_project_with_a_row_a_day() {
        let mut tagged = entry("Fix login", "Web", "2026-11-04 14:00", "2026-11-04 15:00");
        tagged.tags = vec!["bug".into()];
        let plan = plan_of(&[
            entry("Fix login", "Web", "2026-11-03 09:00", "2026-11-03 10:00"),
            entry("Fix login", "Web", "2026-11-03 15:00", "2026-11-03 16:00"),
            entry("Fix login", "Mobile", "2026-11-03 11:00", "2026-11-03 12:00"),
            tagged,
        ]);
        assert_eq!(plan.tasks.len(), 2);
        let web = &plan.tasks[0];
        assert_eq!(web.name, "Fix login");
        assert_eq!(web.tags, ["Web", "bug"]);
        let row = |start: &str, minutes: i64| TaskDay {
            at: at(start),
            spent: Duration::minutes(minutes),
        };
        assert_eq!(web.rows, [row("2026-11-03 09:00", 120), row("2026-11-04 14:00", 60)]);
        assert_eq!(plan.tasks[1].tags, ["Mobile"]);
    }

    #[test]
    fn an_entry_without_a_description_is_named_by_what_it_has() {
        let mut by_task = entry("", "Web", "2026-11-03 09:00", "2026-11-03 10:00");
        by_task.task = "Sprint 12".into();
        let plan = plan_of(&[
            by_task,
            entry("", "Web", "2026-11-03 10:30", "2026-11-03 11:00"),
            entry("", "", "2026-11-03 11:30", "2026-11-03 12:00"),
        ]);
        let names: Vec<&str> = plan.tasks.iter().map(|task| task.name.as_str()).collect();
        assert_eq!(names, ["Sprint 12", "Web"]);
        // The nameless entry still counts on the day.
        assert_eq!(plan.days[0].end, at("2026-11-03 12:00"));
        assert_eq!(plan.days[0].entries, 3);
    }

    #[test]
    fn an_entry_past_midnight_belongs_to_the_day_it_started() {
        let plan = plan_of(&[entry("Late", "", "2026-11-03 23:00", "2026-11-04 01:00")]);
        assert_eq!(plan.days.len(), 1);
        assert_eq!(plan.days[0].date, date("2026-11-03"));
        assert_eq!(plan.days[0].end, at("2026-11-04 01:00"));
    }
}
