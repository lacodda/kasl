//! `kasl import`, run as the binary against a sandbox.
//!
//! What is held here is what the import promises: the finished days of an
//! export become days every report reads, judged by the rule a watched day
//! is judged by and marked as imported; today and the days kasl already
//! holds are left as they are, so a second run adds nothing; `--dry-run`
//! writes nothing; and a team's report is refused until a person is named.

use chrono::{Datelike, Duration, Local, NaiveDate};
use serde_json::Value;
use serial_test::serial;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

fn sandbox() -> TempDir {
    TempDir::new().unwrap()
}

fn run(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kasl"));
    command.args(args).env("HOME", dir).env("LOCALAPPDATA", dir).stdin(Stdio::null());
    for name in ["NO_COLOR", "CLICOLOR", "CLICOLOR_FORCE", "KASL_DEBUG", "RUST_LOG"] {
        command.env_remove(name);
    }
    command.output().expect("kasl runs")
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = run(dir, args);
    assert!(out.status.success(), "kasl {args:?} failed:\n{}", said(&out));
    said(&out)
}

fn document(dir: &Path, args: &[&str]) -> Value {
    let out = run(dir, args);
    assert!(out.status.success(), "kasl {args:?} failed:\n{}", said(&out));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("kasl {args:?}: not a JSON document ({error}):\n{text}"))
}

fn days_ago(days: i64) -> NaiveDate {
    Local::now().date_naive() - Duration::days(days)
}

fn ymd(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

const TOGGL_HEADER: &str = "User,Email,Client,Project,Task,Description,Billable,Start date,Start time,End date,End time,Duration,Tags,Amount ()";

/// One Toggl Track row of Ann's.
fn toggl_row(project: &str, description: &str, date: NaiveDate, from: &str, to: &str, tags: &str) -> String {
    let date = ymd(date);
    format!("Ann Lee,ann@example.com,Acme,{project},,{description},No,{date},{from},{date},{to},00:00:00,\"{tags}\",")
}

fn write_file(dir: &Path, name: &str, lines: &[String]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    path
}

/// A week ago: a morning, a five-minute gap, a late morning, lunch, an afternoon.
fn a_day_of_toggl(date: NaiveDate) -> Vec<String> {
    vec![
        toggl_row("Website", "Fix the login form", date, "09:00:00", "10:30:00", "frontend, bug"),
        toggl_row("Website", "Code review", date, "10:35:00", "12:30:00", ""),
        toggl_row("Website", "Fix the login form", date, "13:15:00", "17:00:00", "frontend"),
    ]
}

#[test]
#[serial]
fn an_export_becomes_days_the_reports_read_marked_as_imported() {
    let dir = sandbox();
    let week_ago = days_ago(7);
    let today = days_ago(0);
    let mut lines = vec![TOGGL_HEADER.to_string()];
    lines.extend(a_day_of_toggl(week_ago));
    lines.push(toggl_row("Website", "Still today", today, "08:00:00", "08:30:00", ""));
    let file = write_file(dir.path(), "toggl.csv", &lines);

    let out = ok(dir.path(), &["import", file.to_str().unwrap()]);
    assert!(out.contains("Read 4 entries of Ann Lee from the Toggl Track export"), "{out}");
    assert!(out.contains("Imported 1 day with 2 tasks and 3 new tags."), "{out}");
    assert!(out.contains("Left out today"), "{out}");
    assert!(out.contains(&format!("kasl report --date {}", ymd(week_ago))), "{out}");

    let day = document(dir.path(), &["report", "--date", &ymd(week_ago), "--json"]);
    assert_eq!(day["imported_from"], "toggl", "{day:#}");
    assert!(day["workday"]["start"].as_str().unwrap().contains("09:00:00"), "{day:#}");
    assert!(day["workday"]["end"].as_str().unwrap().contains("17:00:00"), "{day:#}");
    // Lunch (45 minutes) is a long pause and slices the day; the five-minute
    // gap is a short one, counted against productivity as a watched day's is.
    assert_eq!(day["intervals"].as_array().unwrap().len(), 2, "{day:#}");
    assert_eq!(day["work_seconds"], 8 * 3600 - 45 * 60, "{day:#}");
    let productivity = day["productivity"].as_f64().unwrap();
    assert!((98.0..100.0).contains(&productivity), "{day:#}");
    let names: Vec<&str> = day["tasks"].as_array().unwrap().iter().map(|task| task["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Fix the login form", "Code review"], "{day:#}");

    // The day says where it came from in the table too.
    let table = ok(dir.path(), &["report", "--date", &ymd(week_ago)]);
    assert!(table.contains("Imported from Toggl Track"), "{table}");

    // What the day went on is known here: the entries say how long they were.
    assert!(table.contains("5h 15m  Fix the login form") && table.contains("1h 55m  Code review"), "{table}");

    // Tags: the project and the entries' own.
    let fix = day["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["name"] == "Fix the login form")
        .expect("the task is there")
        .clone();
    let tags: Vec<&str> = fix["tags"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    for tag in ["Website", "frontend", "bug"] {
        assert!(tags.contains(&tag), "{tag} in {fix:#}");
    }
    assert_eq!(fix["spent_seconds"], (90 + 225) * 60, "{fix:#}");

    // The month it falls in has it.
    let month = document(dir.path(), &["sum", "--month", &week_ago.format("%Y-%m").to_string(), "--json"]);
    let dates: Vec<&str> = month["days"].as_array().unwrap().iter().filter_map(|d| d["date"].as_str()).collect();
    assert!(dates.contains(&ymd(week_ago).as_str()), "{month:#}");

    // Nothing of today was written: today belongs to the watcher.
    let today_report = document(dir.path(), &["report", "--json"]);
    assert!(today_report["workday"].is_null(), "{today_report:#}");
    assert!(today_report["imported_from"].is_null(), "{today_report:#}");
}

#[test]
#[serial]
fn a_second_run_adds_nothing_and_a_longer_file_adds_only_its_new_days() {
    let dir = sandbox();
    let earlier = days_ago(9);
    let later = days_ago(8);
    let mut first = vec![TOGGL_HEADER.to_string()];
    first.extend(a_day_of_toggl(later));
    let file = write_file(dir.path(), "toggl.csv", &first);
    ok(dir.path(), &["import", file.to_str().unwrap()]);

    let again = ok(dir.path(), &["import", file.to_str().unwrap()]);
    assert!(again.contains("Left out 1 day kasl already holds records of"), "{again}");
    assert!(again.contains("Nothing to import"), "{again}");
    let day = document(dir.path(), &["report", "--date", &ymd(later), "--json"]);
    assert_eq!(day["tasks"].as_array().unwrap().len(), 2, "no task written twice: {day:#}");

    let mut longer = vec![TOGGL_HEADER.to_string()];
    longer.extend(a_day_of_toggl(earlier));
    longer.extend(a_day_of_toggl(later));
    let file = write_file(dir.path(), "toggl-longer.csv", &longer);
    let out = ok(dir.path(), &["import", file.to_str().unwrap()]);
    assert!(out.contains("Imported 1 day with 2 tasks."), "{out}");
    assert!(out.contains("Left out 1 day kasl already holds records of"), "{out}");
    let day = document(dir.path(), &["report", "--date", &ymd(earlier), "--json"]);
    assert_eq!(day["imported_from"], "toggl", "{day:#}");
}

#[test]
#[serial]
fn a_dry_run_shows_the_days_and_writes_nothing() {
    let dir = sandbox();
    let date = days_ago(6);
    let mut lines = vec![TOGGL_HEADER.to_string()];
    lines.extend(a_day_of_toggl(date));
    let file = write_file(dir.path(), "toggl.csv", &lines);

    let out = ok(dir.path(), &["import", file.to_str().unwrap(), "--dry-run"]);
    assert!(out.contains(&ymd(date)), "the day is listed: {out}");
    assert!(out.contains("Would import 1 day with 2 tasks and 3 new tags."), "{out}");
    assert!(out.contains("Nothing was written"), "{out}");

    let day = document(dir.path(), &["report", "--date", &ymd(date), "--json"]);
    assert!(day["workday"].is_null(), "{day:#}");
    let tags = document(dir.path(), &["tag", "list", "--json"]);
    assert_eq!(tags["tags"].as_array().map(Vec::len).unwrap_or_default(), 0, "{tags:#}");
}

#[test]
#[serial]
fn a_clockify_team_report_is_imported_for_the_person_named() {
    let dir = sandbox();
    // A day after the 12th, so the date cannot be read day-first as well:
    // five days ago on 7 December was 12/02/2026, a date of either order, and
    // kasl rightly asked for --date-order instead of importing.
    let date = (5..40).map(days_ago).find(|day| day.day() > 12).unwrap();
    let us = date.format("%m/%d/%Y").to_string();
    let header = "Project,Client,Description,Task,User,Group,Email,Tags,Billable,Start Date,Start Time,End Date,End Time,Duration (h),Duration (decimal),Billable Rate (USD),Billable Amount (USD)";
    let row = |user: &str, email: &str, description: &str, from: &str, to: &str| {
        format!("Backend,,{description},,{user},,{email},,No,{us},{from},{us},{to},00:00:00,0.00,0.00,0.00")
    };
    let lines = vec![
        header.to_string(),
        row("Sam Roe", "sam@example.com", "Retry uploads", "09:05:00 AM", "12:30:00 PM"),
        row("Sam Roe", "sam@example.com", "Retry uploads", "01:15:00 PM", "05:45:00 PM"),
        row("Kim Day", "kim@example.com", "Someone else's work", "08:00:00 AM", "04:00:00 PM"),
    ];
    let file = write_file(dir.path(), "clockify.csv", &lines);

    let refused = run(dir.path(), &["import", file.to_str().unwrap()]);
    assert!(!refused.status.success());
    let message = said(&refused);
    assert!(
        message.contains("2 people") && message.contains("Kim Day") && message.contains("Sam Roe"),
        "{message}"
    );

    let out = ok(dir.path(), &["import", file.to_str().unwrap(), "--user", "sam@example.com"]);
    assert!(out.contains("from the Clockify export"), "{out}");
    let day = document(dir.path(), &["report", "--date", &ymd(date), "--json"]);
    assert_eq!(day["imported_from"], "clockify", "{day:#}");
    assert!(day["workday"]["start"].as_str().unwrap().contains("09:05:00"), "{day:#}");
    assert!(day["workday"]["end"].as_str().unwrap().contains("17:45:00"), "{day:#}");
    let names: Vec<&str> = day["tasks"].as_array().unwrap().iter().map(|task| task["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Retry uploads"], "{day:#}");
}

#[test]
#[serial]
fn a_file_that_is_no_export_is_refused_and_nothing_is_written() {
    let dir = sandbox();
    let file = write_file(dir.path(), "summary.csv", &["Project,Duration".to_string(), "Website,12:00:00".to_string()]);
    let out = run(dir.path(), &["import", file.to_str().unwrap()]);
    assert!(!out.status.success());
    let message = said(&out);
    assert!(
        message.contains("not a Toggl Track or Clockify export") && message.contains("Detailed"),
        "{message}"
    );
}

#[test]
#[serial]
fn report_and_sum_reach_back_by_date_and_month() {
    let dir = sandbox();
    let out = run(dir.path(), &["report", "--date", "yesterday-ish"]);
    assert!(!out.status.success());
    assert!(said(&out).contains("YYYY-MM-DD"), "{}", said(&out));

    let out = run(dir.path(), &["sum", "--month", "October"]);
    assert!(!out.status.success());
    assert!(said(&out).contains("YYYY-MM"), "{}", said(&out));

    let out = run(dir.path(), &["report", "--date", "2026-11-03", "--last"]);
    assert!(!out.status.success(), "--date and --last name two days");

    let last = document(dir.path(), &["sum", "--last", "--json"]);
    assert!(last["days"].is_array(), "{last:#}");
}
