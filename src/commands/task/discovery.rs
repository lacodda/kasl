//! `kasl task find`: gathers candidates from incomplete local tasks, the
//! day's Jira resolutions, the day's commits in the repositories of this
//! machine and what plugins find in the day (the GitLab plugin's commits, say), deduplicates them, and walks the user through
//! importing (or permanently ignoring) them.

use crate::{
    api::jira::Jira,
    db::day_bounds::DayBounds,
    db::inbox::{Inbox, LeftReason},
    db::tasks::Tasks,
    libs::{
        commits,
        config::Config,
        jira_bridge,
        messages::Message,
        plugin::tasks::{self as plugin_tasks, Finding},
        prompt::ensure_interactive,
        report::DayReport,
        task::{Task, TaskFilter, is_ignored_name, normalize_task_name},
    },
    msg_error, msg_print, msg_success, msg_warning,
};
use anyhow::Result;
use chrono::NaiveDate;
use dialoguer::{Input, MultiSelect, theme::ColorfulTheme};
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Enumeration for identifying task suggestion sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TaskSource {
    /// Previously created but incomplete local tasks
    Incomplete,
    /// A commit in one of `git.repositories`
    Commit,
    /// What a plugin found in the day: the GitLab plugin's commits, say
    Plugin,
    /// Completed issues from Jira for the current day
    Jira,
}

/// Candidate discovered from a single source before UI presentation.
#[derive(Debug, Clone)]
struct DiscoveryItem {
    source: TaskSource,
    task: Task,
    /// A commit's repository and hash, or the plugin's short reference when it gave one (display only)
    reference: Option<String>,
    /// The plugin that found it, for [`TaskSource::Plugin`].
    plugin: Option<String>,
    /// For an unfinished task taken from Jira: the issue was resolved there,
    /// with this resolution (empty when Jira gave none by name).
    resolved_in_jira: Option<String>,
}

impl TaskSource {
    /// Lower value = higher priority when deduplicating by normalized name.
    fn priority(self) -> u8 {
        match self {
            TaskSource::Incomplete => 0,
            TaskSource::Jira => 1,
            TaskSource::Commit => 2,
            TaskSource::Plugin => 3,
        }
    }
}

fn format_discovery_item(item: &DiscoveryItem) -> String {
    match item.source {
        TaskSource::Incomplete => {
            let resolved = match item.resolved_in_jira.as_deref() {
                Some("") => " · resolved in Jira".to_string(),
                Some(resolution) => format!(" · resolved in Jira ({resolution})"),
                None => String::new(),
            };
            format!("↻ {} — {}%{}", item.task.name, item.task.completeness.unwrap_or(0), resolved)
        }
        TaskSource::Jira => format!("◉ {}", item.task.name),
        TaskSource::Commit | TaskSource::Plugin => match &item.reference {
            Some(reference) => format!("● {} ({})", item.task.name, reference),
            None => format!("● {}", item.task.name),
        },
    }
}

/// Keeps one item per normalized name, preferring Incomplete > Jira > a commit here > a plugin's.
fn dedup_discovery_items(items: Vec<DiscoveryItem>) -> Vec<DiscoveryItem> {
    let mut best: HashMap<String, DiscoveryItem> = HashMap::new();

    for item in items {
        let key = normalize_task_name(&item.task.name);
        match best.get(&key) {
            Some(existing) if existing.source.priority() <= item.source.priority() => {}
            _ => {
                best.insert(key, item);
            }
        }
    }

    let mut result: Vec<DiscoveryItem> = best.into_values().collect();
    result.sort_by(|a, b| a.source.priority().cmp(&b.source.priority()).then_with(|| a.task.name.cmp(&b.task.name)));
    result
}

/// Handles intelligent task discovery from multiple sources.
///
/// Aggregates incomplete local tasks, completed Jira issues and what plugins
/// find in the day into a single filtered MultiSelect. Shows a spinner while fetching,
/// deduplicates near-identical names, and prioritizes incomplete tasks above
/// external imports.
pub(super) async fn handle_task_discovery(date: NaiveDate) -> Result<()> {
    // Discovery ends in a MultiSelect of what to import.
    ensure_interactive("`kasl task find` is interactive and needs a terminal")?;

    let mut config = Config::read()?;
    let jira_config = config.jira.clone();
    let finders = plugin_tasks::finders()?;
    // Read before the spinner starts: the day is what every plugin is handed.
    let day = if finders.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::to_value(DayReport::read(date)?.to_json())?
    };
    let ignore_names = config.effective_ignore_names();

    // `--plain` asks for no animation; a hidden bar takes the same calls.
    let spinner = if crate::libs::output::style().animate() {
        ProgressBar::new_spinner()
    } else {
        ProgressBar::hidden()
    };
    spinner.set_style(
        ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap_or_else(|_| ProgressStyle::default_spinner())
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
    );
    spinner.enable_steady_tick(Duration::from_millis(80));
    spinner.set_message(Message::TasksDiscoverySearchingIncomplete.to_string());

    let incomplete_tasks = Tasks::new()?.fetch(TaskFilter::Incomplete)?;
    let today_tasks = Tasks::new()?.fetch(TaskFilter::Date(date))?;
    let today_names: HashSet<String> = today_tasks.iter().map(|t| normalize_task_name(&t.name)).collect();

    spinner.set_message(Message::TasksDiscoveryFetchingExternal.to_string());

    let bounds = DayBounds::read()?;
    let git = config.git.clone().unwrap_or_default();
    let commits = commits::between(&git, bounds.begins(date), bounds.ends(date));

    let (findings, jira_result) = tokio::join!(ask_plugins(finders, day), async {
        match jira_config {
            Some(cfg) => {
                let mut jira = Jira::new(&cfg);
                jira.get_completed_issues(&date).await
            }
            None => Ok(Vec::new()),
        }
    },);

    spinner.finish_and_clear();

    commits::say(&commits.problems);
    let mut found: Vec<(String, Finding)> = Vec::new();
    for (plugin, finding) in findings {
        match finding {
            Ok(finding) => {
                if let Some(message) = &finding.message {
                    msg_warning!(Message::PluginSaid {
                        plugin: plugin.clone(),
                        message: message.clone(),
                    });
                }
                found.push((plugin, finding));
            }
            Err(error) => msg_warning!(Message::PluginTasksFailed(format!("{error:#}"))),
        }
    }
    let jira_issues = match jira_result {
        Ok(issues) => issues,
        Err(e) => {
            msg_warning!(Message::JiraFetchFailed(e.to_string()));
            Vec::new()
        }
    };

    let mut candidates: Vec<DiscoveryItem> = Vec::new();
    let inbox = Inbox::new()?;

    for task in incomplete_tasks {
        if is_ignored_name(&task.name, &ignore_names) {
            continue;
        }
        if today_names.contains(&normalize_task_name(&task.name)) {
            continue;
        }
        // The lasting form of the offer a sync makes once: an unfinished task
        // whose issue Jira resolved is marked, ticked, and proposed at 100%.
        let resolved_in_jira = match &task.issue_key {
            Some(key) => inbox
                .get_by_key(key)?
                .filter(|item| item.left_reason == Some(LeftReason::Resolved))
                .map(|item| item.resolution.unwrap_or_default()),
            None => None,
        };
        candidates.push(DiscoveryItem {
            source: TaskSource::Incomplete,
            task,
            reference: None,
            plugin: None,
            resolved_in_jira,
        });
    }

    for issue in jira_issues {
        let name = format!("{} {}", issue.key, issue.fields.summary);
        if is_ignored_name(&name, &ignore_names) {
            continue;
        }
        if today_names.contains(&normalize_task_name(&name)) {
            continue;
        }
        candidates.push(DiscoveryItem {
            source: TaskSource::Jira,
            task: Task::new(&name, "", Some(100)),
            reference: None,
            plugin: None,
            resolved_in_jira: None,
        });
    }

    for commit in commits.list {
        if is_ignored_name(&commit.subject, &ignore_names) || today_names.contains(&normalize_task_name(&commit.subject)) {
            continue;
        }
        candidates.push(DiscoveryItem {
            source: TaskSource::Commit,
            task: Task::new(&commit.subject, "", Some(100)),
            reference: Some(format!("{} {}", commit.repository, commit.hash)),
            plugin: None,
            resolved_in_jira: None,
        });
    }

    for (plugin, finding) in found {
        for task in finding.tasks {
            if is_ignored_name(&task.name, &ignore_names) {
                continue;
            }
            if today_names.contains(&normalize_task_name(&task.name)) {
                continue;
            }
            candidates.push(DiscoveryItem {
                source: TaskSource::Plugin,
                task: Task::new(&task.name, "", Some(100)),
                reference: task.reference,
                plugin: Some(plugin.clone()),
                resolved_in_jira: None,
            });
        }
    }

    let items = dedup_discovery_items(candidates);

    if items.is_empty() {
        msg_error!(Message::TasksNotFoundSad);
        return Ok(());
    }

    let incomplete_count = items.iter().filter(|i| i.source == TaskSource::Incomplete).count();
    let jira_count = items.iter().filter(|i| i.source == TaskSource::Jira).count();
    let commit_count = items.iter().filter(|i| i.source == TaskSource::Commit).count();
    let mut plugin_counts: Vec<(String, usize)> = Vec::new();
    for name in items.iter().filter_map(|i| i.plugin.as_deref()) {
        match plugin_counts.iter_mut().find(|(plugin, _)| plugin == name) {
            Some((_, count)) => *count += 1,
            None => plugin_counts.push((name.to_string(), 1)),
        }
    }

    msg_print!(
        Message::TasksDiscoverySummary {
            incomplete: incomplete_count,
            jira: jira_count,
            commits: commit_count,
            plugins: plugin_counts,
        },
        true
    );

    // Build one MultiSelect: incomplete first, optional separator, then the rest.
    let mut labels: Vec<String> = Vec::new();
    let mut index_map: Vec<Option<usize>> = Vec::new();
    // Ticked from the start: tasks whose issues Jira already resolved. That
    // is the one case where carrying the task on is very likely the answer.
    let mut ticked: Vec<bool> = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        if item.source == TaskSource::Incomplete {
            labels.push(format_discovery_item(item));
            index_map.push(Some(idx));
            ticked.push(item.resolved_in_jira.is_some());
        }
    }

    let has_rest = items.iter().any(|i| i.source != TaskSource::Incomplete);
    if incomplete_count > 0 && has_rest {
        labels.push(Message::TasksDiscoverySeparator.to_string());
        index_map.push(None);
        ticked.push(false);
    }

    for (idx, item) in items.iter().enumerate() {
        if item.source != TaskSource::Incomplete {
            labels.push(format_discovery_item(item));
            index_map.push(Some(idx));
            ticked.push(false);
        }
    }

    let selected = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt(Message::PromptSelectTasksToImport.to_string())
        .items(&labels)
        .defaults(&ticked)
        .interact()
        .unwrap_or_default();

    for sel in selected {
        let Some(item_idx) = index_map.get(sel).copied().flatten() else {
            continue; // separator or out of range
        };
        let Some(item) = items.get(item_idx) else {
            continue;
        };

        let mut task = item.task.clone();
        let was_done = task.completeness == Some(100);

        if item.source == TaskSource::Incomplete {
            msg_print!(Message::SelectingTask(task.name.clone()));

            if task.task_id.is_none() || task.task_id.is_some_and(|id| id == 0) {
                task.task_id = task.id;
            }

            // Resolved in Jira means finished, so that is the proposal; any
            // other unfinished task is proposed one step further along.
            let default_completeness = if item.resolved_in_jira.is_some() {
                100
            } else {
                (task.completeness.unwrap_or(0) + 1).min(100)
            };
            task.completeness = Some(
                Input::with_theme(&ColorfulTheme::default())
                    .allow_empty(true)
                    .with_prompt(Message::PromptTaskCompleteness.to_string())
                    .default(default_completeness)
                    .interact_text()
                    .unwrap(),
            );
            // What it took the day before is that day's.
            task.spent = None;
        }

        let _ = Tasks::new()?.insert(&task);

        // Carrying an unfinished Jira task to 100% is finishing it, and is
        // asked about like an edit that does the same - unless Jira resolved
        // the issue already, which is why the task was proposed at 100%.
        if item.source == TaskSource::Incomplete
            && !was_done
            && task.completeness == Some(100)
            && item.resolved_in_jira.is_none()
            && let Some(key) = &task.issue_key
        {
            jira_bridge::offer_after_done(key).await;
        }
    }

    // Optional: add selected discovery items to the persistent ignore list.
    let ignore_selected = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt(Message::PromptSelectTasksToIgnore.to_string())
        .items(&labels)
        .interact()
        .unwrap_or_default();

    if !ignore_selected.is_empty() {
        let mut names_to_ignore = Vec::new();
        for sel in ignore_selected {
            let Some(item_idx) = index_map.get(sel).copied().flatten() else {
                continue;
            };
            if let Some(item) = items.get(item_idx) {
                names_to_ignore.push(item.task.name.clone());
            }
        }

        if !names_to_ignore.is_empty() {
            let added = config.add_ignore_names(&names_to_ignore)?;
            if added > 0 {
                msg_success!(Message::TaskDiscoveryIgnoreNamesAdded(added));
            }
        }
    }

    Ok(())
}

/// Asks every plugin that finds tasks for the day's, side by side.
///
/// Each answer is kept with the plugin's name, failures too: one plugin that
/// cannot reach its server costs its own suggestions and nothing else.
async fn ask_plugins(finders: Vec<crate::libs::plugin::Plugin>, day: serde_json::Value) -> Vec<(String, Result<Finding>)> {
    let calls: Vec<_> = finders
        .into_iter()
        .map(|plugin| {
            let day = day.clone();
            let name = plugin.name.clone();
            (name, tokio::task::spawn_blocking(move || plugin_tasks::find(&plugin, day)))
        })
        .collect();
    let mut answers = Vec::with_capacity(calls.len());
    for (name, call) in calls {
        let answer = call.await.unwrap_or_else(|error| Err(anyhow::anyhow!("the plugin `{name}` stopped: {error}")));
        answers.push((name, answer));
    }
    answers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_prefers_incomplete_over_jira_over_a_plugins() {
        let items = vec![
            DiscoveryItem {
                source: TaskSource::Plugin,
                task: Task::new("New commit.", "", Some(100)),
                reference: Some("abc1234".into()),
                plugin: Some("gitlab".into()),
                resolved_in_jira: None,
            },
            DiscoveryItem {
                source: TaskSource::Jira,
                task: Task::new("New commit", "", Some(100)),
                reference: None,
                plugin: None,
                resolved_in_jira: None,
            },
            DiscoveryItem {
                source: TaskSource::Incomplete,
                task: Task::new(" New commit", "", Some(40)),
                reference: None,
                plugin: None,
                resolved_in_jira: None,
            },
        ];

        let deduped = dedup_discovery_items(items);
        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].source, TaskSource::Incomplete);
        assert_eq!(deduped[0].task.name, "New commit");
    }
}
