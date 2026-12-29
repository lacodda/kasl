//! The watcher's one look at the input, driven by a clock the test moves:
//! the machine sleeps between two looks, and the pause is where the work was not.

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use kasl::db::pauses::Pauses;
use kasl::db::workdays::Workdays;
use kasl::libs::clock::Moment;
use kasl::libs::config::MonitorConfig;
use kasl::libs::monitor::Monitor;
use serial_test::serial;
use std::time::Duration;
use tempfile::TempDir;

/// A watcher at 12:00 of a made-up Monday, in a data directory of its own.
struct Desk {
    _dir: TempDir,
    monitor: Monitor,
    /// The count and the wall clock at the start.
    began: Moment,
}

const PAUSE_AFTER: u64 = 60;
const DAY_AFTER: u64 = 30;

impl Desk {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        // SAFETY: tests touching the env are #[serial]
        unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("LOCALAPPDATA", dir.path());
        }
        let monitor = Monitor::new(MonitorConfig {
            pause_threshold: PAUSE_AFTER,
            activity_threshold: DAY_AFTER,
            poll_interval: 1000,
            ..Default::default()
        })
        .unwrap();
        // The monitor took its own first moment; the test's follow a day
        // later, and the first input settles where the work is.
        let mut desk = Desk {
            _dir: dir,
            began: Moment {
                counted: Moment::now().counted + Duration::from_secs(24 * 60 * 60),
                local: noon(),
            },
            monitor,
        };
        desk.input(0);
        desk.look(0);
        desk
    }

    /// A desk whose workday is on already.
    fn at_work() -> Self {
        let desk = Self::new();
        desk.workday(noon().date());
        desk
    }

    fn workday(&self, date: NaiveDate) {
        let workdays = Workdays::new().unwrap();
        workdays
            .conn
            .execute(
                "INSERT INTO workdays (date, start) VALUES (?1, ?2)",
                [date.to_string(), format!("{date} 09:00:00")],
            )
            .unwrap();
    }

    /// Input, so many seconds after 12:00.
    fn input(&self, seconds: u64) {
        self.monitor.input.lock().unwrap().note(self.began.counted + Duration::from_secs(seconds));
    }

    /// One look, so many seconds after 12:00.
    fn look(&mut self, seconds: u64) {
        self.look_with_the_clock_off(seconds, TimeDelta::zero());
    }

    /// One look with the wall clock moved by `off` since 12:00.
    fn look_with_the_clock_off(&mut self, seconds: u64, off: TimeDelta) {
        let now = Moment {
            counted: self.began.counted + Duration::from_secs(seconds),
            local: after(seconds) + off,
        };
        self.monitor.tick(now).unwrap();
    }

    /// Works without a break: an input and a look every ten seconds.
    fn work(&mut self, from: u64, to: u64) {
        for second in (from..=to).step_by(10) {
            self.input(second);
            self.look(second);
        }
    }

    /// Every pause as it is stored, an open one without its end.
    fn pauses(&self) -> Vec<(String, Option<String>)> {
        let pauses = Pauses::new().unwrap();
        let conn = pauses.conn.lock();
        let mut stmt = conn.prepare("SELECT start, end FROM pauses ORDER BY id").unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }
}

fn noon() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 3, 2).unwrap().and_hms_opt(12, 0, 0).unwrap()
}

fn after(seconds: u64) -> NaiveDateTime {
    noon() + TimeDelta::seconds(seconds as i64)
}

fn whole(from: u64, to: u64) -> (String, Option<String>) {
    (after(from).to_string(), Some(after(to).to_string()))
}

const HOUR: u64 = 60 * 60;

#[test]
#[serial]
fn a_machine_woken_by_a_key_slept_through_a_pause() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    // The lid is closed for an hour; the key that wakes the machine comes
    // before the watcher's next look.
    desk.input(300 + HOUR);
    desk.look(301 + HOUR);
    assert_eq!(desk.pauses(), [whole(300, 300 + HOUR)]);

    // The work goes on, and the pause is written once.
    desk.work(310 + HOUR, 400 + HOUR);
    assert_eq!(desk.pauses().len(), 1);
}

#[test]
#[serial]
fn a_machine_that_woke_before_its_owner_is_in_a_pause_from_the_last_input() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    desk.look(300 + HOUR);
    assert_eq!(
        desk.pauses(),
        [(after(300).to_string(), None)],
        "from the last input, not from `pause_threshold` before the look"
    );
    assert!(desk.monitor.pause_flag().load(std::sync::atomic::Ordering::Relaxed));

    desk.look(400 + HOUR);
    desk.input(500 + HOUR);
    desk.look(501 + HOUR);
    assert_eq!(desk.pauses(), [whole(300, 500 + HOUR)]);
    assert!(!desk.monitor.pause_flag().load(std::sync::atomic::Ordering::Relaxed));
}

#[test]
#[serial]
fn quiet_awake_is_a_pause_from_the_last_input_to_the_next() {
    let mut desk = Desk::at_work();
    desk.work(0, 100);
    for second in 101..100 + PAUSE_AFTER {
        desk.look(second);
    }
    assert_eq!(desk.pauses(), [], "not yet {PAUSE_AFTER} seconds");
    // Late by five seconds: the start does not move with the look.
    desk.look(100 + PAUSE_AFTER + 5);
    desk.input(1000);
    desk.look(1003);
    assert_eq!(desk.pauses(), [whole(100, 1000)]);
}

#[test]
#[serial]
fn a_short_sleep_is_no_pause() {
    let mut desk = Desk::at_work();
    desk.work(0, 100);
    desk.input(100 + PAUSE_AFTER - 1);
    desk.look(100 + PAUSE_AFTER);
    assert_eq!(desk.pauses(), []);
}

#[test]
#[serial]
fn a_night_asleep_belongs_to_the_day_before_and_the_new_day_starts_by_working() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    // Nine the next morning; the machine is woken by a nudge of the mouse.
    let morning = 21 * HOUR;
    desk.input(morning);
    desk.look(morning + 1);
    assert_eq!(desk.pauses(), [whole(300, morning)]);
    let tomorrow = noon().date().succ_opt().unwrap();
    assert!(Workdays::new().unwrap().fetch(tomorrow).unwrap().is_none(), "one nudge is no workday");

    desk.work(morning + 10, morning + 20);
    assert!(Workdays::new().unwrap().fetch(tomorrow).unwrap().is_none());
    desk.work(morning + 30, morning + 30 + DAY_AFTER);
    assert!(Workdays::new().unwrap().fetch(tomorrow).unwrap().is_some());
}

#[test]
#[serial]
fn a_clock_moved_during_the_sleep_does_not_move_where_the_work_ended() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    // Woken in the next time zone, two hours ahead.
    let ahead = TimeDelta::hours(2);
    desk.look_with_the_clock_off(300 + HOUR, ahead);
    desk.input(310 + HOUR);
    desk.look_with_the_clock_off(311 + HOUR, ahead);
    assert_eq!(desk.pauses(), [(after(300).to_string(), Some((after(310 + HOUR) + ahead).to_string()))]);
}

#[test]
#[serial]
fn a_clock_set_back_never_ends_a_pause_before_it_began() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    desk.input(300 + HOUR);
    desk.look_with_the_clock_off(301 + HOUR, -TimeDelta::hours(5));
    assert_eq!(desk.pauses(), [whole(300, 300)]);
}

#[test]
#[serial]
fn quiet_before_the_workday_is_no_pause_and_starts_the_count_again() {
    let mut desk = Desk::new();
    desk.look(PAUSE_AFTER + 10);
    // An hour asleep, then an hour of nothing: still no workday, no pause.
    desk.input(HOUR);
    desk.look(HOUR + 1);
    desk.look(2 * HOUR);
    assert_eq!(desk.pauses(), []);

    let today = noon().date();
    desk.input(3 * HOUR);
    desk.look(3 * HOUR + 1);
    assert!(
        Workdays::new().unwrap().fetch(today).unwrap().is_none(),
        "the first input after hours of quiet is not sustained activity"
    );
    desk.work(3 * HOUR + 10, 3 * HOUR + DAY_AFTER);
    assert!(Workdays::new().unwrap().fetch(today).unwrap().is_some());
}
