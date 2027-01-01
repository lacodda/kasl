//! The documents `--json` prints: one contract for scripts, status bars and
//! the MCP server that reads the same functions.
//!
//! Rules every document keeps, so a reader learns them once:
//!
//! - The top level is an object, never a bare list, so a field can be added
//!   without breaking anyone who reads the ones already there.
//! - Every key is always present. A value that does not exist is `null`, an
//!   empty list is `[]` - a reader never has to tell "absent" from "missing".
//! - Moments are local time, `YYYY-MM-DDTHH:MM:SS` (see
//!   [`crate::libs::output::moment`]); dates are `YYYY-MM-DD`.
//! - Durations are whole seconds, in a field whose name ends in `_seconds`.
//! - Percentages are numbers from 0 to 100, rounded to one decimal.
//!
//! The shapes are built from the domain types here rather than derived on
//! them: a table can change shape without the contract noticing, and the
//! contract changes only on purpose - with its page in the docs.

use crate::db::inbox::{InboxItem, LeftReason};
use crate::libs::anon;
use crate::libs::output::moment;
use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use serde::Serialize;

/// A percentage rounded to one decimal, the precision kasl shows it at.
pub fn percent(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Whole seconds of a duration.
pub fn seconds(duration: &Duration) -> i64 {
    duration.num_seconds()
}

/// One task, as every listing of tasks prints it.
#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub id: Option<i32>,
    /// The first task of the chain this one continues across days (the table's
    /// `TASK ID`); the task's own id when it starts one.
    pub chain_id: Option<i32>,
    /// When the row was written, local time.
    pub created_at: Option<String>,
    pub name: String,
    pub comment: String,
    /// Progress from 0 to 100; a task with none recorded counts as done, as the table shows it.
    pub completeness: i32,
    pub tags: Vec<String>,
    /// The Jira issue the task was taken from.
    pub issue_key: Option<String>,
    /// How long the whole task was expected to take; `null` when nobody said.
    pub estimate_seconds: Option<i64>,
    /// How long it took on this day; `null` when nobody said.
    pub spent_seconds: Option<i64>,
}

impl From<&crate::libs::task::Task> for Task {
    fn from(task: &crate::libs::task::Task) -> Self {
        let task = anon::task(task);
        Task {
            id: task.id,
            chain_id: task.task_id,
            // Stored as `YYYY-MM-DD HH:MM:SS`; the contract spells moments with a `T`.
            created_at: task.timestamp.as_ref().map(|at| at.replacen(' ', "T", 1)),
            name: task.name.clone(),
            comment: task.comment.clone(),
            completeness: task.completeness.unwrap_or(100),
            tags: task.tags.iter().map(|tag| tag.name.clone()).collect(),
            issue_key: task.issue_key.clone(),
            estimate_seconds: task.estimate.map(|minutes| i64::from(minutes) * 60),
            spent_seconds: task.spent.map(|minutes| i64::from(minutes) * 60),
        }
    }
}

/// A list of tasks: `kasl task list`, `task show`.
#[derive(Debug, Serialize)]
pub struct Tasks {
    pub tasks: Vec<Task>,
}

impl Tasks {
    pub fn of(tasks: &[crate::libs::task::Task]) -> Self {
        Tasks {
            tasks: tasks.iter().map(Task::from).collect(),
        }
    }
}

/// One stretch of work between pauses.
#[derive(Debug, Serialize)]
pub struct Interval {
    #[serde(serialize_with = "moment::local")]
    pub start: NaiveDateTime,
    #[serde(serialize_with = "moment::local")]
    pub end: NaiveDateTime,
    pub seconds: i64,
}

impl From<&crate::libs::report::WorkInterval> for Interval {
    fn from(interval: &crate::libs::report::WorkInterval) -> Self {
        Interval {
            start: interval.start,
            end: interval.end,
            seconds: seconds(&interval.duration),
        }
    }
}

/// When a workday began and, once it has, ended.
#[derive(Debug, Serialize)]
pub struct Workday {
    #[serde(serialize_with = "moment::local")]
    pub start: NaiveDateTime,
    #[serde(serialize_with = "moment::local_opt")]
    pub end: Option<NaiveDateTime>,
}

/// Short intervals left out of a report, and how much time they held.
#[derive(Debug, Default, Serialize)]
pub struct Dropped {
    pub count: usize,
    pub seconds: i64,
}

/// The inbox at a glance: what is waiting, what is new, what is in hand.
#[derive(Debug, Default, Serialize)]
pub struct InboxCounts {
    pub total: i64,
    pub fresh: i64,
    pub taken: i64,
}

impl From<crate::db::inbox::InboxCounts> for InboxCounts {
    fn from(counts: crate::db::inbox::InboxCounts) -> Self {
        InboxCounts {
            total: counts.total,
            fresh: counts.fresh,
            taken: counts.taken,
        }
    }
}

/// One day: `kasl report`.
#[derive(Debug, Serialize)]
pub struct Day {
    pub date: NaiveDate,
    /// `null` for a day nothing was recorded on.
    pub workday: Option<Workday>,
    /// The intervals the report counts, short ones already left out.
    pub intervals: Vec<Interval>,
    /// The sum of `intervals`.
    pub work_seconds: i64,
    pub productivity: Option<f64>,
    /// Whether productivity is below the configured minimum - the gate `report --send` enforces.
    pub below_threshold: bool,
    /// The short intervals `intervals` leaves out.
    pub dropped: Dropped,
    pub tasks: Vec<Task>,
    pub inbox: InboxCounts,
    /// The tracker the day was imported from - `toggl` or `clockify` - or
    /// `null` for a day kasl recorded itself.
    pub imported_from: Option<&'static str>,
    /// The time away somebody gave a reason for, by reason, longest first.
    pub away: Vec<Away>,
    /// What `kasl note` was told of the day.
    pub note: Option<String>,
}

/// The time one reason took on a day.
#[derive(Debug, Serialize)]
pub struct Away {
    /// `null` for time marked as work with no reason given.
    pub reason: Option<String>,
    /// Counted as work: `work_seconds` holds it.
    pub work: bool,
    pub seconds: i64,
}

/// Where today stands right now: `kasl status`.
#[derive(Debug, Serialize)]
pub struct Status {
    pub date: NaiveDate,
    /// `null` until the watcher has opened today's workday.
    pub workday: Option<Workday>,
    /// Today's work so far, as `kasl report` counts it.
    pub work_seconds: i64,
    /// Whether a watcher is running; without one nothing is being recorded.
    pub watcher: bool,
    /// What the watcher sees: `working`, `paused` or `idle`, in the words the
    /// server pulse uses; `null` when no watcher runs.
    pub state: Option<&'static str>,
    /// When the pause began, while `state` is `paused`; `null` otherwise.
    #[serde(serialize_with = "moment::local_opt")]
    pub paused_since: Option<NaiveDateTime>,
    /// The pause taken with `kasl pause` that is on, watched or not; `null`
    /// otherwise. A meeting is here while `state` says `working`.
    pub by_hand: Option<ByHand>,
    /// `vacation`, `sick` or `day_off` when today was taken off with
    /// `kasl day off`; `null` otherwise.
    pub day_off: Option<&'static str>,
    pub inbox: InboxCounts,
    /// The line `kasl status` prints; `""` when there is nothing to say.
    pub line: String,
}

/// A pause taken with `kasl pause`, while it lasts.
#[derive(Debug, Serialize)]
pub struct ByHand {
    #[serde(serialize_with = "moment::local")]
    pub since: NaiveDateTime,
    pub reason: Option<String>,
    /// Time away that counts as work.
    pub work: bool,
    /// Lasts until `kasl resume`, keyboard or not.
    pub hold: bool,
}

/// A year of `kasl calendar`.
#[derive(Debug, Serialize)]
pub struct Calendar {
    pub year: i32,
    /// The dates that are not what their weekday says.
    pub days: Vec<CalendarDay>,
    /// The days taken off.
    pub days_off: Vec<CalendarDay>,
    /// The days that ask for work.
    pub working_days: usize,
    /// The hours all of them ask for.
    pub norm_seconds: i64,
}

/// One date of a calendar.
#[derive(Debug, Serialize)]
pub struct CalendarDay {
    pub date: NaiveDate,
    /// `holiday`, `short_day` or `working_weekend`; of a day off, `vacation`,
    /// `sick` or `day_off`.
    pub kind: &'static str,
    /// The holiday's name, or what was said when the day was taken off.
    pub note: Option<String>,
}

/// One day of a summary, a month's or a week's.
#[derive(Debug, Serialize)]
pub struct SummaryDay {
    pub date: NaiveDate,
    /// `work`; `vacation`, `sick` or `day_off` for a day taken off; `holiday`;
    /// `rest_day` for one the reporting API named.
    pub kind: &'static str,
    /// The holiday's name, or what was said when the day was taken off.
    pub note: Option<String>,
    /// The day's work time as `kasl report` counts it: the `work_seconds` of its [`Day`].
    pub work_seconds: i64,
    pub productivity: f64,
    /// A company rest day counted as a full day, not a recorded one.
    pub rest_day: bool,
}

/// A morning: `kasl morning`.
#[derive(Debug, Serialize)]
pub struct Morning {
    pub date: NaiveDate,
    /// What today is: `work`; `vacation`, `sick` or `day_off` for a day taken
    /// off; `holiday`, `short_day` or `working_weekend` from the calendar.
    pub kind: &'static str,
    /// The hours asked of today.
    pub norm_seconds: i64,
    /// The last day worked before today; `null` at the beginning of the record.
    pub last_day: Option<LastDay>,
    /// The tasks under 100%, the latest touched first.
    pub open_tasks: Vec<Task>,
    pub inbox: InboxNews,
    pub week: Week,
}

/// How the last day worked was left.
#[derive(Debug, Serialize)]
pub struct LastDay {
    #[serde(flatten)]
    pub day: Day,
    /// The end on record, or the last activity seen on a day nobody closed.
    #[serde(serialize_with = "moment::local")]
    pub ended_at: NaiveDateTime,
    /// Whether the end is on record.
    pub closed: bool,
    /// Whether the report has somewhere to go, and no channel has taken it.
    pub report_owed: bool,
    /// Set when the report was sent and SiServer could not be reached: it
    /// goes by itself, unless it `needs_you`.
    pub report_waits: Option<ReportWaits>,
}

/// A report on its way to SiServer.
#[derive(Debug, Serialize)]
pub struct ReportWaits {
    #[serde(serialize_with = "moment::local")]
    pub since: NaiveDateTime,
    pub because: String,
    /// Whether it waits for a person rather than for the network.
    pub needs_you: bool,
}

/// What the inbox did since the last day worked ended.
#[derive(Debug, Serialize)]
pub struct InboxNews {
    #[serde(serialize_with = "moment::local")]
    pub since: NaiveDateTime,
    /// How many issues the inbox holds now.
    pub total: i64,
    /// Seen for the first time.
    pub new: Vec<Issue>,
    /// Snoozed, and due again.
    pub back: Vec<Issue>,
    /// Changed in the tracker.
    pub changed: Vec<Issue>,
    /// Taken as tasks, and no longer in the inbox.
    pub left: Vec<Issue>,
}

/// A month: `kasl sum`.
#[derive(Debug, Serialize)]
pub struct Month {
    /// `YYYY-MM`.
    pub month: String,
    pub days: Vec<SummaryDay>,
    pub total_seconds: i64,
    pub average_seconds: i64,
    /// The average over recorded days; `null` while there are none.
    pub productivity: Option<f64>,
    /// The hours the calendar asks for in the whole month.
    pub norm_seconds: i64,
    /// The hours of the days before today less what those days asked for.
    pub balance_seconds: i64,
}

/// One day of a week: the summary's day, and what the week looks at besides.
#[derive(Debug, Serialize)]
pub struct WeekDay {
    #[serde(flatten)]
    pub day: SummaryDay,
    /// The longest stretch without a break - five minutes away, or a pause
    /// recorded by hand; `null` for a rest day.
    pub longest_stretch_seconds: Option<i64>,
    /// Tasks written on the day.
    pub tasks: usize,
}

/// A week, Monday to Sunday: `kasl week`.
#[derive(Debug, Serialize)]
pub struct Week {
    /// The ISO week, `YYYY-Www`.
    pub week: String,
    /// The Monday.
    pub from: NaiveDate,
    /// The Sunday.
    pub to: NaiveDate,
    pub days: Vec<WeekDay>,
    pub total_seconds: i64,
    pub average_seconds: i64,
    /// The average over recorded days; `null` while there are none.
    pub productivity: Option<f64>,
    /// The hours the calendar asks for in the whole week.
    pub norm_seconds: i64,
    /// The hours of the days before today less what those days asked for.
    pub balance_seconds: i64,
    /// The recorded days alone, without the rest days `total_seconds` counts.
    pub worked_seconds: i64,
    /// Tasks of the week; one carried from day to day counts once.
    pub tasks: usize,
    /// Those of them that are done by the end of it.
    pub tasks_done: usize,
    /// The stretches of more than three hours without a break.
    pub long_stretches: Vec<Interval>,
}

/// One pause.
#[derive(Debug, Serialize)]
pub struct Pause {
    pub id: i32,
    #[serde(serialize_with = "moment::local")]
    pub start: NaiveDateTime,
    /// `null` while the pause is still running.
    #[serde(serialize_with = "moment::local_opt")]
    pub end: Option<NaiveDateTime>,
    pub seconds: Option<i64>,
    /// Recorded by hand (`kasl pause`, `pauses add`), and exempt from filtering and merging.
    pub kept: bool,
    /// Why, in the words it was recorded with.
    pub reason: Option<String>,
    /// Time away that counts as work: listed, and in no total of pauses.
    pub work: bool,
    /// The product that recorded it (`pauses add --from`).
    pub from: Option<String>,
    /// The watcher found the screen locked during it.
    pub locked: bool,
}

impl From<&crate::libs::pause::Pause> for Pause {
    fn from(pause: &crate::libs::pause::Pause) -> Self {
        let pause = anon::pause(pause);
        Pause {
            id: pause.id,
            start: pause.start,
            end: pause.end,
            seconds: pause.duration.as_ref().map(seconds),
            kept: pause.protected,
            reason: pause.reason.clone(),
            work: pause.work,
            from: pause.source.clone().filter(|_| !pause.locked()),
            locked: pause.locked(),
        }
    }
}

/// A day's pauses: `kasl pauses list`.
#[derive(Debug, Serialize)]
pub struct Pauses {
    pub date: NaiveDate,
    /// The shortest pause listed; shorter ones are left out unless kept.
    pub min_minutes: u64,
    pub pauses: Vec<Pause>,
    /// What they take off the day; the ones that count as work take nothing.
    pub total_seconds: i64,
}

/// One removed row: a task, a pause, a tag or a template.
#[derive(Debug, Serialize)]
pub struct RemovedItem {
    /// The row's id; after `kasl undo`, the id it came back under.
    pub id: i64,
    /// The id it had when removed, when it came back under another.
    pub renumbered_from: Option<i64>,
    /// A task's, tag's or template's name; a pause's hours, `13:00-13:45`.
    pub label: String,
    /// The day a task or a pause belongs to.
    pub date: Option<NaiveDate>,
}

/// What one remove command took away.
#[derive(Debug, Serialize)]
pub struct Removal {
    /// `task`, `pause`, `tag` or `template`.
    pub kind: &'static str,
    /// The command that removed them, without the program name.
    pub command: &'static str,
    #[serde(serialize_with = "moment::local")]
    pub removed_at: NaiveDateTime,
    pub items: Vec<RemovedItem>,
}

impl From<&crate::db::trash::Removal> for Removal {
    fn from(removal: &crate::db::trash::Removal) -> Self {
        Removal {
            kind: removal.kind.name(),
            command: removal.kind.command(),
            removed_at: removal.removed_at.with_timezone(&Local).naive_local(),
            items: removal
                .items
                .iter()
                .map(|item| RemovedItem {
                    id: item.id,
                    renumbered_from: item.renumbered_from,
                    label: item.label.clone(),
                    date: item.date,
                })
                .collect(),
        }
    }
}

/// What `kasl undo` put back.
#[derive(Debug, Serialize)]
pub struct Undo {
    /// The removal that was undone; `null` when there was none.
    pub restored: Option<Removal>,
    /// The days queued for the team's kasl-server because of it.
    pub queued: Vec<NaiveDate>,
}

/// What can still be put back: `kasl undo --list`, the latest removal first.
#[derive(Debug, Serialize)]
pub struct Trash {
    /// How many days a removal is kept.
    pub kept_days: i64,
    pub removals: Vec<Removal>,
}

/// One copy of the database.
#[derive(Debug, Serialize)]
pub struct BackupCopy {
    /// What `kasl restore` takes for it.
    pub name: String,
    pub path: String,
    #[serde(serialize_with = "moment::local")]
    pub taken_at: NaiveDateTime,
    /// What it was made for: `kept`, `before_upgrade`, `before_restore` or
    /// `damaged`.
    pub reason: &'static str,
    pub schema: u32,
    pub size_bytes: u64,
    /// How many workdays are in it; `null`, as the two after it, when the file
    /// does not read.
    pub days: Option<u32>,
    pub last_day: Option<NaiveDate>,
    pub tasks: Option<u32>,
}

impl BackupCopy {
    pub fn new(copy: &crate::libs::copies::Copy, holds: Option<&crate::libs::copies::Holds>) -> Self {
        BackupCopy {
            name: copy.stamp(),
            path: copy.path.display().to_string(),
            taken_at: copy.taken_at.with_timezone(&Local).naive_local(),
            reason: copy.why.as_str(),
            schema: copy.schema,
            size_bytes: copy.bytes,
            days: holds.map(|holds| holds.days),
            last_day: holds.and_then(|holds| holds.last_day),
            tasks: holds.map(|holds| holds.tasks),
        }
    }
}

/// The copies of the database, the newest first: `kasl backup --list` and
/// `kasl restore` with no copy named.
#[derive(Debug, Serialize)]
pub struct Backups {
    pub folder: String,
    /// `backup.folder` of the config.
    pub second_folder: Option<String>,
    pub copies: Vec<BackupCopy>,
}

/// The copy `kasl backup` took.
#[derive(Debug, Serialize)]
pub struct Backup {
    pub taken: BackupCopy,
    /// The second folder, when the config names one.
    pub second: Option<SecondCopy>,
    /// The names of the files that had their time and were removed.
    pub removed: Vec<String>,
}

/// Whether the second folder got the copy.
#[derive(Debug, Serialize)]
pub struct SecondCopy {
    pub folder: String,
    /// Why it did not; `null` when it did.
    pub error: Option<String>,
}

/// What `kasl restore COPY` did, or with `--check` found.
#[derive(Debug, Serialize)]
pub struct Restore {
    pub copy: BackupCopy,
    /// `false` for `--check`, which changes nothing.
    pub restored: bool,
    /// The database as it was before.
    pub kept: Option<BackupCopy>,
}

/// One tag.
#[derive(Debug, Serialize)]
pub struct Tag {
    pub id: Option<i32>,
    pub name: String,
    pub color: Option<String>,
}

impl From<&crate::db::tags::Tag> for Tag {
    fn from(tag: &crate::db::tags::Tag) -> Self {
        let tag = anon::tag(tag);
        Tag {
            id: tag.id,
            name: tag.name.clone(),
            color: tag.color.clone(),
        }
    }
}

/// Every tag: `kasl tag list`.
#[derive(Debug, Serialize)]
pub struct Tags {
    pub tags: Vec<Tag>,
}

/// A tag and the tasks carrying it: `kasl tag show`.
#[derive(Debug, Serialize)]
pub struct TagTasks {
    pub tag: Tag,
    pub tasks: Vec<Task>,
}

/// One template.
#[derive(Debug, Serialize)]
pub struct Template {
    pub name: String,
    pub task_name: String,
    pub comment: String,
    pub completeness: i32,
}

impl From<&crate::db::templates::TaskTemplate> for Template {
    fn from(template: &crate::db::templates::TaskTemplate) -> Self {
        let template = anon::template(template);
        Template {
            name: template.name.clone(),
            task_name: template.task_name.clone(),
            comment: template.comment.clone(),
            completeness: template.completeness,
        }
    }
}

/// One template: `kasl template show`.
#[derive(Debug, Serialize)]
pub struct TemplateShown {
    pub template: Template,
}

/// A list of templates: `kasl template list`, `search`.
#[derive(Debug, Serialize)]
pub struct Templates {
    pub templates: Vec<Template>,
}

impl Templates {
    pub fn of(templates: &[crate::db::templates::TaskTemplate]) -> Self {
        Templates {
            templates: templates.iter().map(Template::from).collect(),
        }
    }
}

/// One inbox issue.
///
/// The fields rigger reads (`key`, `summary`, `status`, `priority`, `score`,
/// `url`, `first_seen`, `taken_at`, `pinned`, `snoozed_until`, `gone_at`) are
/// the floor; the rest is what `kasl inbox show` prints.
#[derive(Debug, Serialize)]
pub struct Issue {
    pub key: String,
    pub summary: String,
    /// The status's name; `null` until kasl has learnt the name for its id.
    pub status: Option<String>,
    pub status_id: Option<String>,
    pub priority: Option<String>,
    /// The ranking field's value (e.g. Scoring), when one is configured.
    pub score: Option<f64>,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
    pub project: Option<String>,
    /// Where it came from: `jira`, or the name of the plugin that listed it.
    pub source: String,
    pub url: String,
    pub pinned: bool,
    pub dismissed: bool,
    /// The rule behind the pin or the dismissal; `null` when a hand set it, or nothing did.
    pub ruled_by: Option<String>,
    /// The freshness mark the list shows: `NEW`, `gone`, `status→In Progress`.
    pub badge: Option<String>,
    #[serde(serialize_with = "moment::local")]
    pub first_seen: NaiveDateTime,
    #[serde(serialize_with = "moment::local")]
    pub last_seen: NaiveDateTime,
    #[serde(serialize_with = "moment::local_opt")]
    pub changed_at: Option<NaiveDateTime>,
    #[serde(serialize_with = "moment::local_opt")]
    pub taken_at: Option<NaiveDateTime>,
    #[serde(serialize_with = "moment::local_opt")]
    pub snoozed_until: Option<NaiveDateTime>,
    #[serde(serialize_with = "moment::local_opt")]
    pub gone_at: Option<NaiveDateTime>,
    /// Why a gone issue left: `resolved` or `moved`; `null` while present or not yet known.
    pub left: Option<&'static str>,
    /// The resolution Jira gave, when the issue left resolved.
    pub resolution: Option<String>,
}

impl Issue {
    /// The issue as it reads at `now` (the badge depends on it).
    pub fn at(item: &InboxItem, now: NaiveDateTime) -> Self {
        let item = anon::issue(item);
        Issue {
            key: item.issue_key.clone(),
            summary: item.summary.clone(),
            status: Some(item.status_name.clone()).filter(|name| !name.is_empty()),
            status_id: item.status_id.clone(),
            priority: item.priority.clone(),
            score: item.sort_value,
            issue_type: item.issue_type.clone(),
            project: item.project.clone(),
            source: item.source.clone(),
            url: item.url.clone(),
            pinned: item.pinned,
            dismissed: item.dismissed,
            ruled_by: item.ruled_by.clone(),
            badge: item.badge(now),
            first_seen: item.first_seen,
            last_seen: item.last_seen,
            changed_at: item.changed_at,
            taken_at: item.taken_at,
            snoozed_until: item.snoozed_until,
            gone_at: item.gone_at,
            left: item.left_reason.map(|reason| match reason {
                LeftReason::Resolved => "resolved",
                LeftReason::Moved => "moved",
            }),
            resolution: item.resolution.clone(),
        }
    }

    /// The issue as it reads now.
    pub fn now(item: &InboxItem) -> Self {
        Self::at(item, Local::now().naive_local())
    }
}

/// One plugin as `kasl plugin list` shows it.
#[derive(Debug, Serialize)]
pub struct PluginShown {
    /// What kasl calls it: `gitlab` for `kasl-plugin-gitlab`.
    pub name: String,
    pub executable: String,
    pub path: String,
    /// `ready`, `needs_setup` (a required setting has no value) or `unusable`.
    pub state: &'static str,
    /// Why it cannot be used; `null` when it can.
    pub problem: Option<String>,
    /// The required settings without a value, by key.
    pub missing: Vec<String>,
    /// What the plugin said about itself; `null` when it could not say.
    pub manifest: Option<crate::libs::plugin::manifest::Manifest>,
}

impl From<&crate::libs::plugin::Plugin> for PluginShown {
    fn from(plugin: &crate::libs::plugin::Plugin) -> Self {
        let state = if !plugin.usable() {
            "unusable"
        } else if plugin.ready() {
            "ready"
        } else {
            "needs_setup"
        };
        PluginShown {
            name: plugin.name.clone(),
            executable: plugin.executable.clone(),
            path: plugin.path.display().to_string(),
            state,
            problem: plugin.problem.clone(),
            missing: plugin.missing.clone(),
            manifest: plugin.manifest.clone(),
        }
    }
}

/// The plugins installed: `kasl plugin list`.
#[derive(Debug, Serialize)]
pub struct PluginList {
    /// kasl's own plugins directory, searched before `PATH`.
    pub directory: String,
    pub plugins: Vec<PluginShown>,
}

/// What a plugin's command answered: `kasl plugin run`.
#[derive(Debug, Serialize)]
pub struct PluginRun {
    pub plugin: String,
    pub command: String,
    /// The plugin's reply, as it printed it.
    pub reply: serde_json::Map<String, serde_json::Value>,
}

/// The inbox, cut and ordered as asked: `kasl inbox list`.
#[derive(Debug, Serialize)]
pub struct InboxList {
    /// In the order the list shows them.
    pub issues: Vec<Issue>,
    /// How many issues the inbox holds before the filter and the limit; a
    /// shorter `issues` is a slice of this many.
    pub total: usize,
    /// The filter in words, as the list's header says it; `[]` for the whole inbox.
    pub filter: Vec<String>,
}

/// One line of where an issue's place comes from.
#[derive(Debug, Serialize)]
pub struct Reason {
    pub what: String,
    pub value: String,
    pub because: String,
}

impl From<&crate::libs::inbox_filter::Reason> for Reason {
    fn from(reason: &crate::libs::inbox_filter::Reason) -> Self {
        Reason {
            what: reason.what.to_string(),
            value: reason.value.clone(),
            because: reason.because.clone(),
        }
    }
}

/// One issue in full: `kasl inbox show`.
#[derive(Debug, Serialize)]
pub struct IssueShown {
    pub issue: Issue,
    /// Where its place in the list comes from, with `--why`; `null` without it.
    pub why: Option<Vec<Reason>>,
}

/// One inbox rule and where it stands.
#[derive(Debug, Serialize)]
pub struct Rule {
    /// Position in `inbox.rules`, counting from 1.
    pub number: usize,
    pub name: Option<String>,
    /// The conditions, in the list's filter words.
    pub when: String,
    /// The actions.
    pub then: String,
    /// What it matches in the inbox now, in words.
    pub matches: String,
    /// Matching issues its pin or dismissal has not reached - what `--apply` would change.
    pub waiting: usize,
}

impl From<&crate::libs::inbox_rules::RuleStanding> for Rule {
    fn from(standing: &crate::libs::inbox_rules::RuleStanding) -> Self {
        Rule {
            number: standing.number,
            name: standing.name.clone(),
            when: standing.when.clone(),
            then: standing.then.clone(),
            matches: standing.now.clone(),
            waiting: standing.waiting,
        }
    }
}

/// A rule kasl could not read, and why.
#[derive(Debug, Serialize)]
pub struct RuleSkipped {
    pub number: usize,
    pub reason: String,
}

/// What the rules did to one issue.
#[derive(Debug, Serialize)]
pub struct RuleActed {
    pub key: String,
    /// The rule that pinned it.
    pub pinned: Option<String>,
    /// The rule that dismissed it.
    pub dismissed: Option<String>,
    /// The rule that asks for an urgent toast about it.
    pub urgent: Option<String>,
    /// Whether an urgent rule woke it from a snooze.
    pub woke: bool,
}

impl From<&crate::libs::inbox_rules::Ruled> for RuleActed {
    fn from(ruled: &crate::libs::inbox_rules::Ruled) -> Self {
        RuleActed {
            key: ruled.issue_key.clone(),
            pinned: ruled.pinned.clone(),
            dismissed: ruled.dismissed.clone(),
            urgent: ruled.urgent.clone(),
            woke: ruled.woke,
        }
    }
}

/// The inbox rules: `kasl inbox rules`.
#[derive(Debug, Serialize)]
pub struct Rules {
    pub rules: Vec<Rule>,
    pub skipped: Vec<RuleSkipped>,
    /// What `--apply` changed; `null` for a dry run.
    pub applied: Option<Vec<RuleActed>>,
}

/// One day the server is still owed.
#[derive(Debug, Serialize)]
pub struct OwedDay {
    pub date: NaiveDate,
    #[serde(serialize_with = "moment::local")]
    pub queued_at: NaiveDateTime,
    pub attempts: i32,
    #[serde(serialize_with = "moment::local_opt")]
    pub last_attempt_at: Option<NaiveDateTime>,
    pub last_error: Option<String>,
}

impl From<&crate::db::server_outbox::OwedDay> for OwedDay {
    fn from(day: &crate::db::server_outbox::OwedDay) -> Self {
        OwedDay {
            date: day.date,
            queued_at: day.queued_at,
            attempts: day.attempts,
            last_attempt_at: day.last_attempt_at,
            last_error: day.last_error.clone(),
        }
    }
}

/// The days waiting to reach the server: `kasl server queue`.
#[derive(Debug, Serialize)]
pub struct Queue {
    pub days: Vec<OwedDay>,
}

/// How the pulse is going, from what the watcher last recorded.
#[derive(Debug, Serialize)]
pub struct Pulse {
    pub enabled: bool,
    /// When a pulse last arrived.
    #[serde(serialize_with = "moment::utc_opt")]
    pub sent_at: Option<chrono::DateTime<chrono::Utc>>,
    /// What that pulse said: `working`, `paused`, `idle`.
    pub state: Option<&'static str>,
    /// When the watcher last tried, whatever came of it.
    #[serde(serialize_with = "moment::utc_opt")]
    pub attempted_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Why the last try did not arrive; `null` when it did.
    pub error: Option<String>,
    /// What `server status` warns about, in its words: failing, silent, shown offline, clock skew.
    pub warnings: Vec<String>,
}

/// How finished days go to the server: `kasl server days`.
#[derive(Debug, Default, Serialize)]
pub struct ServerDays {
    /// Whether each day goes by itself once it is over.
    pub by_themselves: bool,
    /// The first day that does; `null` when none does.
    pub from: Option<NaiveDate>,
    /// The last day the server took, and when.
    pub last: Option<TakenDay>,
    /// How many are still to go: `kasl server queue` names them.
    pub waiting: usize,
    /// Why the last of them did not go.
    pub waiting_because: Option<String>,
    /// The ones the server would not take as they are.
    pub refused: Vec<RefusedDay>,
}

/// A day the server took.
#[derive(Debug, Serialize)]
pub struct TakenDay {
    pub date: NaiveDate,
    #[serde(serialize_with = "moment::local")]
    pub at: NaiveDateTime,
}

/// A day the server would not take, and its reason.
#[derive(Debug, Serialize)]
pub struct RefusedDay {
    pub date: NaiveDate,
    pub reason: String,
}

impl From<crate::libs::day_courier::Standing> for ServerDays {
    fn from(standing: crate::libs::day_courier::Standing) -> Self {
        ServerDays {
            by_themselves: standing.from.is_some(),
            from: standing.from,
            last: standing.last.map(|last| TakenDay {
                date: last.date,
                at: last.answered_at,
            }),
            waiting: standing.waiting,
            waiting_because: standing.waiting_because,
            refused: standing
                .refused
                .into_iter()
                .map(|day| RefusedDay {
                    date: day.date,
                    reason: day.refused.unwrap_or_default(),
                })
                .collect(),
        }
    }
}

/// The connection to a kasl-server: `kasl server status`.
///
/// Fields the checks did not reach are `null`: no token means the server was
/// never asked, an unreachable server means nobody was identified.
#[derive(Debug, Serialize)]
pub struct ServerStatus {
    pub connected: bool,
    pub url: Option<String>,
    /// Whether the agent token is in the OS keyring.
    pub token: Option<bool>,
    /// Whether the server answered its health check.
    pub reachable: Option<bool>,
    pub server_version: Option<String>,
    pub api_version: Option<String>,
    /// Whose token it is, by the server's account.
    pub user: Option<String>,
    pub agent: Option<String>,
    /// How much the server keeps of a day: `full`, `moderate` or `coarse`;
    /// `null` when it did not say.
    pub privacy_level: Option<String>,
    /// The first check that failed, in its words.
    pub problem: Option<String>,
    /// How far this machine's clock is from the server's, positive when this
    /// machine is ahead; `null` when the server was not reached or sent no date.
    pub clock_skew_seconds: Option<i64>,
    /// How finished days go; `null` when not connected.
    pub days: Option<ServerDays>,
    /// `null` when not connected.
    pub pulse: Option<Pulse>,
}

/// One line of `kasl doctor`.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorCheck {
    /// The part of the checklist: `watcher`, `database`, `config`, `jira`,
    /// `si`, `server`, `plugins`.
    pub section: &'static str,
    /// What was checked, as a stable word for scripts: `running`,
    /// `autostart`, `crashes`, `integrity`, `sign_in`, `clock`, ...
    pub check: &'static str,
    /// `ok`, `info`, `warning` or `problem`.
    pub state: &'static str,
    pub message: String,
    /// More than the line holds: a crash's last words, every problem in the config.
    pub detail: Option<String>,
    /// What to run, or what to change.
    pub fix: Option<String>,
    /// What `kasl doctor --fix` does about it, as a stable word:
    /// `start_watcher`, `enable_autostart`, `close_pauses`, `vacuum`,
    /// `reindex`, `save_config`, `sign_in`, `flush_queue`, `set_up_plugin`;
    /// `null` when it is not kasl's to do.
    pub repair: Option<&'static str>,
}

/// One repair `kasl doctor --fix` made.
#[derive(Debug, Clone, Serialize)]
pub struct DoctorRepair {
    /// The line that asked for it: its `section` and `check`.
    pub section: &'static str,
    pub check: &'static str,
    /// The repair, as `DoctorCheck::repair` names it.
    pub repair: &'static str,
    /// `fixed`, `skipped` (it needs a terminal to ask in) or `failed`.
    pub outcome: &'static str,
    pub message: String,
}

/// Whether this machine's kasl is in working order: `kasl doctor`.
#[derive(Debug, Clone, Serialize)]
pub struct Doctor {
    pub version: String,
    pub data_dir: String,
    /// Lines that are a problem; the exit code is 1 when there is any.
    pub problems: usize,
    pub warnings: usize,
    pub checks: Vec<DoctorCheck>,
    /// What `--fix` did, before the checks were taken again; `[]` without it.
    pub repairs: Vec<DoctorRepair>,
}

/// One kind of data the server stores.
#[derive(Debug, Serialize)]
pub struct Stored {
    pub what: String,
    pub detail: String,
}

/// What the connected server stores about this person: `kasl server manifest`.
#[derive(Debug, Serialize)]
pub struct Manifest {
    pub level: String,
    pub summary: String,
    pub stored: Vec<Stored>,
    pub never_collected: Vec<String>,
    pub visible_to: Vec<String>,
    /// Who can see this person's pay, by name and role; `null` when the
    /// server is too old to say, `[]` when nobody but the person can.
    pub pay_visible_to: Option<Vec<String>>,
    /// Where the server sends things about this person; `null` when the
    /// server is too old to say, `[]` when it says nothing leaves.
    pub sent_elsewhere: Option<Vec<SentElsewhere>>,
    /// Which dashboard tools read people's hours from the server; `null`
    /// when the server is too old to say, `[]` when none does.
    pub read_elsewhere: Option<Vec<ReadElsewhere>>,
    pub retention: String,
    pub on_change: String,
    #[serde(serialize_with = "moment::utc_opt")]
    pub updated_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// One place the server sends things about people.
#[derive(Debug, Serialize)]
pub struct SentElsewhere {
    pub to: String,
    pub about: String,
    pub what: Vec<String>,
}

/// One dashboard tool reading people's hours from the server.
#[derive(Debug, Serialize)]
pub struct ReadElsewhere {
    pub through: String,
    pub by: String,
    pub about: String,
    pub what: Vec<String>,
}

impl From<crate::api::kasl_server::PrivacyManifest> for Manifest {
    fn from(manifest: crate::api::kasl_server::PrivacyManifest) -> Self {
        Manifest {
            level: manifest.level,
            summary: manifest.summary,
            stored: manifest
                .stored
                .into_iter()
                .map(|stored| Stored {
                    what: stored.what,
                    detail: stored.detail,
                })
                .collect(),
            never_collected: manifest.never_collected,
            visible_to: manifest.visible_to,
            pay_visible_to: manifest.pay_visible_to,
            sent_elsewhere: manifest.sent_elsewhere.map(|places| {
                places
                    .into_iter()
                    .map(|place| SentElsewhere {
                        to: place.to,
                        about: place.about,
                        what: place.what,
                    })
                    .collect()
            }),
            read_elsewhere: manifest.read_elsewhere.map(|readers| {
                readers
                    .into_iter()
                    .map(|reader| ReadElsewhere {
                        through: reader.through,
                        by: reader.by,
                        about: reader.about,
                        what: reader.what,
                    })
                    .collect()
            }),
            retention: manifest.retention,
            on_change: manifest.on_change,
            updated_at: manifest.updated_at,
        }
    }
}

/// Every setting: `kasl config show --json`.
#[derive(Debug, Serialize)]
pub struct ConfigShow {
    /// Where the config file lives.
    pub file: String,
    /// Whether there is a file there yet; without one every setting is its default.
    pub exists: bool,
    pub settings: Vec<ConfigSetting>,
    /// What the file says that kasl does not read as written.
    pub problems: Vec<ConfigProblem>,
    /// Keys an older kasl wrote, read under a new name or ignored.
    pub notices: Vec<ConfigProblem>,
}

/// One setting: `kasl config get --json`, and a row of `kasl config show --json`.
#[derive(Debug, Serialize)]
pub struct ConfigSetting {
    /// The dotted key, as `kasl config get` takes it.
    pub key: String,
    /// What kasl uses; `null` when nothing is set and there is no default.
    pub value: Option<serde_json::Value>,
    /// `set` (written in the file), `default`, or `not_set`.
    pub source: crate::libs::config::keys::Source,
}

impl From<&crate::libs::config::keys::Setting> for ConfigSetting {
    fn from(setting: &crate::libs::config::keys::Setting) -> Self {
        ConfigSetting {
            key: setting.key.clone(),
            value: setting.value.clone(),
            source: setting.source,
        }
    }
}

/// What the config file says that kasl does not read as written: `kasl config check --json`.
#[derive(Debug, Serialize)]
pub struct ConfigCheck {
    pub file: String,
    pub problems: Vec<ConfigProblem>,
    pub notices: Vec<ConfigProblem>,
}

/// One problem or notice about one key; `key` is empty for the file as a whole.
#[derive(Debug, Serialize)]
pub struct ConfigProblem {
    pub key: String,
    pub message: String,
}

impl From<&crate::libs::config::schema::Problem> for ConfigProblem {
    fn from(problem: &crate::libs::config::schema::Problem) -> Self {
        ConfigProblem {
            key: problem.key.clone(),
            message: problem.message.clone(),
        }
    }
}

/// Whether kasl starts with the system: `kasl autostart status`.
#[derive(Debug, Serialize)]
pub struct Autostart {
    pub enabled: bool,
}

/// One field of the daily report's form.
#[derive(Debug, Serialize)]
pub struct Field {
    pub name: String,
    pub value: String,
}

/// What `report --send` would post: `kasl report --send --show`.
#[derive(Debug, Serialize)]
pub struct Payload {
    /// Where SiServer is posted the form; `null` when SiServer is not
    /// configured, and the day goes to plugins only.
    pub url: Option<String>,
    pub date: NaiveDate,
    /// Every field of the form, in order, as sent; `[]` without SiServer.
    pub fields: Vec<Field>,
    /// The `tasks` field's JSON, parsed; `null` without SiServer.
    pub tasks: serde_json::Value,
    /// The plugins that would hear `report_ready` and be handed the day, by name.
    pub plugins: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_are_whole_local_seconds_with_a_t() {
        let at = NaiveDate::from_ymd_opt(2026, 10, 15).unwrap().and_hms_nano_opt(9, 1, 2, 345_678_901).unwrap();
        let json = serde_json::to_value(Workday { start: at, end: None }).unwrap();
        assert_eq!(json, serde_json::json!({ "start": "2026-10-15T09:01:02", "end": null }));
    }

    #[test]
    fn a_task_timestamp_takes_the_t_and_a_task_without_completeness_reads_done() {
        let mut task = crate::libs::task::Task::new("Ship", "", None);
        task.timestamp = Some("2026-10-15 09:01:02".to_string());
        task.completeness = None;
        let json = Task::from(&task);
        assert_eq!(json.created_at.as_deref(), Some("2026-10-15T09:01:02"));
        assert_eq!(json.completeness, 100);
    }

    #[test]
    fn percentages_keep_one_decimal() {
        assert_eq!(percent(87.345), 87.3);
        assert_eq!(percent(100.0), 100.0);
    }
}
