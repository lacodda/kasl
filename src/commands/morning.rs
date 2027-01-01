//! `kasl morning`: where the last day was left, what is in progress, and what
//! came in since.
//!
//! It asks nothing and changes nothing. What needs doing - a day nobody
//! closed, a report that never went - is named with the command that does it.
//!
//! The counterpart in the evening is `kasl end`.

use crate::db::inbox::InboxItem;
use crate::libs::formatter::{format_span, terminal_cols, truncate_to_width};
use crate::libs::messages::Message;
use crate::libs::morning::{LastDay, Morning, News};
use crate::libs::output::{self, Format};
use crate::libs::week::Week;
use crate::libs::{anon, pick, report_courier, report_due};
use crate::{msg_info, msg_print, msg_warning};
use anyhow::Result;
use chrono::{Duration, Local, NaiveDate};
use clap::Args;
use unicode_width::UnicodeWidthStr;

/// How many lines a list may take before it is cut: a brief that scrolls is not one.
const LINES: usize = 10;

/// Arguments for the morning command.
#[derive(Debug, Args)]
pub struct MorningArgs {
    #[command(flatten)]
    format: Format,
}

/// Prints the morning.
pub async fn cmd(args: MorningArgs) -> Result<()> {
    let morning = Morning::read(Local::now().naive_local()).await?;
    if args.format.json {
        return output::print_json(&morning.to_json());
    }

    msg_print!(morning.date.format("%A, %B %-d").to_string(), true);
    if let Some(words) = &morning.today.words {
        msg_print!(format!("{words}."));
    }
    match &morning.last {
        Some(last) => say_last_day(last, morning.date),
        None => msg_info!(Message::MorningNoDayYet),
    }
    // Reports on their way to SiServer, the last day's and any before it.
    for line in report_courier::lines(morning.date)? {
        match line.warning {
            true => msg_warning!(line.message),
            false => msg_info!(line.message),
        }
    }
    if let Some(week) = week_line(&morning.week) {
        msg_print!(week);
    }

    if morning.open.is_empty() {
        msg_print!(format!("\n{}", Message::MorningNothingOpen));
    } else {
        msg_print!("\nIn progress:");
        let tasks = anon::tasks(&morning.open);
        for task in tasks.iter().take(LINES) {
            msg_print!(line(&pick::task_label(task)));
        }
        say_the_rest(tasks.len(), "kasl task find");
    }

    say_news(&morning.inbox, morning.last.as_ref(), morning.date);
    Ok(())
}

/// `Yesterday`, or the day by its name and date.
fn day_name(date: NaiveDate, today: NaiveDate) -> String {
    if Some(date) == today.pred_opt() {
        "Yesterday".to_string()
    } else {
        date.format("%A, %B %-d").to_string()
    }
}

/// How the last day worked went, and what it still needs.
fn say_last_day(last: &LastDay, today: NaiveDate) {
    let date = last.day.date;
    let start = last
        .day
        .workday
        .as_ref()
        .map(|workday| workday.start.format("%H:%M").to_string())
        .unwrap_or_default();
    msg_print!(format!(
        "{}: {start} - {}, {}.",
        day_name(date, today),
        last.end.format("%H:%M"),
        last.day.sentence().unwrap_or_default()
    ));
    if let Some(note) = &last.day.note {
        msg_print!(format!("Note: {}", anon::note(note)));
    }
    if !last.closed {
        let named = if Some(date) == today.pred_opt() {
            "yesterday".to_string()
        } else {
            date.to_string()
        };
        msg_warning!(Message::MorningDayOpen {
            command: format!("kasl end --date {named}"),
            end: last.end.format("%H:%M").to_string(),
        });
    }
    if last.report_owed && last.report_waits.is_none() {
        msg_warning!(Message::ReportNotSentYet(report_due::command(date, today)));
    }
}

/// Where the week stands. On its first morning nothing is worked yet, and
/// what it asks for is all there is to say.
fn week_line(week: &Week) -> Option<String> {
    if week.worked < Duration::minutes(1) {
        return (week.norm.asked > Duration::zero()).then(|| format!("This week asks for {}.", format_span(&week.norm.asked)));
    }
    let norm = week.norm.sentence().map(|norm| format!(" {norm}.")).unwrap_or_default();
    Some(format!("This week: {} worked.{norm}", format_span(&week.worked)))
}

/// What the inbox did since the last day worked ended.
fn say_news(news: &News, last: Option<&LastDay>, today: NaiveDate) {
    let since = match last {
        Some(last) if Some(last.end.date()) == today.pred_opt() => format!("yesterday, {}", last.end.format("%H:%M")),
        _ => news.since.format("%A, %B %-d, %H:%M").to_string(),
    };
    if news.count() == 0 {
        if news.total > 0 {
            msg_print!(format!("\n{}", Message::MorningNoNews { since, total: news.total }));
        }
        return;
    }
    msg_print!(format!("\nThe inbox since {since}:"));
    let told: Vec<(String, &InboxItem)> = news.told().take(LINES).collect();
    let widest = |width: &dyn Fn(&(String, &InboxItem)) -> usize| told.iter().map(width).max().unwrap_or(0);
    let marks = widest(&|(mark, _)| mark.width());
    let keys = widest(&|(_, item)| anon::issue(item).issue_key.width());
    for (mark, item) in &told {
        let item = anon::issue(item);
        msg_print!(line(&format!("{mark:marks$}  {:keys$}  {}", item.issue_key, item.summary)));
    }
    say_the_rest(news.count(), "kasl inbox");
}

/// One line of a list, cut to the terminal for a person and whole for a log.
fn line(text: &str) -> String {
    let text = format!("  {text}");
    if output::style().plain {
        text
    } else {
        truncate_to_width(&text, terminal_cols())
    }
}

fn say_the_rest(total: usize, command: &str) {
    if total > LINES {
        msg_print!(format!("  and {} more: `{command}`", total - LINES));
    }
}
