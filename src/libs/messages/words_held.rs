//! Holds every message's words still while they move from `display.rs` onto
//! the variants (ADR 0020).
//!
//! [`words_before`] is the `Display` match as it stood before the move, copied
//! verbatim. The test renders every variant with sample values for each of
//! its fields - zero, one and many for a count, empty and padded for a text,
//! both sides of an option - through both, and asserts they agree.

use super::Message;

/// The words of a message as `display.rs` gave them before the move.
fn words_before(message: &Message) -> String {
    match message {
        // === AUTOSTART MESSAGES ===
        Message::AutostartEnabled => "Autostart has been enabled. Kasl will start automatically on system boot.".to_string(),
        Message::AutostartEnabledUser => "Autostart has been enabled for current user. Kasl will start when you log in.".to_string(),
        Message::AutostartDisabled => "Autostart has been disabled.".to_string(),
        Message::AutostartAlreadyDisabled => "Autostart was already disabled.".to_string(),
        Message::AutostartEnableFailed(error) => format!("Failed to enable autostart: {}", error),
        Message::AutostartDisableFailed(error) => format!("Failed to disable autostart: {}", error),
        Message::AutostartStatus(status) => format!("Autostart is currently: {}", status),
        Message::AutostartRequiresAdmin => "Administrator privileges required for system-level autostart. Trying user-level alternative...".to_string(),
        Message::AutostartCheckingAlternative => "Checking alternative autostart method...".to_string(),

        // === TASK MESSAGES ===
        Message::TaskUpdated => "Task updated successfully".to_string(),
        Message::TaskNotFound => "Task not found".to_string(),
        Message::TaskUpdateFailed => "Failed to update task".to_string(),
        Message::TasksDeletedCount(count) => format!("Deleted {} task(s) successfully. `kasl undo` puts them back.", count),
        Message::TasksNotFoundForDate(date) => format!("Tasks not found for {}, report not sent.", date),
        Message::TasksNotFoundSad => "No tasks found.".to_string(),
        Message::TasksHeader => "Tasks:".to_string(),
        Message::TasksDiscoverySummary { incomplete, jira, plugins } => {
            let mut parts = Vec::new();
            if *incomplete > 0 {
                parts.push(format!("{} incomplete", incomplete));
            }
            if *jira > 0 {
                parts.push(format!("{} jira", jira));
            }
            for (plugin, count) in plugins.iter().filter(|(_, count)| *count > 0) {
                parts.push(format!("{} {}", count, plugin));
            }
            format!("Found: {}", parts.join(", "))
        }
        Message::TasksDiscoverySeparator => "──────── other ────────".to_string(),
        Message::TasksDiscoverySearchingIncomplete => "Looking for incomplete tasks...".to_string(),
        Message::TasksDiscoveryFetchingExternal => "Asking Jira and plugins for the day's tasks...".to_string(),
        Message::NoTaskIdsProvided => "No task IDs provided for deletion.".to_string(),
        Message::TasksNotFoundForIds(ids) => format!("No tasks found with IDs: {:?}", ids),
        Message::TasksToBeDeleted => "The following tasks will be deleted:".to_string(),
        Message::ConfirmDeleteTask => "Are you sure you want to delete this task?".to_string(),
        Message::ConfirmDeleteTasks(count) => format!("Are you sure you want to delete {} tasks?", count),
        Message::ConfirmDeleteAllTodayTasks(count) => format!("Are you sure you want to delete ALL {} tasks for today?", count),
        Message::ConfirmDeleteAllTodayTasksFinal => "This action cannot be undone. Are you REALLY sure?".to_string(),
        Message::NoTasksForToday => "No tasks found for today.".to_string(),
        Message::TaskNotFoundWithId(id) => format!("Task with ID {} not found.", id),
        Message::CurrentTaskState => "Current task:".to_string(),
        Message::TaskEditPreview => "Task after changes:".to_string(),
        Message::ConfirmTaskUpdate => "Save changes?".to_string(),
        Message::NoChangesDetected => "No changes detected.".to_string(),
        Message::NoTasksSelected => "No tasks selected for editing.".to_string(),
        Message::SelectTasksToEdit => "Select tasks to edit (space to select, enter to confirm)".to_string(),
        Message::EditingTask(name) => format!("Editing task: {}", name),
        Message::TaskUpdatedWithName(name) => format!("Task '{}' updated successfully.", name),
        Message::TaskSkippedNoChanges(name) => format!("Task '{}' - no changes, skipped.", name),
        Message::TaskEditingCompleted => "Task editing completed.".to_string(),
        Message::PromptTaskNameEdit => "Task name".to_string(),
        Message::PromptTaskCommentEdit => "Comment (optional)".to_string(),
        Message::PromptTaskCompletenessEdit => "Completeness (0-100)".to_string(),
        Message::TaskCompletenessRange => "Completeness must be between 0 and 100".to_string(),

        // === WORKDAY MESSAGES ===
        Message::WorkdayEnded => "Workday ended for today.".to_string(),
        Message::WorkdayNeverStarted(date) => {
            format!(
                "No workday was started on {}, so there is nothing to end. `kasl watch` opens the day, and `kasl report` shows what is recorded.",
                date
            )
        }
        Message::WorkdayNotFoundForDate(date) => format!("No workday record found for {}", date),
        Message::WorkdayCreateFailed => "Failed to create workday".to_string(),
        Message::WorkdayStarting(date) => format!("Starting workday for {}", date),
        Message::WorkdayCouldNotFindAfterFinalizing(date) => {
            format!("Could not find workday for {} after finalizing.", date)
        }

        // === CONFIGURATION MESSAGES ===
        Message::ConfigSaved => "Configuration saved successfully".to_string(),
        Message::ConfigDeleted(path) => format!("Deleted {path}; every setting is back to its default"),
        Message::ConfigNothingToDelete(path) => format!("There is no config file at {path}; nothing to delete"),
        Message::ConfigModuleJira => "Jira settings".to_string(),
        Message::ConfigModuleSiServer => "SiServer settings".to_string(),
        Message::ConfigModuleMonitor => "Monitor settings".to_string(),
        Message::ConfigModuleProductivity => "Productivity settings".to_string(),
        Message::ConfigFileAt(path) => format!("Settings in {path}"),
        Message::ConfigFileNone(path) => format!("No config file yet at {path} - every setting is its default"),
        Message::ConfigChanged { key, value, was } => format!("{key} = {value} (was {was})"),
        Message::ConfigUnchanged { key, value } => format!("{key} is already {value}"),
        Message::ConfigBackToDefault { key, value } => format!("{key} is unset; kasl uses its default, {value}"),
        Message::ConfigRemoved(key) => format!("{key} is unset"),
        Message::ConfigWasNotSet(key) => format!("{key} was not set in the file; nothing changed"),
        Message::ConfigTidied(what) => format!("Also {what}"),
        Message::ConfigOtherProblems(count) => format!(
            "The file has {count} other problem{} this change left as it was - `kasl config check` names {}",
            if *count == 1 { "" } else { "s" },
            if *count == 1 { "it" } else { "them" }
        ),
        Message::ConfigHasProblems(count) => format!(
            "{count} setting{} in the file {} not read as written - `kasl config check` names {}",
            if *count == 1 { "" } else { "s" },
            if *count == 1 { "is" } else { "are" },
            if *count == 1 { "it" } else { "them" }
        ),
        Message::ConfigNotSet(key) => format!("{key} is not set, and has no default"),
        Message::ConfigProblem(line) => line.clone(),
        Message::ConfigNotice(line) => line.clone(),
        Message::ConfigValid(path) => format!("{path}: every setting reads as written"),
        Message::ConfigProblemCount(count) => format!("{count} problem{} in the config file", if *count == 1 { "" } else { "s" }),
        Message::ConfigInboxStartsJiraPoll => {
            "With Jira set up, the `inbox` block being in the file is what starts the watcher polling Jira for your issues; `kasl config set inbox.enabled false` turns that off".to_string()
        }
        Message::ConfigModuleTaskDiscovery => "Task discovery settings".to_string(),
        Message::ConfigModuleJiraInbox => "Jira inbox settings".to_string(),
        Message::TaskDiscoveryIgnoreListHeader => "Current ignore list:".to_string(),
        Message::TaskDiscoveryIgnoreListEmpty => "Ignore list is empty.".to_string(),
        Message::TaskDiscoveryIgnoreNameAdded(name) => format!("Added '{}' to ignore list.", name),
        Message::TaskDiscoveryIgnoreNameExists(name) => format!("'{}' is already in the ignore list.", name),
        Message::TaskDiscoveryIgnoreNamesAdded(count) => {
            format!("Added {} name(s) to the discovery ignore list.", count)
        }

        // === STATUS AND STANDUP MESSAGES ===
        Message::StatusNothingToSay => {
            "Nothing to show yet: the watcher runs, today's workday has not started, and the inbox is empty. In a prompt this prints nothing at all.".to_string()
        }
        Message::StandupNothingRecorded(period) => format!("Nothing was recorded for {}, so there is nothing to sum up.", period),
        Message::StandupPlaced { period, path, replaced } => {
            if *replaced {
                format!("Replaced the standup for {} in {}.", period, path)
            } else {
                format!("Added the standup for {} to {}.", period, path)
            }
        }
        Message::StandupNoFolder(folder) => format!("There is no folder {}; kasl creates the note, not the folders it lives in.", folder),

        // === REPORT MESSAGES ===
        Message::DailyReportSent(date) => {
            format!(
                "Your report dated {} has been successfully submitted\nWait for a message to your email address",
                date
            )
        }
        Message::MonthlyReportSent(date) => {
            format!(
                "Your monthly report dated {} has been successfully submitted\nWait for a message to your email address",
                date
            )
        }
        Message::MonthlyReportTriggered => "It's the last working day of the month. Submitting the monthly report as well...".to_string(),
        Message::ReportSendFailed(status) => format!("Failed to send report. Status: {}", status),
        Message::MonthlyReportSendFailed(status) => format!("Failed to send monthly report. Status: {}", status),
        Message::ReportHeader(date) => format!("Report for {}", date),
        Message::WorkingHoursForMonth(month_year) => format!("Working hours for {}", month_year),
        Message::ReportPayloadHeading { url, date } => {
            format!("This is what {} would send to {}, as a multipart form:", date, url)
        }

        // === EXPORT MESSAGES ===
        Message::ExportingData(data, format) => format!("Exporting {} in {} format...", data, format),
        Message::ExportCompleted(path) => format!("Export completed successfully: {}", path),
        Message::ExportingAllData => "Exporting all data...".to_string(),

        // === TEMPLATE MESSAGES ===
        Message::TemplateCreated(name) => format!("Template '{}' created successfully.", name),
        Message::TemplateUpdated(name) => format!("Template '{}' updated successfully.", name),
        Message::TemplateDeleted(name) => format!("Template '{}' deleted successfully. `kasl undo` puts it back.", name),
        Message::TemplateNotFound(name) => format!("Template '{}' not found.", name),
        Message::TemplateAlreadyExists(name) => format!("Template '{}' already exists.", name),
        Message::TemplateCreateFailed => "Failed to create template.".to_string(),
        Message::NoTemplatesFound => "No templates found.".to_string(),
        Message::TemplateListHeader => "Task Templates:".to_string(),
        Message::SelectTemplateToEdit => "Select template to edit".to_string(),
        Message::SelectTemplateToDelete => "Select template to delete".to_string(),
        Message::ConfirmDeleteTemplate(name) => format!("Delete template '{}'?", name),
        Message::EditingTemplate(name) => format!("Editing template: {}", name),
        Message::NoTemplatesMatchingQuery(query) => format!("No templates matching '{}'", query),
        Message::TemplateSearchResults(query) => format!("Templates matching '{}':", query),
        Message::SelectTemplateAction => "What would you like to do?".to_string(),
        Message::PromptTemplateName => "Template name (unique identifier)".to_string(),
        Message::PromptTemplateTaskName => "Task name".to_string(),
        Message::PromptTemplateComment => "Comment (optional)".to_string(),
        Message::PromptTemplateCompleteness => "Default completeness (0-100)".to_string(),
        Message::CreatingTaskFromTemplate(name) => format!("Creating task from template '{}'", name),
        Message::SelectTemplate => "Select a template".to_string(),
        Message::CreateTemplateFirst => "Create templates with 'kasl template add'".to_string(),

        // === TAG MESSAGES ===
        Message::TagCreated(name) => format!("Tag '{}' created successfully.", name),
        Message::TagUpdated(name) => format!("Tag '{}' updated successfully.", name),
        Message::TagDeleted(name) => format!("Tag '{}' deleted successfully. `kasl undo` puts it back.", name),
        Message::TagNotFound(name) => format!("Tag '{}' not found.", name),
        Message::TagAlreadyExists(name) => format!("Tag '{}' already exists.", name),
        Message::NoTagsFound => "No tags found.".to_string(),
        Message::TagListHeader => "Tags:".to_string(),
        Message::EditingTag(name) => format!("Editing tag: {}", name),
        Message::SelectTagAction => "What would you like to do?".to_string(),
        Message::SelectTagToEdit => "Select tag to edit".to_string(),
        Message::SelectTagToDelete => "Select tag to delete".to_string(),
        Message::ConfirmDeleteTag(name) => format!("Delete tag '{}'?", name),
        Message::ConfirmDeleteTagWithTasks(name, count) => format!("Tag '{}' is used by {} task(s). Delete anyway?", name, count),
        Message::PromptTagName => "Tag name".to_string(),
        Message::PromptTagColor => "Tag color (e.g., blue, green, red)".to_string(),
        Message::NoTasksWithTag(tag) => format!("No tasks found with tag '{}'.", tag),
        Message::TasksWithTag(tag) => format!("Tasks with tag '{}':", tag),
        Message::TagsAddedToTask(tags) => format!("Tags added: {}", tags),

        // === SHORT INTERVALS MESSAGES ===
        Message::PromptMinWorkInterval => "Minimum work interval (minutes)".to_string(),

        // === TIME ADJUSTMENT MESSAGES ===
        Message::WorkdayUpdateFailed => "Failed to update workday.".to_string(),

        // === PAUSE MESSAGES ===
        Message::PausesTitle(date) => format!("Pauses for {}", date),

        // === MONITOR MESSAGES ===
        Message::MonitorStarted {
            pause_threshold,
            poll_interval,
            activity_threshold,
        } => {
            format!(
                "Monitor is running with pause threshold {}s, poll interval {}ms, activity threshold {}s",
                pause_threshold, poll_interval, activity_threshold
            )
        }
        Message::MonitorExitedNormally => "Monitor exited normally".to_string(),
        Message::MonitorShuttingDown => "Shutting down monitor...".to_string(),
        Message::PauseStarted => "Pause Start".to_string(),
        Message::PauseEnded => "Pause End".to_string(),

        // === WATCHER/DAEMON MESSAGES ===
        Message::WatcherStarted(pid) => format!("Watcher started in the background (PID: {}).", pid),
        Message::WatcherStopped(pid) => format!("Watcher process (PID: {}) stopped successfully.", pid),
        Message::WatcherNotRunning => "Watcher is not running.".to_string(),
        Message::WatcherNotRunningPidNotFound => "Watcher does not appear to be running (PID file not found).".to_string(),
        Message::WatcherStartingForeground => "Starting watcher in foreground... Press Ctrl+C to exit.".to_string(),
        Message::WatcherAlreadyRunningPid(pid) => format!("A watcher is already running (PID: {}) - left it as it is.", pid),
        Message::WatcherAlreadyRunning => "A watcher is already running for this user - stop it with `kasl watch --stop`, then run this again.".to_string(),
        Message::WatcherStoppingExisting(pid) => format!("Stopping existing watcher (PID: {})...", pid),
        Message::WatcherFailedToStopExisting(error) => format!("Warning: Failed to stop existing daemon: {}", error),
        Message::WatcherReceivedSigterm => "Received SIGTERM, shutting down gracefully...".to_string(),
        Message::WatcherReceivedSigint => "Received SIGINT, shutting down gracefully...".to_string(),
        Message::WatcherReceivedCtrlC => "Received Ctrl+C, shutting down gracefully...".to_string(),
        Message::WatcherCtrlCListenFailed(error) => format!("Failed to listen for Ctrl+C: {}", error),
        Message::WatcherSignalHandlingNotSupported => "Warning: Signal handling not supported on this platform".to_string(),
        Message::WatcherOffNeverStarted => {
            "The watcher has never run here, so nothing is being recorded - `kasl watch` starts it, `kasl autostart enable` starts it at every login."
                .to_string()
        }
        Message::WatcherOffStoppedByHand(at) => format!(
            "The watcher has been stopped since {} (`kasl watch --stop`), so nothing is being recorded - `kasl watch` starts it again.",
            at
        ),
        Message::WatcherOffCrashed(at) => format!(
            "The watcher stopped at {} after a crash, and nothing has been recorded since - `kasl doctor` says why, `kasl watch` starts it again.",
            at
        ),
        Message::DoctorChecking => "Looking at the watcher, the database, the config and the connections...".to_string(),
        Message::DoctorAllGood => "Everything checks out.".to_string(),
        Message::DoctorWarnings(count) => match count {
            1 => "1 warning, nothing broken.".to_string(),
            _ => format!("{} warnings, nothing broken.", count),
        },
        Message::DoctorProblems(count) => match count {
            1 => "1 problem - the line marked above says what to run.".to_string(),
            _ => format!("{} problems - the lines marked above say what to run.", count),
        },
        Message::WatcherOff => {
            "The watcher is not running, so nothing is being recorded - `kasl watch` starts it, `kasl autostart enable` starts it at every login."
                .to_string()
        }
        Message::DaemonModeNotSupported => "Daemon mode is not supported on this platform.".to_string(),
        Message::FailedToGetCurrentExecutable => "Failed to get the path of the current executable".to_string(),

        // === UPDATE MESSAGES ===
        Message::UpdateAvailable { app_name, latest, command } => {
            format!("A new version of {} is available: v{}\nUpgrade now by running: {}", app_name, latest, command)
        }
        Message::UpdateManagedBy { manager, command } => format!(
            "kasl was installed with {}, which keeps its own record of what is installed - replacing the file behind its back would leave that record wrong.\nUpdate it with: {}",
            manager, command
        ),
        Message::UpdateCompleted { app_name, version } => {
            format!("The {} application has been successfully updated to version {}!", app_name, version)
        }
        Message::NoUpdateRequired => "No update required. You are using the latest version!".to_string(),
        Message::UpdateBoxCompleted(plugins) => format!("Installed the plugins that ship with this version: {}", plugins),
        Message::UpdateDownloadUrlNotSet => "Download URL not set".to_string(),
        Message::UpdateLatestTagNotFound(url) => format!("Could not resolve the latest release tag from {}", url),
        Message::WatcherStoppingForUpdate => "Stopping watcher for update...".to_string(),
        Message::WatcherRestartingAfterUpdate => "Restarting watcher after update...".to_string(),
        Message::WatcherStoppingForConfig => "Stopping watcher to apply new configuration...".to_string(),
        Message::WatcherRestartingAfterConfig => "Restarting watcher with updated configuration...".to_string(),
        Message::WatcherRestarted => "Watcher successfully restarted with new configuration".to_string(),
        Message::WatcherRestartFailed { error } => format!("Warning: Failed to restart watcher: {}", error),
        Message::UpdateBinaryNotFoundInArchive => "Binary not found in the release archive.".to_string(),

        // === AUTHENTICATION MESSAGES ===
        Message::WrongPassword(count) => format!("You entered the wrong password {} times!", count),

        // === API MESSAGES ===
        Message::JiraFetchFailed(error) => format!("[kasl] Failed to get Jira issues: {}", error),
        Message::SiServerConfigNotFound => "SiServer configuration not found in config file.".to_string(),
        Message::SiServerSessionFailed(error) => format!("[kasl] Failed to get SiServer session for rest dates: {}", error),
        Message::SiServerRestDatesFailed(error) => format!("[kasl] Failed to request rest dates: {}", error),
        Message::SiServerRestDatesParsingFailed(error) => format!("[kasl] Failed to parse rest dates response: {}", error),

        // === KASL-SERVER MESSAGES ===
        Message::KaslServerReached { url, version } => format!("{} is kasl-server {}", url, version),
        Message::KaslServerConnected { user_name, agent_name } => {
            format!("Connected as {} (agent '{}')", user_name, agent_name)
        }
        Message::KaslServerConfigured(url) => format!("Configured server: {}", url),
        Message::KaslServerDatabaseUnhealthy(state) => {
            format!(
                "The server answered, but reports its database as '{}' - uploads will fail until that clears.",
                state
            )
        }
        Message::KaslServerUnreachable(error) => format!("Cannot reach the server: {}", error),
        Message::KaslServerTokenRejected(error) => format!("The stored token no longer works: {}", error),
        Message::KaslServerUrlNeedsScheme(url) => {
            format!(
                "'{}' has no scheme - write http:// or https:// so it is clear whether the token crosses the network in the clear.",
                url
            )
        }
        Message::KaslServerTokenEmpty => "No token entered; nothing was changed.".to_string(),
        Message::KaslServerTokenMissing => "A server is configured but no token is stored - run `kasl server connect` again.".to_string(),
        Message::KaslServerTokenNotRemoved(error) => {
            format!("The address was forgotten, but the stored token could not be removed: {}", error)
        }
        Message::KaslServerNotConnected => "This machine is not connected to a kasl-server.".to_string(),
        Message::KaslServerDisconnected => "Disconnected; the stored token has been removed.".to_string(),
        Message::KaslServerNoDayToPush(date) => format!("No workday recorded for {} - nothing to send.", date),
        Message::KaslServerDayPushed { date, pauses, tasks } => {
            format!("Sent {} to the server: {} pauses, {} tasks", date, pauses, tasks)
        }
        Message::KaslServerTasksDeleted(count) => {
            format!("{} task(s) removed on the server - deleted here since the last upload", count)
        }
        Message::KaslServerPushRejected(error) => {
            format!(
                "{}
The server will not accept this day as sent; fix it here and push again.",
                error
            )
        }
        Message::KaslServerPushTokenRejected(error) => {
            format!(
                "{}
Run `kasl server connect` to connect again with a token your administrator issues.",
                error
            )
        }
        Message::KaslServerDayQueued(date) => {
            format!("{} is queued and will be sent with the next successful push.", date)
        }
        Message::KaslServerQueueEmpty => "Nothing is waiting to be sent.".to_string(),
        Message::KaslServerQueueOwed(count) => match count {
            1 => "1 day is waiting to be sent:".to_string(),
            _ => format!("{} days are waiting to be sent:", count),
        },
        Message::KaslServerQueueEntry { date, attempts, last_error } => {
            // The attempt count and the last reason are the answer to
            // "why is this one still here", which is otherwise invisible.
            let tried = match attempts {
                1 => "1 attempt".to_string(),
                _ => format!("{} attempts", attempts),
            };
            match last_error {
                Some(error) => format!("  {} - {}, last: {}", date, tried, error),
                None => format!("  {} - {}", date, tried),
            }
        }
        Message::KaslServerQueueSending(count) => match count {
            1 => "Sending 1 day...".to_string(),
            _ => format!("Sending {} days...", count),
        },
        Message::KaslServerDayRefused { date, reason } => {
            format!("{} was refused and has been dropped from the queue: {}", date, reason)
        }
        Message::KaslServerDayDeferred { date, reason } => {
            format!("{} is still waiting: {}", date, reason)
        }
        Message::KaslServerFlushSummary { accepted, refused, deferred } => {
            format!("{} sent, {} refused, {} still waiting", accepted, refused, deferred)
        }
        Message::KaslServerBackfillRange { from, to, days } => match days {
            1 => format!("1 recorded day between {} and {}", from, to),
            _ => format!("{} recorded days between {} and {}", days, from, to),
        },
        Message::KaslServerBackfillNoDays { from, to } => {
            format!("No workdays recorded between {} and {} - nothing to send.", from, to)
        }
        Message::KaslServerBackfillOrderReversed => "The start of the range is after its end; swap --from and --to.".to_string(),
        Message::KaslServerBackfillWholeHistory { from, to, days } => match days {
            1 => format!("1 recorded day, the whole history from {} to {}", from, to),
            _ => format!("{} recorded days, the whole history from {} to {}", days, from, to),
        },
        Message::KaslServerBackfillNothingRecorded => "No workday has ever been recorded on this machine - nothing to send.".to_string(),
        Message::KaslServerCompatibility { server_version, api_version } => {
            format!("server {} · api {} · ok", server_version, api_version)
        }
        Message::KaslServerPrivacyHeading(level) => format!("Privacy level on this server: {}", level),
        Message::KaslServerPrivacySummary(summary) => summary.clone(),
        Message::KaslServerPrivacyStoredHeading => "What it stores:".to_string(),
        Message::KaslServerPrivacyStored { what, detail } => format!("  {} - {}", what, detail),
        Message::KaslServerPrivacyNeverHeading => "What it never collects:".to_string(),
        Message::KaslServerPrivacyBullet(line) => format!("  {}", line),
        Message::KaslServerPrivacyVisibleHeading => "Who can see it:".to_string(),
        Message::KaslServerPrivacySentHeading => "Sent outside this server:".to_string(),
        Message::KaslServerPrivacySentNowhere => "  Nothing about you is sent anywhere else. What is kept stays on this server.".to_string(),
        Message::KaslServerPrivacyReadHeading => "Read from outside this server:".to_string(),
        Message::KaslServerPrivacyReadNowhere => "  No dashboard tool reads people's hours from here.".to_string(),
        Message::KaslServerPrivacyElsewhere { place, whose, what } => format!("  {place} - {whose}: {what}"),
        Message::KaslServerPrivacyNotSaid(version) => {
            format!("  This server does not say; kasl-server {version} and later do.")
        }
        Message::KaslServerPrivacyRetention(text) => format!("Retention: {}", text),
        Message::KaslServerPrivacyOnChange(text) => format!("If the level changes: {}", text),
        Message::KaslServerPrivacyUpdatedAt(when) => format!("This level was last set {}.", when),
        Message::KaslServerPrivacySetByAdmin => {
            "The level is the installation's, set by an administrator on the server. kasl shows it; it cannot widen or narrow it from here.".to_string()
        }
        // === PULSE MESSAGES ===
        Message::PulseOff => "Pulse: off - the server is not told whether you are working right now. `kasl server pulse enable` turns it on.".to_string(),
        Message::PulseNothingYet => {
            "Pulse: on - nothing has been sent since it was turned on. A running watcher sends one within seconds; `kasl watch` starts one.".to_string()
        }
        Message::PulseLastSent { ago, state } => match state {
            Some(state) => format!("Pulse: on - the last one went {} ago ({}).", ago, state),
            None => format!("Pulse: on - the last one went {} ago.", ago),
        },
        Message::PulseFailing { ago, error } => format!("Pulse: on, but the last one ({} ago) did not arrive: {}", ago, error),
        Message::PulseLastArrived(ago) => format!("The last one that arrived went {} ago.", ago),
        Message::PulseSilent(ago) => format!(
            "The watcher was due to send another {} ago and has not - it is not running, or has stopped. `kasl watch` starts it.",
            ago
        ),
        Message::PulseShownOffline(stale_after) => {
            format!("The server stops believing a pulse after {}, so it now shows you as offline.", stale_after)
        }
        Message::PulseClockSkew(seconds) => format!(
            "This machine's clock is {} s {} the server's - every time it records is off by as much, and the server refuses a pulse stamped more than a minute ahead. Set the clock right.",
            seconds.abs(),
            if *seconds > 0 { "ahead of" } else { "behind" }
        ),
        Message::PulseEnabled(url) => format!(
            "Pulse on: the watcher tells {} once a minute whether you are working, on a break, or not in a day - the state only, never the task or the reason for a break.",
            url
        ),
        Message::PulseNoWatcher => "No background watcher is running, so nothing goes out until one starts - `kasl watch`.".to_string(),
        Message::PulseFirstArrived(state) => format!("The first pulse arrived: the server shows you as {}.", state),
        Message::PulseFirstFailed(error) => format!(
            "The first pulse did not arrive: {}
The watcher keeps trying; `kasl server status` shows how it goes.",
            error
        ),
        Message::PulseFirstPending => "The watcher has not sent one yet; `kasl server status` shows when it does.".to_string(),
        Message::PulseDisabled(stale_after) => match stale_after {
            Some(stale_after) => format!(
                "Pulse off. The server keeps the last state it received, and shows you as offline once that is {} old.",
                stale_after
            ),
            None => "Pulse off. The server keeps the last state it received, and shows you as offline once it stops believing it.".to_string(),
        },
        Message::PulseAlreadyOff => "The pulse is already off.".to_string(),
        Message::KaslServerPushRetryable(error) => {
            format!(
                "{}
The day is unchanged here and stays queued - `kasl server flush` sends it when the server is back.",
                error
            )
        }

        // === DATABASE MESSAGES ===
        Message::DatabaseOperationFailed { operation, error } => {
            format!("Database operation '{}' failed (continuing monitoring): {}", operation, error)
        }
        Message::NoIdSet => "No ID set".to_string(),

        // === FILE SYSTEM MESSAGES ===
        Message::InvalidPidFileContent => "Invalid PID file content".to_string(),

        // === SYSTEM/PATH MESSAGES ===
        Message::PathConfigured => "PATH successfully configured for system-wide access".to_string(),
        Message::PathConfigWarning { error } => format!(
            "Warning: Could not configure PATH automatically. {}\nYou may need to run as administrator or manually add kasl to your PATH.",
            error
        ),
        Message::PathRegistryQueryError { status } => format!("Registry query failed (exit code: {})", status),
        Message::PathRegistryUpdateError { status, stderr } => {
            if stderr.trim().is_empty() {
                format!("Registry update failed (exit code: {})", status)
            } else {
                format!("Registry update failed (exit code: {}): {}", status, stderr.trim())
            }
        }
        Message::FailedToJoinPaths => "Failed to join paths".to_string(),
        Message::FailedToExecuteRegQuery => "Failed to execute reg query".to_string(),
        Message::FailedToParseRegOutput => "Failed to parse reg query output".to_string(),
        Message::FailedToGetPathFromReg => "Failed to get PATH value from reg query".to_string(),
        Message::FailedToExecuteRegSet => "Failed to execute reg set".to_string(),
        Message::FailedToOpenProcess(code) => format!("Failed to open process: error code {}", code),
        Message::FailedToTerminateProcess(code) => format!("Failed to terminate process: error code {}", code),
        Message::ProcessTerminationNotSupported => "Process termination not supported on this platform".to_string(),

        // === PRODUCTIVITY MESSAGES ===
        Message::MonthlyProductivity(percentage) => format!("Monthly work productivity: {:.1}%", percentage),
        Message::LowProductivityWarning { current, threshold } => {
            format!(
                "🔴 LOW PRODUCTIVITY: {:.1}% (minimum: {:.1}%)\n   If an absence is missing from the day, record it: kasl pauses add --start HH:MM --minutes N",
                current, threshold
            )
        }
        Message::ProductivityTooLowToSend { current, threshold } => {
            format!(
                "Cannot send report: productivity {:.1}% is below minimum {:.1}%\nIf an absence is missing from the day, record it: kasl pauses add --start HH:MM --minutes N",
                current, threshold
            )
        }
        Message::ManualPauseCreated {
            start_time,
            end_time,
            duration_minutes,
        } => {
            format!("Pause recorded: {} - {} ({} minutes)", start_time, end_time, duration_minutes)
        }
        Message::ManualPauseOverlaps { start_time, end_time } => {
            format!("Overlaps an existing pause ({} - {})", start_time, end_time)
        }
        Message::ManualPauseRemoved(id) => format!("Pause {} removed. `kasl undo` puts it back.", id),
        Message::ManualPauseNotFound(id) => format!("no pause with id '{}' - see `kasl pauses list`", id),

        // === UNDO MESSAGES ===
        Message::UndoNothing(days) => format!("Nothing to undo: no task, pause, tag or template was removed in the last {} days.", days),
        Message::UndoRestored { what, command, ago } => format!("Put back {} that `kasl {}` removed {} ago.", what, command, ago),
        Message::UndoListEntry { what, command, ago } => format!("{} ago, `kasl {}` removed {}:", ago, command, what),
        Message::UndoItem {
            id,
            label,
            date,
            renumbered_from,
        } => {
            let mut line = format!("  {}  {}", id, label);
            if let Some(date) = date {
                line.push_str(&format!("  ({})", date));
            }
            // The id a script or a note may still hold no longer names this row.
            if let Some(was) = renumbered_from {
                line.push_str(&format!("  - was {}, an id taken since", was));
            }
            line
        }

        // === ENCRYPTION/SECRET MESSAGES ===

        // === PROMPTS ===
        Message::PromptTaskName => "Enter task name (multi-line paste OK)".to_string(),
        Message::TaskNameMergedFromPaste => "Merged pasted lines into the task name.".to_string(),
        Message::PromptTaskComment => "Enter comment".to_string(),
        Message::PromptTaskCompleteness => "Enter completeness".to_string(),
        Message::PromptMinPauseDuration => "Enter minimum pause duration (minutes)".to_string(),
        Message::PromptPauseThreshold => "Enter pause threshold (seconds)".to_string(),
        Message::PromptPollInterval => "Enter poll interval (milliseconds)".to_string(),
        Message::PromptActivityThreshold => "Enter activity threshold (seconds)".to_string(),
        Message::PromptMinProductivityThreshold => "Enter minimum productivity threshold (%)".to_string(),
        Message::PromptWorkdayHours => "Enter expected workday duration (hours)".to_string(),
        Message::PromptMinWorkdayFraction => "Enter minimum workday fraction before suggesting breaks (0.0-1.0)".to_string(),
        Message::PromptKaslServerUrl => "kasl-server URL".to_string(),
        Message::PromptKaslServerToken => "Agent token (issued by your administrator)".to_string(),
        Message::PromptSelectModules => "Select nodes to configure".to_string(),
        Message::PromptSelectTasksToImport => "Select tasks to import".to_string(),
        Message::PromptSelectTasksToIgnore => "Select tasks to ignore (optional)".to_string(),
        Message::PromptSelectIgnoreNamesToRemove => "Select ignore names to remove (optional)".to_string(),
        Message::PromptAddIgnoreName => "Add ignore name (empty to finish)".to_string(),

        // === GENERAL MESSAGES ===
        Message::OperationCancelled => "Operation cancelled".to_string(),
        Message::DeprecatedCommand(old, new) => {
            format!("`kasl {}` is now `kasl {}`. The old name still works but will be removed in 2.0.", old, new)
        }

        // === ERROR LOGGING ===
        Message::ErrorSendingEvents(error) => format!("[kasl] Error sending events: {}", error),
        Message::ErrorSendingMonthlyReport(error) => format!("[kasl] Error sending monthly report: {}", error),
        Message::ErrorInRdevListener(reason) => format!("The input listener stopped: {}", reason),
        Message::ErrorRequestingRestDates(error) => format!("Error requesting rest dates: {}", error),

        // === SPECIFIC UI MESSAGES ===
        Message::SelectingTask(name) => format!("Selected task: {}", name),

        // === JIRA INBOX MESSAGES ===
        Message::InboxHasNoSource => {
            "The inbox has no source: configure Jira (`kasl setup`, then Jira), or install a plugin that lists issues and run `kasl plugin setup NAME`."
                .to_string()
        }
        Message::InboxEmpty => "Inbox is empty.".to_string(),
        Message::InboxListHeader => "Inbox:".to_string(),
        Message::InboxListSliced { shown, total, what } => {
            if what.is_empty() {
                format!("Inbox: {} of {} issues:", shown, total)
            } else {
                format!("Inbox: {} of {} issues ({}):", shown, total, what)
            }
        }
        Message::InboxNoMatch { total, what } => format!("No issue matches ({}); {} in the inbox.", what, total),
        Message::InboxSynced {
            source,
            fetched,
            new_count,
            changed,
            gone,
        } => {
            format!("{} synced: {} fetched, {} new, {} changed, {} gone.", source, fetched, new_count, changed, gone)
        }
        Message::InboxNewIssues(count) => format!("Inbox: {} new issue(s).", count),
        Message::InboxNotFound(key) => format!("Issue '{}' not found in inbox.", key),
        Message::InboxPinned(key) => format!("Pinned {}.", key),
        Message::InboxUnpinned(key) => format!("Unpinned {}.", key),
        Message::InboxDismissed(key) => format!("Dismissed {}.", key),
        Message::InboxUndismissed(key) => format!("{} is back in the inbox.", key),
        Message::InboxSnoozed(key, until) => format!("Snoozed {} until {}.", key, until),
        Message::InboxUnsnoozed(key) => format!("Woke {}.", key),
        Message::InboxAllSnoozed(count) => {
            format!("Inbox is clear; {} issue(s) are snoozed. `kasl inbox --snoozed` shows them.", count)
        }
        Message::InboxWoke(count) => format!("Inbox: {} snoozed issue(s) came back.", count),
        Message::InboxTriaged {
            taken,
            snoozed,
            dismissed,
            skipped,
            left,
        } => {
            // Only what happened: a run of twenty skips should not read as
            // a wall of zeroes about things that did not.
            let mut parts = Vec::new();
            if *taken > 0 {
                parts.push(format!("{} taken", taken));
            }
            if *snoozed > 0 {
                parts.push(format!("{} snoozed", snoozed));
            }
            if *dismissed > 0 {
                parts.push(format!("{} dismissed", dismissed));
            }
            if *skipped > 0 {
                parts.push(format!("{} skipped", skipped));
            }
            let what = if parts.is_empty() { "nothing decided".to_string() } else { parts.join(", ") };
            if *left > 0 {
                format!("Triaged: {}; {} left untouched.", what, left)
            } else {
                format!("Triaged: {}.", what)
            }
        }
        Message::InboxOpened(key) => format!("Opened {} in browser.", key),
        Message::InboxTaken(key) => format!("Imported {} into tasks.", key),
        Message::ToastActionUnknown(name) => format!("Unknown toast action '{}'; expected take, snooze, dismiss or done.", name),
        Message::ToastActionApplied(what) => format!("{}.", what),
        Message::ToastActionFailed(key, why) => format!("Could not act on {} from the toast: {}", key, why),
        Message::JiraMoved(sentence) => format!("{}.", sentence),
        Message::PluginSaid { plugin, message } => format!("{}: {}", plugin, message),
        Message::PluginTasksFailed(error) => format!("No tasks from a plugin: {}", error),
        Message::PluginEventFailed { event, error } => format!("{} was not taken: {}", event, error),
        Message::InboxSyncFailed { source, error } => format!("{} did not sync: {}", source, error),
        Message::InboxRefusedKeys { source, keys } => {
            format!("{} listed {} that another source already holds; left as they were.", source, keys)
        }
        Message::PluginSetUp(name) => format!("The plugin `{}` is set up.", name),
        Message::ReportHasNowhereToGo => "Nowhere to send the day: SiServer is not configured, and no plugin hears report_ready. Run `kasl setup` for SiServer, or install a plugin that does.".to_string(),
        Message::ReportGoesToPlugins(names) => format!("The day also goes to plugins that hear report_ready: {}.", names),
        Message::ReportNotPostedToSiServer => {
            "SiServer is not configured, so nothing is posted to it; the plugins above are handed the day as `kasl report --json` prints it."
                .to_string()
        }
        Message::PluginNothingToSetUp(name) => format!("The plugin `{}` needs no settings.", name),
        Message::PluginBundledMissing(names) => format!(
            "Ships with kasl but is not beside it: {} - `kasl self-update` brings it.",
            names
        ),
        Message::PluginsNone(dir) => format!(
            "No plugins installed. kasl looks for programs named `kasl-plugin-*` in {}, beside kasl itself, and on your PATH.",
            dir
        ),
        Message::Commented { key, source } => format!("Commented on {} in {}.", key, source),
        Message::JiraWriteFailed(key, why) => format!("Jira was not updated for {}: {}", key, why),
        Message::JiraResolvedTaskOpen(key, resolution) => format!(
            "{} was resolved in Jira{}; its task is still open - `kasl task find` offers to finish it.",
            key, resolution
        ),
        Message::PromptJiraAfterDone(key) => format!("{} is done here. In Jira", key),
        Message::PromptJiraCloseComment => "Comment to leave on the issue (empty for none)".to_string(),
        Message::PromptJiraComment => "Comment".to_string(),
        Message::PromptMarkResolvedDone => "Resolved in Jira - mark these tasks done (space toggles, enter confirms)".to_string(),
        Message::InboxAlreadyTaken(key, name) => format!("{} is already taken as '{}'.", key, name),
        Message::InboxSummary { total, fresh, taken } => {
            // Only the parts that carry information: "3 in the inbox" says
            // enough when none are new and none are taken.
            let mut parts = Vec::new();
            if *fresh > 0 {
                parts.push(format!("{} new", fresh));
            }
            if *taken > 0 {
                parts.push(format!("{} taken", taken));
            }
            let detail = if parts.is_empty() {
                String::new()
            } else {
                format!(" ({})", parts.join(", "))
            };
            format!("{} in the inbox{}", total, detail)
        }
        Message::InboxOpenFailed(err) => format!("Failed to open browser: {}", err),
        Message::InboxRulesSkipped(count) => format!("{} inbox rule(s) skipped as unreadable - `kasl inbox rules` says why.", count),
        Message::InboxRuleSkipped(number, why) => format!("Inbox rule {} is skipped: {}.", number, why),
        Message::InboxRuleActed(what) => format!("{}.", what),
        Message::InboxRulesNone => "No inbox rules yet. They go under `inbox.rules` in the config; the inbox guide shows how.".to_string(),
        Message::InboxRulesApplied(0) => "The rules have nothing to change.".to_string(),
        Message::InboxRulesApplied(count) => format!("The rules changed {} issue(s).", count),
        Message::InboxRulesNotApplied(count) => format!(
            "{} issue(s) match a rule that has not acted on them: rules act when an issue arrives or changes. `kasl inbox rules --apply` acts on them now.",
            count
        ),
        Message::PromptJiraInboxEnabled => "Enable Jira inbox polling?".to_string(),
        Message::PromptJiraInboxPollInterval => "Jira inbox poll interval (seconds)".to_string(),
        Message::PromptJiraInboxNotify => "Show toast notifications for new issues?".to_string(),
        Message::PromptJiraInboxSortFieldId => "Sort field id for ranking (e.g. customfield_12345 for Scoring; empty to skip)".to_string(),
        Message::PromptJiraInboxSortFieldLabel => "Label for sort field (default Scoring)".to_string(),
        Message::PromptJiraInboxExtraFieldId => "Additional custom field id to fetch (empty to finish)".to_string(),
        Message::PromptJiraInboxExtraFieldLabel => "Label for this custom field".to_string(),

        // === MIGRATION MESSAGES ===
        Message::MigrationsFound(count) => format!("Found {} pending database migrations", count),
        Message::RunningMigration(version, name) => format!("Running migration v{}: {}", version, name),
        Message::MigrationCompleted(version) => format!("✓ Migration v{} completed", version),
        Message::MigrationFailed(version, error) => format!("✗ Migration v{} failed: {}", version, error),
        Message::AllMigrationsCompleted => "All database migrations completed successfully".to_string(),
        Message::DatabaseVersion(version) => format!("Current database version: {}", version),
        Message::DatabaseUpToDate => "Database schema is up to date".to_string(),
        Message::DatabaseNeedsUpdate => "Database schema needs to be updated".to_string(),
        Message::MigrationHistory => "Migration history:".to_string(),
        Message::NothingToRollback => "Nothing to rollback".to_string(),
        Message::RollingBack(from, to) => format!("Rolling back from v{} to v{}", from, to),
        Message::RollbackCompleted(version) => format!("Rollback to v{} completed", version),
    }
}

/// Every variant, with sample values that reach each branch of its words.
fn samples() -> Vec<Message> {
    vec![
        Message::AutostartEnabled,
        Message::AutostartEnabledUser,
        Message::AutostartDisabled,
        Message::AutostartAlreadyDisabled,
        Message::AutostartEnableFailed("f0".to_string()),
        Message::AutostartEnableFailed(String::new()),
        Message::AutostartEnableFailed("  f0 padded  ".to_string()),
        Message::AutostartEnableFailed("f0-a\nf0-b".to_string()),
        Message::AutostartDisableFailed("f0".to_string()),
        Message::AutostartDisableFailed(String::new()),
        Message::AutostartDisableFailed("  f0 padded  ".to_string()),
        Message::AutostartDisableFailed("f0-a\nf0-b".to_string()),
        Message::AutostartStatus("f0".to_string()),
        Message::AutostartStatus(String::new()),
        Message::AutostartStatus("  f0 padded  ".to_string()),
        Message::AutostartStatus("f0-a\nf0-b".to_string()),
        Message::AutostartRequiresAdmin,
        Message::AutostartCheckingAlternative,
        Message::TaskUpdated,
        Message::TaskNotFound,
        Message::TaskUpdateFailed,
        Message::TasksDeletedCount(7),
        Message::TasksDeletedCount(0),
        Message::TasksDeletedCount(1),
        Message::TasksDeletedCount(2),
        Message::TasksDeletedCount(1000),
        Message::TasksNotFoundForDate("f0".to_string()),
        Message::TasksNotFoundForDate(String::new()),
        Message::TasksNotFoundForDate("  f0 padded  ".to_string()),
        Message::TasksNotFoundForDate("f0-a\nf0-b".to_string()),
        Message::TasksNotFoundSad,
        Message::TasksHeader,
        Message::TasksDiscoverySummary {
            incomplete: 7,
            jira: 7,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 0,
            jira: 7,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 1,
            jira: 7,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 2,
            jira: 7,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 1000,
            jira: 7,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 7,
            jira: 0,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 7,
            jira: 1,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 7,
            jira: 2,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 7,
            jira: 1000,
            plugins: vec![("gitlab".to_string(), 2), ("github".to_string(), 0)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 7,
            jira: 7,
            plugins: vec![],
        },
        Message::TasksDiscoverySummary {
            incomplete: 7,
            jira: 7,
            plugins: vec![("p".to_string(), 1)],
        },
        Message::TasksDiscoverySummary {
            incomplete: 0,
            jira: 0,
            plugins: vec![],
        },
        Message::TasksDiscoverySeparator,
        Message::TasksDiscoverySearchingIncomplete,
        Message::TasksDiscoveryFetchingExternal,
        Message::NoTaskIdsProvided,
        Message::TasksNotFoundForIds(vec![1, 2, 3]),
        Message::TasksNotFoundForIds(vec![]),
        Message::TasksNotFoundForIds(vec![9]),
        Message::TasksToBeDeleted,
        Message::ConfirmDeleteTask,
        Message::ConfirmDeleteTasks(7),
        Message::ConfirmDeleteTasks(0),
        Message::ConfirmDeleteTasks(1),
        Message::ConfirmDeleteTasks(2),
        Message::ConfirmDeleteTasks(1000),
        Message::ConfirmDeleteAllTodayTasks(7),
        Message::ConfirmDeleteAllTodayTasks(0),
        Message::ConfirmDeleteAllTodayTasks(1),
        Message::ConfirmDeleteAllTodayTasks(2),
        Message::ConfirmDeleteAllTodayTasks(1000),
        Message::ConfirmDeleteAllTodayTasksFinal,
        Message::NoTasksForToday,
        Message::TaskNotFoundWithId(7),
        Message::TaskNotFoundWithId(0),
        Message::TaskNotFoundWithId(1),
        Message::TaskNotFoundWithId(-5),
        Message::TaskNotFoundWithId(-1),
        Message::TaskNotFoundWithId(90),
        Message::CurrentTaskState,
        Message::TaskEditPreview,
        Message::ConfirmTaskUpdate,
        Message::NoChangesDetected,
        Message::NoTasksSelected,
        Message::SelectTasksToEdit,
        Message::EditingTask("f0".to_string()),
        Message::EditingTask(String::new()),
        Message::EditingTask("  f0 padded  ".to_string()),
        Message::EditingTask("f0-a\nf0-b".to_string()),
        Message::TaskUpdatedWithName("f0".to_string()),
        Message::TaskUpdatedWithName(String::new()),
        Message::TaskUpdatedWithName("  f0 padded  ".to_string()),
        Message::TaskUpdatedWithName("f0-a\nf0-b".to_string()),
        Message::TaskSkippedNoChanges("f0".to_string()),
        Message::TaskSkippedNoChanges(String::new()),
        Message::TaskSkippedNoChanges("  f0 padded  ".to_string()),
        Message::TaskSkippedNoChanges("f0-a\nf0-b".to_string()),
        Message::TaskEditingCompleted,
        Message::PromptTaskNameEdit,
        Message::PromptTaskCommentEdit,
        Message::PromptTaskCompletenessEdit,
        Message::TaskCompletenessRange,
        Message::WorkdayEnded,
        Message::WorkdayNeverStarted("f0".to_string()),
        Message::WorkdayNeverStarted(String::new()),
        Message::WorkdayNeverStarted("  f0 padded  ".to_string()),
        Message::WorkdayNeverStarted("f0-a\nf0-b".to_string()),
        Message::WorkdayNotFoundForDate("f0".to_string()),
        Message::WorkdayNotFoundForDate(String::new()),
        Message::WorkdayNotFoundForDate("  f0 padded  ".to_string()),
        Message::WorkdayNotFoundForDate("f0-a\nf0-b".to_string()),
        Message::WorkdayCreateFailed,
        Message::WorkdayStarting("f0".to_string()),
        Message::WorkdayStarting(String::new()),
        Message::WorkdayStarting("  f0 padded  ".to_string()),
        Message::WorkdayStarting("f0-a\nf0-b".to_string()),
        Message::WorkdayCouldNotFindAfterFinalizing("f0".to_string()),
        Message::WorkdayCouldNotFindAfterFinalizing(String::new()),
        Message::WorkdayCouldNotFindAfterFinalizing("  f0 padded  ".to_string()),
        Message::WorkdayCouldNotFindAfterFinalizing("f0-a\nf0-b".to_string()),
        Message::ConfigSaved,
        Message::ConfigDeleted("f0".to_string()),
        Message::ConfigDeleted(String::new()),
        Message::ConfigDeleted("  f0 padded  ".to_string()),
        Message::ConfigDeleted("f0-a\nf0-b".to_string()),
        Message::ConfigNothingToDelete("f0".to_string()),
        Message::ConfigNothingToDelete(String::new()),
        Message::ConfigNothingToDelete("  f0 padded  ".to_string()),
        Message::ConfigNothingToDelete("f0-a\nf0-b".to_string()),
        Message::ConfigModuleJira,
        Message::ConfigModuleSiServer,
        Message::ConfigModuleMonitor,
        Message::ConfigModuleProductivity,
        Message::ConfigFileAt("f0".to_string()),
        Message::ConfigFileAt(String::new()),
        Message::ConfigFileAt("  f0 padded  ".to_string()),
        Message::ConfigFileAt("f0-a\nf0-b".to_string()),
        Message::ConfigFileNone("f0".to_string()),
        Message::ConfigFileNone(String::new()),
        Message::ConfigFileNone("  f0 padded  ".to_string()),
        Message::ConfigFileNone("f0-a\nf0-b".to_string()),
        Message::ConfigChanged {
            key: "f0".to_string(),
            value: "f1".to_string(),
            was: "f2".to_string(),
        },
        Message::ConfigChanged {
            key: String::new(),
            value: "f1".to_string(),
            was: "f2".to_string(),
        },
        Message::ConfigChanged {
            key: "  f0 padded  ".to_string(),
            value: "f1".to_string(),
            was: "f2".to_string(),
        },
        Message::ConfigChanged {
            key: "f0-a\nf0-b".to_string(),
            value: "f1".to_string(),
            was: "f2".to_string(),
        },
        Message::ConfigChanged {
            key: "f0".to_string(),
            value: String::new(),
            was: "f2".to_string(),
        },
        Message::ConfigChanged {
            key: "f0".to_string(),
            value: "  f1 padded  ".to_string(),
            was: "f2".to_string(),
        },
        Message::ConfigChanged {
            key: "f0".to_string(),
            value: "f1-a\nf1-b".to_string(),
            was: "f2".to_string(),
        },
        Message::ConfigChanged {
            key: "f0".to_string(),
            value: "f1".to_string(),
            was: String::new(),
        },
        Message::ConfigChanged {
            key: "f0".to_string(),
            value: "f1".to_string(),
            was: "  f2 padded  ".to_string(),
        },
        Message::ConfigChanged {
            key: "f0".to_string(),
            value: "f1".to_string(),
            was: "f2-a\nf2-b".to_string(),
        },
        Message::ConfigChanged {
            key: String::new(),
            value: String::new(),
            was: String::new(),
        },
        Message::ConfigUnchanged {
            key: "f0".to_string(),
            value: "f1".to_string(),
        },
        Message::ConfigUnchanged {
            key: String::new(),
            value: "f1".to_string(),
        },
        Message::ConfigUnchanged {
            key: "  f0 padded  ".to_string(),
            value: "f1".to_string(),
        },
        Message::ConfigUnchanged {
            key: "f0-a\nf0-b".to_string(),
            value: "f1".to_string(),
        },
        Message::ConfigUnchanged {
            key: "f0".to_string(),
            value: String::new(),
        },
        Message::ConfigUnchanged {
            key: "f0".to_string(),
            value: "  f1 padded  ".to_string(),
        },
        Message::ConfigUnchanged {
            key: "f0".to_string(),
            value: "f1-a\nf1-b".to_string(),
        },
        Message::ConfigUnchanged {
            key: String::new(),
            value: String::new(),
        },
        Message::ConfigBackToDefault {
            key: "f0".to_string(),
            value: "f1".to_string(),
        },
        Message::ConfigBackToDefault {
            key: String::new(),
            value: "f1".to_string(),
        },
        Message::ConfigBackToDefault {
            key: "  f0 padded  ".to_string(),
            value: "f1".to_string(),
        },
        Message::ConfigBackToDefault {
            key: "f0-a\nf0-b".to_string(),
            value: "f1".to_string(),
        },
        Message::ConfigBackToDefault {
            key: "f0".to_string(),
            value: String::new(),
        },
        Message::ConfigBackToDefault {
            key: "f0".to_string(),
            value: "  f1 padded  ".to_string(),
        },
        Message::ConfigBackToDefault {
            key: "f0".to_string(),
            value: "f1-a\nf1-b".to_string(),
        },
        Message::ConfigBackToDefault {
            key: String::new(),
            value: String::new(),
        },
        Message::ConfigRemoved("f0".to_string()),
        Message::ConfigRemoved(String::new()),
        Message::ConfigRemoved("  f0 padded  ".to_string()),
        Message::ConfigRemoved("f0-a\nf0-b".to_string()),
        Message::ConfigWasNotSet("f0".to_string()),
        Message::ConfigWasNotSet(String::new()),
        Message::ConfigWasNotSet("  f0 padded  ".to_string()),
        Message::ConfigWasNotSet("f0-a\nf0-b".to_string()),
        Message::ConfigTidied("f0".to_string()),
        Message::ConfigTidied(String::new()),
        Message::ConfigTidied("  f0 padded  ".to_string()),
        Message::ConfigTidied("f0-a\nf0-b".to_string()),
        Message::ConfigOtherProblems(7),
        Message::ConfigOtherProblems(0),
        Message::ConfigOtherProblems(1),
        Message::ConfigOtherProblems(2),
        Message::ConfigOtherProblems(1000),
        Message::ConfigHasProblems(7),
        Message::ConfigHasProblems(0),
        Message::ConfigHasProblems(1),
        Message::ConfigHasProblems(2),
        Message::ConfigHasProblems(1000),
        Message::ConfigNotSet("f0".to_string()),
        Message::ConfigNotSet(String::new()),
        Message::ConfigNotSet("  f0 padded  ".to_string()),
        Message::ConfigNotSet("f0-a\nf0-b".to_string()),
        Message::ConfigProblem("f0".to_string()),
        Message::ConfigProblem(String::new()),
        Message::ConfigProblem("  f0 padded  ".to_string()),
        Message::ConfigProblem("f0-a\nf0-b".to_string()),
        Message::ConfigNotice("f0".to_string()),
        Message::ConfigNotice(String::new()),
        Message::ConfigNotice("  f0 padded  ".to_string()),
        Message::ConfigNotice("f0-a\nf0-b".to_string()),
        Message::ConfigValid("f0".to_string()),
        Message::ConfigValid(String::new()),
        Message::ConfigValid("  f0 padded  ".to_string()),
        Message::ConfigValid("f0-a\nf0-b".to_string()),
        Message::ConfigProblemCount(7),
        Message::ConfigProblemCount(0),
        Message::ConfigProblemCount(1),
        Message::ConfigProblemCount(2),
        Message::ConfigProblemCount(1000),
        Message::ConfigInboxStartsJiraPoll,
        Message::ConfigModuleTaskDiscovery,
        Message::ConfigModuleJiraInbox,
        Message::TaskDiscoveryIgnoreListHeader,
        Message::TaskDiscoveryIgnoreListEmpty,
        Message::TaskDiscoveryIgnoreNameAdded("f0".to_string()),
        Message::TaskDiscoveryIgnoreNameAdded(String::new()),
        Message::TaskDiscoveryIgnoreNameAdded("  f0 padded  ".to_string()),
        Message::TaskDiscoveryIgnoreNameAdded("f0-a\nf0-b".to_string()),
        Message::TaskDiscoveryIgnoreNameExists("f0".to_string()),
        Message::TaskDiscoveryIgnoreNameExists(String::new()),
        Message::TaskDiscoveryIgnoreNameExists("  f0 padded  ".to_string()),
        Message::TaskDiscoveryIgnoreNameExists("f0-a\nf0-b".to_string()),
        Message::TaskDiscoveryIgnoreNamesAdded(7),
        Message::TaskDiscoveryIgnoreNamesAdded(0),
        Message::TaskDiscoveryIgnoreNamesAdded(1),
        Message::TaskDiscoveryIgnoreNamesAdded(2),
        Message::TaskDiscoveryIgnoreNamesAdded(1000),
        Message::DailyReportSent("f0".to_string()),
        Message::DailyReportSent(String::new()),
        Message::DailyReportSent("  f0 padded  ".to_string()),
        Message::DailyReportSent("f0-a\nf0-b".to_string()),
        Message::MonthlyReportSent("f0".to_string()),
        Message::MonthlyReportSent(String::new()),
        Message::MonthlyReportSent("  f0 padded  ".to_string()),
        Message::MonthlyReportSent("f0-a\nf0-b".to_string()),
        Message::MonthlyReportTriggered,
        Message::ReportSendFailed("f0".to_string()),
        Message::ReportSendFailed(String::new()),
        Message::ReportSendFailed("  f0 padded  ".to_string()),
        Message::ReportSendFailed("f0-a\nf0-b".to_string()),
        Message::MonthlyReportSendFailed("f0".to_string()),
        Message::MonthlyReportSendFailed(String::new()),
        Message::MonthlyReportSendFailed("  f0 padded  ".to_string()),
        Message::MonthlyReportSendFailed("f0-a\nf0-b".to_string()),
        Message::ReportHeader("f0".to_string()),
        Message::ReportHeader(String::new()),
        Message::ReportHeader("  f0 padded  ".to_string()),
        Message::ReportHeader("f0-a\nf0-b".to_string()),
        Message::WorkingHoursForMonth("f0".to_string()),
        Message::WorkingHoursForMonth(String::new()),
        Message::WorkingHoursForMonth("  f0 padded  ".to_string()),
        Message::WorkingHoursForMonth("f0-a\nf0-b".to_string()),
        Message::ReportPayloadHeading {
            url: "f0".to_string(),
            date: "f1".to_string(),
        },
        Message::ReportPayloadHeading {
            url: String::new(),
            date: "f1".to_string(),
        },
        Message::ReportPayloadHeading {
            url: "  f0 padded  ".to_string(),
            date: "f1".to_string(),
        },
        Message::ReportPayloadHeading {
            url: "f0-a\nf0-b".to_string(),
            date: "f1".to_string(),
        },
        Message::ReportPayloadHeading {
            url: "f0".to_string(),
            date: String::new(),
        },
        Message::ReportPayloadHeading {
            url: "f0".to_string(),
            date: "  f1 padded  ".to_string(),
        },
        Message::ReportPayloadHeading {
            url: "f0".to_string(),
            date: "f1-a\nf1-b".to_string(),
        },
        Message::ReportPayloadHeading {
            url: String::new(),
            date: String::new(),
        },
        Message::StatusNothingToSay,
        Message::StandupNothingRecorded("f0".to_string()),
        Message::StandupNothingRecorded(String::new()),
        Message::StandupNothingRecorded("  f0 padded  ".to_string()),
        Message::StandupNothingRecorded("f0-a\nf0-b".to_string()),
        Message::StandupPlaced {
            period: "f0".to_string(),
            path: "f1".to_string(),
            replaced: true,
        },
        Message::StandupPlaced {
            period: String::new(),
            path: "f1".to_string(),
            replaced: true,
        },
        Message::StandupPlaced {
            period: "  f0 padded  ".to_string(),
            path: "f1".to_string(),
            replaced: true,
        },
        Message::StandupPlaced {
            period: "f0-a\nf0-b".to_string(),
            path: "f1".to_string(),
            replaced: true,
        },
        Message::StandupPlaced {
            period: "f0".to_string(),
            path: String::new(),
            replaced: true,
        },
        Message::StandupPlaced {
            period: "f0".to_string(),
            path: "  f1 padded  ".to_string(),
            replaced: true,
        },
        Message::StandupPlaced {
            period: "f0".to_string(),
            path: "f1-a\nf1-b".to_string(),
            replaced: true,
        },
        Message::StandupPlaced {
            period: "f0".to_string(),
            path: "f1".to_string(),
            replaced: false,
        },
        Message::StandupPlaced {
            period: String::new(),
            path: String::new(),
            replaced: false,
        },
        Message::StandupNoFolder("f0".to_string()),
        Message::StandupNoFolder(String::new()),
        Message::StandupNoFolder("  f0 padded  ".to_string()),
        Message::StandupNoFolder("f0-a\nf0-b".to_string()),
        Message::ExportingData("f0".to_string(), "f1".to_string()),
        Message::ExportingData(String::new(), "f1".to_string()),
        Message::ExportingData("  f0 padded  ".to_string(), "f1".to_string()),
        Message::ExportingData("f0-a\nf0-b".to_string(), "f1".to_string()),
        Message::ExportingData("f0".to_string(), String::new()),
        Message::ExportingData("f0".to_string(), "  f1 padded  ".to_string()),
        Message::ExportingData("f0".to_string(), "f1-a\nf1-b".to_string()),
        Message::ExportingData(String::new(), String::new()),
        Message::ExportCompleted("f0".to_string()),
        Message::ExportCompleted(String::new()),
        Message::ExportCompleted("  f0 padded  ".to_string()),
        Message::ExportCompleted("f0-a\nf0-b".to_string()),
        Message::ExportingAllData,
        Message::TemplateCreated("f0".to_string()),
        Message::TemplateCreated(String::new()),
        Message::TemplateCreated("  f0 padded  ".to_string()),
        Message::TemplateCreated("f0-a\nf0-b".to_string()),
        Message::TemplateUpdated("f0".to_string()),
        Message::TemplateUpdated(String::new()),
        Message::TemplateUpdated("  f0 padded  ".to_string()),
        Message::TemplateUpdated("f0-a\nf0-b".to_string()),
        Message::TemplateDeleted("f0".to_string()),
        Message::TemplateDeleted(String::new()),
        Message::TemplateDeleted("  f0 padded  ".to_string()),
        Message::TemplateDeleted("f0-a\nf0-b".to_string()),
        Message::TemplateNotFound("f0".to_string()),
        Message::TemplateNotFound(String::new()),
        Message::TemplateNotFound("  f0 padded  ".to_string()),
        Message::TemplateNotFound("f0-a\nf0-b".to_string()),
        Message::TemplateAlreadyExists("f0".to_string()),
        Message::TemplateAlreadyExists(String::new()),
        Message::TemplateAlreadyExists("  f0 padded  ".to_string()),
        Message::TemplateAlreadyExists("f0-a\nf0-b".to_string()),
        Message::TemplateCreateFailed,
        Message::NoTemplatesFound,
        Message::TemplateListHeader,
        Message::SelectTemplateToEdit,
        Message::SelectTemplateToDelete,
        Message::ConfirmDeleteTemplate("f0".to_string()),
        Message::ConfirmDeleteTemplate(String::new()),
        Message::ConfirmDeleteTemplate("  f0 padded  ".to_string()),
        Message::ConfirmDeleteTemplate("f0-a\nf0-b".to_string()),
        Message::EditingTemplate("f0".to_string()),
        Message::EditingTemplate(String::new()),
        Message::EditingTemplate("  f0 padded  ".to_string()),
        Message::EditingTemplate("f0-a\nf0-b".to_string()),
        Message::NoTemplatesMatchingQuery("f0".to_string()),
        Message::NoTemplatesMatchingQuery(String::new()),
        Message::NoTemplatesMatchingQuery("  f0 padded  ".to_string()),
        Message::NoTemplatesMatchingQuery("f0-a\nf0-b".to_string()),
        Message::TemplateSearchResults("f0".to_string()),
        Message::TemplateSearchResults(String::new()),
        Message::TemplateSearchResults("  f0 padded  ".to_string()),
        Message::TemplateSearchResults("f0-a\nf0-b".to_string()),
        Message::SelectTemplateAction,
        Message::PromptTemplateName,
        Message::PromptTemplateTaskName,
        Message::PromptTemplateComment,
        Message::PromptTemplateCompleteness,
        Message::CreatingTaskFromTemplate("f0".to_string()),
        Message::CreatingTaskFromTemplate(String::new()),
        Message::CreatingTaskFromTemplate("  f0 padded  ".to_string()),
        Message::CreatingTaskFromTemplate("f0-a\nf0-b".to_string()),
        Message::SelectTemplate,
        Message::CreateTemplateFirst,
        Message::TagCreated("f0".to_string()),
        Message::TagCreated(String::new()),
        Message::TagCreated("  f0 padded  ".to_string()),
        Message::TagCreated("f0-a\nf0-b".to_string()),
        Message::TagUpdated("f0".to_string()),
        Message::TagUpdated(String::new()),
        Message::TagUpdated("  f0 padded  ".to_string()),
        Message::TagUpdated("f0-a\nf0-b".to_string()),
        Message::TagDeleted("f0".to_string()),
        Message::TagDeleted(String::new()),
        Message::TagDeleted("  f0 padded  ".to_string()),
        Message::TagDeleted("f0-a\nf0-b".to_string()),
        Message::TagNotFound("f0".to_string()),
        Message::TagNotFound(String::new()),
        Message::TagNotFound("  f0 padded  ".to_string()),
        Message::TagNotFound("f0-a\nf0-b".to_string()),
        Message::TagAlreadyExists("f0".to_string()),
        Message::TagAlreadyExists(String::new()),
        Message::TagAlreadyExists("  f0 padded  ".to_string()),
        Message::TagAlreadyExists("f0-a\nf0-b".to_string()),
        Message::NoTagsFound,
        Message::TagListHeader,
        Message::EditingTag("f0".to_string()),
        Message::EditingTag(String::new()),
        Message::EditingTag("  f0 padded  ".to_string()),
        Message::EditingTag("f0-a\nf0-b".to_string()),
        Message::SelectTagAction,
        Message::SelectTagToEdit,
        Message::SelectTagToDelete,
        Message::ConfirmDeleteTag("f0".to_string()),
        Message::ConfirmDeleteTag(String::new()),
        Message::ConfirmDeleteTag("  f0 padded  ".to_string()),
        Message::ConfirmDeleteTag("f0-a\nf0-b".to_string()),
        Message::ConfirmDeleteTagWithTasks("f0".to_string(), 7),
        Message::ConfirmDeleteTagWithTasks(String::new(), 7),
        Message::ConfirmDeleteTagWithTasks("  f0 padded  ".to_string(), 7),
        Message::ConfirmDeleteTagWithTasks("f0-a\nf0-b".to_string(), 7),
        Message::ConfirmDeleteTagWithTasks("f0".to_string(), 0),
        Message::ConfirmDeleteTagWithTasks("f0".to_string(), 1),
        Message::ConfirmDeleteTagWithTasks("f0".to_string(), 2),
        Message::ConfirmDeleteTagWithTasks("f0".to_string(), 1000),
        Message::ConfirmDeleteTagWithTasks(String::new(), 0),
        Message::PromptTagName,
        Message::PromptTagColor,
        Message::NoTasksWithTag("f0".to_string()),
        Message::NoTasksWithTag(String::new()),
        Message::NoTasksWithTag("  f0 padded  ".to_string()),
        Message::NoTasksWithTag("f0-a\nf0-b".to_string()),
        Message::TasksWithTag("f0".to_string()),
        Message::TasksWithTag(String::new()),
        Message::TasksWithTag("  f0 padded  ".to_string()),
        Message::TasksWithTag("f0-a\nf0-b".to_string()),
        Message::TagsAddedToTask("f0".to_string()),
        Message::TagsAddedToTask(String::new()),
        Message::TagsAddedToTask("  f0 padded  ".to_string()),
        Message::TagsAddedToTask("f0-a\nf0-b".to_string()),
        Message::PromptMinWorkInterval,
        Message::WorkdayUpdateFailed,
        Message::PausesTitle("f0".to_string()),
        Message::PausesTitle(String::new()),
        Message::PausesTitle("  f0 padded  ".to_string()),
        Message::PausesTitle("f0-a\nf0-b".to_string()),
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 7,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 0,
            poll_interval: 7,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 1,
            poll_interval: 7,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 2,
            poll_interval: 7,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 1000,
            poll_interval: 7,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 0,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 1,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 2,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 1000,
            activity_threshold: 7,
        },
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 7,
            activity_threshold: 0,
        },
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 7,
            activity_threshold: 1,
        },
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 7,
            activity_threshold: 2,
        },
        Message::MonitorStarted {
            pause_threshold: 7,
            poll_interval: 7,
            activity_threshold: 1000,
        },
        Message::MonitorStarted {
            pause_threshold: 0,
            poll_interval: 0,
            activity_threshold: 0,
        },
        Message::MonitorExitedNormally,
        Message::MonitorShuttingDown,
        Message::PauseStarted,
        Message::PauseEnded,
        Message::WatcherStarted(7),
        Message::WatcherStarted(0),
        Message::WatcherStarted(1),
        Message::WatcherStarted(2),
        Message::WatcherStarted(1000),
        Message::WatcherStopped(7),
        Message::WatcherStopped(0),
        Message::WatcherStopped(1),
        Message::WatcherStopped(2),
        Message::WatcherStopped(1000),
        Message::WatcherNotRunning,
        Message::WatcherNotRunningPidNotFound,
        Message::WatcherStartingForeground,
        Message::WatcherAlreadyRunning,
        Message::WatcherAlreadyRunningPid("f0".to_string()),
        Message::WatcherAlreadyRunningPid(String::new()),
        Message::WatcherAlreadyRunningPid("  f0 padded  ".to_string()),
        Message::WatcherAlreadyRunningPid("f0-a\nf0-b".to_string()),
        Message::WatcherStoppingExisting("f0".to_string()),
        Message::WatcherStoppingExisting(String::new()),
        Message::WatcherStoppingExisting("  f0 padded  ".to_string()),
        Message::WatcherStoppingExisting("f0-a\nf0-b".to_string()),
        Message::WatcherFailedToStopExisting("f0".to_string()),
        Message::WatcherFailedToStopExisting(String::new()),
        Message::WatcherFailedToStopExisting("  f0 padded  ".to_string()),
        Message::WatcherFailedToStopExisting("f0-a\nf0-b".to_string()),
        Message::WatcherReceivedSigterm,
        Message::WatcherReceivedSigint,
        Message::WatcherReceivedCtrlC,
        Message::WatcherCtrlCListenFailed("f0".to_string()),
        Message::WatcherCtrlCListenFailed(String::new()),
        Message::WatcherCtrlCListenFailed("  f0 padded  ".to_string()),
        Message::WatcherCtrlCListenFailed("f0-a\nf0-b".to_string()),
        Message::WatcherSignalHandlingNotSupported,
        Message::WatcherOffNeverStarted,
        Message::WatcherOffStoppedByHand("f0".to_string()),
        Message::WatcherOffStoppedByHand(String::new()),
        Message::WatcherOffStoppedByHand("  f0 padded  ".to_string()),
        Message::WatcherOffStoppedByHand("f0-a\nf0-b".to_string()),
        Message::WatcherOffCrashed("f0".to_string()),
        Message::WatcherOffCrashed(String::new()),
        Message::WatcherOffCrashed("  f0 padded  ".to_string()),
        Message::WatcherOffCrashed("f0-a\nf0-b".to_string()),
        Message::WatcherOff,
        Message::DaemonModeNotSupported,
        Message::DoctorChecking,
        Message::DoctorAllGood,
        Message::DoctorWarnings(7),
        Message::DoctorWarnings(0),
        Message::DoctorWarnings(1),
        Message::DoctorWarnings(2),
        Message::DoctorWarnings(1000),
        Message::DoctorProblems(7),
        Message::DoctorProblems(0),
        Message::DoctorProblems(1),
        Message::DoctorProblems(2),
        Message::DoctorProblems(1000),
        Message::FailedToGetCurrentExecutable,
        Message::UpdateAvailable {
            app_name: "f0".to_string(),
            latest: "f1".to_string(),
            command: "f2".to_string(),
        },
        Message::UpdateAvailable {
            app_name: String::new(),
            latest: "f1".to_string(),
            command: "f2".to_string(),
        },
        Message::UpdateAvailable {
            app_name: "  f0 padded  ".to_string(),
            latest: "f1".to_string(),
            command: "f2".to_string(),
        },
        Message::UpdateAvailable {
            app_name: "f0-a\nf0-b".to_string(),
            latest: "f1".to_string(),
            command: "f2".to_string(),
        },
        Message::UpdateAvailable {
            app_name: "f0".to_string(),
            latest: String::new(),
            command: "f2".to_string(),
        },
        Message::UpdateAvailable {
            app_name: "f0".to_string(),
            latest: "  f1 padded  ".to_string(),
            command: "f2".to_string(),
        },
        Message::UpdateAvailable {
            app_name: "f0".to_string(),
            latest: "f1-a\nf1-b".to_string(),
            command: "f2".to_string(),
        },
        Message::UpdateAvailable {
            app_name: "f0".to_string(),
            latest: "f1".to_string(),
            command: String::new(),
        },
        Message::UpdateAvailable {
            app_name: "f0".to_string(),
            latest: "f1".to_string(),
            command: "  f2 padded  ".to_string(),
        },
        Message::UpdateAvailable {
            app_name: "f0".to_string(),
            latest: "f1".to_string(),
            command: "f2-a\nf2-b".to_string(),
        },
        Message::UpdateAvailable {
            app_name: String::new(),
            latest: String::new(),
            command: String::new(),
        },
        Message::UpdateManagedBy {
            manager: "f0".to_string(),
            command: "f1".to_string(),
        },
        Message::UpdateManagedBy {
            manager: String::new(),
            command: "f1".to_string(),
        },
        Message::UpdateManagedBy {
            manager: "  f0 padded  ".to_string(),
            command: "f1".to_string(),
        },
        Message::UpdateManagedBy {
            manager: "f0-a\nf0-b".to_string(),
            command: "f1".to_string(),
        },
        Message::UpdateManagedBy {
            manager: "f0".to_string(),
            command: String::new(),
        },
        Message::UpdateManagedBy {
            manager: "f0".to_string(),
            command: "  f1 padded  ".to_string(),
        },
        Message::UpdateManagedBy {
            manager: "f0".to_string(),
            command: "f1-a\nf1-b".to_string(),
        },
        Message::UpdateManagedBy {
            manager: String::new(),
            command: String::new(),
        },
        Message::UpdateCompleted {
            app_name: "f0".to_string(),
            version: "f1".to_string(),
        },
        Message::UpdateCompleted {
            app_name: String::new(),
            version: "f1".to_string(),
        },
        Message::UpdateCompleted {
            app_name: "  f0 padded  ".to_string(),
            version: "f1".to_string(),
        },
        Message::UpdateCompleted {
            app_name: "f0-a\nf0-b".to_string(),
            version: "f1".to_string(),
        },
        Message::UpdateCompleted {
            app_name: "f0".to_string(),
            version: String::new(),
        },
        Message::UpdateCompleted {
            app_name: "f0".to_string(),
            version: "  f1 padded  ".to_string(),
        },
        Message::UpdateCompleted {
            app_name: "f0".to_string(),
            version: "f1-a\nf1-b".to_string(),
        },
        Message::UpdateCompleted {
            app_name: String::new(),
            version: String::new(),
        },
        Message::NoUpdateRequired,
        Message::UpdateBoxCompleted("f0".to_string()),
        Message::UpdateBoxCompleted(String::new()),
        Message::UpdateBoxCompleted("  f0 padded  ".to_string()),
        Message::UpdateBoxCompleted("f0-a\nf0-b".to_string()),
        Message::UpdateDownloadUrlNotSet,
        Message::UpdateLatestTagNotFound("f0".to_string()),
        Message::UpdateLatestTagNotFound(String::new()),
        Message::UpdateLatestTagNotFound("  f0 padded  ".to_string()),
        Message::UpdateLatestTagNotFound("f0-a\nf0-b".to_string()),
        Message::WatcherStoppingForUpdate,
        Message::WatcherRestartingAfterUpdate,
        Message::WatcherStoppingForConfig,
        Message::WatcherRestartingAfterConfig,
        Message::WatcherRestarted,
        Message::WatcherRestartFailed { error: "f0".to_string() },
        Message::WatcherRestartFailed { error: String::new() },
        Message::WatcherRestartFailed {
            error: "  f0 padded  ".to_string(),
        },
        Message::WatcherRestartFailed {
            error: "f0-a\nf0-b".to_string(),
        },
        Message::UpdateBinaryNotFoundInArchive,
        Message::WrongPassword(7),
        Message::WrongPassword(0),
        Message::WrongPassword(1),
        Message::WrongPassword(-5),
        Message::WrongPassword(-1),
        Message::WrongPassword(90),
        Message::JiraFetchFailed("f0".to_string()),
        Message::JiraFetchFailed(String::new()),
        Message::JiraFetchFailed("  f0 padded  ".to_string()),
        Message::JiraFetchFailed("f0-a\nf0-b".to_string()),
        Message::SiServerConfigNotFound,
        Message::SiServerSessionFailed("f0".to_string()),
        Message::SiServerSessionFailed(String::new()),
        Message::SiServerSessionFailed("  f0 padded  ".to_string()),
        Message::SiServerSessionFailed("f0-a\nf0-b".to_string()),
        Message::SiServerRestDatesFailed("f0".to_string()),
        Message::SiServerRestDatesFailed(String::new()),
        Message::SiServerRestDatesFailed("  f0 padded  ".to_string()),
        Message::SiServerRestDatesFailed("f0-a\nf0-b".to_string()),
        Message::SiServerRestDatesParsingFailed("f0".to_string()),
        Message::SiServerRestDatesParsingFailed(String::new()),
        Message::SiServerRestDatesParsingFailed("  f0 padded  ".to_string()),
        Message::SiServerRestDatesParsingFailed("f0-a\nf0-b".to_string()),
        Message::KaslServerReached {
            url: "f0".to_string(),
            version: "f1".to_string(),
        },
        Message::KaslServerReached {
            url: String::new(),
            version: "f1".to_string(),
        },
        Message::KaslServerReached {
            url: "  f0 padded  ".to_string(),
            version: "f1".to_string(),
        },
        Message::KaslServerReached {
            url: "f0-a\nf0-b".to_string(),
            version: "f1".to_string(),
        },
        Message::KaslServerReached {
            url: "f0".to_string(),
            version: String::new(),
        },
        Message::KaslServerReached {
            url: "f0".to_string(),
            version: "  f1 padded  ".to_string(),
        },
        Message::KaslServerReached {
            url: "f0".to_string(),
            version: "f1-a\nf1-b".to_string(),
        },
        Message::KaslServerReached {
            url: String::new(),
            version: String::new(),
        },
        Message::KaslServerConnected {
            user_name: "f0".to_string(),
            agent_name: "f1".to_string(),
        },
        Message::KaslServerConnected {
            user_name: String::new(),
            agent_name: "f1".to_string(),
        },
        Message::KaslServerConnected {
            user_name: "  f0 padded  ".to_string(),
            agent_name: "f1".to_string(),
        },
        Message::KaslServerConnected {
            user_name: "f0-a\nf0-b".to_string(),
            agent_name: "f1".to_string(),
        },
        Message::KaslServerConnected {
            user_name: "f0".to_string(),
            agent_name: String::new(),
        },
        Message::KaslServerConnected {
            user_name: "f0".to_string(),
            agent_name: "  f1 padded  ".to_string(),
        },
        Message::KaslServerConnected {
            user_name: "f0".to_string(),
            agent_name: "f1-a\nf1-b".to_string(),
        },
        Message::KaslServerConnected {
            user_name: String::new(),
            agent_name: String::new(),
        },
        Message::KaslServerConfigured("f0".to_string()),
        Message::KaslServerConfigured(String::new()),
        Message::KaslServerConfigured("  f0 padded  ".to_string()),
        Message::KaslServerConfigured("f0-a\nf0-b".to_string()),
        Message::KaslServerDatabaseUnhealthy("f0".to_string()),
        Message::KaslServerDatabaseUnhealthy(String::new()),
        Message::KaslServerDatabaseUnhealthy("  f0 padded  ".to_string()),
        Message::KaslServerDatabaseUnhealthy("f0-a\nf0-b".to_string()),
        Message::KaslServerUnreachable("f0".to_string()),
        Message::KaslServerUnreachable(String::new()),
        Message::KaslServerUnreachable("  f0 padded  ".to_string()),
        Message::KaslServerUnreachable("f0-a\nf0-b".to_string()),
        Message::KaslServerTokenRejected("f0".to_string()),
        Message::KaslServerTokenRejected(String::new()),
        Message::KaslServerTokenRejected("  f0 padded  ".to_string()),
        Message::KaslServerTokenRejected("f0-a\nf0-b".to_string()),
        Message::KaslServerUrlNeedsScheme("f0".to_string()),
        Message::KaslServerUrlNeedsScheme(String::new()),
        Message::KaslServerUrlNeedsScheme("  f0 padded  ".to_string()),
        Message::KaslServerUrlNeedsScheme("f0-a\nf0-b".to_string()),
        Message::KaslServerTokenEmpty,
        Message::KaslServerTokenMissing,
        Message::KaslServerTokenNotRemoved("f0".to_string()),
        Message::KaslServerTokenNotRemoved(String::new()),
        Message::KaslServerTokenNotRemoved("  f0 padded  ".to_string()),
        Message::KaslServerTokenNotRemoved("f0-a\nf0-b".to_string()),
        Message::KaslServerNotConnected,
        Message::KaslServerDisconnected,
        Message::KaslServerNoDayToPush("f0".to_string()),
        Message::KaslServerNoDayToPush(String::new()),
        Message::KaslServerNoDayToPush("  f0 padded  ".to_string()),
        Message::KaslServerNoDayToPush("f0-a\nf0-b".to_string()),
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 7,
            tasks: 7,
        },
        Message::KaslServerDayPushed {
            date: String::new(),
            pauses: 7,
            tasks: 7,
        },
        Message::KaslServerDayPushed {
            date: "  f0 padded  ".to_string(),
            pauses: 7,
            tasks: 7,
        },
        Message::KaslServerDayPushed {
            date: "f0-a\nf0-b".to_string(),
            pauses: 7,
            tasks: 7,
        },
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 0,
            tasks: 7,
        },
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 1,
            tasks: 7,
        },
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 2,
            tasks: 7,
        },
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 1000,
            tasks: 7,
        },
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 7,
            tasks: 0,
        },
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 7,
            tasks: 1,
        },
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 7,
            tasks: 2,
        },
        Message::KaslServerDayPushed {
            date: "f0".to_string(),
            pauses: 7,
            tasks: 1000,
        },
        Message::KaslServerDayPushed {
            date: String::new(),
            pauses: 0,
            tasks: 0,
        },
        Message::KaslServerTasksDeleted(7),
        Message::KaslServerTasksDeleted(0),
        Message::KaslServerTasksDeleted(1),
        Message::KaslServerTasksDeleted(2),
        Message::KaslServerTasksDeleted(1000),
        Message::KaslServerPushRejected("f0".to_string()),
        Message::KaslServerPushRejected(String::new()),
        Message::KaslServerPushRejected("  f0 padded  ".to_string()),
        Message::KaslServerPushRejected("f0-a\nf0-b".to_string()),
        Message::KaslServerPushTokenRejected("f0".to_string()),
        Message::KaslServerPushTokenRejected(String::new()),
        Message::KaslServerPushTokenRejected("  f0 padded  ".to_string()),
        Message::KaslServerPushTokenRejected("f0-a\nf0-b".to_string()),
        Message::KaslServerPushRetryable("f0".to_string()),
        Message::KaslServerPushRetryable(String::new()),
        Message::KaslServerPushRetryable("  f0 padded  ".to_string()),
        Message::KaslServerPushRetryable("f0-a\nf0-b".to_string()),
        Message::KaslServerDayQueued("f0".to_string()),
        Message::KaslServerDayQueued(String::new()),
        Message::KaslServerDayQueued("  f0 padded  ".to_string()),
        Message::KaslServerDayQueued("f0-a\nf0-b".to_string()),
        Message::KaslServerQueueEmpty,
        Message::KaslServerQueueOwed(7),
        Message::KaslServerQueueOwed(0),
        Message::KaslServerQueueOwed(1),
        Message::KaslServerQueueOwed(-5),
        Message::KaslServerQueueOwed(-1),
        Message::KaslServerQueueOwed(90),
        Message::KaslServerQueueEntry {
            date: "f0".to_string(),
            attempts: 7,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: String::new(),
            attempts: 7,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: "  f0 padded  ".to_string(),
            attempts: 7,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: "f0-a\nf0-b".to_string(),
            attempts: 7,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: "f0".to_string(),
            attempts: 0,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: "f0".to_string(),
            attempts: 1,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: "f0".to_string(),
            attempts: -5,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: "f0".to_string(),
            attempts: -1,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: "f0".to_string(),
            attempts: 90,
            last_error: Some("f2".to_string()),
        },
        Message::KaslServerQueueEntry {
            date: "f0".to_string(),
            attempts: 7,
            last_error: None,
        },
        Message::KaslServerQueueEntry {
            date: "f0".to_string(),
            attempts: 7,
            last_error: Some(String::new()),
        },
        Message::KaslServerQueueEntry {
            date: String::new(),
            attempts: 0,
            last_error: None,
        },
        Message::KaslServerQueueSending(7),
        Message::KaslServerQueueSending(0),
        Message::KaslServerQueueSending(1),
        Message::KaslServerQueueSending(2),
        Message::KaslServerQueueSending(1000),
        Message::KaslServerDayRefused {
            date: "f0".to_string(),
            reason: "f1".to_string(),
        },
        Message::KaslServerDayRefused {
            date: String::new(),
            reason: "f1".to_string(),
        },
        Message::KaslServerDayRefused {
            date: "  f0 padded  ".to_string(),
            reason: "f1".to_string(),
        },
        Message::KaslServerDayRefused {
            date: "f0-a\nf0-b".to_string(),
            reason: "f1".to_string(),
        },
        Message::KaslServerDayRefused {
            date: "f0".to_string(),
            reason: String::new(),
        },
        Message::KaslServerDayRefused {
            date: "f0".to_string(),
            reason: "  f1 padded  ".to_string(),
        },
        Message::KaslServerDayRefused {
            date: "f0".to_string(),
            reason: "f1-a\nf1-b".to_string(),
        },
        Message::KaslServerDayRefused {
            date: String::new(),
            reason: String::new(),
        },
        Message::KaslServerDayDeferred {
            date: "f0".to_string(),
            reason: "f1".to_string(),
        },
        Message::KaslServerDayDeferred {
            date: String::new(),
            reason: "f1".to_string(),
        },
        Message::KaslServerDayDeferred {
            date: "  f0 padded  ".to_string(),
            reason: "f1".to_string(),
        },
        Message::KaslServerDayDeferred {
            date: "f0-a\nf0-b".to_string(),
            reason: "f1".to_string(),
        },
        Message::KaslServerDayDeferred {
            date: "f0".to_string(),
            reason: String::new(),
        },
        Message::KaslServerDayDeferred {
            date: "f0".to_string(),
            reason: "  f1 padded  ".to_string(),
        },
        Message::KaslServerDayDeferred {
            date: "f0".to_string(),
            reason: "f1-a\nf1-b".to_string(),
        },
        Message::KaslServerDayDeferred {
            date: String::new(),
            reason: String::new(),
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 7,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 0,
            refused: 7,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 1,
            refused: 7,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 2,
            refused: 7,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 1000,
            refused: 7,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 0,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 1,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 2,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 1000,
            deferred: 7,
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 7,
            deferred: 0,
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 7,
            deferred: 1,
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 7,
            deferred: 2,
        },
        Message::KaslServerFlushSummary {
            accepted: 7,
            refused: 7,
            deferred: 1000,
        },
        Message::KaslServerFlushSummary {
            accepted: 0,
            refused: 0,
            deferred: 0,
        },
        Message::KaslServerBackfillRange {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillRange {
            from: String::new(),
            to: "f1".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillRange {
            from: "  f0 padded  ".to_string(),
            to: "f1".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillRange {
            from: "f0-a\nf0-b".to_string(),
            to: "f1".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillRange {
            from: "f0".to_string(),
            to: String::new(),
            days: 7,
        },
        Message::KaslServerBackfillRange {
            from: "f0".to_string(),
            to: "  f1 padded  ".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillRange {
            from: "f0".to_string(),
            to: "f1-a\nf1-b".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillRange {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 0,
        },
        Message::KaslServerBackfillRange {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 1,
        },
        Message::KaslServerBackfillRange {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 2,
        },
        Message::KaslServerBackfillRange {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 1000,
        },
        Message::KaslServerBackfillRange {
            from: String::new(),
            to: String::new(),
            days: 0,
        },
        Message::KaslServerBackfillNoDays {
            from: "f0".to_string(),
            to: "f1".to_string(),
        },
        Message::KaslServerBackfillNoDays {
            from: String::new(),
            to: "f1".to_string(),
        },
        Message::KaslServerBackfillNoDays {
            from: "  f0 padded  ".to_string(),
            to: "f1".to_string(),
        },
        Message::KaslServerBackfillNoDays {
            from: "f0-a\nf0-b".to_string(),
            to: "f1".to_string(),
        },
        Message::KaslServerBackfillNoDays {
            from: "f0".to_string(),
            to: String::new(),
        },
        Message::KaslServerBackfillNoDays {
            from: "f0".to_string(),
            to: "  f1 padded  ".to_string(),
        },
        Message::KaslServerBackfillNoDays {
            from: "f0".to_string(),
            to: "f1-a\nf1-b".to_string(),
        },
        Message::KaslServerBackfillNoDays {
            from: String::new(),
            to: String::new(),
        },
        Message::KaslServerBackfillOrderReversed,
        Message::KaslServerBackfillWholeHistory {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillWholeHistory {
            from: String::new(),
            to: "f1".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "  f0 padded  ".to_string(),
            to: "f1".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "f0-a\nf0-b".to_string(),
            to: "f1".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "f0".to_string(),
            to: String::new(),
            days: 7,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "f0".to_string(),
            to: "  f1 padded  ".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "f0".to_string(),
            to: "f1-a\nf1-b".to_string(),
            days: 7,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 0,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 1,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 2,
        },
        Message::KaslServerBackfillWholeHistory {
            from: "f0".to_string(),
            to: "f1".to_string(),
            days: 1000,
        },
        Message::KaslServerBackfillWholeHistory {
            from: String::new(),
            to: String::new(),
            days: 0,
        },
        Message::KaslServerBackfillNothingRecorded,
        Message::KaslServerCompatibility {
            server_version: "f0".to_string(),
            api_version: "f1".to_string(),
        },
        Message::KaslServerCompatibility {
            server_version: String::new(),
            api_version: "f1".to_string(),
        },
        Message::KaslServerCompatibility {
            server_version: "  f0 padded  ".to_string(),
            api_version: "f1".to_string(),
        },
        Message::KaslServerCompatibility {
            server_version: "f0-a\nf0-b".to_string(),
            api_version: "f1".to_string(),
        },
        Message::KaslServerCompatibility {
            server_version: "f0".to_string(),
            api_version: String::new(),
        },
        Message::KaslServerCompatibility {
            server_version: "f0".to_string(),
            api_version: "  f1 padded  ".to_string(),
        },
        Message::KaslServerCompatibility {
            server_version: "f0".to_string(),
            api_version: "f1-a\nf1-b".to_string(),
        },
        Message::KaslServerCompatibility {
            server_version: String::new(),
            api_version: String::new(),
        },
        Message::KaslServerPrivacyHeading("f0".to_string()),
        Message::KaslServerPrivacyHeading(String::new()),
        Message::KaslServerPrivacyHeading("  f0 padded  ".to_string()),
        Message::KaslServerPrivacyHeading("f0-a\nf0-b".to_string()),
        Message::KaslServerPrivacySummary("f0".to_string()),
        Message::KaslServerPrivacySummary(String::new()),
        Message::KaslServerPrivacySummary("  f0 padded  ".to_string()),
        Message::KaslServerPrivacySummary("f0-a\nf0-b".to_string()),
        Message::KaslServerPrivacyStoredHeading,
        Message::KaslServerPrivacyStored {
            what: "f0".to_string(),
            detail: "f1".to_string(),
        },
        Message::KaslServerPrivacyStored {
            what: String::new(),
            detail: "f1".to_string(),
        },
        Message::KaslServerPrivacyStored {
            what: "  f0 padded  ".to_string(),
            detail: "f1".to_string(),
        },
        Message::KaslServerPrivacyStored {
            what: "f0-a\nf0-b".to_string(),
            detail: "f1".to_string(),
        },
        Message::KaslServerPrivacyStored {
            what: "f0".to_string(),
            detail: String::new(),
        },
        Message::KaslServerPrivacyStored {
            what: "f0".to_string(),
            detail: "  f1 padded  ".to_string(),
        },
        Message::KaslServerPrivacyStored {
            what: "f0".to_string(),
            detail: "f1-a\nf1-b".to_string(),
        },
        Message::KaslServerPrivacyStored {
            what: String::new(),
            detail: String::new(),
        },
        Message::KaslServerPrivacyNeverHeading,
        Message::KaslServerPrivacyBullet("f0".to_string()),
        Message::KaslServerPrivacyBullet(String::new()),
        Message::KaslServerPrivacyBullet("  f0 padded  ".to_string()),
        Message::KaslServerPrivacyBullet("f0-a\nf0-b".to_string()),
        Message::KaslServerPrivacyVisibleHeading,
        Message::KaslServerPrivacySentHeading,
        Message::KaslServerPrivacySentNowhere,
        Message::KaslServerPrivacyReadHeading,
        Message::KaslServerPrivacyReadNowhere,
        Message::KaslServerPrivacyElsewhere {
            place: "f0".to_string(),
            whose: "f1".to_string(),
            what: "f2".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: String::new(),
            whose: "f1".to_string(),
            what: "f2".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: "  f0 padded  ".to_string(),
            whose: "f1".to_string(),
            what: "f2".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: "f0-a\nf0-b".to_string(),
            whose: "f1".to_string(),
            what: "f2".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: "f0".to_string(),
            whose: String::new(),
            what: "f2".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: "f0".to_string(),
            whose: "  f1 padded  ".to_string(),
            what: "f2".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: "f0".to_string(),
            whose: "f1-a\nf1-b".to_string(),
            what: "f2".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: "f0".to_string(),
            whose: "f1".to_string(),
            what: String::new(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: "f0".to_string(),
            whose: "f1".to_string(),
            what: "  f2 padded  ".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: "f0".to_string(),
            whose: "f1".to_string(),
            what: "f2-a\nf2-b".to_string(),
        },
        Message::KaslServerPrivacyElsewhere {
            place: String::new(),
            whose: String::new(),
            what: String::new(),
        },
        Message::KaslServerPrivacyNotSaid("f0"),
        Message::KaslServerPrivacyNotSaid(""),
        Message::KaslServerPrivacyRetention("f0".to_string()),
        Message::KaslServerPrivacyRetention(String::new()),
        Message::KaslServerPrivacyRetention("  f0 padded  ".to_string()),
        Message::KaslServerPrivacyRetention("f0-a\nf0-b".to_string()),
        Message::KaslServerPrivacyOnChange("f0".to_string()),
        Message::KaslServerPrivacyOnChange(String::new()),
        Message::KaslServerPrivacyOnChange("  f0 padded  ".to_string()),
        Message::KaslServerPrivacyOnChange("f0-a\nf0-b".to_string()),
        Message::KaslServerPrivacyUpdatedAt("f0".to_string()),
        Message::KaslServerPrivacyUpdatedAt(String::new()),
        Message::KaslServerPrivacyUpdatedAt("  f0 padded  ".to_string()),
        Message::KaslServerPrivacyUpdatedAt("f0-a\nf0-b".to_string()),
        Message::KaslServerPrivacySetByAdmin,
        Message::PulseOff,
        Message::PulseNothingYet,
        Message::PulseLastSent {
            ago: "f0".to_string(),
            state: Some("f1".to_string()),
        },
        Message::PulseLastSent {
            ago: String::new(),
            state: Some("f1".to_string()),
        },
        Message::PulseLastSent {
            ago: "  f0 padded  ".to_string(),
            state: Some("f1".to_string()),
        },
        Message::PulseLastSent {
            ago: "f0-a\nf0-b".to_string(),
            state: Some("f1".to_string()),
        },
        Message::PulseLastSent {
            ago: "f0".to_string(),
            state: None,
        },
        Message::PulseLastSent {
            ago: "f0".to_string(),
            state: Some(String::new()),
        },
        Message::PulseLastSent {
            ago: String::new(),
            state: None,
        },
        Message::PulseFailing {
            ago: "f0".to_string(),
            error: "f1".to_string(),
        },
        Message::PulseFailing {
            ago: String::new(),
            error: "f1".to_string(),
        },
        Message::PulseFailing {
            ago: "  f0 padded  ".to_string(),
            error: "f1".to_string(),
        },
        Message::PulseFailing {
            ago: "f0-a\nf0-b".to_string(),
            error: "f1".to_string(),
        },
        Message::PulseFailing {
            ago: "f0".to_string(),
            error: String::new(),
        },
        Message::PulseFailing {
            ago: "f0".to_string(),
            error: "  f1 padded  ".to_string(),
        },
        Message::PulseFailing {
            ago: "f0".to_string(),
            error: "f1-a\nf1-b".to_string(),
        },
        Message::PulseFailing {
            ago: String::new(),
            error: String::new(),
        },
        Message::PulseLastArrived("f0".to_string()),
        Message::PulseLastArrived(String::new()),
        Message::PulseLastArrived("  f0 padded  ".to_string()),
        Message::PulseLastArrived("f0-a\nf0-b".to_string()),
        Message::PulseSilent("f0".to_string()),
        Message::PulseSilent(String::new()),
        Message::PulseSilent("  f0 padded  ".to_string()),
        Message::PulseSilent("f0-a\nf0-b".to_string()),
        Message::PulseShownOffline("f0".to_string()),
        Message::PulseShownOffline(String::new()),
        Message::PulseShownOffline("  f0 padded  ".to_string()),
        Message::PulseShownOffline("f0-a\nf0-b".to_string()),
        Message::PulseClockSkew(7),
        Message::PulseClockSkew(0),
        Message::PulseClockSkew(1),
        Message::PulseClockSkew(-5),
        Message::PulseClockSkew(-1),
        Message::PulseClockSkew(90),
        Message::PulseEnabled("f0".to_string()),
        Message::PulseEnabled(String::new()),
        Message::PulseEnabled("  f0 padded  ".to_string()),
        Message::PulseEnabled("f0-a\nf0-b".to_string()),
        Message::PulseNoWatcher,
        Message::PulseFirstArrived("f0".to_string()),
        Message::PulseFirstArrived(String::new()),
        Message::PulseFirstArrived("  f0 padded  ".to_string()),
        Message::PulseFirstArrived("f0-a\nf0-b".to_string()),
        Message::PulseFirstFailed("f0".to_string()),
        Message::PulseFirstFailed(String::new()),
        Message::PulseFirstFailed("  f0 padded  ".to_string()),
        Message::PulseFirstFailed("f0-a\nf0-b".to_string()),
        Message::PulseFirstPending,
        Message::PulseDisabled(Some("f0".to_string())),
        Message::PulseDisabled(None),
        Message::PulseDisabled(Some(String::new())),
        Message::PulseAlreadyOff,
        Message::DatabaseOperationFailed {
            operation: "f0".to_string(),
            error: "f1".to_string(),
        },
        Message::DatabaseOperationFailed {
            operation: String::new(),
            error: "f1".to_string(),
        },
        Message::DatabaseOperationFailed {
            operation: "  f0 padded  ".to_string(),
            error: "f1".to_string(),
        },
        Message::DatabaseOperationFailed {
            operation: "f0-a\nf0-b".to_string(),
            error: "f1".to_string(),
        },
        Message::DatabaseOperationFailed {
            operation: "f0".to_string(),
            error: String::new(),
        },
        Message::DatabaseOperationFailed {
            operation: "f0".to_string(),
            error: "  f1 padded  ".to_string(),
        },
        Message::DatabaseOperationFailed {
            operation: "f0".to_string(),
            error: "f1-a\nf1-b".to_string(),
        },
        Message::DatabaseOperationFailed {
            operation: String::new(),
            error: String::new(),
        },
        Message::NoIdSet,
        Message::InvalidPidFileContent,
        Message::PathConfigured,
        Message::PathConfigWarning { error: "f0".to_string() },
        Message::PathConfigWarning { error: String::new() },
        Message::PathConfigWarning {
            error: "  f0 padded  ".to_string(),
        },
        Message::PathConfigWarning {
            error: "f0-a\nf0-b".to_string(),
        },
        Message::PathRegistryQueryError { status: "f0".to_string() },
        Message::PathRegistryQueryError { status: String::new() },
        Message::PathRegistryQueryError {
            status: "  f0 padded  ".to_string(),
        },
        Message::PathRegistryQueryError {
            status: "f0-a\nf0-b".to_string(),
        },
        Message::PathRegistryUpdateError {
            status: "f0".to_string(),
            stderr: "f1".to_string(),
        },
        Message::PathRegistryUpdateError {
            status: String::new(),
            stderr: "f1".to_string(),
        },
        Message::PathRegistryUpdateError {
            status: "  f0 padded  ".to_string(),
            stderr: "f1".to_string(),
        },
        Message::PathRegistryUpdateError {
            status: "f0-a\nf0-b".to_string(),
            stderr: "f1".to_string(),
        },
        Message::PathRegistryUpdateError {
            status: "f0".to_string(),
            stderr: String::new(),
        },
        Message::PathRegistryUpdateError {
            status: "f0".to_string(),
            stderr: "  f1 padded  ".to_string(),
        },
        Message::PathRegistryUpdateError {
            status: "f0".to_string(),
            stderr: "f1-a\nf1-b".to_string(),
        },
        Message::PathRegistryUpdateError {
            status: String::new(),
            stderr: String::new(),
        },
        Message::FailedToJoinPaths,
        Message::FailedToExecuteRegQuery,
        Message::FailedToParseRegOutput,
        Message::FailedToGetPathFromReg,
        Message::FailedToExecuteRegSet,
        Message::FailedToOpenProcess(7),
        Message::FailedToOpenProcess(0),
        Message::FailedToOpenProcess(1),
        Message::FailedToOpenProcess(2),
        Message::FailedToOpenProcess(1000),
        Message::FailedToTerminateProcess(7),
        Message::FailedToTerminateProcess(0),
        Message::FailedToTerminateProcess(1),
        Message::FailedToTerminateProcess(2),
        Message::FailedToTerminateProcess(1000),
        Message::ProcessTerminationNotSupported,
        Message::MonthlyProductivity(42.5),
        Message::MonthlyProductivity(0.0),
        Message::MonthlyProductivity(100.0),
        Message::MonthlyProductivity(3.25),
        Message::MonthlyProductivity(-2.25),
        Message::LowProductivityWarning {
            current: 42.5,
            threshold: 42.5,
        },
        Message::LowProductivityWarning { current: 0.0, threshold: 42.5 },
        Message::LowProductivityWarning {
            current: 100.0,
            threshold: 42.5,
        },
        Message::LowProductivityWarning {
            current: 3.25,
            threshold: 42.5,
        },
        Message::LowProductivityWarning {
            current: -2.25,
            threshold: 42.5,
        },
        Message::LowProductivityWarning { current: 42.5, threshold: 0.0 },
        Message::LowProductivityWarning {
            current: 42.5,
            threshold: 100.0,
        },
        Message::LowProductivityWarning {
            current: 42.5,
            threshold: 3.25,
        },
        Message::LowProductivityWarning {
            current: 42.5,
            threshold: -2.25,
        },
        Message::LowProductivityWarning { current: 0.0, threshold: 0.0 },
        Message::ProductivityTooLowToSend {
            current: 42.5,
            threshold: 42.5,
        },
        Message::ProductivityTooLowToSend { current: 0.0, threshold: 42.5 },
        Message::ProductivityTooLowToSend {
            current: 100.0,
            threshold: 42.5,
        },
        Message::ProductivityTooLowToSend {
            current: 3.25,
            threshold: 42.5,
        },
        Message::ProductivityTooLowToSend {
            current: -2.25,
            threshold: 42.5,
        },
        Message::ProductivityTooLowToSend { current: 42.5, threshold: 0.0 },
        Message::ProductivityTooLowToSend {
            current: 42.5,
            threshold: 100.0,
        },
        Message::ProductivityTooLowToSend {
            current: 42.5,
            threshold: 3.25,
        },
        Message::ProductivityTooLowToSend {
            current: 42.5,
            threshold: -2.25,
        },
        Message::ProductivityTooLowToSend { current: 0.0, threshold: 0.0 },
        Message::ManualPauseCreated {
            start_time: "f0".to_string(),
            end_time: "f1".to_string(),
            duration_minutes: 7,
        },
        Message::ManualPauseCreated {
            start_time: String::new(),
            end_time: "f1".to_string(),
            duration_minutes: 7,
        },
        Message::ManualPauseCreated {
            start_time: "  f0 padded  ".to_string(),
            end_time: "f1".to_string(),
            duration_minutes: 7,
        },
        Message::ManualPauseCreated {
            start_time: "f0-a\nf0-b".to_string(),
            end_time: "f1".to_string(),
            duration_minutes: 7,
        },
        Message::ManualPauseCreated {
            start_time: "f0".to_string(),
            end_time: String::new(),
            duration_minutes: 7,
        },
        Message::ManualPauseCreated {
            start_time: "f0".to_string(),
            end_time: "  f1 padded  ".to_string(),
            duration_minutes: 7,
        },
        Message::ManualPauseCreated {
            start_time: "f0".to_string(),
            end_time: "f1-a\nf1-b".to_string(),
            duration_minutes: 7,
        },
        Message::ManualPauseCreated {
            start_time: "f0".to_string(),
            end_time: "f1".to_string(),
            duration_minutes: 0,
        },
        Message::ManualPauseCreated {
            start_time: "f0".to_string(),
            end_time: "f1".to_string(),
            duration_minutes: 1,
        },
        Message::ManualPauseCreated {
            start_time: "f0".to_string(),
            end_time: "f1".to_string(),
            duration_minutes: 2,
        },
        Message::ManualPauseCreated {
            start_time: "f0".to_string(),
            end_time: "f1".to_string(),
            duration_minutes: 1000,
        },
        Message::ManualPauseCreated {
            start_time: String::new(),
            end_time: String::new(),
            duration_minutes: 0,
        },
        Message::ManualPauseOverlaps {
            start_time: "f0".to_string(),
            end_time: "f1".to_string(),
        },
        Message::ManualPauseOverlaps {
            start_time: String::new(),
            end_time: "f1".to_string(),
        },
        Message::ManualPauseOverlaps {
            start_time: "  f0 padded  ".to_string(),
            end_time: "f1".to_string(),
        },
        Message::ManualPauseOverlaps {
            start_time: "f0-a\nf0-b".to_string(),
            end_time: "f1".to_string(),
        },
        Message::ManualPauseOverlaps {
            start_time: "f0".to_string(),
            end_time: String::new(),
        },
        Message::ManualPauseOverlaps {
            start_time: "f0".to_string(),
            end_time: "  f1 padded  ".to_string(),
        },
        Message::ManualPauseOverlaps {
            start_time: "f0".to_string(),
            end_time: "f1-a\nf1-b".to_string(),
        },
        Message::ManualPauseOverlaps {
            start_time: String::new(),
            end_time: String::new(),
        },
        Message::ManualPauseRemoved(7),
        Message::ManualPauseRemoved(0),
        Message::ManualPauseRemoved(1),
        Message::ManualPauseRemoved(-5),
        Message::ManualPauseRemoved(-1),
        Message::ManualPauseRemoved(90),
        Message::ManualPauseNotFound(7),
        Message::ManualPauseNotFound(0),
        Message::ManualPauseNotFound(1),
        Message::ManualPauseNotFound(-5),
        Message::ManualPauseNotFound(-1),
        Message::ManualPauseNotFound(90),
        Message::UndoNothing(7),
        Message::UndoNothing(0),
        Message::UndoNothing(1),
        Message::UndoNothing(-5),
        Message::UndoNothing(-1),
        Message::UndoNothing(90),
        Message::UndoRestored {
            what: "f0".to_string(),
            command: "f1".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoRestored {
            what: String::new(),
            command: "f1".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoRestored {
            what: "  f0 padded  ".to_string(),
            command: "f1".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoRestored {
            what: "f0-a\nf0-b".to_string(),
            command: "f1".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoRestored {
            what: "f0".to_string(),
            command: String::new(),
            ago: "f2".to_string(),
        },
        Message::UndoRestored {
            what: "f0".to_string(),
            command: "  f1 padded  ".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoRestored {
            what: "f0".to_string(),
            command: "f1-a\nf1-b".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoRestored {
            what: "f0".to_string(),
            command: "f1".to_string(),
            ago: String::new(),
        },
        Message::UndoRestored {
            what: "f0".to_string(),
            command: "f1".to_string(),
            ago: "  f2 padded  ".to_string(),
        },
        Message::UndoRestored {
            what: "f0".to_string(),
            command: "f1".to_string(),
            ago: "f2-a\nf2-b".to_string(),
        },
        Message::UndoRestored {
            what: String::new(),
            command: String::new(),
            ago: String::new(),
        },
        Message::UndoListEntry {
            what: "f0".to_string(),
            command: "f1".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoListEntry {
            what: String::new(),
            command: "f1".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoListEntry {
            what: "  f0 padded  ".to_string(),
            command: "f1".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoListEntry {
            what: "f0-a\nf0-b".to_string(),
            command: "f1".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoListEntry {
            what: "f0".to_string(),
            command: String::new(),
            ago: "f2".to_string(),
        },
        Message::UndoListEntry {
            what: "f0".to_string(),
            command: "  f1 padded  ".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoListEntry {
            what: "f0".to_string(),
            command: "f1-a\nf1-b".to_string(),
            ago: "f2".to_string(),
        },
        Message::UndoListEntry {
            what: "f0".to_string(),
            command: "f1".to_string(),
            ago: String::new(),
        },
        Message::UndoListEntry {
            what: "f0".to_string(),
            command: "f1".to_string(),
            ago: "  f2 padded  ".to_string(),
        },
        Message::UndoListEntry {
            what: "f0".to_string(),
            command: "f1".to_string(),
            ago: "f2-a\nf2-b".to_string(),
        },
        Message::UndoListEntry {
            what: String::new(),
            command: String::new(),
            ago: String::new(),
        },
        Message::UndoItem {
            id: 7,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 0,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 1,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: -5,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: -1,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 90,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 7,
            label: String::new(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 7,
            label: "  f1 padded  ".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 7,
            label: "f1-a\nf1-b".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 7,
            label: "f1".to_string(),
            date: None,
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 7,
            label: "f1".to_string(),
            date: Some(String::new()),
            renumbered_from: Some(5),
        },
        Message::UndoItem {
            id: 7,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: None,
        },
        Message::UndoItem {
            id: 7,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(-3),
        },
        Message::UndoItem {
            id: 7,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(0),
        },
        Message::UndoItem {
            id: 7,
            label: "f1".to_string(),
            date: Some("f2".to_string()),
            renumbered_from: Some(1),
        },
        Message::UndoItem {
            id: 0,
            label: String::new(),
            date: None,
            renumbered_from: None,
        },
        Message::PromptTaskName,
        Message::TaskNameMergedFromPaste,
        Message::PromptTaskComment,
        Message::PromptTaskCompleteness,
        Message::PromptMinPauseDuration,
        Message::PromptPauseThreshold,
        Message::PromptPollInterval,
        Message::PromptActivityThreshold,
        Message::PromptMinProductivityThreshold,
        Message::PromptWorkdayHours,
        Message::PromptMinWorkdayFraction,
        Message::PromptKaslServerUrl,
        Message::PromptKaslServerToken,
        Message::PromptSelectModules,
        Message::PromptSelectTasksToImport,
        Message::PromptSelectTasksToIgnore,
        Message::PromptSelectIgnoreNamesToRemove,
        Message::PromptAddIgnoreName,
        Message::OperationCancelled,
        Message::DeprecatedCommand("f0", "f1"),
        Message::DeprecatedCommand("", "f1"),
        Message::DeprecatedCommand("f0", ""),
        Message::DeprecatedCommand("", ""),
        Message::ErrorSendingEvents("f0".to_string()),
        Message::ErrorSendingEvents(String::new()),
        Message::ErrorSendingEvents("  f0 padded  ".to_string()),
        Message::ErrorSendingEvents("f0-a\nf0-b".to_string()),
        Message::ErrorSendingMonthlyReport("f0".to_string()),
        Message::ErrorSendingMonthlyReport(String::new()),
        Message::ErrorSendingMonthlyReport("  f0 padded  ".to_string()),
        Message::ErrorSendingMonthlyReport("f0-a\nf0-b".to_string()),
        Message::ErrorInRdevListener("f0".to_string()),
        Message::ErrorInRdevListener(String::new()),
        Message::ErrorInRdevListener("  f0 padded  ".to_string()),
        Message::ErrorInRdevListener("f0-a\nf0-b".to_string()),
        Message::ErrorRequestingRestDates("f0".to_string()),
        Message::ErrorRequestingRestDates(String::new()),
        Message::ErrorRequestingRestDates("  f0 padded  ".to_string()),
        Message::ErrorRequestingRestDates("f0-a\nf0-b".to_string()),
        Message::SelectingTask("f0".to_string()),
        Message::SelectingTask(String::new()),
        Message::SelectingTask("  f0 padded  ".to_string()),
        Message::SelectingTask("f0-a\nf0-b".to_string()),
        Message::InboxHasNoSource,
        Message::InboxEmpty,
        Message::InboxListHeader,
        Message::InboxListSliced {
            shown: 7,
            total: 7,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 0,
            total: 7,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 1,
            total: 7,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 2,
            total: 7,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 1000,
            total: 7,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 7,
            total: 0,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 7,
            total: 1,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 7,
            total: 2,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 7,
            total: 1000,
            what: "f2".to_string(),
        },
        Message::InboxListSliced {
            shown: 7,
            total: 7,
            what: String::new(),
        },
        Message::InboxListSliced {
            shown: 7,
            total: 7,
            what: "  f2 padded  ".to_string(),
        },
        Message::InboxListSliced {
            shown: 7,
            total: 7,
            what: "f2-a\nf2-b".to_string(),
        },
        Message::InboxListSliced {
            shown: 0,
            total: 0,
            what: String::new(),
        },
        Message::InboxNoMatch {
            total: 7,
            what: "f1".to_string(),
        },
        Message::InboxNoMatch {
            total: 0,
            what: "f1".to_string(),
        },
        Message::InboxNoMatch {
            total: 1,
            what: "f1".to_string(),
        },
        Message::InboxNoMatch {
            total: 2,
            what: "f1".to_string(),
        },
        Message::InboxNoMatch {
            total: 1000,
            what: "f1".to_string(),
        },
        Message::InboxNoMatch { total: 7, what: String::new() },
        Message::InboxNoMatch {
            total: 7,
            what: "  f1 padded  ".to_string(),
        },
        Message::InboxNoMatch {
            total: 7,
            what: "f1-a\nf1-b".to_string(),
        },
        Message::InboxNoMatch { total: 0, what: String::new() },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: String::new(),
            fetched: 7,
            new_count: 7,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "  f0 padded  ".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0-a\nf0-b".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 0,
            new_count: 7,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 1,
            new_count: 7,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 2,
            new_count: 7,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 1000,
            new_count: 7,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 0,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 1,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 2,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 1000,
            changed: 7,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 0,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 1,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 2,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 1000,
            gone: 7,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 7,
            gone: 0,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 7,
            gone: 1,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 7,
            gone: 2,
        },
        Message::InboxSynced {
            source: "f0".to_string(),
            fetched: 7,
            new_count: 7,
            changed: 7,
            gone: 1000,
        },
        Message::InboxSynced {
            source: String::new(),
            fetched: 0,
            new_count: 0,
            changed: 0,
            gone: 0,
        },
        Message::InboxNewIssues(7),
        Message::InboxNewIssues(0),
        Message::InboxNewIssues(1),
        Message::InboxNewIssues(2),
        Message::InboxNewIssues(1000),
        Message::InboxNotFound("f0".to_string()),
        Message::InboxNotFound(String::new()),
        Message::InboxNotFound("  f0 padded  ".to_string()),
        Message::InboxNotFound("f0-a\nf0-b".to_string()),
        Message::InboxPinned("f0".to_string()),
        Message::InboxPinned(String::new()),
        Message::InboxPinned("  f0 padded  ".to_string()),
        Message::InboxPinned("f0-a\nf0-b".to_string()),
        Message::InboxUnpinned("f0".to_string()),
        Message::InboxUnpinned(String::new()),
        Message::InboxUnpinned("  f0 padded  ".to_string()),
        Message::InboxUnpinned("f0-a\nf0-b".to_string()),
        Message::InboxDismissed("f0".to_string()),
        Message::InboxDismissed(String::new()),
        Message::InboxDismissed("  f0 padded  ".to_string()),
        Message::InboxDismissed("f0-a\nf0-b".to_string()),
        Message::InboxUndismissed("f0".to_string()),
        Message::InboxUndismissed(String::new()),
        Message::InboxUndismissed("  f0 padded  ".to_string()),
        Message::InboxUndismissed("f0-a\nf0-b".to_string()),
        Message::InboxSnoozed("f0".to_string(), "f1".to_string()),
        Message::InboxSnoozed(String::new(), "f1".to_string()),
        Message::InboxSnoozed("  f0 padded  ".to_string(), "f1".to_string()),
        Message::InboxSnoozed("f0-a\nf0-b".to_string(), "f1".to_string()),
        Message::InboxSnoozed("f0".to_string(), String::new()),
        Message::InboxSnoozed("f0".to_string(), "  f1 padded  ".to_string()),
        Message::InboxSnoozed("f0".to_string(), "f1-a\nf1-b".to_string()),
        Message::InboxSnoozed(String::new(), String::new()),
        Message::InboxUnsnoozed("f0".to_string()),
        Message::InboxUnsnoozed(String::new()),
        Message::InboxUnsnoozed("  f0 padded  ".to_string()),
        Message::InboxUnsnoozed("f0-a\nf0-b".to_string()),
        Message::InboxAllSnoozed(7),
        Message::InboxAllSnoozed(0),
        Message::InboxAllSnoozed(1),
        Message::InboxAllSnoozed(-5),
        Message::InboxAllSnoozed(-1),
        Message::InboxAllSnoozed(90),
        Message::InboxWoke(7),
        Message::InboxWoke(0),
        Message::InboxWoke(1),
        Message::InboxWoke(2),
        Message::InboxWoke(1000),
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 0,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 1,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 2,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 1000,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 0,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 1,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 2,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 1000,
            dismissed: 7,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 0,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 1,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 2,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 1000,
            skipped: 7,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 0,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 1,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 2,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 1000,
            left: 7,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 0,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 1,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 2,
        },
        Message::InboxTriaged {
            taken: 7,
            snoozed: 7,
            dismissed: 7,
            skipped: 7,
            left: 1000,
        },
        Message::InboxTriaged {
            taken: 0,
            snoozed: 0,
            dismissed: 0,
            skipped: 0,
            left: 0,
        },
        Message::InboxOpened("f0".to_string()),
        Message::InboxOpened(String::new()),
        Message::InboxOpened("  f0 padded  ".to_string()),
        Message::InboxOpened("f0-a\nf0-b".to_string()),
        Message::InboxTaken("f0".to_string()),
        Message::InboxTaken(String::new()),
        Message::InboxTaken("  f0 padded  ".to_string()),
        Message::InboxTaken("f0-a\nf0-b".to_string()),
        Message::InboxAlreadyTaken("f0".to_string(), "f1".to_string()),
        Message::InboxAlreadyTaken(String::new(), "f1".to_string()),
        Message::InboxAlreadyTaken("  f0 padded  ".to_string(), "f1".to_string()),
        Message::InboxAlreadyTaken("f0-a\nf0-b".to_string(), "f1".to_string()),
        Message::InboxAlreadyTaken("f0".to_string(), String::new()),
        Message::InboxAlreadyTaken("f0".to_string(), "  f1 padded  ".to_string()),
        Message::InboxAlreadyTaken("f0".to_string(), "f1-a\nf1-b".to_string()),
        Message::InboxAlreadyTaken(String::new(), String::new()),
        Message::InboxSummary { total: 7, fresh: 7, taken: 7 },
        Message::InboxSummary { total: 0, fresh: 7, taken: 7 },
        Message::InboxSummary { total: 1, fresh: 7, taken: 7 },
        Message::InboxSummary { total: -5, fresh: 7, taken: 7 },
        Message::InboxSummary { total: -1, fresh: 7, taken: 7 },
        Message::InboxSummary { total: 90, fresh: 7, taken: 7 },
        Message::InboxSummary { total: 7, fresh: 0, taken: 7 },
        Message::InboxSummary { total: 7, fresh: 1, taken: 7 },
        Message::InboxSummary { total: 7, fresh: -5, taken: 7 },
        Message::InboxSummary { total: 7, fresh: -1, taken: 7 },
        Message::InboxSummary { total: 7, fresh: 90, taken: 7 },
        Message::InboxSummary { total: 7, fresh: 7, taken: 0 },
        Message::InboxSummary { total: 7, fresh: 7, taken: 1 },
        Message::InboxSummary { total: 7, fresh: 7, taken: -5 },
        Message::InboxSummary { total: 7, fresh: 7, taken: -1 },
        Message::InboxSummary { total: 7, fresh: 7, taken: 90 },
        Message::InboxSummary { total: 0, fresh: 0, taken: 0 },
        Message::InboxOpenFailed("f0".to_string()),
        Message::InboxOpenFailed(String::new()),
        Message::InboxOpenFailed("  f0 padded  ".to_string()),
        Message::InboxOpenFailed("f0-a\nf0-b".to_string()),
        Message::InboxRulesSkipped(7),
        Message::InboxRulesSkipped(0),
        Message::InboxRulesSkipped(1),
        Message::InboxRulesSkipped(2),
        Message::InboxRulesSkipped(1000),
        Message::InboxRuleSkipped(7, "f1".to_string()),
        Message::InboxRuleSkipped(0, "f1".to_string()),
        Message::InboxRuleSkipped(1, "f1".to_string()),
        Message::InboxRuleSkipped(2, "f1".to_string()),
        Message::InboxRuleSkipped(1000, "f1".to_string()),
        Message::InboxRuleSkipped(7, String::new()),
        Message::InboxRuleSkipped(7, "  f1 padded  ".to_string()),
        Message::InboxRuleSkipped(7, "f1-a\nf1-b".to_string()),
        Message::InboxRuleSkipped(0, String::new()),
        Message::InboxRuleActed("f0".to_string()),
        Message::InboxRuleActed(String::new()),
        Message::InboxRuleActed("  f0 padded  ".to_string()),
        Message::InboxRuleActed("f0-a\nf0-b".to_string()),
        Message::InboxRulesNone,
        Message::InboxRulesApplied(7),
        Message::InboxRulesApplied(0),
        Message::InboxRulesApplied(1),
        Message::InboxRulesApplied(2),
        Message::InboxRulesApplied(1000),
        Message::InboxRulesNotApplied(7),
        Message::InboxRulesNotApplied(0),
        Message::InboxRulesNotApplied(1),
        Message::InboxRulesNotApplied(2),
        Message::InboxRulesNotApplied(1000),
        Message::ToastActionUnknown("f0".to_string()),
        Message::ToastActionUnknown(String::new()),
        Message::ToastActionUnknown("  f0 padded  ".to_string()),
        Message::ToastActionUnknown("f0-a\nf0-b".to_string()),
        Message::ToastActionApplied("f0".to_string()),
        Message::ToastActionApplied(String::new()),
        Message::ToastActionApplied("  f0 padded  ".to_string()),
        Message::ToastActionApplied("f0-a\nf0-b".to_string()),
        Message::ToastActionFailed("f0".to_string(), "f1".to_string()),
        Message::ToastActionFailed(String::new(), "f1".to_string()),
        Message::ToastActionFailed("  f0 padded  ".to_string(), "f1".to_string()),
        Message::ToastActionFailed("f0-a\nf0-b".to_string(), "f1".to_string()),
        Message::ToastActionFailed("f0".to_string(), String::new()),
        Message::ToastActionFailed("f0".to_string(), "  f1 padded  ".to_string()),
        Message::ToastActionFailed("f0".to_string(), "f1-a\nf1-b".to_string()),
        Message::ToastActionFailed(String::new(), String::new()),
        Message::JiraMoved("f0".to_string()),
        Message::JiraMoved(String::new()),
        Message::JiraMoved("  f0 padded  ".to_string()),
        Message::JiraMoved("f0-a\nf0-b".to_string()),
        Message::PluginSaid {
            plugin: "f0".to_string(),
            message: "f1".to_string(),
        },
        Message::PluginSaid {
            plugin: String::new(),
            message: "f1".to_string(),
        },
        Message::PluginSaid {
            plugin: "  f0 padded  ".to_string(),
            message: "f1".to_string(),
        },
        Message::PluginSaid {
            plugin: "f0-a\nf0-b".to_string(),
            message: "f1".to_string(),
        },
        Message::PluginSaid {
            plugin: "f0".to_string(),
            message: String::new(),
        },
        Message::PluginSaid {
            plugin: "f0".to_string(),
            message: "  f1 padded  ".to_string(),
        },
        Message::PluginSaid {
            plugin: "f0".to_string(),
            message: "f1-a\nf1-b".to_string(),
        },
        Message::PluginSaid {
            plugin: String::new(),
            message: String::new(),
        },
        Message::PluginTasksFailed("f0".to_string()),
        Message::PluginTasksFailed(String::new()),
        Message::PluginTasksFailed("  f0 padded  ".to_string()),
        Message::PluginTasksFailed("f0-a\nf0-b".to_string()),
        Message::PluginEventFailed {
            event: "f0".to_string(),
            error: "f1".to_string(),
        },
        Message::PluginEventFailed {
            event: String::new(),
            error: "f1".to_string(),
        },
        Message::PluginEventFailed {
            event: "  f0 padded  ".to_string(),
            error: "f1".to_string(),
        },
        Message::PluginEventFailed {
            event: "f0-a\nf0-b".to_string(),
            error: "f1".to_string(),
        },
        Message::PluginEventFailed {
            event: "f0".to_string(),
            error: String::new(),
        },
        Message::PluginEventFailed {
            event: "f0".to_string(),
            error: "  f1 padded  ".to_string(),
        },
        Message::PluginEventFailed {
            event: "f0".to_string(),
            error: "f1-a\nf1-b".to_string(),
        },
        Message::PluginEventFailed {
            event: String::new(),
            error: String::new(),
        },
        Message::InboxSyncFailed {
            source: "f0".to_string(),
            error: "f1".to_string(),
        },
        Message::InboxSyncFailed {
            source: String::new(),
            error: "f1".to_string(),
        },
        Message::InboxSyncFailed {
            source: "  f0 padded  ".to_string(),
            error: "f1".to_string(),
        },
        Message::InboxSyncFailed {
            source: "f0-a\nf0-b".to_string(),
            error: "f1".to_string(),
        },
        Message::InboxSyncFailed {
            source: "f0".to_string(),
            error: String::new(),
        },
        Message::InboxSyncFailed {
            source: "f0".to_string(),
            error: "  f1 padded  ".to_string(),
        },
        Message::InboxSyncFailed {
            source: "f0".to_string(),
            error: "f1-a\nf1-b".to_string(),
        },
        Message::InboxSyncFailed {
            source: String::new(),
            error: String::new(),
        },
        Message::InboxRefusedKeys {
            source: "f0".to_string(),
            keys: "f1".to_string(),
        },
        Message::InboxRefusedKeys {
            source: String::new(),
            keys: "f1".to_string(),
        },
        Message::InboxRefusedKeys {
            source: "  f0 padded  ".to_string(),
            keys: "f1".to_string(),
        },
        Message::InboxRefusedKeys {
            source: "f0-a\nf0-b".to_string(),
            keys: "f1".to_string(),
        },
        Message::InboxRefusedKeys {
            source: "f0".to_string(),
            keys: String::new(),
        },
        Message::InboxRefusedKeys {
            source: "f0".to_string(),
            keys: "  f1 padded  ".to_string(),
        },
        Message::InboxRefusedKeys {
            source: "f0".to_string(),
            keys: "f1-a\nf1-b".to_string(),
        },
        Message::InboxRefusedKeys {
            source: String::new(),
            keys: String::new(),
        },
        Message::PluginSetUp("f0".to_string()),
        Message::PluginSetUp(String::new()),
        Message::PluginSetUp("  f0 padded  ".to_string()),
        Message::PluginSetUp("f0-a\nf0-b".to_string()),
        Message::PluginNothingToSetUp("f0".to_string()),
        Message::PluginNothingToSetUp(String::new()),
        Message::PluginNothingToSetUp("  f0 padded  ".to_string()),
        Message::PluginNothingToSetUp("f0-a\nf0-b".to_string()),
        Message::PluginsNone("f0".to_string()),
        Message::PluginsNone(String::new()),
        Message::PluginsNone("  f0 padded  ".to_string()),
        Message::PluginsNone("f0-a\nf0-b".to_string()),
        Message::PluginBundledMissing("f0".to_string()),
        Message::PluginBundledMissing(String::new()),
        Message::PluginBundledMissing("  f0 padded  ".to_string()),
        Message::PluginBundledMissing("f0-a\nf0-b".to_string()),
        Message::ReportHasNowhereToGo,
        Message::ReportGoesToPlugins("f0".to_string()),
        Message::ReportGoesToPlugins(String::new()),
        Message::ReportGoesToPlugins("  f0 padded  ".to_string()),
        Message::ReportGoesToPlugins("f0-a\nf0-b".to_string()),
        Message::ReportNotPostedToSiServer,
        Message::Commented {
            key: "f0".to_string(),
            source: "f1".to_string(),
        },
        Message::Commented {
            key: String::new(),
            source: "f1".to_string(),
        },
        Message::Commented {
            key: "  f0 padded  ".to_string(),
            source: "f1".to_string(),
        },
        Message::Commented {
            key: "f0-a\nf0-b".to_string(),
            source: "f1".to_string(),
        },
        Message::Commented {
            key: "f0".to_string(),
            source: String::new(),
        },
        Message::Commented {
            key: "f0".to_string(),
            source: "  f1 padded  ".to_string(),
        },
        Message::Commented {
            key: "f0".to_string(),
            source: "f1-a\nf1-b".to_string(),
        },
        Message::Commented {
            key: String::new(),
            source: String::new(),
        },
        Message::JiraWriteFailed("f0".to_string(), "f1".to_string()),
        Message::JiraWriteFailed(String::new(), "f1".to_string()),
        Message::JiraWriteFailed("  f0 padded  ".to_string(), "f1".to_string()),
        Message::JiraWriteFailed("f0-a\nf0-b".to_string(), "f1".to_string()),
        Message::JiraWriteFailed("f0".to_string(), String::new()),
        Message::JiraWriteFailed("f0".to_string(), "  f1 padded  ".to_string()),
        Message::JiraWriteFailed("f0".to_string(), "f1-a\nf1-b".to_string()),
        Message::JiraWriteFailed(String::new(), String::new()),
        Message::JiraResolvedTaskOpen("f0".to_string(), "f1".to_string()),
        Message::JiraResolvedTaskOpen(String::new(), "f1".to_string()),
        Message::JiraResolvedTaskOpen("  f0 padded  ".to_string(), "f1".to_string()),
        Message::JiraResolvedTaskOpen("f0-a\nf0-b".to_string(), "f1".to_string()),
        Message::JiraResolvedTaskOpen("f0".to_string(), String::new()),
        Message::JiraResolvedTaskOpen("f0".to_string(), "  f1 padded  ".to_string()),
        Message::JiraResolvedTaskOpen("f0".to_string(), "f1-a\nf1-b".to_string()),
        Message::JiraResolvedTaskOpen(String::new(), String::new()),
        Message::PromptJiraAfterDone("f0".to_string()),
        Message::PromptJiraAfterDone(String::new()),
        Message::PromptJiraAfterDone("  f0 padded  ".to_string()),
        Message::PromptJiraAfterDone("f0-a\nf0-b".to_string()),
        Message::PromptJiraCloseComment,
        Message::PromptJiraComment,
        Message::PromptMarkResolvedDone,
        Message::PromptJiraInboxEnabled,
        Message::PromptJiraInboxPollInterval,
        Message::PromptJiraInboxNotify,
        Message::PromptJiraInboxSortFieldId,
        Message::PromptJiraInboxSortFieldLabel,
        Message::PromptJiraInboxExtraFieldId,
        Message::PromptJiraInboxExtraFieldLabel,
        Message::MigrationsFound(7),
        Message::MigrationsFound(0),
        Message::MigrationsFound(1),
        Message::MigrationsFound(2),
        Message::MigrationsFound(1000),
        Message::RunningMigration(7, "f1".to_string()),
        Message::RunningMigration(0, "f1".to_string()),
        Message::RunningMigration(1, "f1".to_string()),
        Message::RunningMigration(2, "f1".to_string()),
        Message::RunningMigration(1000, "f1".to_string()),
        Message::RunningMigration(7, String::new()),
        Message::RunningMigration(7, "  f1 padded  ".to_string()),
        Message::RunningMigration(7, "f1-a\nf1-b".to_string()),
        Message::RunningMigration(0, String::new()),
        Message::MigrationCompleted(7),
        Message::MigrationCompleted(0),
        Message::MigrationCompleted(1),
        Message::MigrationCompleted(2),
        Message::MigrationCompleted(1000),
        Message::MigrationFailed(7, "f1".to_string()),
        Message::MigrationFailed(0, "f1".to_string()),
        Message::MigrationFailed(1, "f1".to_string()),
        Message::MigrationFailed(2, "f1".to_string()),
        Message::MigrationFailed(1000, "f1".to_string()),
        Message::MigrationFailed(7, String::new()),
        Message::MigrationFailed(7, "  f1 padded  ".to_string()),
        Message::MigrationFailed(7, "f1-a\nf1-b".to_string()),
        Message::MigrationFailed(0, String::new()),
        Message::AllMigrationsCompleted,
        Message::DatabaseVersion(7),
        Message::DatabaseVersion(0),
        Message::DatabaseVersion(1),
        Message::DatabaseVersion(2),
        Message::DatabaseVersion(1000),
        Message::DatabaseUpToDate,
        Message::DatabaseNeedsUpdate,
        Message::MigrationHistory,
        Message::NothingToRollback,
        Message::RollingBack(7, 7),
        Message::RollingBack(0, 7),
        Message::RollingBack(1, 7),
        Message::RollingBack(2, 7),
        Message::RollingBack(1000, 7),
        Message::RollingBack(7, 0),
        Message::RollingBack(7, 1),
        Message::RollingBack(7, 2),
        Message::RollingBack(7, 1000),
        Message::RollingBack(0, 0),
        Message::RollbackCompleted(7),
        Message::RollbackCompleted(0),
        Message::RollbackCompleted(1),
        Message::RollbackCompleted(2),
        Message::RollbackCompleted(1000),
    ]
}

#[test]
fn every_message_keeps_its_words() {
    let samples = samples();
    assert!(samples.len() > 1000, "every variant is sampled");
    for message in &samples {
        assert_eq!(message.to_string(), words_before(message), "{message:?}");
    }
}
