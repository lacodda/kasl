//! `kasl self-update` as it runs on a machine: the real program in an
//! installation of its own, its watcher running, and a releases page on this
//! computer in place of GitHub's.

use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::{Value, json};
use serial_test::serial;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const STABLE: &str = env!("CARGO_PKG_VERSION");

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// The target in the archive's name.
fn target() -> String {
    let os = match std::env::consts::OS {
        "windows" => "pc-windows-msvc",
        "macos" => "apple-darwin",
        _ => "unknown-linux-gnu",
    };
    format!("{}-{os}", std::env::consts::ARCH)
}

/// An installation: kasl, the plugin that ships with it, and a data directory.
struct Installed {
    home: TempDir,
}

impl Installed {
    fn new() -> Self {
        let home = TempDir::new().unwrap();
        // SAFETY: tests touching the env are #[serial]
        unsafe {
            std::env::set_var("HOME", home.path());
            std::env::set_var("LOCALAPPDATA", home.path());
            std::env::remove_var("XDG_DATA_HOME");
        }
        let installed = Installed { home };
        fs::create_dir(installed.dir()).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_kasl"), installed.kasl()).unwrap();
        // So that nothing is missing beside kasl; nobody runs it here.
        fs::write(installed.dir().join(exe("kasl-plugin-gitlab")), "a plugin").unwrap();
        installed
    }

    fn dir(&self) -> PathBuf {
        self.home.path().join("bin")
    }

    fn kasl(&self) -> PathBuf {
        self.dir().join(exe("kasl"))
    }

    /// Runs the installed kasl and gives what it said and how it ended. Through
    /// a file: a watcher started on the way would hold a pipe's reader.
    fn run(&self, releases: &str, args: &[&str]) -> (String, Option<i32>) {
        let said = self.home.path().join("said.txt");
        let file = fs::File::create(&said).unwrap();
        let status = Command::new(self.kasl())
            .args(args)
            .env("HOME", self.home.path())
            .env("LOCALAPPDATA", self.home.path())
            .env("KASL_RELEASES_URL", releases)
            .env_remove("XDG_DATA_HOME")
            .stdin(Stdio::null())
            .stdout(file.try_clone().unwrap())
            .stderr(file)
            .status()
            .unwrap();
        (fs::read_to_string(said).unwrap(), status.code())
    }

    fn watcher(&self) -> Option<u32> {
        let file = kasl::libs::data_storage::DataStorage::new().get_path("kasl-watch.pid").unwrap();
        kasl::libs::daemon::is_running()
            .then(|| fs::read_to_string(file).ok())
            .flatten()?
            .trim()
            .parse()
            .ok()
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        let _ = self.run("http://127.0.0.1:9", &["watch", "--stop"]);
        thread::sleep(Duration::from_millis(500));
    }
}

/// A release archive with `program` in it as kasl.
fn archive(version: &str, program: &[u8]) -> Vec<u8> {
    let mut builder = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::none()));
    let mut header = tar::Header::new_gnu();
    header.set_size(program.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    let name = format!("kasl-v{version}-{}/{}", target(), exe("kasl"));
    builder.append_data(&mut header, name, program).unwrap();
    builder.into_inner().unwrap().finish().unwrap()
}

/// A releases page: the running version is the stable one, and the alpha
/// channel offers `early`, with `program` in its archive.
async fn releases(early: &str, program: &[u8]) -> (MockServer, String) {
    let server = MockServer::start().await;
    let base = format!("{}/releases", server.uri());
    let give = |at: String, answer: ResponseTemplate| Mock::given(method("GET")).and(path(at)).respond_with(answer).mount(&server);
    let latest = ResponseTemplate::new(302).insert_header("Location", format!("{base}/tag/v{STABLE}"));
    give("/releases/latest".to_string(), latest).await;
    let list = json!({ "format": 1, "project": "kasl", "channels": { "stable": { "version": STABLE }, "alpha": { "version": early } } });
    give(
        "/releases/latest/download/channels.json".to_string(),
        ResponseTemplate::new(200).set_body_json(list),
    )
    .await;
    let file = format!("/releases/download/v{early}/kasl-v{early}-{}.tar.gz", target());
    give(file, ResponseTemplate::new(200).set_body_bytes(archive(early, program))).await;
    (server, base)
}

fn config(home: &Path) -> Value {
    let file = kasl::libs::config::Config::path().unwrap();
    assert!(file.starts_with(home), "{} is not the test's", file.display());
    serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn an_early_build_arrives_when_asked_for_and_the_watcher_runs_on_as_it() {
    let installed = Installed::new();
    let program = fs::read(env!("CARGO_BIN_EXE_kasl")).unwrap();
    let (_server, page) = releases("99.0.0-alpha.1", &program).await;
    installed.run(&page, &["watch"]);
    let before = installed.watcher().expect("the watcher runs");

    // Nothing newer on the channel everybody is on: the day goes on being
    // recorded meanwhile.
    let (said, code) = installed.run(&page, &["self-update"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("No update required") && !said.contains("99.0.0"), "{said}");
    assert_eq!(installed.watcher(), Some(before), "the watcher was stopped for nothing: {said}");

    let (said, code) = installed.run(&page, &["self-update", "--channel", "alpha"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("follows the alpha channel") && said.contains("version 99.0.0-alpha.1"), "{said}");
    assert_eq!(config(installed.home.path())["updates"]["channel"], "alpha");

    // Long enough for a keeper that cannot start its watcher to give up.
    thread::sleep(Duration::from_secs(2));
    let after = installed.watcher().unwrap_or_else(|| panic!("no watcher after the update: {said}"));
    assert_ne!(after, before, "the watcher is still the old program");
    // Under the name it is installed by, not the one the old file was moved to.
    #[cfg(target_os = "linux")]
    assert_eq!(fs::read_link(format!("/proc/{after}/exe")).unwrap(), installed.kasl().canonicalize().unwrap());

    // The channel is kept: nobody names it again.
    let (said, _) = installed.run(&page, &["config", "get", "updates.channel"]);
    assert!(said.contains("alpha"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
#[serial]
async fn a_version_that_does_not_work_here_leaves_this_one_running() {
    let installed = Installed::new();
    let (_server, page) = releases("99.0.0-alpha.2", b"not a program").await;
    installed.run(&page, &["watch"]);
    assert!(installed.watcher().is_some(), "the watcher runs");

    let (said, code) = installed.run(&page, &["self-update", "--channel", "alpha"]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("kasl was not updated"), "{said}");
    assert!(installed.watcher().is_some(), "the day is not recorded any more: {said}");
    let (said, code) = installed.run(&page, &["--version"]);
    assert!(code == Some(0) && said.contains(STABLE), "{said}");

    // No answer at all: the watcher is not even stopped.
    let before = installed.watcher();
    let (said, code) = installed.run("http://127.0.0.1:9/releases", &["self-update"]);
    assert_eq!(code, Some(1), "{said}");
    assert_eq!(installed.watcher(), before, "{said}");
}
