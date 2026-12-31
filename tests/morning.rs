//! `kasl morning`: how the last day worked was left, what is in progress, and
//! what the inbox did in between.

use chrono::{Days, Local, NaiveDate, NaiveDateTime};
use kasl::db::calendar::CalendarDays;
use kasl::db::inbox::{Inbox, InboxUpsert};
use kasl::db::tasks::Tasks;
use kasl::db::workdays::Workdays;
use kasl::libs::calendar::{Exception, Leave, Unlike};
use kasl::libs::data_storage::DataStorage;
use kasl::libs::task::Task;
use serde_json::Value;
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

    /// Records a workday from 09:00, seen last at 17:32 and closed at `end`.
    fn day(&self, date: NaiveDate, end: Option<&str>) {
        let conn = Workdays::new().unwrap().conn;
        conn.execute(
            "INSERT INTO workdays (date, start, end) VALUES (?1, ?2, ?3)",
            (date, format!("{date} 09:00:00"), end.map(|end| format!("{date} {end}"))),
        )
        .unwrap();
        kasl::db::pauses::Pauses::new().unwrap();
        conn.execute(
            "INSERT INTO pauses (start, end, duration) VALUES (?1, ?2, 120)",
            (format!("{date} 17:30:00"), format!("{date} 17:32:00")),
        )
        .unwrap();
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

    /// Puts an issue in the inbox, first seen at a moment, and sets these columns of it.
    fn issue(&self, key: &str, seen: NaiveDateTime, set: &[(&str, &str)]) {
        Inbox::new()
            .unwrap()
            .upsert_batch(&[InboxUpsert {
                issue_key: key.to_string(),
                issue_id: key.to_string(),
                summary: format!("About {key}"),
                status_id: Some("10".to_string()),
                status_name: "Open".to_string(),
                priority: Some("Medium".to_string()),
                priority_rank: 3,
                sort_value: None,
                url: format!("https://jira.example.com/browse/{key}"),
                raw_updated: None,
                issue_type: None,
                project: None,
                source: "jira".to_string(),
            }])
            .unwrap();
        let conn = Workdays::new().unwrap().conn;
        conn.execute("UPDATE inbox SET first_seen = ?1 WHERE issue_key = ?2", (seen, key)).unwrap();
        for (column, value) in set {
            conn.execute(&format!("UPDATE inbox SET {column} = ?1 WHERE issue_key = ?2"), (value, key))
                .unwrap();
        }
    }

    fn kasl(&self, args: &[&str]) -> Output {
        self.kasl_in(args, &[])
    }

    fn kasl_in(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kasl"))
            .args(args)
            .env("HOME", self.dir.path())
            .env("LOCALAPPDATA", self.dir.path())
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn says(&self) -> String {
        let out = self.kasl(&["morning"]);
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{said}");
        said
    }

    fn document(&self) -> Value {
        let out = self.kasl(&["morning", "--json"]);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn keys(document: &Value, what: &str) -> Vec<String> {
    let issues = document["inbox"][what].as_array().unwrap();
    issues.iter().map(|issue| issue["key"].as_str().unwrap().to_string()).collect()
}

#[test]
#[serial]
fn a_day_left_open_and_a_report_not_sent_are_named_with_their_commands() {
    let desk = Desk::new();
    // An address nothing answers at: a brief asks no server.
    let config = DataStorage::new().get_path("config.json").unwrap();
    std::fs::write(
        &config,
        r#"{"si": {"login": "employee", "auth_url": "https://192.0.2.1", "api_url": "https://192.0.2.1"}}"#,
    )
    .unwrap();
    let friday = today() - Days::new(3);
    desk.day(friday, None);
    desk.task(friday, "Fix the login", 100, None);

    let said = desk.says();
    let named = friday.format("%A, %B %-d").to_string();
    assert!(said.contains(&format!("{named}: 09:00 - 17:32, 8h 32m worked")), "{said}");
    assert!(said.contains("1 task (1 done)."), "{said}");
    assert!(said.contains(&format!("`kasl end --date {friday}` ends it at 17:32")), "{said}");
    assert!(said.contains(&format!("`kasl report --date {friday} --send` sends it")), "{said}");
    assert!(
        Workdays::new().unwrap().fetch(friday).unwrap().unwrap().end.is_none(),
        "a brief changes nothing"
    );

    let last = &desk.document()["last_day"];
    assert_eq!(last["date"], friday.to_string());
    assert_eq!(last["ended_at"], format!("{friday}T17:32:00"));
    assert_eq!((&last["closed"], &last["report_owed"]), (&Value::Bool(false), &Value::Bool(true)));

    // Yesterday goes by its name, and a settled day needs nothing.
    let yesterday = today() - Days::new(1);
    desk.day(yesterday, Some("18:00:00"));
    kasl::db::report_deliveries::ReportDeliveries::new().unwrap().record(yesterday, "si").unwrap();
    let said = desk.says();
    assert!(said.contains("Yesterday: 09:00 - 18:00"), "{said}");
    assert!(!said.contains("--send") && !said.contains("kasl end"), "{said}");
}

#[test]
#[serial]
fn the_inbox_is_told_from_the_end_of_the_last_day_and_not_by_the_clock() {
    let desk = Desk::new();
    let last = today() - Days::new(4);
    desk.day(last, Some("18:00:00"));
    let at = |days: u64, time: &str| format!("{} {time}", last + Days::new(days));
    let seen = |text: String| NaiveDateTime::parse_from_str(&text, "%Y-%m-%d %H:%M:%S").unwrap();

    desk.issue("KA-1", seen(at(0, "12:00:00")), &[]);
    desk.issue("KA-2", seen(at(1, "08:00:00")), &[]);
    desk.issue(
        "KA-3",
        seen(at(0, "12:00:00")),
        &[("changed_at", &at(2, "10:00:00")), ("last_change", "status→Reopened")],
    );
    desk.issue(
        "KA-4",
        seen(at(0, "12:00:00")),
        &[("changed_at", &at(0, "13:00:00")), ("last_change", "status→Review")],
    );
    desk.issue("KA-5", seen(at(0, "12:00:00")), &[("woke_at", &at(1, "09:00:00"))]);
    // In hand and resolved meanwhile; never in hand and gone; dismissed.
    desk.issue(
        "KA-6",
        seen(at(0, "12:00:00")),
        &[("taken_at", &at(0, "14:00:00")), ("gone_at", &at(1, "11:00:00")), ("left_reason", "resolved")],
    );
    desk.issue("KA-7", seen(at(0, "12:00:00")), &[("gone_at", &at(1, "11:00:00"))]);
    desk.issue("KA-8", seen(at(1, "12:00:00")), &[("dismissed", "1")]);

    let document = desk.document();
    assert_eq!(document["inbox"]["since"], format!("{last}T18:00:00"));
    assert_eq!(keys(&document, "new"), ["KA-2"]);
    assert_eq!(keys(&document, "changed"), ["KA-3"]);
    assert_eq!(keys(&document, "back"), ["KA-5"]);
    assert_eq!(keys(&document, "left"), ["KA-6"]);

    let said = desk.says();
    assert!(said.contains("NEW") && said.contains("About KA-2"), "{said}");
    assert!(said.contains("status→Reopened  KA-3"), "{said}");
    assert!(said.contains("resolved") && said.contains("About KA-6"), "{said}");
    assert!(!said.contains("KA-4") && !said.contains("KA-7") && !said.contains("KA-8"), "{said}");
}

#[test]
#[serial]
fn a_task_is_in_progress_once_and_where_it_got_to() {
    let desk = Desk::new();
    let chart = desk.task(today() - Days::new(3), "Draw the chart", 20, None);
    desk.task(today() - Days::new(2), "Draw the chart", 60, Some(chart));
    let done = desk.task(today() - Days::new(3), "Fix the login", 50, None);
    desk.task(today() - Days::new(1), "Fix the login", 100, Some(done));
    desk.task(today() - Days::new(40), "Long forgotten", 10, None);
    desk.task(today(), "Order the parts", 0, None);

    let open: Vec<(String, i64)> = desk.document()["open_tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| (task["name"].as_str().unwrap().to_string(), task["completeness"].as_i64().unwrap()))
        .collect();
    assert_eq!(
        open,
        [("Order the parts".to_string(), 0), ("Draw the chart".to_string(), 60)],
        "the latest touched first"
    );
}

/// What is written down today is today's by the clock on the wall. The rows
/// were compared with the date in Greenwich, so an evening west of it - and a
/// morning east of it - was offered tasks it already had.
#[cfg(unix)]
#[test]
#[serial]
fn a_task_of_today_is_open_once_wherever_the_clock_is() {
    use chrono::Timelike;
    let desk = Desk::new();
    // One of the two ends of the earth is on another date than Greenwich now.
    let zone = if chrono::Utc::now().hour() < 12 { "XXX12" } else { "XXX-14" };
    let run = |args: &[&str]| {
        let out = desk.kasl_in(args, &[("TZ", zone)]);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    };
    run(&["task", "add", "--name", "Order the parts", "--completeness", "10"]);

    let document: Value = serde_json::from_slice(&run(&["morning", "--json"])).unwrap();
    assert_eq!(document["open_tasks"].as_array().unwrap().len(), 1, "{document:#}");
}

#[test]
#[serial]
fn a_day_unlike_the_others_says_so_first() {
    let desk = Desk::new();
    let mut days = CalendarDays::new().unwrap();
    let set = |kind, note: Option<&str>| {
        let (date, note) = (today(), note.map(str::to_string));
        CalendarDays::new().unwrap().set(&Unlike { date, kind, note }).unwrap();
    };

    set(Exception::ShortDay, None);
    assert!(desk.says().contains("Today is a short day: 7h."), "{}", desk.says());

    set(Exception::Holiday, Some("Founders' Day"));
    assert!(desk.says().contains("Today is a holiday: Founders' Day."), "{}", desk.says());
    assert_eq!(desk.document()["norm_seconds"], 0);

    days.take_off(&[today()], Leave::Sick, Some("the flu")).unwrap();
    assert!(desk.says().contains("You are off today: sick leave, the flu."), "{}", desk.says());
    assert_eq!(desk.document()["kind"], "sick");
}

#[test]
#[serial]
fn a_record_that_begins_today_has_a_morning_too() {
    let desk = Desk::new();
    let said = desk.says();
    assert!(said.contains("No day worked before today is on record."), "{said}");
    assert!(said.contains("Nothing is in progress."), "{said}");
    assert!(!said.contains("behind"), "nothing was asked before the record began:\n{said}");
    assert!(desk.document()["last_day"].is_null());
}
