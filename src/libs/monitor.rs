//! The activity monitor: input events in, workdays and pauses out.
//!
//! A background thread listens to raw input via `rdev` and notes when it came
//! ([`Input`]); the async loop looks at that once a `poll_interval`
//! ([`Monitor::tick`]) and drives a two-state machine (Active / InPause) that
//! writes workday and pause records.
//!
//! What counts as quiet is measured on a clock that goes on while the machine
//! sleeps ([`crate::libs::clock`]), so a closed lid is a pause like any other,
//! and it begins at the last input before it.
//!
//! ```rust,no_run
//! # async fn f() -> anyhow::Result<()> {
//! use kasl::libs::config::MonitorConfig;
//! use kasl::libs::monitor::Monitor;
//!
//! let config = MonitorConfig {
//!     pause_threshold: 120,
//!     activity_threshold: 60,
//!     poll_interval: 1000,
//!     min_pause_duration: 30,
//!     min_work_interval: 15,
//!     ..Default::default()
//! };
//!
//! let mut monitor = Monitor::new(config)?;
//! monitor.run().await?;
//! # Ok(())
//! # }
//! ```

use crate::db::pauses::Pauses;
use crate::db::workdays::Workdays;
use crate::libs::clock::{Moment, since_boot};
use crate::libs::config::MonitorConfig;
use crate::libs::messages::Message;
use crate::{msg_error, msg_info};
use anyhow::Result;
use rdev::{EventType, listen};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::time::{self, Duration};
use tracing::{Level, debug, info, instrument, span, warn};

/// How often the monitor notes that it is still in its pause.
const SEEN_EVERY: Duration = Duration::from_secs(60);

/// The two states the loop moves between.
#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    /// Input seen recently; workday end keeps advancing.
    Active,

    /// Inactivity crossed the threshold; waiting for input to close the pause.
    InPause,
}

/// When the keyboard and the mouse were used, on the clock that counts sleep.
///
/// Written by the listener's thread on every event, read by the loop.
#[derive(Debug, Clone, Copy)]
pub struct Input {
    /// When input was last seen.
    last: Duration,

    /// Start of the current sustained-activity streak, or `None`.
    ///
    /// Set on the first input after quiet, cleared by a quiet as long as a
    /// pause and when a workday is created. Requiring the streak to outlast
    /// `activity_threshold` keeps a stray mouse nudge from starting a workday.
    streak: Option<Duration>,
}

impl Input {
    /// Takes one event.
    pub fn note(&mut self, at: Duration) {
        self.last = at;
        self.streak.get_or_insert(at);
    }
}

/// The monitor's moving parts: config, database handles, and what the input
/// thread writes.
pub struct Monitor {
    /// Thresholds and intervals; changes require a restart to apply.
    pub config: MonitorConfig,

    /// Pause table handle.
    pub pauses: Pauses,

    /// Workday table handle.
    pub workdays: Workdays,

    /// The input seen; shared with the listener's thread.
    pub input: Arc<Mutex<Input>>,

    /// The last input the loop has dealt with, on both clocks.
    ///
    /// Read off the wall clock at the first look after it, so a pause begins
    /// at the time the clock showed then - whatever happened to the clock or
    /// its time zone while the machine slept.
    worked: Moment,

    /// Current loop state.
    state: State,

    /// Whether the loop is inside a pause, readable from outside it.
    ///
    /// The pulse needs to know whether someone is on a break right now, and
    /// the loop is the only thing that does: the pauses table cannot say,
    /// because a pause left open by a watcher that was killed mid-break stays
    /// open there long after the person came back.
    in_pause: Arc<AtomicBool>,

    /// When the open pause was last noted as seen ([`Pauses::mark_seen`]).
    seen_noted: Option<Duration>,

    /// Why the input listener stopped, once it has.
    ///
    /// Written by the listener's thread as it ends - on an error from the
    /// input layer or a panic - and read by the loop, which ends the watcher
    /// with it: a watcher whose listener is gone hears no input and would
    /// record one pause that never ends.
    listener_stopped: Arc<Mutex<Option<String>>>,
}

impl Monitor {
    /// Opens the database handles, and closes what a stopped watcher left open.
    ///
    /// Nothing is listened to yet: [`Monitor::run`] starts that.
    ///
    /// ```rust,no_run
    /// # async fn f() -> anyhow::Result<()> {
    /// use kasl::libs::config::MonitorConfig;
    /// use kasl::libs::monitor::Monitor;
    ///
    /// let config = MonitorConfig::default();
    /// let mut monitor = Monitor::new(config)?;
    /// monitor.run().await?;
    /// # Ok(())
    /// # }
    /// ```
    #[instrument(skip(config))]
    pub fn new(config: MonitorConfig) -> Result<Self> {
        let span = span!(Level::INFO, "monitor_init");
        let _enter = span.enter();

        debug!("Initializing monitor with config: {:?}", config);

        let pauses = Pauses::new()?;
        let workdays = Workdays::new()?;

        // A pause open now was opened by a watcher that is gone: this one has
        // opened nothing yet. It closes where that watcher was last seen in it.
        match pauses.close_left_open(None) {
            Ok(0) => {}
            Ok(closed) => info!("Closed {closed} pause(s) a stopped watcher left open"),
            Err(error) => warn!("The pauses a stopped watcher left open could not be closed: {error:#}"),
        }

        let now = Moment::now();
        Ok(Monitor {
            config,
            pauses,
            workdays,
            input: Arc::new(Mutex::new(Input {
                last: now.counted,
                streak: None,
            })),
            worked: now,
            state: State::Active,
            in_pause: Arc::new(AtomicBool::new(false)),
            seen_noted: None,
            listener_stopped: Arc::new(Mutex::new(None)),
        })
    }

    /// Spawns the thread that hears the input.
    ///
    /// A listener that stops - an error from the input layer, a panic - says
    /// why in `listener_stopped`, and the loop ends with it, so the watcher
    /// fails where it can be seen and started again, instead of running on deaf.
    fn listen(&self) {
        let input = Arc::clone(&self.input);
        let listener_stopped = Arc::clone(&self.listener_stopped);

        // The listener blocks its thread, so it gets its own.
        std::thread::spawn(move || {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                listen(move |event| match event.event_type {
                    EventType::KeyPress(_)
                    | EventType::KeyRelease(_)
                    | EventType::ButtonPress(_)
                    | EventType::ButtonRelease(_)
                    | EventType::MouseMove { .. }
                    | EventType::Wheel { .. } => input.lock().unwrap().note(since_boot()),
                })
            }));
            let reason = match outcome {
                Ok(Ok(())) => "it returned".to_string(),
                Ok(Err(error)) => format!("{error:?}"),
                Err(panic) => panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string()))
                    .map(|message| format!("it panicked: {message}"))
                    .unwrap_or_else(|| "it panicked".to_string()),
            };
            msg_error!(Message::ErrorInRdevListener(reason.clone()));
            if let Ok(mut stopped) = listener_stopped.lock() {
                *stopped = Some(reason);
            }
        });
    }

    /// Listens to input and looks at it until the process is stopped.
    ///
    /// Each look is one [`Monitor::tick`]. A database error inside one is
    /// logged and the loop goes on - a transient lock must not kill the
    /// daemon, and the next look finds the same thing to write. The input
    /// listener stopping ends the loop with an error naming why.
    ///
    /// `pause_threshold == 0` disables the loop entirely (returns at once).
    ///
    /// ```rust,no_run
    /// # async fn f() -> anyhow::Result<()> {
    /// use kasl::libs::config::MonitorConfig;
    /// use kasl::libs::monitor::Monitor;
    ///
    /// let config = MonitorConfig {
    ///     poll_interval: 1000,      // Check every second
    ///     pause_threshold: 120,     // Pause after 2 minutes
    ///     activity_threshold: 30,   // Workday starts after 30s
    ///     ..Default::default()
    /// };
    ///
    /// let mut monitor = Monitor::new(config)?;
    /// monitor.run().await?; // Runs indefinitely
    /// # Ok(())
    /// # }
    /// ```
    #[instrument(skip(self))]
    pub async fn run(&mut self) -> Result<()> {
        msg_info!(Message::MonitorStarted {
            pause_threshold: self.config.pause_threshold,
            poll_interval: self.config.poll_interval,
            activity_threshold: self.config.activity_threshold,
        });

        // pause_threshold 0 means "no pause tracking".
        if self.config.pause_threshold == 0 {
            return Ok(());
        }

        self.listen();
        loop {
            if let Some(reason) = self.listener_stopped.lock().ok().and_then(|stopped| stopped.clone()) {
                anyhow::bail!("the input listener stopped: {reason}");
            }
            if let Err(error) = self.tick(Moment::now()) {
                msg_error!(Message::DatabaseOperationFailed {
                    operation: "recording activity".to_string(),
                    error: error.to_string()
                });
            }
            time::sleep(Duration::from_millis(self.config.poll_interval)).await;
        }
    }

    /// One look at the input, at the moment `now`.
    ///
    /// - A quiet of `pause_threshold` opens a pause, from the last input.
    /// - Input ends it.
    /// - Input after a quiet that no look saw - the machine slept, and was
    ///   woken by a key - is a pause already over, recorded whole.
    /// - Any other input keeps the day going, and starts it when sustained.
    ///
    /// What could not be written is found again by the next look.
    pub fn tick(&mut self, now: Moment) -> Result<()> {
        let quiet = Duration::from_secs(self.config.pause_threshold);
        let seen = self.input.lock().unwrap().last;
        let worked = self.worked;
        let last = if seen == worked.counted { worked } else { now.earlier(seen) };

        match self.state {
            State::InPause if last.counted > worked.counted => {
                msg_info!(Message::PauseEnded);
                self.pauses.insert_end_at(last.local)?;
                self.worked = last;
                self.enter(State::Active);
                Ok(())
            }
            // The pause goes on, and is seen to.
            State::InPause => self.note_pause_seen(now),
            State::Active if last.counted.saturating_sub(worked.counted) >= quiet => {
                if self.workdays.fetch(worked.local.date())?.is_some() {
                    msg_info!(Message::PauseStarted);
                    self.pauses.insert_whole(worked.local, last.local)?;
                    msg_info!(Message::PauseEnded);
                }
                self.worked = last;
                self.input.lock().unwrap().streak = Some(last.counted);
                Ok(())
            }
            State::Active if now.counted.saturating_sub(last.counted) >= quiet => {
                self.worked = last;
                // A workday started later requires sustained activity again.
                self.input.lock().unwrap().streak = None;
                self.begin_pause()
            }
            State::Active => {
                self.worked = last;
                if last.counted > worked.counted {
                    self.ensure_workday_started(now)?;
                }
                Ok(())
            }
        }
    }

    /// A handle that reads whether the loop is inside a pause.
    ///
    /// Taken before [`Monitor::run`] consumes the monitor's attention, and
    /// read by the pulse on its own cadence.
    pub fn pause_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.in_pause)
    }

    /// Moves the loop into `state`, keeping [`Monitor::pause_flag`] in step.
    fn enter(&mut self, state: State) {
        self.state = state;
        self.in_pause.store(state == State::InPause, Ordering::Relaxed);
    }

    /// Opens a pause at the last input.
    ///
    /// The user stopped working when the input stopped, not when the watcher
    /// noticed. Nothing is recorded before the workday exists - pre-work idle
    /// must not become a pause ending seconds before the day starts. The
    /// workday asked about is the one the work ended in: a machine that wakes
    /// the next morning looks for yesterday's.
    fn begin_pause(&mut self) -> Result<()> {
        if self.workdays.fetch(self.worked.local.date())?.is_none() {
            return Ok(());
        }
        msg_info!(Message::PauseStarted);
        self.pauses.insert_start_with_time(self.worked.local)?;
        self.enter(State::InPause);
        self.seen_noted = None;
        Ok(())
    }

    /// Notes, once a minute, that the watcher is still in its pause.
    ///
    /// A watcher can die in a pause - a shutdown over lunch, an installer, a
    /// crash - and never close it. What it noted last is where the next
    /// watcher closes the pause ([`Pauses::close_left_open`]): within a
    /// minute of the truth, instead of at an unknown moment.
    fn note_pause_seen(&mut self, now: Moment) -> Result<()> {
        if self.seen_noted.is_some_and(|noted| now.counted.saturating_sub(noted) < SEEN_EVERY) {
            return Ok(());
        }
        self.pauses.mark_seen()?;
        self.seen_noted = Some(now.counted);
        Ok(())
    }

    /// Creates today's workday once sustained activity outlasts
    /// `activity_threshold`; the streak tracker is cleared afterwards so
    /// only one workday per date is created.
    ///
    fn ensure_workday_started(&mut self, now: Moment) -> Result<()> {
        let Some(streak) = self.input.lock().unwrap().streak else {
            return Ok(());
        };
        let today = now.local.date();
        if now.counted.saturating_sub(streak) < Duration::from_secs(self.config.activity_threshold) || self.workdays.fetch(today)?.is_some() {
            return Ok(());
        }
        match self.workdays.insert_start(today) {
            Ok(()) => {
                msg_info!(Message::WorkdayStarting(today.to_string()));
                self.input.lock().unwrap().streak = None;
            }
            Err(error) => {
                // Log and keep monitoring; one failed insert must not stop
                // the daemon.
                msg_error!(Message::WorkdayCreateFailed);
                debug!("Workday creation error: {:?}", error);
            }
        }
        Ok(())
    }
}
