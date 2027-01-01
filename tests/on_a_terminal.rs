//! What kasl asks when somebody is there to answer.
//!
//! Every other test runs the binary with no terminal, where nothing is asked.
//! These run it in a pseudo-terminal - ConPTY on Windows, a pty elsewhere -
//! press the keys a person would, and read the screen a person would see.

use chrono::{Local, NaiveDate};
use kasl::api::kasl_server::AGENT_TOKEN_SECRET;
use kasl::db::pauses::Pauses;
use kasl::db::tasks::Tasks;
use kasl::db::workdays::Workdays;
use kasl::libs::config::Config;
use kasl::libs::data_storage::DataStorage;
use kasl::libs::day_edit::{Row, Timeline};
use kasl::libs::secret::Secret;
use kasl::libs::task::{Task, TaskFilter};
use portable_pty::{Child, CommandBuilder, PtySize, native_pty_system};
use serial_test::serial;
use std::io::{Read, Write};
use std::num::NonZero;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// How long a screen may take to say what it was waited for. Generous: it is
/// only ever spent whole by a test that fails.
const PATIENCE: Duration = Duration::from_secs(60);

const DOWN: &str = "\x1b[B";
const ENTER: &str = "\r";

/// One run of kasl with a terminal around it.
struct Terminal {
    child: Box<dyn Child + Send + Sync>,
    keys: Arc<Mutex<Box<dyn Write + Send>>>,
    screen: Arc<Mutex<vt100::Parser>>,
    // Dropping it hangs the terminal up.
    _master: Box<dyn portable_pty::MasterPty + Send>,
}

impl Terminal {
    fn run(dir: &Path, args: &[&str]) -> Terminal {
        let (rows, cols) = (NonZero::new(50).unwrap(), NonZero::new(120).unwrap());
        let size = PtySize {
            rows: rows.get(),
            cols: cols.get(),
            ..PtySize::default()
        };
        let pair = native_pty_system().openpty(size).unwrap();
        let mut command = CommandBuilder::new(env!("CARGO_BIN_EXE_kasl"));
        command.args(args);
        command.env("HOME", dir);
        command.env("LOCALAPPDATA", dir);
        command.env("TERM", "xterm-256color");
        command.env("NO_COLOR", "1");
        let child = pair.slave.spawn_command(command).unwrap();
        drop(pair.slave);

        let mut output = pair.master.try_clone_reader().unwrap();
        let keys = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let screen = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, 0)));
        let (answers, shown) = (keys.clone(), screen.clone());
        std::thread::spawn(move || {
            let mut chunk = [0; 4096];
            while let Ok(read) = output.read(&mut chunk) {
                if read == 0 {
                    break;
                }
                // ConPTY asks where the cursor is before it shows anything,
                // and waits for the answer a terminal would give.
                if chunk[..read].windows(4).any(|asked| asked == b"\x1b[6n") {
                    let _ = answers.lock().unwrap().write_all(b"\x1b[1;1R");
                }
                shown.lock().unwrap().process(&chunk[..read]);
            }
        });
        Terminal {
            child,
            keys,
            screen,
            _master: pair.master,
        }
    }

    fn screen(&self) -> String {
        self.screen.lock().unwrap().screen().contents()
    }

    /// Waits until the screen says `text`.
    fn shows(&self, text: &str) -> String {
        let since = Instant::now();
        loop {
            let screen = self.screen();
            if screen.contains(text) {
                return screen;
            }
            assert!(since.elapsed() < PATIENCE, "the screen never said '{text}':\n{screen}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn press(&self, keys: &str) {
        let mut writer = self.keys.lock().unwrap();
        writer.write_all(keys.as_bytes()).unwrap();
        writer.flush().unwrap();
    }

    /// Waits for the run to end well, and returns the last screen.
    fn ends(mut self) -> String {
        let since = Instant::now();
        while since.elapsed() < PATIENCE {
            if let Some(status) = self.child.try_wait().unwrap() {
                // What was printed last may still be on its way.
                std::thread::sleep(Duration::from_millis(200));
                assert!(status.success(), "it failed:\n{}", self.screen());
                return self.screen();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        panic!("it never ended:\n{}", self.screen());
    }
}

/// A data directory of its own, for this process and the binary it runs.
fn sandbox() -> TempDir {
    let dir = TempDir::new().unwrap();
    // SAFETY: every test here is #[serial]
    unsafe {
        std::env::set_var("HOME", dir.path());
        std::env::set_var("LOCALAPPDATA", dir.path());
    }
    // On a terminal kasl looks for a newer release once a day; these runs
    // have done so just now.
    let checked = DataStorage::new().get_path(".last_update_check").unwrap();
    std::fs::write(checked, chrono::Utc::now().to_rfc3339()).unwrap();
    dir
}

/// Today, open since midnight, with these tasks at so many percent.
fn a_day_with(tasks: &[(&str, i32)]) {
    let today = Local::now().date_naive();
    let mut workdays = Workdays::new().unwrap();
    workdays.insert_start(today).unwrap();
    workdays.update_start(today, today.and_hms_opt(0, 0, 0).unwrap()).unwrap();
    for (name, percent) in tasks {
        Tasks::new().unwrap().insert(&Task::new(name, "", Some(*percent))).unwrap();
    }
}

fn progress() -> Vec<(String, i32)> {
    let tasks = Tasks::new().unwrap().fetch(TaskFilter::All).unwrap();
    tasks.into_iter().map(|task| (task.name, task.completeness.unwrap())).collect()
}

#[test]
#[serial]
fn ending_the_day_asks_which_open_tasks_are_done() {
    let dir = sandbox();
    a_day_with(&[("Fix the login", 100), ("Draw the chart", 40), ("Order the parts", 10)]);

    let terminal = Terminal::run(dir.path(), &["end"]);
    terminal.shows("Which of these are done?");
    // The list is drawn a line at a time: whole once its last one is there.
    let screen = terminal.shows("Order the parts (10%)");
    assert!(screen.contains("Draw the chart (40%)"), "{screen}");
    assert!(!screen.contains("Fix the login"), "a finished task is not asked about:\n{screen}");
    assert!(
        Workdays::new().unwrap().fetch(Local::now().date_naive()).unwrap().unwrap().end.is_some(),
        "the day has ended before the question"
    );
    terminal.press(DOWN);
    terminal.press(" ");
    terminal.press(ENTER);
    let screen = terminal.ends();

    let done = |name: &str, percent| (name.to_string(), percent);
    assert_eq!(
        progress(),
        [done("Fix the login", 100), done("Draw the chart", 40), done("Order the parts", 100)],
        "{screen}"
    );
}

#[test]
#[serial]
fn enter_on_the_question_about_tasks_changes_none() {
    let dir = sandbox();
    a_day_with(&[("Draw the chart", 40)]);

    let terminal = Terminal::run(dir.path(), &["end"]);
    terminal.shows("Which of these are done?");
    terminal.press(ENTER);
    terminal.ends();
    assert_eq!(progress(), [("Draw the chart".to_string(), 40)]);

    // And whoever wants no questions gets none.
    let screen = Terminal::run(dir.path(), &["end", "--no-ask"]).ends();
    assert!(screen.contains("Still open") && !screen.contains("Which of these"), "{screen}");
}

#[test]
#[serial]
fn ending_the_day_asks_how_long_a_planned_task_took() {
    let dir = sandbox();
    a_day_with(&[("Fix the login", 100), ("Draw the chart", 100), ("Order the parts", 100)]);
    let mut tasks = Tasks::new().unwrap();
    for (mut task, minutes) in tasks.fetch(TaskFilter::All).unwrap().into_iter().zip([Some(120), None, Some(60)]) {
        task.estimate = minutes;
        tasks.update(&task).unwrap();
    }

    let terminal = Terminal::run(dir.path(), &["end"]);
    terminal.shows("How long did 'Fix the login' take today? 2h planned");
    // What cannot be read is asked again and not taken for something else.
    terminal.press("90");
    terminal.press(ENTER);
    terminal.shows("has no unit");
    terminal.press("90m");
    terminal.press(ENTER);
    terminal.shows("How long did 'Order the parts' take today? 1h planned");
    terminal.press(ENTER);
    let screen = terminal.ends();
    assert!(!screen.contains("'Draw the chart' take"), "nobody planned it:\n{screen}");
    let spent: Vec<Option<u32>> = tasks.fetch(TaskFilter::All).unwrap().iter().map(|task| task.spent).collect();
    assert_eq!(spent, [Some(90), None, None], "{screen}");
}

/// Wednesday, August 12, 2026, from 09:00 to 18:00, with a quiet the watcher
/// saw from 13:00 to 13:45.
fn a_day_of_august() -> NaiveDate {
    let date: NaiveDate = "2026-08-12".parse().unwrap();
    let at = |hour, minute| date.and_hms_opt(hour, minute, 0).unwrap();
    let mut workdays = Workdays::new().unwrap();
    workdays.insert_start(date).unwrap();
    workdays.update_start(date, at(9, 0)).unwrap();
    workdays.update_end(date, Some(at(18, 0))).unwrap();
    Pauses::new().unwrap().insert_whole(at(13, 0), at(13, 45)).unwrap();
    date
}

/// The day as `09:00-13:00`, `13:00-13:45 lunch`: away with its reason.
fn stretches(date: NaiveDate) -> Vec<String> {
    let day = Timeline::read(date).unwrap().unwrap();
    let told = |row: &Row| {
        let why = match row {
            Row::Work { .. } => "work".to_string(),
            Row::Away { pause, .. } => format!("away {}", pause.because()),
        };
        format!("{}-{} {why}", row.start().format("%H:%M"), row.end().format("%H:%M"))
    };
    day.rows.iter().map(told).collect()
}

#[test]
#[serial]
fn a_day_is_put_right_line_by_line() {
    let dir = sandbox();
    let date = a_day_of_august();

    let terminal = Terminal::run(dir.path(), &["day", "edit", "2026-08-12"]);
    let screen = terminal.shows("Wednesday, August 12: 8h 15m worked");
    for line in [
        "Began at 09:00",
        "09:00 - 13:00       4h  work",
        "13:00 - 13:45      45m  pause",
        "Ended at 18:00",
        "Done",
    ] {
        assert!(screen.contains(line), "no '{line}':\n{screen}");
    }

    // The quiet was lunch.
    terminal.press(&format!("{DOWN}{DOWN}{ENTER}"));
    terminal.shows("Say why");
    terminal.press(ENTER);
    terminal.shows("Why?");
    terminal.press(&format!("lunch{ENTER}"));
    terminal.shows("13:00 - 13:45: lunch.");
    terminal.shows("45m  lunch");

    // The list stays where it was: the next line down is the afternoon, and
    // an hour of it was the dentist's. A first answer past the day is refused.
    terminal.press(&format!("{DOWN}{ENTER}"));
    terminal.shows("Away when? 13:45-18:00");
    terminal.press(&format!("17:00-19:00{ENTER}"));
    terminal.shows("the day is 09:00 - 18:00");
    terminal.press(&format!("{}15:00-16:00{ENTER}", "\x08".repeat(11)));
    terminal.shows("Why?");
    terminal.press(&format!("dentist{ENTER}"));
    terminal.shows("7h 15m worked");

    terminal.press("\x1b");
    let screen = terminal.ends();
    assert!(screen.contains("7h 15m worked, "), "the day is summed up at the end:\n{screen}");
    assert_eq!(
        stretches(date),
        [
            "09:00-13:00 work",
            "13:00-13:45 away lunch",
            "13:45-15:00 work",
            "15:00-16:00 away dentist",
            "16:00-18:00 work"
        ]
    );
}

#[test]
#[serial]
fn a_day_looked_at_and_left_is_as_it_was() {
    let dir = sandbox();
    let date = a_day_of_august();
    let before = stretches(date);

    let terminal = Terminal::run(dir.path(), &["day", "edit", "2026-08-12"]);
    terminal.shows("Began at 09:00");
    // Enter on its beginning, and Enter again on the time it offers.
    terminal.press(ENTER);
    terminal.shows("When did the day begin?");
    terminal.press(ENTER);
    terminal.shows("is 09:00 - 18:00 already");
    // Enter on a stretch of work, and nothing said about it.
    terminal.press(&format!("{DOWN}{ENTER}"));
    terminal.shows("Away when?");
    terminal.press(ENTER);
    terminal.shows("Ended at 18:00");
    terminal.press("\x1b");
    let screen = terminal.ends();
    assert!(!screen.contains("productive"), "nothing changed, so there is nothing to sum up:\n{screen}");
    assert_eq!(stretches(date), before);
}

#[test]
#[serial]
fn a_day_nobody_recorded_is_asked_about() {
    let dir = sandbox();
    let date = "2026-08-12".parse().unwrap();

    let terminal = Terminal::run(dir.path(), &["day", "edit", "2026-08-12"]);
    terminal.shows("Nothing was recorded on Wednesday, August 12.");
    terminal.shows("When did you work?");
    terminal.press(ENTER);
    terminal.ends();
    assert!(Timeline::read(date).unwrap().is_none());

    let terminal = Terminal::run(dir.path(), &["day", "edit", "2026-08-12"]);
    terminal.shows("When did you work?");
    terminal.press(&format!("10:00-16:00{ENTER}"));
    terminal.shows("Wednesday, August 12: 6h worked");
    terminal.press("\x1b");
    terminal.ends();
    assert_eq!(stretches(date), ["10:00-16:00 work"]);
}

#[serial]
#[tokio::test(flavor = "multi_thread")]
async fn the_report_goes_only_on_a_yes() {
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let dir = sandbox();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_string("{}"))
        .mount(&server)
        .await;
    // A cached session, so sending needs neither a keyring nor a password.
    let config = DataStorage::new().get_path("config.json").unwrap();
    let si = serde_json::json!({"si": {"login": "employee", "auth_url": server.uri(), "api_url": server.uri()}});
    std::fs::write(&config, si.to_string()).unwrap();
    std::fs::write(config.with_file_name(".si_session_id"), "cached-session").unwrap();
    a_day_with(&[("Fix the login", 100)]);

    let terminal = Terminal::run(dir.path(), &["end"]);
    terminal.shows("Send the report to SiServer?");
    terminal.press(ENTER);
    terminal.ends();
    assert!(server.received_requests().await.unwrap().is_empty(), "Enter alone sends nothing");

    let terminal = Terminal::run(dir.path(), &["end"]);
    terminal.shows("Send the report to SiServer?");
    terminal.press("y");
    let screen = terminal.ends();
    let posted: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| request.url.path().to_string())
        .collect();
    assert!(posted.contains(&"/report-card/send-daily-report".to_string()), "{posted:?}\n{screen}");
}

/// Whether this machine has a keyring to put the token in: a runner may not.
fn keyring_available() -> bool {
    let probe = Secret::new(".keyring_probe_secret", "probe");
    let usable = probe.store("probe").is_ok();
    let _ = probe.delete();
    if !usable {
        println!("SKIP: no keyring on this machine");
    }
    usable
}

/// Days go out of this machine from here on, so it is said where it is agreed to.
#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn connecting_says_that_days_go_by_themselves_from_now_on() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let dir = sandbox();
    if !keyring_available() {
        return;
    }
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"status": "ok", "database": "ok", "version": "0.39.0"})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/agent/whoami"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "user_name": "Ada",
            "agent_name": "laptop",
            "api_version": "v1",
            "server_version": "0.39.0"
        })))
        .mount(&server)
        .await;

    let terminal = Terminal::run(dir.path(), &["server", "connect", "--url", &server.uri()]);
    terminal.shows("token");
    terminal.press("a-token-typed-by-hand");
    terminal.press(ENTER);
    let screen = terminal.ends();
    let kept = Secret::new(AGENT_TOKEN_SECRET, "").try_get_cached();
    let _ = Secret::new(AGENT_TOKEN_SECRET, "").delete();

    assert!(screen.contains("Connected as Ada (agent 'laptop')"), "{screen}");
    let flat = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("From today on, each day goes to") && flat.contains("`kasl server days disable` stops that."),
        "{screen}"
    );
    assert!(!screen.contains("typed-by-hand"), "{screen}");
    assert_eq!(kept.as_deref(), Some("a-token-typed-by-hand"));
    let connection = Config::read().unwrap().kasl_server.unwrap();
    assert_eq!(connection.send_days_from, Some(Local::now().date_naive()));
}
