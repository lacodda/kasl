//! Daily and monthly report generation and submission command.
//!
//! Handles the core reporting functionality of kasl including generation of detailed
//! daily work reports, automatic filtering of short work intervals, integration with
//! external APIs, and comprehensive productivity analysis using the centralized
//! Productivity module.

use crate::{
    api::si::{Posted, Si, SiConfig, daily_report_fields},
    db::{
        report_deliveries::{SI, plugin_channel},
        report_outbox::{Report, ReportOutbox},
        tasks::Tasks,
        workdays::Workdays,
    },
    libs::{
        anon,
        config::Config,
        daemon, day_courier,
        day_end::{self, Closed},
        formatter::{format_duration, parse_date},
        json,
        messages::Message,
        output::{self, Format},
        plugin::{Plugin, events, manifest::Event},
        report::{self, DayReport, DayWork},
        report_courier::{self, Outcome},
        report_due,
        task::TaskFilter,
        view::View,
    },
    msg_error, msg_error_anyhow, msg_info, msg_print, msg_success, msg_warning,
};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, Local, NaiveDate};
use clap::Args;
use tracing::warn;

/// Command-line arguments for the report command.
///
/// The report command supports multiple operational modes for different
/// reporting scenarios and organizational requirements.
#[derive(Debug, Args)]
pub struct ReportArgs {
    /// Submit the generated daily report to configured API
    ///
    /// When specified, the report will be automatically submitted to the
    /// configured reporting service (typically SiServer) after generation.
    /// This enables integration with organizational time tracking systems.
    #[arg(long, help = "Submit daily report")]
    send: bool,

    /// Generate report for the previous day instead of today
    ///
    /// Useful for:
    /// - Submitting yesterday's report in the morning
    /// - Reviewing completed work sessions
    /// - Batch processing of historical reports
    #[arg(long, short, help = "Generate report for the last day")]
    last: bool,

    /// The day to report on instead of today
    ///
    /// Any recorded day, or one brought in by `kasl import`. With `--send`
    /// it sends that day; with `--month`, the month it falls in.
    #[arg(long, short, conflicts_with = "last", help = "The day to report on instead of today (YYYY-MM-DD or 'today')")]
    date: Option<String>,

    /// Submit monthly summary report to configured API
    ///
    /// Generates and submits an aggregate monthly report containing
    /// summary statistics and total work hours. Typically used for
    /// organizational reporting requirements at month-end.
    #[arg(long, help = "Submit monthly report", conflicts_with = "json")]
    month: bool,

    /// Print the payload before it is sent, and send nothing
    ///
    /// The same transparency `kasl server manifest` gives for the team
    /// server, for the corporate channel: what leaves this machine, in full,
    /// before it does. Requires `--send`, because what it describes is the
    /// sending.
    ///
    /// Conflicts with `--month` rather than growing a monthly preview: the
    /// monthly report sends a date and nothing else, so there is no payload
    /// to inspect, and accepting the flag there would answer a question about
    /// the daily payload with silence.
    #[arg(
        long,
        requires = "send",
        conflicts_with = "month",
        help = "Show the payload that --send would post, and post nothing"
    )]
    show: bool,

    /// Take back a report that waits to go to SiServer
    ///
    /// One that `--send` could not deliver goes by itself once SiServer can be
    /// reached. This keeps it here instead, until it is sent again. With
    /// `--month`, the month's.
    #[arg(
        long,
        conflicts_with_all = ["send", "show", "json"],
        help = "Take back a report that waits to go to SiServer"
    )]
    withdraw: bool,

    /// The day as JSON - or, with `--send --show`, the payload as JSON
    #[command(flatten)]
    format: Format,
}

impl ReportArgs {
    /// Whether this run only prints the day - nothing is sent, nothing is closed.
    pub(crate) fn only_shows(&self) -> bool {
        !self.send && !self.month && !self.withdraw
    }
}

/// Main entry point for the report command.
///
/// Acts as a dispatcher based on the provided arguments, determining the target
/// date and delegating to the appropriate handler for daily, monthly, display,
/// or send actions.
///
/// # Returns
///
/// Returns `Ok(())` on successful report generation or processing,
/// or an error if data retrieval or submission fails.
///
/// ```bash
/// # Display today's report
/// kasl report
///
/// # Submit today's report to API
/// kasl report --send
///
/// # Generate yesterday's report
/// kasl report --last
///
/// # Any other day
/// kasl report --date 2026-11-03
///
/// # Submit monthly summary
/// kasl report --month
///
/// ```
pub async fn cmd(args: ReportArgs) -> Result<()> {
    let date = determine_report_date(args.last, args.date.as_deref())?;
    let json = args.format.json;

    if args.show {
        show_daily_payload(date, json).await
    } else if args.withdraw {
        let date = date.date_naive();
        withdraw(if args.month { Report::month_of(date) } else { Report::Day(date) })
    } else if args.month {
        send_monthly_report(date.date_naive()).await
    } else if args.send && json {
        // Sending prints what happened to the request, not data; the payload
        // it would post is what `--send --show --json` prints.
        bail!("--json prints the day, or with --send --show the payload; sending itself has no JSON form")
    } else if args.send {
        send_daily_report(date.date_naive()).await
    } else {
        display_daily_report(date, json)
    }
}

/// The day the flags name: today, yesterday with `--last`, or the one `--date` gives.
///
/// Only the date of the moment is ever read; a day given by `--date` is
/// taken at its noon, which every day has however its clock changes.
fn determine_report_date(is_last_day: bool, date: Option<&str>) -> Result<DateTime<Local>> {
    match date {
        Some(text) => {
            let day = parse_date(text).with_context(|| format!("--date is a day, YYYY-MM-DD as 2026-11-03; got '{text}'"))?;
            day.and_hms_opt(12, 0, 0)
                .and_then(|noon| noon.and_local_timezone(Local).earliest())
                .with_context(|| format!("{day} has no noon on this machine's clock"))
        }
        None if is_last_day => Ok(Local::now() - Duration::days(1)),
        None => Ok(Local::now()),
    }
}

/// Submits the summary of the month `date` falls in to SiServer.
async fn send_monthly_report(date: NaiveDate) -> Result<()> {
    send_month(&mut get_si_service()?, date).await
}

/// Fetches data and displays a formatted daily report in the terminal.
///
/// ## Productivity Calculation
///
/// Productivity is calculated as:
/// ```text
/// Productivity = (Net Work Time / Available Work Time) * 100%
/// Where Available Work Time = Gross Work Time - Manual Breaks - Long Pauses
/// ```
///
/// This provides insight into work efficiency while accounting for
/// legitimate breaks and focusing on actual productive activity.
fn display_daily_report(date: DateTime<Local>, json: bool) -> Result<()> {
    let day = DayReport::read(date.date_naive())?;
    if json {
        return output::print_json(&day.to_json());
    }

    let Some(workday) = &day.workday else {
        msg_print!(Message::WorkdayNotFoundForDate(date.format("%B %-d, %Y").to_string()), true);
        return Ok(());
    };

    View::report(workday, &day.intervals, &day.work, &day.productivity.unwrap_or_default(), &day.tasks)?;

    if let Some(note) = &day.note {
        msg_print!(format!("Note: {}", anon::note(note)));
    }

    // What the time away was, where somebody said. Two lines rather than two
    // more columns: the table is of work, and most days have nothing here.
    for (work, said) in [(false, "Away"), (true, "Counted as work")] {
        let reasons: Vec<String> = day.away.iter().filter(|away| away.work == work).map(away_part).collect();
        if !reasons.is_empty() {
            msg_print!(format!("{said}: {}", reasons.join(", ")));
        }
    }

    // A day another tracker measured says so: its pauses are the gaps
    // between that tracker's entries, not what a watcher saw.
    if let Some(source) = day.imported_from {
        msg_info!(format!("Imported from {}: the pauses are the gaps between its entries.", source.name()));
    }

    // Information about filtered short intervals
    if let Some(info) = &day.dropped {
        msg_info!(format!(
            "Filtered out {} short intervals (total: {})",
            info.count,
            format_duration(&info.total_duration)
        ));
    }

    // What is still waiting in the inbox - the day is not only what was done.
    if !day.inbox.is_empty() {
        msg_info!(Message::InboxSummary {
            total: day.inbox.total,
            fresh: day.inbox.fresh,
            taken: day.inbox.taken,
        });
    }

    // Sent, and not there yet.
    let today = Local::now().date_naive();
    if let Some(waiting) = ReportOutbox::new()?.find(Report::Day(day.date))? {
        msg_info!(report_courier::line(&waiting, today));
    }

    // Warn when productivity is below the configured threshold
    if let (true, Some(current), Some(threshold)) = (day.below_threshold, day.productivity, day.threshold) {
        msg_error!(Message::LowProductivityWarning { current, threshold });
    }

    Ok(())
}

/// `lunch 00:50`: one reason and the time it took.
fn away_part(away: &report::Away) -> String {
    let reason = away.reason.as_deref().map_or_else(|| "no reason given".into(), anon::reason);
    format!("{reason} {}", format_duration(&away.time))
}

/// Prints the payload `--send` would post, and posts nothing.
///
/// The point is being able to read what leaves this machine before it does.
/// That only means something if the preview is the real payload, so this
/// builds it through the same functions the send path uses - the same
/// interval filtering, the same task distribution, the same form fields from
/// [`daily_report_fields`] - and stops one step short of the request.
///
/// Three things the send path does are deliberately *not* done here.
///
/// The day is not finalized. `--send` writes an end timestamp before it
/// assembles anything, and a preview that quietly ended someone's working day
/// would be the opposite of a command you run to find out what would happen.
/// The day is read as it stands, open end and all.
///
/// The productivity threshold is not enforced. It decides whether a report
/// may be submitted, not what the submission contains, and refusing to show
/// the payload of a day that is below it would hide exactly the day someone
/// wants to look at.
///
/// Nothing is authenticated. No session is opened, no credential is read: the
/// address comes from the config, and a preview that logged in would reach
/// the network to tell you what it would do if it reached the network.
///
/// With `--json` a day that cannot be sent is an error rather than a message:
/// there is no payload to print, and an empty stdout with exit 0 would read
/// as one that sends nothing.
async fn show_daily_payload(date: DateTime<Local>, json: bool) -> Result<()> {
    let naive_date = date.date_naive();

    let workday = match Workdays::new()?.fetch(naive_date)? {
        Some(workday) => workday,
        None if json => return Err(msg_error_anyhow!(Message::WorkdayNotFoundForDate(date.format("%B %-d, %Y").to_string()))),
        None => {
            msg_print!(Message::WorkdayNotFoundForDate(date.format("%B %-d, %Y").to_string()), true);
            return Ok(());
        }
    };

    let tasks = Tasks::new()?.fetch(TaskFilter::Date(naive_date))?;
    if tasks.is_empty() {
        // The same stop `--send` makes, and for the same reason: there is no
        // report to describe. Reported rather than shown as an empty payload,
        // which would read as "this day sends nothing" when what it means is
        // "this day cannot be sent".
        if json {
            return Err(msg_error_anyhow!(Message::TasksNotFoundForDate(date.format("%B %-d, %Y").to_string())));
        }
        msg_error!(Message::TasksNotFoundForDate(date.format("%B %-d, %Y").to_string()));
        return Ok(());
    }

    // The intervals the report shows are the ones that would be sent.
    let day = DayWork::of(&workday, &Config::read()?.monitor.unwrap_or_default())?;
    let report_json = report_courier::payload(&tasks, &day.intervals);
    let events_json = serde_json::to_string(&report_json)?;

    // The plugins are the other half of where the day goes: each gets the day
    // as `kasl report --json` prints it, and is named here before it does.
    let plugins: Vec<String> = events::listeners(Event::ReportReady).into_iter().map(|plugin| plugin.name).collect();
    if !plugins.is_empty() && !json {
        msg_info!(Message::ReportGoesToPlugins(plugins.join(", ")));
    }

    // The destination is half the answer to "what leaves this machine", so it
    // is named from the configured client rather than described in prose.
    // Without SiServer the day may still go to plugins: then that is the
    // whole answer, and nothing is posted anywhere else.
    let Some(si) = Config::read()?.si.map(|config| Si::new(&config)) else {
        if plugins.is_empty() {
            return Err(msg_error_anyhow!(Message::ReportHasNowhereToGo));
        }
        if json {
            return output::print_json(&json::Payload {
                url: None,
                date: naive_date,
                fields: Vec::new(),
                tasks: serde_json::Value::Null,
                plugins,
            });
        }
        msg_info!(Message::ReportNotPostedToSiServer);
        return Ok(());
    };
    let fields = daily_report_fields(&naive_date.format("%Y-%m-%d").to_string(), &events_json);
    if json {
        return output::print_json(&json::Payload {
            url: Some(si.daily_report_url()),
            date: naive_date,
            fields: fields
                .into_iter()
                .map(|(name, value)| json::Field {
                    name: name.to_string(),
                    value: value.to_string(),
                })
                .collect(),
            tasks: report_json,
            plugins,
        });
    }
    msg_info!(Message::ReportPayloadHeading {
        url: si.daily_report_url(),
        date: naive_date.to_string(),
    });

    // Every field of the form, not only the interesting one. `tasks` is where
    // the work is described, but a person asking what is sent about them is
    // owed the whole request - a field they were not shown is a field they
    // were not told about.
    for (name, value) in fields {
        // The tasks field holds the report as JSON; pretty-printing it is the
        // difference between a payload someone can read and one they can only
        // confirm exists.
        if name == "tasks" {
            msg_print!(format!("  {}:", name));
            // Indented one step further than the field lines. The JSON is the
            // only multi-line value here, and without a shift its own braces
            // sit in the same column as a field name - readable enough to a
            // person, and indistinguishable to anything reading the preview
            // back, which the parity check against the real request does.
            for line in serde_json::to_string_pretty(&report_json)?.lines() {
                msg_print!(format!("    {}", line));
            }
        } else if value.is_empty() {
            // Shown as empty rather than skipped: a field sent empty is still
            // a field sent, and leaving it out would describe a smaller
            // request than the one made.
            msg_print!(format!("  {}: (empty)", name));
        } else {
            msg_print!(format!("  {}: {}", name, value));
        }
    }

    Ok(())
}

/// Where a day's report goes: SiServer, and the plugins that hear `report_ready`.
pub(crate) struct Channels {
    si: Option<SiConfig>,
    listeners: Vec<Plugin>,
}

impl Channels {
    /// The channels of this machine, with these plugins installed.
    pub(crate) fn among(plugins: &[Plugin]) -> Result<Channels> {
        Ok(Channels {
            si: Config::read()?.si,
            listeners: events::hearing(plugins, Event::ReportReady),
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.si.is_none() && self.listeners.is_empty()
    }

    /// Whether SiServer is among them.
    pub(crate) fn si(&self) -> bool {
        self.si.is_some()
    }

    /// Their names, for a sentence: `SiServer, outlook`.
    pub(crate) fn names(&self) -> String {
        let si = self.si.iter().map(|_| "SiServer");
        si.chain(self.listeners.iter().map(|plugin| plugin.name.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Closes the day and sends it to every channel it goes to.
///
/// The channels are found first, before anything is written: a send with
/// nowhere to go must not close the day on its way to saying so. Then the
/// day is closed by the one rule a day's end follows ([`day_end`]) - a past
/// day keeps the end it has - and sent as [`send_closed`] sends it.
async fn send_daily_report(date: NaiveDate) -> Result<()> {
    let plugins = events::installed();
    let channels = Channels::among(&plugins)?;
    if channels.is_empty() {
        return Err(msg_error_anyhow!(Message::ReportHasNowhereToGo));
    }
    // A day that was never started cannot be sent, and saying so here beats
    // the send failing with "no workday record found".
    match day_end::close(date)? {
        Closed::NeverStarted => return Err(msg_error_anyhow!(Message::WorkdayNeverStarted(date.to_string()))),
        Closed::Ended(_) => day_end::tell_those(&plugins, date),
        Closed::Kept(_) => {}
    }
    let sent = send_closed(date, channels).await;
    // The day ended here as much as with `kasl end`, whatever became of the report.
    day_courier::after_an_end().await;
    sent
}

/// Sends a day that has been closed to each of `channels`.
///
/// The day is checked first. One that passes is ready, and each channel gets
/// it on its own: SiServer failing does not keep the plugins from hearing, nor
/// the other way round. SiServer's failure is the command's, said after the
/// plugins have the day; a plugin's is a warning, as with every event.
pub(crate) async fn send_closed(date: NaiveDate, channels: Channels) -> Result<()> {
    let day = DayReport::read(date)?;
    if day.workday.is_none() {
        return Err(msg_error_anyhow!(Message::WorkdayNotFoundForDate(date.to_string())));
    }
    if let Some(reason) = report_courier::unready(&day) {
        return Err(msg_error_anyhow!(reason));
    }

    let mut failed = None;
    if let Some(si_config) = &channels.si
        && let Err(error) = send_to_si(si_config, &day).await
    {
        failed = Some(error);
    }

    if !channels.listeners.is_empty() {
        let subject = day_end::day_document(date)?;
        let deliveries = tokio::task::spawn_blocking(move || events::fire_to(&channels.listeners, Event::ReportReady, &subject))
            .await
            .map_err(|error| anyhow::anyhow!("handing the day to plugins stopped: {error}"))?;
        for delivery in deliveries.iter().filter(|delivery| delivery.outcome.is_ok()) {
            report_courier::note_delivery(date, &plugin_channel(&delivery.plugin));
        }
        events::announce(Event::ReportReady, &deliveries);
    }

    failed.map_or(Ok(()), Err)
}

/// Posts the day to SiServer, and the month with it when the day ends one.
///
/// A SiServer that cannot be reached leaves the report waiting, to go by
/// itself once it can ([`report_courier`]); the command still fails, because
/// nothing was sent.
async fn send_to_si(si_config: &SiConfig, day: &DayReport) -> Result<()> {
    let date = day.date;
    let mut si = Si::new(si_config);
    let posted = si
        .send(&report_courier::tasks_field(day)?, &date)
        .await
        .map_err(|error| msg_error_anyhow!(Message::ErrorSendingEvents(error.to_string())))?;
    match posted {
        Posted::Taken => {}
        Posted::Refused(status) => return Err(msg_error_anyhow!(Message::ReportSendFailed(status.to_string()))),
        Posted::Unreached(why) => return Err(left_waiting(Report::Day(date), why)?),
    }
    report_courier::note_delivery(date, SI);
    no_longer_waits(Report::Day(date));
    msg_info!(Message::DailyReportSent(date.format("%B %-d, %Y").to_string()));

    if report_courier::ends_month(date)? {
        msg_info!(Message::MonthlyReportTriggered);
        send_month(&mut si, date).await?;
    }
    carry_the_rest(&mut si).await;
    Ok(())
}

/// Posts the month `date` falls in to SiServer.
async fn send_month(si: &mut Si, date: NaiveDate) -> Result<()> {
    let posted = si
        .send_monthly(&date)
        .await
        .map_err(|error| msg_error_anyhow!(Message::ErrorSendingMonthlyReport(error.to_string())))?;
    match posted {
        Posted::Taken => {}
        Posted::Refused(status) => return Err(msg_error_anyhow!(Message::MonthlyReportSendFailed(status.to_string()))),
        Posted::Unreached(why) => return Err(left_waiting(Report::month_of(date), why)?),
    }
    no_longer_waits(Report::month_of(date));
    msg_info!(Message::MonthlyReportSent(date.format("%B %-d, %Y").to_string()));
    Ok(())
}

/// Leaves a report to go by itself, and returns what the command fails with.
fn left_waiting(report: Report, why: String) -> Result<anyhow::Error> {
    let now = Local::now().naive_local();
    ReportOutbox::new()?.wait(report, &why, now)?;
    Ok(msg_error_anyhow!(Message::ReportWaits {
        report: report.name(),
        why,
        command: report_due::command_for(report, now.date()),
        watched: daemon::is_running(),
    }))
}

/// Takes a report that has just gone by hand off the ones that wait. It has
/// gone whatever becomes of this.
fn no_longer_waits(report: Report) {
    if let Err(error) = ReportOutbox::new().and_then(|outbox| outbox.forget(report)) {
        warn!("{} went, and it still counts as waiting: {error:#}", report.name());
    }
}

/// Sends the reports that had been waiting along with one that has just gone:
/// SiServer takes them, and somebody is here to see it.
async fn carry_the_rest(si: &mut Si) {
    let now = Local::now().naive_local();
    let carried = match report_courier::carry(si, now, true).await {
        Ok(carried) => carried,
        Err(error) => return warn!("The reports that wait were not looked at: {error:#}"),
    };
    for (report, outcome) in carried {
        match outcome {
            Outcome::Went => {
                no_longer_waits(report);
                msg_info!(Message::ReportWentAlong(report.name()));
            }
            Outcome::Waits(why) | Outcome::Held(why) => msg_warning!(Message::ReportHeld {
                report: report.name(),
                why,
                command: report_due::command_for(report, now.date()),
                withdraw: report_due::withdrawing(report, now.date()),
            }),
        }
    }
}

/// Takes back a report that waits for SiServer: it stays here until it is sent.
fn withdraw(report: Report) -> Result<()> {
    if !ReportOutbox::new()?.forget(report)? {
        return Err(msg_error_anyhow!(Message::ReportNotWaiting(report.name())));
    }
    msg_success!(Message::ReportWithdrawn {
        report: report.name(),
        command: report_due::command_for(report, Local::now().date_naive()),
    });
    Ok(())
}

/// Reads configuration and returns an initialized Si service instance.
///
/// This helper function encapsulates the configuration loading and service
/// initialization logic, providing proper error handling for missing or
/// invalid SiServer configuration.
fn get_si_service() -> Result<Si> {
    Config::read()?
        .si
        .map(|si_config| Si::new(&si_config))
        .ok_or_else(|| msg_error_anyhow!(Message::SiServerConfigNotFound))
}
