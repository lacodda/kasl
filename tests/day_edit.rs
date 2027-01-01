//! `kasl day edit`: what may be said about a recorded day, what the record
//! holds afterwards, and who is told. The questions themselves are asked in
//! `tests/on_a_terminal.rs`.

use chrono::{Duration, Local, NaiveDate, NaiveDateTime, NaiveTime};
use kasl::db::pauses::Pauses;
use kasl::db::report_deliveries::ReportDeliveries;
use kasl::db::server_outbox::ServerOutbox;
use kasl::db::workdays::Workdays;
use kasl::libs::day_edit::{self, Row, Timeline, Typed, clock, stretch};
use kasl::libs::pause::Pause;
use serial_test::serial;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

/// A Wednesday, recorded from 09:00:10 to 18:00:40 unless a test says otherwise.
const DAY: &str = "2026-08-12";

struct Desk {
    dir: TempDir,
}

impl Desk {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        // SAFETY: tests touching the env are #[serial]
        unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("LOCALAPPDATA", dir.path());
        }
        Desk { dir }
    }

    /// The day, with a pause the watcher saw from 13:00:10 to 13:45:20.
    fn with_a_day() -> Self {
        let desk = Self::new();
        workday("09:00:10", Some("18:00:40"));
        seen("13:00:10", "13:45:20");
        desk
    }

    fn kasl(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kasl"))
            .args(args)
            .env("HOME", self.dir.path())
            .env("LOCALAPPDATA", self.dir.path())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    /// What a command that must succeed printed.
    fn says(&self, args: &[&str]) -> String {
        let out = self.kasl(args);
        assert!(out.status.success(), "{args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// What a command that must be refused complained of.
    fn refuses(&self, args: &[&str]) -> String {
        let out = self.kasl(args);
        assert!(!out.status.success(), "{args:?} went through: {}", String::from_utf8_lossy(&out.stdout));
        String::from_utf8_lossy(&out.stderr).into_owned()
    }
}

fn date() -> NaiveDate {
    DAY.parse().unwrap()
}

fn at(time: &str) -> NaiveDateTime {
    date().and_time(time.parse::<NaiveTime>().unwrap())
}

fn workday(start: &str, end: Option<&str>) {
    let mut workdays = Workdays::new().unwrap();
    workdays.insert_start(date()).unwrap();
    workdays.update_start(date(), at(start)).unwrap();
    workdays.update_end(date(), end.map(at)).unwrap();
}

fn seen(from: &str, to: &str) {
    Pauses::new().unwrap().insert_whole(at(from), at(to)).unwrap();
}

fn stated(from: &str, to: &str, reason: &str) {
    day_edit::away(at(from), at(to), reason).unwrap();
}

fn times() -> (NaiveDateTime, Option<NaiveDateTime>) {
    let day = Workdays::new().unwrap().fetch(date()).unwrap().unwrap();
    (day.start, day.end)
}

fn timeline() -> Timeline {
    Timeline::read(date()).unwrap().unwrap()
}

/// The day's stretches as `09:00-13:00 work`, the seconds left out.
fn told() -> Vec<String> {
    let told = |row: &Row| {
        let what = match row {
            Row::Work { counted, .. } => if *counted { "work" } else { "too short" }.to_string(),
            Row::Away { pause, .. } => format!("away {}", pause.because()).trim().to_string(),
        };
        format!("{}-{} {what}", row.start().format("%H:%M"), row.end().format("%H:%M"))
    };
    timeline().rows.iter().map(told).collect()
}

/// The first stretch away of the day.
fn away() -> (Row, Pause) {
    let day = timeline();
    let found = day.rows.iter().find_map(|row| match row {
        Row::Away { pause, .. } => Some((row.clone(), pause.clone())),
        Row::Work { .. } => None,
    });
    found.expect("nobody was away")
}

fn typed(text: &str) -> Typed {
    stretch(text).unwrap()
}

#[test]
#[serial]
fn the_times_of_a_day_are_said_without_a_terminal() {
    let desk = Desk::with_a_day();

    let said = desk.says(&["day", "edit", DAY, "--start", "8:30", "--end", "17:15"]);
    assert!(said.contains("Wednesday, August 12: 08:30 - 17:15 (was 09:00 - 18:00)."), "{said}");
    assert!(said.contains("7h 59m worked"), "{said}");
    assert_eq!(times(), (at("08:30:00"), Some(at("17:15:00"))));

    // One of them alone leaves the other as it was, to the second.
    desk.says(&["day", "edit", DAY, "--end", "18:20"]);
    assert_eq!(times(), (at("08:30:00"), Some(at("18:20:00"))));
}

#[test]
#[serial]
fn a_minute_on_record_keeps_its_seconds() {
    let desk = Desk::with_a_day();
    let said = desk.says(&["day", "edit", DAY, "--start", "09:00", "--end", "18:00"]);
    assert!(said.contains("Wednesday, August 12 is 09:00 - 18:00 already."), "{said}");
    assert_eq!(times(), (at("09:00:10"), Some(at("18:00:40"))));
}

#[test]
#[serial]
fn a_day_nobody_recorded_is_recorded_by_its_times() {
    let desk = Desk::new();
    assert!(desk.refuses(&["day", "edit", DAY, "--start", "09:00"]).contains("with --end"));
    assert!(desk.refuses(&["day", "edit", DAY, "--end", "18:00"]).contains("with --start"));
    assert!(Timeline::read(date()).unwrap().is_none(), "a refusal records nothing");

    let said = desk.says(&["day", "edit", DAY, "--start", "10:00", "--end", "16:30"]);
    assert!(said.contains("Wednesday, August 12: 10:00 - 16:30."), "{said}");
    assert_eq!(told(), ["10:00-16:30 work"]);

    // Today goes on, so its beginning is enough.
    let said = desk.says(&["day", "edit", "--start", "00:00"]);
    assert!(said.contains("since 00:00."), "{said}");
    let today = Workdays::new().unwrap().fetch(Local::now().date_naive()).unwrap().unwrap();
    assert_eq!((today.start.time(), today.end), (NaiveTime::MIN, None));
}

#[test]
#[serial]
fn what_cannot_have_been_is_refused() {
    let desk = Desk::with_a_day();
    let tomorrow = (Local::now().date_naive() + Duration::days(1)).to_string();
    for (args, because) in [
        (&["--end", "08:00"][..], "a day that begins at 09:00 cannot end at 08:00"),
        (&["--start", "18:30"], "a day that begins at 18:30 cannot end at 18:00"),
        (&["--start", "9"], "expected HH:MM"),
        (&[], "asked on a terminal"),
    ] {
        let complaint = desk.refuses(&[&["day", "edit", DAY], args].concat());
        assert!(complaint.contains(because), "{args:?}: {complaint}");
    }
    assert!(desk.refuses(&["day", "edit", &tomorrow, "--start", "09:00"]).contains("has not begun yet"));
    assert_eq!(times(), (at("09:00:10"), Some(at("18:00:40"))));
}

#[test]
#[serial]
fn a_day_reads_stretch_by_stretch() {
    let _desk = Desk::with_a_day();
    stated("10:00:00", "11:00:00", "meeting");
    seen("13:50:00", "14:20:00");
    assert_eq!(
        told(),
        [
            "09:00-13:00 work",
            "10:00-11:00 away meeting (work)",
            "13:00-13:45 away",
            "13:45-13:50 too short",
            "13:50-14:20 away",
            "14:20-18:00 work",
        ]
    );
}

/// Nobody ended the day, and the watcher saw a quiet that lasted until the
/// next morning: that is a night, not a stretch of the day to correct.
#[test]
#[serial]
fn the_night_after_an_unended_day_is_not_in_it() {
    let _desk = Desk::new();
    workday("09:00:00", None);
    seen("13:00:00", "13:45:00");
    let night = at("17:30:00");
    Pauses::new().unwrap().insert_whole(night, night + Duration::hours(15)).unwrap();

    assert_eq!(told(), ["09:00-13:00 work", "13:00-13:45 away", "13:45-17:30 work"]);
    assert_eq!(timeline().until, night);
}

/// What the watcher saw stays in the record whatever is said about it, so a
/// correction can be taken back.
#[test]
#[serial]
fn a_correction_is_said_over_what_the_watcher_saw() {
    let _desk = Desk::with_a_day();
    let (_, pause) = away();

    day_edit::say_why(&pause, false, "lunch").unwrap();
    assert_eq!(told(), ["09:00-13:00 work", "13:00-13:45 away lunch", "13:45-18:00 work"]);

    let (_, lunch) = away();
    assert!(lunch.protected && lunch.id != pause.id);
    day_edit::take_back(&lunch).unwrap();
    assert_eq!(told(), ["09:00-13:00 work", "13:00-13:45 away", "13:45-18:00 work"]);

    day_edit::count_as_work(&pause, false, true).unwrap();
    assert_eq!(told(), ["09:00-18:00 work", "13:00-13:45 away work"]);
}

#[test]
#[serial]
fn the_minutes_a_shorter_pause_gives_up_are_work() {
    let _desk = Desk::with_a_day();
    let (row, pause) = away();
    let (from, to) = timeline().place(&row, typed("13:00-13:30")).unwrap();
    let corrected = day_edit::move_to(&pause, from, to).unwrap();

    assert_eq!(corrected.worked, [(at("13:30:00"), at("13:45:20"))]);
    assert_eq!(told(), ["09:00-13:00 work", "13:00-13:30 away", "13:30-18:00 work", "13:30-13:45 away work"]);

    // One already stated is moved where it is, and gives nothing to anybody.
    let (row, pause) = away();
    let (from, to) = timeline().place(&row, typed("12:30-13:30")).unwrap();
    let corrected = day_edit::move_to(&pause, from, to).unwrap();
    assert_eq!((corrected.worked.len(), corrected.pause.id), (0, pause.id));
    assert_eq!(told()[..2], ["09:00-12:30 work", "12:30-13:30 away"]);
}

#[test]
#[serial]
fn a_typed_minute_means_the_moment_on_record() {
    let _desk = Desk::with_a_day();
    stated("15:00:05", "15:30:25", "dentist");
    let day = timeline();
    let place = |row: &Row, text: &str| day.place(row, typed(text));
    let work = &day.rows[2];
    assert_eq!(work.start(), at("13:45:20"));

    assert_eq!(place(work, "13:45-15:00"), Ok((at("13:45:20"), at("15:00:05"))));
    assert_eq!(place(work, "14:00-14:30"), Ok((at("14:00:00"), at("14:30:00"))));
    // Over what the watcher saw is a correction; over somebody's word is not.
    assert_eq!(place(work, "13:20-14:30"), Ok((at("13:20:00"), at("14:30:00"))));
    assert_eq!(place(work, "14:00-15:10").unwrap_err(), "15:00 - 15:30: dentist is there already");
    // Its own times are nobody else's.
    let dentist = &day.rows[3];
    assert_eq!(place(dentist, "14:50-15:40"), Ok((at("14:50:00"), at("15:40:00"))));

    assert_eq!(place(&day.rows[0], "09:00-09:30"), Ok((at("09:00:10"), at("09:30:00"))));
    assert_eq!(place(day.rows.last().unwrap(), "17:30-18:00"), Ok((at("17:30:00"), at("18:00:40"))));
    for outside in ["08:59-10:00", "17:30-18:01"] {
        assert_eq!(place(work, outside).unwrap_err(), "the day is 09:00 - 18:00");
    }
}

/// `meeting` makes a pause work and `lunch` does not - unless it was marked as
/// work by hand, which no reason takes off.
#[test]
#[serial]
fn a_reason_decides_until_somebody_has() {
    let _desk = Desk::with_a_day();
    let becomes = |reason: &str| {
        let (_, pause) = away();
        let now = day_edit::say_why(&pause, false, reason).unwrap().pause;
        (now.reason, now.work)
    };
    let word = |reason: &str| Some(reason.to_string());
    assert_eq!(becomes("a meeting"), (word("a meeting"), true));
    assert_eq!(becomes("lunch"), (word("lunch"), false));

    let (_, pause) = away();
    day_edit::count_as_work(&pause, false, true).unwrap();
    assert_eq!(becomes("reading on paper"), (word("reading on paper"), true));
    assert_eq!(becomes("  "), (None, true));
}

#[test]
fn times_are_read_the_ways_people_write_them() {
    let time = |text: &str| text.parse::<NaiveTime>().unwrap();
    for (text, from, to) in [
        ("13:00-13:45", "13:00:00", "13:45:00"),
        (" 9:05 - 10:00 ", "09:05:00", "10:00:00"),
        ("13:00\u{2013}13:45", "13:00:00", "13:45:00"),
    ] {
        assert_eq!(
            stretch(text),
            Ok(Typed {
                from: time(from),
                to: time(to)
            }),
            "{text}"
        );
    }
    for (text, because) in [
        ("13:00", "expected HH:MM-HH:MM"),
        ("13:00-", "expected HH:MM"),
        ("1300-1345", "expected HH:MM"),
        ("13:00-13:00", "is not after"),
    ] {
        let complaint = stretch(text).unwrap_err();
        assert!(complaint.contains(because), "{text}: {complaint}");
    }
    assert!(clock("24:00").is_err());
}

/// Which way round two times go depends on the day: an evening has them past
/// midnight, and this one is over by then.
#[test]
#[serial]
fn a_stretch_backwards_is_refused_by_its_day() {
    let _desk = Desk::with_a_day();
    let (row, _) = away();
    let complaint = timeline().place(&row, typed("13:45-13:00")).unwrap_err();
    assert!(complaint.contains("13:00 is not after 13:45"), "{complaint}");
}

#[test]
#[serial]
fn whoever_was_told_of_the_day_is_told_again() {
    let desk = Desk::with_a_day();
    let config = kasl::libs::data_storage::DataStorage::new().get_path("config.json").unwrap();
    let server = serde_json::json!({"kasl_server": {"url": "https://kasl.example.com"}});
    std::fs::write(config, server.to_string()).unwrap();
    ReportDeliveries::new().unwrap().record(date(), "si").unwrap();
    let waiting = || ServerOutbox::new().unwrap().pending().unwrap().len();

    let said = desk.says(&["day", "edit", DAY, "--end", "18:00"]);
    assert!(!said.contains("--send"), "nothing changed, so nobody is owed a word: {said}");
    assert_eq!(waiting(), 0);

    let said = desk.says(&["day", "edit", DAY, "--end", "17:00"]);
    assert!(said.contains(&format!("`kasl report --date {DAY} --send`")), "{said}");
    assert_eq!(waiting(), 1);
}
