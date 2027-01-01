//! The commits of a day, out of real repositories made for the test: which of
//! them are somebody's, which day they are of, where they are shown - and
//! where they are not.

use kasl::db::db::Db;
use kasl::libs::commits::{self, Commits};
use kasl::libs::config::GitConfig;
use serial_test::serial;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

const DAY: &str = "2026-08-12";

struct Desk {
    dir: TempDir,
}

impl Desk {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("gitconfig"), "[init]\n\tdefaultBranch = main\n").unwrap();
        // SAFETY: tests touching the env are #[serial]
        unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("LOCALAPPDATA", dir.path());
            // The repositories are judged by themselves, not by this machine's git.
            std::env::set_var("GIT_CONFIG_GLOBAL", dir.path().join("gitconfig"));
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
        Desk { dir }
    }

    fn folder(&self, name: &str) -> PathBuf {
        self.dir.path().join("code").join(name)
    }

    /// A repository whose owner is Ada.
    fn repository(&self, name: &str) -> PathBuf {
        let folder = self.folder(name);
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &["init", "-q"]);
        git(&folder, &["config", "user.name", "Ada"]);
        git(&folder, &["config", "user.email", "ada@example.com"]);
        folder
    }

    /// Tells kasl where the repositories are.
    fn named(&self, repositories: &[&Path]) {
        let data = kasl::libs::data_storage::DataStorage::new().get_path("config.json").unwrap();
        let config = serde_json::json!({"git": {"repositories": repositories}});
        std::fs::write(data, config.to_string()).unwrap();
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

    fn says(&self, args: &[&str]) -> String {
        let out = self.kasl(args);
        assert!(out.status.success(), "{args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

fn git(folder: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("git is installed");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// A commit written at `at` and committed a good while after, as a rebase leaves it.
fn commit(folder: &Path, at: &str, author: &str, subject: &str) {
    let out = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(["commit", "-q", "--allow-empty", "-m", subject, "--author", author])
        .env("GIT_AUTHOR_DATE", at)
        .env("GIT_COMMITTER_DATE", "2026-08-20T12:00:00")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

const ADA: &str = "Ada <ada@example.com>";

fn of_the_day(repositories: &[&Path], authors: &[&str]) -> Commits {
    let git = GitConfig {
        repositories: repositories.iter().map(|folder| folder.to_string_lossy().into_owned()).collect(),
        authors: authors.iter().map(ToString::to_string).collect(),
    };
    let from = format!("{DAY}T03:00:00").parse().unwrap();
    let to = "2026-08-13T03:00:00".parse().unwrap();
    commits::between(&git, from, to)
}

fn subjects(commits: &Commits) -> Vec<String> {
    commits.list.iter().map(|commit| format!("{}: {}", commit.repository, commit.subject)).collect()
}

#[test]
#[serial]
fn a_day_has_the_commits_written_in_it_and_no_others() {
    let desk = Desk::new();
    let orbit = desk.repository("orbit");
    commit(&orbit, "2026-08-12T02:59:00", ADA, "The evening before");
    commit(&orbit, "2026-08-12T10:00:00", ADA, "Draw the map");
    commit(&orbit, "2026-08-12T11:00:00", "Bob <bob@example.com>", "Somebody else's");
    commit(&orbit, "2026-08-13T01:30:00", ADA, "Fix the tide tables");
    commit(&orbit, "2026-08-13T09:00:00", ADA, "The next day's");

    let found = of_the_day(&[&orbit], &[]);
    assert_eq!(subjects(&found), ["orbit: Draw the map", "orbit: Fix the tide tables"]);
    assert_eq!(found.list[0].at.to_string(), "2026-08-12 10:00:00");
    assert_eq!(found.problems, Vec::<String>::new());

    // Under other addresses, when they are named.
    let found = of_the_day(&[&orbit], &["Bob@Example.com"]);
    assert_eq!(subjects(&found), ["orbit: Somebody else's"]);
}

#[test]
#[serial]
fn work_on_any_branch_counts_once() {
    let desk = Desk::new();
    let orbit = desk.repository("orbit");
    commit(&orbit, "2026-08-10T10:00:00", ADA, "Begin");
    git(&orbit, &["checkout", "-q", "-b", "maps"]);
    commit(&orbit, "2026-08-12T10:00:00", ADA, "Draw the map");
    git(&orbit, &["checkout", "-q", "main"]);
    commit(&orbit, "2026-08-12T10:00:00", ADA, "Draw the map");
    // Checked out on no branch, as in the middle of a rebase.
    git(&orbit, &["checkout", "-q", "--detach"]);
    commit(&orbit, "2026-08-12T12:00:00", ADA, "Try another scale");
    // And the same repository under a second roof.
    let roof = desk.folder("orbit-next");
    git(&orbit, &["worktree", "add", "-q", roof.to_str().unwrap(), "maps"]);

    let found = of_the_day(&[&desk.folder("")], &[]);
    assert_eq!(found.problems, Vec::<String>::new());
    assert_eq!(subjects(&found), ["orbit: Draw the map", "orbit: Try another scale"]);
}

#[test]
#[serial]
fn what_cannot_be_read_is_said_and_the_rest_is_read() {
    let desk = Desk::new();
    let orbit = desk.repository("orbit");
    commit(&orbit, "2026-08-12T10:00:00", ADA, "Draw the map");
    let empty = desk.repository("empty");
    let nameless = desk.repository("nameless");
    commit(&nameless, "2026-08-12T10:00:00", ADA, "Whose is this");
    git(&nameless, &["config", "--unset", "user.email"]);
    let plain = desk.folder("plain");
    std::fs::create_dir_all(&plain).unwrap();

    let found = of_the_day(&[&orbit, &empty, &nameless, &plain, &desk.folder("gone")], &[]);
    assert_eq!(subjects(&found), ["orbit: Draw the map"]);
    let said = found.problems.join("\n");
    assert_eq!(found.problems.len(), 3, "{said}");
    assert!(said.contains("plain is no git repository, and holds none"), "{said}");
    assert!(said.contains("gone cannot be opened"), "{said}");
    assert!(said.contains("git has no `user.email` here"), "{said}");
}

/// Read from inside a git hook, whose environment names another repository.
#[test]
#[serial]
fn a_hooks_environment_does_not_lead_astray() {
    let desk = Desk::new();
    let orbit = desk.repository("orbit");
    commit(&orbit, "2026-08-12T10:00:00", ADA, "Draw the map");
    let other = desk.repository("other");
    desk.named(&[&orbit]);
    let out = Command::new(env!("CARGO_BIN_EXE_kasl"))
        .args(["standup", "--date", DAY])
        .env("GIT_DIR", other.join(".git"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(said.contains("- orbit: Draw the map"), "{said}");
}

#[test]
#[serial]
fn a_standup_and_a_report_show_them_and_no_document_has_them() {
    let desk = Desk::new();
    let orbit = desk.repository("orbit");
    for minute in 10..22 {
        commit(&orbit, &format!("2026-08-12T10:{minute}:00"), ADA, &format!("Step {minute} of *many*"));
    }
    commit(&orbit, "2026-08-12T12:00:00", ADA, "Draw the map");
    desk.named(&[&orbit, &desk.folder("gone")]);
    let db = Db::new().unwrap();
    let put = |sql: &str| {
        db.conn.execute(sql, []).unwrap();
    };
    put("INSERT INTO workdays (date, start, end) VALUES ('2026-08-12', '2026-08-12 09:00:00', '2026-08-12 18:00:00')");
    put(
        "INSERT INTO tasks (task_id, timestamp, name, comment, completeness, excluded_from_search) VALUES (1, '2026-08-12 15:00:00', 'Draw the map', '', 100, 0)",
    );
    drop(db);

    // The map is a task already; of the rest the last ten are named.
    let out = desk.kasl(&["standup", "--date", DAY]);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        said.contains("**Commits**\n\n- orbit: 2 earlier commits\n- orbit: Step 12 of \\*many\\*\n"),
        "{said}"
    );
    assert_eq!(said.matches("Draw the map").count(), 1, "{said}");
    assert!(!said.contains("gone"), "a warning is no part of the summary: {said}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("gone cannot be opened"));

    let week = desk.says(&["standup", "--week", "--date", DAY]);
    assert!(week.contains("**Commits**\n\n- orbit: 12"), "{week}");

    let report = desk.says(&["report", "--date", DAY, "--plain"]);
    assert!(report.contains("orbit\t10:10\tStep 10 of *many*"), "{report}");

    // A path is as private as a name.
    let masked = desk.kasl(&["standup", "--date", DAY, "--anon"]);
    let everything = format!("{}{}", String::from_utf8_lossy(&masked.stdout), String::from_utf8_lossy(&masked.stderr));
    assert!(everything.contains("- repo-"), "{everything}");
    for word in ["orbit", "Step", "gone"] {
        assert!(!everything.contains(word), "{word} is in {everything}");
    }

    // The day's document is what plugins are handed.
    let document = desk.says(&["report", "--date", DAY, "--json"]);
    assert!(!document.contains("Step 12"), "{document}");
}
