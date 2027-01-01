//! Application configuration: the data model, disk IO, and PATH setup.
//! The interactive setup wizard lives in [`wizard`] (reached via
//! [`Config::init`]); the file's JSON Schema and what `kasl config` checks
//! against it in [`schema`]; reading and editing it one key at a time in
//! [`keys`].
//!
//! **Every module block may be partial.** A block that names one setting
//! takes the rest from the module's defaults, so `{"monitor":
//! {"pause_threshold": 90}}` is a whole config. Before 1.21 a block missing
//! one field made the whole file unreadable - every command failed, the
//! watcher included - over a setting nobody meant to change.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::libs::config::Config;
//!
//! let config = Config::read()?;
//! let updated_config = Config::init()?;
//! updated_config.save()?;
//! # Ok(())
//! # }
//! ```

pub mod keys;
pub mod schema;
mod wizard;

use super::data_storage::DataStorage;
use crate::api::jira::JiraConfig;
use crate::api::si::SiConfig;
use crate::libs::messages::Message;
use crate::libs::task::normalize_task_name;
use crate::msg_error;
use anyhow::Result;
use chrono::NaiveDate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::str;

/// Configuration filename inside the app data directory.
pub const CONFIG_FILE_NAME: &str = "config.json";

/// A configurable module as listed by the setup wizard.
#[derive(Debug, Clone)]
pub struct ConfigModule {
    /// Internal key used for routing.
    pub key: String,
    /// Name shown in the wizard.
    pub name: String,
}

/// Activity monitor thresholds and intervals.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MonitorConfig {
    /// Minimum pause length in minutes to keep as a pause record; shorter
    /// interruptions are noise, not breaks.
    pub min_pause_duration: u64,

    /// Seconds without input before a pause is detected.
    #[schemars(range(min = 1))]
    pub pause_threshold: u64,

    /// Milliseconds between activity checks.
    #[schemars(range(min = 1))]
    pub poll_interval: u64,

    /// Seconds of sustained activity required to start a workday - keeps
    /// a stray mouse nudge from opening the day.
    pub activity_threshold: u64,

    /// Minimum work interval in minutes; shorter ones are filtered from
    /// report display.
    pub min_work_interval: u64,

    /// Largest gap in seconds between two pauses that still counts as one
    /// pause.
    ///
    /// A stray keypress in the middle of a break splits it into two records;
    /// pauses no further apart than this are treated as one, so the halves
    /// shorter than the threshold are not dropped. Keep it small - a few tens
    /// of seconds - or genuine short work periods between pauses get
    /// swallowed into the break.
    #[serde(default = "default_pause_merge_gap")]
    pub pause_merge_gap: u64,

    /// Reasons for being away that count as work: `kasl pause meeting` leaves
    /// the day's hours alone, and so does `planning meeting`. Whole words, in
    /// any case; a pause keeps what it was recorded as when this list changes.
    #[serde(default = "default_work_reasons")]
    pub work_reasons: Vec<String>,

    /// When one day ends and the next begins, `HH:MM` and no later than
    /// `12:00`: work after midnight belongs to the day before until then. An
    /// hour you are always asleep at; `00:00` keeps to the calendar. A new one
    /// holds from tomorrow, and the days on record stay as they are.
    #[serde(default = "default_day_boundary")]
    pub day_boundary: String,
}

impl MonitorConfig {
    /// Whether somebody away for this reason is working.
    pub fn counts_as_work(&self, reason: Option<&str>) -> bool {
        let words = |text: &str| -> Vec<String> {
            text.split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(str::to_lowercase)
                .collect()
        };
        let said = words(reason.unwrap_or_default());
        self.work_reasons
            .iter()
            .map(|known| words(known))
            .any(|known| !known.is_empty() && said.windows(known.len()).any(|part| part == known))
    }
}

/// The one reason for being away that is work in every trade.
fn default_work_reasons() -> Vec<String> {
    vec!["meeting".to_string()]
}

/// An hour that is late for an evening and early for a morning. Whoever works
/// past it is seen to, and whoever begins before it is not, so it leans early.
fn default_day_boundary() -> String {
    "03:00".to_string()
}

/// Default gap (in seconds) below which consecutive pauses are merged.
///
/// Used both by [`MonitorConfig::default`] and by serde when an existing
/// configuration file predates the `pause_merge_gap` field.
fn default_pause_merge_gap() -> u64 {
    30
}

/// Productivity thresholds for warnings and report validation.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ProductivityConfig {
    /// Productivity percentage below which reports warn.
    #[schemars(range(min = 0, max = 100))]
    pub min_productivity_threshold: f64,

    /// Expected workday length in hours.
    #[schemars(range(min = 1, max = 24))]
    pub workday_hours: f64,

    /// The days of a working week: `mon-fri`, `mon,tue,thu`. With
    /// `workday_hours` they make the norm a week and a month are held against;
    /// none at all is no norm.
    pub workdays: String,

    /// Fraction of the workday that must pass before warnings appear -
    /// early-day ratios swing too wildly to act on.
    #[schemars(range(min = 0, max = 1))]
    pub min_workday_fraction_before_suggest: f64,
}

/// Report export defaults: output directory and file naming.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Default)]
pub struct ReportConfig {
    /// Default directory for exports without an explicit `--output`
    /// (created if missing); unset = timestamped file in the current dir.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,

    /// File name template (without extension) for generated reports.
    ///
    /// Supported placeholders: `{date}` - the report date as `YYYY-MM-DD`;
    /// `{seq}` - empty for the day's first report, then `_2`, `_3` and so on.
    /// The extension follows the export format.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("default" = "daily_report_{date}{seq}"))]
    pub filename_template: Option<String>,

    /// Language of the labels inside hourly Excel reports: `en` or `ru`.
    ///
    /// Russian was the default before 1.0, when the product spoke Russian; the
    /// shipped default is English and this opts back in.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("default" = "en", "enum" = ["en", "ru"]))]
    pub language: Option<String>,

    /// Design template name, read from `<data>/report_templates/<name>.json`;
    /// a missing file falls back to the built-in look.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(extend("default" = "siserver"))]
    pub template: Option<String>,
}

/// Connection to a kasl-server instance: where to reach it, and how to trust
/// it.
///
/// The agent token is deliberately absent - it lives in the OS keyring, like
/// every other kasl credential, so a readable config file never carries one.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct KaslServerConfig {
    /// Base URL of the server, e.g. `https://kasl.example.com`. Stored
    /// without a trailing slash so endpoint paths can be appended as-is.
    pub url: String,

    /// PEM file holding the certificate authority that signed the server's
    /// certificate.
    ///
    /// Self-hosted deployments are routinely behind a company CA or a
    /// self-signed certificate, which the system trust store does not know.
    /// Naming the certificate here keeps verification on: the alternative -
    /// switching it off - would also accept anyone else's certificate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_certificate: Option<String>,

    /// Whether the watcher tells this server, once a minute, if you are
    /// working, on a break, or not in a day.
    ///
    /// Off until the employee turns it on with `kasl server pulse enable`:
    /// connecting agrees to send finished days, and a live signal of whether
    /// someone is at their keyboard is a different thing to agree to. It
    /// lives here, beside the address, so the consent belongs to this
    /// connection - disconnecting forgets it, and connecting to another
    /// server does not inherit it.
    #[serde(default)]
    pub pulse: bool,

    /// The first day that goes to this server by itself once it is over,
    /// `YYYY-MM-DD`: the day `kasl server connect` or `kasl server days
    /// enable` was run. Absent, days go only when somebody sends them.
    ///
    /// Days from before it stay here until `kasl server backfill` names them:
    /// agreeing to send what is worked from now on is not agreeing to send
    /// what was worked before there was anybody to read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub send_days_from: Option<NaiveDate>,
}

/// The root configuration. Every module is optional, and unset modules
/// are omitted from the JSON, so the file only names what is configured.
///
/// Unknown keys are ignored when the file is read - the watcher reads it
/// too, and a typo must not stop the workday being recorded - and named by
/// `kasl config check` and by any editor that follows the file's `$schema`.
///
/// A `server` block (an API URL and a token in plain text) was offered by
/// `kasl setup` until 1.21 and read by nothing: SiServer reports go through
/// `si`. It is ignored like any unknown key, and the next save drops it.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default)]
#[schemars(title = "kasl config", description = "kasl's settings file: config.json in kasl's data directory.")]
pub struct Config {
    /// SiServer, the corporate reporting API: `report --send` and the
    /// company's rest days.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub si: Option<SiConfig>,

    /// Jira integration (issue discovery, inbox).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jira: Option<JiraConfig>,

    /// Activity monitor settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monitor: Option<MonitorConfig>,

    /// kasl-server: the team server this agent reports to. Written by `kasl
    /// server connect`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kasl_server: Option<KaslServerConfig>,

    /// Productivity thresholds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub productivity: Option<ProductivityConfig>,

    /// Report export defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<ReportConfig>,

    /// Task discovery ignore list; built-in defaults apply when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_discovery: Option<TaskDiscoveryConfig>,

    /// The inbox: how often its sources are polled, what it toasts, its rules.
    ///
    /// Written `jira_inbox` before v1.19, when Jira was its only source; a
    /// file with the old key is read as it is and saved under the new one.
    #[serde(default, alias = "jira_inbox", skip_serializing_if = "Option::is_none")]
    pub inbox: Option<InboxConfig>,

    /// The toasts about the day itself, and the hours no toast appears in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notifications: Option<NotificationsConfig>,

    /// The keys the watcher hears whatever program is in front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotkeys: Option<HotkeysConfig>,

    /// The copies of the database kasl keeps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<BackupConfig>,

    /// The git repositories on this machine the day's commits are read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitConfig>,

    /// Which releases kasl updates itself to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updates: Option<UpdatesConfig>,

    /// What each plugin has been told, by its name (`gitlab` for
    /// `kasl-plugin-gitlab`). A plugin is used because it is installed, not
    /// because it is listed here; this holds only its settings. Written by
    /// `kasl plugin setup NAME`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub plugins: std::collections::BTreeMap<String, PluginConfig>,
}

/// The `gitlab` block of a config written before v1.20, when GitLab was
/// kasl's own integration. [`Config::read`] moves it to the GitLab plugin;
/// nothing writes it again.
#[derive(Deserialize, Clone, Debug, Default)]
struct LegacyGitLab {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    api_url: String,
}

/// Moves GitLab as kasl kept it before v1.20 to the GitLab plugin, which
/// now does what that integration did: the address becomes the plugin's
/// `url`, and the token leaves the config file for the OS keyring, as
/// `plugin.gitlab.token`.
///
/// What the plugin was already told wins over the old block. The token is
/// stored before anything else: a keyring that refuses it fails the move, and
/// the caller then leaves the file as it was - the old block moves on a later
/// read rather than the token being lost.
///
/// `stored` reads a keyring account and `store` writes one; they are passed
/// in so the move can be tested without the machine's keyring.
fn move_gitlab_to_its_plugin(
    config: &mut Config,
    legacy: &LegacyGitLab,
    stored: &dyn Fn(&str) -> Option<String>,
    store: &dyn Fn(&str, &str) -> Result<()>,
) -> Result<()> {
    let token = legacy.access_token.trim();
    let account = crate::libs::plugin::secret_account("gitlab", "token");
    if !token.is_empty() && stored(&account).is_none_or(|value| value.trim().is_empty()) {
        store(&account, token)?;
    }
    let url = legacy.api_url.trim();
    let settings = &mut config.plugins.entry("gitlab".to_string()).or_default().settings;
    let has_url = settings
        .get("url")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|value| !value.trim().is_empty());
    if !url.is_empty() && !has_url {
        settings.insert("url".to_string(), serde_json::Value::String(url.to_string()));
    }
    if settings.is_empty() {
        config.plugins.remove("gitlab");
    }
    Ok(())
}

/// One plugin's settings, as `kasl plugin setup` wrote them.
///
/// Only the ones that are not secret: a setting its manifest marks secret is
/// kept in the OS keyring, under `plugin.NAME.KEY`, and never in this file.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Default)]
pub struct PluginConfig {
    /// The plugin's settings that are not secret, by the keys its manifest
    /// declares.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub settings: serde_json::Map<String, serde_json::Value>,
}

/// Settings for the inbox, whichever source its issues come from.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct InboxConfig {
    /// Whether the watcher polls the inbox's sources.
    #[serde(default = "default_true")]
    pub enabled: bool,

    /// Seconds between polls.
    #[serde(default = "default_inbox_poll_interval")]
    #[schemars(range(min = 30))]
    pub poll_interval_secs: u64,

    /// Whether to show a desktop toast when a new issue appears.
    #[serde(default = "default_true")]
    pub notify: bool,

    /// Whether to show a toast when an existing issue changes status or
    /// priority. Score changes and returns only set the badge.
    #[serde(default = "default_true")]
    pub notify_changes: bool,

    /// Whether to show a toast when an issue leaves the inbox
    /// (closed or reassigned). Off by default.
    #[serde(default)]
    pub notify_gone: bool,

    /// Extra Jira fields to fetch (custom fields such as Scoring).
    #[serde(default)]
    pub custom_fields: Vec<JiraCustomField>,

    /// Field id used for ranking (DESC), typically Scoring (`customfield_…`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_by_field: Option<String>,

    /// How long a toast's Snooze button sleeps: 3d, 12h, 2w.
    ///
    /// Shares its spelling with `inbox triage --snooze-for`, because a button
    /// and the picker putting an issue to sleep for different lengths would be
    /// two behaviours wearing one word.
    #[serde(default = "default_toast_snooze_for")]
    pub toast_snooze_for: String,

    /// Whether taking an issue also starts it in Jira.
    ///
    /// Moves the issue into the in-progress category of its workflow on every
    /// take - from the command line, from triage and from a toast button. Off
    /// by default: it writes to a tracker the whole team reads, and in some
    /// teams "In Progress" means more than "on my list".
    #[serde(default)]
    pub start_on_take: bool,

    /// What the inbox does by itself: when an issue matches a rule's `when`,
    /// its `then` pins it, toasts it as urgent, dismisses it, or tags the task
    /// taken from it.
    //
    // Kept as written and read one rule at a time: a rule that does not parse
    // is skipped and named, rather than making the whole file unreadable. The
    // watcher reads this file for activity tracking too, and a typo in an
    // inbox rule must not stop the workday being recorded. See
    // [`crate::libs::inbox_rules`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Vec<crate::libs::inbox_rules::InboxRule>")]
    pub rules: Vec<serde_json::Value>,

    /// Named cuts of the list, by name: `kasl inbox --preset urgent` lists
    /// what `{"priority": "High+", "since": "7d"}` keeps. Flags given beside
    /// the preset win over its fields.
    //
    // Kept as written, like the rules, and read when one is asked for by
    // name: a misspelt preset fails the command that names it, not the file.
    // See [`crate::libs::inbox_filter::InboxPreset`].
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[schemars(with = "std::collections::BTreeMap<String, crate::libs::inbox_filter::InboxPreset>")]
    pub presets: std::collections::BTreeMap<String, serde_json::Value>,
}

/// The toasts about the day, and when no toast appears.
///
/// What the inbox toasts is the `inbox` block's; the quiet hours here hold
/// for both.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct NotificationsConfig {
    /// Minutes of work without a break before a toast suggests one, and again
    /// after as many more. 0 is never.
    #[schemars(range(min = 0, max = 1440))]
    pub break_after: u64,

    /// Minutes away after which a toast asks, once you are back, whether it
    /// was a break or one of `monitor.work_reasons`. 0 is never.
    #[schemars(range(min = 0, max = 1440))]
    pub away_after: u64,

    /// Whether to say that the day has reached its hours
    /// (`productivity.workday_hours`) and is still open.
    pub day_open: bool,

    /// Whether to say, the next day at work, that a day's report was not sent.
    /// Only where a report has somewhere to go: SiServer, or a plugin.
    pub report_unsent: bool,

    /// Whether to sum the week up in a toast, on Friday from 17:00.
    pub week: bool,

    /// When no toast appears: `mon-fri 18:00-09:00`, `mon,wed 14:00-15:00`,
    /// `sat-sun`. Days are mon to sun; a span over midnight belongs to the day
    /// it starts on. What the inbox had to say is kept until they end.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub quiet_hours: Vec<String>,
}

impl Default for NotificationsConfig {
    fn default() -> Self {
        Self {
            break_after: 120,
            // A half-hour meeting is a few minutes less of quiet.
            away_after: 25,
            day_open: true,
            report_unsent: true,
            week: true,
            quiet_hours: Vec::new(),
        }
    }
}

/// The keys kasl's watcher hears whatever program is in front.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct HotkeysConfig {
    /// Takes a pause, and ends the one that is on: `ctrl+alt+p`. Windows only;
    /// elsewhere the desktop's own shortcuts run `kasl pause --toggle`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause: Option<String>,
}

/// The copies of the database: one a day beside it, and where else.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct BackupConfig {
    /// A second folder the day's copy goes to: on another disk, or one a cloud
    /// client syncs. It has to exist; the copies hold everything kasl records.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

/// The git repositories on this machine the day's commits are read from.
///
/// Read with the git installed here and only shown: no server, no report and
/// no plugin is handed a commit.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct GitConfig {
    /// Folders: a repository each, or a folder with repositories right inside
    /// it. `kasl standup` and `kasl report` list your commits of the day, and
    /// `kasl task find` offers them as tasks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repositories: Vec<String>,

    /// The addresses you commit under. Without any it is each repository's own
    /// `user.email`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
}

/// Which releases kasl updates itself to.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct UpdatesConfig {
    /// The channel `kasl self-update` and the daily notice follow. Without one
    /// it is the channel the running kasl came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<Channel>,
}

/// A line of kasl's releases.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// Finished releases
    #[default]
    Stable,
    /// Early builds of the next major version as well, whichever is newer
    Alpha,
}

impl Channel {
    pub fn word(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Alpha => "alpha",
        }
    }
}

/// A user-configured Jira custom field for inbox sync / display.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
pub struct JiraCustomField {
    /// Jira field id, e.g. `customfield_12345`.
    pub id: String,
    /// Human-readable label, e.g. `Scoring`.
    pub label: String,
}

fn default_true() -> bool {
    true
}

fn default_inbox_poll_interval() -> u64 {
    300
}

fn default_toast_snooze_for() -> String {
    "1d".to_string()
}

impl Default for InboxConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_interval_secs: default_inbox_poll_interval(),
            notify: true,
            notify_changes: true,
            notify_gone: false,
            custom_fields: Vec::new(),
            sort_by_field: None,
            toast_snooze_for: default_toast_snooze_for(),
            start_on_take: false,
            rules: Vec::new(),
            presets: std::collections::BTreeMap::new(),
        }
    }
}

impl InboxConfig {
    /// Field ids to request from Jira search (custom fields only).
    pub fn extra_field_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.custom_fields.iter().map(|f| f.id.trim().to_string()).filter(|id| !id.is_empty()).collect();
        if let Some(sort_id) = &self.sort_by_field {
            let trimmed = sort_id.trim();
            if !trimmed.is_empty() && !ids.iter().any(|id| id == trimmed) {
                ids.push(trimmed.to_string());
            }
        }
        ids
    }
}

/// Settings for intelligent task discovery (`kasl task find`).
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TaskDiscoveryConfig {
    /// Names/prefixes of tasks and commits to exclude from discovery.
    ///
    /// Matching is case-insensitive after normalization; a pattern matches
    /// when the candidate name equals it or starts with it.
    #[serde(default = "default_ignore_names")]
    pub ignore_names: Vec<String>,
}

/// Built-in ignore patterns moved from the former hardcoded noise filter.
pub fn default_ignore_names() -> Vec<String> {
    vec![
        "Merge remote-tracking branch".to_string(),
        "Merge branch ".to_string(),
        "update webui".to_string(),
    ]
}

impl Default for TaskDiscoveryConfig {
    fn default() -> Self {
        Self {
            ignore_names: default_ignore_names(),
        }
    }
}

impl Default for MonitorConfig {
    fn default() -> Self {
        MonitorConfig {
            min_pause_duration: 20,
            pause_threshold: 60,
            poll_interval: 500,
            activity_threshold: 30,
            min_work_interval: 10,
            pause_merge_gap: default_pause_merge_gap(),
            work_reasons: default_work_reasons(),
            day_boundary: default_day_boundary(),
        }
    }
}

impl Default for ProductivityConfig {
    fn default() -> Self {
        ProductivityConfig {
            min_productivity_threshold: 75.0,
            workday_hours: 8.0,
            workdays: "mon-fri".to_string(),
            min_workday_fraction_before_suggest: 0.5,
        }
    }
}

impl Config {
    /// Loads the config file, or defaults when none exists yet.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::libs::config::Config;
    ///
    /// let config = Config::read()?;
    ///
    /// if config.jira.is_some() {
    ///     println!("Jira integration is configured");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn read() -> Result<Config> {
        let config_file_path = DataStorage::new().get_path(CONFIG_FILE_NAME)?;

        if !config_file_path.exists() {
            return Ok(Config::default());
        }

        let config_str = fs::read_to_string(config_file_path)?;
        let mut raw: serde_json::Value = serde_json::from_str(&config_str)?;
        let legacy = raw.as_object_mut().and_then(|fields| fields.remove("gitlab"));
        let mut config: Config = serde_json::from_value(raw)?;
        if let Some(legacy) = legacy {
            let legacy: LegacyGitLab = serde_json::from_value(legacy)?;
            let stored = |account: &str| crate::libs::secret::Secret::new(account, "").try_get_cached();
            let store = |account: &str, value: &str| crate::libs::secret::Secret::new(account, "").store(value);
            match move_gitlab_to_its_plugin(&mut config, &legacy, &stored, &store) {
                Ok(()) => {
                    config.save()?;
                    tracing::info!("Moved the GitLab settings to the gitlab plugin; its token is in the OS keyring now");
                }
                Err(error) => tracing::warn!("GitLab's settings stay in the config file until the keyring takes the token: {error:#}"),
            }
        }
        Ok(config)
    }

    /// Writes the config as pretty-printed JSON, overwriting the file.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::libs::config::{Config, MonitorConfig};
    ///
    /// let mut config = Config::read()?;
    /// config.monitor = Some(MonitorConfig::default());
    /// config.save()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn save(&self) -> Result<()> {
        /// The file as written: led by the schema it follows, so an editor
        /// that opens it checks every key without being told where to look.
        #[derive(Serialize)]
        struct OnDisk<'a> {
            #[serde(rename = "$schema")]
            schema: &'static str,
            #[serde(flatten)]
            config: &'a Config,
        }
        let json_content = serde_json::to_string_pretty(&OnDisk {
            schema: schema::SCHEMA_URL,
            config: self,
        })?;
        fs::write(Self::path()?, json_content)?;
        Ok(())
    }

    /// Where the config file lives, whether or not it exists yet.
    pub fn path() -> Result<PathBuf> {
        DataStorage::new().get_path(CONFIG_FILE_NAME)
    }

    /// Returns the ignore list for task discovery.
    ///
    /// When `task_discovery` is not configured, returns the built-in defaults.
    pub fn effective_ignore_names(&self) -> Vec<String> {
        self.task_discovery
            .as_ref()
            .map(|c| c.ignore_names.clone())
            .unwrap_or_else(default_ignore_names)
    }

    /// Appends unique names to the discovery ignore list and saves the config.
    ///
    /// Uniqueness is determined by [`normalize_task_name`]. Returns how many
    /// new entries were added.
    pub fn add_ignore_names(&mut self, names: &[String]) -> Result<usize> {
        let mut discovery = self.task_discovery.clone().unwrap_or_default();
        let mut added = 0;

        for name in names {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = normalize_task_name(trimmed);
            let exists = discovery.ignore_names.iter().any(|existing| normalize_task_name(existing) == key);
            if !exists {
                discovery.ignore_names.push(trimmed.to_string());
                added += 1;
            }
        }

        self.task_discovery = Some(discovery);
        self.save()?;
        Ok(added)
    }

    /// Adds the executable's directory to the global PATH.
    ///
    /// Windows-shaped: checks the process PATH first, then edits the
    /// machine-level registry value via `reg` (which needs admin rights;
    /// the setup command downgrades a failure here to a warning).
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::libs::config::Config;
    ///
    /// Config::set_app_global()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn set_app_global() -> Result<()> {
        let current_exe_path = env::current_exe()?;
        let exe_dir = current_exe_path.parent().unwrap();

        let mut paths: Vec<PathBuf> = env::split_paths(&env::var_os("PATH").unwrap()).collect();
        let str_paths: Vec<&str> = paths.iter().filter_map(|p| p.to_str()).collect();

        if str_paths.contains(&exe_dir.to_str().unwrap()) {
            return Ok(());
        }

        if paths.iter().any(|p| p.to_str() == Some(exe_dir.to_str().unwrap())) {
            return Ok(());
        }

        paths.push(exe_dir.to_path_buf());

        let new_path = env::join_paths(paths).unwrap_or_else(|_| panic!("{}", Message::FailedToJoinPaths.to_string()));

        let path_key = r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

        let reg_query_output = Command::new("reg")
            .arg("query")
            .arg(path_key)
            .arg("/v")
            .arg("Path")
            .output()
            .unwrap_or_else(|_| panic!("{}", Message::FailedToExecuteRegQuery.to_string()));

        if !reg_query_output.status.success() {
            let status = reg_query_output.status.to_string();
            msg_error!(Message::PathRegistryQueryError { status: status.clone() });
            return Err(anyhow::anyhow!("{}", Message::PathRegistryQueryError { status }));
        }

        let current_path = str::from_utf8(&reg_query_output.stdout)
            .unwrap_or_else(|_| panic!("{}", Message::FailedToParseRegOutput.to_string()))
            .split_whitespace()
            .last()
            .unwrap_or_else(|| panic!("{}", Message::FailedToGetPathFromReg.to_string()));

        let reg_set_output = Command::new("reg")
            .arg("add")
            .arg(path_key)
            .arg("/v")
            .arg("Path")
            .arg("/t")
            .arg("REG_EXPAND_SZ") // Expandable string type for environment variables
            .arg("/d")
            .arg(format!("{};{}", current_path, new_path.to_string_lossy()))
            .arg("/f") // Force overwrite without confirmation
            .output()
            .unwrap_or_else(|_| panic!("{}", Message::FailedToExecuteRegSet.to_string()));

        if !reg_set_output.status.success() {
            let status = reg_set_output.status.to_string();
            let stderr = String::from_utf8_lossy(&reg_set_output.stderr).to_string();
            msg_error!(Message::PathRegistryUpdateError {
                status: status.clone(),
                stderr: stderr.clone()
            });
            return Err(anyhow::anyhow!("{}", Message::PathRegistryUpdateError { status, stderr }));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[test]
    fn a_reason_counts_as_work_by_its_words() {
        let monitor = MonitorConfig {
            work_reasons: vec!["meeting".into(), " Pair review ".into(), "".into()],
            ..Default::default()
        };
        for work in ["meeting", "Meeting", "planning meeting", "meeting: Q3", "pair-review", "a pair review"] {
            assert!(monitor.counts_as_work(Some(work)), "{work}");
        }
        for away in ["lunch", "meetings", "review", "pair of shoes, review", "", "  "] {
            assert!(!monitor.counts_as_work(Some(away)), "{away}");
        }
        assert!(!monitor.counts_as_work(None));
    }

    /// The block an older kasl wrote, and a config from the same file.
    fn written_before_1_20(rest: serde_json::Value) -> (Config, LegacyGitLab) {
        let legacy = LegacyGitLab {
            access_token: "glpat-old".into(),
            api_url: "https://gitlab.example.com".into(),
        };
        (serde_json::from_value(rest).unwrap(), legacy)
    }

    #[test]
    fn the_old_gitlab_block_moves_to_the_plugin_and_its_token_to_the_keyring() {
        let (mut config, legacy) = written_before_1_20(serde_json::json!({}));
        let keyring = RefCell::new(HashMap::new());

        move_gitlab_to_its_plugin(&mut config, &legacy, &|account| keyring.borrow().get(account).cloned(), &|account, value| {
            keyring.borrow_mut().insert(account.to_string(), value.to_string());
            Ok(())
        })
        .unwrap();

        assert_eq!(keyring.borrow().get("plugin.gitlab.token").map(String::as_str), Some("glpat-old"));
        assert_eq!(config.plugins["gitlab"].settings["url"], "https://gitlab.example.com");
        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved.get("gitlab").is_none(), "the old block is never written again");
        assert!(!saved.to_string().contains("glpat-old"), "the token left the config file: {saved}");
    }

    #[test]
    fn what_the_plugin_was_already_told_wins() {
        let (mut config, legacy) = written_before_1_20(serde_json::json!({
            "plugins": { "gitlab": { "settings": { "url": "https://new.example.com" } } }
        }));
        let keyring = RefCell::new(HashMap::from([("plugin.gitlab.token".to_string(), "glpat-new".to_string())]));

        move_gitlab_to_its_plugin(&mut config, &legacy, &|account| keyring.borrow().get(account).cloned(), &|_, _| {
            panic!("a token already in the keyring is not overwritten")
        })
        .unwrap();

        assert_eq!(config.plugins["gitlab"].settings["url"], "https://new.example.com");
    }

    #[test]
    fn a_keyring_that_refuses_the_token_fails_the_move_before_anything_changes() {
        let (mut config, legacy) = written_before_1_20(serde_json::json!({}));

        let refused = move_gitlab_to_its_plugin(&mut config, &legacy, &|_| None, &|_, _| anyhow::bail!("no keyring here"));

        assert!(refused.is_err(), "the caller must not save: the token would be lost with the old block");
        assert!(!config.plugins.contains_key("gitlab"));
    }

    #[test]
    fn an_empty_old_block_leaves_no_plugin_entry_behind() {
        let mut config = Config::default();

        move_gitlab_to_its_plugin(&mut config, &LegacyGitLab::default(), &|_| None, &|_, _| panic!("nothing to store")).unwrap();

        assert!(config.plugins.is_empty());
    }
}
