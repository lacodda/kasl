//! Pause viewing and manual pause recording.
//!
//! Shows the absences detected by the activity monitor and lets the user record
//! the ones it could not see - the machine off, the watcher not running - by
//! stating when they happened.
//!
//! ## Usage
//!
//! ```bash
//! # Show today's pauses
//! kasl pauses list
//!
//! # Show pauses for a specific date
//! kasl pauses list --date 2025-01-15
//!
//! # Record a 45-minute absence starting at 13:00
//! kasl pauses add --start 13:00 --minutes 45
//!
//! # Record a short absence that must survive the duration filter
//! kasl pauses add --start 16:20 --minutes 10 --keep
//!
//! # Record a meeting the watcher took for a break
//! kasl pauses add --start 10:00 --minutes 60 --reason meeting
//!
//! # Another program says what the last 40 minutes were
//! kasl pauses add --minutes 40 --reason learning --work --from tutor
//!
//! # Remove a pause by id
//! kasl pauses remove 42
//! ```

use crate::db::day_bounds::DayBounds;
use crate::db::pauses::{Pauses, Shown};
use crate::db::workdays::Workdays;
use crate::libs::by_hand::{aside, worded};
use crate::libs::config::Config;
use crate::libs::formatter::parse_date;
use crate::libs::json;
use crate::libs::messages::Message;
use crate::libs::output::{self, Format};
use crate::libs::pick;
use crate::libs::view::View;
use crate::libs::{day_courier, day_delivery, pause::Pause};
use crate::{msg_error_anyhow, msg_info, msg_print, msg_success};
use anyhow::{Result, bail};
use chrono::{Duration, Local, NaiveDate, NaiveTime, TimeDelta, Timelike};
use clap::{Args, Subcommand};
use dialoguer::{Confirm, theme::ColorfulTheme};
use std::io::IsTerminal;

/// What the outbox says a day changed by an added pause waits for.
const QUEUED_BECAUSE: &str = "a pause was added after the day was over";

/// Command-line arguments for the pauses command.
#[derive(Debug, Args)]
pub struct PausesArgs {
    #[command(subcommand)]
    command: Option<PausesCommand>,

    // Kept at the top level so that the bare `kasl pauses --date X` form keeps
    // working as a shorthand for `kasl pauses list --date X`.
    /// Date to fetch pauses for (YYYY-MM-DD or 'today')
    #[arg(long, short, default_value = "today")]
    date: String,

    /// Minimum pause duration filter in minutes
    #[arg(long, short, help = "Minimum pause duration in minutes")]
    min_duration: Option<u64>,

    #[command(flatten)]
    format: Format,
}

impl PausesArgs {
    /// Whether this run only prints records - what `--anon` can be trusted on.
    pub fn only_shows(&self) -> bool {
        matches!(self.command, None | Some(PausesCommand::List(_)))
    }
}

/// Subcommands for viewing and editing pause records.
#[derive(Debug, Subcommand)]
enum PausesCommand {
    /// Record an absence the activity monitor did not detect
    #[command(about = "Record a pause that the monitor missed")]
    Add(AddArgs),

    /// List pauses for a date
    #[command(about = "List pauses for a given date")]
    List(ListArgs),

    /// Remove a pause by id
    #[command(about = "Remove a pause record")]
    Remove(RemoveArgs),
}

/// Arguments for recording a manual pause.
#[derive(Debug, Args)]
pub(crate) struct AddArgs {
    /// When the absence began (HH:MM, on the given date)
    ///
    /// Left out, the absence ended just now.
    #[arg(long, short, value_name = "HH:MM", help = "Start time of the absence; left out, it ended just now")]
    pub(crate) start: Option<String>,

    /// How long the absence lasted, in minutes
    #[arg(long, short, value_name = "N", help = "Duration in minutes", value_parser = clap::value_parser!(u32).range(1..=24 * 60))]
    pub(crate) minutes: u32,

    /// Date the absence belongs to
    #[arg(long, short, default_value = "today", help = "Date of the absence (YYYY-MM-DD or 'today')")]
    pub(crate) date: String,

    /// Keep this pause regardless of the duration threshold
    ///
    /// Protected pauses are never dropped by the minimum-duration filter and are
    /// never merged into an adjacent pause, so a deliberately short entry stays
    /// exactly as recorded. Minutes the watcher counted as a pause of its own
    /// become part of this one.
    #[arg(long, help = "Exempt this pause from filtering and merging")]
    pub(crate) keep: bool,

    /// Why, in a word or a few: `lunch`, `dentist`, `meeting`
    #[arg(long, short, help = "Why, in a word or a few")]
    pub(crate) reason: Option<String>,

    /// Count the absence as work, whatever the reason
    ///
    /// A reason in `monitor.work_reasons` counts as work without this. Time
    /// that counts as work is kept as `--keep` keeps it.
    #[arg(long, help = "Count the absence as work, whatever the reason")]
    pub(crate) work: bool,

    /// The program recording this, when it is not you
    ///
    /// Kept as `--keep` keeps it. The same absence said twice by the same
    /// program is recorded once.
    #[arg(long, value_name = "PRODUCT", help = "The program recording this; the same entry twice is recorded once")]
    pub(crate) from: Option<String>,
}

/// Arguments for listing pauses.
#[derive(Debug, Args)]
struct ListArgs {
    /// Date to fetch pauses for
    #[arg(long, short, default_value = "today", help = "Date to fetch pauses for (YYYY-MM-DD or 'today')")]
    date: String,

    /// Minimum pause duration filter in minutes
    #[arg(long, short, help = "Minimum pause duration in minutes")]
    min_duration: Option<u64>,

    #[command(flatten)]
    format: Format,
}

/// Arguments for removing a pause.
#[derive(Debug, Args)]
struct RemoveArgs {
    /// Identifier of the pause to remove
    #[arg(value_name = "ID", help = "Id of the pause to remove; omit to pick from the day")]
    id: Option<i32>,

    /// Date to pick a pause from, when no id was given
    #[arg(long, short, default_value = "today", help = "Date to pick from (YYYY-MM-DD or 'today')")]
    date: String,

    /// Remove without asking for confirmation
    #[arg(long, short = 'y', help = "Do not ask for confirmation")]
    yes: bool,
}

/// Executes the pauses command.
pub async fn cmd(args: PausesArgs) -> Result<()> {
    // The top-level flags are the bare form's; given before `add` or
    // `remove`, `--json` would be dropped on the floor, and a script asking
    // for JSON must not be answered in prose.
    if args.format.json && matches!(args.command, Some(PausesCommand::Add(_) | PausesCommand::Remove(_))) {
        bail!("--json applies to listing pauses: `kasl pauses list --json`");
    }
    match args.command {
        Some(PausesCommand::Add(add_args)) => add(&add_args),
        Some(PausesCommand::Remove(remove_args)) => remove(remove_args),
        Some(PausesCommand::List(list_args)) => list(&list_args.date, list_args.min_duration, list_args.format.json || args.format.json),
        // Bare `kasl pauses` keeps showing the day, as it always has.
        None => list(&args.date, args.min_duration, args.format.json),
    }
}

/// A day's pauses as `kasl pauses list` shows them, read once for the table
/// and for `--json` - and for the MCP `pauses` tool.
pub struct DayPauses {
    pub date: NaiveDate,
    /// The shortest pause listed; shorter ones are left out unless kept.
    pub min_minutes: u64,
    pub pauses: Vec<Pause>,
    /// What the pauses take off the day: time away that was work is not in it.
    pub total: Duration,
}

impl DayPauses {
    /// Reads the pauses of `date` at least `min_minutes` long - the configured
    /// minimum when not given. With a workday on record, only the pauses
    /// inside it.
    pub fn read(date: NaiveDate, min_minutes: Option<u64>) -> Result<DayPauses> {
        let min_minutes = match min_minutes {
            Some(minutes) => minutes,
            None => Config::read()?.monitor.unwrap_or_default().min_pause_duration,
        };

        let pauses_db = Pauses::new()?.set_min_duration(min_minutes);
        let pauses = match Workdays::new()?.fetch(date)? {
            Some(workday) => pauses_db.get_workday_pauses(&workday)?,
            None => pauses_db.get_daily_pauses(date)?,
        };
        let total = pauses.iter().filter(|p| !p.work).filter_map(|p| p.duration).sum();

        Ok(DayPauses {
            date,
            min_minutes,
            pauses,
            total,
        })
    }

    /// The day's pauses as `--json` prints them.
    pub fn to_json(&self) -> json::Pauses {
        json::Pauses {
            date: self.date,
            min_minutes: self.min_minutes,
            pauses: self.pauses.iter().map(json::Pause::from).collect(),
            total_seconds: json::seconds(&self.total),
        }
    }
}

/// Displays pauses for the given date.
fn list(date_str: &str, min_duration_override: Option<u64>, json: bool) -> Result<()> {
    let day = DayPauses::read(parse_date(date_str)?, min_duration_override)?;
    if json {
        return output::print_json(&day.to_json());
    }

    // Display formatted results with date header
    msg_print!(Message::PausesTitle(day.date.format("%B %-d, %Y").to_string()), true);
    View::pauses(&day.pauses, day.total)?;

    Ok(())
}

/// What recording an absence came to.
pub(crate) enum Recorded {
    /// It is on record, and these days are to go to the team server again.
    New { pause: Pause, queued: Vec<NaiveDate> },
    /// The same program had recorded it already.
    Known(Pause),
}

impl Recorded {
    /// It in a line.
    pub(crate) fn line(&self) -> Message {
        let (Recorded::New { pause, .. } | Recorded::Known(pause)) = self;
        let (start_time, end_time) = times(pause);
        match self {
            Recorded::Known(_) => Message::ManualPauseKnown { start_time, end_time },
            Recorded::New { .. } => Message::ManualPauseCreated {
                start_time,
                end_time,
                duration_minutes: pause.duration.map_or(0, |length| length.num_minutes().unsigned_abs()),
                because: aside(pause),
            },
        }
    }
}

/// Records an absence, and says what came of it.
fn add(args: &AddArgs) -> Result<()> {
    let recorded = record(args)?;
    match &recorded {
        Recorded::Known(_) => msg_info!(recorded.line()),
        Recorded::New { queued, .. } => {
            msg_success!(recorded.line());
            for date in queued {
                msg_info!(day_courier::queued(&[*date], date.to_string())?);
            }
        }
    }
    Ok(())
}

/// Records a manual pause with the exact bounds the user stated.
///
/// No placement is inferred: the user says when the absence began and how long
/// it lasted. An entry that contradicts one already recorded is refused, so the
/// day never holds two accounts of the same minutes - a kept one stands over
/// what the watcher saw, and only another person's word contradicts it.
pub(crate) fn record(args: &AddArgs) -> Result<Recorded> {
    let duration = TimeDelta::minutes(i64::from(args.minutes));
    let now = Local::now().naive_local();
    let date = parse_date(&args.date)?;
    let bounds = DayBounds::read()?;
    let today = bounds.of(now);
    let start = match &args.start {
        Some(text) => {
            let time = NaiveTime::parse_from_str(text, "%H:%M").map_err(|_| anyhow::anyhow!("invalid start time '{}' - expected HH:MM", text))?;
            bounds.at(date, time)
        }
        None if date == today => now.with_nanosecond(0).unwrap_or(now) - duration,
        None => bail!("--start says when on {date} the absence began"),
    };

    let reason = args.reason.as_deref().and_then(worded);
    let source = args.from.as_deref().and_then(worded);
    let work = args.work || Config::read()?.monitor.unwrap_or_default().counts_as_work(reason.as_deref());
    let stated = Pause {
        protected: args.keep || work || source.is_some(),
        reason,
        work,
        source,
        ..Pause::detected(0, start, Some(start + duration), Some(duration))
    };

    let pauses = Pauses::new()?;
    if let Some(existing) = pauses.find_overlapping(start, start + duration, stated.protected)? {
        // A program that asks again - a retry, a second sync - has its answer.
        if stated.source.is_some() && (existing.start, existing.end, &existing.source) == (stated.start, stated.end, &stated.source) {
            return Ok(Recorded::Known(stated));
        }
        let kept = existing.protected;
        let (start_time, end_time) = times(&existing);
        return Err(if kept {
            msg_error_anyhow!(Message::ManualPauseOverlaps { start_time, end_time })
        } else {
            msg_error_anyhow!(Message::ManualPauseOverlapsDetected { start_time, end_time })
        });
    }

    pauses.insert_stated(&stated)?;
    // A day that went up without this pause is put right by sending it again.
    let date = bounds.of(start);
    let queued = if date == today {
        Vec::new()
    } else {
        day_delivery::queue_changed_days(&[date], QUEUED_BECAUSE)?
    };
    Ok(Recorded::New { pause: stated, queued })
}

/// When a pause began and ended, by the clock.
fn times(pause: &Pause) -> (String, String) {
    let clock = |moment: chrono::NaiveDateTime| moment.format("%H:%M").to_string();
    (clock(pause.start), pause.end.map(clock).unwrap_or_else(|| "…".to_string()))
}

/// Removes a pause record after confirmation.
fn remove(args: RemoveArgs) -> Result<()> {
    let pauses = Pauses::new()?;

    // With no id there is nothing to confirm yet: the picker shows the day and
    // the choice made there is the confirmation.
    let id = match args.id {
        Some(id) => id,
        None => {
            let date = parse_date(&args.date)?;
            let listed = pauses.get_daily_pauses(date)?;
            let id = pick::pause(&listed, "Remove which pause?")?;
            let Some(picked) = pauses.shown(id)? else {
                return Err(msg_error_anyhow!(Message::ManualPauseNotFound(id)));
            };
            return remove_shown(&pauses, &picked);
        }
    };
    let Some(shown) = pauses.shown(id)? else {
        return Err(msg_error_anyhow!(Message::ManualPauseNotFound(id)));
    };

    if !args.yes {
        // Never block on a prompt when there is no one to answer it.
        if !std::io::stdin().is_terminal() {
            bail!("refusing to remove pause {} without --yes outside an interactive terminal", id);
        }

        let confirmed = Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt(format!("Remove pause {id}, {}?", when(&shown.pause)))
            .default(false)
            .interact()?;

        if !confirmed {
            return Ok(());
        }
    }

    remove_shown(&pauses, &shown)
}

/// Deletes a pause as the day shows it, every record it was read from.
fn remove_shown(pauses: &Pauses, shown: &Shown) -> Result<()> {
    pauses.delete_many(&shown.records)?;
    msg_success!(Message::ManualPauseRemoved(when(&shown.pause)));
    Ok(())
}

/// `13:00 - 13:45: lunch, November 12`: a pause as a person would name it.
fn when(pause: &Pause) -> String {
    let end = pause.end.map_or_else(|| "…".to_string(), |end| end.format("%H:%M").to_string());
    format!("{} - {end}{}, {}", pause.start.format("%H:%M"), aside(pause), pause.start.format("%B %-d"))
}
