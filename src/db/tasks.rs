//! Task table access: CRUD plus the filtered queries behind `TaskFilter`.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::db::tasks::Tasks;
//! use kasl::libs::task::Task;
//!
//! let mut tasks = Tasks::new()?;
//! let task = Task::new("Review code", "Check PR #123", Some(75));
//! tasks.insert(&task)?;
//! # Ok(())
//! # }
//! ```

use super::day_bounds::DayBounds;
use super::db::Db;
use super::pauses::stamp;
use super::trash::{self, Kind};
use crate::libs::messages::Message;
use crate::libs::task::{Task, TaskFilter};
use crate::msg_error_anyhow;
use anyhow::Result;
use chrono::{Days, Local, NaiveDate};
use rusqlite::{Connection, Statement, ToSql, params};
use std::collections::HashMap;
use std::vec;

const SCHEMA_TASKS: &str = "CREATE TABLE IF NOT EXISTS tasks (
    id INTEGER NOT NULL PRIMARY KEY,
    task_id INTEGER NOT NULL ON CONFLICT REPLACE DEFAULT 0,
    timestamp TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
    name TEXT NOT NULL,
    comment TEXT,
    completeness INTEGER NOT NULL ON CONFLICT REPLACE DEFAULT 100,
    excluded_from_search BOOLEAN NOT NULL ON CONFLICT REPLACE DEFAULT FALSE
);";

// A day that goes on with a task has its estimate, whichever way it got there,
// unless it says its own; 0 says there is none.
const INSERT_TASK: &str =
    "INSERT INTO tasks (task_id, timestamp, name, comment, completeness, excluded_from_search, issue_key, estimate_minutes, spent_minutes) VALUES
    (?1, datetime(CURRENT_TIMESTAMP, 'localtime'), ?2, ?3, ?4, ?5, ?6,
     NULLIF(COALESCE(?7, (SELECT estimate_minutes FROM tasks WHERE task_id = ?1 AND task_id <> 0 ORDER BY timestamp DESC, id DESC LIMIT 1)), 0),
     NULLIF(?8, 0)) RETURNING id";
const UPDATE_TASK_ID: &str = "UPDATE tasks SET task_id = ? WHERE id = ?";
const SELECT_TASKS: &str = "SELECT * FROM tasks";
// Between the day's bounds: a task written at one in the morning is the day before's.
const WHERE_DATE: &str = "WHERE datetime(timestamp) >= ?1 AND datetime(timestamp) < ?2";
const WHERE_ID_IN: &str = "WHERE id IN";

/// How many days back a task left unfinished is still offered.
const INCOMPLETE_FOR: Days = Days::new(15);

// Incomplete = where a task got to in the last 15 days is under 100%, and it
// was not already written down again today.
const WHERE_INCOMPLETE: &str = "WHERE completeness < 100
  AND datetime(timestamp) >= ?1 AND datetime(timestamp) < ?2
  AND NOT EXISTS (SELECT 1 FROM tasks later WHERE later.task_id = tasks.task_id AND (later.timestamp, later.id) > (tasks.timestamp, tasks.id))
  ORDER BY timestamp, id";

// Left open = written that day, under 100%, and not carried on since.
const WHERE_LEFT_OPEN: &str = "WHERE datetime(timestamp) >= ?1 AND datetime(timestamp) < ?2 AND completeness < 100
  AND NOT EXISTS (SELECT 1 FROM tasks later WHERE later.task_id = tasks.task_id AND (later.timestamp, later.id) > (tasks.timestamp, tasks.id))
  ORDER BY timestamp, id";

const WHERE_ISSUE_KEY: &str = "WHERE issue_key = ?1";
// A tag is on the task - the chain of its daily rows - so every row of a
// tagged chain matches, the second day's as much as the first.
const WHERE_TAG: &str = "WHERE task_id IN (SELECT tt.task_id FROM task_tags tt JOIN tags t ON tt.tag_id = t.id WHERE t.name = ?1)";
const WHERE_TAGS: &str = "WHERE task_id IN (SELECT tt.task_id FROM task_tags tt JOIN tags t ON tt.tag_id = t.id WHERE t.name IN";
const SELECT_COUNT_BY_ID: &str = "SELECT COUNT(*) FROM tasks WHERE id = ?";
const UPDATE_TASK: &str =
    "UPDATE tasks SET name = ?1, comment = ?2, completeness = ?3, estimate_minutes = NULLIF(?4, 0), spent_minutes = NULLIF(?5, 0) WHERE id = ?6";
const SPENT_BEFORE: &str = "SELECT COALESCE(SUM(spent_minutes), 0) FROM tasks WHERE task_id = ?1 AND datetime(timestamp) < ?2";

/// Task table access; remembers the last inserted id for chaining.
#[derive(Debug)]
pub struct Tasks {
    pub conn: Connection,

    /// Id of the most recently inserted task, for `get` chaining.
    pub id: Option<i32>,
}

impl Tasks {
    /// Opens the database and ensures the tasks table exists.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::db::tasks::Tasks;
    ///
    /// let mut tasks = Tasks::new()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn new() -> Result<Self> {
        let db = Db::new()?;
        db.conn.execute(SCHEMA_TASKS, [])?;
        Ok(Self { conn: db.conn, id: None })
    }

    /// Inserts the task, storing the assigned id for chaining.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::db::tasks::Tasks;
    /// use kasl::libs::task::Task;
    ///
    /// let mut tasks = Tasks::new()?;
    /// let task = Task::new("Code review", "Review PR #123", Some(50));
    /// let saved = tasks.insert(&task)?.get()?; // Method chaining
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// A task that continues no chain starts its own: `task_id` becomes the
    /// new row's id. Leaving it at the column default of 0 made every such
    /// task one task to the queries that group by chain.
    pub fn insert(&mut self, task: &Task) -> Result<&mut Self> {
        let id: i32 = self.conn.query_row(
            INSERT_TASK,
            params![
                task.task_id,
                task.name,
                task.comment,
                task.completeness,
                task.excluded_from_search,
                task.issue_key,
                task.estimate,
                task.spent
            ],
            |row| row.get(0),
        )?;
        if task.task_id.is_none_or(|chain| chain == 0) {
            self.conn.execute(UPDATE_TASK_ID, params![id, id])?;
        }
        self.id = Some(id);

        Ok(self)
    }

    /// Fetches the most recently inserted task.
    ///
    /// ```rust,no_run
    /// # use kasl::db::tasks::Tasks;
    /// use kasl::libs::task::Task;
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// let mut tasks = Tasks::new()?;
    /// let task = Task::new("New task", "Description", Some(100));
    /// let inserted_tasks = tasks.insert(&task)?
    ///                          .get()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get(&mut self) -> Result<Vec<Task>> {
        let id = self.id()?;
        self.fetch(TaskFilter::ByIds(vec![id]))
    }

    /// The id of the most recently inserted task.
    pub fn id(&self) -> Result<i32> {
        self.id.ok_or_else(|| msg_error_anyhow!(Message::NoIdSet))
    }

    /// Runs the query for the given filter and attaches each task's tags.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::db::tasks::Tasks;
    /// use kasl::libs::task::TaskFilter;
    /// use chrono::Local;
    ///
    /// let mut tasks = Tasks::new()?;
    ///
    /// let all_tasks = tasks.fetch(TaskFilter::All)?;
    /// let today = tasks.fetch(TaskFilter::Date(Local::now().date_naive()))?;
    /// let urgent = tasks.fetch(TaskFilter::ByTag("urgent".to_string()))?;
    /// let incomplete = tasks.fetch(TaskFilter::Incomplete)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn fetch(&mut self, filter: TaskFilter) -> Result<Vec<Task>> {
        let bounds = || DayBounds::read_in(&self.conn);
        // From the beginning of one day to the end of another.
        let between = |from: NaiveDate, to: NaiveDate| -> Result<Vec<Box<dyn ToSql>>> {
            let bounds = bounds()?;
            Ok(vec![Box::new(stamp(bounds.begins(from))), Box::new(stamp(bounds.ends(to)))])
        };
        let (mut stmt, params): (Statement, Vec<Box<dyn ToSql>>) = match filter {
            TaskFilter::All => (self.conn.prepare(SELECT_TASKS)?, vec![]),
            TaskFilter::Date(date) => (self.conn.prepare(&format!("{} {}", SELECT_TASKS, WHERE_DATE))?, between(date, date)?),
            TaskFilter::Incomplete => {
                let today = bounds()?.of(Local::now().naive_local());
                let lately = between(today - INCOMPLETE_FOR, today - Days::new(1))?;
                (self.conn.prepare(&format!("{} {}", SELECT_TASKS, WHERE_INCOMPLETE))?, lately)
            }
            TaskFilter::LeftOpen(date) => (self.conn.prepare(&format!("{} {}", SELECT_TASKS, WHERE_LEFT_OPEN))?, between(date, date)?),
            TaskFilter::ByIds(ids) => {
                let ids_params: Vec<Box<dyn ToSql>> = ids.clone().into_iter().map(|id| Box::new(id) as Box<dyn ToSql>).collect();
                (self.conn.prepare(&Self::query_by_ids(&ids))?, ids_params)
            }
            TaskFilter::ByTag(tag_name) => (self.conn.prepare(&format!("{} {}", SELECT_TASKS, WHERE_TAG))?, vec![Box::new(tag_name)]),
            TaskFilter::ByIssueKey(key) => (self.conn.prepare(&format!("{} {}", SELECT_TASKS, WHERE_ISSUE_KEY))?, vec![Box::new(key)]),
            TaskFilter::ByTags(tag_names) => {
                let placeholders = vec!["?"; tag_names.len()].join(", ");
                let query = format!("{} {} ({}))", SELECT_TASKS, WHERE_TAGS, placeholders);
                let params: Vec<Box<dyn ToSql>> = tag_names.into_iter().map(|name| Box::new(name) as Box<dyn ToSql>).collect();
                (self.conn.prepare(&query)?, params)
            }
        };

        let params_refs: Vec<&dyn ToSql> = params.iter().map(|p| &**p).collect();
        let task_iter = stmt.query_map(&params_refs[..], |row| {
            Ok(Task {
                id: row.get(0)?,
                task_id: row.get(1)?,
                timestamp: row.get(2)?,
                name: row.get(3)?,
                comment: row.get(4)?,
                completeness: row.get(5)?,
                excluded_from_search: row.get(6)?,
                // By name, not position: a migration that adds or drops a
                // column would shift it.
                issue_key: row.get("issue_key")?,
                estimate: row.get("estimate_minutes")?,
                spent: row.get("spent_minutes")?,
                tags: vec![], // Tags will be populated in the next step
            })
        })?;

        let mut tasks = Vec::new();
        for task_result in task_iter {
            tasks.push(task_result?);
        }

        // Enrich tasks with tag information
        let mut tags_db = crate::db::tags::Tags::new()?;
        for task in &mut tasks {
            if let Some(task_id) = task.id {
                task.tags = tags_db.get_tags_by_task(task_id)?;
            }
        }

        Ok(tasks)
    }

    /// Builds `SELECT ... WHERE id IN (?, ?, ...)` with one placeholder per id.
    fn query_by_ids(ids: &[i32]) -> String {
        format!("{} {} ({})", SELECT_TASKS, WHERE_ID_IN, vec!["?"; ids.len()].join(", "))
    }

    /// Deletes one task; returns the number of rows removed. The row goes
    /// to the trash, where `kasl undo` finds it.
    ///
    /// ```rust,no_run
    /// # use kasl::db::tasks::Tasks;
    /// # fn main() -> anyhow::Result<()> {
    /// let mut tasks = Tasks::new()?;
    /// let task_id = 1;
    /// let deleted_count = tasks.delete(task_id)?;
    /// if deleted_count > 0 {
    ///     println!("Task deleted successfully");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn delete(&mut self, id: i32) -> Result<usize> {
        self.delete_many(&[id])
    }

    /// Deletes several tasks as one operation of the trash, so `kasl undo`
    /// puts them back together; unknown ids are simply not counted, and an
    /// empty slice is a no-op.
    ///
    /// ```rust,no_run
    /// # use kasl::db::tasks::Tasks;
    /// # fn main() -> anyhow::Result<()> {
    /// let mut tasks = Tasks::new()?;
    /// let ids_to_delete = vec![101, 102, 103];
    /// let deleted_count = tasks.delete_many(&ids_to_delete)?;
    /// println!("Deleted {} tasks", deleted_count);
    /// # Ok(())
    /// # }
    /// ```
    pub fn delete_many(&mut self, ids: &[i32]) -> Result<usize> {
        let ids: Vec<i64> = ids.iter().map(|id| i64::from(*id)).collect();
        trash::remove(&self.conn, Kind::Task, &ids)
    }

    /// True when a task with this id exists.
    ///
    /// ```rust,no_run
    /// # use kasl::db::tasks::Tasks;
    /// # fn main() -> anyhow::Result<()> {
    /// let mut tasks = Tasks::new()?;
    /// let task_id = 1;
    /// if tasks.exists(task_id)? {
    ///     println!("Task exists and can be updated");
    /// } else {
    ///     println!("Task not found");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn exists(&mut self, id: i32) -> Result<bool> {
        let count: i32 = self.conn.query_row(SELECT_COUNT_BY_ID, params![id], |row| row.get(0))?;
        Ok(count > 0)
    }

    /// Updates name, comment and completeness; identity fields and tag
    /// links stay as they are. Errors when the task has no id or no longer
    /// exists.
    ///
    /// ```rust,no_run
    /// # use kasl::db::tasks::Tasks;
    /// # fn main() -> anyhow::Result<()> {
    /// let mut tasks = Tasks::new()?;
    /// let task_id = 1;
    /// let mut task = tasks.get_by_id(task_id)?.unwrap();
    /// task.name = "Updated task name".to_string();
    /// task.completeness = Some(75);
    /// tasks.update(&task)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn update(&mut self, task: &Task) -> Result<()> {
        let id = task.id.ok_or_else(|| msg_error_anyhow!(Message::NoIdSet))?;

        let affected = self
            .conn
            .execute(UPDATE_TASK, params![task.name, task.comment, task.completeness, task.estimate, task.spent, id])?;

        if affected == 0 {
            return Err(msg_error_anyhow!(Message::TaskUpdateFailed));
        }

        Ok(())
    }

    /// How many minutes each of these chains took on the days before `date`,
    /// as far as somebody said.
    pub fn spent_before(&self, chains: &[i32], date: NaiveDate) -> Result<HashMap<i32, u32>> {
        let begins = stamp(DayBounds::read_in(&self.conn)?.begins(date));
        let mut asked = self.conn.prepare(SPENT_BEFORE)?;
        chains
            .iter()
            .map(|chain| Ok((*chain, asked.query_row(params![chain, begins], |row| row.get(0))?)))
            .collect()
    }

    /// Fetches one task by id, tags included.
    ///
    /// ```rust,no_run
    /// # use kasl::db::tasks::Tasks;
    /// # fn main() -> anyhow::Result<()> {
    /// let mut tasks = Tasks::new()?;
    /// if let Some(task) = tasks.get_by_id(42)? {
    ///     println!("Found task: {}", task.name);
    /// } else {
    ///     println!("Task with ID 42 not found");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_by_id(&mut self, id: i32) -> Result<Option<Task>> {
        let mut tasks = self.fetch(TaskFilter::ByIds(vec![id]))?;
        Ok(tasks.pop())
    }
}
