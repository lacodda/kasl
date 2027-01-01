# Changelog

All notable changes to this project are documented in this file.

## [1.32.0] - 2027-01-01

### Bug Fixes
- Say what ending an ended day changed

### Documentation
- Name what the day went on, and the commits read here

### Features
- Answer by the kasl installed since the session started
- Say an edit whole, and go on with an earlier day's task
- Write a task, a pause and the end of a day
- Connect with nobody at the terminal
- Follow an alpha channel when asked to
- End a day after midnight, where its work does
- Show the day's commits from the repositories here
- Plan a task and say what the day went on

### Testing
- Keep a test away from the record of whoever runs it
- Give the interval example the bounds of its day

## [1.31.0] - 2027-01-01

### Bug Fixes
- Start the watcher with nothing of its caller's

### CI
- Start CI by hand, and again when GitHub had no machine

### Documentation
- Say what goes by itself, and straighten the help
- Name the copies and the waiting report on the front page

### Features
- Keep copies of the database, and put one back
- Send finished days to the team server by themselves
- Keep a report SiServer could not be reached for

### Testing
- Send days over a connection torn partway

## [1.30.0] - 2026-12-31

### Bug Fixes
- Merge a split break without a monitor block in the config
- Show the ids that kasl pauses remove takes
- Read what is still open by the local date
- Fail when the day was not sent
- Keep what is said to this machine off a proxy
- Leave the night after an unended day out of its edit

### Documentation
- Bring two examples to the code they show
- The day from its morning to its end

### Features
- Take a pause by hand, with a reason
- Take a locked screen for a pause at once
- Ask about a long absence, and take a pause by one key
- Days off, holidays from a file, and the norm
- One line about the day
- Sum the day up and go through what is left
- Where the last day was left and what came in since
- Put a recorded day right in one list
- A picture, presses heard by the program, quiet hours

### Style
- Satisfy two lints of clippy 1.101
- Satisfy clippy on Windows and macOS

### Testing
- Give the day taken back a key to begin with
- Let the month go with its last day

## [1.29.1] - 2026-12-29

### Bug Fixes
- Read pauses the first releases stamped with an offset
- Count a sleeping machine as a pause

### CI
- Skip winget until the package is in winget-pkgs, pin the action

### Documentation
- Name both scopes of the winget token and when the job passes

### Style
- Satisfy two lints of clippy 1.101

### Testing
- Hand the formatter over by name
- Take the later migrations back with the record's own

## [1.29.0] - 2026-12-11

### Build
- Keep kasl's version on the workspace root

### Features
- Add lacodda-toast, toasts under a program's own name
- Add kasl week, a week's hours, stretches and tasks
- Add the day's own toasts and quiet hours

### Performance
- Ask the plugins who takes reports once a day

### Refactoring
- Let two tests take the config's defaults

## [1.28.0] - 2026-12-09

### Build
- Link the C runtime statically on Windows

### Documentation
- Keep the README a shop window, the reference on the site
- Describe pauses.seen and migration 23
- Say that a pause going on now counts

### Features
- Count the pause going on now, and close the ones left open
- Queue a day for the team server when a removal changes it
- Say who can see your pay in the privacy manifest
- Add --fix, and weigh the database's free space

### Refactoring
- Count the kinds of a summary in one place

### style
- Format the stage's code with rustfmt

## [1.27.1] - 2026-12-07

### Build
- Depend on winres only on Windows hosts

### CI
- Fail the release build on a compiler warning

### Refactoring
- Drop the variants and helpers nothing uses
- Keep each message's words on its variant
- One body behind the msg_* macros
- Import the rollback's macros where only a debug build has it

### Testing
- Hold every message's words before they move
- Drop the copy that held the words through the move
- Give the Clockify team report a date of one order

## [1.27.0] - 2026-12-03

### Features
- Keep the watcher alive and check the whole setup

## [1.26.0] - 2026-12-01

### Bug Fixes
- Stop panicking on a report sent in December

### Features
- Report any day with --date, sum any month with --month or --last
- Bring in the history of Toggl Track and Clockify

### style
- Satisfy clippy on the separators and a range check

## [1.25.0] - 2026-11-25

### Build
- Update url and cookie past RUSTSEC-2026-0592 and 0594

### Features
- Try kasl on eight invented weeks, kept apart from your own
- Print stand-ins for task names and issue keys with --anon

### style
- Name the waiting issue's type, insert a chain through its entry

## [1.24.0] - 2026-11-20

### Bug Fixes
- Keep scratch installs off the machine, move kasl aside

### Build
- Adopt the line's standard

### Documentation
- Name only the targets a release builds

### Features
- Leave an installation to the package manager that owns it
- Install through Scoop and Homebrew, ship a zip for winget

## [1.23.0] - 2026-11-16

### Features
- Put back what the last remove command took away

## [1.22.0] - 2026-11-12

### Bug Fixes
- Say a database upgrade on stderr, beside the output

### Features
- Put today's work, the watcher and the inbox in one line for a prompt
- Sum up the day or the week as markdown, into a daily note if asked

## [1.21.0] - 2026-11-08

### Breaking Changes
- **Drop the --send flag that did nothing** - `kasl sum --send` is a usage error now; use `kasl report --month`.

### Bug Fixes
- Keep a task's tags on every day it runs
- Count a summary's hours as sum does
- Drop the --send flag that did nothing
- Keep a throwaway data directory off the real keyring
- Keep the launcher alive until kasl has handled Ctrl+C

### CI
- Wait for the release before reaching a registry

### Documentation
- Describe kasl in the manifest's words on every shopfront

### Features
- Read and change settings one key at a time
- Name the cuts you type every morning with --preset
- Say where the server sends your data and who reads it

## [1.20.1] - 2026-11-02

### Bug Fixes
- Complete the box an older updater left without plugins

## [1.20.0] - 2026-11-02

### Breaking Changes
- **Move GitLab to kasl-plugin-gitlab, shipped with kasl** - `kasl setup` has no GitLab step and config.json no `gitlab` block; GitLab is set up with `kasl plugin setup gitlab`.

### Bug Fixes
- Name the source a comment went to: a plugin's issue was reported as commented in Jira

### Features
- One rule for an issue key, written out in shortcut names
- Move GitLab to kasl-plugin-gitlab, shipped with kasl

## [1.19.0] - 2026-10-27

### Breaking Changes
- **The inbox belongs to no one source** - task documents printed by --json name the issue key issue_key instead of jira_key.
- **Run kasl-plugin-* programs for commands, events and inbox sources** - report --send --show --json gives url as null when SiServer is not configured, and lists the report_ready plugins under plugins. Inbox messages say "Inbox" rather than "Jira inbox".

### Bug Fixes
- End an unclosed day where the night's pause began

### Features
- Run kasl-plugin-* programs for commands, events and inbox sources

### Refactoring
- The inbox belongs to no one source

## [1.18.0] - 2026-10-21

### Bug Fixes
- Count a day one way in report, sum and send

### CI
- Build the site on the newest Node 22
- Rebuild the site when its workflow changes

### Features
- Serve the day, the week, tasks and the inbox over MCP

## [1.17.0] - 2026-10-15

### Features
- Add --json to reading commands and a global --plain

## [1.16.0] - 2026-10-12

### Features
- Add rules that pin, hide and tag issues

## [1.15.0] - 2026-10-08

### CI
- Mark historical versions in workflow comments

### Features
- Start and close Jira issues, and hear when Jira finishes

### Testing
- Stop deleting the real agent token from the keyring
- Check status unattended without a one-element loop

## [1.14.0] - 2026-10-02

### Documentation
- List the server tables and migrations 14 to 16

### Features
- Tell the team server whether you are working right now

## [1.13.2] - 2026-09-24

### Bug Fixes
- Keep one watcher per user
- Upgrade the kasl on PATH in place

### Documentation
- Serve a 404 page of our own

## [1.13.1] - 2026-09-23

### Bug Fixes
- Refuse an anonymous or short issue list as a poll answer
- Budget toasts per hour and toast only status or priority changes

## [1.13.0] - 2026-09-21

### Bug Fixes
- Find the data directory instead of spelling it out

### Documentation
- Document the manifest, the payload preview and the open backfill
- Carry the new commands into the guides that list them
- Say that the manifest timestamp is shown in local time

### Features
- Show what leaves this machine, before it leaves

## [1.12.0] - 2026-09-17

### Bug Fixes
- Let the changelog link carry the version
- Separate releases with a blank line

### Documentation
- Replace the status checklist with what ships today
- Shorten the feature list to one or two lines an item
- Document the toast buttons and the platform matrix

### Features
- Decide an issue from its toast

### Testing
- Make a hidden command a decision with a reason
- Find the shortcut's arguments by bytes, not by parity

## [1.11.0] - 2026-09-16

### Bug Fixes
- Let a compatibility table keep the versions it is about
- Refuse to close a day that was never started

### Documentation
- Point the installer at an existing install directory
- Say which server version this agent needs

### Features
- Snooze an issue until a moment passes
- Show one issue, and why it sits where it does
- Triage the whole pile in one sitting

## [1.10.1] - 2026-09-08

### Bug Fixes
- Compare versions as numbers, not text

## [1.10.0] - 2026-09-08

### Documentation
- Declare the i18n collection so every build stops warning

### Features
- Cut the list by age, change, score, priority and status

## [1.9.2] - 2026-09-08

### Bug Fixes
- Render each icon size at its level, largest first

## [1.9.1] - 2026-09-07

### Bug Fixes
- Treat a failed Jira poll as an error, not an empty inbox
- Keep the user PATH expandable on Windows

## [1.9.0] - 2026-09-03

### Bug Fixes
- Check what is owed before checking the connection

### Features
- Queue undelivered days and send a backlog in one request

## [1.8.1] - 2026-08-31

### Breaking Changes
- **Ship one binary and make ka a link** - `cargo install kasl` now installs `kasl` only. Cargo installs binaries, and `ka` is a link; create it beside the installed binary if you want it. Installer and npm users are unaffected.

### Bug Fixes
- Stop the test suite from reconfiguring the machine

### Features
- Ship one binary and make ka a link

## [1.8.0] - 2026-08-31

### Features
- Send a day to the connected kasl-server

## [1.7.0] - 2026-08-29

### Bug Fixes
- Forget the address even when the keyring is out of reach

### Features
- Connect this machine to a kasl-server

## [1.6.0] - 2026-08-26

### Features
- Make take the start of work rather than an import

## [1.5.0] - 2026-08-26

### Bug Fixes
- Make template paths scriptable and correct four help texts

### Documentation
- Revise every page against the code and add five guides

## [1.4.1] - 2026-08-19

### Bug Fixes
- Point Windows shells at the PowerShell installer

## [1.4.0] - 2026-08-19

### Bug Fixes
- Ship the ka alias and stop self-update from littering

### Testing
- Remove duplicated suites and make skipped tests visible

## [1.3.0] - 2026-08-14

### Documentation
- Strip generated walls from core libs and the db layer
- Strip generated walls from monitor, daemon, update, pauses
- Compact the api layer docs
- Strip walls from libs/report, fixing another doc fusion
- Final mechanical passes over the remaining walls
- Fix examples still using the pre-1.0 flag surface

### Refactoring
- Drop the 67 Message variants nothing constructs
- Move the hourly grid into its own module
- Separate the data model from the setup wizard
- Move discovery into its own module
- Route the remaining hand-rolled pickers through libs/pick

## [1.2.0] - 2026-08-14

### Documentation
- Resync the docs with what the program actually does

### Features
- Rename init to setup and update to self-update
- Pick an identifier interactively when none was given

### Testing
- Check completions across all five shells

## [1.1.1] - 2026-08-13

### Bug Fixes
- Resolve the latest tag without the GitHub API

## [1.1.0] - 2026-08-13

### Features
- Reconcile gone issues and surface visible changes

## [1.0.3] - 2026-08-12

### Bug Fixes
- Declare the MSRV that actually builds
- Make the installer work at all, and add one for Windows

### Documentation
- Title the init page like every other command page

### Features
- Tier the exe icon by level and show the logo on toasts

## [1.0.2] - 2026-08-09

### Bug Fixes
- One README and one description across all three pages

## [1.0.1] - 2026-08-09

### Bug Fixes
- Let `task add --name` run without a terminal

### Documentation
- Rewrite in the turnout style
- Bring the landing in line with turnout
- Use the L tile for the header mark

## [1.0.0] - 2026-08-09

### Breaking Changes
- **Replace manual breaks with user-stated pauses** - `kasl breaks` is removed; use `kasl pauses add`. The productivity config no longer accepts min_break_duration or max_break_duration.
- **Move task, tag, template and inbox to subcommands** - task, tag, template and inbox no longer accept their old flags. Use the subcommands listed above.
- **Move credentials to the OS keyring** - ENCRYPTION_KEY and ENCRYPTION_IV are no longer used at build time. Credentials no longer travel with a copy of the data directory; they are entered once per machine.
- **Default report language to English** - reports render in English by default. Set `report.language` to "ru" to keep Russian output.

### Bug Fixes
- Report the binary name kasl instead of the crate name kasl-cli
- Download the binary on first run, not only in postinstall
- Find completed issues without status-name JQL
- Expand push ranges and keep only today's own commits
- Close an unclosed past workday at its last activity
- Import msg_info outside Windows too
- Enable the systemd unit by symlink, not systemctl

### Documentation
- Repair doc examples and gate them in CI
- Move the site from mdBook to Astro Starlight

### Features
- Replace manual breaks with user-stated pauses
- Add shell completion script generation
- Move task, tag, template and inbox to subcommands
- Move credentials to the OS keyring
- Implement autostart on macOS and Linux
- Default report language to English
- Add `ka` as a short alias for the kasl binary

### Testing
- Poll for daemon state instead of fixed sleeps
- Skip keyring assertions where no keyring exists

### style
- Rustfmt and clippy cleanup for gitlab and jira changes

## [0.10.1] - 2026-08-07

### Bug Fixes
- Gate Windows-only imports and macOS-incompatible toast actions
- Silence clippy on never-compiled unix paths
- Unix branch of autostart disable test referenced a renamed binding
- Use assert! instead of assert_eq! with a bool literal
- Make watch --stop idempotent when the process is already dead
- Tolerate the PID file vanishing while stop runs

### CI
- Make all three OSes a strict gate
- Build all three OSes and generate notes with git-cliff

### Features
- Download Linux and macOS binaries

### Testing
- Capture stop output for CI diagnostics

## [0.10.0] - 2026-08-07

### Bug Fixes
- Rename package to kasl-cli
- Date filters no longer shift a day in negative UTC offsets
- Replace removed before_exec with pre_exec on Unix

### Build
- Publish crate as kasl-cli keeping the kasl binary identity
- Upgrade to Rust 1.97, edition 2024, and latest dependencies
- Adapt to the Rust 1.97 toolchain and reqwest 0.13

### CI
- Publish to crates.io and npm via OIDC trusted publishing
- Add fmt/clippy/test workflow, repair docs deploy, refresh README

### Documentation
- Document the inbox command

### Features
- Add npm installer package
- Make completed-issue statuses configurable
- Add Jira inbox polling, CLI, and clickable toasts
- Add Scoring sort fields, status ids, and full search pagination
- Add --limit and truncate summary to terminal width

### Testing
- Serialize env-dependent tests and harden the daemon harness

## [0.9.0] - 2026-08-07

### Bug Fixes
- Merge adjacent pauses before duration filtering
- Use a dedicated small gap threshold for merging pauses
- Distribute hourly report tasks one per hour slot
- Keep task table within terminal width
- Sanitize multi-line pasted task names
- Exclude pre-workday idle from pause accounting

### Features
- Add hourly daily report with localization and design templates
- Unify task discovery into a single filtered MultiSelect
- Add configurable ignore list for task discovery

## [0.8.2] - 2025-08-24

### Bug Fixes
- Reset retry counter after successful API authentication
- Integrate breaks into report calculations and API submissions
- Improve PATH configuration error handling and messaging

### Documentation
- Standardize documentation across entire codebase

### Features
- Add ProductivityConfig setup to init command
- Improve reliability and update handling
- Auto-restart watcher after configuration changes in init

### Refactoring
- Remove dead code including PauseGroup trait and associated
- Fix productivity calculation and improve daemon tests
- Consolidate productivity calculations and improve breaks integration
- The logic of the report_with_intervals and report methods in the View module have been combined into a single report method
- Productivity module refactoring
- Remove all compatibility functions, pure struct API

### Testing
- Move inline tests from src/libs/report.rs to tests/report_functions.rs
- Re-enable tests and fix related warnings

## [0.8.1] - 2025-08-22

### Documentation
- Update report command documentation for new interval filtering
- Update documentation for new breaks command and productivity features

### Features
- Implement productivity-focused breaks system to replace adjust command

### Refactoring
- Replace short interval database cleanup with display filtering

### Testing
- Implement missing test coverage for critical components
- Add comprehensive test suite for breaks functionality and productivity features

## [0.8.0] - 2025-08-20

### Bug Fixes
- Fix task template format for submission
- Fix errors in tests
- Create base tables in migration v1 before indexes
- Ensure that the configuration is completely written to disk
- Make ensure_workday_started available for tests
- Use correct field for task ID filtering

### Documentation
- Update README
- Add comprehensive rustdoc comments throughout the codebase
- Add comprehensive comments to core project files
- Add comprehensive comments to command module and core commands
- Add comprehensive comments to monitoring and time adjustment commands
- Add comprehensive comments to report and export commands
- Add comprehensive comments to task management and template commands
- Add comprehensive comments to tag management and migration commands
- Add comprehensive comments to API integration modules
- Add comprehensive comments to DB modules
- Add detailed comments to several Libs modules
- Add comprehensive comments to task lib module
- Add detailed comments to several Libs modules
- Add detailed comments to several Libs modules
- Complete command documentation with real output examples

### Features
- Add conditional structured logging with debug mode support
- Implement Windows autostart via Task Scheduler
- Add task delete command with confirmation
- Add task edit command with interactive mode
- Add short work intervals detection and removal
- Add time adjustment command with preview
- Add database migration system with automatic upgrades
- Add report export to CSV, JSON and Excel formats
- Add task templates for frequently used tasks
- Add tagging system for task categorization

### Testing
- Add comprehensive tests for new features and fix existing tests

### style
- Unify code comment formatting across all source files

## [0.6.0] - 2024-08-01

### Bug Fixes
- Added message that update is not required if the latest version is used
- Fixed a bug with password request after session expires in Jira
- Fixed bug with requesting unavailable Jira API
- Refine activity detection with rdev
- Improve network error handling to prevent crashes
- Align sent payload with displayed report logic
- Correct visibility and imports to fix build errors
- Adjust pause start time by threshold value
- Fix Windows process termination and refactor daemon logic
- Embed encryption keys at compile time

### Features
- Added Secret module for encryption and decryption of passwords to services
- Secret module functionality added to Jira service
- Secret module functionality added to Si service
- Added update checking functionality and a command to update the application to the latest version
- Add optional --month flag to generate report for current month
- Add activity monitoring daemon with enigo
- Add breaks table and CRUD operations
- Implement real activity detection
- Add kasl breaks command
- Add break monitoring and server configuration
- Add workdays table with basic CRUD operations
- Automate workday start detection in Monitor based on activity threshold
- Refactor 'sum' command to use workday/break model
- Refactor report command and remove events system
- Centralize formatting logic and improve documentation
- Implement background daemon mode
- Add total pause time calculation and display
- Add work productivity calculation and display
- Implement automatic restart on new instance
- Add application icon for Windows
- Add anyhow for better error handling
- Add centralized messages system
- Implement centralized messaging system and begin migration

### Refactoring
- Common methods are moved to the Session trait
- Improved functionality of build.rs
- Remove system event-based scheduler
- Change start and end to TIMESTAMP in breaks table
- Refactor state management and activity detection
- Improve report command and table output
- Rename 'Break' entity to 'Pause'
- Refactor update logic and improve command structure
- Migrate database modules to anyhow
- Migrate entire codebase to anyhow for better error handling
- Migrate api and commands to new messaging system
- Migrate all messages to new messaging system

### Testing
- Add tests for config
- Tests for report have been fixed

## [0.5.0] - 2024-07-11

### Bug Fixes
- The current day is excluded from the sum command's calculation of monthly statistics

### Features
- Improved view of the list of issues proposed for adding (divided into groups: Incomplete, Gitlab, Jira, etc.)
- Tasks are divided into groups for even distribution in the report

## [0.4.1] - 2024-06-30

### Bug Fixes
- Removed information about commit ID from Gitlab

### Features
- Added a function for sending a monthly summary report in the Si module

## [0.4.0] - 2024-06-25

### Bug Fixes
- Fixed a bug in searching tasks by ID

### Features
- Added functionality to create a report for a specific date
- Added Jira API module
- Added tasks from Jira to fill the list of daily tasks

### Refactoring
- API module configs have been moved from the libs/config.rs file to the corresponding module files

## [0.3.0] - 2024-06-18

### Bug Fixes
- Fixed a bug with receiving commits from Gitlab

### Features
- Added loading of rest days for the correct operation of the sum command
- Added average operating time to the sum command report
- Added gitlab api module
- Added commits from gitlab to create a list of tasks

## [0.2.0] - 2024-05-17

### Bug Fixes
- Fixed a bug in calculating time using the "sum" command. Optimization of the events db module.

### Features
- Added "raw" flag to the "event" command

## [0.1.1] - 2024-04-08

### Bug Fixes
- The path to SESSION_ID_FILE has been corrected in the delete_session_id method
- The service println has been removed
- Fixed an error in calculating time if the interval end timestamp is missed

### Features
- Watch command has been added
- Added aliases for event command

## [0.1.0] - 2024-03-25

### Bug Fixes
- Unused commands have been removed
- The final daily event has been added after submitting report

### Features
- A simple wizard has been added to set configuration settings
- Summary command has been added

## [0.0.2] - 2024-03-19

### Bug Fixes
- The path to the .session_id file has been replaced with the path in DataStorage

### Features
- Bash installation script has been slightly modified

## [0.0.1] - 2024-03-18

### Bug Fixes
- Solved the error: "recursion in an `async fn` requires boxing"
- Renaming paths in kasl
- The input field has been replaced with a password entry
- The formation of the final report for sending has been changed

### Documentation
- Files added: README.md, LICENSE, rellr.json
- Kasl logo added
- A detailed user guide has been created
- Readmes and introductory documentation have been updated

### Features
- Added basic commands
- The "rusqlite" library has been added to the project
- The "insert_event" method has been added to the Db module
- Task structure, tasks scheme and "insert_task" method has been added
- The "fetch" method has been added to the Tasks DB module
- The "excluded_from_search" and "task_id" fields have been added to the Task structure
- The "dialoguer" library been added to the project
- Finding unfinished tasks has recently been added as an option to the "task" command
- Data output in tabular form has been added to the task module
- Scheduler module has been added to the project
- The function for deleting tasks from the Windows Scheduler has been added to the project
- Events module has been updated
- Scheduler module has been updated
- The function of counting and displaying working time tables has been addded to the events module
- Working hours have been added to the events module
- Http module has been added
- Config module has been added
- Report command has been added
- Init command has been updated
- Report command has been updated
- The Http module was renamed to Si and moved to the api directory. Methods for working with the session storage file have also been added. The application configuration has been changed to accommodate the new requirements.
- Bash installation script has been added
- Created directory structure in AppData for database, user files and configuration.
- Bash installation script has been moved to the tools directory

### Refactoring
- Database modules are moved to separate files
- The FormatEvents trait and FormatEvent structure have been added to the Event module
- The FormatTasks trait has been added to the Task module

