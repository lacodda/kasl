//! The keeper: the background watcher's first process, which runs the real
//! watcher as its child and starts it again when it fails.
//!
//! `kasl watch` starts the keeper detached (`--daemon-run`). The keeper takes
//! the watcher's lock and its PID file, and runs the watcher itself
//! (`--daemon-work`) as a child: the monitor, the inbox poller, the toast
//! mailbox, the pulse. When the child ends with a failure - a panic, an
//! error, a dead input listener, a signal - the keeper writes the crash down
//! in the watcher's record with the child's last words, waits a little, and
//! starts it again. A watcher that keeps crashing is given up on after
//! [`GIVE_UP_AFTER`] crashes in [`CRASH_WINDOW`], so a broken setup does not
//! spin; `kasl doctor` and every command then say so.
//!
//! The keeper does nothing else - no database, no config, no network - so
//! there is little left in it to crash. Its child lives on the keeper's
//! stdin pipe: the pipe closes when the keeper ends, however it ends, and
//! the child leaves with it - so stopping the keeper (`kasl watch --stop`)
//! stops the watcher, and a killed keeper leaves no orphan recording alone.
//!
//! Why a keeper rather than the OS's own restart: ADR 0019.

use crate::libs::daemon::{self, Registration, WatcherLock};
use crate::libs::watcher_record::{self, Crash};
use anyhow::{Result, bail};
use std::collections::VecDeque;
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tracing::{info, warn};

/// The flag the keeper starts its child with; intercepted before clap.
pub const WORKER_FLAG: &str = "--daemon-work";

/// The window in which crashes are counted towards giving up.
pub const CRASH_WINDOW: Duration = Duration::from_secs(10 * 60);

/// Crashes within [`CRASH_WINDOW`] after which the keeper stops trying.
pub const GIVE_UP_AFTER: usize = 5;

/// How long to wait before each restart: the first is quick, because every
/// minute without a watcher is a minute of the day not recorded; later ones
/// back off, because a watcher that crashes at once again is not helped by
/// being hurried.
const RESTART_DELAYS: [Duration; 4] = [
    Duration::from_secs(5),
    Duration::from_secs(15),
    Duration::from_secs(30),
    Duration::from_secs(60),
];

/// How many of the child's last stderr lines are kept for its crash record.
const LAST_WORDS: usize = 40;

/// How long a stopped child gets to leave before it is killed.
const STOP_GRACE: Duration = Duration::from_millis(800);

/// What to do after a crash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Start the watcher again after this long.
    Restart(Duration),
    /// Too many crashes too close together: stop trying.
    GiveUp,
}

/// The crashes the keeper has seen recently, and what each one calls for.
#[derive(Debug, Default)]
pub struct Restarts {
    recent: VecDeque<Instant>,
}

impl Restarts {
    /// Notes a crash at `now` and says what to do about it.
    pub fn after_crash(&mut self, now: Instant) -> Next {
        while self.recent.front().is_some_and(|at| now.duration_since(*at) > CRASH_WINDOW) {
            self.recent.pop_front();
        }
        self.recent.push_back(now);
        if self.recent.len() >= GIVE_UP_AFTER {
            return Next::GiveUp;
        }
        Next::Restart(RESTART_DELAYS[(self.recent.len() - 1).min(RESTART_DELAYS.len() - 1)])
    }
}

/// How a process ended, in words.
pub fn describe_exit(status: &ExitStatus) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return format!("killed by signal {signal}");
        }
    }
    match status.code() {
        Some(code) => {
            #[cfg(windows)]
            {
                if !(0..=0xFFFF).contains(&code) {
                    // An NTSTATUS: 0xC0000005 is an access violation, 0xC00000FD a stack overflow.
                    return format!("exit code {:#010X}", code as u32);
                }
            }
            format!("exit code {code}")
        }
        None => "ended without an exit code".to_string(),
    }
}

/// The keeper's whole life: `kasl --daemon-run`.
///
/// Returns when the watcher ends on its own, when the keeper is told to
/// stop, or - as an error - when the watcher is given up on.
pub async fn run() -> Result<()> {
    // A second keeper leaves quietly: the one holding the lock is already
    // doing this job, and the PID file is its to own.
    let Some(_lock) = WatcherLock::acquire()? else {
        info!("Another watcher holds the lock; exiting");
        return Ok(());
    };
    let registration = Registration::take()?;

    let stop = daemon::shutdown_signal();
    tokio::pin!(stop);
    let mut restarts = Restarts::default();

    loop {
        // Renewed for every child: the PID file's time is when the watcher
        // now running started, which is what tells a pause it opened from
        // one a crashed child left open (ADR 0012).
        registration.renew()?;

        let mut child = match spawn_worker() {
            Ok(child) => child,
            Err(error) => {
                // The executable is gone - a package manager moved it - or
                // the system refused a process: a crash all the same, and
                // counted towards giving up like one.
                let reason = format!("error: cannot start the watcher: {error:#}");
                match note_crash(&mut restarts, "did not start".to_string(), &reason) {
                    Next::Restart(delay) => {
                        tokio::select! {
                            _ = tokio::time::sleep(delay) => continue,
                            _ = &mut stop => return Ok(()),
                        }
                    }
                    Next::GiveUp => bail!("{reason}"),
                }
            }
        };
        // Held, never written to: its end closing is the child's cue to leave.
        let pipe = child.stdin.take();
        let last_words = child.stderr.take().map(|stderr| tokio::spawn(collect_last_words(stderr)));

        tokio::select! {
            status = child.wait() => {
                let status = status?;
                let words = match last_words {
                    Some(task) => task.await.unwrap_or_default(),
                    None => String::new(),
                };
                drop(pipe);
                if status.success() {
                    info!("The watcher ended on its own");
                    return Ok(());
                }
                match note_crash(&mut restarts, describe_exit(&status), &words) {
                    Next::Restart(delay) => {
                        tokio::select! {
                            _ = tokio::time::sleep(delay) => {}
                            _ = &mut stop => return Ok(()),
                        }
                    }
                    Next::GiveUp => bail!(
                        "the watcher crashed {GIVE_UP_AFTER} times within {} minutes and is not started again: {}",
                        CRASH_WINDOW.as_secs() / 60,
                        Crash::new(watcher_record::now(), describe_exit(&status), &words, true).summary()
                    ),
                }
            }
            _ = &mut stop => {
                drop(pipe);
                if tokio::time::timeout(STOP_GRACE, child.wait()).await.is_err() {
                    let _ = child.kill().await;
                }
                return Ok(());
            }
        }
    }
}

/// Writes a crash down and says what comes next.
fn note_crash(restarts: &mut Restarts, exit: String, words: &str) -> Next {
    let next = restarts.after_crash(Instant::now());
    let crash = Crash::new(watcher_record::now(), exit, words, next == Next::GiveUp);
    warn!("The watcher crashed ({}): {}", crash.exit, crash.summary());
    if let Err(error) = watcher_record::crashed(crash) {
        warn!("The crash could not be written down: {error:#}");
    }
    next
}

/// Starts the watcher as this keeper's child.
fn spawn_worker() -> Result<tokio::process::Child> {
    let exe = crate::libs::install::program()?;
    let mut command = tokio::process::Command::new(exe);
    command
        .arg(WORKER_FLAG)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        // No console of its own, like the keeper.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    Ok(command.spawn()?)
}

/// Reads the child's stderr to its end, keeping the last [`LAST_WORDS`] lines.
async fn collect_last_words(stderr: tokio::process::ChildStderr) -> String {
    let mut lines = BufReader::new(stderr).lines();
    let mut kept: VecDeque<String> = VecDeque::with_capacity(LAST_WORDS);
    loop {
        match lines.next_line().await {
            Ok(Some(line)) => {
                if kept.len() == LAST_WORDS {
                    kept.pop_front();
                }
                kept.push_back(line);
            }
            Ok(None) => break,
            // Not UTF-8, or the pipe broke: what was read is what there is.
            Err(_) => break,
        }
    }
    kept.into_iter().collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_restart_is_quick_and_later_ones_back_off() {
        let start = Instant::now();
        let mut restarts = Restarts::default();
        assert_eq!(restarts.after_crash(start), Next::Restart(Duration::from_secs(5)));
        assert_eq!(restarts.after_crash(start + Duration::from_secs(10)), Next::Restart(Duration::from_secs(15)));
        assert_eq!(restarts.after_crash(start + Duration::from_secs(30)), Next::Restart(Duration::from_secs(30)));
        assert_eq!(restarts.after_crash(start + Duration::from_secs(70)), Next::Restart(Duration::from_secs(60)));
    }

    #[test]
    fn five_crashes_within_ten_minutes_are_given_up_on() {
        let start = Instant::now();
        let mut restarts = Restarts::default();
        for minute in 0..4 {
            assert!(matches!(restarts.after_crash(start + Duration::from_secs(minute * 60)), Next::Restart(_)));
        }
        assert_eq!(restarts.after_crash(start + Duration::from_secs(5 * 60)), Next::GiveUp);
    }

    #[test]
    fn crashes_far_apart_are_restarted_for_ever() {
        // A crash a day is a bug to fix, not a reason to stop recording.
        let start = Instant::now();
        let mut restarts = Restarts::default();
        for hour in 0..24 {
            assert_eq!(
                restarts.after_crash(start + Duration::from_secs(hour * 3600)),
                Next::Restart(Duration::from_secs(5)),
                "crash {hour}"
            );
        }
    }

    #[test]
    fn an_exit_is_said_in_words() {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            assert_eq!(describe_exit(&ExitStatus::from_raw(101 << 8)), "exit code 101");
            assert_eq!(describe_exit(&ExitStatus::from_raw(9)), "killed by signal 9");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::ExitStatusExt;
            assert_eq!(describe_exit(&ExitStatus::from_raw(101)), "exit code 101");
            assert_eq!(describe_exit(&ExitStatus::from_raw(0xC000_0005)), "exit code 0xC0000005");
        }
    }
}
