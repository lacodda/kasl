//! Days off, holidays and the norm: what `kasl day` and `kasl calendar` write,
//! and what a week, a month and a team server make of it.
//!
//! The week is a past one of October 2026, Monday the 5th to Sunday the 11th.

use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveTime, Timelike};
use kasl::db::server_outbox::ServerOutbox;
use kasl::db::workdays::{Workday, Workdays};
use kasl::libs::config::{Config, KaslServerConfig};
use kasl::libs::day_upload::build_day_upload;
use serde_json::{Value, json};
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

    fn with_a_team_server() -> Self {
        let desk = Self::new();
        Config {
            kasl_server: Some(KaslServerConfig {
                url: "https://team.example.com".to_string(),
                ca_certificate: None,
                pulse: false,
                send_days_from: None,
            }),
            ..Config::default()
        }
        .save()
        .unwrap();
        desk
    }

    /// Records a workday from 09:00 for so many hours.
    fn worked(&self, date: &str, hours: u32) {
        self.workday(date, "09:00:00", Some(format!("{:02}:00:00", 9 + hours)));
    }

    fn workday(&self, date: &str, start: &str, end: Option<String>) {
        Workdays::new()
            .unwrap()
            .conn
            .execute(
                "INSERT INTO workdays (date, start, end) VALUES (?1, ?2, ?3)",
                (date, format!("{date} {start}"), end.map(|end| format!("{date} {end}"))),
            )
            .unwrap();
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
        assert!(out.status.success(), "kasl {args:?}: {}", text(&out));
        text(&out)
    }

    /// What a command that must refuse printed.
    fn refuses(&self, args: &[&str]) -> String {
        let out = self.kasl(args);
        assert!(!out.status.success(), "kasl {args:?} should have refused: {}", text(&out));
        text(&out)
    }

    fn json(&self, args: &[&str]) -> Value {
        let out = self.kasl(args);
        assert!(out.status.success(), "kasl {args:?}: {}", text(&out));
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// Puts a file beside the data and returns its path.
    fn file(&self, name: &str, content: &str) -> String {
        let path = self.dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        path.to_str().unwrap().to_string()
    }

    fn today(&self) -> Option<Workday> {
        Workdays::new().unwrap().fetch(today()).unwrap()
    }

    fn queued(&self) -> Vec<String> {
        ServerOutbox::new()
            .unwrap()
            .pending()
            .unwrap()
            .into_iter()
            .map(|day| day.date.to_string())
            .collect()
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn text(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

/// The dates of an array of days, with what each was.
fn kinds(days: &Value) -> Vec<(&str, &str)> {
    let of = |day: &'_ Value, key: &str| day[key].as_str().map(str::to_string).unwrap();
    days.as_array()
        .unwrap()
        .iter()
        .map(|day| (of(day, "date"), of(day, "kind")))
        .map(|(date, kind)| (&*date.leak(), &*kind.leak()))
        .collect()
}

#[test]
#[serial]
fn a_week_is_held_against_what_its_calendar_asks() {
    let desk = Desk::new();
    desk.worked("2026-10-05", 8);
    desk.worked("2026-10-06", 9);
    desk.says(&["day", "off", "2026-10-07", "--sick", "--note", "a cold"]);
    desk.says(&["calendar", "set", "2026-10-08", "holiday", "--note", "Harvest Day"]);

    // Monday, Tuesday and Friday are asked for; Friday nobody came.
    let week = desk.json(&["week", "--date", "2026-10-05", "--json"]);
    assert_eq!(week["norm_seconds"], 24 * 3600, "{week:#}");
    assert_eq!(week["total_seconds"], 17 * 3600);
    assert_eq!(week["balance_seconds"], -7 * 3600);
    assert_eq!(week["average_seconds"], 17 * 1800, "a day off is not a day of no hours");
    assert_eq!(
        kinds(&week["days"]),
        [
            ("2026-10-05", "work"),
            ("2026-10-06", "work"),
            ("2026-10-07", "sick"),
            ("2026-10-08", "holiday")
        ]
    );
    assert_eq!(week["days"][2]["note"], "a cold");
    assert_eq!(week["days"][3]["note"], "Harvest Day");

    let said = desk.says(&["week", "--date", "2026-10-05"]);
    assert!(said.contains("Norm 24h: 7h short"), "{said}");
    assert!(said.contains("sick leave") && said.contains("Harvest Day"), "{said}");
    assert!(said.contains("17h worked"), "{said}");

    // October has 22 weekdays; one is a holiday, one was spent ill, and two
    // were over before the record began.
    let month = desk.json(&["sum", "--month", "2026-10", "--json"]);
    assert_eq!(month["norm_seconds"], 18 * 8 * 3600, "{month:#}");
    desk.worked("2026-09-30", 8);
    let month = desk.json(&["sum", "--month", "2026-10", "--json"]);
    assert_eq!(month["norm_seconds"], 20 * 8 * 3600, "{month:#}");
}

#[test]
#[serial]
fn work_on_a_day_off_is_over_the_norm() {
    let desk = Desk::new();
    desk.worked("2026-10-02", 8);
    desk.worked("2026-10-07", 3);
    desk.says(&["day", "off", "2026-10-07"]);

    let week = desk.json(&["week", "--date", "2026-10-07", "--json"]);
    assert_eq!(week["norm_seconds"], 32 * 3600);
    assert_eq!(week["total_seconds"], 3 * 3600);
    assert_eq!(kinds(&week["days"]), [("2026-10-07", "day_off")]);
    let said = desk.says(&["week", "--date", "2026-10-07"]);
    assert!(said.contains("100.0% (day off)"), "{said}");
}

#[test]
#[serial]
fn somebody_with_days_of_their_own_has_a_norm_of_their_own() {
    let desk = Desk::new();
    desk.worked("2026-10-06", 6);
    desk.says(&["config", "set", "productivity.workdays", "tue-thu"]);
    desk.says(&["config", "set", "productivity.workday_hours", "6"]);
    let said = desk.says(&["week", "--date", "2026-10-06"]);
    assert!(said.contains("Norm 18h: 12h short"), "{said}");

    desk.says(&["config", "set", "productivity.workdays", ""]);
    let said = desk.says(&["week", "--date", "2026-10-06"]);
    assert!(!said.to_lowercase().contains("norm"), "no days of work, no norm: {said}");

    let refused = desk.refuses(&["config", "set", "productivity.workdays", "monday"]);
    assert!(refused.contains("'monday' is not a day"), "{refused}");
}

#[test]
#[serial]
fn a_stretch_off_leaves_the_weekends_and_holidays_as_they_are() {
    let desk = Desk::new();
    desk.says(&["calendar", "set", "2026-10-08", "holiday"]);
    let said = desk.says(&["day", "off", "2026-10-07", "--to", "2026-10-13", "--vacation"]);
    assert!(said.contains("October 7 - October 13 (4 days): vacation."), "{said}");

    let year = desk.json(&["calendar", "2026", "--json"]);
    assert_eq!(
        kinds(&year["days_off"]),
        [
            ("2026-10-07", "vacation"),
            ("2026-10-09", "vacation"),
            ("2026-10-12", "vacation"),
            ("2026-10-13", "vacation")
        ]
    );
    // 261 weekdays, a holiday, four of vacation.
    assert_eq!(year["working_days"], 256);

    // Back a day early; and a Saturday taken by its name.
    let said = desk.says(&["day", "on", "2026-10-13"]);
    assert!(said.contains("October 13: a working day again."), "{said}");
    desk.says(&["day", "off", "2026-10-17"]);
    let off = desk.json(&["calendar", "2026", "--json"])["days_off"].clone();
    assert_eq!(
        kinds(&off)[2..],
        [("2026-10-12", "vacation"), ("2026-10-17", "day_off")],
        "without a team server nothing is left of a day taken back"
    );

    let refused = desk.refuses(&["day", "off", "2026-10-10", "--to", "2026-10-11"]);
    assert!(refused.contains("is free as it is"), "{refused}");
    let said = desk.says(&["day", "on", "2026-11-02", "--to", "2026-11-06"]);
    assert!(said.contains("From 2026-11-02 to 2026-11-06 nothing was taken off."), "{said}");
}

#[test]
#[serial]
fn a_day_given_up_at_noon_ends_there_and_can_go_on() {
    let desk = Desk::new();
    desk.workday(&today().to_string(), "00:00:00", None);

    let said = desk.says(&["day", "off", "--sick"]);
    assert!(said.contains("Today's workday ended at"), "{said}");
    let end = desk.today().unwrap().end.expect("the day is over");
    let line = desk.json(&["status", "--json"]);
    assert_eq!(line["day_off"], "sick");
    assert!(line["line"].as_str().unwrap().ends_with("sick leave"), "{line:#}");

    // Said again, about the same day: the end stays where it was.
    desk.says(&["day", "off", "--vacation"]);
    assert_eq!(desk.today().unwrap().end, Some(end));

    let said = desk.says(&["day", "on"]);
    assert!(said.contains("Today's workday is open again."), "{said}");
    assert_eq!(desk.today().unwrap().end, None);
    assert_eq!(desk.json(&["status", "--json"])["day_off"], Value::Null);
}

#[test]
#[serial]
fn a_calendar_is_read_year_by_year() {
    let desk = Desk::new();
    let holidays = desk.file(
        "holidays.ics",
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20260101\nSUMMARY:New Year\nEND:VEVENT\n\
         BEGIN:VEVENT\nDTSTART;VALUE=DATE:20270101\nSUMMARY:New Year\nEND:VEVENT\nEND:VCALENDAR\n",
    );
    let said = desk.says(&["calendar", "import", &holidays]);
    assert!(said.contains("2026 - 2027: 2 holidays on working days."), "{said}");
    desk.says(&["calendar", "set", "2026-12-24", "short", "--note", "Christmas Eve"]);
    desk.says(&["day", "off", "2026-08-03", "--vacation"]);

    let said = desk.says(&["calendar", "2026"]);
    let rows: Vec<&str> = said.lines().filter(|line| line.contains("2026-")).collect();
    assert_eq!(rows.len(), 3, "{said}");
    assert!(
        rows[0].contains("New Year") && rows[1].contains("vacation") && rows[2].contains("Christmas Eve"),
        "{said}"
    );

    // A corrected calendar of one year takes that year's place, and nobody's vacation.
    let corrected = desk.file("2026.json", r#"{"days": [{"date": "2026-05-01", "kind": "holiday", "note": "May Day"}]}"#);
    let said = desk.says(&["calendar", "import", &corrected]);
    assert!(said.contains("2026: 1 holiday on a working day."), "{said}");
    let year = desk.json(&["calendar", "2026", "--json"]);
    assert_eq!(kinds(&year["days"]), [("2026-05-01", "holiday")]);
    assert_eq!(kinds(&year["days_off"]), [("2026-08-03", "vacation")]);
    assert_eq!(kinds(&desk.json(&["calendar", "2027", "--json"])["days"]), [("2027-01-01", "holiday")]);

    desk.says(&["calendar", "unset", "2026-05-01"]);
    assert_eq!(desk.json(&["calendar", "2026", "--json"])["days"], json!([]));

    let wrong = desk.file("notes.txt", "buy milk");
    let refused = desk.refuses(&["calendar", "import", &wrong]);
    assert!(refused.contains("neither an iCalendar file nor a calendar in JSON"), "{refused}");
}

#[test]
#[serial]
fn a_team_server_hears_why_nobody_is_there_and_no_more() {
    let desk = Desk::with_a_team_server();
    let said = desk.says(&["day", "off", "2026-10-07", "--to", "2026-10-08", "--sick", "--note", "root canal"]);
    assert!(said.contains("Queued for the team server"), "{said}");
    assert_eq!(desk.queued(), ["2026-10-07", "2026-10-08"]);

    let sent = |day: &str| serde_json::to_value(build_day_upload(date(day)).unwrap().expect("something to say")).unwrap();
    let day = sent("2026-10-07");
    assert_eq!(day["kind"], "sick");
    assert_eq!(day["started_at"], day["ended_at"], "no hour of it was worked");
    let noon: DateTime<FixedOffset> = day["started_at"].as_str().unwrap().parse().unwrap();
    assert_eq!(noon.naive_local().time().num_seconds_from_midnight(), 12 * 3600);
    assert!(!day.to_string().contains("root canal"), "{day}");

    // Back at work: the server is told, and a day it was never told of is not sent.
    desk.says(&["day", "on", "2026-10-07"]);
    let day = sent("2026-10-07");
    assert_eq!(day.get("kind"), None, "{day}");
    assert_eq!(day["started_at"], day["ended_at"]);
    assert!(build_day_upload(date("2026-10-06")).unwrap().is_none());

    // Taken off again, worked all the same: the hours go with the reason.
    desk.worked("2026-10-08", 2);
    let day = sent("2026-10-08");
    assert_eq!(day["kind"], "sick");
    let at = |key: &str| day[key].as_str().unwrap().parse::<DateTime<FixedOffset>>().unwrap();
    assert_eq!((at("ended_at") - at("started_at")).num_hours(), 2);
    assert_eq!(at("started_at").naive_local().time(), NaiveTime::from_hms_opt(9, 0, 0).unwrap());
}

#[test]
#[serial]
fn a_day_said_wrong_is_refused_in_words() {
    let desk = Desk::new();
    let refused = desk.refuses(&["day", "off", "next monday"]);
    assert!(refused.contains("'next monday' is not a day; write it as 2026-11-12"), "{refused}");
    let refused = desk.refuses(&["day", "off", "2026-10-07", "--sick", "--vacation"]);
    assert!(refused.contains("cannot be used with"), "{refused}");
}
