//! Command-line interface commands for kasl application.
//!
//! Contains all CLI command implementations for task management, activity monitoring,
//! reporting, and system configuration.
//!
//! ## Usage
//!
//! ```bash
//! kasl watch                    # Start activity monitoring
//! kasl task add --name "Review code" # Create a new task
//! kasl report                   # Generate today's report
//! kasl export tasks --format csv # Export tasks to CSV
//! ```

pub mod autostart;
pub mod backup;
pub mod calendar;
pub mod config;
pub mod day;
pub mod day_edit;
pub mod demo;
pub mod doctor;
pub mod end;
pub mod export;
pub mod import;
pub mod inbox;
pub mod init;
pub mod mcp;
pub mod migrations;
pub mod morning;
pub mod note;
pub mod pause;
pub mod pauses;
pub mod plugin;
pub mod report;
pub mod restore;
pub mod server;
pub mod standup;
pub mod status;
pub mod sum;
pub mod tag;
pub mod task;
pub mod template;
pub mod toast_action;
pub mod undo;
pub mod update;
pub mod watch;
pub mod week;

use crate::{
    libs::{anon, demo as demo_lib, messages::types::Message, output},
    msg_warning,
};
use anyhow::{Result, bail};
use chrono::Local;
use clap::{Parser, Subcommand};

/// Defines the main subcommands that the application can execute.
#[derive(Debug, Subcommand)]
enum Commands {
    /// Manage autostart configuration for system boot
    ///
    /// Controls whether kasl automatically starts monitoring when the system boots.
    /// Supports both system-level and user-level autostart on Windows.
    #[command(about = "Manage autostart on system boot")]
    Autostart(autostart::AutostartArgs),

    /// Set up application configuration interactively
    ///
    /// Guides the user through setting up API credentials, monitor settings,
    /// and other configuration options required for kasl to function properly.
    ///
    /// `init` stays as a deprecated alias until 2.0. An alias rather than a
    /// hidden variant: clap_complete emits hidden subcommands into the
    /// completion scripts, so Tab would keep teaching the old spelling.
    #[command(about = "Set up configuration", alias = "init")]
    Setup(init::SetupArgs),

    /// Read and change settings one at a time
    ///
    /// Lists every setting with the value kasl uses and whether it is set or
    /// a default, prints and changes one by its dotted key, and checks the
    /// file against its JSON Schema - the one an editor uses too.
    #[command(about = "Read and change settings one at a time")]
    Config(config::ConfigArgs),

    /// Comprehensive task management command
    ///
    /// Handles all task-related operations including creation, editing, deletion,
    /// viewing, and integration with Jira and the plugins (GitLab's among them).
    #[command(about = "Create task")]
    Task(task::TaskArgs),

    /// Where the last day was left, what is in progress, and what came in since
    ///
    /// The last day worked and what it still needs - an end, a report - with
    /// the command that does it; the tasks not finished; the issues that came,
    /// changed or left while nobody was looking. Asks nothing, changes nothing.
    #[command(about = "Start the day: how the last one was left, the tasks in progress, the inbox since")]
    Morning(morning::MorningArgs),

    /// End the workday
    ///
    /// Writes the day's end, says what the day came to, and goes through what
    /// is left: the tasks still open and the report not sent yet. `--date`
    /// closes a day that was forgotten.
    #[command(about = "End the workday: what it came to, the tasks still open, the report")]
    End(end::EndArgs),

    /// Display monthly working hours summary
    ///
    /// Shows a comprehensive overview of work hours, productivity metrics,
    /// and daily breakdowns for the current month.
    #[command(about = "Get summary")]
    Sum(sum::SumArgs),

    /// The week at a glance
    ///
    /// Hours and productivity day by day, the longest stretch without a break,
    /// the tasks, and the week in one sentence - the one the Friday toast says.
    #[command(about = "The week at a glance: hours, tasks, and stretches without a break")]
    Week(week::WeekArgs),

    /// Whether this machine's kasl is in working order
    ///
    /// Looks at the watcher (running, started at login, its last crash), the
    /// database (opens, schema, integrity), the config, the connections
    /// (Jira and SiServer still sign in, the team server answers, takes the
    /// token and agrees on the time) and the plugins - and names what to run
    /// for every line that needs it. Exit code 1 when anything is a problem.
    #[command(about = "Check the watcher, the database, the config and the connections, and say what to fix")]
    Doctor(doctor::DoctorArgs),

    /// One line for a shell prompt or a status bar
    ///
    /// Today's work so far, a pause the watcher sees or a watcher that is not
    /// running, and the inbox: `6h 40m | paused 12m | inbox 9 (3 new)`.
    /// Nothing to say prints nothing. Reads local files only and never checks
    /// for updates, because a prompt runs it every time it draws.
    #[command(about = "One line for a shell prompt or a status bar: today's work, the watcher, the inbox")]
    Status(status::StatusArgs),

    /// What was done, as markdown, for a standup or a daily note
    ///
    /// Sums up the day or the week from its hours and its tasks; `--append`
    /// writes the summary into a markdown file instead, replacing what an
    /// earlier run put there.
    #[command(about = "What was done today or this week, as markdown for a standup or a daily note")]
    Standup(standup::StandupArgs),

    /// Update kasl itself to the latest release
    ///
    /// Checks GitHub releases for newer versions and automatically downloads
    /// and installs updates if available.
    ///
    /// `update` stays as a deprecated alias until 2.0; it read as "update my
    /// data", which is what every other command does.
    #[command(name = "self-update", about = "Update kasl itself to the latest release", alias = "update")]
    SelfUpdate(update::SelfUpdateArgs),

    /// Generate and optionally submit work reports
    ///
    /// Creates detailed daily reports with work intervals, tasks, and productivity
    /// metrics. Can automatically submit reports to configured APIs.
    #[command(about = "Prepare a report")]
    Report(report::ReportArgs),

    /// Export application data to external formats
    ///
    /// Supports exporting tasks, reports, and summaries to CSV, JSON, and Excel
    /// formats for external analysis or backup purposes.
    #[command(about = "Export data to various formats")]
    Export(export::ExportArgs),

    /// Bring in the history of Toggl Track or Clockify
    ///
    /// Reads a detailed report saved as CSV and writes its finished days as
    /// kasl's own: workdays, the gaps between entries as pauses, and tasks
    /// tagged with their projects. Days kasl already holds stay as they are,
    /// so running it twice adds nothing.
    #[command(about = "Bring in the history of Toggl Track or Clockify from a CSV export")]
    Import(import::ImportArgs),

    /// Manage reusable task templates
    ///
    /// Create, edit, and use templates for frequently created tasks to
    /// streamline task creation workflow.
    #[command(about = "Manage task templates")]
    Template(template::TemplateArgs),

    /// Organize tasks with custom tags
    ///
    /// Create and manage tags to categorize and filter tasks by project,
    /// priority, or any custom criteria.
    #[command(about = "Manage task tags")]
    Tag(tag::TagArgs),

    /// Background activity monitoring daemon
    ///
    /// Monitors user input activity to automatically detect work sessions,
    /// breaks, and workday boundaries. Can run as a background service.
    #[command(about = "Watch user activity in the background to record pauses")]
    Watch(watch::WatchArgs),

    /// Leave the desk: a pause from this moment
    ///
    /// Opens a pause now, with its reason if one is given, instead of leaving
    /// it to the watcher to notice the quiet. A reason in `monitor.work_reasons`,
    /// as a meeting is, counts as work. `kasl resume` ends the pause, and so does
    /// coming back and working, unless it was taken with `--hold`.
    #[command(about = "Leave the desk: start a pause now, with a reason")]
    Pause(pause::PauseArgs),

    /// Back at the desk: end the pause `kasl pause` began
    ///
    /// Pauses the watcher saw by itself end by themselves; this is for the one
    /// taken by hand.
    #[command(about = "Back at the desk: end the pause `kasl pause` began")]
    Resume,

    /// View recorded pauses and record ones the monitor missed
    ///
    /// Lists detected pauses for a date, and lets the user add an absence the
    /// activity monitor did not catch or remove one recorded by mistake.
    #[command(about = "View pauses and record ones the monitor missed")]
    Pauses(pauses::PausesArgs),

    /// Say in one line what kind of day it was
    ///
    /// Shown with the day in the report and the standup, where intervals and
    /// tasks do not tell why the day looks the way it does.
    #[command(about = "Say in one line what the day was like")]
    Note(note::NoteArgs),

    /// Take a day off, or make it a working day again
    ///
    /// A vacation, an illness or a day off: the watcher starts no workday on
    /// it, and the norm of the week and the month asks nothing of it.
    #[command(about = "Take a day off: vacation, illness, or just a day")]
    Day(day::DayArgs),

    /// Show the year's holidays and days off, and read the holidays from a file
    ///
    /// kasl knows weekdays and nothing else. With the year's holidays the
    /// week and the month are held against the right number of hours.
    #[command(about = "The year's holidays and days off, and its norm")]
    Calendar(calendar::CalendarArgs),

    /// Put back what the last remove command took away
    ///
    /// A removed task, pause, tag or template is kept for thirty days; this
    /// returns the latest removal whole, and run again goes one further.
    /// `--list` shows what can be put back.
    #[command(about = "Put back what the last remove command took away")]
    Undo(undo::UndoArgs),

    /// Keep a copy of the database, now
    ///
    /// The watcher keeps one a day by itself, and so does kasl before a newer
    /// version changes the schema; this takes one by hand. `--list` shows them.
    #[command(about = "Keep a copy of the database now, or list the ones there are")]
    Backup(backup::BackupArgs),

    /// Put a copy of the database back
    ///
    /// Lists the copies, or puts the one named in the database's place. What
    /// was there is kept among the copies, so a restore can be taken back.
    #[command(about = "Put a copy of the database back, and keep what was there")]
    Restore(restore::RestoreArgs),

    /// Try kasl on eight invented weeks
    ///
    /// Builds a demo - weekdays of work, pauses, tasks and an inbox, ending
    /// today - in a directory of its own, and runs any command against it:
    /// `kasl demo report`, `kasl demo sum`, `kasl demo inbox`. Your own
    /// records are neither read nor changed.
    #[command(about = "Try kasl on eight invented weeks: `kasl demo report`, `kasl demo sum`")]
    Demo(demo::DemoArgs),

    /// Connection to the team's kasl-server
    ///
    /// Connects this machine to a kasl-server with an agent token issued by
    /// an administrator, shows where the connection stands, and forgets it
    /// again. The token lives in the OS keyring, never in the config file.
    #[command(about = "Manage the connection to a kasl-server")]
    Server(server::ServerArgs),

    /// The inbox of issues assigned to you
    ///
    /// Syncs assigned open issues from Jira and from plugin sources into a
    /// local table, lists them by priority, and supports pin / dismiss / open
    /// / import into tasks, and starting, closing and commenting on issues
    /// at their source.
    // Boxed: a filter set on every subcommand makes these the largest
    // arguments by far, and every other variant would carry their size.
    #[command(about = "Manage the inbox of assigned issues")]
    Inbox(Box<inbox::InboxArgs>),

    /// Plugins: programs named `kasl-plugin-*` that kasl runs for a moment
    ///
    /// Lists the installed plugins and what each offers, asks one for its
    /// settings, and runs one of its commands by hand. Plugins also hear
    /// kasl's events and can be sources of the inbox.
    #[command(about = "List, set up and run plugins")]
    Plugin(plugin::PluginArgs),

    /// Serve kasl's records to a coding assistant over MCP
    ///
    /// Speaks the Model Context Protocol on stdin and stdout: a client such as
    /// Claude Code starts it and calls its tools - the day, the week, the
    /// month, pauses, tasks, the inbox, the team server connection - each
    /// answering with the document the matching `--json` command prints. Some
    /// write: a task, a pause, a note, the end of the day; `--read-only`
    /// leaves those out. Not meant to be typed.
    #[command(about = "Serve the day, tasks and the inbox to a coding assistant over MCP")]
    Mcp(mcp::McpArgs),

    /// Print a shell completion script
    ///
    /// Emits the completion script for the chosen shell on stdout; source it
    /// from the shell profile to get completion for kasl's commands and flags.
    #[command(about = "Print a shell completion script (source it from your shell profile)")]
    Completions {
        /// Target shell
        shell: clap_complete::Shell,
    },

    /// Carry one toast button press to the watcher (internal)
    ///
    /// Launched by the shortcut behind a toast's button - Take, Snooze,
    /// Dismiss, Mark done, End the day - because a toast button cannot pass an
    /// argument of its own.
    /// It posts the decision to the watcher and exits without printing.
    /// Hidden from help and completion: the commands a person types for this
    /// are `kasl inbox take`, `snooze` and `dismiss`, and `kasl end`, which say
    /// what they did.
    #[command(hide = true, about = "Carry a toast button press to the watcher")]
    ToastAction(toast_action::ToastActionArgs),

    /// Database migration management utilities (debug builds only)
    ///
    /// Provides tools for database schema management, migration history,
    /// and rollback operations. Available only in debug builds for safety.
    #[cfg(debug_assertions)]
    #[command(about = "Database migration management")]
    Migrations(migrations::MigrationsArgs),
}

/// The main CLI structure that parses command-line arguments.
///
/// Uses `clap` to define the application's interface and delegates
/// command execution to the appropriate subcommand module. The CLI
/// requires at least one subcommand to be specified.
///
/// # Examples
///
/// ```bash
/// # Display help
/// kasl --help
///
/// # Run a specific command
/// kasl task add --name "New task"
///
/// # The inbox as JSON, and today's report for a log
/// kasl inbox list --json
/// kasl report --plain
/// ```
#[derive(Debug, Parser)]
#[command(name = "kasl", author, version, about, long_about = None)]
#[command(arg_required_else_help(true))]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Plain text for logs and pipes: no colour, no emoji, tables as tab-separated lines
    #[arg(long, global = true)]
    plain: bool,

    /// Replace task names, issue keys and other words of yours with stand-ins, for a transcript to share
    #[arg(long, global = true)]
    anon: bool,

    /// Whether the command asked for `--json`, read off the parsed arguments.
    #[arg(skip)]
    json: bool,
}

impl Cli {
    /// Parses `args` (the program name first), exiting with clap's message on a usage error.
    ///
    /// `--json` is flattened into each command that prints data (see
    /// [`crate::libs::output::Format`]), so whether this run asked for it is
    /// read off the parsed arguments wherever in the subcommand chain it sits,
    /// rather than out of a match over every command that has it.
    pub fn from_args(args: &[String]) -> Cli {
        use clap::{CommandFactory, FromArgMatches};
        let matches = Self::command().color(output::clap_colour(args)).get_matches_from(args);
        let mut cli = Self::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
        // MCP's stdout is the protocol: like a JSON document's, nothing else
        // may reach it, so the run prints - and skips the update check - the
        // way a `--json` run does.
        cli.json = json_requested(&matches) || matches!(cli.command, Commands::Mcp(_));
        cli
    }

    /// Whether this run's stdout belongs to a program: a JSON document, or the MCP protocol.
    pub fn json(&self) -> bool {
        self.json
    }

    /// Whether this run asked for plain text.
    pub fn plain(&self) -> bool {
        self.plain
    }

    /// Readies the run for its command: the demo built if this is a demo run, the mask if `--anon`.
    ///
    /// Before the update check and before the command: both resolve paths,
    /// and a demo that is rebuilt replaces its directory whole.
    pub fn prepare(&self) -> Result<()> {
        if demo_lib::active() {
            if let Some(reason) = self.command.refused_in_a_demo() {
                bail!("{reason}");
            }
            // `kasl demo` itself builds, and says what it built.
            if !matches!(self.command, Commands::Demo(_)) && demo_lib::ensure(Local::now().naive_local())? == demo_lib::Ensured::Rebuilt {
                output::emit_aside(output::Kind::Info, &"The demo was built on another day; it has been made anew, to end today.");
            }
        }
        if self.anon && !self.command.only_shows_records() {
            bail!(
                "--anon is for the commands that show records and change nothing: status, morning, report, standup, task list, \
                 task show ID, pauses list, inbox list, inbox show KEY, tag list, template list, note"
            );
        }
        anon::init(self.anon)
    }

    /// Whether this run may stop to check for a newer release before it answers.
    ///
    /// Not the status line: a prompt runs it every time it draws, and one
    /// check a day spent there would put GitHub's answer time into a prompt.
    /// Not the courier behind a toast button either: it has no terminal, and
    /// must not delay the press.
    pub fn may_check_for_updates(&self) -> bool {
        !matches!(self.command, Commands::Status(_) | Commands::ToastAction(_))
    }

    /// Whether this run may take the day's copy of the database, when the day
    /// has none yet.
    ///
    /// The watcher takes it where one runs; this is for a day without one.
    /// Not before a prompt's line or behind a toast's button, which have no
    /// time for it, not where the run is a server of hours, and not where the
    /// copies are the subject already.
    pub fn may_keep_the_days_copy(&self) -> bool {
        if demo_lib::active() {
            return false;
        }
        !matches!(
            self.command,
            Commands::Status(_)
                | Commands::ToastAction(_)
                | Commands::Mcp(_)
                | Commands::Completions { .. }
                | Commands::Demo(_)
                | Commands::Doctor(_)
                | Commands::Backup(_)
                | Commands::Restore(_)
        )
    }

    /// Whether this run ends with a line about a watcher that is not running.
    ///
    /// Not where the watcher is the subject already: `watch` starts and stops
    /// it, `status` and `doctor` say where it stands, `autostart` and
    /// `self-update` start it themselves. Not where nobody reads the line -
    /// the MCP server, a completion script, the courier behind a toast - and
    /// not in a demo, whose days are invented and have no watcher at all.
    pub fn may_tell_about_the_watcher(&self) -> bool {
        if demo_lib::active() {
            return false;
        }
        !matches!(
            self.command,
            Commands::Watch(_)
                | Commands::Status(_)
                | Commands::Doctor(_)
                | Commands::Autostart(_)
                | Commands::SelfUpdate(_)
                | Commands::Mcp(_)
                | Commands::Completions { .. }
                | Commands::ToastAction(_)
                | Commands::Demo(_)
        )
    }

    /// Executes the parsed command.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use kasl::commands::Cli;
    ///
    /// #[tokio::main]
    /// async fn main() -> anyhow::Result<()> {
    ///     let args: Vec<String> = std::env::args().collect();
    ///     Cli::from_args(&args).dispatch().await
    /// }
    /// ```
    pub async fn dispatch(self) -> Result<()> {
        let cli = self;
        match cli.command {
            Commands::Autostart(args) => autostart::cmd(args),
            Commands::Setup(args) => {
                warn_if_deprecated_alias();
                init::cmd(args)
            }
            Commands::Config(args) => config::cmd(args),
            Commands::Task(args) => task::cmd(args).await,
            Commands::Morning(args) => morning::cmd(args).await,
            Commands::End(args) => end::cmd(args).await,
            Commands::Sum(args) => sum::cmd(args).await,
            Commands::Week(args) => week::cmd(args).await,
            Commands::Status(args) => status::cmd(args),
            Commands::Doctor(args) => doctor::cmd(args).await,
            Commands::Standup(args) => standup::cmd(args),
            Commands::Report(args) => report::cmd(args).await,
            Commands::Export(args) => export::cmd(args).await,
            Commands::Import(args) => import::cmd(args),
            Commands::Template(args) => template::cmd(args),
            Commands::Tag(args) => tag::cmd(args).await,
            Commands::SelfUpdate(args) => {
                warn_if_deprecated_alias();
                update::cmd(args).await
            }
            Commands::Watch(args) => watch::cmd(args).await,
            Commands::Pause(args) => pause::pause(args),
            Commands::Resume => pause::resume(),
            Commands::Pauses(args) => pauses::cmd(args).await,
            Commands::Note(args) => note::cmd(args),
            Commands::Day(args) => day::cmd(args),
            Commands::Calendar(args) => calendar::cmd(args),
            Commands::Undo(args) => undo::cmd(args),
            Commands::Backup(args) => backup::cmd(args),
            Commands::Restore(args) => restore::cmd(args),
            Commands::Completions { shell } => {
                use clap::CommandFactory;
                use std::io::Write;
                // Generated whole, then written: clap_complete panics on a
                // failed write in its own words, which the closed-pipe hook
                // does not know, so `kasl completions bash | head` would end
                // in a panic instead of quietly.
                let mut script = Vec::new();
                clap_complete::generate(shell, &mut Self::command(), "kasl", &mut script);
                match std::io::stdout().write_all(&script) {
                    Err(error) if output::is_a_closed_pipe_error(&error) => Ok(()),
                    written => Ok(written?),
                }
            }
            Commands::Demo(args) => demo::cmd(args),
            Commands::Server(args) => server::cmd(args).await,
            Commands::Mcp(args) => mcp::cmd(args).await,
            Commands::Inbox(args) => inbox::cmd(*args).await,
            Commands::Plugin(args) => plugin::cmd(args).await,
            Commands::ToastAction(args) => toast_action::cmd(args).await,

            // Database migrations only available in debug builds
            #[cfg(debug_assertions)]
            Commands::Migrations(args) => migrations::cmd(args),
        }
    }
}

impl Commands {
    /// Why this command cannot run on the demo, when it cannot.
    ///
    /// The demo is a data directory; these act on the machine or on a server
    /// beyond it. A watcher on the demo would record real activity into
    /// invented days, and a server connection would send invented days to a
    /// real team.
    fn refused_in_a_demo(&self) -> Option<&'static str> {
        match self {
            Commands::Watch(_) => Some("the watcher records real activity, and the demo's days are invented: run `kasl watch` without `demo`"),
            Commands::Autostart(_) => Some("autostart belongs to the machine, not to the demo: run `kasl autostart` without `demo`"),
            Commands::Server(_) => Some("the demo's days are invented and go to no team server: run `kasl server` without `demo`"),
            Commands::SelfUpdate(_) => Some("there is nothing of the demo's to update: run `kasl self-update` without `demo`"),
            Commands::ToastAction(_) => Some("the demo shows no toasts"),
            Commands::Backup(_) | Commands::Restore(_) => {
                Some("the demo's days are invented and made anew each day: run `kasl backup` and `kasl restore` without `demo`")
            }
            Commands::Doctor(_) => Some("the doctor examines this machine's kasl, and the demo's days are invented: run `kasl doctor` without `demo`"),
            _ => None,
        }
    }

    /// Whether the command only prints records - what `--anon` can be trusted on.
    ///
    /// The stand-ins are made where records are printed, so a command that
    /// writes would not be harmed by the flag; it is refused there because a
    /// stand-in is no name to act on, and a flag that silently does nothing
    /// is worse than one that says where it works.
    fn only_shows_records(&self) -> bool {
        match self {
            Commands::Status(_) | Commands::Morning(_) => true,
            Commands::Report(args) => args.only_shows(),
            Commands::Pauses(args) => args.only_shows(),
            Commands::Standup(args) => args.only_shows(),
            Commands::Note(args) => args.only_shows(),
            Commands::Task(args) => args.only_shows(),
            Commands::Inbox(args) => args.only_shows(),
            Commands::Tag(args) => args.only_shows(),
            Commands::Template(args) => args.only_shows(),
            _ => false,
        }
    }
}

/// Whether `--json` was given to the command at the end of the chain or on the way to it.
fn json_requested(matches: &clap::ArgMatches) -> bool {
    let here = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    here || matches.subcommand().is_some_and(|(_, sub)| json_requested(sub))
}

/// Old command names still accepted as aliases, with their replacements.
///
/// Removed in 2.0; until then the alias works and says so.
const DEPRECATED_ALIASES: [(&str, &str); 2] = [("init", "setup"), ("update", "self-update")];

/// Prints a rename notice when the command was invoked by its old name.
///
/// clap resolves an alias to the canonical variant without recording which
/// spelling was typed, so the first non-flag argument is what tells them
/// apart.
fn warn_if_deprecated_alias() {
    let Some(typed) = std::env::args().nth(1) else {
        return;
    };
    if let Some((old, new)) = DEPRECATED_ALIASES.iter().find(|(old, _)| *old == typed) {
        msg_warning!(Message::DeprecatedCommand(old, new));
    }
}
