//! The keeper: a watcher that fails is written down in its own words and
//! started again, and `kasl doctor` reads what was written.

#[cfg(test)]
mod tests {
    use kasl::libs::data_storage::DataStorage;
    use kasl::libs::watcher_record::{RECORD_FILE, Record};
    use serial_test::serial;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::Duration;
    use tempfile::TempDir;
    use test_context::{TestContext, test_context};

    struct KeeperContext {
        dir: PathBuf,
        _temp_dir: TempDir,
    }

    impl TestContext for KeeperContext {
        fn setup() -> Self {
            let temp_dir = tempfile::tempdir().unwrap();
            // SAFETY: the tests touching the env are #[serial]
            unsafe {
                std::env::set_var("HOME", temp_dir.path());
                std::env::set_var("LOCALAPPDATA", temp_dir.path());
                std::env::remove_var("XDG_DATA_HOME");
            }
            KeeperContext {
                dir: temp_dir.path().to_path_buf(),
                _temp_dir: temp_dir,
            }
        }

        fn teardown(self) {
            let _ = kasl_cmd(&self.dir).args(["watch", "--stop"]).output();
            thread::sleep(Duration::from_millis(500));
        }
    }

    /// A kasl bound to the test's data directory, its stdio detached so a
    /// keeper that outlives the test cannot hold the harness's pipes open.
    fn kasl_cmd(dir: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kasl"));
        cmd.env("HOME", dir)
            .env("LOCALAPPDATA", dir)
            .env_remove("XDG_DATA_HOME")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd
    }

    fn wait_for(cond: impl Fn() -> bool, timeout: Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            if cond() {
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    }

    fn record() -> Record {
        assert!(DataStorage::new().get_path(RECORD_FILE).is_ok());
        Record::read()
    }

    /// Makes a handle one that a child is given along with its own stdio,
    /// without a word about it - as a pipe is by a shell, and as the pipe of an
    /// installer's caller is by the installer.
    #[cfg(windows)]
    fn pass_on(writer: &std::io::PipeWriter) {
        use std::os::windows::io::AsRawHandle;
        use winapi::um::handleapi::SetHandleInformation;
        use winapi::um::winbase::HANDLE_FLAG_INHERIT;
        // SAFETY: the handle is open for as long as the writer is.
        let done = unsafe { SetHandleInformation(writer.as_raw_handle().cast(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
        assert_ne!(done, 0);
    }

    #[cfg(unix)]
    fn pass_on(writer: &std::io::PipeWriter) {
        use std::os::fd::AsRawFd;
        // SAFETY: the descriptor is open for as long as the writer is.
        let done = unsafe { nix::libc::fcntl(writer.as_raw_fd(), nix::libc::F_SETFD, 0) };
        assert_eq!(done, 0);
    }

    /// Whoever reads the output of the command that started the watcher waits
    /// for everyone who holds it to let go: a script, a CI step, an installer's
    /// caller. The watcher runs until logout and must hold none of it.
    #[test_context(KeeperContext)]
    #[serial]
    #[test]
    fn a_watcher_holds_nothing_of_what_started_it(ctx: &mut KeeperContext) {
        use std::io::Read;
        let (mut reader, writer) = std::io::pipe().unwrap();
        pass_on(&writer);
        let status = kasl_cmd(&ctx.dir).arg("watch").status().expect("kasl watch runs");
        assert!(status.success());
        drop(writer);

        let (ended, end) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = reader.read_to_end(&mut Vec::new());
            let _ = ended.send(());
        });
        assert!(
            end.recv_timeout(Duration::from_secs(5)).is_ok(),
            "the output is still held by the watcher, and its reader waits"
        );
        assert!(kasl::libs::daemon::running_pid().is_some(), "the watcher had not ended by itself");
    }

    #[test_context(KeeperContext)]
    #[serial]
    #[test]
    fn a_watcher_that_cannot_start_is_written_down_and_tried_again(ctx: &mut KeeperContext) {
        // A config that does not parse kills the watcher before it watches,
        // on every platform and with no display: the same failure each time.
        let config = DataStorage::new().get_path("config.json").unwrap();
        std::fs::write(&config, "{ not json").unwrap();
        let pid_path = DataStorage::new().get_path("kasl-watch.pid").unwrap();

        let status = kasl_cmd(&ctx.dir).arg("watch").status().expect("kasl watch runs");
        assert!(status.success());

        // The first crash is written down at once, the second after the
        // keeper's first wait of five seconds.
        assert!(
            wait_for(|| record().crashes.len() >= 2, Duration::from_secs(40)),
            "the keeper should have written two crashes: {:?}",
            record()
        );
        let written = record();
        assert!(written.started_at.is_some());
        let crash = &written.crashes[0];
        assert!(
            crash.reason.contains("cannot read the config"),
            "the crash keeps the watcher's last words: {crash:?}"
        );
        assert!(!crash.gave_up, "two crashes are not enough to give up");
        // The keeper is still there between the tries, holding the PID file.
        assert!(pid_path.exists(), "the keeper outlives the watcher it keeps");

        let output = kasl_cmd(&ctx.dir).args(["watch", "--stop"]).output().expect("kasl watch --stop runs");
        assert!(output.status.success());
        assert!(wait_for(|| !pid_path.exists(), Duration::from_secs(10)), "the PID file goes with the keeper");
        assert!(record().stopped_by_hand_at.is_some(), "a stop by hand is written down");
    }

    #[test_context(KeeperContext)]
    #[serial]
    #[test]
    fn the_doctor_fails_when_no_watcher_runs_and_names_the_fix(ctx: &mut KeeperContext) {
        let output = kasl_cmd(&ctx.dir)
            .args(["doctor", "--json"])
            .stdout(Stdio::piped())
            .output()
            .expect("kasl doctor runs");
        assert_eq!(output.status.code(), Some(1), "a watcher that never ran is a problem");

        let document: serde_json::Value = serde_json::from_slice(&output.stdout).expect("the document parses");
        assert_eq!(document["version"], env!("CARGO_PKG_VERSION"));
        let checks = document["checks"].as_array().expect("checks");
        let running = checks
            .iter()
            .find(|check| check["section"] == "watcher" && check["check"] == "running")
            .expect("the watcher's running check");
        assert_eq!(running["state"], "problem");
        assert_eq!(running["fix"], "kasl watch");
        for section in ["watcher", "database", "config"] {
            assert!(checks.iter().any(|check| check["section"] == section), "no {section} check in {checks:?}");
        }
        assert!(document["problems"].as_u64().unwrap() >= 1);
    }

    #[test_context(KeeperContext)]
    #[serial]
    #[test]
    fn the_doctor_tells_a_stop_by_hand_from_a_crash(ctx: &mut KeeperContext) {
        // A watcher ran here once; a person then stops it - with nothing
        // running, which is still a person saying they want no watcher.
        let path = DataStorage::new().get_path(RECORD_FILE).unwrap();
        std::fs::write(&path, r#"{"started_at":"2026-01-05T09:00:00","stopped_by_hand_at":null,"crashes":[]}"#).unwrap();
        let output = kasl_cmd(&ctx.dir).args(["watch", "--stop"]).output().expect("kasl watch --stop runs");
        assert!(output.status.success());

        let output = kasl_cmd(&ctx.dir)
            .args(["doctor", "--json"])
            .stdout(Stdio::piped())
            .output()
            .expect("kasl doctor runs");
        let document: serde_json::Value = serde_json::from_slice(&output.stdout).expect("the document parses");
        let running = document["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|check| check["check"] == "running")
            .cloned()
            .unwrap();
        assert_eq!(running["state"], "warning", "{running}");
        assert!(running["message"].as_str().unwrap().starts_with("Stopped by hand"), "{running}");
    }
}
