//! A month or a week as its days add up: hours, productivity, and the norm.
//!
//! ```rust,no_run
//! # async fn f() -> anyhow::Result<()> {
//! use kasl::libs::summary::Summary;
//! use chrono::Local;
//!
//! let month = Summary::month(Local::now().date_naive()).await?;
//! println!("{} of {} hours", month.total.num_hours(), month.norm.asked.num_hours());
//! # Ok(())
//! # }
//! ```

use crate::api::si::Si;
use crate::db::day_bounds;
use crate::db::workdays::Workdays;
use crate::libs::calendar::{self, Calendar, Free};
use crate::libs::config::Config;
use crate::libs::formatter::format_span;
use crate::libs::json;
use crate::libs::messages::Message;
use crate::libs::report::DayWork;
use crate::msg_error;
use anyhow::Result;
use chrono::{Datelike, Days, Duration, Months, NaiveDate, Weekday};
use std::collections::{BTreeMap, HashSet};

/// What a company rest day counts for: the monthly report goes to payroll,
/// and a paid holiday is a day of the month's hours there.
const REST_DAY_HOURS: i64 = 8;

/// The first and the last day of the month `date` falls in.
pub fn month_bounds(date: NaiveDate) -> (NaiveDate, NaiveDate) {
    let first = date - Days::new(u64::from(date.day0()));
    // Only the last month chrono can represent has no next one to step back from.
    let last = first
        .checked_add_months(Months::new(1))
        .and_then(|next| next.pred_opt())
        .unwrap_or(NaiveDate::MAX);
    (first, last)
}

/// The Monday and the Sunday of the ISO week `date` falls in.
pub fn week_bounds(date: NaiveDate) -> (NaiveDate, NaiveDate) {
    let week = date.week(Weekday::Mon);
    // Only the first and the last week chrono can represent run past its range.
    (
        week.checked_first_day().unwrap_or(NaiveDate::MIN),
        week.checked_last_day().unwrap_or(NaiveDate::MAX),
    )
}

/// A run of days as the summaries read it: a month for `kasl sum`, a week for
/// [`crate::libs::week`].
///
/// Read once for every way of printing it, like [`crate::libs::report::DayReport`].
/// Each recorded day is worked out by [`DayWork`] - the daily report's own
/// arithmetic - so a day reads the same in a report, a week and a month.
pub struct Summary {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Recorded days, company rest days, days off and holidays, in date order.
    pub days: Vec<DailySummary>,
    pub total: Duration,
    /// Over the days that count for hours: a day off is not a day of none.
    pub average: Duration,
    /// The average over recorded days; `None` while there are none.
    pub productivity: Option<f64>,
    pub norm: Norm,
}

/// The hours a run of days asks for, and how they compare with what it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Norm {
    /// What the calendar asks for over the whole run.
    pub asked: Duration,
    /// What the run has come to: [`Summary::total`].
    pub total: Duration,
    /// How far the days before today are ahead of what they asked for;
    /// negative when they are behind it.
    pub balance: Duration,
    /// Whether every day of the run is over.
    pub over: bool,
}

impl Norm {
    /// `Norm 40h: 14h 20m to go, 1h 5m ahead so far`; `None` when the
    /// calendar asks for nothing.
    pub fn sentence(&self) -> Option<String> {
        if self.asked <= Duration::zero() {
            return None;
        }
        let minute = Duration::minutes(1);
        let more = self.total - self.asked;
        let mut said = if more >= minute {
            format!("{} over", format_span(&more))
        } else if more > -minute {
            "met".to_string()
        } else if self.over {
            format!("{} short", format_span(&-more))
        } else {
            format!("{} to go", format_span(&-more))
        };
        // How the days that are over went, while there are days to come.
        if !self.over && more <= -minute && self.balance.abs() >= minute {
            let side = if self.balance < Duration::zero() { "behind" } else { "ahead" };
            said.push_str(&format!(", {} {side} so far", format_span(&self.balance.abs())));
        }
        Some(format!("Norm {}: {said}", format_span(&self.asked)))
    }
}

impl Summary {
    /// The month `date` falls in.
    pub async fn month(date: NaiveDate) -> Result<Summary> {
        let (from, to) = month_bounds(date);
        Self::read(from, to).await
    }

    /// The week, Monday to Sunday, `date` falls in.
    pub async fn week(date: NaiveDate) -> Result<Summary> {
        let (from, to) = week_bounds(date);
        Self::read(from, to).await
    }

    /// Reads the days from `from` to `to`, both included, with the company's
    /// rest days among them when the reporting API is configured.
    pub async fn read(from: NaiveDate, to: NaiveDate) -> Result<Summary> {
        let config = Config::read()?;
        let rest_dates = rest_dates(&config, from, to).await;
        Self::with_rest_days(from, to, &config, rest_dates)
    }

    /// The recorded days alone, from this machine's database: nothing is asked
    /// of the reporting API.
    pub fn recorded(from: NaiveDate, to: NaiveDate) -> Result<Summary> {
        Self::with_rest_days(from, to, &Config::read()?, HashSet::new())
    }

    fn with_rest_days(from: NaiveDate, to: NaiveDate, config: &Config, rest_dates: HashSet<NaiveDate>) -> Result<Summary> {
        let monitor = config.monitor.clone().unwrap_or_default();
        let full = Duration::seconds((config.productivity.clone().unwrap_or_default().workday_hours * 3600.0) as i64);
        let calendar = Calendar::read(config, from, to)?;

        let mut days = BTreeMap::new();
        for workday in Workdays::new()?.fetch_range(from, to)? {
            let work = DayWork::of(&workday, &monitor)?;
            days.insert(
                workday.date,
                DailySummary {
                    date: workday.date,
                    duration: work.work,
                    productivity: work.productivity,
                    recorded: true,
                    rest_day: false,
                    free: calendar.free(workday.date),
                },
            );
        }
        let nothing = |date, free| DailySummary {
            date,
            duration: Duration::zero(),
            productivity: 0.0,
            recorded: false,
            rest_day: false,
            free,
        };
        for date in rest_dates {
            days.entry(date).or_insert_with(|| DailySummary {
                duration: Duration::hours(REST_DAY_HOURS),
                rest_day: true,
                ..nothing(date, None)
            });
        }
        for date in calendar::dates(from, to) {
            if let Some(free) = calendar.free(date) {
                days.entry(date).or_insert_with(|| nothing(date, Some(free)));
            }
        }

        // A rest day is hours nobody worked, so it asks for what it counts
        // for; and nothing is asked of the days before the record began, which
        // kasl knows nothing about.
        let today = day_bounds::today()?;
        let began = Workdays::new()?.first_recorded()?.unwrap_or(today);
        let norm_of = |date| match days.get(&date) {
            Some(day) if day.rest_day => day.duration,
            _ if date < began => Duration::zero(),
            _ => calendar.norm(date, full),
        };
        let mut norm = Duration::zero();
        let mut balance = Duration::zero();
        for date in calendar::dates(from, to) {
            let asked = norm_of(date);
            norm += asked;
            if date < today {
                balance += days.get(&date).map_or(Duration::zero(), |day| day.duration) - asked;
            }
        }

        let days: Vec<DailySummary> = days.into_values().collect();
        let total = days.iter().fold(Duration::zero(), |sum, day| sum + day.duration);
        let counted = days.iter().filter(|day| day.recorded || day.rest_day).count() as i64;
        let recorded = days.iter().filter(|day| day.recorded).count() as f64;
        let productivity: f64 = days.iter().map(|day| day.productivity).sum();
        Ok(Summary {
            from,
            to,
            total,
            average: Duration::seconds(total.num_seconds() / counted.max(1)),
            productivity: (productivity > 0.0 && recorded > 0.0).then_some(productivity / recorded),
            days,
            norm: Norm {
                asked: norm,
                total,
                balance,
                over: to < today,
            },
        })
    }

    /// The month as `kasl sum --json` prints it.
    pub fn to_month_json(&self) -> json::Month {
        json::Month {
            month: self.from.format("%Y-%m").to_string(),
            days: self.days.iter().map(DailySummary::to_json).collect(),
            total_seconds: json::seconds(&self.total),
            average_seconds: json::seconds(&self.average),
            productivity: self.productivity.map(json::percent),
            norm_seconds: json::seconds(&self.norm.asked),
            balance_seconds: self.norm.balance.num_seconds(),
        }
    }
}

/// The company's rest days from `from` to `to`, asked of the reporting API
/// year by year; none when it is not configured.
///
/// A failed request is said on stderr and leaves the summary to local data:
/// the hours recorded on this machine are worth showing without the calendar.
async fn rest_dates(config: &Config, from: NaiveDate, to: NaiveDate) -> HashSet<NaiveDate> {
    let mut dates = HashSet::new();
    let Some(si_config) = &config.si else {
        return dates;
    };
    let mut si = Si::new(si_config);
    for year in from.year()..=to.year() {
        let Some(in_year) = NaiveDate::from_ymd_opt(year, 1, 1) else {
            continue;
        };
        match si.rest_dates(in_year).await {
            Ok(found) => dates.extend(found.into_iter().filter(|date| (from..=to).contains(date))),
            Err(e) => msg_error!(Message::ErrorRequestingRestDates(e.to_string())),
        }
    }
    dates
}

/// One day's line in a summary.
#[derive(Debug, Clone)]
pub struct DailySummary {
    /// Local calendar date.
    pub date: NaiveDate,

    /// Net productive time: presence minus pauses.
    pub duration: Duration,

    /// Productivity percentage for the day, 0-100.
    pub productivity: f64,

    /// Whether the watcher recorded the day.
    pub recorded: bool,

    /// A company rest day counted as a full day, rather than a recorded one.
    pub rest_day: bool,

    /// A day somebody took off, or a holiday - worked on, perhaps, all the same.
    pub free: Option<Free>,
}

impl DailySummary {
    /// What kind of day it was, as the documents name it.
    pub fn kind(&self) -> &'static str {
        match &self.free {
            _ if self.rest_day => "rest_day",
            Some(free) => free.kind,
            None => "work",
        }
    }

    /// The day as the month's and the week's documents list it.
    pub fn to_json(&self) -> json::SummaryDay {
        json::SummaryDay {
            date: self.date,
            kind: self.kind(),
            note: self.free.as_ref().and_then(|free| free.note.clone()),
            work_seconds: json::seconds(&self.duration),
            productivity: json::percent(self.productivity),
            rest_day: self.rest_day,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(asked: i64, total: i64, balance: i64, over: bool) -> Option<String> {
        Norm {
            asked: Duration::minutes(asked),
            total: Duration::minutes(total),
            balance: Duration::minutes(balance),
            over,
        }
        .sentence()
    }

    #[test]
    fn a_norm_says_what_is_left_and_how_it_goes() {
        assert_eq!(said(2400, 1540, 65, false).unwrap(), "Norm 40h: 14h 20m to go, 1h 5m ahead so far");
        assert_eq!(said(2400, 1540, -20, false).unwrap(), "Norm 40h: 14h 20m to go, 20m behind so far");
        assert_eq!(said(2400, 1540, 0, false).unwrap(), "Norm 40h: 14h 20m to go");
        assert_eq!(said(2400, 2470, 65, false).unwrap(), "Norm 40h: 1h 10m over");
        assert_eq!(said(2400, 2400, 0, true).unwrap(), "Norm 40h: met");
        assert_eq!(said(2400, 2330, -70, true).unwrap(), "Norm 40h: 1h 10m short");
        assert_eq!(said(0, 300, 300, true), None, "a week of vacation asks for nothing");
    }
}
