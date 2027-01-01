//! The watcher's one look at the input, driven by a clock the test moves:
//! the machine sleeps between two looks, and the pause is where the work was not.

use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
use kasl::db::calendar::CalendarDays;
use kasl::db::pauses::{ByHand, Pauses};
use kasl::db::workdays::Workdays;
use kasl::libs::calendar::Leave;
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

/// Takes a pause by hand, so many seconds after 12:00.
fn pause_by_hand(at: u64, work: bool, held: bool) -> ByHand {
    let pauses = Pauses::new().unwrap();
    pauses
        .begin_by_hand(&ByHand {
            id: 0,
            start: after(at),
            reason: None,
            work,
            held,
        })
        .unwrap();
    pauses.by_hand().unwrap().unwrap()
}

#[test]
#[serial]
fn a_pause_by_hand_outlives_the_keys_after_it() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    pause_by_hand(300, false, false);
    // A line finished, a window closed: whoever took the pause has not left.
    desk.work(310, 400);
    assert_eq!(desk.pauses(), [(after(300).to_string(), None)]);
    assert!(desk.monitor.pause_flag().load(std::sync::atomic::Ordering::Relaxed));
    assert!(desk.monitor.away_flag().load(std::sync::atomic::Ordering::Relaxed));

    // Then they are gone for an hour, and one key is not a return.
    for second in (400..400 + HOUR).step_by(30) {
        desk.look(second);
    }
    desk.input(400 + HOUR);
    desk.look(401 + HOUR);
    desk.look(410 + HOUR);
    assert_eq!(desk.pauses(), [(after(300).to_string(), None)]);

    // Work is, and the pause ends where it began.
    desk.work(1000 + HOUR, 1000 + HOUR + DAY_AFTER);
    assert_eq!(desk.pauses(), [whole(300, 1000 + HOUR)]);
    assert!(!desk.monitor.pause_flag().load(std::sync::atomic::Ordering::Relaxed));
    desk.work(1040 + HOUR, 1200 + HOUR);
    assert_eq!(desk.pauses().len(), 1);
}

#[test]
#[serial]
fn a_pause_by_hand_slept_through_ends_with_the_work_after_it() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    pause_by_hand(305, false, false);
    desk.look(306);
    // The lid is closed; no look sees the quiet, only the key that ends it.
    desk.input(306 + HOUR);
    desk.look(307 + HOUR);
    desk.work(310 + HOUR, 340 + HOUR);
    assert_eq!(desk.pauses(), [whole(305, 306 + HOUR)]);
}

#[test]
#[serial]
fn a_held_pause_ends_by_hand_only() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    let held = pause_by_hand(300, true, true);
    desk.look(301);
    desk.look(300 + HOUR);
    desk.work(300 + HOUR, 900 + HOUR);
    assert_eq!(desk.pauses(), [(after(300).to_string(), None)]);
    // Time away that is work: nobody is at the desk, and nobody is on a break.
    assert!(!desk.monitor.pause_flag().load(std::sync::atomic::Ordering::Relaxed));
    assert!(desk.monitor.away_flag().load(std::sync::atomic::Ordering::Relaxed));

    Pauses::new().unwrap().end_by_hand(&held, after(910 + HOUR)).unwrap();
    desk.look(911 + HOUR);
    assert!(!desk.monitor.away_flag().load(std::sync::atomic::Ordering::Relaxed));
    assert_eq!(desk.pauses(), [whole(300, 910 + HOUR)]);
}

#[test]
#[serial]
fn the_quiet_before_resume_is_no_pause_of_its_own() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    let taken = pause_by_hand(300, false, false);
    desk.look(301);
    desk.look(300 + HOUR);
    // `kasl resume` from a phone, a shortcut, a script: no key on this desk.
    Pauses::new().unwrap().end_by_hand(&taken, after(310 + HOUR)).unwrap();
    desk.look(311 + HOUR);
    desk.look(330 + HOUR);
    assert_eq!(desk.pauses(), [whole(300, 310 + HOUR)]);

    // Nobody sits down after it: that is a pause, from the resume on.
    desk.look(311 + HOUR + PAUSE_AFTER);
    assert_eq!(desk.pauses(), [whole(300, 310 + HOUR), (after(311 + HOUR).to_string(), None)]);
}

#[test]
#[serial]
fn a_pause_the_watcher_was_in_ends_where_the_one_by_hand_begins() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    desk.look(300 + PAUSE_AFTER);
    assert_eq!(desk.pauses(), [(after(300).to_string(), None)]);
    pause_by_hand(500, false, false);
    desk.look(501);
    assert_eq!(desk.pauses(), [whole(300, 500), (after(500).to_string(), None)]);
}

#[test]
#[serial]
fn a_held_pause_does_not_reach_the_next_day() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    pause_by_hand(300, false, true);
    desk.look(301);
    let morning = 21 * HOUR;
    desk.work(morning, morning + DAY_AFTER);
    assert_eq!(desk.pauses(), [whole(300, morning)]);
    assert!(
        Workdays::new().unwrap().fetch(after(morning).date()).unwrap().is_some(),
        "and the new day is on"
    );
}

#[test]
#[serial]
fn a_watcher_started_during_the_pause_takes_work_for_a_return() {
    let mut desk = Desk::new();
    desk.workday(noon().date());
    // The desk is made with one look at 12:00, so a watcher of its own is
    // made here: its first look is the one that finds the pause.
    pause_by_hand(0, false, false);
    desk.monitor = Monitor::new(MonitorConfig {
        pause_threshold: PAUSE_AFTER,
        activity_threshold: DAY_AFTER,
        poll_interval: 1000,
        ..Default::default()
    })
    .unwrap();
    desk.work(HOUR, HOUR + DAY_AFTER);
    assert_eq!(desk.pauses(), [whole(0, HOUR)]);
}

impl Desk {
    /// Locks or unlocks the screen, and looks.
    fn lock(&mut self, locked: bool, seconds: u64) {
        self.monitor.locked.store(locked, std::sync::atomic::Ordering::Relaxed);
        self.look(seconds);
    }

    /// Whether each stored pause is marked as one with the screen locked.
    fn locked(&self) -> Vec<bool> {
        let pauses = Pauses::new().unwrap();
        let conn = pauses.conn.lock();
        let mut stmt = conn.prepare("SELECT source IS 'screen-lock' FROM pauses ORDER BY id").unwrap();
        stmt.query_map([], |row| row.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }
}

#[test]
#[serial]
fn a_locked_screen_is_a_pause_at_once_and_until_it_is_unlocked() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    desk.input(304);
    desk.lock(true, 305);
    assert_eq!(desk.pauses(), [(after(304).to_string(), None)], "without waiting for the quiet");
    assert!(desk.monitor.pause_flag().load(std::sync::atomic::Ordering::Relaxed));

    // A sleeve on the mouse, then a password: neither is work.
    desk.work(400, 460);
    desk.input(300 + HOUR);
    desk.look(300 + HOUR);
    assert_eq!(desk.pauses(), [(after(304).to_string(), None)]);
    desk.lock(false, 302 + HOUR);
    assert_eq!(desk.pauses(), [whole(304, 302 + HOUR)]);
    assert_eq!(desk.locked(), [true]);
    assert!(!desk.monitor.pause_flag().load(std::sync::atomic::Ordering::Relaxed));

    desk.work(310 + HOUR, 400 + HOUR);
    assert_eq!(desk.pauses().len(), 1);
}

#[test]
#[serial]
fn a_screen_that_locks_itself_goes_on_with_the_pause_the_quiet_began() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    desk.look(300 + PAUSE_AFTER);
    desk.lock(true, 900);
    desk.lock(false, 2000);
    assert_eq!(desk.pauses(), [whole(300, 2000)]);
    assert_eq!(desk.locked(), [true]);
}

#[test]
#[serial]
fn a_moment_of_a_locked_screen_leaves_nothing() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    desk.lock(true, 301);
    assert_eq!(desk.pauses().len(), 1);
    desk.lock(false, 300 + PAUSE_AFTER - 1);
    assert_eq!(desk.pauses(), []);
    desk.work(300 + PAUSE_AFTER, 500);
    assert_eq!(desk.pauses(), []);
}

#[test]
#[serial]
fn a_machine_that_wakes_up_locked_slept_from_the_last_input_before() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    // The key that woke it was heard before the lock was seen.
    desk.input(300 + HOUR);
    desk.lock(true, 301 + HOUR);
    desk.lock(false, 330 + HOUR);
    assert_eq!(desk.pauses(), [whole(300, 330 + HOUR)]);
}

#[test]
#[serial]
fn a_day_off_gets_no_workday_however_long_the_typing() {
    let mut desk = Desk::new();
    let today = noon().date();
    CalendarDays::new().unwrap().take_off(&[today], Leave::Vacation, None).unwrap();
    for second in (0..DAY_AFTER * 4).step_by(5) {
        desk.input(second);
        desk.look(second);
    }
    assert!(Workdays::new().unwrap().fetch(today).unwrap().is_none(), "a letter answered on vacation");

    // Taken back, the next key begins the day.
    CalendarDays::new().unwrap().take_back(today, today, false).unwrap();
    desk.input(DAY_AFTER * 4);
    desk.look(DAY_AFTER * 4);
    assert!(Workdays::new().unwrap().fetch(today).unwrap().is_some());
}

#[test]
#[serial]
fn a_locked_screen_before_the_workday_is_nothing() {
    let mut desk = Desk::new();
    desk.lock(true, 10);
    desk.look(HOUR);
    desk.lock(false, 2 * HOUR);
    assert_eq!(desk.pauses(), []);
    assert!(
        Workdays::new().unwrap().fetch(noon().date()).unwrap().is_none(),
        "unlocking is not the workday's start"
    );
    desk.work(2 * HOUR + 1, 2 * HOUR + 1 + DAY_AFTER + 10);
    assert!(Workdays::new().unwrap().fetch(noon().date()).unwrap().is_some(), "work is");
}

#[test]
#[serial]
fn whoever_took_a_pause_and_locked_the_screen_has_left() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    pause_by_hand(300, true, false);
    desk.lock(true, 302);
    desk.look(302 + HOUR);
    desk.lock(false, 310 + HOUR);
    // Unlocked, looked at the clock, and still away: only work ends it.
    assert_eq!(desk.pauses(), [(after(300).to_string(), None)]);
    desk.work(320 + HOUR, 320 + HOUR + DAY_AFTER);
    assert_eq!(desk.pauses(), [whole(300, 320 + HOUR)]);
}

#[test]
#[serial]
fn a_pause_resumed_from_elsewhere_leaves_the_locked_one() {
    let mut desk = Desk::at_work();
    desk.work(0, 300);
    let taken = pause_by_hand(300, false, false);
    desk.lock(true, 302);
    Pauses::new().unwrap().end_by_hand(&taken, after(1000)).unwrap();
    desk.look(1001);
    desk.lock(false, 2000);
    assert_eq!(desk.pauses(), [whole(300, 1000), whole(1001, 2000)]);
    assert_eq!(desk.locked(), [false, true]);
}

/// Monday's midnight and Tuesday's hours, in seconds after Monday's noon.
const MIDNIGHT: u64 = 12 * HOUR;

fn tuesday() -> NaiveDate {
    noon().date().succ_opt().unwrap()
}

impl Desk {
    /// Days that go on until three in the morning, as they do by default once
    /// the database has seen its first night.
    fn until_three(self) -> Self {
        Workdays::new()
            .unwrap()
            .conn
            .execute("INSERT INTO day_bounds (date, begins) VALUES ('2026-01-01', '03:00')", [])
            .unwrap();
        self
    }

    /// When Tuesday began, if it did.
    fn tuesday_began(&self) -> Option<NaiveDateTime> {
        Workdays::new().unwrap().fetch(tuesday()).unwrap().map(|day| day.start)
    }
}

#[test]
#[serial]
fn an_evening_past_midnight_is_still_the_day_it_began_in() {
    let mut desk = Desk::at_work().until_three();
    desk.work(MIDNIGHT - 600, MIDNIGHT + 1800);
    assert_eq!(desk.tuesday_began(), None);

    // In the morning the night's pause is Monday's, and Tuesday begins.
    let morning = 21 * HOUR;
    desk.work(morning, morning + DAY_AFTER);
    assert_eq!(desk.pauses().last().unwrap(), &whole(MIDNIGHT + 1800, morning));
    assert!(desk.tuesday_began().is_some_and(|began| began >= after(morning)));
    let monday = Pauses::new().unwrap().get_daily_pauses(noon().date()).unwrap();
    assert_eq!(monday.last().unwrap().start, after(MIDNIGHT + 1800));
}

#[test]
#[serial]
fn a_day_still_worked_at_its_boundary_goes_on_hour_by_hour() {
    let mut desk = Desk::at_work().until_three();
    // From one in the morning until ten past four.
    desk.work(MIDNIGHT + HOUR, MIDNIGHT + 4 * HOUR + 600);
    assert_eq!(desk.tuesday_began(), None, "nobody was away between the two");

    let bounds = kasl::db::day_bounds::DayBounds::read().unwrap();
    assert_eq!(bounds.begins(tuesday()).to_string(), "2026-03-03 05:00:00");
    assert_eq!(
        bounds.begins(tuesday().succ_opt().unwrap()).to_string(),
        "2026-03-04 03:00:00",
        "one long night moves no other"
    );

    // Five o'clock finds nobody, and the day is over where the work was.
    desk.look(MIDNIGHT + 5 * HOUR + 1);
    let noon_again = 24 * HOUR;
    desk.work(noon_again, noon_again + DAY_AFTER);
    assert!(desk.tuesday_began().is_some_and(|began| began >= after(noon_again)));
    assert_eq!(desk.pauses().last().unwrap(), &whole(MIDNIGHT + 4 * HOUR + 600, noon_again));
}

#[test]
#[serial]
fn an_early_riser_begins_a_day_at_the_boundary_and_not_an_hour_later() {
    let mut desk = Desk::at_work().until_three();
    desk.work(0, 300);
    // Asleep by ten in the evening, up at twenty to three.
    let up = MIDNIGHT + 2 * HOUR + 2400;
    desk.work(up, MIDNIGHT + 3 * HOUR + 60);
    assert_eq!(
        desk.tuesday_began().map(|began| began.to_string()).as_deref(),
        Some("2026-03-03 03:00:00"),
        "what was before the boundary is the day before's"
    );
}

#[test]
#[serial]
fn a_look_in_the_night_begins_no_day() {
    let mut desk = Desk::at_work().until_three();
    desk.work(0, 300);
    // Two minutes at half past three, and one more half an hour later: a pause
    // the report counts lies between, so they are no stretch of work.
    let look = MIDNIGHT + 3 * HOUR + 1800;
    desk.work(look, look + 120);
    desk.work(look + 1800, look + 1860);
    assert_eq!(desk.tuesday_began(), None);
    desk.look(look + 4 * HOUR);

    // At eight half a minute is enough, as it is by day.
    let morning = MIDNIGHT + 8 * HOUR;
    desk.work(morning, morning + DAY_AFTER);
    assert!(desk.tuesday_began().is_some_and(|began| began >= after(morning)));
}

#[test]
#[serial]
fn a_day_begun_in_the_night_begins_where_its_work_did() {
    let mut desk = Desk::at_work().until_three();
    desk.work(0, 300);
    let up = MIDNIGHT + 4 * HOUR + 360;
    desk.work(up, up + 590);
    assert_eq!(desk.tuesday_began(), None, "not ten minutes yet");
    desk.work(up + 600, up + 610);
    assert_eq!(desk.tuesday_began(), Some(after(up)));
}
