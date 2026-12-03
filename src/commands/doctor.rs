//! `kasl doctor`: whether this machine's kasl is in working order, and what
//! to run where it is not.
//!
//! A time tracker fails quietly: a watcher that died at lunch, a password
//! that expired over the weekend, a database a crash left half-written - each
//! shows only in the evening's report, as hours that are not there. The
//! doctor looks at all of it at once:
//!
//! - **the watcher** - running, started at login by an entry that still names
//!   a kasl that exists, and its last crash in its own words;
//! - **the database** - it opens, its schema is the one this kasl writes, it
//!   passes SQLite's integrity check, every row points at rows that exist;
//! - **the config** - it reads as written, against the same schema `kasl
//!   config check` uses;
//! - **the connections** - Jira and SiServer still sign in with what is
//!   stored, the team server answers and takes the token, this machine's
//!   clock agrees with the server's, no day is stuck on its way up, the pulse
//!   arrives;
//! - **the plugins** - each one can be used and is set up.
//!
//! Every check runs whatever the ones before it found: the point is the whole
//! picture. It looks and does not repair; each line that needs something done
//! names the command. Nothing is sent but the questions themselves - a
//! sign-in, a health check - and nothing is prompted for.
//!
//! The exit code is 1 when anything is a problem, so a script can gate on
//! it; warnings do not count.

use crate::api::{SignIn, jira::Jira, si::Si};
use crate::commands::server;
use crate::db::db::DB_FILE_NAME;
use crate::db::migrations;
use crate::db::server_outbox::ServerOutbox;
use crate::db::server_pulse::ServerPulse;
use crate::libs::config::{Config, KaslServerConfig, keys, schema};
use crate::libs::data_storage::DataStorage;
use crate::libs::watcher_record::{self, Absence, Record, when};
use crate::libs::{autostart, daemon, install, json, plugin, pulse};
use crate::libs::{
    messages::Message,
    output::{self, Format},
};
use anyhow::{Result, bail};
use chrono::{NaiveDateTime, Utc};
use clap::Args;
use std::path::Path;
use std::time::Duration;

/// Command-line arguments for the doctor.
#[derive(Debug, Args)]
pub struct DoctorArgs {
    #[command(flatten)]
    format: Format,
}

/// How long one network question may take before it counts as unanswered.
const PATIENCE: Duration = Duration::from_secs(20);

/// How far back a crash still counts as news.
const RECENT_DAYS: i64 = 7;

/// The parts of the checklist, in the order they print.
const WATCHER: &str = "watcher";
const DATABASE: &str = "database";
const CONFIG: &str = "config";
const JIRA: &str = "jira";
const SI: &str = "si";
const SERVER: &str = "server";
const PLUGINS: &str = "plugins";

/// How a check came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// As it should be.
    Ok,
    /// Worth knowing; nothing to do.
    Info,
    /// Needs a look; kasl works on.
    Warning,
    /// Broken: something is not being recorded, or will fail.
    Problem,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Info => "info",
            State::Warning => "warning",
            State::Problem => "problem",
        }
    }
}

/// One line of the checklist.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub section: &'static str,
    pub check: &'static str,
    pub state: State,
    pub message: String,
    /// More than a line can hold: a crash's last words, every problem in the config.
    pub detail: Option<String>,
    /// What to run, or what to change.
    pub fix: Option<String>,
}

impl Check {
    fn new(section: &'static str, check: &'static str, state: State, message: impl Into<String>) -> Self {
        Self {
            section,
            check,
            state,
            message: message.into(),
            detail: None,
            fix: None,
        }
    }

    fn ok(section: &'static str, check: &'static str, message: impl Into<String>) -> Self {
        Self::new(section, check, State::Ok, message)
    }

    fn info(section: &'static str, check: &'static str, message: impl Into<String>) -> Self {
        Self::new(section, check, State::Info, message)
    }

    fn warning(section: &'static str, check: &'static str, message: impl Into<String>) -> Self {
        Self::new(section, check, State::Warning, message)
    }

    fn problem(section: &'static str, check: &'static str, message: impl Into<String>) -> Self {
        Self::new(section, check, State::Problem, message)
    }

    fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    fn detail(mut self, detail: impl Into<String>) -> Self {
        let detail = detail.into();
        self.detail = (!detail.trim().is_empty()).then_some(detail);
        self
    }

    fn to_json(&self) -> json::DoctorCheck {
        json::DoctorCheck {
            section: self.section,
            check: self.check,
            state: self.state.as_str(),
            message: self.message.clone(),
            detail: self.detail.clone(),
            fix: self.fix.clone(),
        }
    }
}

/// Runs every check, prints the checklist, and fails when anything is a problem.
pub async fn cmd(args: DoctorArgs) -> Result<()> {
    let spinner = spinner();
    let checks = checks().await;
    spinner.finish_and_clear();
    let document = document_of(&checks);

    if args.format.json {
        output::print_json(&document)?;
    } else {
        print(&checks, &document);
    }
    if document.problems > 0 {
        // The checklist is the explanation; this is the line the exit code
        // stands for, and the last one on screen.
        bail!("{}", Message::DoctorProblems(document.problems));
    }
    Ok(())
}

/// The checklist as `kasl doctor --json` prints it and the MCP `doctor` tool returns it.
pub async fn document() -> Result<json::Doctor> {
    Ok(document_of(&checks().await))
}

fn document_of(checks: &[Check]) -> json::Doctor {
    let count = |state: State| checks.iter().filter(|check| check.state == state).count();
    json::Doctor {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: DataStorage::new().base().display().to_string(),
        problems: count(State::Problem),
        warnings: count(State::Warning),
        checks: checks.iter().map(Check::to_json).collect(),
    }
}

/// Every check, in the order the checklist prints them.
pub async fn checks() -> Vec<Check> {
    let now = watcher_record::now();
    let mut checks = watcher_checks(now);
    checks.extend(database_checks());
    let (config_checks, config) = config_checks();
    checks.extend(config_checks);

    if let Some(config) = config {
        // The network questions go side by side: each may wait out its patience.
        let jira = async {
            match &config.jira {
                Some(jira) => Some(sign_in_check(JIRA, "Jira", "kasl inbox sync", Jira::new(jira).check_sign_in()).await),
                None => None,
            }
        };
        let si = async {
            match &config.si {
                Some(si) => Some(sign_in_check(SI, "SiServer", "kasl sum", Si::new(si).check_sign_in()).await),
                None => None,
            }
        };
        let server = async {
            match &config.kasl_server {
                Some(server) => server_checks(server).await,
                None => Vec::new(),
            }
        };
        let (jira, si, server) = tokio::join!(jira, si, server);
        checks.extend(jira);
        checks.extend(si);
        checks.extend(server);
    }
    checks.extend(plugin_checks());
    checks
}

// --- the watcher ----------------------------------------------------------------------

fn watcher_checks(now: NaiveDateTime) -> Vec<Check> {
    let record = Record::read();
    let running = daemon::running_since().zip(daemon::running_pid());
    vec![
        running_check(running, &record, now),
        autostart_check(),
        crash_check(running.is_some(), &record, now),
    ]
}

/// Whether a watcher runs, and why not when none does.
fn running_check(running: Option<(NaiveDateTime, u32)>, record: &Record, now: NaiveDateTime) -> Check {
    if let Some((since, pid)) = running {
        return Check::ok(WATCHER, "running", format!("Running since {} (PID {pid})", when(since, now)));
    }
    let nothing = "nothing is being recorded";
    match record.explain() {
        Absence::NeverStarted => Check::problem(WATCHER, "running", format!("Has never run here - {nothing}")),
        Absence::StoppedByHand(at) => Check::warning(WATCHER, "running", format!("Stopped by hand at {} - {nothing}", when(at, now))),
        Absence::Crashed(crash) => Check::problem(WATCHER, "running", format!("Stopped at {} after a crash - {nothing}", when(crash.at, now))),
        Absence::Ended => Check::problem(WATCHER, "running", format!("Not running - {nothing}")),
    }
    .fix("kasl watch")
}

/// Whether something starts the watcher at login, and whether what it starts still exists.
fn autostart_check() -> Check {
    let entry = match autostart::entry() {
        Ok(Some(entry)) => entry,
        Ok(None) => return Check::warning(WATCHER, "autostart", "Does not start at login").fix("kasl autostart enable"),
        Err(error) => return Check::info(WATCHER, "autostart", format!("The autostart entry could not be read: {error:#}")),
    };
    let current = std::env::current_exe().ok();
    match entry.executable() {
        None => Check::problem(
            WATCHER,
            "autostart",
            format!("Starts at login, through {}, a command that names no program", entry.via),
        )
        .detail(entry.command)
        .fix("kasl autostart enable"),
        Some(exe) if !exe.exists() => Check::problem(
            WATCHER,
            "autostart",
            format!("Starts at login, through {}, a kasl that is gone: {}", entry.via, exe.display()),
        )
        .fix("kasl autostart enable"),
        Some(exe) if current.as_deref().is_some_and(|current| !same_file(&exe, current)) => Check::warning(
            WATCHER,
            "autostart",
            format!(
                "Starts another kasl at login, through {}: {} - this one is {}",
                entry.via,
                exe.display(),
                current.as_deref().map(Path::display).map(|path| path.to_string()).unwrap_or_default()
            ),
        )
        .fix("kasl autostart enable"),
        Some(_) => Check::ok(WATCHER, "autostart", format!("Starts at login, through {}", entry.via)),
    }
}

/// Whether two paths are one file: through links, junctions and `..`.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The watcher's crashes of the last week, the last one in its own words.
fn crash_check(running: bool, record: &Record, now: NaiveDateTime) -> Check {
    let recent: Vec<_> = record.crashes.iter().filter(|crash| (now - crash.at).num_days() < RECENT_DAYS).collect();
    let Some(last) = recent.last() else {
        return match record.last_crash() {
            Some(crash) => Check::ok(
                WATCHER,
                "crashes",
                format!("No crash in the last {RECENT_DAYS} days; the last was on {}", crash.at.date()),
            ),
            None => Check::ok(WATCHER, "crashes", "Has not crashed"),
        };
    };
    let times = match recent.len() {
        1 => "once".to_string(),
        count => format!("{count} times"),
    };
    let at = format!("{} ({})", when(last.at, now), last.exit);
    let summary = last.summary();
    let message = if running {
        format!("Crashed {times} in the last {RECENT_DAYS} days, the last at {at}, and was started again: {summary}")
    } else if last.gave_up {
        format!("Crashed {times} in the last {RECENT_DAYS} days, and was given up on at {at}: {summary}")
    } else {
        format!("Crashed {times} in the last {RECENT_DAYS} days, the last at {at}: {summary}")
    };
    // The last words whole, when there is more to them than the line above.
    let detail = if last.reason.trim() == summary { String::new() } else { last.reason.clone() };
    Check::warning(WATCHER, "crashes", message).detail(detail)
}

// --- the database ---------------------------------------------------------------------

fn database_checks() -> Vec<Check> {
    let path = match DataStorage::new().get_path(DB_FILE_NAME) {
        Ok(path) => path,
        Err(error) => return vec![Check::problem(DATABASE, "file", format!("The data directory cannot be used: {error:#}"))],
    };
    if !path.exists() {
        return vec![Check::info(DATABASE, "file", "No database yet - the watcher makes one on its first day").fix("kasl watch")];
    }
    let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    // Read-only: the doctor looks, and a database newer than this kasl must
    // not be touched by it.
    let conn = match rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(conn) => conn,
        Err(error) => return vec![Check::problem(DATABASE, "file", format!("{} does not open: {error}", path.display()))],
    };
    let _ = conn.busy_timeout(Duration::from_secs(3));

    let mut checks = vec![Check::ok(DATABASE, "file", format!("{} ({})", path.display(), size_in_words(size)))];
    checks.push(schema_check(migrations::get_db_version(&conn).unwrap_or(0), migrations::latest_version()));
    checks.push(match rows_of(&conn, "PRAGMA integrity_check(20)") {
        Ok(rows) => integrity_check(&rows),
        Err(error) => Check::problem(DATABASE, "integrity", format!("The integrity check could not run: {error}")),
    });
    checks.push(match rows_of(&conn, "PRAGMA foreign_key_check") {
        Ok(rows) => foreign_key_check(&rows),
        Err(error) => Check::warning(DATABASE, "foreign_keys", format!("The foreign-key check could not run: {error}")),
    });
    checks
}

fn schema_check(version: u32, latest: u32) -> Check {
    match version.cmp(&latest) {
        std::cmp::Ordering::Equal => Check::ok(DATABASE, "schema", format!("Schema version {version}, the one this kasl writes")),
        std::cmp::Ordering::Less => Check::info(
            DATABASE,
            "schema",
            format!("Schema version {version}; kasl brings it to {latest} the next time it opens it"),
        ),
        std::cmp::Ordering::Greater => Check::problem(
            DATABASE,
            "schema",
            format!("Schema version {version} is newer than this kasl knows ({latest}): a newer kasl wrote it"),
        )
        .fix(install::update_command()),
    }
}

fn integrity_check(rows: &[String]) -> Check {
    if rows.len() == 1 && rows[0] == "ok" {
        return Check::ok(DATABASE, "integrity", "Passes SQLite's integrity check");
    }
    Check::problem(
        DATABASE,
        "integrity",
        format!(
            "SQLite's integrity check found damage: {}",
            rows.first().map(String::as_str).unwrap_or("no answer")
        ),
    )
    .detail(rows.join("\n"))
    .fix(format!(
        "copy {DB_FILE_NAME} aside, then restore it from a backup, or salvage what reads with `sqlite3 {DB_FILE_NAME} .recover`"
    ))
}

/// `rows`: the tables `PRAGMA foreign_key_check` names, one per broken row.
fn foreign_key_check(rows: &[String]) -> Check {
    if rows.is_empty() {
        return Check::ok(DATABASE, "foreign_keys", "Every row points at rows that exist");
    }
    let mut tables: Vec<(String, usize)> = Vec::new();
    for table in rows {
        match tables.iter_mut().find(|(name, _)| name == table) {
            Some((_, count)) => *count += 1,
            None => tables.push((table.clone(), 1)),
        }
    }
    let detail = tables.iter().map(|(table, count)| format!("{table}: {count}")).collect::<Vec<_>>().join("\n");
    let rows_word = if rows.len() == 1 { "row points" } else { "rows point" };
    Check::warning(DATABASE, "foreign_keys", format!("{} {rows_word} at rows that are gone", rows.len())).detail(detail)
}

/// The first column of every row a statement returns, as text.
fn rows_of(conn: &rusqlite::Connection, sql: &str) -> rusqlite::Result<Vec<String>> {
    let mut statement = conn.prepare(sql)?;
    let rows = statement.query_map([], |row| {
        let value: rusqlite::types::Value = row.get(0)?;
        Ok(match value {
            rusqlite::types::Value::Text(text) => text,
            rusqlite::types::Value::Integer(number) => number.to_string(),
            rusqlite::types::Value::Real(number) => number.to_string(),
            rusqlite::types::Value::Null => String::new(),
            rusqlite::types::Value::Blob(_) => "(blob)".to_string(),
        })
    })?;
    rows.collect()
}

/// A file size the way a person reads it.
fn size_in_words(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

// --- the config -----------------------------------------------------------------------

/// The config's checks, and the config itself when it reads.
fn config_checks() -> (Vec<Check>, Option<Config>) {
    let path = match Config::path() {
        Ok(path) => path,
        Err(error) => return (vec![Check::problem(CONFIG, "file", format!("The config cannot be found: {error:#}"))], None),
    };
    let doc = match keys::read_file(&path) {
        Ok(Some(doc)) => doc,
        Ok(None) => {
            return (
                vec![Check::info(CONFIG, "file", "No config file - kasl runs on its defaults").fix("kasl setup")],
                Some(Config::default()),
            );
        }
        Err(error) => {
            return (vec![Check::problem(CONFIG, "file", format!("{error:#}")).fix("kasl config check")], None);
        }
    };

    let findings = schema::check(&doc);
    let mut checks = Vec::new();
    if findings.problems.is_empty() {
        checks.push(Check::ok(CONFIG, "file", format!("{} reads as written", path.display())));
    } else {
        let count = findings.problems.len();
        let settings = if count == 1 {
            "setting kasl does not read"
        } else {
            "settings kasl does not read"
        };
        checks.push(
            Check::problem(CONFIG, "file", format!("{count} {settings} as written"))
                .detail(findings.problems.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))
                .fix("kasl config check"),
        );
    }
    if !findings.notices.is_empty() {
        let count = findings.notices.len();
        let keys = if count == 1 { "key an older kasl wrote" } else { "keys an older kasl wrote" };
        checks.push(
            Check::info(CONFIG, "legacy", format!("{count} {keys}; the next save drops or renames it"))
                .detail(findings.notices.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")),
        );
    }
    match Config::read() {
        Ok(config) => (checks, Some(config)),
        Err(error) => {
            checks.push(Check::problem(CONFIG, "read", format!("kasl cannot read the config: {error:#}")).fix("kasl config check"));
            (checks, None)
        }
    }
}

// --- the connections ------------------------------------------------------------------

/// Whether a service still signs in with what is stored for it.
async fn sign_in_check(section: &'static str, service: &str, fix: &str, asking: impl std::future::Future<Output = SignIn>) -> Check {
    let outcome = tokio::time::timeout(PATIENCE, asking)
        .await
        .unwrap_or_else(|_| SignIn::Unreachable(format!("no answer in {} s", PATIENCE.as_secs())));
    sign_in_line(section, service, fix, outcome)
}

fn sign_in_line(section: &'static str, service: &str, fix: &str, outcome: SignIn) -> Check {
    match outcome {
        SignIn::Accepted(Some(name)) => Check::ok(section, "sign_in", format!("Signed in to {service} as {name}")),
        SignIn::Accepted(None) => Check::ok(section, "sign_in", format!("Signed in to {service}")),
        SignIn::NothingStored => Check::problem(section, "sign_in", format!("Not signed in to {service}: no session and no password stored")).fix(fix),
        SignIn::Refused => Check::problem(section, "sign_in", format!("{service} refused the stored password")).fix(fix),
        SignIn::Unreachable(error) => Check::warning(section, "sign_in", format!("{service} could not be asked: {error}")),
    }
}

/// The team server: the token, the server, whose token it is, the clock, the days owed, the pulse.
async fn server_checks(server_config: &KaslServerConfig) -> Vec<Check> {
    let url = &server_config.url;
    let check = match tokio::time::timeout(PATIENCE * 2, server::check_connection(server_config)).await {
        Ok(Ok(check)) => check,
        Ok(Err(error)) => return vec![Check::problem(SERVER, "reachable", format!("{url} cannot be asked: {error:#}"))],
        Err(_) => {
            return vec![Check::warning(
                SERVER,
                "reachable",
                format!("{url} did not answer in {} s", (PATIENCE * 2).as_secs()),
            )];
        }
    };

    let mut checks = Vec::new();
    if !check.token {
        checks.push(Check::problem(SERVER, "token", "No agent token in the OS keyring").fix("kasl server connect"));
    }
    match &check.health {
        Some(Ok(health)) => {
            checks.push(Check::ok(SERVER, "reachable", format!("{url} answers: kasl-server {}", health.version)));
            if health.database != "ok" {
                checks.push(Check::warning(
                    SERVER,
                    "database",
                    format!("The server cannot reach its database: {}", health.database),
                ));
            }
            checks.push(clock_check(health.clock_skew_seconds));
        }
        Some(Err(error)) => checks.push(Check::warning(SERVER, "reachable", format!("{url} could not be asked: {error}"))),
        None => {}
    }
    match &check.identity {
        Some(Ok(identity)) => checks.push(Check::ok(
            SERVER,
            "token",
            format!("The token is accepted: {}, agent {}", identity.user_name, identity.agent_name),
        )),
        Some(Err(error)) => checks.push(Check::problem(SERVER, "token", format!("The server refused the token: {error}")).fix("kasl server connect")),
        None => {}
    }
    checks.push(queue_check());
    checks.extend(pulse_check(server_config.pulse));
    checks
}

/// This machine's clock against the server's.
pub fn clock_check(skew: Option<i64>) -> Check {
    let Some(skew) = skew else {
        return Check::info(SERVER, "clock", "The server's answer carried no date to set the clock against");
    };
    let side = if skew > 0 { "ahead of" } else { "behind" };
    let off = skew.abs();
    if pulse::clock_is_refused(skew) {
        Check::problem(
            SERVER,
            "clock",
            format!("This machine's clock is {off} s ahead of the server's: the server refuses a pulse stamped more than a minute ahead"),
        )
        .fix("set this machine's clock right - turn on time sync")
    } else if pulse::clock_is_off(skew) {
        Check::warning(
            SERVER,
            "clock",
            format!("This machine's clock is {off} s {side} the server's: every time it records is off by as much"),
        )
        .fix("set this machine's clock right - turn on time sync")
    } else {
        Check::ok(SERVER, "clock", format!("The clock agrees with the server's (within {off} s)"))
    }
}

/// The days waiting to go up to the server.
fn queue_check() -> Check {
    let owed = match ServerOutbox::new().and_then(|outbox| outbox.pending()) {
        Ok(owed) => owed,
        Err(error) => return Check::warning(SERVER, "queue", format!("The days waiting to go up could not be read: {error:#}")),
    };
    let Some(oldest) = owed.first() else {
        return Check::ok(SERVER, "queue", "No day is waiting to go up");
    };
    let days = if owed.len() == 1 {
        "1 day is".to_string()
    } else {
        format!("{} days are", owed.len())
    };
    let mut line = Check::warning(SERVER, "queue", format!("{days} waiting to go up, the oldest {}", oldest.date)).fix("kasl server flush");
    if let Some(error) = &oldest.last_error {
        line = line.detail(format!("last try: {error}"));
    }
    line
}

/// How the pulse is going, from what the watcher last recorded; nothing when it is off.
fn pulse_check(enabled: bool) -> Option<Check> {
    if !enabled {
        return None;
    }
    let record = ServerPulse::new().and_then(|store| store.last()).ok().flatten();
    let lines: Vec<_> = pulse::describe(true, record.as_ref(), Utc::now())
        .into_iter()
        // The clock was just measured against the server; the pulse's older reading is not repeated.
        .filter(|line| !matches!(line.message, Message::PulseClockSkew(_)))
        .collect();
    let warning = lines.iter().find(|line| line.warning);
    Some(match warning {
        Some(line) => Check::warning(SERVER, "pulse", line.message.to_string()),
        None => Check::ok(SERVER, "pulse", lines.first().map(|line| line.message.to_string()).unwrap_or_default()),
    })
}

// --- the plugins ----------------------------------------------------------------------

fn plugin_checks() -> Vec<Check> {
    let plugins = match plugin::discover() {
        Ok(plugins) => plugins,
        Err(error) => return vec![Check::warning(PLUGINS, "plugins", format!("The plugins could not be looked for: {error:#}"))],
    };
    plugins
        .iter()
        .map(|plugin| {
            let name = &plugin.name;
            match (&plugin.manifest, &plugin.problem) {
                (_, Some(problem)) => Check::problem(PLUGINS, "plugin", format!("{name} cannot be used: {problem}")).detail(plugin.path.display().to_string()),
                (None, None) => Check::problem(PLUGINS, "plugin", format!("{name} did not describe itself")).detail(plugin.path.display().to_string()),
                (Some(_), None) if !plugin.missing.is_empty() => Check::warning(
                    PLUGINS,
                    "plugin",
                    format!(
                        "{name} is not set up: it needs {}",
                        plugin.missing.iter().map(|key| format!("`{key}`")).collect::<Vec<_>>().join(", ")
                    ),
                )
                .fix(format!("kasl plugin setup {name}")),
                (Some(manifest), None) => Check::ok(PLUGINS, "plugin", format!("{name} {} is set up", manifest.version)),
            }
        })
        .collect()
}

// --- printing -------------------------------------------------------------------------

/// The heading a part of the checklist prints under.
fn heading(section: &str) -> &'static str {
    match section {
        WATCHER => "Watcher",
        DATABASE => "Database",
        CONFIG => "Config",
        JIRA => "Jira",
        SI => "SiServer",
        SERVER => "kasl-server",
        _ => "Plugins",
    }
}

fn print(checks: &[Check], document: &json::Doctor) {
    if output::style().plain {
        for line in plain_lines(checks) {
            println!("{line}");
        }
    } else {
        println!("Version {} · data in {}", document.version, document.data_dir);
        let mut section = None;
        for check in checks {
            if section != Some(check.section) {
                println!();
                println!("{}", heading(check.section));
                section = Some(check.section);
            }
            for line in person_lines(check) {
                println!("{line}");
            }
        }
        println!();
    }
    match (document.problems, document.warnings) {
        (0, 0) => output::emit(output::Kind::Success, &Message::DoctorAllGood, false),
        (0, warnings) => output::emit(output::Kind::Warning, &Message::DoctorWarnings(warnings), false),
        _ => {}
    }
}

/// One check for a person: its mark and line, its detail and fix indented under it.
fn person_lines(check: &Check) -> Vec<String> {
    let mark = match check.state {
        State::Ok => "✅",
        State::Info => "ℹ️",
        State::Warning => "⚠️",
        State::Problem => "❌",
    };
    let mut lines = vec![format!("  {mark} {}", check.message)];
    if let Some(detail) = &check.detail {
        lines.extend(detail.lines().map(|line| format!("       {line}")));
    }
    if let Some(fix) = &check.fix {
        lines.push(format!("       → {fix}"));
    }
    lines
}

/// The checklist for `--plain`: a header, then a check a line, tab-separated.
fn plain_lines(checks: &[Check]) -> Vec<String> {
    let cell = |text: &str| text.replace(['\t', '\n', '\r'], " ");
    std::iter::once("STATE\tSECTION\tCHECK\tMESSAGE\tFIX".to_string())
        .chain(checks.iter().map(|check| {
            format!(
                "{}\t{}\t{}\t{}\t{}",
                check.state.as_str(),
                check.section,
                check.check,
                cell(&check.message),
                cell(check.fix.as_deref().unwrap_or(""))
            )
        }))
        .collect()
}

/// A spinner on stderr while the questions are out; hidden where nobody watches.
fn spinner() -> indicatif::ProgressBar {
    let spinner = if output::style().animate() {
        indicatif::ProgressBar::new_spinner()
    } else {
        indicatif::ProgressBar::hidden()
    };
    spinner.set_style(
        indicatif::ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap_or_else(|_| indicatif::ProgressStyle::default_spinner())
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
    );
    spinner.enable_steady_tick(Duration::from_millis(80));
    spinner.set_message(Message::DoctorChecking.to_string());
    spinner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libs::watcher_record::Crash;
    use chrono::NaiveDate;

    fn at(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(hour, minute, 0).unwrap()
    }

    fn crash(day: u32, hour: u32, gave_up: bool) -> Crash {
        Crash::new(
            at(day, hour, 0),
            "exit code 101",
            "thread 'main' panicked at src/libs/monitor.rs:9:1:\nboom",
            gave_up,
        )
    }

    #[test]
    fn a_running_watcher_says_since_when_and_its_pid() {
        let check = running_check(Some((at(3, 8, 55), 4120)), &Record::default(), at(3, 15, 0));
        assert_eq!(check.state, State::Ok);
        assert_eq!(check.message, "Running since 08:55 (PID 4120)");
        assert_eq!(check.fix, None);
    }

    #[test]
    fn a_missing_watcher_is_a_problem_unless_a_person_stopped_it() {
        let now = at(3, 15, 0);
        let never = running_check(None, &Record::default(), now);
        assert_eq!(never.state, State::Problem);
        assert_eq!(never.fix.as_deref(), Some("kasl watch"));

        let stopped = Record {
            started_at: Some(at(3, 9, 0)),
            stopped_by_hand_at: Some(at(3, 12, 30)),
            crashes: Vec::new(),
        };
        let check = running_check(None, &stopped, now);
        assert_eq!(check.state, State::Warning);
        assert!(check.message.starts_with("Stopped by hand at 12:30"), "{}", check.message);

        let crashed = Record {
            started_at: Some(at(3, 9, 0)),
            stopped_by_hand_at: None,
            crashes: vec![crash(3, 14, true)],
        };
        let check = running_check(None, &crashed, now);
        assert_eq!(check.state, State::Problem);
        assert!(check.message.starts_with("Stopped at 14:00 after a crash"), "{}", check.message);
    }

    #[test]
    fn a_recent_crash_is_told_in_its_own_words() {
        let record = Record {
            started_at: Some(at(1, 9, 0)),
            stopped_by_hand_at: None,
            crashes: vec![crash(2, 10, false), crash(3, 14, false)],
        };
        let check = crash_check(true, &record, at(3, 15, 0));
        assert_eq!(check.state, State::Warning);
        assert_eq!(
            check.message,
            "Crashed 2 times in the last 7 days, the last at 14:00 (exit code 101), and was started again: thread 'main' panicked at src/libs/monitor.rs:9:1:"
        );
        assert!(check.detail.as_deref().is_some_and(|detail| detail.contains("boom")));
    }

    #[test]
    fn an_old_crash_is_no_news() {
        let record = Record {
            started_at: Some(at(1, 9, 0)),
            stopped_by_hand_at: None,
            crashes: vec![Crash::new(at(1, 9, 0) - chrono::Duration::days(30), "exit code 1", "", false)],
        };
        let check = crash_check(true, &record, at(3, 15, 0));
        assert_eq!(check.state, State::Ok);
        assert_eq!(crash_check(true, &Record::default(), at(3, 15, 0)).message, "Has not crashed");
    }

    #[test]
    fn a_schema_ahead_of_this_kasl_is_a_problem_and_one_behind_is_not() {
        assert_eq!(schema_check(22, 22).state, State::Ok);
        assert_eq!(schema_check(20, 22).state, State::Info);
        let ahead = schema_check(24, 22);
        assert_eq!(ahead.state, State::Problem);
        assert!(ahead.fix.is_some());
    }

    #[test]
    fn damage_found_by_sqlite_is_a_problem_with_every_line_kept() {
        assert_eq!(integrity_check(&["ok".to_string()]).state, State::Ok);
        let damaged = integrity_check(&["row 3 missing from index idx_tasks".to_string(), "page 9: btree corrupt".to_string()]);
        assert_eq!(damaged.state, State::Problem);
        assert!(damaged.message.ends_with("row 3 missing from index idx_tasks"));
        assert_eq!(damaged.detail.as_deref(), Some("row 3 missing from index idx_tasks\npage 9: btree corrupt"));
    }

    #[test]
    fn broken_references_are_counted_by_table() {
        assert_eq!(foreign_key_check(&[]).state, State::Ok);
        let broken = foreign_key_check(&["task_tags".to_string(), "task_tags".to_string(), "pauses".to_string()]);
        assert_eq!(broken.state, State::Warning);
        assert_eq!(broken.message, "3 rows point at rows that are gone");
        assert_eq!(broken.detail.as_deref(), Some("task_tags: 2\npauses: 1"));
    }

    #[test]
    fn a_clock_a_minute_ahead_is_a_problem_and_ten_seconds_a_warning() {
        assert_eq!(clock_check(Some(2)).state, State::Ok);
        assert_eq!(clock_check(Some(-2)).state, State::Ok);
        let behind = clock_check(Some(-25));
        assert_eq!(behind.state, State::Warning);
        assert!(behind.message.contains("25 s behind"), "{}", behind.message);
        assert_eq!(clock_check(Some(30)).state, State::Warning);
        let refused = clock_check(Some(61));
        assert_eq!(refused.state, State::Problem);
        assert!(refused.message.contains("61 s ahead"), "{}", refused.message);
        // Behind by more than a minute is wrong, but the server takes it.
        assert_eq!(clock_check(Some(-120)).state, State::Warning);
        assert_eq!(clock_check(None).state, State::Info);
    }

    #[test]
    fn a_sign_in_names_the_account_and_a_refusal_names_the_fix() {
        let ok = sign_in_line(JIRA, "Jira", "kasl inbox sync", SignIn::Accepted(Some("Ada".to_string())));
        assert_eq!((ok.state, ok.message.as_str()), (State::Ok, "Signed in to Jira as Ada"));
        let refused = sign_in_line(JIRA, "Jira", "kasl inbox sync", SignIn::Refused);
        assert_eq!(refused.state, State::Problem);
        assert_eq!(refused.fix.as_deref(), Some("kasl inbox sync"));
        assert_eq!(sign_in_line(SI, "SiServer", "kasl sum", SignIn::NothingStored).state, State::Problem);
        // A service that does not answer is not this machine's fault.
        assert_eq!(
            sign_in_line(SI, "SiServer", "kasl sum", SignIn::Unreachable("timed out".to_string())).state,
            State::Warning
        );
    }

    #[test]
    fn the_counts_follow_the_states() {
        let checks = vec![
            Check::ok(WATCHER, "running", "Running"),
            Check::warning(WATCHER, "autostart", "Does not start at login"),
            Check::problem(CONFIG, "file", "2 settings"),
            Check::info(DATABASE, "schema", "old"),
        ];
        let document = document_of(&checks);
        assert_eq!((document.problems, document.warnings), (1, 1));
        assert_eq!(document.checks[2].state, "problem");
    }

    #[test]
    fn the_plain_checklist_is_a_tab_separated_line_per_check() {
        let checks = vec![
            Check::warning(WATCHER, "autostart", "Does not start at login").fix("kasl autostart enable"),
            Check::problem(CONFIG, "file", "two\tlines\nhere"),
        ];
        assert_eq!(
            plain_lines(&checks),
            vec![
                "STATE\tSECTION\tCHECK\tMESSAGE\tFIX",
                "warning\twatcher\tautostart\tDoes not start at login\tkasl autostart enable",
                "problem\tconfig\tfile\ttwo lines here\t",
            ]
        );
    }

    #[test]
    fn a_person_reads_the_detail_and_the_fix_under_the_line() {
        let check = Check::problem(DATABASE, "integrity", "damage").detail("page 9\npage 10").fix("restore it");
        assert_eq!(
            person_lines(&check),
            vec!["  ❌ damage", "       page 9", "       page 10", "       → restore it"]
        );
    }
}
