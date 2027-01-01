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
//! A locked screen is a pause at once, without waiting for the quiet, and it
//! ends when the screen is unlocked: what the keyboard and the mouse do
//! meanwhile is not work ([`crate::libs::screen_lock`]).
//!
//! Which day the work is of is asked of the day's bounds
//! ([`crate::db::day_bounds`]), and three things are seen to here:
//!
//! - Work that is going on when its day is over keeps the day: the next one
//!   begins an hour later, and is asked again then.
//! - A day does not begin with a look at the machine in the night. A stretch
//!   begun then has to last what the report counts as one, and the day begins
//!   where the stretch did.
//! - Such a look does not stretch the day before either, which is the reading's
//!   part ([`crate::libs::report::workday_end_time`]).
//!
//! A pause can also be taken by hand (`kasl pause`): the command writes it, and
//! the loop finds it at its next look and leaves the day to it until `kasl
//! resume` - or until its owner is seen back at work, which is what happens
//! when nobody remembers to say so (ADR 0025).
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

use crate::db::calendar::CalendarDays;
use crate::db::day_bounds::DayBounds;
use crate::db::pauses::{ByHand, Pauses};
use crate::db::workdays::Workdays;
use crate::libs::clock::{Moment, since_boot};
use crate::libs::config::MonitorConfig;
use crate::libs::messages::Message;
use crate::{msg_error, msg_info};
use anyhow::Result;
use chrono::{NaiveDate, TimeDelta};
use rdev::{EventType, listen};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::time::{self, Duration};
use tracing::{Level, debug, info, instrument, span, warn};

/// How often the monitor notes that it is still in its pause.
const SEEN_EVERY: Duration = Duration::from_secs(60);

/// How often the loop asks anew where the days begin: a boundary changed in
/// the configuration holds from the next day on, so nothing waits for it.
const BOUNDS_EVERY: Duration = Duration::from_secs(60);

/// Whoever was away this long has slept, and what comes after is a new day.
const SLEPT: TimeDelta = TimeDelta::hours(3);

/// Whoever has been at work this long when the day is over is still in it.
const STILL_AT_IT: TimeDelta = TimeDelta::hours(2);

/// The states the loop moves between.
#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    /// Input seen recently; workday end keeps advancing.
    Active,

    /// Inactivity crossed the threshold, or the screen was locked; waiting
    /// for input, or for the unlocking, to close the pause.
    InPause {
        /// Whether the screen has been locked during it.
        locked: bool,
    },

    /// In the pause taken by hand with this id.
    ByHand {
        id: i64,
        /// Time away that is work all the same: a meeting.
        work: bool,
        /// Whether its owner has left the keyboard since: only somebody who
        /// left can come back.
        left: bool,
    },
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

    /// The days nobody means to work.
    days_off: CalendarDays,

    /// Where the days begin, as of the last time it was asked.
    bounds: DayBounds,

    /// When that was; `None` has it asked at the next look.
    bounds_read: Option<Duration>,

    /// The day it was at the last look.
    date: Option<NaiveDate>,

    /// When the stretch of work going on began, one in the report's sense: a
    /// pause too short for the report does not end it.
    stretch: Option<Moment>,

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

    /// Whether nobody is at the desk: a pause, or a meeting, which is none.
    away: Arc<AtomicBool>,

    /// Whether the screen is locked, as the system says; set by
    /// [`crate::libs::screen_lock::follow`] once the monitor runs.
    pub locked: Arc<AtomicBool>,

    /// Whether the last look found the screen locked.
    was_locked: bool,

    /// Whether the loop has looked yet. A pause by hand that the first look
    /// finds was taken before this watcher ran, so nobody saw who left.
    looked: bool,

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
            bounds: DayBounds::read_in(&workdays.conn)?,
            bounds_read: None,
            date: None,
            stretch: None,
            pauses,
            workdays,
            days_off: CalendarDays::new()?,
            input: Arc::new(Mutex::new(Input {
                last: now.counted,
                streak: None,
            })),
            worked: now,
            state: State::Active,
            in_pause: Arc::new(AtomicBool::new(false)),
            away: Arc::new(AtomicBool::new(false)),
            locked: Arc::new(AtomicBool::new(false)),
            was_locked: false,
            looked: false,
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
        crate::libs::screen_lock::follow(&self.locked);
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
    /// - While a pause taken by hand is on, none of that: see [`Monitor::tick_by_hand`].
    /// - Nor while the screen is locked: see [`Monitor::tick_locked`].
    ///
    /// What could not be written is found again by the next look.
    pub fn tick(&mut self, now: Moment) -> Result<()> {
        self.follow_the_day(now)?;
        if self.locked.load(Ordering::Relaxed) {
            return self.tick_locked(now);
        }
        if self.was_locked {
            self.unlocked(now)?;
        }

        let quiet = Duration::from_secs(self.config.pause_threshold);
        let worked = self.worked;
        let last = self.last_input(now);
        let away = TimeDelta::from_std(last.counted.saturating_sub(worked.counted)).unwrap_or(TimeDelta::MAX);
        if last.counted > worked.counted && (self.stretch.is_none() || away >= self.bounds.least_pause()) {
            self.stretch = Some(last);
        }

        let by_hand = self.pauses.by_hand()?;
        let first_look = !std::mem::replace(&mut self.looked, true);
        if let Some(pause) = by_hand {
            return self.tick_by_hand(now, last, &pause, first_look);
        }
        if let State::ByHand { .. } = self.state {
            // `kasl resume`, or the day's end: what comes next is counted from
            // here, or a quiet from before would be a pause inside the pause.
            msg_info!(Message::PauseEnded);
            self.worked = now;
            self.stretch = None;
            self.enter(State::Active);
            return Ok(());
        }

        match self.state {
            State::InPause { .. } if last.counted > worked.counted => {
                msg_info!(Message::PauseEnded);
                self.pauses.insert_end_at(last.local)?;
                self.worked = last;
                self.enter(State::Active);
                Ok(())
            }
            // The pause goes on, and is seen to.
            State::InPause { .. } | State::ByHand { .. } => self.note_pause_seen(now),
            State::Active if last.counted.saturating_sub(worked.counted) >= quiet => {
                if self.workdays.fetch(self.bounds.of(worked.local))?.is_some() {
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
                self.begin_pause(false)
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

    /// Notices that a day is over, and lets one that is still being worked go
    /// on for an hour.
    ///
    /// Asked at each hour, so an evening keeps its day for as long as it lasts
    /// and no longer: the next hour finds nobody there.
    fn follow_the_day(&mut self, now: Moment) -> Result<()> {
        if self.bounds_read.is_none_or(|read| now.counted.saturating_sub(read) >= BOUNDS_EVERY) {
            self.bounds = DayBounds::read_in(&self.workdays.conn)?;
            self.bounds_read = Some(now.counted);
        }
        let date = self.bounds.of(now.local);
        let Some(before) = self.date.replace(date) else {
            return Ok(());
        };
        if before.succ_opt() == Some(date)
            && self.goes_on(before, now)?
            && let Some(begins) = self.bounds.put_off(&self.workdays.conn, date)?
        {
            info!("{before} is still being worked: {date} begins at {}", begins.format("%H:%M"));
            self.date = Some(before);
        }
        Ok(())
    }

    /// Whether somebody is still at work on `date`, and has been since before
    /// it could be the next morning.
    fn goes_on(&mut self, date: NaiveDate, now: Moment) -> Result<bool> {
        let Some(workday) = self.workdays.fetch(date)?.filter(|workday| workday.end.is_none()) else {
            return Ok(false);
        };
        if now.local - self.worked.local >= self.bounds.least_pause() {
            return Ok(false);
        }
        let pauses = self.pauses.get_daily_pauses(date)?;
        let slept = pauses.iter().filter_map(|pause| pause.end.filter(|end| *end - pause.start >= SLEPT)).max();
        let up_since = slept.map_or(workday.start, |woke| woke.max(workday.start));
        Ok(now.local - up_since >= STILL_AT_IT)
    }

    /// The last input, on both clocks: the one already dealt with, or a newer
    /// one read off the wall clock now.
    fn last_input(&self, now: Moment) -> Moment {
        let seen = self.input.lock().unwrap().last;
        if seen <= self.worked.counted { self.worked } else { now.earlier(seen) }
    }

    /// One look at a locked screen.
    ///
    /// Whoever locked it has left, so the pause begins at the last input before
    /// it, with no quiet to wait for. One the quiet had opened already goes on,
    /// and is noted as locked. Input is not looked at: it is a password, or
    /// nobody's.
    fn tick_locked(&mut self, now: Moment) -> Result<()> {
        if !self.was_locked {
            // The keys that locked it are the last of the work - unless they
            // came after a quiet no look saw: a machine that woke up locked.
            let last = self.last_input(now);
            if last.counted.saturating_sub(self.worked.counted) < Duration::from_secs(self.config.pause_threshold) {
                self.worked = last;
            }
            self.was_locked = true;
        }
        {
            let mut input = self.input.lock().unwrap();
            input.last = self.worked.counted;
            input.streak = None;
        }
        self.looked = true;

        if let Some(pause) = self.pauses.by_hand()? {
            self.enter_by_hand(&pause)?;
            self.enter(State::ByHand {
                id: pause.id,
                work: pause.work,
                left: true,
            });
            return Ok(());
        }
        match self.state {
            State::InPause { locked: true } => self.note_pause_seen(now),
            State::InPause { locked: false } => {
                self.pauses.mark_locked()?;
                self.enter(State::InPause { locked: true });
                Ok(())
            }
            State::ByHand { .. } => {
                // `kasl resume` from elsewhere, and nobody at this desk.
                msg_info!(Message::PauseEnded);
                self.worked = now;
                self.enter(State::Active);
                self.begin_pause(true)
            }
            State::Active => self.begin_pause(true),
        }
    }

    /// The first look at a screen that is not locked any more: its owner is
    /// back, and what comes next is counted from here.
    ///
    /// A lock shorter than `pause_threshold` leaves nothing behind, as a quiet
    /// that short does.
    fn unlocked(&mut self, now: Moment) -> Result<()> {
        if let State::InPause { .. } = self.state {
            msg_info!(Message::PauseEnded);
            if now.counted.saturating_sub(self.worked.counted) < Duration::from_secs(self.config.pause_threshold) {
                self.pauses.forget_open()?;
            } else {
                self.pauses.insert_end_at(now.local)?;
            }
            self.enter(State::Active);
        }
        if now.local - self.worked.local >= self.bounds.least_pause() {
            self.stretch = None;
        }
        self.worked = now;
        let mut input = self.input.lock().unwrap();
        input.last = now.counted;
        input.streak = None;
        self.was_locked = false;
        Ok(())
    }

    /// Leaves whatever was going on to the pause taken by hand: one of the
    /// watcher's own ends where it begins.
    fn enter_by_hand(&mut self, pause: &ByHand) -> Result<()> {
        if matches!(self.state, State::ByHand { id, .. } if id == pause.id) {
            return Ok(());
        }
        msg_info!(Message::PauseStarted);
        if let State::InPause { .. } = self.state {
            self.pauses.insert_end_at(pause.start)?;
        }
        Ok(())
    }

    /// One look while the pause taken by hand is on.
    ///
    /// The keyboard does not end it: the person who said they are on a pause
    /// may still finish a line, or eat at the desk. It ends with `kasl resume`.
    /// Forgetting to say so is the usual way it goes, though, and a pause that
    /// swallows the afternoon is worse than none - so when its owner has been
    /// away, for a quiet as long as a pause, and then works for
    /// `activity_threshold`, the pause ends where that work began.
    ///
    /// A held pause does not end this way on the day it was taken: somebody
    /// said they would be at the keyboard. The next day's work ends any.
    fn tick_by_hand(&mut self, now: Moment, last: Moment, pause: &ByHand, first_look: bool) -> Result<()> {
        let quiet = Duration::from_secs(self.config.pause_threshold);
        let worked = self.worked;
        self.enter_by_hand(pause)?;
        let mut left = match self.state {
            State::ByHand { id, left, .. } if id == pause.id => left,
            _ => first_look,
        };

        let streak = {
            let mut input = self.input.lock().unwrap();
            if now.counted.saturating_sub(last.counted) >= quiet {
                left = true;
                input.streak = None;
            } else if last.counted.saturating_sub(worked.counted) >= quiet {
                left = true;
                // A quiet no look saw: the streak from before it is over.
                if input.streak.is_none_or(|streak| streak <= worked.counted) {
                    input.streak = Some(last.counted);
                }
            }
            input.streak
        };
        self.worked = last;

        let released = !pause.held || self.bounds.of(last.local) != self.bounds.of(pause.start);
        if let Some(streak) = streak
            && left
            && released
            && last.counted > worked.counted
            && now.counted.saturating_sub(streak) >= Duration::from_secs(self.config.activity_threshold)
        {
            self.pauses.end_by_hand(pause, now.earlier(streak).local)?;
            msg_info!(Message::PauseEnded);
            self.enter(State::Active);
            return self.ensure_workday_started(now);
        }

        self.enter(State::ByHand {
            id: pause.id,
            work: pause.work,
            left,
        });
        Ok(())
    }

    /// A handle that reads whether the loop is inside a pause.
    ///
    /// Taken before [`Monitor::run`] consumes the monitor's attention, and
    /// read by the pulse on its own cadence. Time away that is work is no
    /// pause: a colleague in a meeting is working.
    pub fn pause_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.in_pause)
    }

    /// A handle that reads whether nobody is there to be told anything: a
    /// pause, or a meeting. For what would show a toast.
    pub fn away_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.away)
    }

    /// Moves the loop into `state`, keeping [`Monitor::pause_flag`] and
    /// [`Monitor::away_flag`] in step.
    fn enter(&mut self, state: State) {
        self.state = state;
        self.in_pause
            .store(matches!(state, State::InPause { .. } | State::ByHand { work: false, .. }), Ordering::Relaxed);
        self.away.store(state != State::Active, Ordering::Relaxed);
    }

    /// Opens a pause at the last input; `locked` when the screen says so.
    ///
    /// The user stopped working when the input stopped, not when the watcher
    /// noticed. Nothing is recorded before the workday exists - pre-work idle
    /// must not become a pause ending seconds before the day starts. The
    /// workday asked about is the one the work ended in: a machine that wakes
    /// the next morning looks for yesterday's.
    fn begin_pause(&mut self, locked: bool) -> Result<()> {
        if self.workdays.fetch(self.bounds.of(self.worked.local))?.is_none() {
            return Ok(());
        }
        msg_info!(Message::PauseStarted);
        self.pauses.insert_start_with_time(self.worked.local)?;
        if locked {
            self.pauses.mark_locked()?;
        }
        self.enter(State::InPause { locked });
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
    /// only one workday per date is created. A day taken off gets none.
    ///
    /// A stretch begun in the night has to last what the report counts as one,
    /// quiets shorter than its pauses included, and the day begins where it did.
    fn ensure_workday_started(&mut self, now: Moment) -> Result<()> {
        let Some(streak) = self.input.lock().unwrap().streak else {
            return Ok(());
        };
        let today = self.bounds.of(now.local);
        if now.counted.saturating_sub(streak) < Duration::from_secs(self.config.activity_threshold) || self.workdays.fetch(today)?.is_some() {
            return Ok(());
        }
        // Somebody on a day off who reads their mail is still on a day off.
        if self.days_off.off(today)?.is_some() {
            return Ok(());
        }
        let begun = match self.stretch.filter(|stretch| self.bounds.is_night(stretch.local)) {
            Some(stretch) => {
                let lasted = TimeDelta::from_std(now.counted.saturating_sub(stretch.counted)).unwrap_or(TimeDelta::MAX);
                if lasted < self.bounds.least_work() {
                    return Ok(());
                }
                // No earlier than the day itself: what was before is the day before's.
                self.workdays.insert_start_at(today, stretch.local.max(self.bounds.begins(today)))
            }
            None => self.workdays.insert_start(today),
        };
        match begun {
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
