//! Plan and fact, run as the binary: an estimate is of the task and goes along
//! with it, the time spent is of a day, and the report says what the day went
//! on without guessing at the rest.

use kasl::db::db::Db;
use kasl::db::tasks::Tasks;
use kasl::libs::task::{Task, TaskFilter};
use serde_json::{Value, json};
use serial_test::serial;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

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

    fn kasl(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kasl"))
            .args(args)
            .env("HOME", self.dir.path())
            .env("LOCALAPPDATA", self.dir.path())
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn says(&self, args: &[&str]) -> String {
        let out = self.kasl(args);
        assert!(out.status.success(), "{args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn document(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.says(args)).unwrap()
    }

    /// The one task with this id, as `--json` has it.
    fn task(&self, id: i64) -> Value {
        self.document(&["task", "show", &id.to_string(), "--json"])["tasks"][0].clone()
    }

    /// A finished day of eight hours with an hour of meeting in it, which is work.
    fn worked_on(&self, date: &str) {
        let db = Db::new().unwrap();
        db.conn
            .execute(
                "INSERT INTO workdays (date, start, end) VALUES (?1, ?1 || ' 09:00:00', ?1 || ' 17:00:00')",
                [date],
            )
            .unwrap();
        db.conn
            .execute(
                "INSERT INTO pauses (start, end, duration, protected, reason, work) VALUES (?1 || ' 11:00:00', ?1 || ' 12:00:00', 3600, 1, 'meeting', 1)",
                [date],
            )
            .unwrap();
    }

    /// Writes a row as of another day.
    fn moved_to(&self, id: i64, date: &str) {
        let db = Db::new().unwrap();
        db.conn
            .execute("UPDATE tasks SET timestamp = ?1 || ' 10:00:00' WHERE id = ?2", rusqlite::params![date, id])
            .unwrap();
    }
}

fn times(task: &Value) -> (Value, Value) {
    (task["estimate_seconds"].clone(), task["spent_seconds"].clone())
}

#[test]
#[serial]
fn a_plan_goes_along_with_the_task_and_the_time_stays_with_its_day() {
    let desk = Desk::new();
    desk.says(&["task", "add", "--name", "Move the dish", "-c", "40", "--estimate", "4h", "--spent", "2h"]);
    assert_eq!(times(&desk.task(1)), (json!(14400), json!(7200)));
    desk.moved_to(1, DAY);

    desk.says(&["task", "add", "--continues", "1", "-c", "60"]);
    assert_eq!(times(&desk.task(2)), (json!(14400), Value::Null));

    // Said anew it is another plan from here on; said as none, there is none.
    desk.says(&["task", "edit", "2", "--estimate", "5h", "--spent", "1h15m"]);
    assert_eq!(times(&desk.task(2)), (json!(18000), json!(4500)));
    assert_eq!(times(&desk.task(1)), (json!(14400), json!(7200)), "the earlier day keeps what it had");
    desk.says(&["task", "edit", "2", "--spent", "0"]);
    assert_eq!(times(&desk.task(2)), (json!(18000), Value::Null));
    desk.moved_to(2, "2026-08-13");
    desk.says(&["task", "add", "--continues", "2", "-c", "70", "--estimate", "0"]);
    assert_eq!(times(&desk.task(3)), (Value::Null, Value::Null));

    // A change of something else leaves both alone.
    desk.says(&["task", "edit", "1", "-c", "45"]);
    assert_eq!(times(&desk.task(1)), (json!(14400), json!(7200)));
}

/// The rows `task find` and the inbox write for a new day say nothing of a plan.
#[test]
#[serial]
fn a_row_that_goes_on_with_a_task_has_its_plan_whoever_wrote_it() {
    let desk = Desk::new();
    desk.says(&["task", "add", "--name", "Move the dish", "-c", "40", "--estimate", "4h"]);
    desk.says(&["task", "add", "--name", "Another one", "-c", "40"]);

    let mut tasks = Tasks::new().unwrap();
    tasks
        .insert(&Task {
            task_id: Some(1),
            ..Task::new("Move the dish", "", Some(100))
        })
        .unwrap();
    tasks.insert(&Task::new("A third", "", Some(100))).unwrap();
    let estimates: Vec<Option<u32>> = tasks.fetch(TaskFilter::All).unwrap().iter().map(|task| task.estimate).collect();
    assert_eq!(estimates, [Some(240), None, Some(240), None]);
}

#[test]
#[serial]
fn the_report_says_what_the_day_went_on_and_what_nobody_said() {
    let desk = Desk::new();
    desk.worked_on(DAY);
    desk.says(&["task", "add", "--name", "Move the dish", "-c", "40", "--estimate", "4h", "--spent", "2h"]);
    desk.moved_to(1, "2026-08-11");
    desk.says(&["task", "add", "--name", "Answer the letters", "-c", "100"]);
    desk.moved_to(2, DAY);

    // Nobody said how long anything of this day took.
    let silent = desk.says(&["report", "--date", DAY]);
    assert!(!silent.contains("Where the day went") && !silent.contains("SPENT"), "{silent}");

    desk.says(&["task", "add", "--continues", "1", "-c", "90", "--spent", "3h"]);
    desk.moved_to(3, DAY);
    desk.says(&["task", "edit", "2", "--spent", "30m"]);
    let report = desk.says(&["report", "--date", DAY]);
    let told: Vec<&str> = report
        .lines()
        .skip_while(|line| !line.starts_with("Where the day went:"))
        .skip(1)
        .filter(|line| !line.is_empty())
        .take(4)
        .collect();
    assert_eq!(
        told,
        [
            "  3h      Move the dish - 5h of 4h planned, 1h over",
            "  1h      meeting",
            "  30m     Answer the letters",
            "  3h 30m  not said",
        ],
        "{report}"
    );

    // More than there was to spend is said, and nothing is left over.
    desk.says(&["task", "edit", "2", "--spent", "6h"]);
    let report = desk.says(&["report", "--date", DAY]);
    assert!(report.contains("That is 2h more than the 8h worked."), "{report}");
    assert!(!report.contains("not said"), "{report}");
}

#[test]
#[serial]
fn a_time_that_could_be_two_things_is_refused_and_nothing_is_written() {
    let desk = Desk::new();
    desk.says(&["task", "list", "--json"]);
    for (flag, said, says) in [
        ("--estimate", "90", "90h or 90m"),
        ("--estimate", "2d", "say it in hours"),
        ("--spent", "25h", "24 hours"),
        ("--spent", "a while", "2h, 45m or 1h30m"),
    ] {
        let out = desk.kasl(&["task", "add", "--name", "A task", flag, said]);
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(2), "{error}");
        assert!(error.contains(says), "{said}: {error}");
    }
    assert_eq!(desk.document(&["task", "list", "--json"]), json!({ "tasks": [] }));
}

#[test]
#[serial]
fn a_removed_task_comes_back_with_its_times() {
    let desk = Desk::new();
    desk.says(&["task", "add", "--name", "Move the dish", "-c", "40", "--estimate", "4h", "--spent", "2h"]);
    desk.says(&["task", "remove", "1", "--yes"]);
    desk.says(&["undo"]);
    assert_eq!(times(&desk.task(1)), (json!(14400), json!(7200)));
}
