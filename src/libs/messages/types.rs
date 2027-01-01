//! Every user-facing message, with its words.
//!
//! Each variant of [`Message`] carries the text it prints in a `#[display]`
//! attribute right above it, so a message is declared, worded and checked in
//! one place: the compiler holds every placeholder to the variant's fields
//! (ADR 0020). The few texts that take more than one template are built by the
//! functions at the end of this file, named in their attribute.
//!
//! ## Usage
//!
//! ```rust
//! use kasl::libs::messages::types::Message;
//! use kasl::{msg_info, msg_error, msg_success};
//!
//! msg_success!(Message::TaskUpdated);
//! msg_error!(Message::TaskUpdateFailed);
//! msg_info!(Message::MonitorStarted {
//!     pause_threshold: 60,
//!     poll_interval: 500,
//!     activity_threshold: 30,
//! });
//! assert_eq!(Message::WorkdayStarting("2025-01-15".to_string()).to_string(), "Starting workday for 2025-01-15");
//! ```

use crate::libs::formatter::date_range;
use chrono::NaiveDate;
use derive_more::Display;

/// Comprehensive message enumeration for all user-facing communication.
#[derive(Debug, Clone, Display)]
pub enum Message {
    // === AUTOSTART MESSAGES ===
    #[display("Autostart has been enabled. Kasl will start automatically on system boot.")]
    AutostartEnabled,
    #[display("Autostart has been enabled for current user. Kasl will start when you log in.")]
    AutostartEnabledUser,
    #[display("Autostart has been disabled.")]
    AutostartDisabled,
    #[display("Autostart was already disabled.")]
    AutostartAlreadyDisabled,
    #[display("Failed to enable autostart: {_0}")]
    AutostartEnableFailed(String),
    #[display("Failed to disable autostart: {_0}")]
    AutostartDisableFailed(String),
    #[display("Autostart is currently: {_0}")]
    AutostartStatus(String),
    #[display("Administrator privileges required for system-level autostart. Trying user-level alternative...")]
    AutostartRequiresAdmin,
    #[display("Checking alternative autostart method...")]
    AutostartCheckingAlternative,

    // === TASK MESSAGES ===
    #[display("Task updated successfully")]
    TaskUpdated,
    #[display("Task not found")]
    TaskNotFound,
    #[display("Failed to update task")]
    TaskUpdateFailed,
    #[display("Deleted {_0} task(s) successfully. `kasl undo` puts them back.")]
    TasksDeletedCount(usize),
    #[display("Tasks not found for {_0}, report not sent.")]
    TasksNotFoundForDate(String),
    #[display("No tasks found.")]
    TasksNotFoundSad,
    #[display("Tasks:")]
    TasksHeader,
    /// Over the lines of what the day's work went on.
    #[display("Where the day went:")]
    WhereTheDayWent,
    /// Over the table of the day's commits.
    #[display("Commits:")]
    CommitsHeader,
    /// Summary line before unified discovery MultiSelect; the plugins'
    /// counts by plugin name, in the order they were found.
    #[display("Found: {}", discovery_summary(*incomplete, *jira, *commits, plugins))]
    TasksDiscoverySummary {
        incomplete: usize,
        jira: usize,
        commits: usize,
        plugins: Vec<(String, usize)>,
    },
    /// Non-selectable separator between incomplete and other items
    #[display("──────── other ────────")]
    TasksDiscoverySeparator,
    #[display("Looking for incomplete tasks...")]
    TasksDiscoverySearchingIncomplete,
    #[display("Asking Jira and plugins for the day's tasks...")]
    TasksDiscoveryFetchingExternal,
    #[display("No task IDs provided for deletion.")]
    NoTaskIdsProvided,
    #[display("No tasks found with IDs: {_0:?}")]
    TasksNotFoundForIds(Vec<i32>),
    #[display("The following tasks will be deleted:")]
    TasksToBeDeleted,
    #[display("Are you sure you want to delete this task?")]
    ConfirmDeleteTask,
    #[display("Are you sure you want to delete {_0} tasks?")]
    ConfirmDeleteTasks(usize),
    #[display("Are you sure you want to delete ALL {_0} tasks for today?")]
    ConfirmDeleteAllTodayTasks(usize),
    #[display("This action cannot be undone. Are you REALLY sure?")]
    ConfirmDeleteAllTodayTasksFinal,
    #[display("No tasks found for today.")]
    NoTasksForToday,
    #[display("Task with ID {_0} not found.")]
    TaskNotFoundWithId(i32),
    #[display("Current task:")]
    CurrentTaskState,
    #[display("Task after changes:")]
    TaskEditPreview,
    #[display("Save changes?")]
    ConfirmTaskUpdate,
    #[display("No changes detected.")]
    NoChangesDetected,
    #[display("No tasks selected for editing.")]
    NoTasksSelected,
    #[display("Select tasks to edit (space to select, enter to confirm)")]
    SelectTasksToEdit,
    #[display("Editing task: {_0}")]
    EditingTask(String),
    #[display("Task '{_0}' updated successfully.")]
    TaskUpdatedWithName(String),
    #[display("Task '{_0}' - no changes, skipped.")]
    TaskSkippedNoChanges(String),
    #[display("Task editing completed.")]
    TaskEditingCompleted,
    #[display("Task name")]
    PromptTaskNameEdit,
    #[display("Comment (optional)")]
    PromptTaskCommentEdit,
    #[display("Completeness (0-100)")]
    PromptTaskCompletenessEdit,
    #[display("Completeness must be between 0 and 100")]
    TaskCompletenessRange,

    // === WORKDAY MESSAGES ===
    /// The morning of whoever has no workday on record before today.
    #[display("No day worked before today is on record.")]
    MorningNoDayYet,
    #[display("Nothing is in progress.")]
    MorningNothingOpen,
    /// The last day worked has no end: the command that writes it, and the end it would write.
    #[display("That day was never ended; `{command}` ends it at {end}, the last activity seen.")]
    MorningDayOpen { command: String, end: String },
    /// Nothing happened in an inbox that holds something: since when, and how much it holds.
    #[display("Nothing new in the inbox since {since}; it holds {total}.")]
    MorningNoNews { since: String, total: i64 },
    /// Today was ended: from when to when it ran.
    #[display("Workday ended: {_0}.")]
    WorkdayEnded(String),
    /// Today had been ended before: the end it had.
    #[display("It had ended at {_0} until now.")]
    WorkdayEndMoved(String),
    /// A forgotten day was closed: which one, from when to when.
    #[display("{day} ended: {span}, the last activity seen that day.")]
    DayEndedWhereSeen { day: String, span: String },
    /// `end --date` on a day that has its end, and keeps it.
    #[display("{day} was ended already: {span}.")]
    DayWasEnded { day: String, span: String },
    /// Heads the list of the day's tasks that are not finished.
    #[display("Still open; `kasl task edit ID -c 100` finishes one:")]
    TasksLeftOpen,
    #[display("Which of these are done? Space marks, Enter goes on")]
    PromptTasksDone,
    /// How long a planned task took today, asked as the day ends.
    #[display("How long did '{name}' take today? {estimate} planned; Enter leaves it unsaid")]
    PromptTaskSpent { name: String, estimate: String },
    /// The question about open tasks could not be asked: why.
    #[display("The open tasks are left as they are: {_0}")]
    TasksLeftAsTheyAre(String),
    /// A closed day whose report is still here: the command that sends it.
    #[display("The report has not been sent; `{_0}` sends it.")]
    ReportNotSentYet(String),
    /// Offered once the day has ended: where the report goes.
    #[display("Send the report to {_0}?")]
    PromptSendReport(String),
    /// `end` was asked to close a day that was never opened.
    #[display("No workday was started on {_0}, so there is nothing to end. `kasl watch` opens the day, and `kasl report` shows what is recorded.")]
    WorkdayNeverStarted(String), // date
    #[display("No workday record found for {_0}")]
    WorkdayNotFoundForDate(String),
    #[display("Failed to create workday")]
    WorkdayCreateFailed,
    #[display("Starting workday for {_0}")]
    WorkdayStarting(String), // date
    #[display("Could not find workday for {_0} after finalizing.")]
    WorkdayCouldNotFindAfterFinalizing(String), // date

    // === CONFIGURATION MESSAGES ===
    #[display("Configuration saved successfully")]
    ConfigSaved,
    #[display("Deleted {_0}; every setting is back to its default")]
    ConfigDeleted(String), // the file's path
    #[display("There is no config file at {_0}; nothing to delete")]
    ConfigNothingToDelete(String), // the path where no file is
    #[display("Jira settings")]
    ConfigModuleJira,
    #[display("SiServer settings")]
    ConfigModuleSiServer,
    #[display("Monitor settings")]
    ConfigModuleMonitor,
    #[display("Productivity settings")]
    ConfigModuleProductivity,
    /// `kasl config show`: the file the list comes from.
    #[display("Settings in {_0}")]
    ConfigFileAt(String),
    /// `kasl config show` with no file yet.
    #[display("No config file yet at {_0} - every setting is its default")]
    ConfigFileNone(String),
    /// A setting changed: its key, new value and what it was.
    #[display("{key} = {value} (was {was})")]
    ConfigChanged { key: String, value: String, was: String },
    /// A setting set to the value it already had.
    #[display("{key} is already {value}")]
    ConfigUnchanged { key: String, value: String },
    /// A setting unset, back to its default.
    #[display("{key} is unset; kasl uses its default, {value}")]
    ConfigBackToDefault { key: String, value: String },
    /// A setting unset that has no default.
    #[display("{_0} is unset")]
    ConfigRemoved(String),
    /// `unset` of a key that was not in the file.
    #[display("{_0} was not set in the file; nothing changed")]
    ConfigWasNotSet(String),
    /// What an edit did to keys an older kasl wrote.
    #[display("Also {_0}")]
    ConfigTidied(String),
    /// An edit went through over a file that has problems elsewhere: how many.
    #[display("The file has {_0} other problem{} this change left as it was - `kasl config check` names {}", if *_0 == 1 { "" } else { "s" }, if *_0 == 1 { "it" } else { "them" })]
    ConfigOtherProblems(usize),
    /// `kasl config show` over a file with problems: how many.
    #[display("{_0} setting{} in the file {} not read as written - `kasl config check` names {}", if *_0 == 1 { "" } else { "s" }, if *_0 == 1 { "is" } else { "are" }, if *_0 == 1 { "it" } else { "them" })]
    ConfigHasProblems(usize),
    /// `kasl config get` of a setting that is not set and has no default.
    #[display("{_0} is not set, and has no default")]
    ConfigNotSet(String),
    /// One problem `kasl config check` found.
    #[display("{_0}")]
    ConfigProblem(String),
    /// One key an older kasl wrote.
    #[display("{_0}")]
    ConfigNotice(String),
    /// `kasl config check` found nothing: the file's path.
    #[display("{_0}: every setting reads as written")]
    ConfigValid(String),
    /// `kasl config check` found this many problems.
    #[display("{_0} problem{} in the config file", if *_0 == 1 { "" } else { "s" })]
    ConfigProblemCount(usize),
    /// A first inbox setting, with Jira set up, starts the Jira poll.
    #[display(
        "With Jira set up, the `inbox` block being in the file is what starts the watcher polling Jira for your issues; `kasl config set inbox.enabled false` turns that off"
    )]
    ConfigInboxStartsJiraPoll,
    #[display("Task discovery settings")]
    ConfigModuleTaskDiscovery,
    #[display("Jira inbox settings")]
    ConfigModuleJiraInbox,
    #[display("Toasts about the day, and quiet hours")]
    ConfigModuleNotifications,
    #[display("Current ignore list:")]
    TaskDiscoveryIgnoreListHeader,
    #[display("Ignore list is empty.")]
    TaskDiscoveryIgnoreListEmpty,
    #[display("Added '{_0}' to ignore list.")]
    TaskDiscoveryIgnoreNameAdded(String),
    #[display("'{_0}' is already in the ignore list.")]
    TaskDiscoveryIgnoreNameExists(String),
    #[display("Added {_0} name(s) to the discovery ignore list.")]
    TaskDiscoveryIgnoreNamesAdded(usize),

    // === REPORT MESSAGES ===
    #[display("Your report dated {_0} has been successfully submitted\nWait for a message to your email address")]
    DailyReportSent(String), // date
    #[display("Your monthly report dated {_0} has been successfully submitted\nWait for a message to your email address")]
    MonthlyReportSent(String), // date
    #[display("It's the last working day of the month. Submitting the monthly report as well...")]
    MonthlyReportTriggered,
    #[display("Failed to send report. Status: {_0}")]
    ReportSendFailed(String), // status
    #[display("Failed to send monthly report. Status: {_0}")]
    MonthlyReportSendFailed(String), // status
    /// `--send` with SiServer out of reach. `command` is the one that tries again.
    #[display("The report of {report} did not reach SiServer: {why}\n{}", if *watched {
        "Nothing is lost: the watcher sends it once SiServer can be reached, and says so.".to_string()
    } else {
        format!("Nothing is lost: it waits here. `{command}` tries again, and with `kasl watch` running it goes by itself.")
    })]
    ReportWaits {
        report: String,
        why: String,
        command: String,
        watched: bool,
    },
    #[display("Still to reach SiServer: {reports} ({why}). {}", if *watched {
        "The watcher goes on trying."
    } else {
        "`kasl watch` starts the watcher, which goes on trying."
    })]
    ReportsOnTheirWay { reports: String, why: String, watched: bool },
    #[display("The report of {report} waits for you: {why}. `{command}` sends it, and `{withdraw}` keeps it here.")]
    ReportHeld {
        report: String,
        why: String,
        command: String,
        withdraw: String,
    },
    #[display("The report of {_0} had been waiting, and has gone too.")]
    ReportWentAlong(String), // which
    #[display("The report of {report} stays here. `{command}` sends it when you want it to go.")]
    ReportWithdrawn { report: String, command: String },
    #[display("The report of {_0} is not waiting to go to SiServer.")]
    ReportNotWaiting(String), // which
    #[display("Report for {_0}")]
    ReportHeader(String), // date
    #[display("Working hours for {_0}")]
    WorkingHoursForMonth(String), // month/year
    #[display("Week {number}, {}", date_range(*from, *to))]
    WeekHeader { number: u32, from: NaiveDate, to: NaiveDate },
    #[display("Nothing is recorded in week {number}, {}.", date_range(*from, *to))]
    WeekNothingRecorded { number: u32, from: NaiveDate, to: NaiveDate },
    // === THE DAY'S NOTE ===
    #[display("{day}: {note}")]
    DayNoteKept { day: String, note: String },
    #[display("It said: {_0}")]
    DayNoteWas(String), // the note replaced
    #[display("The note of {day} is gone. It said: {note}")]
    DayNoteCleared { day: String, note: String },
    #[display("{_0} has no note. `kasl note <TEXT>` writes one.")]
    DayNoteNone(String), // date

    // === CALENDAR MESSAGES ===
    #[display("{days}: {leave}.")]
    DaysTakenOff { days: String, leave: &'static str },
    #[display("Every day from {from} to {to} is free as it is: weekends and holidays need no taking off. To take one all the same, name it alone.")]
    NothingToTakeOff { from: NaiveDate, to: NaiveDate },
    #[display("Today's workday ended at {_0}.")]
    DayOffEndsTheDay(String), // HH:MM
    #[display("{days}: {} again.", if *one { "a working day" } else { "working days" })]
    DaysTakenBack { days: String, one: bool },
    #[display("Today's workday is open again.")]
    DayIsOpenAgain,

    // === A DAY EDITED ===
    #[display("Nothing was recorded on {_0}.")]
    NothingRecordedOn(String), // `Monday, December 28`
    /// A day's own times were said anew.
    #[display("{day}: {span}{}.", before.as_ref().map(|before| format!(" (was {before})")).unwrap_or_default())]
    DayTimesNow { day: String, span: String, before: Option<String> },
    #[display("{day} is {span} already.")]
    DayTimesKept { day: String, span: String },
    /// A stretch of the day as it stands after an edit.
    #[display("{_0}.")]
    StretchNow(String), // `13:00 - 13:45: lunch`
    #[display("{from} - {to} counts as work.")]
    StretchCountsAsWork { from: String, to: String },
    #[display("The report of this day has gone; `{_0}` sends it as it is now.")]
    ReportWentBefore(String), // the command
    #[display("{} was taken off.", if from == to { format!("{from}: nothing") } else { format!("From {from} to {to} nothing") })]
    NoDaysOff { from: NaiveDate, to: NaiveDate },
    #[display("{_0}")]
    CalendarHeader(i32), // year
    #[display("{days} working days, {hours} hours")]
    CalendarNorm { days: usize, hours: f64 },
    #[display(
        "kasl knows no holidays of {_0}: `kasl calendar import holidays.ics` reads them from a calendar file, `kasl calendar set {_0}-01-01 holiday` says one."
    )]
    CalendarEmpty(i32), // year
    #[display("{years}: {found}.")]
    CalendarImported { years: String, found: String }, // `2026`, `11 holidays on working days`
    #[display("{count} events repeat by a rule and were left out: {named}{}. Give kasl a calendar with a date for each.", if *count > named.split(", ").count() { ", ..." } else { "" })]
    CalendarEventsSkipped { count: usize, named: String },
    #[display("{date} is a {kind}.")]
    CalendarDaySet { date: String, kind: &'static str },
    #[display("{_0} is what its weekday says.")]
    CalendarDayUnset(String), // date
    #[display("The calendar says nothing of {_0}: it is what its weekday says.")]
    CalendarDayNotSet(String), // date

    /// The week in one sentence, as the Friday toast says it.
    #[display("{_0}")]
    WeekSentence(String),
    #[display("This is what {date} would send to {url}, as a multipart form:")]
    ReportPayloadHeading { url: String, date: String },

    // === STATUS AND STANDUP MESSAGES ===
    /// `kasl status` at a terminal with nothing to put on the line.
    #[display("Nothing to show yet: the watcher runs, today's workday has not started, and the inbox is empty. In a prompt this prints nothing at all.")]
    StatusNothingToSay,
    /// `kasl standup` over a period with nothing recorded: the period in words.
    #[display("Nothing was recorded for {_0}, so there is nothing to sum up.")]
    StandupNothingRecorded(String),
    /// `kasl standup --append` wrote the summary into a note.
    #[display(
        "{} the standup for {period} {} {path}.",
        if *replaced { "Replaced" } else { "Added" },
        if *replaced { "in" } else { "to" }
    )]
    StandupPlaced { period: String, path: String, replaced: bool },
    /// A repository of `git.repositories` gave no commits because of a fault.
    #[display("Commits were not read: {_0}")]
    CommitsNotRead(String),
    /// `kasl standup --append` names a file in a folder that does not exist.
    #[display("There is no folder {_0}; kasl creates the note, not the folders it lives in.")]
    StandupNoFolder(String),

    // === EXPORT MESSAGES ===
    #[display("Exporting {_0} in {_1} format...")]
    ExportingData(String, String), // data type, format
    #[display("Export completed successfully: {_0}")]
    ExportCompleted(String), // file path
    #[display("Exporting all data...")]
    ExportingAllData,

    // === TEMPLATE MESSAGES ===
    #[display("Template '{_0}' created successfully.")]
    TemplateCreated(String),
    #[display("Template '{_0}' updated successfully.")]
    TemplateUpdated(String),
    #[display("Template '{_0}' deleted successfully. `kasl undo` puts it back.")]
    TemplateDeleted(String),
    #[display("Template '{_0}' not found.")]
    TemplateNotFound(String),
    #[display("Template '{_0}' already exists.")]
    TemplateAlreadyExists(String),
    #[display("Failed to create template.")]
    TemplateCreateFailed,
    #[display("No templates found.")]
    NoTemplatesFound,
    #[display("Task Templates:")]
    TemplateListHeader,
    #[display("Select template to edit")]
    SelectTemplateToEdit,
    #[display("Select template to delete")]
    SelectTemplateToDelete,
    #[display("Delete template '{_0}'?")]
    ConfirmDeleteTemplate(String),
    #[display("Editing template: {_0}")]
    EditingTemplate(String),
    #[display("No templates matching '{_0}'")]
    NoTemplatesMatchingQuery(String),
    #[display("Templates matching '{_0}':")]
    TemplateSearchResults(String),
    #[display("What would you like to do?")]
    SelectTemplateAction,
    #[display("Template name (unique identifier)")]
    PromptTemplateName,
    #[display("Task name")]
    PromptTemplateTaskName,
    #[display("Comment (optional)")]
    PromptTemplateComment,
    #[display("Default completeness (0-100)")]
    PromptTemplateCompleteness,
    #[display("Creating task from template '{_0}'")]
    CreatingTaskFromTemplate(String),
    #[display("Select a template")]
    SelectTemplate,
    #[display("Create templates with 'kasl template add'")]
    CreateTemplateFirst,

    // === TAG MESSAGES ===
    #[display("Tag '{_0}' created successfully.")]
    TagCreated(String),
    #[display("Tag '{_0}' updated successfully.")]
    TagUpdated(String),
    #[display("Tag '{_0}' deleted successfully. `kasl undo` puts it back.")]
    TagDeleted(String),
    #[display("Tag '{_0}' not found.")]
    TagNotFound(String),
    #[display("Tag '{_0}' already exists.")]
    TagAlreadyExists(String),
    #[display("No tags found.")]
    NoTagsFound,
    #[display("Tags:")]
    TagListHeader,
    #[display("Editing tag: {_0}")]
    EditingTag(String),
    #[display("What would you like to do?")]
    SelectTagAction,
    #[display("Select tag to edit")]
    SelectTagToEdit,
    #[display("Select tag to delete")]
    SelectTagToDelete,
    #[display("Delete tag '{_0}'?")]
    ConfirmDeleteTag(String),
    #[display("Tag '{_0}' is used by {_1} task(s). Delete anyway?")]
    ConfirmDeleteTagWithTasks(String, usize), // tag name, task count
    #[display("Tag name")]
    PromptTagName,
    #[display("Tag color (e.g., blue, green, red)")]
    PromptTagColor,
    #[display("No tasks found with tag '{_0}'.")]
    NoTasksWithTag(String),
    #[display("Tasks with tag '{_0}':")]
    TasksWithTag(String),
    #[display("Tags added: {_0}")]
    TagsAddedToTask(String),

    // === SHORT INTERVALS MESSAGES ===
    #[display("Minimum work interval (minutes)")]
    PromptMinWorkInterval,

    // === TIME ADJUSTMENT MESSAGES ===
    #[display("Failed to update workday.")]
    WorkdayUpdateFailed,

    // === PAUSE MESSAGES ===
    #[display("Pauses for {_0}")]
    PausesTitle(String),

    // === MONITOR MESSAGES ===
    #[display("Monitor is running with pause threshold {pause_threshold}s, poll interval {poll_interval}ms, activity threshold {activity_threshold}s")]
    MonitorStarted {
        pause_threshold: u64,
        poll_interval: u64,
        activity_threshold: u64,
    },
    #[display("Monitor exited normally")]
    MonitorExitedNormally,
    #[display("Shutting down monitor...")]
    MonitorShuttingDown,
    #[display("Pause Start")]
    PauseStarted,
    #[display("Pause End")]
    PauseEnded,

    // === WATCHER/DAEMON MESSAGES ===
    #[display("Watcher started in the background (PID: {_0}).")]
    WatcherStarted(u32), // PID
    #[display("Watcher process (PID: {_0}) stopped successfully.")]
    WatcherStopped(u32), // PID
    #[display("Watcher is not running.")]
    WatcherNotRunning,
    #[display("Watcher does not appear to be running (PID file not found).")]
    WatcherNotRunningPidNotFound,
    #[display("Starting watcher in foreground... Press Ctrl+C to exit.")]
    WatcherStartingForeground,
    #[display("A watcher is already running for this user - stop it with `kasl watch --stop`, then run this again.")]
    WatcherAlreadyRunning,
    #[display("A watcher is already running (PID: {_0}) - left it as it is.")]
    WatcherAlreadyRunningPid(String), // PID
    #[display("Stopping existing watcher (PID: {_0})...")]
    WatcherStoppingExisting(String), // PID
    #[display("Warning: Failed to stop existing daemon: {_0}")]
    WatcherFailedToStopExisting(String), // error
    #[display("Received SIGTERM, shutting down gracefully...")]
    WatcherReceivedSigterm,
    #[display("Received SIGINT, shutting down gracefully...")]
    WatcherReceivedSigint,
    #[display("Received Ctrl+C, shutting down gracefully...")]
    WatcherReceivedCtrlC,
    #[display("Failed to listen for Ctrl+C: {_0}")]
    WatcherCtrlCListenFailed(String), // error
    #[display("Warning: Signal handling not supported on this platform")]
    WatcherSignalHandlingNotSupported,
    #[display("The watcher has never run here, so nothing is being recorded - `kasl watch` starts it, `kasl autostart enable` starts it at every login.")]
    WatcherOffNeverStarted,
    #[display("The watcher has been stopped since {_0} (`kasl watch --stop`), so nothing is being recorded - `kasl watch` starts it again.")]
    WatcherOffStoppedByHand(String), // when, as a person reads it
    #[display("The watcher stopped at {_0} after a crash, and nothing has been recorded since - `kasl doctor` says why, `kasl watch` starts it again.")]
    WatcherOffCrashed(String), // when, as a person reads it
    #[display("The watcher is not running, so nothing is being recorded - `kasl watch` starts it, `kasl autostart enable` starts it at every login.")]
    WatcherOff,

    // === DOCTOR MESSAGES ===
    #[display("Looking at the watcher, the database, the config and the connections...")]
    DoctorChecking,
    #[display("Everything checks out.")]
    DoctorAllGood,
    #[display(
        "{}",
        match _0 {
            1 => "1 warning, nothing broken.".to_string(),
            n => format!("{n} warnings, nothing broken."),
        }
    )]
    DoctorWarnings(usize), // how many
    #[display(
        "{}",
        match _0 {
            1 => "1 problem - the line marked above says what to run.".to_string(),
            n => format!("{n} problems - the lines marked above say what to run."),
        }
    )]
    DoctorProblems(usize), // how many
    #[display("Looking again...")]
    DoctorCheckingAgain,
    #[display("Nothing on the checklist is for kasl to fix by itself.")]
    DoctorNothingToFix,
    #[display("{}", doctor_fixed(*fixed, *skipped, *failed))]
    DoctorFixed { fixed: usize, skipped: usize, failed: usize },

    // === UPDATE MESSAGES ===
    #[display("A new version of {app_name} is available: v{latest}\nUpgrade now by running: {command}")]
    UpdateAvailable {
        app_name: String,
        latest: String,
        /// The command that updates this installation: `kasl self-update`,
        /// or its package manager's.
        command: String,
    },
    /// `self-update` in an installation a package manager owns.
    #[display(
        "kasl was installed with {manager}, which keeps its own record of what is installed - replacing the file behind its back would leave that record wrong.\nUpdate it with: {command}"
    )]
    UpdateManagedBy { manager: String, command: String },
    #[display("The {app_name} application has been successfully updated to version {version}!")]
    UpdateCompleted { app_name: String, version: String },
    #[display("No update required. You are using the latest version!")]
    NoUpdateRequired,
    #[display("No update required. You are using the latest version on the alpha channel!")]
    NoUpdateRequiredOnAlpha,
    #[display("kasl follows the {_0} channel on this machine from now on.")]
    UpdateChannelChosen(&'static str),
    /// An early build, in an installation a package manager owns.
    #[display(
        "kasl {version} is available. It comes with the release archives, and {manager} carries stable releases only.\nPut it beside this one with: {command}"
    )]
    UpdateEarlyBeside { version: String, manager: String, command: String },
    /// `self-update` put the plugins this version ships with beside it.
    #[display("Installed the plugins that ship with this version: {_0}")]
    UpdateBoxCompleted(String),
    #[display("Download URL not set")]
    UpdateDownloadUrlNotSet,
    #[display("Could not resolve the latest release tag from {_0}")]
    UpdateLatestTagNotFound(String),
    #[display("Stopping watcher for update...")]
    WatcherStoppingForUpdate,
    #[display("Restarting watcher after update...")]
    WatcherRestartingAfterUpdate,
    #[display("Stopping watcher to apply new configuration...")]
    WatcherStoppingForConfig,
    #[display("Restarting watcher with updated configuration...")]
    WatcherRestartingAfterConfig,
    #[display("Watcher successfully restarted with new configuration")]
    WatcherRestarted,
    #[display("Warning: Failed to restart watcher: {error}")]
    WatcherRestartFailed { error: String },
    #[display("Binary not found in the release archive.")]
    UpdateBinaryNotFoundInArchive,

    // === AUTHENTICATION MESSAGES ===
    #[display("You entered the wrong password {_0} times!")]
    WrongPassword(i32), // attempt count

    // === API MESSAGES ===
    #[display("[kasl] Failed to get Jira issues: {_0}")]
    JiraFetchFailed(String), // error message
    #[display("SiServer configuration not found in config file.")]
    SiServerConfigNotFound,
    #[display("[kasl] Failed to get SiServer session for rest dates: {_0}")]
    SiServerSessionFailed(String), // error message
    #[display("[kasl] Failed to request rest dates: {_0}")]
    SiServerRestDatesFailed(String), // error message
    #[display("[kasl] Failed to parse rest dates response: {_0}")]
    SiServerRestDatesParsingFailed(String), // error message

    // === KASL-SERVER MESSAGES ===
    #[display("{url} is kasl-server {version}")]
    KaslServerReached { url: String, version: String },
    #[display("Connected as {user_name} (agent '{agent_name}')")]
    KaslServerConnected { user_name: String, agent_name: String },
    #[display("Configured server: {_0}")]
    KaslServerConfigured(String), // url
    #[display("The server answered, but reports its database as '{_0}' - uploads will fail until that clears.")]
    KaslServerDatabaseUnhealthy(String), // what the server reported
    #[display("Cannot reach the server: {_0}")]
    KaslServerUnreachable(String), // error message
    #[display("The stored token no longer works: {_0}")]
    KaslServerTokenRejected(String), // error message
    #[display("'{_0}' has no scheme - write http:// or https:// so it is clear whether the token crosses the network in the clear.")]
    KaslServerUrlNeedsScheme(String), // the url as entered
    #[display("No token entered; nothing was changed.")]
    KaslServerTokenEmpty,
    #[display("A server is configured but no token is stored - run `kasl server connect` again.")]
    KaslServerTokenMissing,
    #[display("The token is not stored here ({_0}), so every run that sends a day needs it in KASL_SERVER_TOKEN, the watcher's too.")]
    KaslServerTokenOnlyGiven(String), // error message
    #[display("The address was forgotten, but the stored token could not be removed: {_0}")]
    KaslServerTokenNotRemoved(String), // error message
    #[display("This machine is not connected to a kasl-server.")]
    KaslServerNotConnected,
    #[display("Disconnected; the stored token has been removed.")]
    KaslServerDisconnected,
    #[display("No workday recorded for {_0} - nothing to send.")]
    KaslServerNoDayToPush(String), // the date, as the user would read it
    #[display("Sent {date} to the server: {}, {}", how_many(*pauses, "pause"), how_many(*tasks, "task"))]
    KaslServerDayPushed { date: String, pauses: usize, tasks: usize },
    #[display("{_0} task(s) removed on the server - deleted here since the last upload")]
    KaslServerTasksDeleted(u64), // how many the server dropped as no longer held here
    #[display(
        "{_0}
The server will not accept this day as sent; fix it here and push again."
    )]
    KaslServerPushRejected(String), // error message
    #[display(
        "{_0}
Run `kasl server connect` to connect again with a token your administrator issues."
    )]
    KaslServerPushTokenRejected(String), // error message
    #[display(
        "{_0}
The day is unchanged here and stays queued - `kasl server flush` sends it when the server is back."
    )]
    KaslServerPushRetryable(String), // error message
    #[display("{_0} is queued and will be sent with the next successful push.")]
    KaslServerDayQueued(String), // the date now waiting in the outbox
    #[display("Queued for the team server, to go with the next push: {_0}.")]
    KaslServerDaysQueued(String), // the dates, as a stretch
    #[display("The team server gets it by itself: {_0}.")]
    KaslServerDaysGoAgain(String), // the dates, as a stretch
    #[display("{date} was refused by the team server, and goes again once something in it changes: {reason}")]
    KaslServerDayNotTaken { date: String, reason: String },
    #[display(
        "{days} did not reach the team server: {reason}
{}",
        if *watched {
            "Nothing is lost: the watcher goes on trying."
        } else {
            "Nothing is lost: the next `kasl end` tries again, and so does `kasl server flush`."
        }
    )]
    KaslServerDaysWait { days: String, reason: String, watched: bool },
    #[display("What is still to go to the team server could not be looked at: {_0}")]
    KaslServerDaysNotLookedAt(String), // error message
    #[display(
        "{}",
        match _0 {
            1 => "1 day was waiting for the server this machine was connected to before, and waits no longer. `kasl server backfill` sends days to this one.".to_string(),
            n => format!("{n} days were waiting for the server this machine was connected to before, and wait no longer. `kasl server backfill` sends days to this one."),
        }
    )]
    KaslServerQueueLeftBehind(usize), // how many were owed to the other server
    #[display("Nothing is waiting to be sent.")]
    KaslServerQueueEmpty,
    #[display(
        "{}",
        match _0 {
            1 => "1 day is waiting to be sent:".to_string(),
            n => format!("{n} days are waiting to be sent:"),
        }
    )]
    KaslServerQueueOwed(i64), // how many days are waiting
    #[display("{}", queue_entry(date, *attempts, last_error.as_deref()))]
    KaslServerQueueEntry { date: String, attempts: i32, last_error: Option<String> },
    #[display(
        "{}",
        match _0 {
            1 => "Sending 1 day...".to_string(),
            n => format!("Sending {n} days..."),
        }
    )]
    KaslServerQueueSending(usize), // how many days are about to go
    #[display("{date} was refused and has been dropped from the queue: {reason}")]
    KaslServerDayRefused { date: String, reason: String },
    #[display("{date} is still waiting: {reason}")]
    KaslServerDayDeferred { date: String, reason: String },
    #[display("{accepted} sent, {refused} refused, {deferred} still waiting")]
    KaslServerFlushSummary { accepted: usize, refused: usize, deferred: usize },
    #[display(
        "{}",
        match days {
            1 => format!("1 recorded day between {from} and {to}"),
            n => format!("{n} recorded days between {from} and {to}"),
        }
    )]
    KaslServerBackfillRange { from: String, to: String, days: usize },
    #[display("No workdays recorded between {from} and {to} - nothing to send.")]
    KaslServerBackfillNoDays { from: String, to: String },
    #[display("The start of the range is after its end; swap --from and --to.")]
    KaslServerBackfillOrderReversed, // --from is later than --to
    #[display(
        "{}",
        match days {
            1 => format!("1 recorded day, the whole history from {from} to {to}"),
            n => format!("{n} recorded days, the whole history from {from} to {to}"),
        }
    )]
    KaslServerBackfillWholeHistory { from: String, to: String, days: usize },
    #[display("No workday has ever been recorded on this machine - nothing to send.")]
    KaslServerBackfillNothingRecorded, // the database holds no workday at all
    #[display("server {server_version} · api {api_version} · ok")]
    KaslServerCompatibility { server_version: String, api_version: String },
    #[display("{_0} is plain HTTP to another machine: the token and your days can be read on the way. An https:// address closes that.")]
    KaslServerReadableOnTheWay(String),
    #[display("privacy level {level}: {summary} `kasl server manifest` has the whole of it.")]
    KaslServerPrivacyLevel { level: String, summary: String },
    #[display("Privacy level on this server: {_0}")]
    KaslServerPrivacyHeading(String), // the level, as the server names it
    #[display("{_0}")]
    KaslServerPrivacySummary(String), // the server's one-sentence summary
    #[display("What it stores:")]
    KaslServerPrivacyStoredHeading,
    #[display("  {what} - {detail}")]
    KaslServerPrivacyStored { what: String, detail: String },
    #[display("What it never collects:")]
    KaslServerPrivacyNeverHeading,
    #[display("  {_0}")]
    KaslServerPrivacyBullet(String), // one line of a list the server sent
    #[display("Who can see it:")]
    KaslServerPrivacyVisibleHeading,
    #[display("Who can see your pay:")]
    KaslServerPrivacyPayHeading,
    #[display("  Nobody but you.")]
    KaslServerPrivacyPayNobody,
    #[display("Sent outside this server:")]
    KaslServerPrivacySentHeading,
    #[display("  Nothing about you is sent anywhere else. What is kept stays on this server.")]
    KaslServerPrivacySentNowhere,
    #[display("Read from outside this server:")]
    KaslServerPrivacyReadHeading,
    #[display("  No dashboard tool reads people's hours from here.")]
    KaslServerPrivacyReadNowhere,
    /// One place a person's data goes or is read from: where, about whom, what.
    #[display("  {place} - {whose}: {what}")]
    KaslServerPrivacyElsewhere { place: String, whose: String, what: String },
    /// The server predates the list: the kasl-server version that added it.
    #[display("  This server does not say; kasl-server {_0} and later do.")]
    KaslServerPrivacyNotSaid(&'static str),
    #[display("Retention: {_0}")]
    KaslServerPrivacyRetention(String), // the server's retention sentence
    #[display("If the level changes: {_0}")]
    KaslServerPrivacyOnChange(String), // what changing the level does
    #[display("This level was last set {_0}.")]
    KaslServerPrivacyUpdatedAt(String), // when the level was last set
    #[display("The level is the installation's, set by an administrator on the server. kasl shows it; it cannot widen or narrow it from here.")]
    KaslServerPrivacySetByAdmin,

    // === DAYS THAT GO BY THEMSELVES ===
    #[display("Days: only the ones you send, with `kasl server push`. `kasl server days enable` has each one go by itself once it is over.")]
    DaysGoByHand,
    #[display("Days: each one goes by itself once it is over, from {_0} on. None has gone yet.")]
    DaysNoneYet(String), // the first day that goes
    #[display("Days: each one goes by itself once it is over. The last to arrive was {date}, {ago} ago.")]
    DaysLastTaken { date: String, ago: String },
    #[display(
        "{}{}",
        match count {
            1 => "1 day is still to go - `kasl server queue` names it".to_string(),
            n => format!("{n} days are still to go - `kasl server queue` names them"),
        },
        reason.as_ref().map_or_else(|| ".".to_string(), |reason| format!(": {reason}"))
    )]
    DaysStillToGo { count: usize, reason: Option<String> },
    #[display("No background watcher is running, so a day goes only when `kasl end` sends it. `kasl watch` starts one.")]
    DaysNoWatcher,
    #[display(
        "From today on, each day goes to {_0} by itself once it is over: when `kasl end` closes it, or the next morning if nothing did. \
         `kasl server days disable` stops that."
    )]
    DaysEnabled(String), // the server's address
    #[display("What was recorded before today stays here until you send it: `kasl server backfill`.")]
    DaysBeforeStay,
    #[display("Days go by themselves already, from {_0} on.")]
    DaysAlreadyOn(String), // the first day that goes
    #[display("Days go only when you send them now: `kasl server push`. The server keeps the ones it has.")]
    DaysDisabled,
    #[display("Days go only when you send them already.")]
    DaysAlreadyOff,

    // === PULSE MESSAGES ===
    #[display("Pulse: off - the server is not told whether you are working right now. `kasl server pulse enable` turns it on.")]
    PulseOff,
    #[display("Pulse: on - nothing has been sent since it was turned on. A running watcher sends one within seconds; `kasl watch` starts one.")]
    PulseNothingYet,
    #[display(
        "{}",
        match state {
            Some(state) => format!("Pulse: on - the last one went {ago} ago ({state})."),
            None => format!("Pulse: on - the last one went {ago} ago."),
        }
    )]
    PulseLastSent { ago: String, state: Option<String> },
    #[display("Pulse: on, but the last one ({ago} ago) did not arrive: {error}")]
    PulseFailing { ago: String, error: String },
    #[display("The last one that arrived went {_0} ago.")]
    PulseLastArrived(String), // how long ago the last accepted pulse went
    #[display("The watcher was due to send another {_0} ago and has not - it is not running, or has stopped. `kasl watch` starts it.")]
    PulseSilent(String), // how long ago the watcher was due to try again
    #[display("The server stops believing a pulse after {_0}, so it now shows you as offline.")]
    PulseShownOffline(String), // how long the server believes a pulse
    #[display("This machine's clock is {} s {} the server's - every time it records is off by as much, and the server refuses a pulse stamped more than a minute ahead. Set the clock right.", _0.abs(), if *_0 > 0 { "ahead of" } else { "behind" })]
    PulseClockSkew(i64), // seconds, positive when this machine is ahead
    #[display(
        "Pulse on: the watcher tells {_0} once a minute whether you are working, on a break, or not in a day - the state only, never the task or the reason for a break."
    )]
    PulseEnabled(String), // the server url
    #[display("No background watcher is running, so nothing goes out until one starts - `kasl watch`.")]
    PulseNoWatcher,
    #[display("The first pulse arrived: the server shows you as {_0}.")]
    PulseFirstArrived(String), // the state the server recorded
    #[display(
        "The first pulse did not arrive: {_0}
The watcher keeps trying; `kasl server status` shows how it goes."
    )]
    PulseFirstFailed(String), // why the first pulse did not arrive
    #[display("The watcher has not sent one yet; `kasl server status` shows when it does.")]
    PulseFirstPending,
    #[display(
        "{}",
        match _0 {
            Some(stale_after) => format!(
                "Pulse off. The server keeps the last state it received, and shows you as offline once that is {stale_after} old."
            ),
            None => "Pulse off. The server keeps the last state it received, and shows you as offline once it stops believing it.".to_string(),
        }
    )]
    PulseDisabled(Option<String>), // how long the server believes a pulse, when known
    #[display("The pulse is already off.")]
    PulseAlreadyOff,

    // === DATABASE MESSAGES ===
    #[display("Database operation '{operation}' failed (continuing monitoring): {error}")]
    DatabaseOperationFailed { operation: String, error: String },
    #[display("No ID set")]
    NoIdSet,

    // === FILE SYSTEM MESSAGES ===
    #[display("Invalid PID file content")]
    InvalidPidFileContent,

    // === SYSTEM/PATH MESSAGES ===
    #[display("PATH successfully configured for system-wide access")]
    PathConfigured,
    #[display("Warning: Could not configure PATH automatically. {error}\nYou may need to run as administrator or manually add kasl to your PATH.")]
    PathConfigWarning { error: String },
    #[display("Registry query failed (exit code: {status})")]
    PathRegistryQueryError { status: String },
    #[display(
        "{}",
        match stderr.trim() {
            "" => format!("Registry update failed (exit code: {status})"),
            stderr => format!("Registry update failed (exit code: {status}): {stderr}"),
        }
    )]
    PathRegistryUpdateError { status: String, stderr: String },
    #[display("Failed to join paths")]
    FailedToJoinPaths,
    #[display("Failed to execute reg query")]
    FailedToExecuteRegQuery,
    #[display("Failed to parse reg query output")]
    FailedToParseRegOutput,
    #[display("Failed to get PATH value from reg query")]
    FailedToGetPathFromReg,
    #[display("Failed to execute reg set")]
    FailedToExecuteRegSet,
    #[display("Failed to open process: error code {_0}")]
    FailedToOpenProcess(u32), // error code
    #[display("Failed to terminate process: error code {_0}")]
    FailedToTerminateProcess(u32), // error code
    #[display("Process termination not supported on this platform")]
    ProcessTerminationNotSupported,

    // === PRODUCTIVITY MESSAGES ===
    #[display("Monthly work productivity: {_0:.1}%")]
    MonthlyProductivity(f64), // percentage
    #[display("{_0}")]
    MonthClosing(String), // its productivity and its norm, a line each
    #[display(
        "🔴 LOW PRODUCTIVITY: {current:.1}% (minimum: {threshold:.1}%)\n   If an absence is missing from the day, record it: kasl pauses add --start HH:MM --minutes N"
    )]
    LowProductivityWarning { current: f64, threshold: f64 },
    #[display(
        "Cannot send report: productivity {current:.1}% is below minimum {threshold:.1}%\nIf an absence is missing from the day, record it: kasl pauses add --start HH:MM --minutes N"
    )]
    ProductivityTooLowToSend { current: f64, threshold: f64 },
    #[display("Pause recorded: {start_time} - {end_time} ({duration_minutes} minutes){because}")]
    ManualPauseCreated {
        start_time: String,
        end_time: String,
        duration_minutes: u64,
        because: String, // `: lunch`, or empty
    },
    #[display("overlaps a pause already on record ({start_time} - {end_time}): `kasl pauses` shows it, `kasl pauses remove` takes it off")]
    ManualPauseOverlaps { start_time: String, end_time: String },
    #[display("overlaps a pause the watcher saw ({start_time} - {end_time}): with `--keep` yours stands over it")]
    ManualPauseOverlapsDetected { start_time: String, end_time: String },
    #[display("Recorded already: {start_time} - {end_time}")]
    ManualPauseKnown { start_time: String, end_time: String },
    #[display("Pause removed: {_0}. `kasl undo` puts it back.")]
    ManualPauseRemoved(String), // `13:00 - 13:45: lunch, November 12`
    #[display("no pause with id '{_0}' - see `kasl pauses list`")]
    ManualPauseNotFound(i32),

    // === PAUSE AND RESUME MESSAGES ===
    #[display("no workday is recorded today, so there is nothing to pause")]
    PauseWithoutWorkday,
    #[display("today's workday ended at {_0}, so there is nothing to pause")]
    PauseAfterWorkday(String), // time of day
    #[display("Paused at {at}{because}")]
    PauseTaken { at: String, because: String }, // because: `: lunch`, or empty
    #[display("`kasl resume` ends it, and so does getting back to work.")]
    PauseEndsWithWork,
    #[display("`kasl resume` ends it.")]
    PauseEndsWithResume,
    #[display("Paused since {since} already{because}")]
    PauseAlreadyOn { since: String, because: String },
    #[display("Paused since {since}{because}")]
    PauseRestated { since: String, because: String },
    #[display("Back after {length} ({from} - {to}){because}")]
    PauseOver {
        length: String,
        from: String,
        to: String,
        because: String,
    },
    #[display("Less than a minute: nothing is recorded.")]
    PauseTooShort,
    #[display("No pause is on.")]
    NoPauseOn,
    #[display("No pause is on. The last one today: {from} - {to}{because}")]
    NoPauseOnButLast { from: String, to: String, because: String },

    // === UNDO MESSAGES ===
    #[display("Nothing to undo: no task, pause, tag or template was removed in the last {_0} days.")]
    UndoNothing(i64), // how many days a removal is kept
    #[display("Put back {what} that `kasl {command}` removed {ago} ago.")]
    UndoRestored {
        what: String,    // "2 tasks"
        command: String, // "task remove"
        ago: String,
    },
    #[display("{ago} ago, `kasl {command}` removed {what}:")]
    UndoListEntry { what: String, command: String, ago: String },
    #[display("{}", undo_item(*id, label, date.as_deref(), *renumbered_from))]
    UndoItem {
        id: i64,
        label: String,
        date: Option<String>,
        renumbered_from: Option<i64>,
    },

    // === COPIES OF THE DATABASE ===
    #[display("Copied the database: {holds} ({size}).")]
    BackupTaken { holds: String, size: String },
    #[display("  {_0}")]
    BackupPath(String),
    #[display("The second folder did not get it: {_0}")]
    BackupNotElsewhere(String),
    #[display("{_0} older {} had {} time and {} gone.", if *_0 == 1 { "copy" } else { "copies" }, if *_0 == 1 { "its" } else { "their" }, if *_0 == 1 { "is" } else { "are" })]
    BackupsRemoved(usize),
    #[display("No copies yet: the watcher takes one a day, and `kasl backup` takes one now.")]
    BackupsNone,
    #[display("`kasl restore COPY` puts one back, `kasl restore latest` the newest that has no note; the database as it is now is kept with them.")]
    BackupHowToRestore,
    #[display("The database as it was is kept: {_0}")]
    BackupBeforeUpgrade(String), // the copy's path
    #[display("The copy of {taken} is whole: {holds}.")]
    RestoreCheckPassed { taken: String, holds: String },
    #[display("Put back the copy of {taken} ({holds}) in place of the database, {now}?")]
    RestoreConfirm { taken: String, holds: String, now: String },
    #[display("The database is the copy of {taken} now: {holds}.")]
    Restored { taken: String, holds: String },
    #[display("What was there before is kept: `kasl restore {_0}` takes this back.")]
    RestoreKept(String), // the copy's moment, as `kasl restore` lists it

    // === ENCRYPTION/SECRET MESSAGES ===

    // === PROMPTS ===
    #[display("Enter task name (multi-line paste OK)")]
    PromptTaskName,
    #[display("Merged pasted lines into the task name.")]
    TaskNameMergedFromPaste,
    #[display("Enter comment")]
    PromptTaskComment,
    #[display("Enter completeness")]
    PromptTaskCompleteness,
    #[display("Enter minimum pause duration (minutes)")]
    PromptMinPauseDuration,
    #[display("Enter pause threshold (seconds)")]
    PromptPauseThreshold,
    #[display("Enter poll interval (milliseconds)")]
    PromptPollInterval,
    #[display("Enter activity threshold (seconds)")]
    PromptActivityThreshold,
    #[display("Enter minimum productivity threshold (%)")]
    PromptMinProductivityThreshold,
    #[display("Enter expected workday duration (hours)")]
    PromptWorkdayHours,
    #[display("Enter minimum workday fraction before suggesting breaks (0.0-1.0)")]
    PromptMinWorkdayFraction,
    #[display("kasl-server URL")]
    PromptKaslServerUrl,
    #[display("Agent token (issued by your administrator)")]
    PromptKaslServerToken,
    #[display("Select nodes to configure")]
    PromptSelectModules,
    #[display("Select tasks to import")]
    PromptSelectTasksToImport,
    #[display("Select tasks to ignore (optional)")]
    PromptSelectTasksToIgnore,
    #[display("Select ignore names to remove (optional)")]
    PromptSelectIgnoreNamesToRemove,
    #[display("Add ignore name (empty to finish)")]
    PromptAddIgnoreName,

    // === GENERAL MESSAGES ===
    #[display("Operation cancelled")]
    OperationCancelled,
    #[display("`kasl {_0}` is now `kasl {_1}`. The old name still works but will be removed in 2.0.")]
    DeprecatedCommand(&'static str, &'static str), // old name, new name

    // === ERROR LOGGING ===
    #[display("[kasl] Error sending events: {_0}")]
    ErrorSendingEvents(String), // error message
    #[display("[kasl] Error sending monthly report: {_0}")]
    ErrorSendingMonthlyReport(String), // error message
    #[display("The input listener stopped: {_0}")]
    ErrorInRdevListener(String), // error message
    #[display("Error requesting rest dates: {_0}")]
    ErrorRequestingRestDates(String), // error message

    // === SPECIFIC UI MESSAGES ===
    #[display("Selected task: {_0}")]
    SelectingTask(String), // task name

    // === JIRA INBOX MESSAGES ===
    /// Neither Jira nor a plugin source is there to sync.
    #[display("The inbox has no source: configure Jira (`kasl setup`, then Jira), or install a plugin that lists issues and run `kasl plugin setup NAME`.")]
    InboxHasNoSource,
    #[display("Inbox is empty.")]
    InboxEmpty,
    #[display("Inbox:")]
    InboxListHeader,
    /// A cut or truncated list: how many shown of how many active, and the cuts in words.
    #[display(
        "{}",
        match what.as_str() {
            "" => format!("Inbox: {shown} of {total} issues:"),
            what => format!("Inbox: {shown} of {total} issues ({what}):"),
        }
    )]
    InboxListSliced { shown: usize, total: usize, what: String },
    /// The cuts left nothing; `total` is the whole inbox, so the user knows the list is not empty.
    #[display("No issue matches ({what}); {total} in the inbox.")]
    InboxNoMatch { total: usize, what: String },
    #[display("{source} synced: {fetched} fetched, {new_count} new, {changed} changed, {gone} gone.")]
    InboxSynced {
        /// How the source is named: "Jira", or the plugin's name.
        source: String,
        fetched: usize,
        new_count: usize,
        changed: usize,
        gone: usize,
    },
    #[display("Inbox: {_0} new issue(s).")]
    InboxNewIssues(usize),
    #[display("Issue '{_0}' not found in inbox.")]
    InboxNotFound(String),
    #[display("Pinned {_0}.")]
    InboxPinned(String),
    #[display("Unpinned {_0}.")]
    InboxUnpinned(String),
    #[display("Dismissed {_0}.")]
    InboxDismissed(String),
    #[display("{_0} is back in the inbox.")]
    InboxUndismissed(String),
    /// Key, and when it is due back.
    #[display("Snoozed {_0} until {_1}.")]
    InboxSnoozed(String, String),
    #[display("Woke {_0}.")]
    InboxUnsnoozed(String),
    /// Nothing is awake, but this many are asleep.
    #[display("Inbox is clear; {_0} issue(s) are snoozed. `kasl inbox --snoozed` shows them.")]
    InboxAllSnoozed(i64),
    /// How many snoozed issues came back.
    #[display("Inbox: {_0} snoozed issue(s) came back.")]
    InboxWoke(usize),
    /// What a triage run came to.
    #[display("{}", triage_summary(*taken, *snoozed, *dismissed, *skipped, *left))]
    InboxTriaged {
        taken: usize,
        snoozed: usize,
        dismissed: usize,
        skipped: usize,
        /// Never asked about, because the run was stopped early.
        left: usize,
    },
    #[display("Opened {_0} in browser.")]
    InboxOpened(String),
    #[display("Imported {_0} into tasks.")]
    InboxTaken(String),

    /// The issue already became a task: key, then the task's name.
    #[display("{_0} is already taken as '{_1}'.")]
    InboxAlreadyTaken(String, String),

    /// What the inbox holds, shown under the daily report.
    #[display("{}", inbox_summary(*total, *fresh, *taken))]
    InboxSummary { total: i64, fresh: i64, taken: i64 },
    #[display("Failed to open browser: {_0}")]
    InboxOpenFailed(String),

    /// How many inbox rules could not be read and are skipped.
    #[display("{_0} inbox rule(s) skipped as unreadable - `kasl inbox rules` says why.")]
    InboxRulesSkipped(usize),
    /// One skipped rule: its number in the config, then why.
    #[display("Inbox rule {_0} is skipped: {_1}.")]
    InboxRuleSkipped(usize, String),
    /// What the rules did to one issue, already worded.
    #[display("{_0}.")]
    InboxRuleActed(String),
    /// The config holds no inbox rules.
    #[display("No inbox rules yet. They go under `inbox.rules` in the config; the inbox guide shows how.")]
    InboxRulesNone,
    /// `rules --apply` finished: how many issues it changed.
    #[display(
        "{}",
        match _0 {
            0 => "The rules have nothing to change.".to_string(),
            n => format!("The rules changed {n} issue(s)."),
        }
    )]
    InboxRulesApplied(usize),
    /// Issues a rule matches that its pin or dismissal has not reached.
    #[display(
        "{_0} issue(s) match a rule that has not acted on them: rules act when an issue arrives or changes. `kasl inbox rules --apply` acts on them now."
    )]
    InboxRulesNotApplied(usize),

    /// A courier was handed an action name that is not one of the three.
    #[display("Unknown toast action '{_0}'; expected take, snooze, dismiss, done or end-day.")]
    ToastActionUnknown(String),
    /// What a toast button came to: the one-line outcome, already worded.
    #[display("{_0}.")]
    ToastActionApplied(String),
    /// A toast button could not be carried out: key, then why.
    #[display("Could not act on {_0} from the toast: {_1}")]
    ToastActionFailed(String, String),

    /// What a move in Jira came to, already worded.
    #[display("{_0}.")]
    JiraMoved(String),
    /// A plugin's own line, said as it answered.
    #[display("{plugin}: {message}")]
    PluginSaid { plugin: String, message: String },
    /// A plugin asked for the day's tasks could not give them; the error
    /// names the plugin.
    #[display("No tasks from a plugin: {_0}")]
    PluginTasksFailed(String),
    /// A plugin could not take an event; the error names the plugin.
    #[display("{event} was not taken: {error}")]
    PluginEventFailed { event: String, error: String },
    /// One source of the inbox failed to sync; the others went on.
    #[display("{source} did not sync: {error}")]
    InboxSyncFailed { source: String, error: String },
    /// A source listed keys another source holds.
    #[display("{source} listed {keys} that another source already holds; left as they were.")]
    InboxRefusedKeys { source: String, keys: String },
    /// `kasl plugin setup` stored what the plugin needs.
    #[display("The plugin `{_0}` is set up.")]
    PluginSetUp(String),
    /// `kasl plugin setup` on a plugin that declares no settings.
    #[display("The plugin `{_0}` needs no settings.")]
    PluginNothingToSetUp(String),
    /// `kasl plugin list` with nothing installed; where kasl looks.
    #[display("No plugins installed. kasl looks for programs named `kasl-plugin-*` in {_0}, beside kasl itself, and on your PATH.")]
    PluginsNone(String),
    /// Plugins that ship with kasl and are not installed, by name.
    #[display("Ships with kasl but is not beside it: {_0} - `kasl self-update` brings it.")]
    PluginBundledMissing(String),
    /// `report --send` with neither SiServer nor a plugin to hand the day to.
    #[display(
        "Nowhere to send the day: SiServer is not configured, and no plugin hears report_ready. Run `kasl setup` for SiServer, or install a plugin that does."
    )]
    ReportHasNowhereToGo,
    /// The plugins `report --send` hands the day to, named in the preview.
    #[display("The day also goes to plugins that hear report_ready: {_0}.")]
    ReportGoesToPlugins(String),
    /// The preview without SiServer: nothing is posted, the plugins get the day.
    #[display("SiServer is not configured, so nothing is posted to it; the plugins above are handed the day as `kasl report --json` prints it.")]
    ReportNotPostedToSiServer,
    /// A comment landed on the issue.
    /// A comment was left on an issue at its source: the key, and the source as messages name it.
    #[display("Commented on {key} in {source}.")]
    Commented { key: String, source: String },
    /// The local change stands, but Jira was not updated: key, then why.
    #[display("Jira was not updated for {_0}: {_1}")]
    JiraWriteFailed(String, String),
    /// A taken issue was resolved in Jira while its task is open: key, then
    /// the resolution in parentheses or nothing.
    #[display("{_0} was resolved in Jira{_1}; its task is still open - `kasl task find` offers to finish it.")]
    JiraResolvedTaskOpen(String, String),
    /// The question after a linked task reaches 100%.
    #[display("{_0} is done here. In Jira")]
    PromptJiraAfterDone(String),
    #[display("Comment to leave on the issue (empty for none)")]
    PromptJiraCloseComment,
    #[display("Comment")]
    PromptJiraComment,
    #[display("Resolved in Jira - mark these tasks done (space toggles, enter confirms)")]
    PromptMarkResolvedDone,

    #[display("Minutes of work before a toast suggests a break (0 for never)")]
    PromptBreakAfter,
    #[display("Minutes away before a toast asks, once you are back, whether it was work (0 for never)")]
    PromptAwayAfter,
    #[display("Say when the day has reached its hours and is still open?")]
    PromptNotifyDayOpen,
    #[display("Say the next day when a report was not sent?")]
    PromptNotifyReportUnsent,
    #[display("Sum the week up in a toast on Friday evening?")]
    PromptNotifyWeek,
    #[display("Quiet hours, with no toasts at all (mon-fri 18:00-09:00; sat-sun; empty for none)")]
    PromptQuietHours,
    #[display("{_0}")]
    QuietHoursUnread(String),

    #[display("Enable Jira inbox polling?")]
    PromptJiraInboxEnabled,
    #[display("Jira inbox poll interval (seconds)")]
    PromptJiraInboxPollInterval,
    #[display("Show toast notifications for new issues?")]
    PromptJiraInboxNotify,
    #[display("Sort field id for ranking (e.g. customfield_12345 for Scoring; empty to skip)")]
    PromptJiraInboxSortFieldId,
    #[display("Label for sort field (default Scoring)")]
    PromptJiraInboxSortFieldLabel,
    #[display("Additional custom field id to fetch (empty to finish)")]
    PromptJiraInboxExtraFieldId,
    #[display("Label for this custom field")]
    PromptJiraInboxExtraFieldLabel,

    // === MIGRATION MESSAGES ===
    #[display("Found {_0} pending database migrations")]
    MigrationsFound(usize), // count
    #[display("Running migration v{_0}: {_1}")]
    RunningMigration(u32, String), // version, name
    #[display("✓ Migration v{_0} completed")]
    MigrationCompleted(u32), // version
    #[display("✗ Migration v{_0} failed: {_1}")]
    MigrationFailed(u32, String), // version, error
    #[display("All database migrations completed successfully")]
    AllMigrationsCompleted,
    #[display("Current database version: {_0}")]
    DatabaseVersion(u32),
    #[display("Database schema is up to date")]
    DatabaseUpToDate,
    #[display("Database schema needs to be updated")]
    DatabaseNeedsUpdate,
    #[display("Migration history:")]
    MigrationHistory,
    #[display("Nothing to rollback")]
    NothingToRollback,
    #[display("Rolling back from v{_0} to v{_1}")]
    RollingBack(u32, u32), // from, to
    #[display("Rollback to v{_0} completed")]
    RollbackCompleted(u32), // version
}

// The few messages whose text is more than one template are built here; the
// variant names the function, so the wording is still one jump away.

/// `2 taken, 1 snoozed` - each count with its word, only the ones above zero.
///
/// Every summary that names how many of each kind leaves out the kinds there
/// were none of, so this is where that rule lives.
fn counted(counts: &[(u64, &str)]) -> Vec<String> {
    counts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{count} {what}"))
        .collect()
}

/// `2 incomplete, 1 jira, 3 gitlab` - only the sources that found something.
fn discovery_summary(incomplete: usize, jira: usize, commits: usize, plugins: &[(String, usize)]) -> String {
    let mut counts = vec![(incomplete as u64, "incomplete"), (jira as u64, "jira"), (commits as u64, "commits")];
    counts.extend(plugins.iter().map(|(plugin, count)| (*count as u64, plugin.as_str())));
    counted(&counts).join(", ")
}

/// `1 task`, `2 tasks`.
fn how_many(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// One queued day: its date, how often it was tried, and the last error if any.
fn queue_entry(date: &str, attempts: i32, last_error: Option<&str>) -> String {
    let tried = match attempts {
        1 => "1 attempt".to_string(),
        _ => format!("{} attempts", attempts),
    };
    match last_error {
        Some(error) => format!("  {} - {}, last: {}", date, tried, error),
        None => format!("  {} - {}", date, tried),
    }
}

/// One entry of `kasl undo --list`.
fn undo_item(id: i64, label: &str, date: Option<&str>, renumbered_from: Option<i64>) -> String {
    let mut line = format!("  {}  {}", id, label);
    if let Some(date) = date {
        line.push_str(&format!("  ({})", date));
    }
    if let Some(was) = renumbered_from {
        line.push_str(&format!("  - was {}, an id taken since", was));
    }
    line
}

/// What a triage pass decided, and how many issues it left alone.
fn triage_summary(taken: usize, snoozed: usize, dismissed: usize, skipped: usize, left: usize) -> String {
    let parts = counted(&[
        (taken as u64, "taken"),
        (snoozed as u64, "snoozed"),
        (dismissed as u64, "dismissed"),
        (skipped as u64, "skipped"),
    ]);
    let what = if parts.is_empty() { "nothing decided".to_string() } else { parts.join(", ") };
    if left > 0 {
        format!("Triaged: {}; {} left untouched.", what, left)
    } else {
        format!("Triaged: {}.", what)
    }
}

/// `3 in the inbox (1 new, 2 taken)` - only the parts that carry information:
/// "3 in the inbox" says enough when none are new and none are taken.
fn inbox_summary(total: i64, fresh: i64, taken: i64) -> String {
    let parts = counted(&[(fresh.max(0) as u64, "new"), (taken.max(0) as u64, "taken")]);
    let detail = if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join(", "))
    };
    format!("{} in the inbox{}", total, detail)
}

/// What `kasl doctor --fix` did: `Fixed 3; 1 left for you; 1 failed.`
fn doctor_fixed(fixed: usize, skipped: usize, failed: usize) -> String {
    let mut sentence = format!("Fixed {fixed}");
    if skipped > 0 {
        sentence.push_str(&format!("; {skipped} left for you"));
    }
    if failed > 0 {
        sentence.push_str(&format!("; {failed} failed"));
    }
    sentence.push('.');
    sentence
}
