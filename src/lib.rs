//! # kasl
//!
//! Work activity tracker CLI: automatic workday and break detection, task
//! management with Jira/GitLab integration, productivity reports and exports.
//!
//! ## Usage
//!
//! ```rust,no_run
//! fn main() -> std::process::ExitCode {
//!     kasl::run()
//! }
//! ```

pub mod api;
pub mod commands;
pub mod db;
pub mod libs;

/// The two processes a background watcher is made of, started with a flag
/// that is not part of the public command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Daemon {
    /// `--daemon-run`: the keeper (see [`libs::keeper`]).
    Keeper,
    /// `--daemon-work`: the watcher, as the keeper's child.
    Worker,
}

/// Runs the CLI: the shared entry point behind both the `kasl` and `ka` binaries.
///
/// Parses the command line before anything else happens, because how the run
/// prints - for a person, `--plain`, `--json` - decides what every later line
/// looks like and where it goes, the debug log included. Then handles the
/// internal `--daemon-run` and `--daemon-work` modes of the background
/// watcher, and otherwise dispatches the parsed command - on the demo's
/// records when the command line opens with `demo` (see [`libs::demo`]).
/// A command that went well at a terminal ends with a line about the
/// watcher when none is running (see [`libs::watcher_record`]).
///
/// The error a command fails with is printed here, marked for the run's style
/// (`❌` for a person, `error:` for `--plain` and `--json`), and turns into
/// exit code 1.
pub fn run() -> std::process::ExitCode {
    libs::output::quiet_on_a_closed_pipe();
    // Before anything can rename the file this process runs from.
    let _ = libs::install::program();

    // Clear the binary a previous update left behind; it is only deletable
    // once it is no longer the running image, which is now.
    libs::update::Updater::sweep_backup();

    // Intercepted before clap: this flag is how the background monitoring
    // process is launched, not part of the public command surface.
    let mut args: Vec<String> = std::env::args().collect();
    // `kasl demo <command>` is `kasl <command>` on the demo's records: the
    // word is taken out and the run entered into the demo before anything
    // resolves a path.
    if let Some(at) = libs::demo::prefix(&args) {
        args.remove(at);
        libs::demo::enter();
    }
    let daemon = match args.get(1).map(String::as_str) {
        Some("--daemon-run") => Some(Daemon::Keeper),
        Some(libs::keeper::WORKER_FLAG) => Some(Daemon::Worker),
        _ => None,
    };
    let cli = daemon.is_none().then(|| commands::Cli::from_args(&args));
    // A daemon has nobody at a terminal: what it says goes to its keeper's
    // crash record, plain - `error:` rather than an emoji.
    let style = libs::output::init(
        cli.as_ref().is_some_and(|cli| cli.json()),
        daemon.is_some() || cli.as_ref().is_some_and(|cli| cli.plain()),
    );

    // Tracing only in debug mode; otherwise log output would clutter normal
    // CLI usage. On stderr, so a debug run of `--json` still prints a
    // document stdout can parse.
    if libs::messages::macros::is_debug_mode() {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "kasl=debug".into()))
            .with_writer(std::io::stderr)
            .with_ansi(style.colour_stderr)
            .init();
    }

    let outcome = tokio::runtime::Runtime::new().map_err(anyhow::Error::from).and_then(|runtime| {
        runtime.block_on(async {
            let Some(cli) = cli else {
                return match daemon {
                    Some(Daemon::Worker) => libs::daemon::run_worker().await,
                    _ => libs::keeper::run().await,
                };
            };
            cli.prepare()?;
            // Read before the command runs: the command takes the parsed line.
            let tell_about_the_watcher = cli.may_tell_about_the_watcher() && !style.json && std::io::IsTerminal::is_terminal(&std::io::stderr());
            // The update notice is for a person at a terminal. A script would
            // wait on GitHub before its answer, a pipe would carry the notice
            // as data, and a cron job would spend the day's one check where
            // nobody reads it. Some commands never stop for it at all - see
            // `may_check_for_updates`.
            if cli.may_check_for_updates() && !style.json && std::io::IsTerminal::is_terminal(&std::io::stdout()) {
                libs::update::Updater::show_update_notification().await;
            }
            let keep_the_days_copy = cli.may_keep_the_days_copy();
            cli.dispatch().await?;
            // After the answer, so that nothing waits for it, and quietly:
            // the command was not about it, and `kasl doctor` says how old the
            // newest copy is.
            if keep_the_days_copy && let Err(error) = libs::copies::daily() {
                tracing::warn!("The day's copy of the database was not taken: {error:#}");
            }
            // Last, so it is the line left on screen: a watcher that is not
            // running is a day that is not being recorded.
            if tell_about_the_watcher {
                libs::watcher_record::tell_if_not_running();
            }
            Ok(())
        })
    });

    match outcome {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            libs::output::report_error(&error);
            std::process::ExitCode::FAILURE
        }
    }
}
