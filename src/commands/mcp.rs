//! kasl's records, served to a coding assistant over MCP.
//!
//! The protocol is the line's own crate, `lacodda-mcp`: it holds a call to the
//! schema its tool was listed with, answers a tool that fails with its reason,
//! and keeps stdout for the protocol whatever a library prints. The run prints
//! the way a `--json` run does, every message on stderr.
//!
//! Every tool answers with the document the matching `--json` command prints,
//! built by the same function ([`DayReport::read`], [`Summary`], the inbox's
//! `list_document`, the server's `status_document`): a field added for one
//! reader is there for every reader, and the contract in [`crate::libs::json`]
//! holds here unchanged. See ADR 0008.
//!
//! The tools that write are in `writing` (ADR 0036). `--read-only` leaves them
//! out altogether rather than refusing them: a tool an assistant can see is a
//! tool it will try.
//!
//! An update under a server at work changes the program that answers, and not
//! the server: see `successor`. ADR 0035.

mod successor;
mod writing;

use crate::commands::{doctor, inbox, pauses::DayPauses, server as team};
use crate::db::{day_bounds::today, inbox::Include, tasks::Tasks};
use crate::libs::{json, messages::Message, morning::Morning, report::DayReport, summary::Summary, task::TaskFilter, week::Week};
use crate::msg_error_anyhow;
use anyhow::{Result, bail};
use chrono::{Local, NaiveDate};
use clap::{Args, ValueEnum};
use lacodda_mcp::{Answer, Call, Server, Tool};
use serde_json::{Value, json};
use std::rc::Rc;
use successor::Program;
use tokio::runtime::Handle;
use tokio::task::block_in_place;

/// Command-line arguments for the mcp command.
#[derive(Debug, Args)]
pub struct McpArgs {
    /// Offer only the tools that read; nothing an assistant does changes the record
    #[arg(long)]
    read_only: bool,
}

/// Serves the records on stdin/stdout until the client closes the stream.
pub async fn cmd(args: McpArgs) -> Result<()> {
    let writes = !args.read_only;
    block_in_place(|| server(Program::running(), writes).serve(&mut ()))?;
    Ok(())
}

/// The whole server. It has no state: every call reads the record afresh, as
/// every command does.
///
/// `program` is the file this server was started from: what is asked once
/// another program lies there is that one's to answer. `writes` is whether the
/// tools that change the record are among the others.
fn server(program: Option<Program>, writes: bool) -> Server<()> {
    let program = program.map(Rc::new);
    let (mut tools, mut instructions) = (reading(), INSTRUCTIONS.to_string());
    if writes {
        tools.extend(writing::tools());
        instructions.push_str(writing::INSTRUCTIONS);
    } else {
        instructions.push_str(NOTHING_WRITES);
    }
    Server::new("kasl", env!("CARGO_PKG_VERSION"))
        .instructions(instructions)
        .hint("an assistant starts this, not a person: `claude mcp add -s user kasl -- kasl mcp`; Ctrl+C ends it")
        .tools_async(tools, async move |_, call| match program.as_deref().filter(|program| program.is_replaced()) {
            Some(newer) => newer.call(call.name(), call.arguments()),
            // The whole chain of causes: the last of them is usually the reason.
            None => run_tool(call).await.map_err(|err| format!("{err:#}")),
        })
        // Some of them reach a server - the connection's status, the company's
        // calendar - and the runtime is the program's own.
        .block_on(|tool| block_in_place(|| Handle::current().block_on(tool)))
}

const INSTRUCTIONS: &str = "The work record kasl keeps on this machine: workdays and the \
    intervals between their pauses, tasks, the Jira inbox, the connection to the team's kasl-server. \
    `day` is where a day stands - today unless you give a `date` - with its intervals, work time, \
    productivity, tasks and the inbox at a glance; `week` and `month` total days the same way; `pauses` \
    lists a day's absences; `morning` is where to start: how the last day worked was left, the tasks in \
    progress, what the inbox did since; `tasks` lists tasks by day, tag or id. `inbox` lists the assigned Jira \
    issues as the local table holds them, cut and ordered like `kasl inbox list`, and `issue` reads \
    one whole. `server_status` asks the team server whether this machine's connection works; \
    `server_queue` lists the days still owed to it. `doctor` says whether this machine's kasl is in working order - the watcher, the database, the config, the connections - and what to run where it is not. Every tool answers with the JSON document the \
    matching `kasl ... --json` command prints: moments are local time YYYY-MM-DDTHH:MM:SS, \
    durations whole seconds in fields ending in _seconds, percentages 0-100.";

const NOTHING_WRITES: &str = " Nothing here changes the record; the kasl command line does that.";

fn date_arg(description: &str) -> Value {
    json!({ "type": "string", "format": "date", "description": description })
}

fn flag_arg(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

/// A list of names; a single name is taken as a list of one.
fn names_arg(description: &str) -> Value {
    json!({ "type": ["array", "string"], "items": { "type": "string" }, "description": description })
}

/// The tools that read, in the order a session reaches for them: the day, then
/// totals, then the work in hand, then the connection.
fn reading() -> Vec<Tool> {
    let sorts: Vec<String> = inbox::SortKey::value_variants()
        .iter()
        .filter_map(|key| key.to_possible_value().map(|value| value.get_name().to_string()))
        .collect();
    vec![
        Tool::reads("day", "One day as `kasl report --json` prints it: when the workday began and ended (null for a day nothing was recorded on), the work intervals between pauses with short ones left out, their sum as work_seconds, productivity and whether it is below the configured minimum, the time away that has a reason and whether it was work (`away`), the day's tasks, what the person wrote of the day (`note`), the inbox counts, and imported_from - the tracker the day was brought in from by `kasl import`, or null.")
            .title("One day")
            .takes(json!({ "date": date_arg("The day, YYYY-MM-DD; today when omitted") }), &[]),
        Tool::reads("morning", "The start of a day as `kasl morning --json` prints it: today's kind and hours; the last day worked (`last_day`, the document `day` gives, with ended_at, whether it was closed and whether its report is still owed); the tasks under 100% (`open_tasks`, the latest touched first); what the inbox did since that day ended - new, back from a snooze, changed, left; and this week so far. The question to ask first when somebody starts work.")
            .title("Where to start today"),
        Tool::reads("pauses", "The pauses of one day as `kasl pauses list --json` prints them: each with its start, end, length, the reason given for it, whether it was recorded by hand and whether it was work all the same - a meeting - and the total taken off the day. Pauses shorter than min_minutes are left out unless kept by hand.")
            .title("A day's pauses")
            .takes(json!({
                "date": date_arg("The day, YYYY-MM-DD; today when omitted"),
                "min_minutes": { "type": "integer", "minimum": 0, "description": "The shortest pause to list, in minutes; the configured minimum when omitted" },
            }), &[]),
        Tool::reads("week", "A week, Monday to Sunday, as `kasl week --json` prints it: each recorded day's work time - the same work_seconds `day` gives it - its productivity, its longest stretch without a break, its tasks and its kind - a vacation, an illness, a holiday - company rest days counted as full days; what the week asks for and how far the days that are over are from it (`norm_seconds`, `balance_seconds`); the total, the average per day and the average productivity; the time worked without rest days, the week's tasks and how many are done, and every stretch of more than three hours without a break. Asks the company calendar for rest days when the reporting API is configured.")
            .title("One week")
            .takes(json!({ "date": date_arg("Any day of the week, YYYY-MM-DD; this week when omitted") }), &[])
            .reaches_out(),
        Tool::reads("month", "A month as `kasl sum --json` prints it: each day's work time, productivity and kind - a vacation, an illness, a holiday - company rest days counted as full days, the total, the norm the month asks for and the balance, the average per day and the average productivity. Asks the company calendar for rest days when the reporting API is configured.")
            .title("One month")
            .takes(json!({ "month": { "type": "string", "description": "The month, YYYY-MM; this month when omitted" } }), &[])
            .reaches_out(),
        Tool::reads("tasks", "Tasks as `kasl task list --json` prints them: id, the chain a task continues across days, when it was written, name, comment, completeness 0-100, tags, the Jira issue it came from. Give at most one of date, all, incomplete, tag and ids; today's tasks when none is given. Asking by ids for tasks that are not there is an error.")
            .title("Tasks")
            .takes(json!({
                "date": date_arg("Tasks written on this day, YYYY-MM-DD"),
                "all": flag_arg("Every task, from every day"),
                "incomplete": flag_arg("Tasks below 100% done, from every day"),
                "tag": { "type": "string", "description": "Tasks carrying this tag" },
                "ids": { "type": "array", "items": { "type": "integer" }, "description": "Tasks with these ids" },
            }), &[]),
        Tool::reads("inbox", "The Jira issues assigned to this person, as `kasl inbox list --json` prints them from the local table - never asking Jira, so the answer is as fresh as the watcher's last sync. Pinned issues lead, then by score and priority unless `sort` says otherwise; snoozed, dismissed and gone issues are left out unless asked for. `total` is the size of the inbox before the cuts.")
            .title("The Jira inbox")
            .takes(json!({
                "limit": { "type": "integer", "minimum": 1, "description": "Only the first N issues after the cuts and the order" },
                "all": flag_arg("Include issues gone from Jira (closed or reassigned)"),
                "snoozed": flag_arg("Include issues still asleep"),
                "dismissed": flag_arg("Include dismissed issues"),
                "since": { "type": "string", "description": "Only issues first seen within a window: 12h, 1d, 7d, 2w" },
                "new": flag_arg("Only issues discovered in the last day"),
                "changed": { "type": "string", "description": "Only issues that visibly changed within a window: 12h, 1d, 7d, 2w" },
                "min_score": { "type": "number", "description": "Only issues whose ranking field is at least this" },
                "priority": { "type": "string", "description": "Only this priority, as Jira names it; a trailing + for it and above (High+)" },
                "status": names_arg("Only issues in any of these statuses, as Jira names them"),
                "type": names_arg("Only issues of any of these types: Bug, Story - as Jira names them"),
                "project": names_arg("Only issues of any of these projects: the prefix of the key"),
                "sort": { "type": "string", "enum": sorts, "description": "The order; pinned issues lead whatever it is" },
                "preset": { "type": "string", "description": "A named cut from the config's inbox.presets; the other arguments given win over its fields" },
            }), &[]),
        Tool::reads("issue", "One issue of the inbox in full, as `kasl inbox show --json` prints it: summary, status, priority, score, type, project, link, pin and dismissal with the rule behind them, when it was first and last seen, taken, snoozed until, gone and why. With `why`, where its place in the list comes from. An issue the inbox does not hold is an error.")
            .title("One inbox issue")
            .takes(json!({
                "key": { "type": "string", "description": "The issue key, as KA-12" },
                "why": flag_arg("Also say where the issue's place in the list comes from"),
            }), &["key"]),
        Tool::reads("server_status", "Whether this machine's connection to the team's kasl-server works, as `kasl server status --json` prints it: the address, whether the agent token is in the OS keyring, whether the server answers, its version, whose token it is, how much it keeps of a day (`privacy_level`), the first check that failed, and how the pulse is going. Asks the server; all null but `connected` when no server is connected.")
            .title("Team server connection")
            .reaches_out(),
        Tool::reads("server_queue", "The days still waiting to reach the team's kasl-server, as `kasl server queue --json` prints them: each with when it was queued, how many times it was tried, and the last error. Read on this machine without asking the server; an empty list means nothing is owed.")
            .title("Days owed to the team server"),
        Tool::reads("doctor", "Whether this machine's kasl works, as `kasl doctor --json` prints it: a checklist of the watcher (running, started at login, its last crash in its own words), the database (opens, schema, integrity), the config, the connections (Jira and SiServer still sign in with what is stored, the team server answers, takes the token and agrees on the time, days waiting to go up, the pulse) and the plugins. Each check has a state - ok, info, warning, problem - and, where something needs doing, the command to run. Asks the configured services; prompts for nothing.")
            .title("Whether kasl is in working order")
            .reaches_out(),
    ]
}

/// Answers one tool by name.
async fn run_tool(call: &Call<'_>) -> Result<Answer> {
    Ok(match call.name() {
        "day" => Answer::document(DayReport::read(day(call)?)?.to_json()),
        "pauses" => Answer::document(DayPauses::read(day(call)?, call.count("min_minutes").map(|minutes| minutes as u64))?.to_json()),
        "morning" => Answer::document(Morning::read(Local::now().naive_local()).await?.to_json()),
        "week" => Answer::document(Week::read(day(call)?).await?.to_json()),
        "month" => {
            let month = match month(call, "month")? {
                Some(month) => month,
                None => today()?,
            };
            Answer::document(Summary::month(month).await?.to_month_json())
        }
        "tasks" => Answer::document(tasks(call)?),
        "inbox" => {
            let include = Include {
                gone: call.flag("all"),
                snoozed: call.flag("snoozed"),
                dismissed: call.flag("dismissed"),
            };
            Answer::document(inbox::list_document(call.count("limit"), include, &inbox_filter(call)?)?)
        }
        "issue" => {
            let Some(key) = call.text("key") else {
                bail!("`issue` needs a `key`, as KA-12; `inbox` lists them");
            };
            Answer::document(inbox::issue_document(key, call.flag("why"))?)
        }
        "server_status" => Answer::document(team::status_document().await?),
        "server_queue" => Answer::document(team::queue_document()?),
        "doctor" => Answer::document(doctor::document().await?),
        name if writing::is_one(name) => return writing::run(call).await,
        other => bail!("`{other}` is listed and not served, which is a defect in kasl"),
    }?)
}

/// The day a call names, or today.
fn day(call: &Call<'_>) -> Result<NaiveDate> {
    match date(call, "date")? {
        Some(date) => Ok(date),
        None => today(),
    }
}

/// The tasks one call asks for: by ids, by tag, every incomplete one, all, or one day's.
fn tasks(call: &Call<'_>) -> Result<json::Tasks> {
    let date = date(call, "date")?;
    let all = call.flag("all");
    let incomplete = call.flag("incomplete");
    let tag = call.text("tag");
    let ids = ids(call, "ids")?;

    // Two selectors would have to be ranked, and whichever lost would be
    // ignored without a word: an answer to a question nobody asked.
    let given = [date.is_some(), all, incomplete, tag.is_some(), ids.is_some()]
        .iter()
        .filter(|given| **given)
        .count();
    if given > 1 {
        bail!("give one of `date`, `all`, `incomplete`, `tag` and `ids`: each chooses a different list");
    }

    let filter = match (ids, tag) {
        (Some(ids), _) => TaskFilter::ByIds(ids),
        (None, Some(tag)) => TaskFilter::ByTag(tag.to_string()),
        (None, None) if all => TaskFilter::All,
        (None, None) if incomplete => TaskFilter::Incomplete,
        (None, None) => TaskFilter::Date(day(call)?),
    };
    let wanted = match &filter {
        TaskFilter::ByIds(ids) => Some(ids.clone()),
        _ => None,
    };
    let found = Tasks::new()?.fetch(filter)?;
    // Asked for by id, a task that is not there is a failure, as `task show` makes it.
    if let Some(ids) = wanted
        && found.is_empty()
    {
        return Err(msg_error_anyhow!(Message::TasksNotFoundForIds(ids)));
    }
    Ok(json::Tasks::of(&found))
}

/// The inbox cuts one call asks for, in the words `kasl inbox list` takes.
fn inbox_filter(call: &Call<'_>) -> Result<inbox::FilterArgs> {
    let text = |key: &str| call.text(key).map(str::to_string);
    let names = |key: &str| call.texts(key).into_iter().map(str::to_string).collect();
    let (since, new) = (text("since"), call.flag("new"));
    if since.is_some() && new {
        bail!("`new` is the last day's `since`; give one of them");
    }
    inbox::FilterArgs {
        since,
        new,
        changed: text("changed"),
        min_score: call.number("min_score"),
        priority: text("priority"),
        status: names("status"),
        issue_type: names("type"),
        project: names("project"),
        // One of the words the schema lists, or the call would not be here.
        sort: call.text("sort").and_then(|name| inbox::SortKey::from_str(name, true).ok()),
        preset: text("preset"),
    }
    .with_preset()
}

/// Task ids, when they were asked for.
fn ids(call: &Call<'_>, key: &str) -> Result<Option<Vec<i32>>> {
    let Some(Value::Array(ids)) = call.arguments().get(key) else {
        return Ok(None);
    };
    if ids.is_empty() {
        bail!("`{key}` is empty; give the ids to read, or leave it out for today's tasks");
    }
    ids.iter()
        .map(|id| {
            id.as_i64()
                .and_then(|id| i32::try_from(id).ok())
                .ok_or_else(|| anyhow::anyhow!("`{key}` holds {id}, which is not a task id"))
        })
        .collect::<Result<Vec<i32>>>()
        .map(Some)
}

fn date(call: &Call<'_>, key: &str) -> Result<Option<NaiveDate>> {
    let Some(text) = call.text(key) else {
        return Ok(None);
    };
    match NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        Ok(date) => Ok(Some(date)),
        Err(_) => bail!("`{key}` is a date, YYYY-MM-DD as 2026-10-21; got '{text}'"),
    }
}

/// A month, `YYYY-MM`, as its first day.
fn month(call: &Call<'_>, key: &str) -> Result<Option<NaiveDate>> {
    let Some(text) = call.text(key) else {
        return Ok(None);
    };
    match first_of(text) {
        Some(first) => Ok(Some(first)),
        None => bail!("`{key}` is a month, YYYY-MM as 2026-10; got '{text}'"),
    }
}

fn first_of(month: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the server answers to one request.
    fn answer(method: &str, params: Value) -> Value {
        // The tools are awaited on the runtime they find themselves in, as
        // the program's own is there when it serves.
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _inside = runtime.enter();
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        server(None, true).session().answer(&mut (), &request).expect("a request is answered")
    }

    fn listed() -> Vec<Value> {
        answer("tools/list", json!({}))["result"]["tools"].as_array().unwrap().clone()
    }

    /// Why a call was refused, in the words the model reads.
    fn refusal(tool: &str, arguments: Value) -> String {
        let response = answer("tools/call", json!({ "name": tool, "arguments": arguments }));
        assert_eq!(response["result"]["isError"], true, "{response}");
        response["result"]["content"][0]["text"].as_str().unwrap().to_string()
    }

    #[test]
    fn the_tools_are_declared_without_fault() {
        let faults = server(None, true).faults();
        assert!(faults.is_empty(), "{faults:#?}");
        for tool in listed() {
            assert!(
                tool["description"].as_str().is_some_and(|d| d.len() > 60),
                "{} needs a description a model can act on",
                tool["name"]
            );
        }
    }

    /// What a client asks before running: whether a tool writes, and whether
    /// what was there can be lost by it.
    #[test]
    fn every_tool_says_whether_it_writes() {
        let writes = [
            "add_task",
            "update_task",
            "start_pause",
            "end_pause",
            "add_pause",
            "note_day",
            "take_issue",
            "end_day",
        ];
        for tool in listed() {
            let name = tool["name"].as_str().unwrap();
            let hints = &tool["annotations"];
            assert_eq!(hints["readOnlyHint"], !writes.contains(&name), "{name}");
            if writes.contains(&name) {
                assert_eq!(hints["destructiveHint"], name != "add_task", "{name}");
            }
        }
    }

    #[test]
    fn a_server_that_only_reads_has_no_tool_that_writes_and_says_so() {
        let server = server(None, false);
        let mut session = server.session();
        let mut ask = |method: &str, params: Value| {
            let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
            session.answer(&mut (), &request).expect("a request is answered")
        };
        let opening = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        let said = ask("initialize", opening)["result"]["instructions"].as_str().unwrap().to_string();
        assert!(said.contains("Nothing here changes the record") && !said.contains("add_task"), "{said}");
        let tools = ask("tools/list", json!({}))["result"]["tools"].as_array().unwrap().clone();
        assert!(!tools.is_empty());
        for tool in &tools {
            assert_eq!(tool["annotations"]["readOnlyHint"], true, "{}", tool["name"]);
        }
        let refused = ask("tools/call", json!({ "name": "end_day", "arguments": {} }));
        assert!(refused.to_string().contains("end_day"), "{refused}");
        assert!(
            refused["result"]["content"][0]["text"].is_null() || refused["result"]["isError"] == true,
            "{refused}"
        );
    }

    #[test]
    fn only_the_tools_that_ask_a_server_say_they_reach_past_the_machine() {
        for tool in listed() {
            let name = tool["name"].as_str().unwrap();
            let reaches = matches!(name, "week" | "month" | "server_status" | "doctor" | "take_issue" | "end_day");
            assert_eq!(tool["annotations"]["openWorldHint"], reaches, "{name}");
        }
    }

    #[test]
    fn the_inbox_sorts_by_the_words_the_command_takes() {
        let tools = listed();
        let inbox = tools.iter().find(|tool| tool["name"] == "inbox").unwrap();
        assert_eq!(
            inbox["inputSchema"]["properties"]["sort"]["enum"],
            json!(["score", "priority", "new", "changed"])
        );
    }

    /// Ignored, `dat` would answer about today while the model believes it
    /// asked about another day.
    #[test]
    fn a_misspelt_argument_is_refused_rather_than_ignored() {
        let err = refusal("day", json!({ "dat": "2026-10-19" }));
        assert!(err.contains("`day` takes `date`") && err.contains("`dat`"), "{err}");
        let err = refusal("server_queue", json!({ "verbose": true }));
        assert!(err.contains("takes no arguments"), "{err}");
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_named() {
        for (tool, arguments, says) in [
            ("day", json!({ "date": "19.10.2026" }), "YYYY-MM-DD"),
            ("month", json!({ "month": "October" }), "YYYY-MM"),
            ("inbox", json!({ "all": "yes" }), "true or false"),
            ("inbox", json!({ "sort": "newest" }), "score, priority, new, changed"),
            ("tasks", json!({ "ids": [1, "two"] }), "a whole number"),
            ("tasks", json!({ "ids": [5_000_000_000_i64] }), "not a task id"),
            ("tasks", json!({ "ids": [] }), "is empty"),
            ("issue", json!({ "key": " " }), "as KA-12"),
        ] {
            let err = refusal(tool, arguments);
            assert!(err.contains(says), "{tool}: {err}");
        }
    }

    #[test]
    fn two_task_selectors_are_refused_rather_than_ranked() {
        let err = refusal("tasks", json!({ "all": true, "tag": "cli" }));
        assert!(err.contains("give one of"), "{err}");
    }

    #[test]
    fn a_month_is_read_as_its_first_day() {
        assert_eq!(first_of("2026-02").unwrap(), NaiveDate::from_ymd_opt(2026, 2, 1).unwrap());
    }
}
