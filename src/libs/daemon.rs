//! Background process management for `kasl watch`: spawn detached, track by
//! PID file, stop, and the watcher itself - the monitor with its siblings,
//! the Jira inbox poller, the toast mailbox, the day's nudges and the
//! kasl-server pulse.
//!
//! A watcher runs one of two ways, and both register the same way (the lock,
//! the PID file, the start in the watcher's record) and run the same
//! [`run_watcher`]:
//!
//! - **in the background** - `kasl watch` starts a keeper detached
//!   ([`crate::libs::keeper`]), which runs the watcher as its child
//!   ([`run_worker`]) and starts it again when it crashes;
//! - **in the foreground** - `kasl watch --foreground` ([`run_foreground`]),
//!   for debugging, and for a service manager that does the keeping itself
//!   (the systemd unit `kasl autostart enable` writes on Linux).
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::libs::daemon;
//!
//! daemon::spawn()?;                           // Start background monitoring
//! daemon::stop()?;                            // Stop background monitoring
//! # Ok(())
//! # }
//! ```

use crate::libs::config::Config;
use crate::libs::data_storage::DataStorage;
use crate::libs::messages::Message;
use crate::libs::monitor::Monitor;
use crate::libs::watcher_record::{self, Crash};
use crate::{msg_bail_anyhow, msg_error_anyhow, msg_info, msg_print, msg_warning};
use anyhow::{Result, anyhow};
use std::future::Future;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tracing::{debug, info, instrument, warn};

/// PID file in the app data directory; written by the watcher that holds
/// [`WatcherLock`], removed on its shutdown, and what `--stop` reads.
const PID_FILE: &str = "kasl-watch.pid";

/// Lock file in the app data directory, held for a watcher's whole life.
const LOCK_FILE: &str = "kasl-watch.lock";

/// Proof that this process is the one watcher for this user.
///
/// Two watchers are two pollers with two toast budgets, and every toast
/// shown twice; they also count the same activity into one database. The PID
/// file cannot prevent that: it is read and written by whoever starts a
/// watcher, and two starts at the same moment (a scheduled task and a Run
/// key both firing at login) both read "nobody" and both write. An exclusive
/// lock on a file is taken atomically by the OS and let go by the OS when
/// the process dies however it dies, so there is no stale state to clean up.
///
/// The lock sits in the data directory, not beside the binary: two copies of
/// kasl installed in two places share one data directory and one lock.
#[derive(Debug)]
pub struct WatcherLock {
    _file: std::fs::File,
}

impl WatcherLock {
    /// Takes the lock, or returns `None` when another watcher holds it.
    pub fn acquire() -> Result<Option<Self>> {
        let path = DataStorage::new().get_path(LOCK_FILE)?;
        let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }
}

/// The PID the PID file names, if it names one.
fn recorded_pid() -> Option<String> {
    let path = DataStorage::new().get_path(PID_FILE).ok()?;
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// A watcher's registration: its PID in the PID file, its start in the
/// watcher's record. Taken by whoever holds [`WatcherLock`]; the PID file is
/// removed again when it is dropped.
///
/// Written by the lock's holder rather than only by whoever spawned it:
/// when two starts race, the spawner's write may name the loser.
#[derive(Debug)]
pub struct Registration {
    pid_path: PathBuf,
}

impl Registration {
    /// Writes this process into the PID file and its start into the record;
    /// a stop by hand, if there was one, is over.
    pub fn take() -> Result<Self> {
        let registration = Self {
            pid_path: DataStorage::new().get_path(PID_FILE)?,
        };
        registration.renew()?;
        if let Err(error) = watcher_record::started(watcher_record::now()) {
            // The record explains an absence; failing to write it must not
            // keep the watcher from recording the day.
            warn!("The watcher's start could not be written down: {error:#}");
        }
        Ok(registration)
    }

    /// Writes the PID file again, so its time is now: when the watcher that
    /// runs from here on started (see [`running_since`]).
    pub fn renew(&self) -> Result<()> {
        std::fs::write(&self.pid_path, std::process::id().to_string())?;
        Ok(())
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        // Only a file that still names this process: a watcher started since
        // owns the file now.
        if recorded_pid().as_deref() == Some(std::process::id().to_string().as_str()) {
            let _ = std::fs::remove_file(&self.pid_path);
        }
    }
}

/// Resolves when this process is asked to stop: SIGTERM or SIGINT on Unix,
/// Ctrl+C or the console closing on Windows.
///
/// A signal that cannot be listened for is never a reason to stop: the
/// future then waits for ever, and the watcher keeps recording.
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match (signal(SignalKind::terminate()), signal(SignalKind::interrupt())) {
            (Ok(mut sigterm), Ok(mut sigint)) => {
                tokio::select! {
                    _ = sigterm.recv() => info!("{}", Message::WatcherReceivedSigterm),
                    _ = sigint.recv() => info!("{}", Message::WatcherReceivedSigint),
                }
            }
            (Err(error), _) | (_, Err(error)) => {
                warn!("Cannot listen for SIGTERM/SIGINT: {error}");
                std::future::pending::<()>().await;
            }
        }
    }

    #[cfg(windows)]
    {
        match tokio::signal::ctrl_c().await {
            Ok(()) => info!("{}", Message::WatcherReceivedCtrlC),
            Err(error) => {
                warn!("{}", Message::WatcherCtrlCListenFailed(error.to_string()));
                std::future::pending::<()>().await;
            }
        }
    }

    #[cfg(not(any(unix, windows)))]
    {
        warn!("{}", Message::WatcherSignalHandlingNotSupported);
        std::future::pending::<()>().await;
    }
}

/// The watcher itself: the monitor and its siblings, until `stop` resolves
/// or a part of it fails.
///
/// Every part runs for as long as the watcher does, so any of them ending is
/// a failure - a panic in the inbox poller would otherwise leave a watcher
/// that records the day and never syncs again, and nobody would know. The
/// watcher then ends whole, with the part's own words, and whoever keeps it
/// starts it again whole.
pub async fn run_watcher(stop: impl Future<Output = ()>) -> Result<()> {
    let mut monitor = new_monitor()?;
    let mut pulse = tokio::spawn(crate::libs::pulse::run(monitor.pause_flag()));
    // What the day itself has to say: a break due, the day left open.
    let mut nudges = tokio::spawn(crate::libs::nudges::run(monitor.away_flag()));
    let mut monitor_task = tokio::spawn(async move { monitor.run().await });
    // The one key that takes a pause, where there is one.
    let mut hotkey = tokio::spawn(crate::libs::hotkey::run());
    // Poll the inbox on its own cadence, independent of the monitor.
    let mut inbox = tokio::spawn(crate::libs::inbox::run_poller());
    // Toast buttons are answered on their own, much faster cadence: this is
    // the task that makes the watcher the one that receives a click.
    let mut mailbox = tokio::spawn(crate::libs::inbox::run_mailbox_watcher());
    // The database is the only place the days are in: a copy of it each day.
    let mut copies = tokio::spawn(crate::libs::copies::run());

    let outcome = tokio::select! {
        result = &mut monitor_task => match result {
            Ok(Ok(())) => {
                msg_info!(Message::MonitorExitedNormally);
                Ok(())
            }
            Ok(Err(error)) => Err(error.context("the monitor stopped")),
            Err(error) => Err(part_ended("monitor", error)),
        },
        result = &mut inbox => Err(part_ended("inbox poller", result.err())),
        result = &mut mailbox => Err(part_ended("toast mailbox", result.err())),
        result = &mut pulse => Err(part_ended("pulse", result.err())),
        result = &mut nudges => Err(part_ended("day's nudges", result.err())),
        result = &mut hotkey => Err(part_ended("hotkey", result.err())),
        result = &mut copies => Err(part_ended("daily copies", result.err())),
        _ = stop => {
            msg_info!(Message::MonitorShuttingDown);
            Ok(())
        }
    };

    monitor_task.abort();
    inbox.abort();
    mailbox.abort();
    pulse.abort();
    nudges.abort();
    hotkey.abort();
    copies.abort();
    outcome
}

/// The error a part of the watcher ending is, with its panic's message when it panicked.
fn part_ended(part: &str, error: impl Into<Option<tokio::task::JoinError>>) -> anyhow::Error {
    match error.into() {
        Some(error) if error.is_panic() => {
            let payload = error.into_panic();
            let message = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("no message");
            anyhow!("the {part} panicked: {message}")
        }
        Some(error) => anyhow!("the {part} ended: {error}"),
        None => anyhow!("the {part} ended, and it is meant to run for as long as the watcher does"),
    }
}

/// The watcher as the keeper's child: `kasl --daemon-work`.
///
/// It leaves when its keeper does: the keeper holds this process's stdin
/// open and never writes to it, so the end of stdin is the keeper gone -
/// stopped by `kasl watch --stop`, or killed. A failure ends it with an
/// error on stderr and a failed exit, which the keeper reads as a crash.
#[instrument]
pub async fn run_worker() -> Result<()> {
    let (keeper_gone, keeper_gone_rx) = tokio::sync::oneshot::channel::<()>();
    std::thread::spawn(move || {
        use std::io::Read;
        let mut sink = [0u8; 64];
        let mut stdin = std::io::stdin();
        while matches!(stdin.read(&mut sink), Ok(read) if read > 0) {}
        let _ = keeper_gone.send(());
    });
    let stop = async move {
        tokio::select! {
            _ = keeper_gone_rx => debug!("The keeper is gone; leaving"),
            _ = shutdown_signal() => {}
        }
    };
    run_watcher(stop).await
}

/// The watcher in this terminal: `kasl watch --foreground`.
///
/// Registered like a background one, so `kasl status`, `kasl doctor` and
/// `kasl watch --stop` see it. Nobody keeps it, so it writes its own crash
/// down - for a service manager that starts it again, the record is where
/// `kasl doctor` finds why.
#[instrument]
pub async fn run_foreground() -> Result<()> {
    // A foreground watcher beside a background one would poll Jira and
    // toast twice; the one already running is stopped first on purpose.
    let Some(_lock) = WatcherLock::acquire()? else {
        msg_bail_anyhow!(Message::WatcherAlreadyRunning);
    };
    let _registration = Registration::take()?;
    msg_print!(Message::WatcherStartingForeground);

    let outcome = run_watcher(shutdown_signal()).await;
    if let Err(error) = &outcome {
        let crash = Crash::new(watcher_record::now(), "ended with an error", &format!("error: {error:#}"), false);
        if let Err(record_error) = watcher_record::crashed(crash) {
            warn!("The crash could not be written down: {record_error:#}");
        }
    }
    outcome
}

/// Builds the monitor from the config, with defaults for missing sections.
fn new_monitor() -> Result<Monitor> {
    let config = Config::read().map_err(|error| error.context("cannot read the config"))?;
    Monitor::new(config.monitor.unwrap_or_default()).map_err(|error| error.context("cannot start the monitor"))
}

/// Re-launches the current executable detached (`--daemon-run`), first
/// stopping any daemon the PID file points at, and records the new PID.
/// Detachment is `setsid` on Unix, `CREATE_NO_WINDOW` on Windows; a
/// failed stop of the old daemon is a warning, not a blocker.
///
/// ```rust,no_run
/// # fn main() -> anyhow::Result<()> {
/// use kasl::libs::daemon;
///
/// // Start background monitoring
/// daemon::spawn()?;
/// println!("Background monitoring started");
/// # Ok(())
/// # }
/// ```
#[instrument]
pub fn spawn() -> Result<()> {
    debug!("Attempting to spawn daemon process");
    let pid_path = DataStorage::new().get_path(PID_FILE)?;

    // Check if a daemon is already running and stop it
    // This ensures only one daemon instance is active at a time
    if pid_path.exists()
        && let Ok(pid_str) = std::fs::read_to_string(&pid_path)
    {
        msg_info!(Message::WatcherStoppingExisting(pid_str.trim().to_string()));

        // Try to stop the existing daemon
        if let Err(e) = stop_internal() {
            msg_warning!(Message::WatcherFailedToStopExisting(e.to_string()));
            // Remove the PID file anyway in case the process is already dead
            let _ = std::fs::remove_file(&pid_path);
        }

        // Give the old process time to clean up
        std::thread::sleep(Duration::from_millis(1000));
    }

    // Get the current executable path for spawning
    let current_exe = std::env::current_exe().unwrap_or_else(|_| panic!("{}", Message::FailedToGetCurrentExecutable.to_string()));

    // The daemon outlives this command, so it gets none of its stdio: an
    // inherited stdout prints the monitor's chatter into whatever ran
    // `watch`, and an inherited pipe keeps a caller that reads to the end
    // (self-update, an installer, a script) waiting for as long as the
    // daemon lives.

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        // Spawn daemon process with session detachment
        let mut command = std::process::Command::new(current_exe);
        command.arg("--daemon-run").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // SAFETY: setsid is async-signal-safe and touches no shared state,
        // which is all pre_exec requires between fork and exec.
        unsafe {
            command.pre_exec(|| {
                // Detach from the current session to become a daemon
                // This ensures the process continues running after parent exits
                nix::unistd::setsid()?;
                Ok(())
            });
        }
        let child = command.spawn()?;

        report_spawned(child)?;
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        // Windows-specific flags for background process creation
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        stop_inheriting_stdio();

        // Spawn daemon process without console window
        let child = std::process::Command::new(current_exe)
            .arg("--daemon-run")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;

        report_spawned(child)?;
    }

    #[cfg(not(any(unix, windows)))]
    {
        // Platform not supported for daemon mode
        msg_bail_anyhow!(Message::DaemonModeNotSupported);
    }

    Ok(())
}

/// How long `spawn` waits for its child to take the lock and say so.
const REGISTER_TIMEOUT: Duration = Duration::from_secs(5);

/// Waits until the spawned watcher has registered itself, and says what happened.
///
/// The child writes the PID file once it holds [`WatcherLock`], so a PID
/// file naming the child means it is the watcher. A child that exits first
/// lost the lock to a watcher this `spawn` did not know about - one started
/// by another copy of kasl, or at the same moment - and saying "started"
/// would name a process that is already gone.
fn report_spawned(mut child: std::process::Child) -> Result<()> {
    let pid = child.id();
    let deadline = std::time::Instant::now() + REGISTER_TIMEOUT;
    while std::time::Instant::now() < deadline {
        if recorded_pid().as_deref() == Some(pid.to_string().as_str()) {
            msg_info!(Message::WatcherStarted(pid));
            return Ok(());
        }
        if child.try_wait()?.is_some() {
            msg_info!(Message::WatcherAlreadyRunningPid(recorded_pid().unwrap_or_else(|| "?".to_string())));
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // Still alive and still not registered: slow to start, not refused.
    msg_info!(Message::WatcherStarted(pid));
    Ok(())
}

/// True when the PID file exists, parses, and names a live process.
pub fn is_running() -> bool {
    let pid_path = match DataStorage::new().get_path(PID_FILE) {
        Ok(path) => path,
        Err(_) => return false,
    };

    // Check if PID file exists
    if !pid_path.exists() {
        return false;
    }

    // Read and parse the PID from the file
    let pid_str = match std::fs::read_to_string(&pid_path) {
        Ok(content) => content,
        Err(_) => return false,
    };

    let pid: u32 = match pid_str.trim().parse() {
        Ok(pid) => pid,
        Err(_) => return false,
    };

    // Check if process is actually running
    is_kasl_process(pid)
}

/// The PID of the running watcher; `None` when no watcher runs.
pub fn running_pid() -> Option<u32> {
    if !is_running() {
        return None;
    }
    recorded_pid()?.parse().ok()
}

/// When the running watcher started, local time; `None` when no watcher runs.
///
/// Read off the PID file, which the watcher writes as it takes the lock and
/// before its monitor sees a single event, so everything this watcher has
/// recorded is stamped at or after this moment. That is what tells a pause
/// it has open from one an earlier watcher left open when it was killed
/// mid-pause: such a row keeps `end IS NULL` for good, and only the running
/// watcher can close the pause it opened.
pub fn running_since() -> Option<chrono::NaiveDateTime> {
    if !is_running() {
        return None;
    }
    let path = DataStorage::new().get_path(PID_FILE).ok()?;
    let written = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(chrono::DateTime::<chrono::Local>::from(written).naive_local())
}

/// Keeps this process's standard handles out of the daemon it spawns.
///
/// `Stdio::null()` decides what the child calls its stdout, not which
/// handles it carries: std spawns with handle inheritance on, and a pipe
/// this process was given is inheritable, so the daemon would hold the
/// caller's pipe open for its whole life and a caller reading to the end
/// would never finish. Unix closes them on exec by itself. `watch` exits
/// right after spawning, so its own handles lose nothing.
#[cfg(windows)]
fn stop_inheriting_stdio() {
    use winapi::um::handleapi::{INVALID_HANDLE_VALUE, SetHandleInformation};
    use winapi::um::processenv::GetStdHandle;
    use winapi::um::winbase::{HANDLE_FLAG_INHERIT, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};

    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle has no preconditions; SetHandleInformation is
        // only called on a handle it returned, and fails harmlessly on one
        // that is not inheritable to begin with.
        unsafe {
            let handle = GetStdHandle(which);
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// Whether `pid` is a live kasl process - the only kind `stop` may kill.
///
/// A PID file outlives its process whenever the watcher is killed rather
/// than stopped (an installer, Task Manager, a crash), and the OS hands the
/// number to the next process that starts. Killing by the number alone then
/// hits whatever runs under it now, or fails on a process that is still
/// being torn down. The image name is what makes the number ours.
fn is_kasl_process(pid: u32) -> bool {
    #[cfg(windows)]
    {
        use winapi::shared::minwindef::DWORD;
        use winapi::um::handleapi::CloseHandle;
        use winapi::um::processthreadsapi::{GetExitCodeProcess, OpenProcess};
        use winapi::um::winbase::QueryFullProcessImageNameW;
        use winapi::um::winnt::PROCESS_QUERY_LIMITED_INFORMATION;

        const STILL_ACTIVE: DWORD = 259;

        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            let mut exit_code: DWORD = 0;
            let alive = GetExitCodeProcess(handle, &mut exit_code) != 0 && exit_code == STILL_ACTIVE;
            let mut buffer = [0u16; 1024];
            let mut len = buffer.len() as DWORD;
            let named = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len) != 0;
            CloseHandle(handle);
            alive && named && is_kasl_image(&String::from_utf16_lossy(&buffer[..len as usize]))
        }
    }

    #[cfg(unix)]
    {
        let pid = pid.to_string();
        match std::process::Command::new("ps").args(["-p", pid.as_str(), "-o", "comm="]).output() {
            Ok(output) if output.status.success() => is_kasl_image(String::from_utf8_lossy(&output.stdout).trim()),
            _ => false,
        }
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

/// Whether an executable path or process name is kasl or its `ka` alias.
fn is_kasl_image(image: &str) -> bool {
    let stem = std::path::Path::new(image)
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    stem == "kasl" || stem == "ka"
}

/// Stops the daemon; "already stopped" counts as success, so cleanup
/// scripts can call it unconditionally.
///
/// ```rust,no_run
/// # fn main() -> anyhow::Result<()> {
/// use kasl::libs::daemon;
///
/// daemon::stop()?;
/// println!("Monitoring stopped");
/// # Ok(())
/// # }
/// ```
pub fn stop() -> Result<()> {
    match stop_internal() {
        Ok(()) => Ok(()),
        Err(e) => {
            // If the daemon wasn't running, that's okay
            // This provides a better user experience than reporting errors
            if e.to_string().contains("not found") || e.to_string().contains("not running") {
                msg_info!(Message::WatcherNotRunning);
                Ok(())
            } else {
                Err(e)
            }
        }
    }
}

/// Termination with precise errors, shared by [`stop`] and [`spawn`];
/// the PID file is removed even when the process is already gone.
fn stop_internal() -> Result<()> {
    let pid_path = DataStorage::new().get_path(PID_FILE)?;

    // The daemon removes its own PID file on shutdown, so every file
    // operation below can race with a dying daemon: a file that has
    // disappeared at any step means the watcher is already stopped.
    let pid_str = match std::fs::read_to_string(&pid_path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            msg_bail_anyhow!(Message::WatcherNotRunningPidNotFound);
        }
        Err(e) => return Err(e.into()),
    };
    let pid: u32 = pid_str.trim().parse().map_err(|_| msg_error_anyhow!(Message::InvalidPidFileContent))?;

    // Attempt to terminate the process - only if the number still names one
    // of ours; otherwise the file is stale and removing it is the whole job.
    let killed = is_kasl_process(pid) && kill_process(pid)?;

    // Clean up the PID file regardless of whether the process was found
    // This prevents stale PID files from interfering with future operations
    if let Err(e) = std::fs::remove_file(&pid_path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e.into());
    }

    if killed {
        msg_info!(Message::WatcherStopped(pid));
    } else {
        // The process was already gone; removing the stale PID file is all
        // that stopping requires, so this is a success, not an error.
        msg_info!(Message::WatcherNotRunning);
    }
    Ok(())
}

/// Terminates the process via `TerminateProcess` - Windows has no
/// SIGTERM equivalent, so forceful is the reliable option. Returns
/// `Ok(false)` when the process does not exist.
#[cfg(windows)]
fn kill_process(pid: u32) -> Result<bool> {
    use winapi::um::errhandlingapi::GetLastError;
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::{OpenProcess, TerminateProcess};
    use winapi::um::winnt::PROCESS_TERMINATE;

    unsafe {
        // Open a handle to the target process with termination rights
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if handle.is_null() {
            let error = GetLastError();
            if error == 87 {
                // ERROR_INVALID_PARAMETER - process doesn't exist
                return Ok(false);
            }
            msg_bail_anyhow!(Message::FailedToOpenProcess(error));
        }

        // Attempt to terminate the process
        let result = TerminateProcess(handle, 0);

        // Always close the handle to prevent resource leaks
        CloseHandle(handle);

        if result == 0 {
            // Termination failed - get error details
            let error = GetLastError();
            msg_bail_anyhow!(Message::FailedToTerminateProcess(error));
        } else {
            // Give the process time to actually terminate
            std::thread::sleep(Duration::from_millis(100));
            Ok(true)
        }
    }
}

/// SIGTERM first, up to a second of grace, then SIGKILL; uses `ps` and
/// `kill` rather than raw syscalls. Returns `Ok(false)` when the process
/// does not exist.
#[cfg(unix)]
fn kill_process(pid: u32) -> Result<bool> {
    use std::process::Command;

    // Check if process exists using ps
    let output = Command::new("ps").arg("-p").arg(pid.to_string()).output()?;

    if !output.status.success() {
        // Process doesn't exist
        return Ok(false);
    }

    // Send SIGTERM for graceful shutdown
    Command::new("kill").arg("-TERM").arg(pid.to_string()).output()?;

    // Give the process time to terminate gracefully
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(100));

        // Check if process still exists
        let check = Command::new("ps").arg("-p").arg(pid.to_string()).output()?;

        if !check.status.success() {
            // Process terminated gracefully
            return Ok(true);
        }
    }

    // Process didn't terminate gracefully, force kill
    Command::new("kill").arg("-9").arg(pid.to_string()).output()?;

    // Give a brief moment for forced termination
    std::thread::sleep(Duration::from_millis(100));
    Ok(true)
}

#[cfg(not(any(unix, windows)))]
fn kill_process(_pid: u32) -> Result<bool> {
    msg_bail_anyhow!(Message::ProcessTerminationNotSupported);
}
