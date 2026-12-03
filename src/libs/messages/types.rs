//! Message type definitions for the kasl application.
//!
//! Defines the central `Message` enum that represents all user-facing messages with type safety and compile-time verification.
//!
//! ## Usage
//!
//! ```rust
//! use kasl::libs::messages::types::Message;
//! use kasl::{msg_info, msg_error, msg_success};
//!
//! msg_success!(Message::TaskCreated);
//! msg_error!(Message::ConfigSaveError);
//! msg_info!(Message::MonitorStarted {
//!     pause_threshold: 60,
//!     poll_interval: 500,
//!     activity_threshold: 30,
//! });
//! ```

/// Comprehensive message enumeration for all user-facing communication.
#[derive(Debug, Clone)]
pub enum Message {
    // === AUTOSTART MESSAGES ===
    AutostartEnabled,
    AutostartEnabledUser,
    AutostartDisabled,
    AutostartAlreadyDisabled,
    AutostartEnableFailed(String),
    AutostartDisableFailed(String),
    AutostartStatus(String),
    AutostartRequiresAdmin,
    AutostartCheckingAlternative,

    // === TASK MESSAGES ===
    TaskCreated,
    TaskUpdated,
    TaskNotFound,
    TaskUpdateFailed,
    TasksDeletedCount(usize),
    TasksNotFoundForDate(String),
    TasksNotFoundSad,
    TasksHeader,
    /// Summary line before unified discovery MultiSelect; the plugins'
    /// counts by plugin name, in the order they were found.
    TasksDiscoverySummary {
        incomplete: usize,
        jira: usize,
        plugins: Vec<(String, usize)>,
    },
    /// Non-selectable separator between incomplete and other items
    TasksDiscoverySeparator,
    TasksDiscoverySearchingIncomplete,
    TasksDiscoveryFetchingExternal,
    NoTaskIdsProvided,
    TasksNotFoundForIds(Vec<i32>),
    TasksToBeDeleted,
    ConfirmDeleteTask,
    ConfirmDeleteTasks(usize),
    ConfirmDeleteAllTodayTasks(usize),
    ConfirmDeleteAllTodayTasksFinal,
    NoTasksForToday,
    TaskNotFoundWithId(i32),
    CurrentTaskState,
    TaskEditPreview,
    ConfirmTaskUpdate,
    NoChangesDetected,
    NoTasksSelected,
    SelectTasksToEdit,
    EditingTask(String),
    TaskUpdatedWithName(String),
    TaskSkippedNoChanges(String),
    TaskEditingCompleted,
    PromptTaskNameEdit,
    PromptTaskCommentEdit,
    PromptTaskCompletenessEdit,
    TaskCompletenessRange,

    // === WORKDAY MESSAGES ===
    WorkdayEnded,
    /// `end` was asked to close a day that was never opened.
    WorkdayNeverStarted(String), // date
    WorkdayNotFoundForDate(String),
    WorkdayCreateFailed,
    WorkdayStarting(String),                    // date
    WorkdayCouldNotFindAfterFinalizing(String), // date

    // === CONFIGURATION MESSAGES ===
    ConfigSaved,
    ConfigDeleted(String),         // the file's path
    ConfigNothingToDelete(String), // the path where no file is
    ConfigParseError,
    ConfigSaveError,
    ConfigModuleJira,
    ConfigModuleSiServer,
    ConfigModuleMonitor,
    ConfigModuleProductivity,
    /// `kasl config show`: the file the list comes from.
    ConfigFileAt(String),
    /// `kasl config show` with no file yet.
    ConfigFileNone(String),
    /// A setting changed: its key, new value and what it was.
    ConfigChanged {
        key: String,
        value: String,
        was: String,
    },
    /// A setting set to the value it already had.
    ConfigUnchanged {
        key: String,
        value: String,
    },
    /// A setting unset, back to its default.
    ConfigBackToDefault {
        key: String,
        value: String,
    },
    /// A setting unset that has no default.
    ConfigRemoved(String),
    /// `unset` of a key that was not in the file.
    ConfigWasNotSet(String),
    /// What an edit did to keys an older kasl wrote.
    ConfigTidied(String),
    /// An edit went through over a file that has problems elsewhere: how many.
    ConfigOtherProblems(usize),
    /// `kasl config show` over a file with problems: how many.
    ConfigHasProblems(usize),
    /// `kasl config get` of a setting that is not set and has no default.
    ConfigNotSet(String),
    /// One problem `kasl config check` found.
    ConfigProblem(String),
    /// One key an older kasl wrote.
    ConfigNotice(String),
    /// `kasl config check` found nothing: the file's path.
    ConfigValid(String),
    /// `kasl config check` found this many problems.
    ConfigProblemCount(usize),
    /// A first inbox setting, with Jira set up, starts the Jira poll.
    ConfigInboxStartsJiraPoll,
    ConfigModuleTaskDiscovery,
    ConfigModuleJiraInbox,
    TaskDiscoveryIgnoreListHeader,
    TaskDiscoveryIgnoreListEmpty,
    TaskDiscoveryIgnoreNameAdded(String),
    TaskDiscoveryIgnoreNameExists(String),
    TaskDiscoveryIgnoreNamesAdded(usize),

    // === REPORT MESSAGES ===
    DailyReportSent(String),   // date
    MonthlyReportSent(String), // date
    MonthlyReportTriggered,
    ReportSendFailed(String),        // status
    MonthlyReportSendFailed(String), // status
    ReportHeader(String),            // date
    WorkingHoursForMonth(String),    // month/year
    ReportPayloadHeading {
        url: String,
        date: String,
    },

    // === STATUS AND STANDUP MESSAGES ===
    /// `kasl status` at a terminal with nothing to put on the line.
    StatusNothingToSay,
    /// `kasl standup` over a period with nothing recorded: the period in words.
    StandupNothingRecorded(String),
    /// `kasl standup --append` wrote the summary into a note.
    StandupPlaced {
        period: String,
        path: String,
        replaced: bool,
    },
    /// `kasl standup --append` names a file in a folder that does not exist.
    StandupNoFolder(String),

    // === EXPORT MESSAGES ===
    ExportingData(String, String), // data type, format
    ExportCompleted(String),       // file path
    ExportingAllData,

    // === TEMPLATE MESSAGES ===
    TemplateCreated(String),
    TemplateUpdated(String),
    TemplateDeleted(String),
    TemplateNotFound(String),
    TemplateAlreadyExists(String),
    TemplateCreateFailed,
    NoTemplatesFound,
    TemplateListHeader,
    SelectTemplateToEdit,
    SelectTemplateToDelete,
    ConfirmDeleteTemplate(String),
    EditingTemplate(String),
    NoTemplatesMatchingQuery(String),
    TemplateSearchResults(String),
    SelectTemplateAction,
    PromptTemplateName,
    PromptTemplateTaskName,
    PromptTemplateComment,
    PromptTemplateCompleteness,
    CreatingTaskFromTemplate(String),
    SelectTemplate,
    CreateTemplateFirst,

    // === TAG MESSAGES ===
    TagCreated(String),
    TagUpdated(String),
    TagDeleted(String),
    TagNotFound(String),
    TagAlreadyExists(String),
    NoTagsFound,
    TagListHeader,
    EditingTag(String),
    SelectTagAction,
    SelectTagToEdit,
    SelectTagToDelete,
    ConfirmDeleteTag(String),
    ConfirmDeleteTagWithTasks(String, usize), // tag name, task count
    PromptTagName,
    PromptTagColor,
    NoTasksWithTag(String),
    TasksWithTag(String),
    TagsAddedToTask(String),

    // === SHORT INTERVALS MESSAGES ===
    ShortIntervalsDetected(usize, String), // count, total duration
    PromptMinWorkInterval,

    // === TIME ADJUSTMENT MESSAGES ===
    WorkdayUpdateFailed,

    // === PAUSE MESSAGES ===
    PausesTitle(String),

    // === MONITOR MESSAGES ===
    MonitorStarted {
        pause_threshold: u64,
        poll_interval: u64,
        activity_threshold: u64,
    },
    MonitorExitedNormally,
    MonitorShuttingDown,
    MonitorError(String),
    MonitorTaskPanicked(String),
    PauseStarted,
    PauseEnded,

    // === WATCHER/DAEMON MESSAGES ===
    WatcherStarted(u32), // PID
    WatcherStopped(u32), // PID
    WatcherNotRunning,
    WatcherNotRunningPidNotFound,
    WatcherStartingForeground,
    WatcherAlreadyRunning,
    WatcherAlreadyRunningPid(String),    // PID
    WatcherStoppingExisting(String),     // PID
    WatcherFailedToStopExisting(String), // error
    WatcherReceivedSigterm,
    WatcherReceivedSigint,
    WatcherReceivedCtrlC,
    WatcherCtrlCListenFailed(String), // error
    WatcherSignalHandlingNotSupported,
    WatcherOffNeverStarted,
    WatcherOffStoppedByHand(String), // when, as a person reads it
    WatcherOffCrashed(String),       // when, as a person reads it
    WatcherOff,
    DaemonModeNotSupported,

    // === DOCTOR MESSAGES ===
    DoctorChecking,
    DoctorAllGood,
    DoctorWarnings(usize), // how many
    DoctorProblems(usize), // how many

    FailedToGetCurrentExecutable,
    FailedToCreateSigtermHandler,
    FailedToCreateSigintHandler,

    // === UPDATE MESSAGES ===
    UpdateAvailable {
        app_name: String,
        latest: String,
        /// The command that updates this installation: `kasl self-update`,
        /// or its package manager's.
        command: String,
    },
    /// `self-update` in an installation a package manager owns.
    UpdateManagedBy {
        manager: String,
        command: String,
    },
    UpdateCompleted {
        app_name: String,
        version: String,
    },
    NoUpdateRequired,
    /// `self-update` put the plugins this version ships with beside it.
    UpdateBoxCompleted(String),
    UpdateDownloadUrlNotSet,
    UpdateLatestTagNotFound(String),
    WatcherStoppingForUpdate,
    WatcherRestartingAfterUpdate,
    WatcherStoppingForConfig,
    WatcherRestartingAfterConfig,
    WatcherRestarted,
    WatcherRestartFailed {
        error: String,
    },
    UpdateBinaryNotFoundInArchive,

    // === AUTHENTICATION MESSAGES ===
    WrongPassword(i32), // attempt count

    // === API MESSAGES ===
    JiraFetchFailed(String), // error message
    SiServerConfigNotFound,
    SiServerSessionFailed(String),          // error message
    SiServerRestDatesFailed(String),        // error message
    SiServerRestDatesParsingFailed(String), // error message

    // === KASL-SERVER MESSAGES ===
    KaslServerReached {
        url: String,
        version: String,
    },
    KaslServerConnected {
        user_name: String,
        agent_name: String,
    },
    KaslServerConfigured(String),        // url
    KaslServerDatabaseUnhealthy(String), // what the server reported
    KaslServerUnreachable(String),       // error message
    KaslServerTokenRejected(String),     // error message
    KaslServerUrlNeedsScheme(String),    // the url as entered
    KaslServerTokenEmpty,
    KaslServerTokenMissing,
    KaslServerTokenNotRemoved(String), // error message
    KaslServerNotConnected,
    KaslServerDisconnected,
    KaslServerNoDayToPush(String), // the date, as the user would read it
    KaslServerDayPushed {
        date: String,
        pauses: usize,
        tasks: usize,
    },
    KaslServerTasksDeleted(u64),         // how many the server dropped as no longer held here
    KaslServerPushRejected(String),      // error message
    KaslServerPushTokenRejected(String), // error message
    KaslServerPushRetryable(String),     // error message
    KaslServerDayQueued(String),         // the date now waiting in the outbox
    KaslServerQueueEmpty,
    KaslServerQueueOwed(i64), // how many days are waiting
    KaslServerQueueEntry {
        date: String,
        attempts: i32,
        last_error: Option<String>,
    },
    KaslServerQueueSending(usize), // how many days are about to go
    KaslServerDayRefused {
        date: String,
        reason: String,
    },
    KaslServerDayDeferred {
        date: String,
        reason: String,
    },
    KaslServerFlushSummary {
        accepted: usize,
        refused: usize,
        deferred: usize,
    },
    KaslServerBackfillRange {
        from: String,
        to: String,
        days: usize,
    },
    KaslServerBackfillNoDays {
        from: String,
        to: String,
    },
    KaslServerBackfillOrderReversed, // --from is later than --to
    KaslServerBackfillWholeHistory {
        from: String,
        to: String,
        days: usize,
    },
    KaslServerBackfillNothingRecorded, // the database holds no workday at all
    KaslServerCompatibility {
        server_version: String,
        api_version: String,
    },
    KaslServerPrivacyHeading(String), // the level, as the server names it
    KaslServerPrivacySummary(String), // the server's one-sentence summary
    KaslServerPrivacyStoredHeading,
    KaslServerPrivacyStored {
        what: String,
        detail: String,
    },
    KaslServerPrivacyNeverHeading,
    KaslServerPrivacyBullet(String), // one line of a list the server sent
    KaslServerPrivacyVisibleHeading,
    KaslServerPrivacySentHeading,
    KaslServerPrivacySentNowhere,
    KaslServerPrivacyReadHeading,
    KaslServerPrivacyReadNowhere,
    /// One place a person's data goes or is read from: where, about whom, what.
    KaslServerPrivacyElsewhere {
        place: String,
        whose: String,
        what: String,
    },
    /// The server predates the list: the kasl-server version that added it.
    KaslServerPrivacyNotSaid(&'static str),
    KaslServerPrivacyRetention(String), // the server's retention sentence
    KaslServerPrivacyOnChange(String),  // what changing the level does
    KaslServerPrivacyUpdatedAt(String), // when the level was last set
    KaslServerPrivacySetByAdmin,

    // === PULSE MESSAGES ===
    PulseOff,
    PulseNothingYet,
    PulseLastSent {
        ago: String,
        state: Option<String>,
    },
    PulseFailing {
        ago: String,
        error: String,
    },
    PulseLastArrived(String),  // how long ago the last accepted pulse went
    PulseSilent(String),       // how long ago the watcher was due to try again
    PulseShownOffline(String), // how long the server believes a pulse
    PulseClockSkew(i64),       // seconds, positive when this machine is ahead
    PulseEnabled(String),      // the server url
    PulseNoWatcher,
    PulseFirstArrived(String), // the state the server recorded
    PulseFirstFailed(String),  // why the first pulse did not arrive
    PulseFirstPending,
    PulseDisabled(Option<String>), // how long the server believes a pulse, when known
    PulseAlreadyOff,

    // === DATABASE MESSAGES ===
    DatabaseOperationFailed {
        operation: String,
        error: String,
    },
    NoIdSet,

    // === FILE SYSTEM MESSAGES ===
    FileNotFound,
    InvalidPidFileContent,

    // === SYSTEM/PATH MESSAGES ===
    PathConfigured,
    PathConfigWarning {
        error: String,
    },
    PathRegistryQueryError {
        status: String,
    },
    PathRegistryUpdateError {
        status: String,
        stderr: String,
    },
    FailedToJoinPaths,
    FailedToExecuteRegQuery,
    FailedToParseRegOutput,
    FailedToGetPathFromReg,
    FailedToExecuteRegSet,
    FailedToOpenProcess(u32),      // error code
    FailedToTerminateProcess(u32), // error code
    ProcessTerminationNotSupported,

    // === PRODUCTIVITY MESSAGES ===
    MonthlyProductivity(f64), // percentage
    LowProductivityWarning {
        current: f64,
        threshold: f64,
    },
    ProductivityTooLowToSend {
        current: f64,
        threshold: f64,
    },
    ManualPauseCreated {
        start_time: String,
        end_time: String,
        duration_minutes: u64,
    },
    ManualPauseOverlaps {
        start_time: String,
        end_time: String,
    },
    ManualPauseRemoved(i32),
    ManualPauseNotFound(i32),

    // === UNDO MESSAGES ===
    UndoNothing(i64), // how many days a removal is kept
    UndoRestored {
        what: String,    // "2 tasks"
        command: String, // "task remove"
        ago: String,
    },
    UndoListEntry {
        what: String,
        command: String,
        ago: String,
    },
    UndoItem {
        id: i64,
        label: String,
        date: Option<String>,
        renumbered_from: Option<i64>,
    },

    // === ENCRYPTION/SECRET MESSAGES ===

    // === PROMPTS ===
    PromptTaskName,
    TaskNameMergedFromPaste,
    PromptTaskComment,
    PromptTaskCompleteness,
    PromptMinPauseDuration,
    PromptPauseThreshold,
    PromptPollInterval,
    PromptActivityThreshold,
    PromptMinProductivityThreshold,
    PromptWorkdayHours,
    PromptMinWorkdayFraction,
    PromptKaslServerUrl,
    PromptKaslServerToken,
    PromptSelectModules,
    PromptSelectTasksToImport,
    PromptSelectTasksToIgnore,
    PromptSelectIgnoreNamesToRemove,
    PromptAddIgnoreName,

    // === GENERAL MESSAGES ===
    OperationCompleted,
    OperationCancelled,
    InvalidInput,
    PermissionDenied,
    DeprecatedCommand(&'static str, &'static str), // old name, new name

    // === ERROR LOGGING ===
    ErrorSendingEvents(String),        // error message
    ErrorSendingMonthlyReport(String), // error message
    ErrorInRdevListener(String),       // error message
    ErrorRequestingRestDates(String),  // error message

    // === SPECIFIC UI MESSAGES ===
    SelectingTask(String), // task name

    // === JIRA INBOX MESSAGES ===
    /// Neither Jira nor a plugin source is there to sync.
    InboxHasNoSource,
    InboxEmpty,
    InboxListHeader,
    /// A cut or truncated list: how many shown of how many active, and the cuts in words.
    InboxListSliced {
        shown: usize,
        total: usize,
        what: String,
    },
    /// The cuts left nothing; `total` is the whole inbox, so the user knows the list is not empty.
    InboxNoMatch {
        total: usize,
        what: String,
    },
    InboxSynced {
        /// How the source is named: "Jira", or the plugin's name.
        source: String,
        fetched: usize,
        new_count: usize,
        changed: usize,
        gone: usize,
    },
    InboxNewIssues(usize),
    InboxNotFound(String),
    InboxPinned(String),
    InboxUnpinned(String),
    InboxDismissed(String),
    InboxUndismissed(String),
    /// Key, and when it is due back.
    InboxSnoozed(String, String),
    InboxUnsnoozed(String),
    /// Nothing is awake, but this many are asleep.
    InboxAllSnoozed(i64),
    /// How many snoozed issues came back.
    InboxWoke(usize),
    /// What a triage run came to.
    InboxTriaged {
        taken: usize,
        snoozed: usize,
        dismissed: usize,
        skipped: usize,
        /// Never asked about, because the run was stopped early.
        left: usize,
    },
    InboxOpened(String),
    InboxTaken(String),

    /// The issue already became a task: key, then the task's name.
    InboxAlreadyTaken(String, String),

    /// What the inbox holds, shown under the daily report.
    InboxSummary {
        total: i64,
        fresh: i64,
        taken: i64,
    },
    InboxOpenFailed(String),

    /// How many inbox rules could not be read and are skipped.
    InboxRulesSkipped(usize),
    /// One skipped rule: its number in the config, then why.
    InboxRuleSkipped(usize, String),
    /// What the rules did to one issue, already worded.
    InboxRuleActed(String),
    /// The config holds no inbox rules.
    InboxRulesNone,
    /// `rules --apply` finished: how many issues it changed.
    InboxRulesApplied(usize),
    /// Issues a rule matches that its pin or dismissal has not reached.
    InboxRulesNotApplied(usize),

    /// A courier was handed an action name that is not one of the three.
    ToastActionUnknown(String),
    /// What a toast button came to: the one-line outcome, already worded.
    ToastActionApplied(String),
    /// A toast button could not be carried out: key, then why.
    ToastActionFailed(String, String),

    /// What a move in Jira came to, already worded.
    JiraMoved(String),
    /// A plugin's own line, said as it answered.
    PluginSaid {
        plugin: String,
        message: String,
    },
    /// A plugin asked for the day's tasks could not give them; the error
    /// names the plugin.
    PluginTasksFailed(String),
    /// A plugin could not take an event; the error names the plugin.
    PluginEventFailed {
        event: String,
        error: String,
    },
    /// One source of the inbox failed to sync; the others went on.
    InboxSyncFailed {
        source: String,
        error: String,
    },
    /// A source listed keys another source holds.
    InboxRefusedKeys {
        source: String,
        keys: String,
    },
    /// `kasl plugin setup` stored what the plugin needs.
    PluginSetUp(String),
    /// `kasl plugin setup` on a plugin that declares no settings.
    PluginNothingToSetUp(String),
    /// `kasl plugin list` with nothing installed; where kasl looks.
    PluginsNone(String),
    /// Plugins that ship with kasl and are not installed, by name.
    PluginBundledMissing(String),
    /// `report --send` with neither SiServer nor a plugin to hand the day to.
    ReportHasNowhereToGo,
    /// The plugins `report --send` hands the day to, named in the preview.
    ReportGoesToPlugins(String),
    /// The preview without SiServer: nothing is posted, the plugins get the day.
    ReportNotPostedToSiServer,
    /// A comment landed on the issue.
    /// A comment was left on an issue at its source: the key, and the source as messages name it.
    Commented {
        key: String,
        source: String,
    },
    /// The local change stands, but Jira was not updated: key, then why.
    JiraWriteFailed(String, String),
    /// A taken issue was resolved in Jira while its task is open: key, then
    /// the resolution in parentheses or nothing.
    JiraResolvedTaskOpen(String, String),
    /// The question after a linked task reaches 100%.
    PromptJiraAfterDone(String),
    PromptJiraCloseComment,
    PromptJiraComment,
    PromptMarkResolvedDone,

    PromptJiraInboxEnabled,
    PromptJiraInboxPollInterval,
    PromptJiraInboxNotify,
    PromptJiraInboxSortFieldId,
    PromptJiraInboxSortFieldLabel,
    PromptJiraInboxExtraFieldId,
    PromptJiraInboxExtraFieldLabel,

    // === MIGRATION MESSAGES ===
    MigrationsFound(usize),        // count
    RunningMigration(u32, String), // version, name
    MigrationCompleted(u32),       // version
    MigrationFailed(u32, String),  // version, error
    AllMigrationsCompleted,
    DatabaseVersion(u32),
    DatabaseUpToDate,
    DatabaseNeedsUpdate,
    MigrationHistory,
    NothingToRollback,
    RollingBack(u32, u32),  // from, to
    RollbackCompleted(u32), // version
}
