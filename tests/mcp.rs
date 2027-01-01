//! The MCP server as a client meets it: a real process, real JSON-RPC lines,
//! against a seeded sandbox.
//!
//! The unit tests beside the code check the shapes; these check the wire and
//! the promise. A server that builds a correct tool list and then writes
//! something else to stdout - a migration notice, a stray print, an answer to
//! a notification - is broken in exactly the way a client cannot recover
//! from, and only a process test sees it. The promise is that every tool
//! answers with the document its `--json` command prints, so the documents
//! are compared whole, field for field, with what the command prints.

use chrono::{Duration, Local, NaiveDate};
use kasl::db::inbox::{Inbox, InboxUpsert};
use serde_json::{Value, json};
use serial_test::serial;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use tempfile::TempDir;

fn sandbox() -> TempDir {
    let dir = TempDir::new().unwrap();
    // SAFETY: tests touching the env are #[serial]
    unsafe {
        std::env::set_var("HOME", dir.path());
        std::env::set_var("LOCALAPPDATA", dir.path());
    }
    dir
}

/// The binary in the sandbox, with no debug setting inherited from whoever runs the tests.
fn kasl(dir: &Path) -> Command {
    kasl_at(Path::new(env!("CARGO_BIN_EXE_kasl")), dir)
}

/// A copy of it in another place.
fn kasl_at(program: &Path, dir: &Path) -> Command {
    let mut command = Command::new(program);
    command.env("HOME", dir).env("LOCALAPPDATA", dir);
    for name in ["KASL_DEBUG", "RUST_LOG", "NO_COLOR", "CLICOLOR", "CLICOLOR_FORCE"] {
        command.env_remove(name);
    }
    command
}

fn run(dir: &Path, args: &[&str]) -> Output {
    kasl(dir).args(args).stdin(Stdio::null()).output().expect("kasl runs")
}

/// What a `--json` command prints, as a value.
fn document(dir: &Path, args: &[&str]) -> Value {
    let out = run(dir, args);
    assert!(out.status.success(), "kasl {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("kasl {args:?}: not one JSON document ({e})"))
}

/// A running server, with the pipes a client talks through.
struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Server {
    fn start(dir: &Path) -> Server {
        Server::start_as(kasl(dir))
    }

    fn start_as(program: Command) -> Server {
        Server::start_with(program, &["mcp"])
    }

    fn start_with(mut program: Command, args: &[&str]) -> Server {
        let mut child = program
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Not piped: nobody reads it here, and a full pipe would stall the server.
            .stderr(Stdio::null())
            .spawn()
            .expect("kasl mcp starts");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Server { child, stdin, stdout }
    }

    fn send_line(&mut self, line: &str) {
        writeln!(self.stdin, "{line}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Sends a request and reads the one line that answers it.
    fn request(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send_line(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string());
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let response: Value = serde_json::from_str(line.trim()).unwrap_or_else(|e| panic!("not JSON on stdout: {line:?} ({e})"));
        assert_eq!(response["jsonrpc"], "2.0", "{response}");
        assert_eq!(response["id"], id, "an answer must carry the id it answers: {response}");
        response
    }

    /// Calls a tool that must succeed, and returns its document.
    ///
    /// The text block must be the same document as the structured one: a
    /// client that reads only text gets what a client reading the structure gets.
    fn call(&mut self, id: i64, name: &str, arguments: Value) -> Value {
        let response = self.request(id, "tools/call", json!({ "name": name, "arguments": arguments }));
        let result = &response["result"];
        assert!(result["isError"] != json!(true), "{name} failed: {result}");
        let structured = result["structuredContent"].clone();
        assert!(structured.is_object(), "{name}: the document is an object: {result}");
        let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text, structured, "{name}: the text and the structure disagree");
        structured
    }

    /// Calls a tool that must fail, and returns what it told the model.
    fn call_error(&mut self, id: i64, name: &str, arguments: Value) -> String {
        let response = self.request(id, "tools/call", json!({ "name": name, "arguments": arguments }));
        assert!(response["error"].is_null(), "a failing tool answers the model, not the client: {response}");
        assert_eq!(response["result"]["isError"], true, "{name} should have failed: {response}");
        response["result"]["content"][0]["text"].as_str().unwrap().to_string()
    }

    /// Closes stdin and waits: the server must end when the client goes away,
    /// having written nothing after its last answer.
    fn finish(mut self) {
        drop(self.stdin);
        let mut rest = String::new();
        self.stdout.read_to_string(&mut rest).unwrap();
        assert!(rest.is_empty(), "stdout carried more than answers: {rest:?}");
        let status = self.child.wait().unwrap();
        assert!(status.success(), "the server exited with {status}");
    }
}

fn upsert(key: &str, priority: &str, rank: i32, score: f64) -> InboxUpsert {
    InboxUpsert {
        issue_key: key.to_string(),
        issue_id: "1".to_string(),
        summary: format!("Summary for {key}"),
        status_id: Some("10".to_string()),
        status_name: "Open".to_string(),
        priority: Some(priority.to_string()),
        priority_rank: rank,
        sort_value: Some(score),
        url: format!("https://jira.example.com/browse/{key}"),
        raw_updated: None,
        issue_type: Some("Bug".to_string()),
        project: Some("KA".to_string()),
        source: "jira".to_string(),
    }
}

fn yesterday() -> NaiveDate {
    Local::now().date_naive() - Duration::days(1)
}

/// Yesterday, closed: 09:00 to 17:00 with a half-hour lunch and, just after
/// it, a second pause that leaves a five-minute stretch between the two - a
/// short interval the report drops. Two tasks written that day, a tag, and an
/// inbox with a pinned, a sleeping and a gone issue.
fn seed(dir: &Path) {
    for args in [
        &["task", "add", "--name", "Wire the MCP server", "--tags", "cli,mcp"][..],
        &["task", "add", "--name", "Second task", "--completeness", "40"][..],
    ] {
        let out = run(dir, args);
        assert!(out.status.success(), "seeding {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    let day = yesterday().format("%Y-%m-%d").to_string();
    let db = kasl::db::db::Db::new().unwrap();
    db.conn
        .execute(
            "INSERT INTO workdays (date, start, end) VALUES (?1, ?2, ?3)",
            rusqlite::params![day, format!("{day} 09:00:00"), format!("{day} 17:00:00")],
        )
        .unwrap();
    for (start, end, seconds) in [("12:00:00", "12:30:00", 1800), ("12:35:00", "13:00:00", 1500)] {
        db.conn
            .execute(
                "INSERT INTO pauses (start, end, duration, protected) VALUES (?1, ?2, ?3, 1)",
                rusqlite::params![format!("{day} {start}"), format!("{day} {end}"), seconds],
            )
            .unwrap();
    }
    db.conn
        .execute("UPDATE tasks SET timestamp = ?1", rusqlite::params![format!("{day} 10:00:00")])
        .unwrap();

    Inbox::new()
        .unwrap()
        .upsert_batch(&[
            upsert("KA-1", "High", 2, 8.0),
            upsert("KA-2", "Medium", 3, 3.0),
            upsert("KA-3", "Low", 4, 9.0),
            upsert("KA-4", "Highest", 1, 1.0),
        ])
        .unwrap();
    let now = Local::now().naive_local();
    db.conn.execute("UPDATE inbox SET pinned = 1 WHERE issue_key = 'KA-1'", []).unwrap();
    db.conn
        .execute(
            "UPDATE inbox SET snoozed_until = ?1 WHERE issue_key = 'KA-2'",
            rusqlite::params![now + Duration::days(2)],
        )
        .unwrap();
    db.conn
        .execute("UPDATE inbox SET gone_at = ?1 WHERE issue_key = 'KA-3'", rusqlite::params![now])
        .unwrap();
}

#[test]
#[serial]
fn a_session_lists_the_tools_and_stdout_carries_nothing_but_answers() {
    let dir = sandbox();
    let mut server = Server::start(dir.path());

    let init = server.request(
        1,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } }),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "kasl");
    assert!(init["result"]["capabilities"]["tools"].is_object());

    // Neither a notification nor an empty line gets an answer: the next line
    // on stdout must be the answer to what follows them.
    server.send_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    server.send_line("");
    server.send_line("this is not JSON");
    let mut line = String::new();
    server.stdout.read_line(&mut line).unwrap();
    let refused: Value = serde_json::from_str(&line).unwrap();
    assert_eq!((&refused["error"]["code"], refused.get("id")), (&json!(-32700), None), "{refused}");
    assert_eq!(server.request(2, "ping", json!({}))["result"], json!({}));

    let tools = server.request(3, "tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "day",
            "morning",
            "pauses",
            "week",
            "month",
            "tasks",
            "inbox",
            "issue",
            "server_status",
            "server_queue",
            "doctor",
            "add_task",
            "update_task",
            "start_pause",
            "end_pause",
            "add_pause",
            "note_day",
            "take_issue",
            "end_day"
        ]
    );

    // A first database is made on the first read; the migrations' notices
    // must not reach stdout, where they would be read as protocol.
    let day = server.call(4, "day", json!({}));
    assert_eq!(day["date"], Local::now().date_naive().format("%Y-%m-%d").to_string());
    assert!(day["workday"].is_null());

    let unknown = server.request(5, "resources/list", json!({}));
    assert_eq!(unknown["error"]["code"], -32601);

    server.finish();
}

#[test]
#[serial]
fn every_tool_answers_with_the_document_its_command_prints() {
    let dir = sandbox();
    seed(dir.path());
    let day = yesterday().format("%Y-%m-%d").to_string();
    let mut server = Server::start(dir.path());

    let pairs: Vec<(&str, Value, Vec<&str>)> = vec![
        ("day", json!({ "date": day }), vec!["report", "--last", "--json"]),
        ("pauses", json!({ "date": day }), vec!["pauses", "list", "--date", &day, "--json"]),
        (
            "pauses",
            json!({ "date": day, "min_minutes": 26 }),
            vec!["pauses", "list", "--date", &day, "--min-duration", "26", "--json"],
        ),
        ("week", json!({ "date": day }), vec!["week", "--date", &day, "--json"]),
        ("month", json!({}), vec!["sum", "--json"]),
        ("tasks", json!({ "date": day }), vec!["task", "list", "--all", "--json"]),
        ("tasks", json!({ "all": true }), vec!["task", "list", "--all", "--json"]),
        ("tasks", json!({ "tag": "mcp" }), vec!["task", "list", "--tag", "mcp", "--json"]),
        ("tasks", json!({ "ids": [2] }), vec!["task", "show", "2", "--json"]),
        ("inbox", json!({}), vec!["inbox", "list", "--json"]),
        (
            "inbox",
            json!({ "all": true, "snoozed": true }),
            vec!["inbox", "list", "--all", "--snoozed", "--json"],
        ),
        (
            "inbox",
            json!({ "priority": "High+", "sort": "priority", "limit": 1 }),
            vec!["inbox", "list", "--priority", "High+", "--sort", "priority", "-n", "1", "--json"],
        ),
        (
            "inbox",
            json!({ "status": "Open", "project": ["KA"] }),
            vec!["inbox", "list", "--status", "Open", "--project", "KA", "--json"],
        ),
        ("issue", json!({ "key": "KA-1", "why": true }), vec!["inbox", "show", "KA-1", "--why", "--json"]),
        ("server_status", json!({}), vec!["server", "status", "--json"]),
        ("server_queue", json!({}), vec!["server", "queue", "--json"]),
    ];
    for (id, (tool, arguments, command)) in pairs.into_iter().enumerate() {
        let served = server.call(id as i64 + 1, tool, arguments.clone());
        let printed = document(dir.path(), &command);
        assert_eq!(served, printed, "{tool} {arguments} differs from kasl {command:?}");
    }
    server.finish();
}

#[test]
#[serial]
fn a_day_reads_the_same_in_the_report_the_week_and_the_month() {
    // The week and the month count a day as the report does: sliced at its
    // pauses, the five-minute stretch between them dropped. Counted as gross
    // time minus pauses, the month read 300 seconds more than the report.
    let dir = sandbox();
    seed(dir.path());
    let day = yesterday().format("%Y-%m-%d").to_string();
    let mut server = Server::start(dir.path());

    let report = server.call(1, "day", json!({ "date": day }));
    assert_eq!(report["dropped"]["count"], 1, "{report}");
    // 8 h, less the two pauses (55 min) and the 5-minute stretch between them.
    assert_eq!(report["work_seconds"], 8 * 3600 - 55 * 60 - 5 * 60, "{report}");

    let week = server.call(2, "week", json!({ "date": day }));
    let month = server.call(3, "month", json!({ "month": &day[..7] }));
    for summary in [&week, &month] {
        let days = summary["days"].as_array().unwrap();
        let that_day = days.iter().find(|d| d["date"] == day).unwrap_or_else(|| panic!("{day} missing from {summary}"));
        assert_eq!(that_day["work_seconds"], report["work_seconds"], "{summary}");
        assert_eq!(that_day["productivity"], report["productivity"], "{summary}");
        let total: i64 = days.iter().map(|d| d["work_seconds"].as_i64().unwrap()).sum();
        assert_eq!(summary["total_seconds"], total, "{summary}");
    }

    // The week runs Monday to Sunday around the day asked about.
    let from = NaiveDate::parse_from_str(week["from"].as_str().unwrap(), "%Y-%m-%d").unwrap();
    let to = NaiveDate::parse_from_str(week["to"].as_str().unwrap(), "%Y-%m-%d").unwrap();
    assert_eq!(from.format("%A").to_string(), "Monday");
    assert_eq!(to - from, Duration::days(6));
    assert!(from <= yesterday() && yesterday() <= to);

    // A period asked for by name is that period, not the current one.
    let long_ago = server.call(4, "month", json!({ "month": "2001-02" }));
    assert_eq!(long_ago["month"], "2001-02");
    assert_eq!(long_ago["days"], json!([]));
    let long_ago = server.call(5, "week", json!({ "date": "2001-02-14" }));
    assert_eq!(
        (&long_ago["week"], &long_ago["from"], &long_ago["to"]),
        (&json!("2001-W07"), &json!("2001-02-12"), &json!("2001-02-18"))
    );
    server.finish();
}

#[test]
#[serial]
fn an_unclosed_day_ends_at_the_last_activity_any_pause_saw() {
    // Yesterday was never closed: the watcher saw a lunch, then work until
    // half past six between two short breaks. The day ends where the last
    // pause of any length ended - 18:32 - not where the last long one did:
    // ended at the lunch, the report used to lose the whole afternoon, and
    // the month that counted it had a different day from the report.
    let dir = sandbox();
    let day = yesterday().format("%Y-%m-%d").to_string();
    let db = kasl::db::db::Db::new().unwrap();
    db.conn
        .execute(
            "INSERT INTO workdays (date, start) VALUES (?1, ?2)",
            rusqlite::params![day, format!("{day} 09:00:00")],
        )
        .unwrap();
    for (start, end, seconds) in [("12:00:00", "13:00:00", 3600), ("18:00:00", "18:05:00", 300), ("18:30:00", "18:32:00", 120)] {
        db.conn
            .execute(
                "INSERT INTO pauses (start, end, duration) VALUES (?1, ?2, ?3)",
                rusqlite::params![format!("{day} {start}"), format!("{day} {end}"), seconds],
            )
            .unwrap();
    }

    let report = document(dir.path(), &["report", "--last", "--json"]);
    let intervals = report["intervals"].as_array().unwrap();
    assert_eq!(intervals.last().unwrap()["end"], format!("{day}T18:32:00"), "{report}");
    // 09:00-12:00 and 13:00-18:32; the short breaks lower productivity, not the time.
    assert_eq!(report["work_seconds"], 3 * 3600 + 5 * 3600 + 32 * 60, "{report}");
    // (30720 - 420) / 30720, measured to the same end.
    assert_eq!(report["productivity"], 98.6, "{report}");

    let mut server = Server::start(dir.path());
    let week = server.call(1, "week", json!({ "date": day }));
    let month = server.call(2, "month", json!({ "month": &day[..7] }));
    for summary in [&week, &month] {
        let that_day = summary["days"].as_array().unwrap().iter().find(|d| d["date"] == day).unwrap();
        assert_eq!(that_day["work_seconds"], report["work_seconds"], "{summary}");
    }
    server.finish();
}

/// A workday that began `hours` ago and is going on, or nothing when the
/// clock has not run that long since midnight.
fn a_day_going_on(hours: i64) -> Option<()> {
    let now = Local::now().naive_local();
    let start = now - Duration::hours(hours);
    (start.date() == now.date()).then(|| {
        kasl::db::db::Db::new()
            .unwrap()
            .conn
            .execute(
                "INSERT INTO workdays (date, start) VALUES (?1, ?2)",
                rusqlite::params![now.date(), start.format("%Y-%m-%d %H:%M:%S").to_string()],
            )
            .unwrap();
    })
}

/// What a tool that writes did, and the document it answered with without it.
fn done(mut answer: Value) -> (String, Value) {
    let done = answer.as_object_mut().unwrap().remove("done").expect("a tool that writes says what it did");
    (done.as_str().unwrap().to_string(), answer)
}

#[test]
#[serial]
fn a_task_is_added_changed_and_carried_on_and_answered_as_it_then_stands() {
    let dir = sandbox();
    seed(dir.path());
    let mut server = Server::start(dir.path());

    let (said, added) = done(server.call(1, "add_task", json!({ "name": "  Read   the log ", "completeness": 30, "tags": ["ops"] })));
    assert!(said.contains("Read the log"), "{said}");
    let id = added["tasks"][0]["id"].as_i64().unwrap();
    assert_eq!(added, document(dir.path(), &["task", "show", &id.to_string(), "--json"]));
    assert_eq!((&added["tasks"][0]["completeness"], &added["tasks"][0]["tags"]), (&json!(30), &json!(["ops"])));

    // Made again, as an assistant that lost the answer does.
    let again = server.call_error(2, "add_task", json!({ "name": "read the log", "completeness": 30 }));
    assert!(again.contains(&format!("id {id}")) && again.contains("update_task"), "{again}");

    // Only what is given changes; what is given empty goes.
    let (_, changed) = done(server.call(3, "update_task", json!({ "id": id, "completeness": 80, "comment": "two files left" })));
    let task = &changed["tasks"][0];
    assert_eq!(
        (&task["name"], &task["comment"], &task["completeness"], &task["tags"]),
        (&json!("Read the log"), &json!("two files left"), &json!(80), &json!(["ops"]))
    );
    let (_, changed) = done(server.call(4, "update_task", json!({ "id": id, "comment": "", "tags": [] })));
    let task = &changed["tasks"][0];
    assert_eq!((&task["comment"], &task["completeness"], &task["tags"]), (&json!(""), &json!(80), &json!([])));
    // The plan and the time are minutes to an assistant and seconds in the document.
    let (_, timed) = done(server.call(9, "update_task", json!({ "id": id, "estimate_minutes": 120, "spent_minutes": 45 })));
    let task = &timed["tasks"][0];
    assert_eq!(
        (&task["estimate_seconds"], &task["spent_seconds"], &task["completeness"]),
        (&json!(7200), &json!(2700), &json!(80))
    );
    let (_, untimed) = done(server.call(10, "update_task", json!({ "id": id, "estimate_minutes": 0 })));
    let task = &untimed["tasks"][0];
    assert_eq!((&task["estimate_seconds"], &task["spent_seconds"]), (&json!(null), &json!(2700)));
    let missing = server.call_error(5, "update_task", json!({ "id": 999, "completeness": 1 }));
    assert!(missing.contains("999"), "{missing}");

    // Yesterday's second task was at 40: it goes on today, in its chain, and
    // yesterday keeps what it had.
    let (_, carried) = done(server.call(6, "add_task", json!({ "continues": 2, "completeness": 70 })));
    let task = &carried["tasks"][0];
    assert_eq!(
        (&task["name"], &task["chain_id"], &task["completeness"]),
        (&json!("Second task"), &json!(2), &json!(70))
    );
    assert_eq!(server.call(7, "tasks", json!({ "ids": [2] }))["tasks"][0]["completeness"], 40);
    let todays = server.call_error(8, "add_task", json!({ "continues": id, "completeness": 90, "name": "Another name" }));
    assert!(todays.contains("today's already"), "{todays}");

    server.finish();
}

#[test]
#[serial]
fn a_write_that_was_not_said_whole_is_refused_and_says_what_it_needs() {
    let dir = sandbox();
    seed(dir.path());
    let mut server = Server::start(dir.path());
    let before = server.call(1, "tasks", json!({ "all": true }));
    for (id, (tool, arguments, says)) in [
        ("add_task", json!({ "name": "Read the log" }), "needs `completeness`"),
        ("add_task", json!({ "completeness": 0 }), "needs a `name`"),
        ("add_task", json!({ "name": "Read the log", "completeness": 101 }), "100"),
        ("update_task", json!({ "id": 1 }), "say what changes"),
        ("update_task", json!({ "id": 1, "spent_minutes": 1441 }), "1440"),
        ("update_task", json!({ "id": 1, "name": " " }), "needs a name"),
        ("add_pause", json!({ "minutes": 0 }), "1"),
        ("add_pause", json!({ "minutes": 20, "date": "2026-10-19" }), "`start` is needed"),
        ("note_day", json!({}), "needs `text`"),
        ("end_day", json!({ "date": "yesterday" }), "YYYY-MM-DD"),
        ("end_day", json!({ "date": "2999-01-01" }), "has not begun"),
    ]
    .into_iter()
    .enumerate()
    {
        let err = server.call_error(id as i64 + 2, tool, arguments);
        assert!(err.contains(says), "{tool}: {err}");
    }
    assert_eq!(server.call(50, "tasks", json!({ "all": true })), before);
    server.finish();
}

#[test]
#[serial]
fn an_issue_is_taken_once_and_its_task_answers_for_it() {
    let dir = sandbox();
    seed(dir.path());
    let mut server = Server::start(dir.path());

    let (said, taken) = done(server.call(1, "take_issue", json!({ "key": "KA-4" })));
    assert!(said.contains("KA-4 is now a task"), "{said}");
    assert_eq!((taken["tasks"].as_array().unwrap().len(), &taken["tasks"][0]["issue_key"]), (1, &json!("KA-4")));
    let (said, again) = done(server.call(2, "take_issue", json!({ "key": "KA-4" })));
    assert!(said.contains("already taken"), "{said}");
    assert_eq!(again, taken);

    // Finishing it says what was not done for the person.
    let id = taken["tasks"][0]["id"].clone();
    let (said, _) = done(server.call(3, "update_task", json!({ "id": id, "completeness": 100 })));
    assert!(said.contains("kasl inbox close KA-4"), "{said}");

    let missing = server.call_error(4, "take_issue", json!({ "key": "KA-99" }));
    assert!(missing.contains("KA-99"), "{missing}");
    server.finish();
}

#[test]
#[serial]
fn a_day_is_paused_noted_and_ended() {
    let dir = sandbox();
    let mut server = Server::start(dir.path());
    let nothing = server.call_error(1, "start_pause", json!({ "reason": "lunch" }));
    assert!(!nothing.is_empty());
    let nothing = server.call_error(2, "end_day", json!({}));
    assert!(nothing.contains(&Local::now().date_naive().to_string()), "{nothing}");

    // Within two hours of midnight the day cannot hold what follows.
    if a_day_going_on(2).is_none() {
        return server.finish();
    }

    let (said, pauses) = done(server.call(3, "start_pause", json!({ "reason": "lunch", "hold": true })));
    assert!(said.contains("lunch"), "{said}");
    assert_eq!(pauses["pauses"][0]["reason"], "lunch", "{pauses}");
    let (said, _) = done(server.call(4, "start_pause", json!({ "reason": "dinner" })));
    assert!(said.contains("dinner"), "{said}");
    // Taken by mistake and ended at once, it is no pause at all.
    let (said, pauses) = done(server.call(5, "end_pause", json!({})));
    assert_eq!(pauses["pauses"], json!([]), "{said}");
    let (none, _) = done(server.call(12, "end_pause", json!({})));
    assert!(!none.is_empty() && none != said, "{none}");

    let start = (Local::now().naive_local() - Duration::minutes(90)).format("%H:%M").to_string();
    let (_, pauses) = done(server.call(6, "add_pause", json!({ "start": start, "minutes": 10, "reason": "dentist" })));
    let recorded = pauses["pauses"].as_array().unwrap().iter().find(|pause| pause["reason"] == "dentist");
    assert_eq!(recorded.expect("a short absence a person named is kept")["seconds"], 600, "{pauses}");
    let twice = server.call_error(7, "add_pause", json!({ "start": start, "minutes": 10 }));
    assert!(twice.contains(&start), "{twice}");

    let (_, day) = done(server.call(8, "note_day", json!({ "text": "Network down until noon" })));
    assert_eq!(day["note"], "Network down until noon");
    let (_, day) = done(server.call(9, "note_day", json!({ "text": "" })));
    assert_eq!(day["note"], Value::Null);

    let (said, day) = done(server.call(10, "end_day", json!({})));
    assert!(
        said.starts_with("Workday ended: ") && said.contains(". ") && said.ends_with("no tasks recorded."),
        "{said}"
    );
    assert!(!said.contains("until now"), "it had not ended before: {said}");
    assert!(!day["workday"]["end"].is_null(), "{day}");
    assert_eq!(day, document(dir.path(), &["report", "--json"]));
    let over = server.call_error(11, "start_pause", json!({}));
    assert!(!over.is_empty());

    // Ended again, the day gets longer: an assistant is told by how much.
    let db = kasl::db::db::Db::new().unwrap();
    db.conn.execute("UPDATE workdays SET end = datetime(end, '-90 minutes')", []).unwrap();
    drop(db);
    let (said, _) = done(server.call(12, "end_day", json!({})));
    assert!(said.contains("It had ended at "), "{said}");
    server.finish();
}

#[test]
#[serial]
fn a_server_started_to_read_only_writes_nothing() {
    let dir = sandbox();
    seed(dir.path());
    let mut server = Server::start_with(kasl(dir.path()), &["mcp", "--read-only"]);
    let before = server.call(1, "tasks", json!({ "all": true }));
    let refused = server.request(
        2,
        "tools/call",
        json!({ "name": "add_task", "arguments": { "name": "Read the log", "completeness": 0 } }),
    );
    assert!(refused["result"]["structuredContent"].is_null(), "{refused}");
    assert_eq!(server.call(3, "tasks", json!({ "all": true })), before);
    server.finish();
}

#[test]
#[serial]
fn a_failing_read_answers_the_model_and_the_session_goes_on() {
    let dir = sandbox();
    seed(dir.path());
    let mut server = Server::start(dir.path());

    let missing = server.call_error(1, "issue", json!({ "key": "KA-99" }));
    assert!(missing.contains("KA-99"), "{missing}");
    let missing = server.call_error(2, "tasks", json!({ "ids": [404] }));
    assert!(missing.contains("404"), "{missing}");
    let misspelt = server.call_error(3, "day", json!({ "data": "2026-10-19" }));
    assert!(misspelt.contains("`data`"), "{misspelt}");

    // Still serving after three failures.
    let inbox = server.call(4, "inbox", json!({}));
    assert!(inbox["issues"].as_array().is_some_and(|issues| !issues.is_empty()), "{inbox}");
    server.finish();
}

#[test]
#[serial]
fn a_moment_with_a_fraction_of_a_second_is_read_not_a_crash() {
    // kasl writes whole seconds, but a row edited by hand or by another tool
    // may not; parsing one used to panic `kasl report`, and under MCP a panic
    // would take every later call down with it.
    let dir = sandbox();
    let day = yesterday().format("%Y-%m-%d").to_string();
    let db = kasl::db::db::Db::new().unwrap();
    db.conn
        .execute(
            "INSERT INTO workdays (date, start, end) VALUES (?1, ?2, ?3)",
            rusqlite::params![day, format!("{day} 09:00:00.250"), format!("{day}T17:00:00")],
        )
        .unwrap();

    let printed = document(dir.path(), &["report", "--last", "--json"]);
    assert_eq!(printed["workday"]["start"], format!("{day}T09:00:00"));

    let mut server = Server::start(dir.path());
    let served = server.call(1, "day", json!({ "date": day }));
    assert_eq!(served["workday"], printed["workday"]);
    server.finish();
}

/// A server outlives the update of its program: what is asked afterwards is
/// the new one's to answer, by the schema and the rules it was built with.
#[test]
#[serial]
fn a_call_goes_to_the_program_installed_since_the_server_started() {
    let dir = sandbox();
    seed(dir.path());
    let here = Path::new(env!("CARGO_BIN_EXE_kasl"));
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    let installed = bin.join(here.file_name().unwrap());
    std::fs::copy(here, &installed).unwrap();

    let mut server = Server::start_as(kasl_at(&installed, dir.path()));
    let before = server.call(1, "tasks", json!({ "all": true }));

    // What lies in its place now is no program at all: the one that was there
    // does not answer for it.
    std::fs::rename(&installed, bin.join("before")).unwrap();
    std::fs::write(&installed, "not a program").unwrap();
    let said = server.call_error(2, "tasks", json!({ "all": true }));
    assert!(said.contains("kasl was updated while this conversation was going on"), "{said}");

    std::fs::remove_file(&installed).unwrap();
    std::fs::copy(here, &installed).unwrap();
    // On Windows a copy has the day of what it was copied from, and this is
    // an update.
    if cfg!(windows) {
        let file = std::fs::File::options().write(true).open(&installed).unwrap();
        file.set_modified(std::time::SystemTime::now()).unwrap();
    }
    assert_eq!(server.call(3, "tasks", json!({ "all": true })), before, "the document arrives whole");
    let missing = server.call_error(4, "issue", json!({ "key": "KA-99" }));
    assert!(missing.contains("KA-99") && !missing.contains("installed since"), "{missing}");
    server.finish();
}

#[test]
#[serial]
fn a_client_that_hangs_up_before_its_answer_ends_the_session_quietly() {
    // The client is gone: the answer cannot be delivered, and there is nobody
    // left to report a failure to. A closed pipe is the end of the session,
    // not an error exit.
    let dir = sandbox();
    let mut server = Server::start(dir.path());
    let Server { mut child, mut stdin, stdout } = {
        server.request(1, "ping", json!({}));
        server
    };
    drop(stdout);
    // The tool list is long enough not to fit in what a closed pipe still accepts.
    for id in 2..20 {
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": "tools/list" }).to_string();
        if writeln!(stdin, "{line}").and_then(|()| stdin.flush()).is_err() {
            break;
        }
    }
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success(), "a client hanging up is not a failure: {status}");
}

#[test]
#[serial]
fn a_client_that_asks_nothing_gets_nothing_on_stdout() {
    // The server speaks only when spoken to: no banner, no greeting, a clean
    // exit when the stream closes. The hint for a person who typed it goes to
    // stderr, and only when stdin is a terminal.
    let dir = sandbox();
    let out = kasl(dir.path()).arg("mcp").stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success());
    assert!(out.stdout.is_empty(), "{:?}", String::from_utf8_lossy(&out.stdout));
}
