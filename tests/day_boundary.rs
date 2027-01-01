//! A day that goes on past midnight, through the commands: its work, its
//! pauses and its tasks are of the date it began on, and days recorded before
//! there was a boundary read as they always have.

use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use kasl::db::day_bounds::DayBounds;
use kasl::db::db::Db;
use kasl::db::tasks::Tasks;
use kasl::db::workdays::Workdays;
use kasl::libs::by_hand;
use kasl::libs::day_end::{self, Closed};
use kasl::libs::task::TaskFilter;
use serial_test::serial;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

/// A Tuesday whose work went on until half past one, and the morning after.
const EVENING: &str = "2026-08-11";
const MORNING: &str = "2026-08-12";

struct Desk {
    dir: TempDir,
}

impl Desk {
    /// Days that begin at three from `since` on, and at midnight before.
    fn new(since: &str) -> Self {
        let dir = TempDir::new().unwrap();
        // SAFETY: tests touching the env are #[serial]
        unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("LOCALAPPDATA", dir.path());
        }
        put("INSERT INTO day_bounds (date, begins) VALUES (?1, '03:00')", &[since]);
        Desk { dir }
    }

    /// Tuesday from 14:00 to 01:30 with supper in it, and Wednesday from ten.
    fn with_a_late_evening(since: &str) -> Self {
        let desk = Self::new(since);
        put(
            "INSERT INTO workdays (date, start, end) VALUES (?1, '2026-08-11 14:00:00', '2026-08-12 01:30:00')",
            &[EVENING],
        );
        put(
            "INSERT INTO workdays (date, start, end) VALUES (?1, '2026-08-12 10:00:00', '2026-08-12 18:00:00')",
            &[MORNING],
        );
        for (start, end, minutes) in [
            ("2026-08-11 19:00:00", "2026-08-11 20:00:00", 60),
            ("2026-08-12 00:10:00", "2026-08-12 00:40:00", 30),
            ("2026-08-12 13:00:00", "2026-08-12 14:00:00", 60),
        ] {
            put(
                "INSERT INTO pauses (start, end, duration) VALUES (?1, ?2, ?3)",
                &[start, end, &(minutes * 60).to_string()],
            );
        }
        for (name, at) in [("Draw the map", "2026-08-11 15:00:00"), ("Fix the tide tables", "2026-08-12 01:05:00")] {
            put(
                "INSERT INTO tasks (task_id, timestamp, name, comment, completeness, excluded_from_search) VALUES (0, ?2, ?1, '', 100, 0)",
                &[name, at],
            );
        }
        put("UPDATE tasks SET task_id = id", &[]);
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

    fn json(&self, args: &[&str]) -> serde_json::Value {
        let said = self.says(args);
        serde_json::from_str(&said).unwrap_or_else(|error| panic!("{args:?}: {error}: {said}"))
    }
}

fn put(sql: &str, values: &[&str]) {
    Db::new().unwrap().conn.execute(sql, rusqlite::params_from_iter(values)).unwrap();
}

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn at(text: &str) -> NaiveDateTime {
    text.parse().unwrap()
}

fn tasks_of(day: &str) -> Vec<String> {
    let tasks = Tasks::new().unwrap().fetch(TaskFilter::Date(date(day))).unwrap();
    tasks.into_iter().map(|task| task.name).collect()
}

fn names(document: &serde_json::Value) -> Vec<&str> {
    let tasks = document["tasks"].as_array().unwrap();
    tasks.iter().map(|task| task["name"].as_str().unwrap()).collect()
}

#[test]
#[serial]
fn a_late_evening_is_one_day() {
    let desk = Desk::with_a_late_evening("2026-08-01");

    let report = desk.json(&["report", "--date", EVENING, "--json"]);
    assert_eq!(names(&report), ["Draw the map", "Fix the tide tables"]);
    let pauses = desk.json(&["pauses", "--date", EVENING, "--json"]);
    assert_eq!(pauses["pauses"].as_array().unwrap().len(), 2, "{pauses}");

    // The morning after has its own, and nothing of the night.
    let pauses = desk.json(&["pauses", "--date", MORNING, "--json"]);
    assert_eq!(pauses["pauses"].as_array().unwrap().len(), 1, "{pauses}");
    assert_eq!(tasks_of(MORNING), Vec::<String>::new());
}

#[test]
#[serial]
fn days_recorded_before_the_boundary_read_as_they_did() {
    // The boundary came the day after: Tuesday still ends at midnight.
    let desk = Desk::with_a_late_evening("2026-08-20");

    let report = desk.json(&["report", "--date", EVENING, "--json"]);
    assert_eq!(names(&report), ["Draw the map"]);
    assert_eq!(tasks_of(MORNING), ["Fix the tide tables"]);
}

#[test]
#[serial]
fn hours_past_midnight_are_said_by_the_clock() {
    let desk = Desk::with_a_late_evening("2026-08-01");

    desk.says(&["day", "edit", EVENING, "--end", "02:15"]);
    let day = Workdays::new().unwrap().fetch(date(EVENING)).unwrap().unwrap();
    assert_eq!(day.end, Some(at("2026-08-12T02:15:00")));

    desk.says(&["pauses", "add", "--date", EVENING, "--start", "01:10", "--minutes", "10", "--keep"]);
    let pauses = desk.json(&["pauses", "--date", EVENING, "--json"]);
    let last = pauses["pauses"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["start"], "2026-08-12T01:10:00", "{pauses}");

    // Half past two is the evening's still, and no morning begins at it.
    let out = desk.kasl(&["day", "edit", MORNING, "--start", "02:30"]);
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains("begins at 03:00, and 02:30 before that is the day before's"), "{said}");
}

#[test]
#[serial]
fn a_changed_boundary_holds_from_tomorrow() {
    let _desk = Desk::new("2026-08-01");
    let tomorrow = Local::now().date_naive() + Duration::days(1);
    let hour = |date: NaiveDate| DayBounds::read().unwrap().begins(date).format("%H:%M").to_string();
    assert_eq!(hour(tomorrow), "03:00");

    let set = |to: &str| {
        let mut config = kasl::libs::config::Config::read().unwrap();
        config.monitor.get_or_insert_with(Default::default).day_boundary = to.to_string();
        config.save().unwrap();
    };
    set("05:30");
    assert_eq!(hour(tomorrow), "05:30");
    assert_eq!(hour(date(MORNING)), "03:00", "a day on record stays what it was");

    // Changed back the same day, as if nothing had been.
    set("03:00");
    assert_eq!(hour(tomorrow), "03:00");
    let rows: i64 = Db::new()
        .unwrap()
        .conn
        .query_row("SELECT count(*) FROM day_bounds", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1);
}

/// `kasl end` at ten past midnight ends the evening. The clock is the
/// machine's, so the boundary is put where "ten past midnight" is now.
#[test]
#[serial]
fn ending_the_day_after_midnight_ends_the_evening() {
    let now = Local::now().naive_local();
    // Past noon no boundary can be ahead of the clock: nothing to check then.
    let Some(ahead) = kasl::db::day_bounds::boundary(&(now + Duration::minutes(5)).format("%H:%M").to_string())
        .ok()
        .filter(|_| now.date() == (now + Duration::minutes(5)).date())
    else {
        return;
    };
    let _desk = Desk::new("2026-08-01");
    let (today, yesterday) = (now.date(), now.date().pred_opt().unwrap());
    put(
        "INSERT INTO day_bounds (date, begins) VALUES (?1, ?2)",
        &[&yesterday.to_string(), &ahead.format("%H:%M").to_string()],
    );
    put(
        "INSERT INTO workdays (date, start) VALUES (?1, ?2)",
        &[&yesterday.to_string(), &format!("{yesterday} 15:00:00")],
    );

    assert_eq!(kasl::db::day_bounds::today().unwrap(), yesterday);
    by_hand::take(by_hand::this_second(), Some("tea"), false, false).expect("the evening is on");
    assert!(matches!(day_end::close(yesterday).unwrap(), Closed::Ended(end) if end.date() == today));
}
