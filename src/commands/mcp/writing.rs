//! The tools that write: a task, a pause, the end of a day.
//!
//! Each does what a command of the same meaning does, by the same code, and
//! answers with the record as it stands afterwards - the document the reading
//! tool gives - and with `done`, the line the command would have printed.
//!
//! What none of them does, an assistant cannot do here: nothing is removed,
//! no report is sent, and no issue is closed or commented on. ADR 0036.

use crate::commands::pauses::{self, DayPauses};
use crate::commands::task::{self, Changes, Entry};
use crate::commands::{end, pause};
use crate::db::{day_notes::DayNotes, tasks::Tasks};
use crate::libs::by_hand::{self, Taken, this_second};
use crate::libs::effort::{MAX_ESTIMATE, MAX_SPENT};
use crate::libs::jira_bridge::MoveOptions;
use crate::libs::toast_apply::{self, Applied};
use crate::libs::{
    json,
    messages::Message,
    report::DayReport,
    task::{Task, TaskFilter, collapse_whitespace, normalize_task_name},
};
use crate::msg_error_anyhow;
use anyhow::{Result, bail};
use lacodda_mcp::{Answer, Call, Tool};
use serde::Serialize;
use serde_json::{Value, json};

use super::{date_arg, day, flag_arg, names_arg, today};

pub(super) const INSTRUCTIONS: &str = " These write, and each does what the person asked for and no more: \
    `add_task` and `update_task`, `start_pause` and `end_pause`, `add_pause` for an absence nobody recorded, \
    `note_day`, `take_issue` and `end_day`. Work hours go to an employer: write what the person said, \
    never what you gather from the conversation, and ask when a time or a percentage was not said. Every \
    one answers with the record as it stands afterwards and with `done`, what was done in a line. Nothing \
    here removes anything, sends a report, or closes or comments on an issue; the kasl command line does that.";

/// The tools, in the order of a day.
pub(super) fn tools() -> Vec<Tool> {
    let completeness = |description: &str| json!({ "type": "integer", "minimum": 0, "maximum": 100, "description": description });
    let minutes = |most: u32, description: &str| json!({ "type": "integer", "minimum": 0, "maximum": most, "description": description });
    vec![
        Tool::adds("add_task", "Writes a task down today, as `kasl task add` does. To go on with a task of an earlier day give its id as `continues`: the name, the comment, the tags, the estimate and the issue go over, and that day keeps the progress it had. A task of this name that today has already is not added twice. Answers with the task, as `tasks` gives it.")
            .title("Add a task")
            .takes(json!({
                "name": text_arg("What the task is called; needed unless `continues` is given"),
                "completeness": completeness("How far it is, 0-100: 100 for one that is done, 0 for one only planned. Ask when it was not said"),
                "comment": text_arg("A comment to it"),
                "tags": names_arg("Its tags; ones there are not yet are made"),
                "continues": { "type": "integer", "description": "The id of a task of an earlier day that this one goes on with" },
                "estimate_minutes": minutes(MAX_ESTIMATE, "How long the person expects the whole task to take"),
                "spent_minutes": minutes(MAX_SPENT, "How long it took today, when the person said so"),
            }), &["completeness"]),
        Tool::changes("update_task", "Changes a task, as `kasl task edit` does: only what is given changes. A task written on an earlier day tells how far it was that day; to go on with it today call `add_task` with `continues` instead. Bringing a task to 100 leaves the issue it came from as it is. Answers with the task, as `tasks` gives it.")
            .title("Change a task")
            .takes(json!({
                "id": { "type": "integer", "description": "The task's id, from `tasks` or `day`" },
                "completeness": completeness("How far it is now, 0-100"),
                "name": text_arg("A new name"),
                "comment": text_arg("A new comment, in place of the one it has; an empty text takes it away"),
                "tags": names_arg("All of its tags, in place of the ones it has; an empty list takes them away"),
                "estimate_minutes": minutes(MAX_ESTIMATE, "How long the person expects the whole task to take; 0 takes it away"),
                "spent_minutes": minutes(MAX_SPENT, "How long it took on the day it was written, all told and not in addition; 0 takes it away"),
            }), &["id"]),
        Tool::changes("start_pause", "Starts a pause now, as `kasl pause` does. The pause lasts until the person is back at the keyboard, or until `end_pause`; with `hold` only until `end_pause`. A reason the config counts as work - a meeting - makes it time away that is work all the same. Called while a pause is on, it says anew why that one is on. Needs a day that has begun and is not over. Answers with today's pauses, as `pauses` gives them; the one going on is counted up to this moment.")
            .title("Start a pause")
            .takes(json!({
                "reason": text_arg("Why, in a word or a few, as the person put it: lunch, dentist, meeting"),
                "work": flag_arg("Count the time away as work, whatever the reason"),
                "hold": flag_arg("Last until `end_pause`, even while the keyboard is used"),
            }), &[]),
        Tool::changes("end_pause", "Ends the pause that is on, as `kasl resume` does. With none on, nothing changes and `done` says what the last one was. Answers with today's pauses, as `pauses` gives them.")
            .title("End the pause"),
        Tool::changes("add_pause", "Records an absence that is over and nobody recorded, as `kasl pauses add` does: with `start` the one that began then, without it the one that ended just now. Refused when it contradicts a pause on record. Answers with the day's pauses, as `pauses` gives them.")
            .title("Record an absence")
            .takes(json!({
                "minutes": { "type": "integer", "minimum": 1, "maximum": 1440, "description": "How long it lasted" },
                "start": { "type": "string", "description": "When it began, HH:MM; it ended just now when omitted" },
                "date": date_arg("The day it was on, YYYY-MM-DD; today when omitted"),
                "reason": text_arg("Why, in a word or a few, as the person put it: lunch, dentist, meeting"),
                "work": flag_arg("Count the absence as work, whatever the reason"),
            }), &["minutes"]),
        Tool::changes("note_day", "Writes the one line a day keeps about itself, over the one it had, as `kasl note` does: it goes into the day's report and the standup. Answers with the day, as `day` gives it.")
            .title("Note the day")
            .takes(json!({
                "text": text_arg("The note, in the person's words; an empty text takes the note away"),
                "date": date_arg("The day it is about, YYYY-MM-DD; today when omitted"),
            }), &["text"]),
        Tool::changes("take_issue", "Makes a task of an issue of the inbox, as `kasl inbox take` does, with the tags the inbox rules give it. Where the config says so (`inbox.start_on_take`) the issue is started in its tracker too, which others see. An issue that is a task already stays one. Answers with the issue's tasks, as `tasks` gives them.")
            .title("Take an issue")
            .takes(json!({ "key": { "type": "string", "description": "The issue key, as KA-12" } }), &["key"])
            .reaches_out(),
        Tool::changes("end_day", "Ends the workday, as `kasl end` does: today ends now, an earlier day at the last activity seen on it. Put the day's tasks right first: the plugins, and the team's server where one is connected, are given the day as it is then. The report is not sent: that is `kasl report --send`, for the person to run. Answers with the day, as `day` gives it.")
            .title("End the day")
            .takes(json!({ "date": date_arg("The day to end, YYYY-MM-DD, for one that was forgotten; today when omitted") }), &[])
            .reaches_out(),
    ]
}

fn text_arg(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

/// Whether a call is for one of these.
pub(super) fn is_one(name: &str) -> bool {
    tools().iter().any(|tool| tool.name() == name)
}

/// Does what one call asks for.
pub(super) async fn run(call: &Call<'_>) -> Result<Answer> {
    match call.name() {
        "add_task" => add_task(call),
        "update_task" => update_task(call),
        "start_pause" => {
            let taken = by_hand::take(this_second(), call.text("reason"), call.flag("work"), call.flag("hold"))?;
            let done = match &taken {
                Taken::Now(on) => format!("{} {}", pause::taken_line(&taken), pause::how_it_ends(on)),
                Taken::Restated(_) | Taken::Already(_) => pause::taken_line(&taken).to_string(),
            };
            answer(done, &DayPauses::read(today()?, None)?.to_json())
        }
        "end_pause" => {
            let back = by_hand::come_back(this_second())?;
            answer(pause::back_line(&back).to_string(), &DayPauses::read(today()?, None)?.to_json())
        }
        "add_pause" => add_pause(call),
        "note_day" => note_day(call),
        "take_issue" => take_issue(call).await,
        "end_day" => {
            let day = day(call)?;
            let done = end::close_unasked(day).await?;
            answer(done, &DayReport::read(day)?.to_json())
        }
        other => bail!("`{other}` is listed and not served, which is a defect in kasl"),
    }
}

/// The record as a reading tool gives it, and what was done to it.
fn answer(done: String, document: &impl Serialize) -> Result<Answer> {
    let mut document = serde_json::to_value(document)?;
    document["done"] = Value::String(done);
    Ok(Answer::Document(document))
}

fn add_task(call: &Call<'_>) -> Result<Answer> {
    let continues = id(call, "continues")?;
    let name = call.text("name").map(collapse_whitespace);
    if name.is_none() && continues.is_none() {
        bail!("`add_task` needs a `name`, or the id of an earlier task as `continues`");
    }
    // A call that is made again must not make the day longer by a task.
    if let Some(name) = &name {
        let wanted = normalize_task_name(name);
        let todays = Tasks::new()?.fetch(TaskFilter::Date(today()?))?;
        if let Some(there) = todays.iter().find(|task| normalize_task_name(&task.name) == wanted) {
            bail!(
                "today has '{}' already, id {} at {}%; `update_task` changes it",
                there.name,
                there.id.unwrap_or_default(),
                there.completeness.unwrap_or(100)
            );
        }
    }
    let task = task::write_down(Entry {
        name,
        comment: call.text("comment").map(str::to_string),
        completeness: percent(call).unwrap_or_default(),
        tags: tags(call),
        continues,
        estimate: length(call, "estimate_minutes"),
        spent: length(call, "spent_minutes"),
    })?;
    answer(format!("Added '{}'.", task.name), &json::Tasks::of(&[task]))
}

fn update_task(call: &Call<'_>) -> Result<Answer> {
    let Some(id) = id(call, "id")? else {
        bail!("`update_task` needs the task's `id`; `tasks` lists them");
    };
    // Given and empty is an answer here: the comment goes.
    let given = |key: &str| call.arguments().get(key).and_then(Value::as_str).map(str::to_string);
    let changes = Changes {
        name: given("name"),
        comment: given("comment"),
        completeness: percent(call),
        tags: tags(call),
        estimate: length(call, "estimate_minutes"),
        spent: length(call, "spent_minutes"),
    };
    if changes == Changes::default() {
        bail!("say what changes: `completeness`, `name`, `comment`, `tags`, `estimate_minutes` or `spent_minutes`");
    }
    let (before, after) = task::change(id, &changes)?;
    let mut done = format!("Changed '{}'.", after.name);
    if let Some(key) = task::finished_issue_key(&before, &after) {
        done = format!("{done} {key} is as it was: `kasl inbox close {key}` closes it.");
    }
    answer(done, &json::Tasks::of(&[after]))
}

fn add_pause(call: &Call<'_>) -> Result<Answer> {
    let day = day(call)?;
    let start = call.text("start").map(str::to_string);
    if start.is_none() && day != today()? {
        bail!("`start` is needed for a day that is not today: when on {day} the absence began, HH:MM");
    }
    let recorded = pauses::record(&pauses::AddArgs {
        start,
        minutes: call.count("minutes").and_then(|minutes| u32::try_from(minutes).ok()).unwrap_or_default(),
        date: day.to_string(),
        // Said by a person, however short it was.
        keep: true,
        reason: call.text("reason").map(str::to_string),
        work: call.flag("work"),
        from: None,
    })?;
    answer(recorded.line().to_string(), &DayPauses::read(day, None)?.to_json())
}

fn note_day(call: &Call<'_>) -> Result<Answer> {
    let day = day(call)?;
    let named = day.format("%B %-d, %Y").to_string();
    let notes = DayNotes::new()?;
    let done = match call.text("text").map(collapse_whitespace) {
        Some(note) => {
            notes.set(day, &note)?;
            Message::DayNoteKept { day: named, note }
        }
        None => match notes.clear(day)? {
            Some(note) => Message::DayNoteCleared { day: named, note },
            None => Message::DayNoteNone(named),
        },
    };
    answer(done.to_string(), &DayReport::read(day)?.to_json())
}

async fn take_issue(call: &Call<'_>) -> Result<Answer> {
    let Some(key) = call.text("key") else {
        bail!("`take_issue` needs a `key`, as KA-12; `inbox` lists them");
    };
    // As behind a toast's button, there is nobody to ask for a password or to
    // choose between two ways of starting an issue.
    let applied = toast_apply::take(key, &MoveOptions::unattended()).await?;
    if applied == Applied::NotFound {
        return Err(msg_error_anyhow!(Message::InboxNotFound(key.to_string())));
    }
    let tasks: Vec<Task> = Tasks::new()?.fetch(TaskFilter::ByIssueKey(key.to_string()))?;
    answer(format!("{}.", applied.summary(key)), &json::Tasks::of(&tasks))
}

/// The tags a call gives, an empty list among them: that one takes tags away.
fn tags(call: &Call<'_>) -> Option<Vec<String>> {
    call.arguments()
        .contains_key("tags")
        .then(|| call.texts("tags").into_iter().map(str::to_string).collect())
}

fn percent(call: &Call<'_>) -> Option<i32> {
    call.integer("completeness").and_then(|percent| i32::try_from(percent).ok())
}

fn length(call: &Call<'_>, key: &str) -> Option<u32> {
    call.integer(key).and_then(|minutes| u32::try_from(minutes).ok())
}

fn id(call: &Call<'_>, key: &str) -> Result<Option<i32>> {
    call.integer(key)
        .map(|id| i32::try_from(id).map_err(|_| anyhow::anyhow!("`{key}` is {id}, which is not a task id")))
        .transpose()
}
