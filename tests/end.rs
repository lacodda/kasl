//! `kasl end`: the end it writes, what it says of the day, and what it leaves
//! for the evening. Where the report goes is in `plugins.rs`, beside the
//! plugins that take it.
//!
//! Every run here has no terminal, so nothing is asked: what would be a
//! question is a line instead.

use chrono::{Days, Local, NaiveDate, NaiveDateTime};
use kasl::db::tasks::Tasks;
use kasl::db::workdays::Workdays;
use kasl::libs::task::Task;
use serial_test::serial;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

/// A data directory of its own, for this process and the binary it runs.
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

    /// Opens a workday, and has the watcher see these breaks on it.
    fn day(&self, date: NaiveDate, start: &str, breaks: &[(&str, &str)]) {
        let conn = Workdays::new().unwrap().conn;
        conn.execute("INSERT INTO workdays (date, start) VALUES (?1, ?2)", (date, format!("{date} {start}")))
            .unwrap();
        kasl::db::pauses::Pauses::new().unwrap();
        for (from, to) in breaks {
            conn.execute(
                "INSERT INTO pauses (start, end, duration) VALUES (?1, ?2, strftime('%s', ?2) - strftime('%s', ?1))",
                (format!("{date} {from}"), format!("{date} {to}")),
            )
            .unwrap();
        }
    }

    /// Writes a task down on a date; `chain` carries on an earlier one.
    fn task(&self, date: NaiveDate, name: &str, percent: i32, chain: Option<i32>) -> i32 {
        let mut tasks = Tasks::new().unwrap();
        let mut task = Task::new(name, "", Some(percent));
        task.task_id = chain;
        tasks.insert(&task).unwrap();
        let id = tasks.id.unwrap();
        tasks
            .conn
            .execute("UPDATE tasks SET timestamp = ?1 WHERE id = ?2", (format!("{date} 11:00:00"), id))
            .unwrap();
        id
    }

    fn end_of(&self, date: NaiveDate) -> Option<NaiveDateTime> {
        Workdays::new().unwrap().fetch(date).unwrap().unwrap().end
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
        let said = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(out.status.success(), "kasl {args:?}: {said}{}", String::from_utf8_lossy(&out.stderr));
        said
    }

    /// Why a command that must fail did.
    fn refuses(&self, args: &[&str]) -> String {
        let out = self.kasl(args);
        assert_eq!(out.status.code(), Some(1), "kasl {args:?} was to be refused");
        String::from_utf8_lossy(&out.stderr).to_string()
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

#[test]
#[serial]
fn ending_today_says_what_it_came_to_and_what_is_open() {
    let desk = Desk::new();
    desk.day(today(), "00:00:00", &[]);
    desk.task(today(), "Fix the login", 100, None);
    let open = desk.task(today(), "Draw the chart", 40, None);

    let said = desk.says(&["end"]);

    assert!(said.contains("Workday ended: 00:00 - "), "{said}");
    assert!(said.contains("2 tasks (1 done)."), "{said}");
    assert!(said.contains("This week: "), "{said}");
    assert!(said.contains(&format!("[{open}] Draw the chart (40%)")), "{said}");
    assert!(!said.contains("Fix the login"), "what is finished is not left over:\n{said}");
    assert!(!said.contains("report"), "with nowhere to send it nothing is said of sending:\n{said}");
    assert!(desk.end_of(today()).is_some());
}

#[test]
#[serial]
fn a_forgotten_day_ends_where_it_was_last_seen_and_keeps_that_end() {
    let desk = Desk::new();
    let day = today() - Days::new(3);
    desk.day(day, "09:00:00", &[("12:00:00", "13:00:00"), ("17:30:00", "17:32:00")]);
    let date = day.to_string();

    let said = desk.says(&["end", "--date", &date]);
    let named = day.format("%A, %B %-d").to_string();
    assert!(
        said.contains(&format!("{named} ended: 09:00 - 17:32, the last activity seen that day.")),
        "{said}"
    );
    assert!(said.contains("7h 32m worked"), "{said}");
    assert!(!said.contains("This week"), "a past day says nothing of this week:\n{said}");
    let end = day.and_hms_opt(17, 32, 0);
    assert_eq!(desk.end_of(day), end);

    let said = desk.says(&["end", "--date", &date]);
    assert!(said.contains(&format!("{named} was ended already: 09:00 - 17:32.")), "{said}");
    assert_eq!(desk.end_of(day), end);
}

#[test]
#[serial]
fn a_task_carried_on_since_is_not_left_open_on_the_day_it_was_carried_from() {
    let desk = Desk::new();
    let yesterday = today() - Days::new(1);
    desk.day(yesterday, "09:00:00", &[("17:00:00", "17:05:00")]);
    let carried = desk.task(yesterday, "Draw the chart", 40, None);
    desk.task(today(), "Draw the chart", 80, Some(carried));
    desk.task(yesterday, "Order the parts", 10, None);

    let said = desk.says(&["end", "--date", "yesterday"]);

    assert!(said.contains("Order the parts (10%)"), "{said}");
    assert!(!said.contains("Draw the chart"), "{said}");
}

#[test]
#[serial]
fn a_day_with_nothing_to_end_is_refused() {
    let desk = Desk::new();
    assert!(desk.refuses(&["end"]).contains("No workday was started"));
    let tomorrow = (today() + Days::new(1)).to_string();
    assert!(desk.refuses(&["end", "--date", &tomorrow]).contains("has not begun yet"));
    assert!(desk.refuses(&["end", "--date", "noon"]).contains("noon"));
}
