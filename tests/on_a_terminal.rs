//! What kasl asks when somebody is there to answer.
//!
//! Every other test runs the binary with no terminal, where nothing is asked.
//! These run it in a pseudo-terminal - ConPTY on Windows, a pty elsewhere -
//! press the keys a person would, and read the screen a person would see.

use chrono::Local;
use kasl::db::tasks::Tasks;
use kasl::db::workdays::Workdays;
use kasl::libs::data_storage::DataStorage;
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
    let screen = terminal.shows("Which of these are done?");
    assert!(screen.contains("Draw the chart (40%)") && screen.contains("Order the parts (10%)"), "{screen}");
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
