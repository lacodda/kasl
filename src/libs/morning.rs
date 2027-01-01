//! What a morning asks of the record: how the last day worked was left, what
//! is in progress, and what the inbox did in between.
//!
//! "In between" is measured from the end of the last day worked, not by the
//! clock: on a Monday it covers the weekend, and after a vacation all of it.
//!
//! Read from this machine alone. The inbox is as fresh as the watcher's last
//! poll; only finding out whether a report has anywhere to go starts the
//! plugins, and only when no channel has taken the day.

use crate::db::day_bounds::{self, DayBounds};
use crate::db::inbox::{Inbox, InboxItem, Include, LeftReason};
use crate::db::pauses::Pauses;
use crate::db::report_outbox::{Report, ReportOutbox, Waiting};
use crate::db::tasks::Tasks;
use crate::db::workdays::Workdays;
use crate::libs::calendar::{Calendar, Exception};
use crate::libs::config::Config;
use crate::libs::json;
use crate::libs::report::{DayReport, workday_end_time};
use crate::libs::report_due;
use crate::libs::task::{Task, TaskFilter};
use crate::libs::week::Week;
use anyhow::Result;
use chrono::{Duration, NaiveDate, NaiveDateTime};

/// How far back the inbox is read for whoever has no day on record yet.
const NEWS_WITHOUT_A_DAY: i64 = 7;

/// The morning of one day.
pub struct Morning {
    pub date: NaiveDate,
    /// What makes today unlike any other working day.
    pub today: Today,
    /// The last day worked before today.
    pub last: Option<LastDay>,
    /// The tasks not finished, the latest touched first.
    pub open: Vec<Task>,
    pub inbox: News,
    pub week: Week,
}

/// What the calendar says of today.
pub struct Today {
    /// `work`, `vacation`, `sick`, `day_off`, `holiday`, `short_day` or
    /// `working_weekend`.
    pub kind: &'static str,
    /// The same for a person, and why, when there is something to say.
    pub words: Option<String>,
    /// The hours asked of it.
    pub norm: Duration,
}

/// How the last day worked was left.
pub struct LastDay {
    pub day: DayReport,
    /// When it ended: the end on record, or the last activity seen.
    pub end: NaiveDateTime,
    /// Whether the end is on record.
    pub closed: bool,
    /// Whether its report should have gone somewhere, and has not.
    pub report_owed: bool,
    /// How its report waits for SiServer, when it was sent and did not arrive.
    pub report_waits: Option<Waiting>,
}

/// What the inbox did since a moment.
pub struct News {
    pub since: NaiveDateTime,
    /// How many issues it holds now.
    pub total: i64,
    /// Seen for the first time.
    pub new: Vec<InboxItem>,
    /// Snoozed, and due again.
    pub back: Vec<InboxItem>,
    /// Changed in the tracker: the status, the priority.
    pub changed: Vec<InboxItem>,
    /// Taken as tasks, and no longer there.
    pub left: Vec<InboxItem>,
}

impl Morning {
    pub async fn read(now: NaiveDateTime) -> Result<Morning> {
        let date = day_bounds::day_of(now)?;
        let config = Config::read()?;
        let last = LastDay::before(date, &config).await?;
        let since = last.as_ref().map_or_else(|| now - Duration::days(NEWS_WITHOUT_A_DAY), |last| last.end);

        let mut tasks = Tasks::new()?;
        let mut open = tasks.fetch(TaskFilter::Incomplete)?;
        open.extend(tasks.fetch(TaskFilter::LeftOpen(date))?);
        open.reverse();

        Ok(Morning {
            date,
            today: Today::of(date, &config)?,
            last,
            open,
            inbox: News::since(since)?,
            week: Week::read_local(date)?,
        })
    }

    /// The morning as `--json` prints it.
    pub fn to_json(&self) -> json::Morning {
        let issues = |items: &[InboxItem]| items.iter().map(json::Issue::now).collect();
        json::Morning {
            date: self.date,
            kind: self.today.kind,
            norm_seconds: json::seconds(&self.today.norm),
            last_day: self.last.as_ref().map(|last| json::LastDay {
                day: last.day.to_json(),
                ended_at: last.end,
                closed: last.closed,
                report_owed: last.report_owed,
                report_waits: last.report_waits.as_ref().map(|waiting| json::ReportWaits {
                    since: waiting.queued_at,
                    because: waiting.why.clone(),
                    needs_you: waiting.held,
                }),
            }),
            open_tasks: self.open.iter().map(json::Task::from).collect(),
            inbox: json::InboxNews {
                since: self.inbox.since,
                total: self.inbox.total,
                new: issues(&self.inbox.new),
                back: issues(&self.inbox.back),
                changed: issues(&self.inbox.changed),
                left: issues(&self.inbox.left),
            },
            week: self.week.to_json(),
        }
    }
}

impl Today {
    fn of(date: NaiveDate, config: &Config) -> Result<Today> {
        let calendar = Calendar::read(config, date, date)?;
        let full = config.productivity.clone().unwrap_or_default().workday_hours;
        let norm = calendar.norm(date, Duration::seconds((full * 3600.0) as i64));
        if let Some(free) = calendar.free(date) {
            let words = match (calendar.off(date), free.note) {
                (Some(_), Some(note)) => format!("You are off today: {}, {}", free.words, crate::libs::anon::note(&note)),
                (Some(_), None) => format!("You are off today: {}", free.words),
                (None, _) => format!("Today is a holiday: {}", free.words),
            };
            return Ok(Today {
                kind: free.kind,
                words: Some(words),
                norm,
            });
        }
        let (kind, words) = match calendar.unlike(date).map(|day| day.kind) {
            Some(kind @ Exception::ShortDay) => (
                kind.as_str(),
                Some(format!("Today is a short day: {}", crate::libs::formatter::format_span(&norm))),
            ),
            Some(kind @ Exception::WorkingWeekend) => (kind.as_str(), Some("Today is worked, though it is the weekend".to_string())),
            _ => ("work", None),
        };
        Ok(Today { kind, words, norm })
    }
}

impl LastDay {
    async fn before(today: NaiveDate, config: &Config) -> Result<Option<LastDay>> {
        let Some(workday) = Workdays::new()?.last_before(today)? else {
            return Ok(None);
        };
        let end = match workday.end {
            Some(end) => end,
            None => workday_end_time(&workday, &Pauses::new()?.get_workday_pauses(&workday)?, &DayBounds::read()?),
        };
        Ok(Some(LastDay {
            end,
            closed: workday.end.is_some(),
            report_waits: ReportOutbox::new()?.find(Report::Day(workday.date))?,
            report_owed: report_due::is_owed(workday.date, config.si.is_some())? && report_due::has_a_channel(config).await,
            day: DayReport::read(workday.date)?,
        }))
    }
}

impl News {
    fn since(since: NaiveDateTime) -> Result<News> {
        let inbox = Inbox::new()?;
        let mut news = News {
            since,
            total: inbox.counts()?.total,
            new: Vec::new(),
            back: Vec::new(),
            changed: Vec::new(),
            left: Vec::new(),
        };
        let items = inbox.list(Include {
            gone: true,
            ..Include::default()
        })?;
        for item in items {
            let after = |moment: Option<NaiveDateTime>| moment.is_some_and(|moment| moment > since);
            // One issue is one piece of news: the largest it has.
            let kind = if item.gone_at.is_some() {
                // What was never in hand and is gone again asks for nothing.
                if !after(item.gone_at) || item.taken_at.is_none() {
                    continue;
                }
                &mut news.left
            } else if after(Some(item.first_seen)) {
                &mut news.new
            } else if after(item.woke_at) {
                &mut news.back
            } else if after(item.changed_at) && item.last_change.is_some() {
                &mut news.changed
            } else {
                continue;
            };
            kind.push(item);
        }
        Ok(news)
    }

    /// How much of it there is.
    pub fn count(&self) -> usize {
        self.new.len() + self.back.len() + self.changed.len() + self.left.len()
    }

    /// Every issue with what happened to it, in the order they are worth reading.
    pub fn told(&self) -> impl Iterator<Item = (String, &InboxItem)> {
        let new = self.new.iter().map(|item| ("NEW".to_string(), item));
        let back = self.back.iter().map(|item| ("back".to_string(), item));
        let changed = self.changed.iter().map(|item| (item.last_change.clone().unwrap_or_default(), item));
        let left = self.left.iter().map(|item| {
            let how = match item.left_reason {
                Some(LeftReason::Resolved) => "resolved",
                Some(LeftReason::Moved) => "moved away",
                None => "gone",
            };
            (how.to_string(), item)
        });
        new.chain(back).chain(changed).chain(left)
    }
}
