//! The week at a glance: its days, its tasks, and how long the stretches got.
//!
//! One reading for `kasl week`, its `--json`, the MCP `week` tool and Friday's
//! toast. The days are [`Summary`]'s, so a day is as long here as in the
//! report and the month; the stretches are [`crate::libs::stretch`]'s.

use crate::db::tasks::Tasks;
use crate::db::workdays::Workdays;
use crate::libs::formatter::format_span;
use crate::libs::json;
use crate::libs::report::WorkInterval;
use crate::libs::stretch;
use crate::libs::summary::{DailySummary, Norm, Summary, week_bounds};
use crate::libs::task::{Task, TaskFilter, latest_in_chains};
use anyhow::Result;
use chrono::{Datelike, Duration, NaiveDate};

/// One day of the week.
#[derive(Debug, Clone)]
pub struct WeekDay {
    pub summary: DailySummary,
    /// The longest stretch without a break; `None` for a day not recorded.
    pub longest: Option<Duration>,
    /// Tasks written on the day.
    pub tasks: usize,
}

/// A week, read once for every way of saying it.
#[derive(Debug, Clone)]
pub struct Week {
    /// The Monday and the Sunday.
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Recorded days, company rest days, days off and holidays, in date order.
    pub days: Vec<WeekDay>,
    /// Rest days counted as full days among the others, as the month has them.
    pub total: Duration,
    pub average: Duration,
    pub productivity: Option<f64>,
    pub norm: Norm,
    /// The recorded days alone.
    pub worked: Duration,
    /// Tasks of the week, one carried from day to day counted once.
    pub tasks: usize,
    /// Those of them that ended the week done.
    pub tasks_done: usize,
    /// The stretches over [`stretch::LONG_HOURS`] without a break, in order.
    pub long_stretches: Vec<WorkInterval>,
}

impl Week {
    /// The week `date` falls in, with the company's rest days when the
    /// reporting API is configured.
    pub async fn read(date: NaiveDate) -> Result<Week> {
        Self::of(Summary::week(date).await?)
    }

    /// The same week from this machine's records alone: what the watcher says
    /// on Friday, when the reporting API may not answer.
    pub fn read_local(date: NaiveDate) -> Result<Week> {
        let (from, to) = week_bounds(date);
        Self::of(Summary::recorded(from, to)?)
    }

    fn of(summary: Summary) -> Result<Week> {
        let mut longest = std::collections::HashMap::new();
        let mut long_stretches = Vec::new();
        for workday in Workdays::new()?.fetch_range(summary.from, summary.to)? {
            let stretches = stretch::of_day(&workday)?;
            if let Some(most) = stretches.iter().map(|s| s.duration).max() {
                longest.insert(workday.date, most);
            }
            long_stretches.extend(stretches.into_iter().filter(stretch::is_long));
        }

        let mut tasks_db = Tasks::new()?;
        let mut written: Vec<(NaiveDate, Vec<Task>)> = Vec::new();
        for date in summary.from.iter_days().take_while(|date| *date <= summary.to) {
            written.push((date, tasks_db.fetch(TaskFilter::Date(date))?));
        }
        let chains = latest_in_chains(written.iter().flat_map(|(_, tasks)| tasks));
        let tasks_done = chains.iter().filter(|task| task.is_done()).count();
        let tasks = chains.len();

        let worked = summary
            .days
            .iter()
            .filter(|day| day.recorded)
            .fold(Duration::zero(), |sum, day| sum + day.duration);
        let days = summary
            .days
            .into_iter()
            .map(|day| WeekDay {
                longest: longest.get(&day.date).copied(),
                tasks: written.iter().find(|(date, _)| *date == day.date).map_or(0, |(_, tasks)| tasks.len()),
                summary: day,
            })
            .collect();
        Ok(Week {
            from: summary.from,
            to: summary.to,
            days,
            total: summary.total,
            average: summary.average,
            productivity: summary.productivity,
            norm: summary.norm,
            worked,
            tasks,
            tasks_done,
            long_stretches,
        })
    }

    /// Whether a day of work was recorded at all.
    pub fn has_work(&self) -> bool {
        self.days.iter().any(|day| day.summary.recorded)
    }

    /// `38h 10m worked, 12 tasks (9 done), 2 stretches over 3h without a break`.
    ///
    /// The last part is left out of a week that had none.
    pub fn sentence(&self) -> String {
        let mut said = vec![format!("{} worked", format_span(&self.worked))];
        said.push(match self.tasks {
            0 => "no tasks recorded".to_string(),
            1 => format!("1 task ({} done)", self.tasks_done),
            tasks => format!("{tasks} tasks ({} done)", self.tasks_done),
        });
        match self.long_stretches.len() {
            0 => {}
            1 => said.push(format!("1 stretch over {}h without a break", stretch::LONG_HOURS)),
            many => said.push(format!("{many} stretches over {}h without a break", stretch::LONG_HOURS)),
        }
        said.join(", ")
    }

    /// The week as `kasl week --json` and the MCP `week` tool give it.
    pub fn to_json(&self) -> json::Week {
        let week = self.from.iso_week();
        json::Week {
            week: format!("{}-W{:02}", week.year(), week.week()),
            from: self.from,
            to: self.to,
            days: self
                .days
                .iter()
                .map(|day| json::WeekDay {
                    day: day.summary.to_json(),
                    longest_stretch_seconds: day.longest.as_ref().map(json::seconds),
                    tasks: day.tasks,
                })
                .collect(),
            total_seconds: json::seconds(&self.total),
            average_seconds: json::seconds(&self.average),
            productivity: self.productivity.map(json::percent),
            norm_seconds: json::seconds(&self.norm.asked),
            balance_seconds: self.norm.balance.num_seconds(),
            worked_seconds: json::seconds(&self.worked),
            tasks: self.tasks,
            tasks_done: self.tasks_done,
            long_stretches: self.long_stretches.iter().map(json::Interval::from).collect(),
        }
    }
}
