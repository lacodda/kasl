//! Commands must work, or fail cleanly, with no terminal attached.
//!
//! kasl runs from scripts, cron jobs and the watch daemon, none of which can
//! answer a prompt. Every command here is spawned as a real process with stdin
//! detached, because that is the only way to reproduce the condition that made
//! `task add --name X` panic on a prompt nobody could see.

#[cfg(test)]
mod tests {
    use serial_test::serial;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use tempfile::TempDir;

    /// Builds a kasl command bound to a private data directory, with no stdin.
    fn kasl_cmd(dir: &Path) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kasl"));
        cmd.env("HOME", dir).env("LOCALAPPDATA", dir).stdin(Stdio::null());
        cmd
    }

    /// Has this process use `dir` as its data directory, for what a test
    /// writes by itself.
    fn work_in(dir: &Path) {
        // SAFETY: these tests are #[serial]
        unsafe {
            std::env::set_var("HOME", dir);
            std::env::set_var("LOCALAPPDATA", dir);
        }
    }

    /// Puts one issue in the inbox of `dir`, so commands that answer an empty
    /// inbox early reach the path under test instead.
    fn seed_one_issue(dir: &Path) {
        work_in(dir);
        kasl::db::inbox::Inbox::new()
            .unwrap()
            .upsert_batch(&[kasl::db::inbox::InboxUpsert {
                issue_key: "PROJ-1".to_string(),
                issue_id: "1".to_string(),
                summary: "Something to decide about".to_string(),
                status_id: None,
                status_name: String::new(),
                priority: Some("Medium".to_string()),
                priority_rank: 3,
                sort_value: Some(5.0),
                url: "https://jira.example.com/browse/PROJ-1".to_string(),
                raw_updated: None,
                issue_type: None,
                project: None,
                source: "jira".to_string(),
            }])
            .unwrap();
    }

    #[serial]
    #[test]
    fn task_add_with_a_name_needs_no_terminal() {
        let dir = TempDir::new().unwrap();

        // Regression: the comment and completeness prompts ran even when the
        // name was supplied, and unwrapped the "not a terminal" error, so the
        // whole command panicked instead of creating the task.
        let out = kasl_cmd(dir.path())
            .args(["task", "add", "--name", "Scripted task", "--completeness", "30"])
            .output()
            .unwrap();

        assert!(out.status.success(), "task add failed: {}", String::from_utf8_lossy(&out.stderr));

        let listed = kasl_cmd(dir.path()).args(["task", "list"]).output().unwrap();
        let listed = String::from_utf8_lossy(&listed.stdout);
        assert!(listed.contains("Scripted task"), "task missing from list:\n{listed}");
        assert!(listed.contains("30%"), "completeness not applied:\n{listed}");
    }

    #[serial]
    #[test]
    fn task_add_from_a_template_needs_no_terminal() {
        let dir = TempDir::new().unwrap();

        // Regression: `--template` reached dialoguer's prompts unconditionally
        // and died with a bare "IO error: not a terminal" - on the very path
        // `--from-template` tells scripts to use instead of itself.
        kasl_cmd(dir.path())
            .args([
                "template",
                "add",
                "--name",
                "review",
                "--task-name",
                "Code review",
                "--comment",
                "daily",
                "--completeness",
                "80",
            ])
            .output()
            .unwrap();

        let out = kasl_cmd(dir.path()).args(["task", "add", "--template", "review"]).output().unwrap();
        assert!(
            out.status.success(),
            "task add --template failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );

        let listed = kasl_cmd(dir.path()).args(["task", "list"]).output().unwrap();
        let listed = String::from_utf8_lossy(&listed.stdout);
        assert!(
            listed.contains("Code review"),
            "template task missing from list:
{listed}"
        );
        assert!(
            listed.contains("80%"),
            "template completeness not applied:
{listed}"
        );
    }

    #[serial]
    #[test]
    fn flags_win_over_the_template_they_are_passed_with() {
        let dir = TempDir::new().unwrap();

        // The docs promised `--template X --name Y` would apply Y. The flags
        // were silently dropped instead, so the task came out named after the
        // template.
        kasl_cmd(dir.path())
            .args([
                "template",
                "add",
                "--name",
                "review",
                "--task-name",
                "Code review",
                "--comment",
                "daily",
                "--completeness",
                "80",
            ])
            .output()
            .unwrap();

        let out = kasl_cmd(dir.path())
            .args(["task", "add", "--template", "review", "--name", "Review PR 318", "--completeness", "40"])
            .output()
            .unwrap();
        assert!(out.status.success(), "task add failed: {}", String::from_utf8_lossy(&out.stderr));

        let listed = kasl_cmd(dir.path()).args(["task", "list"]).output().unwrap();
        let listed = String::from_utf8_lossy(&listed.stdout);
        assert!(
            listed.contains("Review PR 318"),
            "--name did not win over the template:
{listed}"
        );
        assert!(
            !listed.contains("Code review"),
            "the template name was used despite --name:
{listed}"
        );
        assert!(
            listed.contains("40%"),
            "--completeness did not win over the template:
{listed}"
        );
        // The comment was not overridden, so it still comes from the template.
        assert!(
            listed.contains("daily"),
            "template comment was lost:
{listed}"
        );
    }

    #[serial]
    #[test]
    fn template_add_without_a_name_fails_instead_of_hanging() {
        let dir = TempDir::new().unwrap();

        // `template add` had no flags for its fields at all, so creating one
        // from a script was impossible: it prompted, unwrapped, and died with
        // "IO error: not a terminal" instead of naming the flag to pass.
        let out = kasl_cmd(dir.path()).args(["template", "add"]).output().unwrap();

        assert!(!out.status.success(), "expected a refusal without a name");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("--name"),
            "error should name the missing flag:
{stderr}"
        );
        assert!(
            !stderr.contains("not a terminal"),
            "the raw dialoguer error leaked through:
{stderr}"
        );
    }

    /// Every task, as `--json` prints them.
    fn tasks(dir: &std::path::Path) -> serde_json::Value {
        let out = kasl_cmd(dir).args(["task", "list", "--all", "--json"]).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    }

    #[serial]
    #[test]
    fn task_edit_that_says_what_changes_needs_no_terminal() {
        let dir = TempDir::new().unwrap();
        let add = ["task", "add", "--name", "Read the log", "--comment", "both files", "-c", "30", "--tags", "ops"];
        assert!(kasl_cmd(dir.path()).args(add).output().unwrap().status.success());

        let out = kasl_cmd(dir.path()).args(["task", "edit", "1", "-c", "80"]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let task = &tasks(dir.path())["tasks"][0];
        assert_eq!(
            (&task["name"], &task["comment"], &task["tags"][0]),
            (&"Read the log".into(), &"both files".into(), &"ops".into())
        );
        assert_eq!(task["completeness"], 80);

        let out = kasl_cmd(dir.path())
            .args(["task", "edit", "1", "--comment", "", "--tags", "", "--name", " Read  the logs "])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let task = &tasks(dir.path())["tasks"][0];
        assert_eq!((&task["name"], &task["comment"]), (&"Read the logs".into(), &"".into()));
        assert_eq!((&task["completeness"], task["tags"].as_array().unwrap().len()), (&80.into(), 0));

        // Nothing said is a question, and there is nobody to ask; a task that
        // is not there is a failure.
        for args in [
            &["task", "edit", "1"][..],
            &["task", "edit", "9", "-c", "10"],
            &["task", "edit", "1", "-c", "101"],
        ] {
            let out = kasl_cmd(dir.path()).args(args).output().unwrap();
            assert!(!out.status.success(), "{args:?} should be refused");
        }
    }

    #[serial]
    #[test]
    fn a_task_of_an_earlier_day_goes_on_today() {
        let dir = TempDir::new().unwrap();
        let add = ["task", "add", "--name", "Read the log", "-c", "30", "--tags", "ops"];
        assert!(kasl_cmd(dir.path()).args(add).output().unwrap().status.success());
        // Written today it is edited: a second row would count it twice.
        let out = kasl_cmd(dir.path()).args(["task", "add", "--continues", "1", "-c", "60"]).output().unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("task edit 1"));

        work_in(dir.path());
        kasl::db::db::Db::new()
            .unwrap()
            .conn
            .execute("UPDATE tasks SET timestamp = '2026-10-19 10:00:00'", [])
            .unwrap();
        // How far it is now is the one thing nobody else can say.
        let out = kasl_cmd(dir.path()).args(["task", "add", "--continues", "1"]).output().unwrap();
        assert!(String::from_utf8_lossy(&out.stderr).contains("--completeness"));
        let out = kasl_cmd(dir.path()).args(["task", "add", "--continues", "1", "-c", "60"]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

        let tasks = tasks(dir.path());
        let rows: Vec<_> = tasks["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|task| (task["chain_id"].clone(), task["completeness"].clone()))
            .collect();
        assert_eq!(rows, [(1.into(), 30.into()), (1.into(), 60.into())], "{tasks}");
        assert_eq!(tasks["tasks"][1]["tags"][0], "ops");
    }

    #[serial]
    #[test]
    fn task_add_without_a_name_fails_instead_of_hanging() {
        let dir = TempDir::new().unwrap();

        let out = kasl_cmd(dir.path()).args(["task", "add"]).output().unwrap();

        assert!(!out.status.success(), "expected a refusal without a name");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("--name"), "error should name the missing flag:\n{stderr}");
    }

    #[serial]
    #[test]
    fn destructive_commands_refuse_without_yes() {
        let dir = TempDir::new().unwrap();

        kasl_cmd(dir.path()).args(["task", "add", "--name", "Doomed"]).output().unwrap();

        // Without --yes there is a confirmation to answer, and nobody to answer it.
        let out = kasl_cmd(dir.path()).args(["task", "remove", "1"]).output().unwrap();
        assert!(!out.status.success(), "expected a refusal without --yes");

        // With --yes the removal goes through unattended.
        let out = kasl_cmd(dir.path()).args(["task", "remove", "1", "--yes"]).output().unwrap();
        assert!(out.status.success(), "task remove --yes failed: {}", String::from_utf8_lossy(&out.stderr));
    }

    #[serial]
    #[test]
    fn server_connect_refuses_before_touching_the_network() {
        let dir = TempDir::new().unwrap();

        // The token can only be typed at a prompt, so this command cannot
        // finish unattended however complete its arguments are. It has to say
        // so straight away: found in a live run, where it contacted the server
        // first, announced the version, and only then gave up - a request sent
        // on behalf of a run that was never going to succeed.
        //
        // Port 1 is reserved and never has a listener, so if the check ever
        // moves back after the network call this fails with a connection error
        // instead of the refusal.
        let out = kasl_cmd(dir.path())
            .args(["server", "connect", "--url", "http://127.0.0.1:1"])
            .output()
            .unwrap();

        assert!(!out.status.success(), "expected a refusal with no terminal");

        let combined = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(combined.contains("terminal"), "the refusal should name the cause:\n{combined}");
        assert!(
            !combined.contains("cannot reach"),
            "the server must not be contacted by a run that cannot finish:\n{combined}"
        );
    }

    #[serial]
    #[test]
    fn server_status_and_disconnect_work_unattended() {
        let dir = TempDir::new().unwrap();

        // It reads no secret from the user, so it belongs in a script: it is
        // the natural health check.
        let out = kasl_cmd(dir.path()).args(["server", "status"]).output().unwrap();
        assert!(
            out.status.success(),
            "`kasl server status` failed unattended: {}",
            String::from_utf8_lossy(&out.stderr)
        );

        // `disconnect` was dropped from this test once: HOME and LOCALAPPDATA
        // move the data directory, not the OS keyring, and disconnect removes
        // the token first - every run of the suite deleted the real agent
        // token of whoever ran it. A data directory under the temporary
        // directory now keeps its secrets under a service of its own, so the
        // token this run removes is the one it put there.
        //
        // SAFETY: these tests are #[serial]
        unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("LOCALAPPDATA", dir.path());
        }
        let token = kasl::libs::secret::Secret::new(kasl::api::kasl_server::AGENT_TOKEN_SECRET, "");
        let keyring = token.store("scratch-token").is_ok() && token.try_get_cached().as_deref() == Some("scratch-token");

        let out = kasl_cmd(dir.path()).args(["server", "disconnect"]).output().unwrap();
        assert!(
            out.status.success(),
            "`kasl server disconnect` failed unattended: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        if keyring {
            assert_eq!(token.try_get_cached(), None, "disconnect removed the token of its own data directory");
        } else {
            eprintln!("SKIPPED the token half of server_status_and_disconnect_work_unattended: no usable keyring on this machine");
        }
    }

    #[serial]
    #[test]
    fn the_queue_commands_are_quiet_when_nothing_is_owed() {
        let dir = TempDir::new().unwrap();

        // Found in a live run, not by the suite: `flush` asked for the token
        // before asking whether anything was owed, so an hourly cron on a
        // machine that never connected failed every hour over work that does
        // not exist. Nothing owed is nothing to do, connection or no
        // connection - and a scheduled job that cries wolf is one nobody reads
        // by the time it matters.
        for args in [vec!["server", "queue"], vec!["server", "flush"]] {
            let out = kasl_cmd(dir.path()).args(&args).output().unwrap();
            assert!(
                out.status.success(),
                "`kasl {}` must succeed with an empty queue: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }

    #[serial]
    #[test]
    fn read_only_commands_work_unattended() {
        let dir = TempDir::new().unwrap();

        for args in [
            vec!["pauses", "list"],
            vec!["task", "list"],
            vec!["tag", "list"],
            vec!["report"],
            vec!["sum"],
            vec!["week"],
            vec!["completions", "bash"],
        ] {
            let out = kasl_cmd(dir.path()).args(&args).output().unwrap();
            assert!(
                out.status.success(),
                "`kasl {}` failed unattended: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }

    #[serial]
    #[test]
    fn triage_refuses_without_a_terminal_and_names_what_to_use_instead() {
        let dir = TempDir::new().unwrap();

        // An empty inbox is answered before any prompt, so the refusal can
        // only be reached with something in the list to ask about.
        seed_one_issue(dir.path());

        // `triage` is a conversation; with no one to answer it must fail, not
        // hang. The message has to name the commands a script should use, or
        // the failure tells the caller nothing they can act on.
        let out = kasl_cmd(dir.path()).args(["inbox", "triage"]).output().unwrap();

        assert!(!out.status.success(), "triage with no terminal must fail rather than proceed");
        let combined = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(
            combined.contains("terminal"),
            "the refusal must say a terminal is needed:
{combined}"
        );
        assert!(
            combined.contains("snooze") || combined.contains("take"),
            "the refusal must name what a script should use instead:
{combined}"
        );
    }

    #[serial]
    #[test]
    fn triage_rejects_an_unreadable_snooze_window_before_asking_anything() {
        let dir = TempDir::new().unwrap();

        // Parsed up front on purpose: being told the duration is nonsense
        // after deciding twenty issues would be the worst possible moment.
        let out = kasl_cmd(dir.path()).args(["inbox", "triage", "--snooze-for", "soon"]).output().unwrap();

        assert!(!out.status.success(), "an unreadable window must fail");
        let combined = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(
            combined.contains("window"),
            "the error must name the problem:
{combined}"
        );
    }

    #[serial]
    #[test]
    fn snooze_rejects_an_unreadable_window() {
        let dir = TempDir::new().unwrap();

        let out = kasl_cmd(dir.path()).args(["inbox", "snooze", "PROJ-1", "soon"]).output().unwrap();
        assert!(!out.status.success());
        let combined = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(combined.contains("window"), "{combined}");
    }
}
