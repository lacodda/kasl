//! The toasts about the day, the quiet hours, and what each leaves behind.
//!
//! Every toast goes to a file instead of the desktop (`KASL_TOASTS`), so the
//! tests read the very thing a person would have been shown.
//!
//! The ways these go wrong that the tests are written against:
//!
//! * a nudge said twice about the same thing, or again by a restarted watcher;
//! * a nudge to somebody who is away, or whose day is over;
//! * a report called unsent when it went out, or when nothing takes reports;
//! * the quiet hours losing a toast, or saying in the morning what is no
//!   longer true;
//! * an upgrade asking after reports from before kasl kept a record.

use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use kasl::api::Session;
use kasl::api::jira::{Jira, JiraConfig};
use kasl::api::si::SiConfig;
use kasl::db::calendar::CalendarDays;
use kasl::db::db::Db;
use kasl::db::held_toasts::{Held, HeldToasts};
use kasl::db::inbox::{Inbox, InboxUpsert};
use kasl::db::migrations::MigrationManager;
use kasl::db::pauses::Pauses;
use kasl::db::report_deliveries::{ReportDeliveries, SI};
use kasl::db::report_outbox::{Report, ReportOutbox};
use kasl::db::server_days::ServerDays;
use kasl::db::server_outbox::ServerOutbox;
use kasl::db::tasks::Tasks;
use kasl::db::workdays::Workdays;
use kasl::libs::by_hand;
use kasl::libs::calendar::Leave;
use kasl::libs::config::{Config, InboxConfig, KaslServerConfig, MonitorConfig, NotificationsConfig};
use kasl::libs::data_storage::DataStorage;
use kasl::libs::hotkey;
use kasl::libs::inbox::{ToastBudget, release_held, sync_jira, wake_snoozed};
use kasl::libs::nudges::Nudger;
use kasl::libs::task::Task;
use kasl::libs::toast_action::{ToastAction, ToastRequest};
use kasl::libs::toast_apply::{self, Applied};
use kasl::libs::week::Week;
use serde_json::{Value, json};
use serial_test::serial;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A data directory of its own, and the file its toasts go to.
struct Desk {
    _dir: TempDir,
    toasts: PathBuf,
}

impl Desk {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let toasts = dir.path().join("toasts.jsonl");
        // SAFETY: every test here is #[serial], so nothing else reads the
        // environment while it is being set.
        unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("LOCALAPPDATA", dir.path());
            std::env::set_var("KASL_TOASTS", &toasts);
        }
        Self { _dir: dir, toasts }
    }

    /// Every toast shown so far, oldest first.
    fn toasts(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(&self.toasts).unwrap_or_default();
        text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    fn titles(&self) -> Vec<String> {
        self.toasts().iter().map(|toast| toast["title"].as_str().unwrap().to_string()).collect()
    }
}

fn labels(toast: &Value) -> Vec<&str> {
    let buttons = toast["buttons"].as_array().map(Vec::as_slice).unwrap_or_default();
    buttons.iter().map(|button| button["label"].as_str().unwrap()).collect()
}

/// Every nudge off and no quiet hours, for a test to switch on what it is about.
fn silent() -> NotificationsConfig {
    NotificationsConfig {
        break_after: 0,
        away_after: 0,
        day_open: false,
        report_unsent: false,
        week: false,
        quiet_hours: Vec::new(),
    }
}

fn configure(notifications: NotificationsConfig) {
    Config {
        notifications: Some(notifications),
        ..Config::default()
    }
    .save()
    .unwrap();
}

fn workday(date: NaiveDate, start: NaiveDateTime, end: Option<NaiveDateTime>) {
    let stamp = |at: NaiveDateTime| at.format("%Y-%m-%d %H:%M:%S").to_string();
    Workdays::new().unwrap(); // makes the table
    Db::new()
        .unwrap()
        .conn
        .execute(
            "INSERT INTO workdays (date, start, end) VALUES (?1, ?2, ?3)",
            rusqlite::params![date, stamp(start), end.map(stamp)],
        )
        .unwrap();
}

fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

fn nudger() -> Nudger {
    Nudger::new(Arc::new(AtomicBool::new(false)))
}

/// SiServer configured, so a report has somewhere to go. Nothing here calls it.
fn with_siserver(notifications: NotificationsConfig) {
    Config {
        si: Some(SiConfig {
            login: "agent".to_string(),
            auth_url: "https://auth.example.com".to_string(),
            api_url: "https://reports.example.com".to_string(),
        }),
        notifications: Some(notifications),
        ..Config::default()
    }
    .save()
    .unwrap();
}

#[tokio::test]
#[serial]
async fn a_break_is_suggested_once_a_stretch_and_only_to_somebody_at_work() {
    let desk = Desk::new();
    configure(NotificationsConfig { break_after: 120, ..silent() });
    let at = NaiveDate::from_ymd_opt(2026, 10, 7).unwrap().and_hms_opt(12, 0, 0).unwrap();
    let away = Arc::new(AtomicBool::new(true));
    let mut nudger = Nudger::new(Arc::clone(&away));

    assert_eq!(nudger.look(at).await.unwrap(), None, "no workday, nothing to rest from");
    workday(at.date(), at - Duration::minutes(130), None);
    assert_eq!(nudger.look(at).await.unwrap(), None, "a pause is on: nobody is there to read it");

    away.store(false, Ordering::Relaxed);
    assert_eq!(nudger.look(at).await.unwrap(), Some("break"));
    assert_eq!(nudger.look(at + Duration::minutes(1)).await.unwrap(), None, "said already");

    let toasts = desk.toasts();
    assert_eq!(desk.titles(), ["Time for a break"]);
    assert!(toasts[0]["body"].as_str().unwrap().starts_with("2h 10m without one"), "{toasts:?}");

    // The lid closed over lunch: the watcher slept with the machine, and no
    // pause was recorded.
    let woke = at + Duration::minutes(60);
    assert_eq!(nudger.look(woke).await.unwrap(), None);
    for minute in 1..120 {
        assert_eq!(
            nudger.look(woke + Duration::minutes(minute)).await.unwrap(),
            None,
            "{minute} minutes after the lid opened"
        );
    }
    assert_eq!(nudger.look(woke + Duration::minutes(120)).await.unwrap(), Some("break"));
}

#[tokio::test]
#[serial]
async fn a_day_off_is_left_in_peace() {
    let desk = Desk::new();
    configure(NotificationsConfig { break_after: 120, ..silent() });
    let at = NaiveDate::from_ymd_opt(2026, 10, 7).unwrap().and_hms_opt(12, 0, 0).unwrap();
    workday(at.date(), at - Duration::minutes(130), None);
    let mut days_off = CalendarDays::new().unwrap();
    days_off.take_off(&[at.date()], Leave::Sick, None).unwrap();
    let mut nudger = nudger();
    assert_eq!(nudger.look(at).await.unwrap(), None);
    assert!(desk.toasts().is_empty());

    days_off.take_back(at.date(), at.date(), false).unwrap();
    assert_eq!(nudger.look(at).await.unwrap(), Some("break"));
}

/// Presses a button of a toast shown, by its label: what the toast's shortcut
/// or the desktop would post.
async fn press(toast: &Value, label: &str) -> Applied {
    let buttons = toast["buttons"].as_array().unwrap();
    let index = buttons
        .iter()
        .position(|button| button["label"] == label)
        .unwrap_or_else(|| panic!("no {label}: {toast}"));
    let pause = Pauses::new()
        .unwrap()
        .conn
        .lock()
        .query_row("SELECT id FROM pauses", [], |row| row.get(0))
        .unwrap();
    let ask = &by_hand::asks(pause).unwrap()[index];
    toast_apply::apply(&ToastRequest::new(ask.action, &ask.about)).await.unwrap()
}

#[tokio::test]
#[serial]
async fn a_long_time_away_is_asked_about_once_and_a_press_says_what_it_was() {
    let desk = Desk::new();
    Config {
        notifications: Some(NotificationsConfig { away_after: 25, ..silent() }),
        monitor: Some(MonitorConfig {
            work_reasons: vec!["meeting".to_string(), "on call".to_string()],
            ..MonitorConfig::default()
        }),
        ..Config::default()
    }
    .save()
    .unwrap();
    let at = NaiveDate::from_ymd_opt(2026, 10, 7).unwrap().and_hms_opt(14, 0, 0).unwrap();
    workday(at.date(), at - Duration::hours(5), None);
    let pauses = Pauses::new().unwrap();
    let from = at - Duration::minutes(41);
    pauses.insert_whole(from, at).unwrap();

    let away = Arc::new(AtomicBool::new(true));
    let mut nudger = Nudger::new(Arc::clone(&away));
    assert_eq!(nudger.look(at).await.unwrap(), None, "still away");
    away.store(false, Ordering::Relaxed);
    assert_eq!(nudger.look(at + Duration::minutes(1)).await.unwrap(), Some("away"));
    assert_eq!(nudger.look(at + Duration::minutes(2)).await.unwrap(), None, "asked already");

    let toasts = desk.toasts();
    assert_eq!(desk.titles(), ["Away for 41m"]);
    assert_eq!(labels(&toasts[0]), ["Meeting", "On call"]);
    assert!(toasts[0]["body"].as_str().unwrap().starts_with("13:19 - 14:00."), "{toasts:?}");

    let named = press(&toasts[0], "On call").await;
    assert_eq!(named.summary(""), "13:19 - 14:00: on call (work)");
    let today = Workdays::new().unwrap().fetch(at.date()).unwrap().unwrap();
    let of_the_day = || pauses.get_workday_pauses(&today).unwrap();
    assert_eq!(of_the_day().len(), 1);
    assert!(of_the_day()[0].work && of_the_day()[0].protected);

    // Pressed again, from the notification centre: the answer stands.
    assert_eq!(press_again(&pauses).await, named);

    // Taken back, it is the pause the watcher saw.
    let id = of_the_day()[0].id;
    pauses.delete(id).unwrap();
    assert_eq!(of_the_day().len(), 1);
    assert!(!of_the_day()[0].work);
}

/// The first button of the pause the watcher saw, pressed once more.
async fn press_again(pauses: &Pauses) -> Applied {
    let id = pauses
        .conn
        .lock()
        .query_row("SELECT id FROM pauses WHERE protected = 0", [], |row| row.get(0))
        .unwrap();
    let ask = &by_hand::asks(id).unwrap()[0];
    toast_apply::apply(&ToastRequest::new(ask.action, &ask.about)).await.unwrap()
}

#[tokio::test]
#[serial]
async fn what_is_not_worth_asking_about_is_not_asked() {
    let desk = Desk::new();
    configure(NotificationsConfig { away_after: 25, ..silent() });
    let at = NaiveDate::from_ymd_opt(2026, 10, 7).unwrap().and_hms_opt(14, 0, 0).unwrap();
    let hours = |hours| at - Duration::hours(hours);
    let minutes = |minutes| at - Duration::minutes(minutes);
    workday(at.date(), hours(5), None);
    let pauses = Pauses::new().unwrap();

    pauses.insert_whole(hours(4), hours(3)).unwrap();
    assert_eq!(nudger().look(at).await.unwrap(), None, "back for three hours");
    pauses.insert_whole(minutes(30), minutes(6)).unwrap();
    assert_eq!(nudger().look(at).await.unwrap(), None, "short");
    pauses.insert_manual(minutes(40), Duration::minutes(38), true, Some("lunch")).unwrap();
    assert_eq!(nudger().look(at).await.unwrap(), None, "said already");
    assert_eq!(desk.toasts().len(), 0);

    // Nothing it could be but a break.
    pauses.conn.lock().execute("DELETE FROM pauses", []).unwrap();
    pauses.insert_whole(minutes(40), minutes(2)).unwrap();
    Config {
        notifications: Some(NotificationsConfig { away_after: 25, ..silent() }),
        monitor: Some(MonitorConfig {
            work_reasons: Vec::new(),
            ..MonitorConfig::default()
        }),
        ..Config::default()
    }
    .save()
    .unwrap();
    assert_eq!(nudger().look(at).await.unwrap(), None);
    configure(NotificationsConfig { away_after: 25, ..silent() });
    assert_eq!(nudger().look(at).await.unwrap(), Some("away"), "and with a reason to offer it is asked");
}

#[tokio::test]
#[serial]
async fn the_hotkey_takes_a_pause_and_ends_it_and_says_so() {
    let desk = Desk::new();
    configure(NotificationsConfig {
        quiet_hours: vec!["mon-sun 00:00-24:00".to_string()],
        ..silent()
    });
    let at = NaiveDate::from_ymd_opt(2026, 10, 7).unwrap().and_hms_opt(14, 0, 0).unwrap();
    hotkey::pressed(at);
    workday(at.date(), at - Duration::hours(5), None);
    hotkey::pressed(at);
    let toasts = desk.toasts();
    assert_eq!(labels(&toasts[1]), ["Meeting"], "in the quiet hours too: somebody has just pressed");
    assert_eq!(press(&toasts[1], "Meeting").await.summary(""), "Paused since 14:00: meeting (work)");
    hotkey::pressed(at + Duration::minutes(25));
    hotkey::pressed(at + Duration::minutes(30));
    hotkey::pressed(at + Duration::minutes(30));

    assert_eq!(desk.titles(), ["Not paused", "Paused at 14:00", "Back after 25m", "Paused at 14:30", "Back"]);
    let toasts = desk.toasts();
    assert_eq!(toasts[2]["body"], "14:00 - 14:25: meeting (work)");
    assert_eq!(toasts[4]["body"], "Less than a minute: nothing is recorded.");
}

#[tokio::test]
#[serial]
async fn an_open_day_is_said_once_and_its_button_ends_it() {
    let desk = Desk::new();
    configure(NotificationsConfig { day_open: true, ..silent() });
    let at = now();
    workday(at.date(), at - Duration::hours(7), None);
    assert_eq!(nudger().look(at).await.unwrap(), None, "seven hours are not eight");

    let conn = Db::new().unwrap().conn;
    let start = (at - Duration::minutes(490)).format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute("UPDATE workdays SET start = ?1", [start]).unwrap();
    assert_eq!(nudger().look(at).await.unwrap(), Some("day-open"));
    assert_eq!(nudger().look(at).await.unwrap(), None, "a restarted watcher does not say it again");

    let toasts = desk.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert_eq!(labels(&toasts[0]), ["End the day"]);
    let body = toasts[0]["body"].as_str().unwrap();
    assert!(body.starts_with("8h 10m worked since ") && body.contains("`kasl end`"), "{body}");

    let press = ToastRequest::new(ToastAction::EndDay, &at.date().to_string());
    let Applied::DayEnded { date, .. } = toast_apply::apply(&press).await.unwrap() else {
        panic!("the button ends the day")
    };
    assert_eq!(date, at.date());
    assert!(Workdays::new().unwrap().fetch(date).unwrap().unwrap().end.is_some());
    let yesterday = ToastRequest::new(ToastAction::EndDay, &(date - Duration::days(1)).to_string());
    assert_eq!(toast_apply::apply(&yesterday).await.unwrap(), Applied::NoDay);
    assert!(toast_apply::apply(&ToastRequest::new(ToastAction::EndDay, "KA-1")).await.is_err());
}

#[tokio::test]
#[serial]
async fn an_unsent_report_is_asked_after_the_next_day_once() {
    let desk = Desk::new();
    let wanted = NotificationsConfig {
        report_unsent: true,
        ..silent()
    };
    let at = now();
    let yesterday = at.date() - Duration::days(1);
    workday(yesterday, at - Duration::hours(26), Some(at - Duration::hours(18)));
    workday(at.date(), at - Duration::minutes(5), None);

    configure(wanted.clone());
    let mut settled = nudger();
    assert_eq!(settled.look(at).await.unwrap(), None, "a report with nowhere to go is not late");

    with_siserver(wanted);
    let mut asked = nudger();
    assert_eq!(asked.look(at).await.unwrap(), Some("report"));
    assert_eq!(nudger().look(at).await.unwrap(), None, "a restarted watcher does not ask again");
    let toasts = desk.toasts();
    assert_eq!(desk.titles(), [format!("{}'s report was not sent", yesterday.format("%A"))]);
    assert!(toasts[0]["body"].as_str().unwrap().contains("`kasl report --last --send`"), "{toasts:?}");

    // Finding out who takes reports starts the plugins: asked, the question is
    // settled for the day, and the next minute does not look again.
    Db::new().unwrap().conn.execute("DELETE FROM nudges", []).unwrap();
    assert_eq!(asked.look(at + Duration::minutes(1)).await.unwrap(), None);
}

#[tokio::test]
#[serial]
async fn a_report_that_went_out_is_not_asked_after() {
    let desk = Desk::new();
    with_siserver(NotificationsConfig {
        report_unsent: true,
        ..silent()
    });
    let at = now();
    let last = at.date() - Duration::days(3);
    workday(last, at - Duration::hours(74), Some(at - Duration::hours(66)));
    workday(at.date(), at - Duration::minutes(5), None);

    ReportDeliveries::new().unwrap().record(last, "plugin:chat").unwrap();
    assert_eq!(nudger().look(at).await.unwrap(), Some("report"), "a copy in a chat is not the report");
    let body = desk.toasts()[0]["body"].as_str().unwrap().to_string();
    assert!(body.contains(&format!("`kasl report --date {last} --send`")), "{body}");

    let desk = Desk::new();
    with_siserver(NotificationsConfig {
        report_unsent: true,
        ..silent()
    });
    workday(last, at - Duration::hours(74), Some(at - Duration::hours(66)));
    workday(at.date(), at - Duration::minutes(5), None);
    ReportDeliveries::new().unwrap().record(last, SI).unwrap();
    assert_eq!(nudger().look(at).await.unwrap(), None);
    assert_eq!(desk.toasts(), Vec::<Value>::new());
}

/// A week in October 2026, Monday the 5th to Friday the 9th: 9:00 to 17:00
/// with lunch from 13:00, and no lunch on Wednesday.
fn an_october_week() {
    let conn = Db::new().unwrap().conn;
    for day in 5..=9 {
        let date = NaiveDate::from_ymd_opt(2026, 10, day).unwrap();
        let at = |hour| date.and_hms_opt(hour, 0, 0).unwrap();
        workday(date, at(9), Some(at(17)));
        if day != 7 {
            kasl::db::pauses::Pauses::new()
                .unwrap()
                .insert_manual(at(13), Duration::hours(1), false, None)
                .unwrap();
        }
    }
    // One task carried from Monday to Tuesday, where it was finished, and one
    // left open.
    let mut tasks = Tasks::new().unwrap();
    tasks.insert(&Task::new("Carried over", "", Some(50))).unwrap();
    tasks.insert(&Task::new("Carried over", "", Some(100))).unwrap();
    tasks.insert(&Task::new("Left open", "", Some(30))).unwrap();
    conn.execute("UPDATE tasks SET timestamp = '2026-10-05 16:00:00', task_id = 1 WHERE id = 1", [])
        .unwrap();
    conn.execute("UPDATE tasks SET timestamp = '2026-10-06 16:00:00', task_id = 1 WHERE id = 2", [])
        .unwrap();
    conn.execute("UPDATE tasks SET timestamp = '2026-10-06 16:30:00', task_id = 3 WHERE id = 3", [])
        .unwrap();
}

/// Four days of 4h + 3h and one of 8h.
const OCTOBER: &str = "36h worked, 2 tasks (1 done), 5 stretches over 3h without a break";

#[tokio::test]
#[serial]
async fn the_week_is_summed_up_on_friday_evening_or_on_monday() {
    let desk = Desk::new();
    configure(NotificationsConfig { week: true, ..silent() });
    an_october_week();
    let friday = NaiveDate::from_ymd_opt(2026, 10, 9).unwrap();
    let mut nudger = nudger();
    assert_eq!(nudger.look(friday.and_hms_opt(16, 58, 0).unwrap()).await.unwrap(), None);
    assert_eq!(nudger.look(friday.and_hms_opt(17, 0, 0).unwrap()).await.unwrap(), Some("week"));
    let monday = friday + Duration::days(3);
    workday(monday, monday.and_hms_opt(9, 0, 0).unwrap(), None);
    assert_eq!(nudger.look(monday.and_hms_opt(9, 1, 0).unwrap()).await.unwrap(), None, "said on Friday");
    assert_eq!(desk.titles(), ["This week"]);
    assert_eq!(desk.toasts()[0]["body"], json!(format!("{OCTOBER}. `kasl week` has the days.")));

    Db::new().unwrap().conn.execute("DELETE FROM nudges", []).unwrap();
    assert_eq!(nudger.look(monday.and_hms_opt(9, 2, 0).unwrap()).await.unwrap(), Some("week"));
    assert_eq!(desk.titles()[1], "Last week");
    assert!(desk.toasts()[1]["body"].as_str().unwrap().contains("`kasl week --last`"));
}

#[test]
#[serial]
fn a_week_counts_a_carried_task_once_and_its_stretches_by_breaks() {
    let _desk = Desk::new();
    configure(silent());
    an_october_week();
    let week = Week::read_local(NaiveDate::from_ymd_opt(2026, 10, 7).unwrap()).unwrap();
    assert_eq!(week.sentence(), OCTOBER);
    let document = serde_json::to_value(week.to_json()).unwrap();
    assert_eq!(document["week"], json!("2026-W41"));
    assert_eq!(document["worked_seconds"], json!(36 * 3600));
    assert_eq!((&document["tasks"], &document["tasks_done"]), (&json!(2), &json!(1)));
    assert_eq!(document["days"][2]["longest_stretch_seconds"], json!(8 * 3600));
    assert_eq!(document["days"][1]["tasks"], json!(2));
    assert_eq!(document["long_stretches"].as_array().unwrap().len(), 5);
}

#[tokio::test]
#[serial]
async fn nothing_is_said_in_the_quiet_hours() {
    let desk = Desk::new();
    let wanted = NotificationsConfig { day_open: true, ..silent() };
    configure(NotificationsConfig {
        quiet_hours: vec!["mon-sun".to_string()],
        ..wanted.clone()
    });
    let at = now();
    workday(at.date(), at - Duration::hours(9), None);
    assert_eq!(nudger().look(at).await.unwrap(), None);
    assert!(desk.toasts().is_empty());

    configure(wanted);
    assert_eq!(nudger().look(at).await.unwrap(), Some("day-open"), "and it was not spent meanwhile");
}

fn issue(key: &str, status: &str) -> Value {
    json!({
        "id": "1",
        "key": key,
        "fields": {
            "summary": format!("Summary for {key}"),
            "status": {"id": "10", "name": status},
            "priority": {"name": "High", "id": "2"},
            "updated": "2026-10-12T10:00:00.000+0000"
        }
    })
}

async fn jira_holds(server: &MockServer, issues: Vec<Value>) {
    server.reset().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/2/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "startAt": 0, "maxResults": 100, "total": issues.len(), "issues": issues
        })))
        .mount(server)
        .await;
}

fn with_jira(server: &MockServer, quiet_hours: &[&str]) -> InboxConfig {
    let inbox = InboxConfig::default();
    Config {
        jira: Some(JiraConfig {
            login: "agent".to_string(),
            api_url: server.uri(),
        }),
        inbox: Some(inbox.clone()),
        notifications: Some(NotificationsConfig {
            quiet_hours: quiet_hours.iter().map(ToString::to_string).collect(),
            ..silent()
        }),
        ..Config::default()
    }
    .save()
    .unwrap();
    let session = DataStorage::new().get_path(".jira_session_id").unwrap();
    Jira::write_session_id(session.to_str().unwrap(), "JSESSIONID=cafe").unwrap();
    inbox
}

#[tokio::test]
#[serial]
async fn an_issue_toast_opens_the_issue_and_carries_its_decisions() {
    let desk = Desk::new();
    let server = MockServer::start().await;
    let inbox = with_jira(&server, &[]);
    jira_holds(&server, vec![issue("KA-1", "Open")]).await;

    let outcome = sync_jira(&inbox, &mut ToastBudget::new()).await.unwrap();

    assert_eq!(outcome.notified, 1);
    let toasts = desk.toasts();
    assert_eq!(toasts[0]["title"], json!("Jira KA-1"));
    assert_eq!(toasts[0]["open"], json!(format!("{}/browse/KA-1", server.uri())));
    assert_eq!(labels(&toasts[0]), ["Take", "Snooze", "Dismiss"]);
    #[cfg(windows)]
    for button in toasts[0]["buttons"].as_array().unwrap() {
        let shortcut = button["open"].as_str().unwrap();
        assert!(shortcut.starts_with("file:///") && shortcut.ends_with(".lnk"), "{shortcut}");
    }
}

#[tokio::test]
#[serial]
async fn the_quiet_hours_keep_what_the_inbox_had_to_say_until_they_end() {
    let desk = Desk::new();
    let server = MockServer::start().await;
    let mut budget = ToastBudget::new();

    let inbox = with_jira(&server, &["mon-sun"]);
    jira_holds(&server, vec![issue("KA-1", "Open"), issue("KA-2", "Open"), issue("KA-3", "Open")]).await;
    let outcome = sync_jira(&inbox, &mut budget).await.unwrap();
    assert_eq!((outcome.new_keys.len(), outcome.notified), (3, 0));
    // KA-1 moves on, KA-2 is settled by hand, KA-3 leaves.
    Inbox::new().unwrap().set_dismissed("KA-2", true).unwrap();
    jira_holds(&server, vec![issue("KA-1", "In Review"), issue("KA-2", "Open")]).await;
    sync_jira(&inbox, &mut budget).await.unwrap();
    assert_eq!(release_held(true, &mut budget).unwrap(), 0, "still quiet");
    assert!(desk.toasts().is_empty());

    with_jira(&server, &[]);
    assert_eq!(release_held(true, &mut budget).unwrap(), 1);
    assert_eq!(desk.titles(), ["Jira KA-1"]);
    let body = desk.toasts()[0]["body"].as_str().unwrap().to_string();
    assert_eq!(body, "[High] Summary for KA-1", "nobody has heard of it yet, so it is new rather than changed");
    assert_eq!(release_held(true, &mut budget).unwrap(), 0, "and it is said once");
}

#[test]
#[serial]
fn a_snooze_that_ends_in_the_quiet_hours_is_said_after_them() {
    let desk = Desk::new();
    let quiet = |entries: &[&str]| {
        configure(NotificationsConfig {
            quiet_hours: entries.iter().map(ToString::to_string).collect(),
            ..silent()
        });
    };
    quiet(&["mon-sun"]);
    let db = Inbox::new().unwrap();
    db.upsert_batch(&[InboxUpsert {
        issue_key: "KA-1".to_string(),
        issue_id: "1".to_string(),
        summary: "Asleep".to_string(),
        status_id: None,
        status_name: String::new(),
        priority: None,
        priority_rank: 999,
        sort_value: None,
        url: "https://jira.example.com/browse/KA-1".to_string(),
        raw_updated: None,
        issue_type: None,
        project: None,
        source: "jira".to_string(),
    }])
    .unwrap();
    db.set_snoozed("KA-1", Some(now() - Duration::minutes(1))).unwrap();

    assert_eq!(wake_snoozed(true).unwrap(), 1, "it is back in the list on time");
    assert!(desk.toasts().is_empty());

    quiet(&[]);
    assert_eq!(release_held(true, &mut ToastBudget::new()).unwrap(), 1);
    assert_eq!(desk.toasts()[0]["body"], json!("Back from snooze - Asleep"));
}

#[test]
#[serial]
fn the_last_word_about_an_issue_is_kept_unless_an_earlier_one_says_more() {
    let _desk = Desk::new();
    let mut held = HeldToasts::new().unwrap();
    let mut kept_after = |words: &[Held]| {
        for word in words {
            held.hold("KA-1", word).unwrap();
        }
        held.take().unwrap()
    };
    let one = |held: Held| vec![("KA-1".to_string(), held)];
    let change = |text: &str| Held::Changed(text.to_string());

    assert_eq!(kept_after(&[change("a"), change("b")]), one(change("b")));
    assert_eq!(kept_after(&[Held::New, change("b")]), one(Held::New));
    assert_eq!(
        kept_after(&[Held::Urgent("hot".to_string()), change("b")]),
        one(Held::Urgent("hot".to_string()))
    );
    assert_eq!(kept_after(&[Held::New, Held::Urgent("hot".to_string())]), one(Held::Urgent("hot".to_string())));
    assert_eq!(kept_after(&[Held::Urgent("hot".to_string()), Held::Gone]), one(Held::Gone));
    assert_eq!(kept_after(&[Held::Gone, Held::New]), one(Held::New));
    assert_eq!(kept_after(&[]), vec![]);
}

#[tokio::test]
#[serial]
async fn an_upgrade_does_not_ask_after_reports_from_before_the_record() {
    let desk = Desk::new();
    let at = now();
    let yesterday = at.date() - Duration::days(1);
    workday(yesterday, at - Duration::hours(26), Some(at - Duration::hours(18)));
    // The database as the version before the record of reports left it. What
    // came after that version goes too: the runner starts from the newest one
    // written down, not from the first one missing.
    let mut conn = Db::new().unwrap().conn;
    conn.execute_batch("DROP TABLE report_deliveries; DROP TABLE nudges; DROP TABLE held_toasts; DELETE FROM migrations WHERE version >= 24;")
        .unwrap();
    MigrationManager::new().run_migrations(&mut conn).unwrap();

    assert_eq!(ReportDeliveries::new().unwrap().channels(yesterday).unwrap(), ["unknown"]);
    with_siserver(NotificationsConfig {
        report_unsent: true,
        ..silent()
    });
    workday(at.date(), at - Duration::minutes(5), None);
    assert_eq!(nudger().look(at).await.unwrap(), None);
    assert!(desk.toasts().is_empty());
}

/// A team server that days go to by themselves, from long ago. Nothing here calls it.
fn with_team_server(notifications: NotificationsConfig) -> String {
    let url = "https://kasl.example.com".to_string();
    Config {
        kasl_server: Some(KaslServerConfig {
            url: url.clone(),
            ca_certificate: None,
            pulse: false,
            send_days_from: NaiveDate::from_ymd_opt(2026, 1, 1),
        }),
        notifications: Some(notifications),
        ..Config::default()
    }
    .save()
    .unwrap();
    url
}

#[serial]
#[tokio::test]
async fn a_day_the_team_server_refused_is_said_once_for_each_time_it_was() {
    let desk = Desk::new();
    let url = with_team_server(NotificationsConfig {
        report_unsent: true,
        ..silent()
    });
    workday(now().date(), now() - Duration::minutes(10), None);
    let yesterday = now().date() - Duration::days(1);
    let days = ServerDays::new().unwrap();
    days.answered(&url, yesterday, "one", Some("tasks[0]: name is empty")).unwrap();

    let mut nudger = nudger();
    nudger.look(now()).await.unwrap();
    nudger.look(now()).await.unwrap();
    assert_eq!(desk.titles(), [format!("{} did not reach the team server", yesterday.format("%A, %B %-d"))]);
    assert_eq!(
        desk.toasts()[0]["body"],
        "It was refused: tasks[0]: name is empty. The day goes again once that is put right here."
    );

    // Put right the wrong way, and refused once more.
    days.answered(&url, yesterday, "two", Some("pauses[1]: ends before it starts")).unwrap();
    nudger.look(now()).await.unwrap();
    assert_eq!(desk.titles().len(), 2);

    days.answered(&url, yesterday, "three", None).unwrap();
    nudger.look(now()).await.unwrap();
    assert_eq!(desk.titles().len(), 2, "taken is not news");
}

#[serial]
#[tokio::test]
async fn days_that_do_not_get_through_are_said_after_a_day_and_an_hour_of_trying() {
    let desk = Desk::new();
    with_team_server(NotificationsConfig {
        report_unsent: true,
        ..silent()
    });
    let noon = now().date().and_hms_opt(12, 0, 0).unwrap();
    workday(noon.date(), noon - Duration::hours(3), None);
    let mut outbox = ServerOutbox::new().unwrap();
    let friday = noon.date() - Duration::days(3);
    outbox.enqueue(friday, "no connection").unwrap();
    let owed_for = |hours: i64| {
        let since = (noon - Duration::hours(hours)).format("%Y-%m-%d %H:%M:%S").to_string();
        let conn = Db::new().unwrap().conn;
        conn.execute("UPDATE server_outbox SET queued_at = ?1", [since]).unwrap();
    };

    // Since this morning: a server that is down for an hour is nobody's news.
    owed_for(2);
    let mut nudger = nudger();
    nudger.look(noon).await.unwrap();
    nudger.look(noon + Duration::hours(1)).await.unwrap();
    assert!(desk.titles().is_empty(), "{:?}", desk.titles());

    // Since Friday, and the laptop has just been opened.
    owed_for(60);
    let mut nudger = self::nudger();
    nudger.look(noon).await.unwrap();
    nudger.look(noon + Duration::minutes(59)).await.unwrap();
    assert!(desk.titles().is_empty(), "{:?}", desk.titles());
    nudger.look(noon + Duration::minutes(60)).await.unwrap();
    nudger.look(noon + Duration::minutes(61)).await.unwrap();
    assert_eq!(desk.titles(), [format!("{} has not reached the team server", friday.format("%A, %B %-d"))]);
}

#[serial]
#[tokio::test]
async fn a_report_that_waited_for_siserver_says_when_it_has_gone() {
    let desk = Desk::new();
    with_siserver(NotificationsConfig {
        report_unsent: true,
        ..silent()
    });
    let noon = now().date().and_hms_opt(12, 0, 0).unwrap();
    workday(noon.date(), noon - Duration::hours(3), None);
    let yesterday = noon.date() - Duration::days(1);
    let evening = yesterday.and_hms_opt(18, 0, 0).unwrap();
    workday(yesterday, yesterday.and_hms_opt(9, 0, 0).unwrap(), Some(evening));
    let outbox = ReportOutbox::new().unwrap();
    let report = Report::Day(yesterday);
    outbox.wait(report, "connection refused", evening).unwrap();
    let named = yesterday.format("%A, %B %-d").to_string();

    // On its way is not "not sent", and half an hour is given to the VPN.
    let mut nudger = nudger();
    nudger.look(noon).await.unwrap();
    nudger.look(noon + Duration::minutes(29)).await.unwrap();
    assert!(desk.titles().is_empty(), "{:?}", desk.titles());
    nudger.look(noon + Duration::minutes(30)).await.unwrap();
    nudger.look(noon + Duration::minutes(31)).await.unwrap();
    assert_eq!(desk.titles(), [format!("The report of {named} has not gone yet")]);
    assert_eq!(
        desk.toasts()[0]["body"],
        "SiServer cannot be reached: connection refused. It goes by itself once it can."
    );

    outbox.went(report, noon + Duration::minutes(40)).unwrap();
    ReportDeliveries::new().unwrap().record(yesterday, SI).unwrap();
    nudger.look(noon + Duration::minutes(41)).await.unwrap();
    nudger.look(noon + Duration::minutes(42)).await.unwrap();
    assert_eq!(desk.titles()[1..], [format!("The report of {named} has gone")]);
    assert_eq!(desk.toasts()[1]["body"], "SiServer took it at 12:40. Nothing is left to send by hand.");

    // Two at once, and one toast for both.
    let before = yesterday - Duration::days(1);
    let month = Report::Month(NaiveDate::from_ymd_opt(2026, 11, 1).unwrap());
    for report in [Report::Day(before), month] {
        outbox.wait(report, "connection refused", evening).unwrap();
        outbox.went(report, noon + Duration::minutes(50)).unwrap();
    }
    nudger.look(noon + Duration::minutes(51)).await.unwrap();
    nudger.look(noon + Duration::minutes(52)).await.unwrap();
    assert_eq!(desk.titles()[2..], ["2 reports have gone"]);
    let both = format!("SiServer took them at 12:50: {}; November 2026.", before.format("%A, %B %-d"));
    assert_eq!(desk.toasts()[2]["body"], both);
}

#[serial]
#[tokio::test]
async fn a_report_that_needs_somebody_says_so_at_once_and_once() {
    let desk = Desk::new();
    with_siserver(NotificationsConfig {
        report_unsent: true,
        ..silent()
    });
    workday(now().date(), now() - Duration::minutes(10), None);
    let yesterday = now().date() - Duration::days(1);
    let evening = yesterday.and_hms_opt(18, 0, 0).unwrap();
    let outbox = ReportOutbox::new().unwrap();
    outbox.hold(Report::Day(yesterday), "SiServer refused the stored password", evening).unwrap();

    let mut nudger = nudger();
    nudger.look(now()).await.unwrap();
    nudger.look(now()).await.unwrap();
    assert_eq!(desk.titles(), [format!("The report of {} waits for you", yesterday.format("%A, %B %-d"))]);
    assert_eq!(
        desk.toasts()[0]["body"],
        "SiServer refused the stored password. `kasl report --last --send` sends it."
    );
}
