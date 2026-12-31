//! `kasl pause` and `kasl resume`, and pauses other programs record: what the
//! commands write, what they refuse, and what a day says about it afterwards.

use chrono::{Duration, Local, NaiveDateTime, Timelike};
use kasl::db::pauses::{ByHand, Pauses};
use kasl::db::workdays::Workdays;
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

    /// A desk whose workday began at the first second of today, so no hour the
    /// tests run at is outside it.
    fn at_work() -> Self {
        let desk = Self::new();
        desk.workday(now(), None);
        desk
    }

    fn workday(&self, on: NaiveDateTime, end: Option<NaiveDateTime>) {
        let date = on.date();
        Workdays::new()
            .unwrap()
            .conn
            .execute(
                "INSERT INTO workdays (date, start, end) VALUES (?1, ?2, ?3)",
                (date.to_string(), format!("{date} 00:00:00"), end.map(|end| end.to_string())),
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

    /// The pause on, moved back in time as if it had been taken then.
    fn began(&self, minutes_ago: i64) {
        let start = now() - Duration::minutes(minutes_ago);
        Pauses::new()
            .unwrap()
            .conn
            .lock()
            .execute("UPDATE pauses SET start = ?1 WHERE end IS NULL", [start.to_string()])
            .unwrap();
    }

    fn on(&self) -> Option<ByHand> {
        Pauses::new().unwrap().by_hand().unwrap()
    }
}

fn now() -> NaiveDateTime {
    Local::now().naive_local().with_nanosecond(0).unwrap()
}

fn text(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

/// Whether the clock leaves room for `minutes` before now on the same day. The
/// tests measure from now, and a day that is two minutes old has no hour in it.
fn the_day_has(minutes: i64) -> bool {
    (now() - Duration::minutes(minutes)).date() == now().date()
}

#[test]
#[serial]
fn a_pause_is_taken_and_ended() {
    if !the_day_has(60) {
        return;
    }
    let desk = Desk::at_work();
    let said = desk.says(&["pause", "lunch"]);
    assert!(said.contains(": lunch"), "{said}");
    // No watcher runs here, so nobody but its owner can end it.
    assert!(said.contains("`kasl resume` ends it."), "{said}");
    let on = desk.on().unwrap();
    assert_eq!((on.reason.as_deref(), on.work, on.held), (Some("lunch"), false, false));

    desk.began(50);
    let said = desk.says(&["resume"]);
    assert!(said.contains("Back after 50m") && said.contains(": lunch"), "{said}");
    assert_eq!(desk.on(), None);

    let day = desk.json(&["pauses", "--json"]);
    assert_eq!(day["pauses"].as_array().unwrap().len(), 1);
    assert_eq!(day["pauses"][0]["reason"], "lunch");
    assert_eq!(day["pauses"][0]["kept"], true);
    assert_eq!(day["pauses"][0]["work"], false);
    assert!((day["total_seconds"].as_i64().unwrap() - 3000).abs() <= 2, "{day}");

    // Said again, it is no failure and changes nothing.
    let said = desk.says(&["resume"]);
    assert!(said.contains("No pause is on. The last one today") && said.contains(": lunch"), "{said}");
}

#[test]
#[serial]
fn a_pause_running_now_counts_and_is_in_the_status_line() {
    if !the_day_has(60) {
        return;
    }
    let desk = Desk::at_work();
    desk.says(&["pause", "--reason", "lunch"]);
    desk.began(12);

    let status = desk.json(&["status", "--json"]);
    assert_eq!(status["by_hand"]["reason"], "lunch");
    assert!(status["line"].as_str().unwrap().contains("paused 12m (lunch)"), "{status}");
    let day = desk.json(&["report", "--json"]);
    assert_eq!(day["away"][0]["reason"], "lunch");
    assert!((day["away"][0]["seconds"].as_i64().unwrap() - 720).abs() <= 2, "{day}");
}

#[test]
#[serial]
fn a_meeting_leaves_the_hours_alone() {
    if !the_day_has(180) {
        return;
    }
    let desk = Desk::at_work();
    let whole = desk.json(&["report", "--json"])["work_seconds"].as_i64().unwrap();

    desk.says(&["pause", "Meeting"]);
    desk.began(90);
    desk.says(&["resume"]);
    let day = desk.json(&["report", "--json"]);
    assert!((day["work_seconds"].as_i64().unwrap() - whole).abs() <= 5, "a meeting is work: {day}");
    assert_eq!(day["away"][0]["work"], true);
    assert_eq!(desk.json(&["pauses", "--json"])["total_seconds"], 0);
    let said = desk.says(&["report"]);
    assert!(said.contains("Counted as work: Meeting 01:30"), "{said}");

    // The setting decides at the moment a pause is taken, not when it is read.
    desk.says(&["config", "set", "monitor.work_reasons", "[]"]);
    assert_eq!(desk.json(&["report", "--json"])["away"][0]["work"], true);
    desk.says(&["pause", "meeting"]);
    assert!(!desk.on().unwrap().work);
}

#[test]
#[serial]
fn a_pause_said_twice_goes_on_with_the_new_reason() {
    let desk = Desk::at_work();
    desk.says(&["pause", "lunch"]);
    let first = desk.on().unwrap();

    assert!(desk.says(&["pause"]).contains("already: lunch"));
    assert_eq!(desk.on().unwrap(), first);

    assert!(desk.says(&["pause", "meeting", "--hold"]).contains(": meeting (work)"));
    let second = desk.on().unwrap();
    assert_eq!((second.id, second.start), (first.id, first.start));
    assert_eq!((second.reason.as_deref(), second.work, second.held), (Some("meeting"), true, true));

    // Back to a reason that is no work: the mark goes with the old reason.
    desk.says(&["pause", "lunch"]);
    assert!(!desk.on().unwrap().work);
}

#[test]
#[serial]
fn a_slip_of_the_finger_is_no_pause() {
    let desk = Desk::at_work();
    desk.says(&["pause"]);
    assert!(desk.says(&["resume"]).contains("nothing is recorded"));
    assert_eq!(desk.json(&["pauses", "--json", "--min-duration", "0"])["pauses"], serde_json::json!([]));
}

#[test]
#[serial]
fn there_is_nothing_to_pause_outside_a_workday() {
    let desk = Desk::new();
    assert!(desk.refuses(&["pause"]).contains("no workday is recorded today"));

    desk.workday(now(), Some(now()));
    assert!(desk.refuses(&["pause"]).contains("today's workday ended at"));
    assert_eq!(desk.on(), None);
}

#[test]
#[serial]
fn the_days_end_ends_the_pause() {
    if !the_day_has(60) {
        return;
    }
    let desk = Desk::at_work();
    desk.says(&["pause"]);
    desk.began(30);
    desk.says(&["end"]);
    assert_eq!(desk.on(), None);
    let day = desk.json(&["pauses", "--json"]);
    assert_eq!(day["pauses"][0]["seconds"].as_i64().unwrap() / 60, 30);
}

#[test]
#[serial]
fn a_pause_left_on_yesterday_does_not_reach_into_today() {
    let desk = Desk::at_work();
    let evening = (now() - Duration::days(1)).date().and_hms_opt(18, 0, 0).unwrap();
    desk.workday(evening, None);
    Pauses::new()
        .unwrap()
        .begin_by_hand(&ByHand {
            id: 0,
            start: evening,
            reason: Some("evening".to_string()),
            work: false,
            held: false,
        })
        .unwrap();

    assert_eq!(desk.json(&["status", "--json"])["by_hand"], Value::Null);
    let yesterday = evening.date().to_string();
    let day = desk.json(&["report", "--date", &yesterday, "--json"]);
    assert_eq!(day["work_seconds"], 18 * 3600, "the day ended where nobody came back from: {day}");

    let said = desk.says(&["pause", "coffee"]);
    assert!(said.contains(": coffee"), "a new pause, not the old one going on: {said}");
    let on = desk.on().unwrap();
    assert_eq!((on.reason.as_deref(), on.start.date()), (Some("coffee"), now().date()));
}

#[test]
#[serial]
fn a_program_records_a_pause_once() {
    let desk = Desk::at_work();
    let add = |minutes: &str, from: &str| {
        desk.kasl(&[
            "pauses",
            "add",
            "--date",
            "2026-03-02",
            "--start",
            "14:00",
            "--minutes",
            minutes,
            "--reason",
            "learning",
            "--work",
            "--from",
            from,
        ])
    };
    let first = add("40", "tutor");
    assert!(
        text(&first).contains("Pause recorded: 14:00 - 14:40 (40 minutes): learning (work, from tutor)"),
        "{}",
        text(&first)
    );
    let again = add("40", "tutor");
    assert!(again.status.success() && text(&again).contains("Recorded already"), "{}", text(&again));

    // Another length, or another program, is another account of the same time.
    for other in [add("45", "tutor"), add("40", "gym")] {
        assert_eq!(other.status.code(), Some(1), "{}", text(&other));
        assert!(text(&other).contains("already on record (14:00 - 14:40)"), "{}", text(&other));
    }
    let day = desk.json(&["pauses", "--date", "2026-03-02", "--json"]);
    assert_eq!(day["pauses"].as_array().unwrap().len(), 1);
    assert_eq!(day["pauses"][0]["from"], "tutor");
}

#[test]
#[serial]
fn a_kept_pause_stands_over_what_the_watcher_saw() {
    let desk = Desk::new();
    let day = NaiveDateTime::parse_from_str("2026-03-02 09:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
    let at = |hour, minute| day.date().and_hms_opt(hour, minute, 0).unwrap();
    let pauses = Pauses::new().unwrap();
    pauses.insert_whole(at(10, 0), at(11, 0)).unwrap();

    let add = ["pauses", "add", "--date", "2026-03-02", "--start", "10:10", "--minutes", "30"];
    let said = desk.refuses(&add);
    assert!(said.contains("the watcher saw (10:00 - 11:00)") && said.contains("--keep"), "{said}");

    desk.says(&[&add[..], &["--reason", "meeting"]].concat());
    let read = desk.json(&["pauses", "--date", "2026-03-02", "--min-duration", "0", "--json"]);
    let spans: Vec<(i64, bool)> = read["pauses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pause| (pause["seconds"].as_i64().unwrap() / 60, pause["work"].as_bool().unwrap()))
        .collect();
    assert_eq!(spans, [(10, false), (30, true), (20, false)]);
    assert_eq!(read["total_seconds"], 30 * 60);

    // Taken back, the hour the watcher saw is whole again.
    let id = read["pauses"][1]["id"].to_string();
    let said = desk.says(&["pauses", "remove", &id, "--yes"]);
    assert!(said.contains("Pause removed: 10:10 - 10:40: meeting (work), March 2"), "{said}");
    assert_eq!(desk.json(&["pauses", "--date", "2026-03-02", "--json"])["total_seconds"], 3600);
}

#[test]
#[serial]
fn the_table_shows_the_id_that_removes_a_pause() {
    let desk = Desk::new();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
    let at = |hour, minute, second| day.and_hms_opt(hour, minute, second).unwrap();
    let pauses = Pauses::new().unwrap();
    // Ids start far from 1, as they do in any database older than a day.
    for minute in 0..5 {
        pauses.insert_whole(at(3, minute * 2, 0), at(3, minute * 2, 30)).unwrap();
    }
    pauses.conn.lock().execute("DELETE FROM pauses", []).unwrap();
    pauses
        .conn
        .lock()
        .execute(
            "INSERT INTO pauses (id, start, end, duration) VALUES (40, '2026-03-02 10:00:00', '2026-03-02 10:30:00', 1800)",
            [],
        )
        .unwrap();
    // One break in three quiets, a stray key between them.
    pauses.insert_whole(at(12, 0, 0), at(12, 20, 0)).unwrap();
    pauses.insert_whole(at(12, 20, 5), at(12, 40, 0)).unwrap();
    pauses.insert_whole(at(12, 40, 3), at(13, 0, 0)).unwrap();

    let table = desk.says(&["pauses", "--date", "2026-03-02"]);
    let row = table.lines().find(|line| line.contains("12:00")).unwrap_or_else(|| panic!("{table}"));
    assert!(row.contains("41") && row.contains("13:00"), "{table}");
    assert!(!table.contains("REASON"), "a column nobody filled: {table}");

    let said = desk.says(&["pauses", "remove", "41", "--yes"]);
    assert!(said.contains("Pause removed: 12:00 - 13:00, March 2"), "{said}");
    assert_eq!(desk.json(&["pauses", "--date", "2026-03-02", "--json"])["pauses"].as_array().unwrap().len(), 1);

    desk.says(&["undo"]);
    assert_eq!(desk.json(&["pauses", "--date", "2026-03-02", "--json"])["total_seconds"], 1800 + 3600);

    assert!(desk.refuses(&["pauses", "remove", "7", "--yes"]).contains("no pause with id '7'"));
}

#[test]
#[serial]
fn words_for_a_pause_are_hidden_by_anon() {
    let desk = Desk::at_work();
    desk.says(&[
        "pauses",
        "add",
        "--date",
        "2026-03-02",
        "--start",
        "14:00",
        "--minutes",
        "40",
        "--reason",
        "dentist",
        "--from",
        "calendar",
    ]);
    desk.workday(NaiveDateTime::parse_from_str("2026-03-02 09:00:00", "%Y-%m-%d %H:%M:%S").unwrap(), None);
    desk.says(&["pause", "physio"]);
    for args in [
        &["pauses", "--date", "2026-03-02", "--anon"][..],
        &["pauses", "--date", "2026-03-02", "--json", "--anon"],
        &["report", "--date", "2026-03-02", "--anon"],
        &["report", "--date", "2026-03-02", "--json", "--anon"],
        &["status", "--anon"],
        &["status", "--json", "--anon"],
    ] {
        let said = desk.says(args);
        for word in ["dentist", "calendar", "physio"] {
            assert!(!said.contains(word), "kasl {args:?} says {word}: {said}");
        }
        assert!(said.contains("Reason "), "kasl {args:?} hides that there was a reason: {said}");
    }
}

#[test]
#[serial]
fn one_key_takes_a_pause_and_ends_it() {
    let desk = Desk::at_work();
    assert!(desk.says(&["pause", "--toggle", "meeting"]).contains(": meeting (work)"));
    desk.began(12);
    let back = desk.says(&["pause", "--toggle", "meeting"]);
    assert!(back.contains("Back after 12m"), "{back}");
    assert!(desk.says(&["resume"]).contains("No pause is on"));
}
