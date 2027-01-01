//! Console display and table formatting system.
//!
//! Provides interface for rendering application data in well-formatted console tables.
//! Handles presentation layer for work reports, task lists, summaries, templates, and tags.
//!
//! ## Usage
//!
//! ```rust,no_run
//! # fn f() -> anyhow::Result<()> {
//! use kasl::libs::view::View;
//! use kasl::libs::task::Task;
//! use kasl::db::workdays::Workday;
//! use kasl::libs::report::WorkInterval;
//! use kasl::libs::summary::Summary;
//! use chrono::{Local, TimeDelta};
//!
//! let tasks: Vec<Task> = vec![];
//! let workday = Workday {
//!     id: 1,
//!     date: Local::now().date_naive(),
//!     start: Local::now().naive_local(),
//!     end: None,
//! };
//! let intervals: Vec<WorkInterval> = vec![];
//! let filtered_duration = TimeDelta::zero();
//! let productivity = 0.0_f64;
//! let today = Local::now().date_naive();
//!
//! View::tasks(&tasks)?;
//! View::report(&workday, &intervals, &filtered_duration, &productivity, &tasks)?;
//! View::sum(&Summary::recorded(today, today)?)?;
//! # Ok(())
//! # }
//! ```

use super::task::Task;
use crate::db::templates::TaskTemplate;
use crate::db::workdays::Workday;
use crate::libs::anon;
use crate::libs::calendar::Calendar;
use crate::libs::commits::Commit;
use crate::libs::copies::{Copy, Holds};
use crate::libs::effort::{self, DayWent, What};
use crate::libs::formatter::{format_duration, format_size, format_span, terminal_cols};
use crate::libs::messages::Message;
use crate::libs::output;
use crate::libs::pause::Pause;
use crate::libs::report;
use crate::libs::summary::{DailySummary, Summary};
use crate::libs::week::Week;
use crate::msg_print;
use anyhow::Result;
use chrono::{Duration, Local, NaiveDate, TimeDelta};
use prettytable::{Cell, Row, Table, row};
use std::collections::HashMap;
use unicode_width::UnicodeWidthStr;

/// Minutes as a cell has them, empty where nobody said.
fn time_cell(minutes: Option<u32>) -> String {
    minutes.map(effort::said).unwrap_or_default()
}

/// A utility struct for rendering application data to the console.
///
/// Serves as a namespace for various table rendering functions. All methods are static,
/// making it easy to call formatting functions without needing to instantiate the struct.
pub struct View {}

impl View {
    /// Displays a formatted table of tasks with comprehensive metadata.
    ///
    /// Renders a detailed table showing task information including identification numbers,
    /// names, completion status, comments, and associated tags.
    pub fn tasks(tasks: &[Task]) -> Result<()> {
        let tasks = anon::tasks(tasks);
        let tasks = &*tasks;
        let show_task_id = tasks.iter().any(|t| t.task_id.is_some_and(|id| id != 0));
        let show_comment = tasks.iter().any(|t| !t.comment.trim().is_empty());
        let show_tags = tasks.iter().any(|t| !t.tags.is_empty());
        let show_plan = tasks.iter().any(|t| t.estimate.is_some());
        let show_spent = tasks.iter().any(|t| t.spent.is_some());

        let idx_width = tasks.len().to_string().width().max("#".width());
        let id_width = tasks.iter().map(|t| t.id.unwrap_or(0).to_string().width()).max().unwrap_or(1).max("ID".width());
        let task_id_width = if show_task_id {
            tasks
                .iter()
                .map(|t| t.task_id.unwrap_or(0).to_string().width())
                .max()
                .unwrap_or(1)
                .max("TASK ID".width())
        } else {
            0
        };
        let done_width = "DONE".width().max("100%".width());

        // prettytable cell format: `| content |` → 3 chars overhead per column + 1 outer border
        let mut num_cols = 4; // #, ID, NAME, DONE
        if show_task_id {
            num_cols += 1;
        }
        if show_comment {
            num_cols += 1;
        }
        if show_tags {
            num_cols += 1;
        }

        let mut fixed_content = idx_width + id_width + done_width;
        // How long it should take and took: as wide as the longest said.
        for (shown, title, of) in [
            (show_plan, "PLAN", (|t| t.estimate) as fn(&Task) -> Option<u32>),
            (show_spent, "SPENT", |t| t.spent),
        ] {
            if shown {
                num_cols += 1;
                fixed_content += tasks.iter().map(|t| time_cell(of(t)).width()).max().unwrap_or(0).max(title.width());
            }
        }
        if show_task_id {
            fixed_content += task_id_width;
        }

        let frame_overhead = 3 * num_cols + 1;
        let mut flexible = terminal_cols().saturating_sub(frame_overhead + fixed_content);

        // Reserve a modest slice for optional text columns; NAME gets the rest.
        let tags_width = if show_tags {
            let width = (flexible / 5).clamp(8, 20);
            flexible = flexible.saturating_sub(width);
            width
        } else {
            0
        };
        let comment_width = if show_comment {
            let width = (flexible / 3).clamp(12, 40);
            flexible = flexible.saturating_sub(width);
            width
        } else {
            0
        };
        let name_width = flexible.max(12);

        let mut table = Table::new();

        let mut titles = vec![Cell::new("#"), Cell::new("ID")];
        if show_task_id {
            titles.push(Cell::new("TASK ID"));
        }
        titles.push(Cell::new("NAME"));
        if show_comment {
            titles.push(Cell::new("COMMENT"));
        }
        titles.push(Cell::new("DONE"));
        if show_plan {
            titles.push(Cell::new("PLAN"));
        }
        if show_spent {
            titles.push(Cell::new("SPENT"));
        }
        if show_tags {
            titles.push(Cell::new("TAGS"));
        }
        let titles = Row::new(titles);

        for (index, task) in tasks.iter().enumerate() {
            let mut cells = vec![Cell::new(&(index + 1).to_string()), Cell::new(&task.id.unwrap_or(0).to_string())];
            if show_task_id {
                cells.push(Cell::new(&task.task_id.unwrap_or(0).to_string()));
            }
            cells.push(Cell::new(&output::fit(&task.name, name_width)));
            if show_comment {
                cells.push(Cell::new(&output::fit(task.comment.trim(), comment_width)));
            }
            cells.push(Cell::new(&format!("{}%", task.completeness.unwrap_or(100))));
            if show_plan {
                cells.push(Cell::new(&time_cell(task.estimate)));
            }
            if show_spent {
                cells.push(Cell::new(&time_cell(task.spent)));
            }
            if show_tags {
                let tags_str = task.tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ");
                cells.push(Cell::new(&output::fit(&tags_str, tags_width)));
            }
            table.add_row(Row::new(cells));
        }

        output::print_table(titles, table);
        Ok(())
    }

    /// Displays a formatted daily work report using pre-calculated intervals.
    pub fn report(workday: &Workday, intervals: &[report::WorkInterval], filtered_duration: &TimeDelta, productivity: &f64, tasks: &[Task]) -> Result<()> {
        // Display formatted report header with readable date
        msg_print!(Message::ReportHeader(workday.date.format("%B %-d, %Y").to_string()), true);

        // Create and populate the work intervals table
        let mut table = Table::new();
        let titles = row!["ID", "START", "END", "DURATION"];

        // Add each work interval as a table row with formatted times
        for (index, interval) in intervals.iter().enumerate() {
            table.add_row(row![
                index + 1,                           // Sequential numbering for easy reference
                interval.start.format("%H:%M"),      // Start time in HH:MM format
                interval.end.format("%H:%M"),        // End time in HH:MM format
                format_duration(&interval.duration)  // Human-readable duration
            ]);
        }

        // Add summary rows with total time and productivity metrics
        table.add_empty_row(); // Visual separator before summary
        table.add_row(row!["TOTAL", "", "", format_duration(filtered_duration)]);
        table.add_row(row!["PRODUCTIVITY", "", "", format!("{:.1}%", productivity)]);

        // Render the intervals table to console
        output::print_table(titles, table);

        // Display associated tasks if any were completed during the day
        if !tasks.is_empty() {
            msg_print!(Message::TasksHeader, true);
            Self::tasks(tasks)?;
        }

        Ok(())
    }

    /// Says what the day's work went on, under its table: the time, the thing,
    /// and how a task stands against its plan.
    pub fn day_went(went: &DayWent, tasks: &[Task], worked: &TimeDelta) {
        let mut lines: Vec<(String, String, Option<String>)> = went
            .parts
            .iter()
            .map(|part| {
                let (what, standing) = match &part.what {
                    What::Task { at, estimate, so_far } => (anon::task(&tasks[*at]).name.clone(), effort::standing(*estimate, *so_far, part.took)),
                    What::Away(Some(reason)) => (anon::reason(reason).into_owned(), None),
                    What::Away(None) => ("away, counted as work".to_string(), None),
                };
                (format_span(&part.took), what, standing)
            })
            .collect();
        if went.unsaid.num_minutes() > 0 {
            lines.push((format_span(&went.unsaid), "not said".to_string(), None));
        }

        msg_print!(Message::WhereTheDayWent, true);
        let widest = lines.iter().map(|(took, ..)| took.width()).max().unwrap_or(0);
        for (took, what, standing) in lines {
            let standing = standing.map(|standing| format!(" - {standing}")).unwrap_or_default();
            let room = terminal_cols().saturating_sub(widest + 4 + standing.width()).max(20);
            msg_print!(format!("  {took:widest$}  {}{standing}", output::fit(&what, room)));
        }
        if went.over.num_minutes() > 0 {
            msg_print!(format!("  That is {} more than the {} worked.", format_span(&went.over), format_span(worked)));
        }
    }

    /// Displays the commits of a day, by repository.
    pub fn commits(commits: &[&Commit]) -> Result<()> {
        msg_print!(Message::CommitsHeader, true);
        let commits: Vec<_> = commits.iter().map(|commit| anon::commit(commit)).collect();
        let widest = commits.iter().map(|commit| commit.repository.width()).max().unwrap_or(0);
        let mut table = Table::new();
        for commit in &commits {
            // What the other two columns, their borders and padding leave.
            let room = terminal_cols().saturating_sub(widest.max("REPOSITORY".len()) + "00:00".len() + 10).max(20);
            table.add_row(row![commit.repository, commit.at.format("%H:%M"), output::fit(&commit.subject, room)]);
        }
        output::print_table(row!["REPOSITORY", "TIME", "COMMIT"], table);
        Ok(())
    }

    /// Displays the dates of a calendar that are not what their weekday says,
    /// and the days taken off, in one run of dates.
    ///
    /// A leave is one row, however long: ten of them in a row with the same
    /// word bury the holidays between.
    pub fn calendar(calendar: &Calendar) -> Result<()> {
        let mut rows: Vec<(NaiveDate, [String; 4])> = calendar
            .exceptions()
            .map(|day| {
                let note = day.note.clone().unwrap_or_default();
                (
                    day.date,
                    [day.date.to_string(), day.date.format("%a").to_string(), day.kind.words().to_string(), note],
                )
            })
            .collect();
        for leave in calendar.leaves() {
            let (first, last) = (leave.first.date, leave.last);
            let (dates, days, kind) = if leave.days == 1 {
                (first.to_string(), first.format("%a").to_string(), leave.first.leave.words().to_string())
            } else {
                (
                    format!("{first} - {last}"),
                    format!("{} - {}", first.format("%a"), last.format("%a")),
                    format!("{}, {} days", leave.first.leave.words(), leave.days),
                )
            };
            rows.push((first, [dates, days, kind, leave.first.note.clone().unwrap_or_default()]));
        }
        rows.sort_by_key(|(date, _)| *date);

        let mut table = Table::new();
        for (_, [dates, days, kind, note]) in rows {
            table.add_row(row![dates, days, kind, note]);
        }
        output::print_table(row!["DATE", "DAY", "KIND", "NOTE"], table);
        Ok(())
    }

    /// Displays the copies of the database, the newest first: what to call
    /// each, when it was taken and what it holds - and why, when it is not the
    /// day's.
    pub fn copies(copies: &[(Copy, Option<Holds>)]) -> Result<()> {
        let mut table = Table::new();
        for (copy, holds) in copies {
            let taken = copy.taken_at.with_timezone(&Local).format("%Y-%m-%d %H:%M");
            let (days, last, tasks) = match holds {
                Some(holds) => (
                    holds.days.to_string(),
                    holds.last_day.map(|day| day.to_string()).unwrap_or_default(),
                    holds.tasks.to_string(),
                ),
                None => Default::default(),
            };
            table.add_row(row![copy.stamp(), taken, r->days, last, r->tasks, r->format_size(copy.bytes), copy.why.words()]);
        }
        output::print_table(row!["COPY", "TAKEN", "DAYS", "LAST DAY", "TASKS", "SIZE", "NOTE"], table);
        Ok(())
    }

    /// Displays a month: a row per day, then the total, the average and the norm.
    ///
    /// A day off has no hours, and says what it was instead; one worked on all
    /// the same has both.
    pub fn sum(month: &Summary) -> Result<()> {
        let mut table = Table::new();
        let titles = row!["DATE", "HOURS", "PRODUCTIVITY"];
        for day in &month.days {
            let (hours, went) = Self::hours_and_how(day);
            table.add_row(row![day.date.format("%Y-%m-%d"), hours, went]);
        }
        table.add_empty_row();
        table.add_row(row!["TOTAL", format_duration(&month.total), ""]);
        table.add_row(row!["AVERAGE", format_duration(&month.average), ""]);
        if !month.norm.asked.is_zero() {
            table.add_row(row!["NORM", format_duration(&month.norm.asked), ""]);
        }
        output::print_table(titles, table);
        Ok(())
    }

    /// A day's hours, and how it went: its productivity, what it was instead
    /// of a day of work, or both.
    fn hours_and_how(day: &DailySummary) -> (String, String) {
        let hours = if day.recorded || day.rest_day {
            format_duration(&day.duration)
        } else {
            String::new()
        };
        let productivity = format!("{:.1}%", day.productivity);
        let went = match &day.free {
            _ if day.rest_day => "rest day".to_string(),
            Some(free) if day.recorded => format!("{productivity} ({})", free.words),
            Some(free) => free.words.clone(),
            None => productivity,
        };
        (hours, went)
    }

    /// Displays a week: a row per day, then the total and the average.
    ///
    /// A rest day has hours and nothing else: it was not worked.
    pub fn week(week: &Week) -> Result<()> {
        let mut table = Table::new();
        let titles = row!["DATE", "DAY", "HOURS", "PRODUCTIVITY", "LONGEST STRETCH", "TASKS"];
        for day in &week.days {
            let summary = &day.summary;
            let (hours, went) = Self::hours_and_how(summary);
            let (date, name) = (summary.date.format("%Y-%m-%d"), summary.date.format("%a"));
            if summary.recorded {
                let longest = day.longest.as_ref().map(format_duration).unwrap_or_default();
                table.add_row(row![date, name, hours, went, longest, day.tasks]);
            } else {
                table.add_row(row![date, name, hours, went, "", ""]);
            }
        }
        table.add_empty_row();
        table.add_row(row!["TOTAL", "", format_duration(&week.total), "", "", ""]);
        table.add_row(row!["AVERAGE", "", format_duration(&week.average), "", "", ""]);
        if !week.norm.asked.is_zero() {
            table.add_row(row!["NORM", "", format_duration(&week.norm.asked), "", "", ""]);
        }
        output::print_table(titles, table);
        Ok(())
    }

    /// Displays a table of pauses for a given day with total pause time.
    ///
    /// The id is the one `kasl pauses remove` takes. The reasons get a column
    /// on a day that has any, and time away that was work a sum of its own.
    pub fn pauses(pauses: &[Pause], total_pause_time: Duration) -> Result<()> {
        let mut table = Table::new();
        let because: Vec<String> = pauses.iter().map(|pause| anon::pause(pause).because()).collect();
        let explained = because.iter().any(|because| !because.is_empty());
        let titles = if explained {
            row!["ID", "START", "END", "DURATION", "REASON"]
        } else {
            row!["ID", "START", "END", "DURATION"]
        };

        for (pause, because) in pauses.iter().zip(because) {
            let mut row = row![
                pause.id,
                pause.start.format("%H:%M"),
                pause.end.map(|t| t.format("%H:%M").to_string()).unwrap_or_else(|| "-".to_string()),
                pause
                    .duration
                    .map(|duration: TimeDelta| format_duration(&duration))
                    .unwrap_or_else(|| "--:--".to_string())
            ];
            if explained {
                row.add_cell(Cell::new(&because));
            }
            table.add_row(row);
        }

        // Add total row
        if !pauses.is_empty() {
            let mut sums = vec![("TOTAL", total_pause_time)];
            if pauses.iter().any(|pause| pause.work) {
                sums.push(("AS WORK", pauses.iter().filter(|pause| pause.work).filter_map(|pause| pause.duration).sum()));
            }
            table.add_empty_row();
            for (name, time) in sums {
                let mut row = row![name, "", "", format_duration(&time)];
                if explained {
                    row.add_cell(Cell::new(""));
                }
                table.add_row(row);
            }
        }

        output::print_table(titles, table);
        Ok(())
    }

    /// The days an import would write, one row each: `kasl import --dry-run`.
    ///
    /// WORK is what `kasl report` will count on the day once it is written.
    pub fn import_days(plan: &crate::libs::import::plan::Plan, monitor: &crate::libs::config::MonitorConfig) -> Result<()> {
        // A task's row is at the beginning of an entry, and the day has it.
        let mut tasks_on: HashMap<NaiveDate, usize> = HashMap::new();
        for row in plan.tasks.iter().flat_map(|task| &task.rows) {
            if let Some(day) = plan.days.iter().rfind(|day| day.start <= row.at) {
                *tasks_on.entry(day.date).or_default() += 1;
            }
        }

        let mut table = Table::new();
        let titles = row!["DATE", "START", "END", "WORK", "PAUSES", "TASKS"];
        for day in &plan.days {
            // A day ending past midnight says so, as `kasl report` would read it.
            let end = if day.end.date() == day.date {
                day.end.format("%H:%M").to_string()
            } else {
                day.end.format("%H:%M (+1)").to_string()
            };
            table.add_row(row![
                day.date.format("%a %Y-%m-%d"),
                day.start.format("%H:%M"),
                end,
                format_duration(&day.work(monitor)),
                day.pauses.len(),
                tasks_on.get(&day.date).copied().unwrap_or_default()
            ]);
        }
        output::print_table(titles, table);
        Ok(())
    }

    /// Displays a formatted table of task templates for reusable task creation.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// # fn f() -> anyhow::Result<()> {
    /// use kasl::libs::view::View;
    /// use kasl::db::templates::TaskTemplate;
    ///
    /// let templates: Vec<TaskTemplate> = vec![/* template instances */];
    /// View::templates(&templates)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn templates(templates: &[TaskTemplate]) -> Result<()> {
        let templates = anon::templates(templates);
        // Initialize table with clean formatting for template data
        let mut table = Table::new();
        let titles = row!["TEMPLATE NAME", "TASK NAME", "COMMENT", "COMPLETENESS"];

        // Populate table with template information
        for template in templates.iter() {
            table.add_row(row![
                template.name,                         // Unique template identifier
                template.task_name,                    // Default task title
                template.comment,                      // Pre-configured description
                format!("{}%", template.completeness)  // Default completion with % symbol
            ]);
        }

        // Render the templates table to console
        output::print_table(titles, table);
        Ok(())
    }

    /// Displays a formatted table of tags for task categorization and organization.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// # fn f() -> anyhow::Result<()> {
    /// use kasl::libs::view::View;
    /// use kasl::db::tags::Tag;
    ///
    /// let tags: Vec<Tag> = vec![/* tag instances */];
    /// View::tags(&tags)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn tags(tags: &[crate::db::tags::Tag]) -> Result<()> {
        let tags = anon::tags(tags);
        // Initialize table with appropriate formatting for tag data
        let mut table = Table::new();
        let titles = row!["ID", "NAME", "COLOR"];

        // Populate table with tag information
        for tag in tags.iter() {
            table.add_row(row![
                tag.id.unwrap_or(0),                 // Database ID, showing 0 for new tags
                tag.name,                            // Human-readable tag name
                tag.color.as_deref().unwrap_or("-")  // Color value or dash if none
            ]);
        }

        // Render the tags table to console
        output::print_table(titles, table);
        Ok(())
    }

    /// Lists settings as `kasl config show` does: the key, what kasl uses,
    /// and whether it is written in the file or a default.
    ///
    /// A list of names reads as names; a list of objects - rules, fields -
    /// as a count, since `kasl config get KEY` prints it whole.
    pub fn config_settings(settings: &[crate::libs::config::keys::Setting]) -> Result<()> {
        use crate::libs::config::keys::Source;
        use serde_json::Value;

        let shown = |value: Option<&Value>| match value {
            None => "—".to_string(),
            Some(Value::String(text)) => text.clone(),
            Some(Value::Array(items)) if items.is_empty() => "none".to_string(),
            Some(Value::Array(items)) if items.iter().all(Value::is_string) => items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
            Some(Value::Array(items)) => format!("{} items", items.len()),
            Some(Value::Object(map)) if map.is_empty() => "none".to_string(),
            Some(value) => value.to_string(),
        };
        let key_width = settings.iter().map(|s| s.key.width()).max().unwrap_or(3).max("KEY".width());
        let value_width = terminal_cols().saturating_sub(key_width + "SOURCE".width() + 12).max(12);

        let mut table = Table::new();
        let titles = row!["KEY", "VALUE", "SOURCE"];
        for setting in settings {
            let source = match setting.source {
                Source::Set => "set",
                Source::Default => "default",
                Source::NotSet => "not set",
            };
            table.add_row(row![setting.key, output::fit(&shown(setting.value.as_ref()), value_width), source]);
        }
        output::print_table(titles, table);
        Ok(())
    }

    /// Displays active Jira inbox items (pinned, score, then priority).
    ///
    /// SUMMARY is truncated to fit the terminal width (same approach as [`View::tasks`]).
    /// The CHANGE column shows freshness badges: `NEW`, `gone`, or the latest
    /// visible change such as `status→In Progress`.
    pub fn inbox(items: &[crate::db::inbox::InboxItem]) -> Result<()> {
        let items = anon::issues(items);
        let items = &*items;
        let now = chrono::Local::now().naive_local();
        let badges: Vec<String> = items.iter().map(|i| i.badge(now).unwrap_or_default()).collect();
        let pin_width = "★".width().max(1);
        let change_width = badges.iter().map(|b| b.width()).max().unwrap_or(1).max("CHANGE".width()).min(24);
        let score_width = items
            .iter()
            .map(|i| i.sort_value.map(|v| format!("{}", v).width()).unwrap_or_else(|| "—".width()))
            .max()
            .unwrap_or(1)
            .max("SCORE".width());
        let priority_width = items
            .iter()
            .map(|i| i.priority.as_deref().unwrap_or("—").width())
            .max()
            .unwrap_or(1)
            .max("PRIORITY".width());
        let key_width = items.iter().map(|i| i.issue_key.width()).max().unwrap_or(1).max("KEY".width());
        let status_width = items
            .iter()
            .map(|i| {
                if i.status_name.is_empty() {
                    i.status_id.as_deref().unwrap_or("—").width()
                } else {
                    i.status_name.width()
                }
            })
            .max()
            .unwrap_or(1)
            .max("STATUS".width())
            .min(18);

        // "", CHANGE, SCORE, PRIORITY, KEY, STATUS, SUMMARY
        let num_cols = 7;
        let frame_overhead = 3 * num_cols + 1;
        let fixed = pin_width + change_width + score_width + priority_width + key_width + status_width;
        let summary_width = terminal_cols().saturating_sub(frame_overhead + fixed).max(12);

        let mut table = Table::new();
        let titles = row!["★", "CHANGE", "SCORE", "PRIORITY", "KEY", "STATUS", "SUMMARY"];

        for (item, badge) in items.iter().zip(&badges) {
            let pin = if item.pinned { "★" } else { "" };
            let score = item.sort_value.map(|v| format!("{}", v)).unwrap_or_else(|| "—".to_string());
            let status_raw = if item.status_name.is_empty() {
                item.status_id.as_deref().unwrap_or("—")
            } else {
                item.status_name.as_str()
            };
            table.add_row(row![
                pin,
                output::fit(badge, change_width),
                score,
                item.priority.as_deref().unwrap_or("—"),
                item.issue_key,
                output::fit(status_raw, status_width),
                output::fit(&item.summary, summary_width),
            ]);
        }

        output::print_table(titles, table);
        Ok(())
    }

    /// One issue in full: the fields a table row has no room for.
    pub fn inbox_issue(item: &crate::db::inbox::InboxItem) -> Result<()> {
        let item = anon::issue(item);
        let now = chrono::Local::now().naive_local();
        let mut table = Table::new();
        let titles = row!["FIELD", "VALUE"];

        let mut add = |field: &str, value: String| {
            table.add_row(row![field, value]);
        };
        add("key", item.issue_key.clone());
        add("summary", item.summary.clone());
        add(
            "status",
            if item.status_name.is_empty() {
                item.status_id.clone().unwrap_or_else(|| "—".to_string())
            } else {
                item.status_name.clone()
            },
        );
        add("priority", item.priority.clone().unwrap_or_else(|| "—".to_string()));
        add("score", item.sort_value.map(|v| format!("{v}")).unwrap_or_else(|| "—".to_string()));
        add("type", item.issue_type.clone().unwrap_or_else(|| "—".to_string()));
        add("project", item.project.clone().unwrap_or_else(|| "—".to_string()));
        if let Some(rule) = &item.ruled_by {
            add(if item.dismissed { "dismissed by" } else { "pinned by" }, format!("rule '{rule}'"));
        }
        if let Some(badge) = item.badge(now) {
            add("badge", badge);
        }
        add("first seen", item.first_seen.format("%Y-%m-%d %H:%M").to_string());
        add("last seen", item.last_seen.format("%Y-%m-%d %H:%M").to_string());
        if let Some(at) = item.changed_at {
            add("changed", at.format("%Y-%m-%d %H:%M").to_string());
        }
        if let Some(at) = item.taken_at {
            add("taken", at.format("%Y-%m-%d %H:%M").to_string());
        }
        if let Some(at) = item.snoozed_until {
            add("snoozed until", at.format("%Y-%m-%d %H:%M").to_string());
        }
        if let Some(at) = item.gone_at {
            add("gone", at.format("%Y-%m-%d %H:%M").to_string());
            match (item.left_reason, item.resolution.as_deref()) {
                (Some(crate::db::inbox::LeftReason::Resolved), Some(resolution)) => add("left", format!("resolved in Jira ({resolution})")),
                (Some(crate::db::inbox::LeftReason::Resolved), None) => add("left", "resolved in Jira".to_string()),
                (Some(crate::db::inbox::LeftReason::Moved), _) => add("left", "unresolved - reassigned or out of reach".to_string()),
                (None, _) => {}
            }
        }
        add("url", item.url.clone());

        output::print_table(titles, table);
        Ok(())
    }

    /// The inbox rules, each with what it matches now.
    pub fn inbox_rules(rows: &[crate::libs::inbox_rules::RuleStanding]) -> Result<()> {
        let names: Vec<String> = rows.iter().map(|r| r.name.clone().unwrap_or_else(|| "—".to_string())).collect();
        let number_width = rows.iter().map(|r| r.number.to_string().width()).max().unwrap_or(1).max("#".width());
        let name_width = names.iter().map(|n| n.width()).max().unwrap_or(1).max("NAME".width()).min(20);
        let when_width = rows.iter().map(|r| r.when.width()).max().unwrap_or(1).max("WHEN".width()).min(32);
        let then_width = rows.iter().map(|r| r.then.width()).max().unwrap_or(1).max("THEN".width()).min(24);

        // #, NAME, WHEN, THEN, NOW
        let frame_overhead = 3 * 5 + 1;
        let now_width = terminal_cols()
            .saturating_sub(frame_overhead + number_width + name_width + when_width + then_width)
            .max(20);

        let mut table = Table::new();
        let titles = row!["#", "NAME", "WHEN", "THEN", "NOW"];
        for (row, name) in rows.iter().zip(&names) {
            // Wrapped, not truncated: the conditions are what the rule is,
            // and a cut-off one reads as a different rule.
            table.add_row(row![
                row.number,
                output::fit(name, name_width),
                output::wrap(&row.when, when_width),
                output::wrap(&row.then, then_width),
                output::wrap(&row.now, now_width),
            ]);
        }
        output::print_table(titles, table);
        Ok(())
    }

    /// Where an issue's place in the list comes from.
    pub fn inbox_why(reasons: &[crate::libs::inbox_filter::Reason]) -> Result<()> {
        let what_width = reasons.iter().map(|r| r.what.width()).max().unwrap_or(1).max("WHAT".width());
        let value_width = reasons.iter().map(|r| r.value.width()).max().unwrap_or(1).max("VALUE".width()).min(24);

        // WHAT, VALUE, WHY
        let frame_overhead = 3 * 3 + 1;
        let why_width = terminal_cols().saturating_sub(frame_overhead + what_width + value_width).max(20);

        let mut table = Table::new();
        let titles = row!["WHAT", "VALUE", "WHY"];
        for reason in reasons {
            // Wrapped, not truncated: this column exists to be read, and a
            // cut-off explanation explains nothing.
            table.add_row(row![
                reason.what,
                output::fit(&reason.value, value_width),
                output::wrap(&reason.because, why_width),
            ]);
        }
        output::print_table(titles, table);
        Ok(())
    }
}
