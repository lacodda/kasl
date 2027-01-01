//! The commits somebody made, read from the repositories on this machine.
//!
//! `git.repositories` in the configuration names them: a repository each, or a
//! folder that holds several. `git log` is what reads them - the git that is
//! installed, as it stands on the disk. Nothing is fetched, nothing is written
//! into a repository, and what is found is only shown: the summary of
//! `kasl standup`, the text of `kasl report`, the list of `kasl task find`. It
//! is in no JSON document, so no plugin and no server is handed it.
//!
//! A commit is somebody's by its author's address, and of a moment by the
//! author's date: a branch rebased the next morning does not move yesterday's
//! work into today.

use crate::libs::config::GitConfig;
use crate::libs::data_storage::from_home;
use crate::libs::messages::Message;
use crate::libs::task::normalize_task_name;
use crate::libs::{anon, output};
use chrono::{DateTime, Days, Local, NaiveDateTime, TimeZone};
use std::collections::{BTreeSet, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The most repositories read at once. Starting git is what takes the time,
/// a tenth of a second where programs are scanned as they start.
const AT_ONCE: usize = 16;

/// How long all of them may take. A repository on a share that is not there
/// answers after a minute or not at all.
const PATIENCE: Duration = Duration::from_secs(10);

/// What git prints between the parts of a line; no subject has it.
const BETWEEN: char = '\u{1f}';

/// The one fault that is not a repository's own, and is said once.
const NO_GIT: &str = "git is not installed, or not on the PATH";

/// How git answers a question about a setting that is not there.
const SILENCE: &str = "git failed without a word";

/// One commit of theirs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// The name of the repository's folder.
    pub repository: String,
    /// The hash as far as it is usually quoted.
    pub hash: String,
    /// When it was written, by this machine's clock.
    pub at: NaiveDateTime,
    /// The first line of its message.
    pub subject: String,
}

/// What was found, and what could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Commits {
    /// By repository, in order of time in each.
    pub list: Vec<Commit>,
    /// A sentence for each place that gave nothing because of a fault.
    pub problems: Vec<String>,
}

impl Commits {
    /// The commits no task of `names` was made of.
    ///
    /// `kasl task find` makes a task of a commit under the commit's subject,
    /// and one thing is told once.
    pub fn without<'a>(&self, names: impl Iterator<Item = &'a str>) -> Vec<&Commit> {
        let told: HashSet<String> = names.map(normalize_task_name).collect();
        self.list
            .iter()
            .filter(|commit| !told.contains(&normalize_task_name(&commit.subject)))
            .collect()
    }
}

/// Says which repositories gave nothing, beside the output: a standup goes into
/// a note or a pipe, and a warning is no part of it.
pub fn say(problems: &[String]) {
    if anon::on() && !problems.is_empty() {
        // A path is a word of theirs, and the complaints are made of paths.
        let some = format!("{} of the folders in `git.repositories`", problems.len());
        return output::emit_aside(output::Kind::Warning, &Message::CommitsNotRead(some));
    }
    for problem in problems {
        output::emit_aside(output::Kind::Warning, &Message::CommitsNotRead(problem.clone()));
    }
}

/// The commits written between two moments, the second not included.
///
/// Never an error: a repository that cannot be read is a sentence in
/// [`Commits::problems`], and the day is told without it.
pub fn between(git: &GitConfig, from: NaiveDateTime, to: NaiveDateTime) -> Commits {
    let mut found = Commits::default();
    let mut repositories = BTreeSet::new();
    for folder in &git.repositories {
        match repositories_in(&from_home(folder.trim())) {
            Ok(there) => repositories.extend(there),
            Err(why) => found.problems.push(why),
        }
    }
    if repositories.is_empty() {
        return found;
    }

    let authors: Vec<String> = git.authors.iter().map(|address| plain(address)).filter(|address| !address.is_empty()).collect();
    for (repository, read) in read_all(repositories, authors, from) {
        match read {
            Ok(commits) => found.list.extend(commits),
            Err(why) if why == NO_GIT => found.problems = vec![why],
            Err(why) => found.problems.push(format!("{}: {why}", repository.display())),
        }
    }
    found.list.retain(|commit| commit.at >= from && commit.at < to);
    found
        .list
        .sort_by(|a, b| (&a.repository, a.at, &a.subject).cmp(&(&b.repository, b.at, &b.subject)));
    // A commit picked onto another branch, and a second clone or worktree of
    // the same repository, hold one piece of work.
    let mut told = HashSet::new();
    found.list.retain(|commit| told.insert((commit.at, commit.subject.clone())));
    found
}

/// The repository a folder is, or the ones right inside it.
fn repositories_in(folder: &Path) -> Result<Vec<PathBuf>, String> {
    if is_repository(folder) {
        return Ok(vec![folder.to_path_buf()]);
    }
    let inside = std::fs::read_dir(folder).map_err(|error| format!("{} cannot be opened: {error}", folder.display()))?;
    let found: Vec<PathBuf> = inside.flatten().map(|entry| entry.path()).filter(|path| is_repository(path)).collect();
    if found.is_empty() {
        return Err(format!("{} is no git repository, and holds none", folder.display()));
    }
    Ok(found)
}

/// Whether git would work in `folder` itself. `.git` is a file in a worktree,
/// and a bare repository is the folder's own.
fn is_repository(folder: &Path) -> bool {
    folder.join(".git").exists() || (folder.join("HEAD").is_file() && folder.join("objects").is_dir())
}

type Read = (PathBuf, Result<Vec<Commit>, String>);

/// Reads every repository, several at once, and waits for no one longer than [`PATIENCE`].
fn read_all(repositories: BTreeSet<PathBuf>, authors: Vec<String>, since: NaiveDateTime) -> Vec<Read> {
    let mut waiting = repositories.clone();
    let left = Arc::new(Mutex::new(repositories.into_iter().collect::<VecDeque<_>>()));
    let (tell, told) = mpsc::channel::<Read>();
    let at_once = std::thread::available_parallelism().map_or(4, usize::from).clamp(4, AT_ONCE);
    for _ in 0..at_once.min(waiting.len()) {
        let (left, tell, authors) = (Arc::clone(&left), tell.clone(), authors.clone());
        std::thread::spawn(move || {
            loop {
                // Taken in a statement of its own: the lock is not held while git runs.
                let next = left.lock().ok().and_then(|mut left| left.pop_front());
                let Some(repository) = next else { return };
                let read = read_one(&repository, &authors, since);
                if tell.send((repository, read)).is_err() {
                    return;
                }
            }
        });
    }
    drop(tell);

    let until = Instant::now() + PATIENCE;
    let mut read = Vec::new();
    while !waiting.is_empty() {
        match told.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(one) => {
                waiting.remove(&one.0);
                read.push(one);
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }
    let silent = waiting
        .into_iter()
        .map(|repository| (repository, Err(format!("no answer in {} seconds", PATIENCE.as_secs()))));
    read.extend(silent);
    read
}

/// The commits of one repository from about `since` on, whoever else is in it left out.
fn read_one(repository: &Path, authors: &[String], since: NaiveDateTime) -> Result<Vec<Commit>, String> {
    // `--since` goes by the committer's date, which is never long before the
    // author's; the day more is for clocks that disagree.
    let since = Local
        .from_local_datetime(&(since - Days::new(1)))
        .earliest()
        .map_or(0, |since| since.timestamp());
    let log = run(git(repository)
        .args(["log", "--no-merges", "--ignore-missing"])
        .arg(format!("--since=@{}", since.max(0)))
        .arg(format!("--format=%h{BETWEEN}%at{BETWEEN}%ae{BETWEEN}%aE{BETWEEN}%s"))
        // The local branches, and what is checked out on none of them.
        .args(["HEAD", "--branches"]))?;
    // Most of a folder's repositories are quiet on a given day, and need no
    // second question.
    if log.trim().is_empty() {
        return Ok(Vec::new());
    }

    let own;
    let authors = if authors.is_empty() {
        let address = match run(git(repository).args(["config", "user.email"])) {
            Ok(address) => plain(&address),
            Err(why) if why == SILENCE => String::new(),
            Err(why) => return Err(why),
        };
        if address.is_empty() {
            return Err("git has no `user.email` here, so none of its commits is known to be yours; `git.authors` names your addresses".to_string());
        }
        own = [address];
        &own[..]
    } else {
        authors
    };
    let name = repository.file_name().unwrap_or(repository.as_os_str()).to_string_lossy().into_owned();
    Ok(log.lines().filter_map(|line| commit(line, &name, authors)).collect())
}

/// One line of the log, when it is of one of `authors`: under the address in
/// the commit, or the one a `.mailmap` gives for it.
fn commit(line: &str, repository: &str, authors: &[String]) -> Option<Commit> {
    let mut parts = line.splitn(5, BETWEEN);
    let (hash, at, written, mapped, subject) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if !authors.contains(&plain(written)) && !authors.contains(&plain(mapped)) {
        return None;
    }
    let at = DateTime::from_timestamp(at.parse().ok()?, 0)?;
    let subject = subject.trim();
    Some(Commit {
        repository: repository.to_string(),
        hash: hash.to_string(),
        at: at.with_timezone(&Local).naive_local(),
        subject: if subject.is_empty() { "(no message)" } else { subject }.to_string(),
    })
}

fn plain(address: &str) -> String {
    address.trim().to_lowercase()
}

/// git in `repository`, told to read what is there and to ask for nothing.
fn git(repository: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(repository)
        .args(["--no-pager", "-c", "log.showSignature=false", "-c", "i18n.logOutputEncoding=UTF-8"])
        // Run from a git hook, kasl has the hook's repository in its environment.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        // A partial clone would otherwise go to its server for what it lacks.
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("LC_ALL", "C")
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// What git printed, or the first thing it complained of.
fn run(command: &mut Command) -> Result<String, String> {
    let output = command.output().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => NO_GIT.to_string(),
        _ => format!("git does not start: {error}"),
    })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let complaint = String::from_utf8_lossy(&output.stderr);
    let first = complaint.lines().find(|line| !line.trim().is_empty()).unwrap_or(SILENCE);
    Err(first.trim_start_matches("fatal: ").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(address: &str, mapped: &str, subject: &str) -> String {
        ["4da250f", "1786507500", address, mapped, subject].join(&BETWEEN.to_string())
    }

    #[test]
    fn a_commit_is_theirs_by_either_address() {
        let authors = ["ada@example.com".to_string()];
        let theirs = |address, mapped| commit(&line(address, mapped, "Draw the map"), "orbit", &authors).is_some();
        assert!(theirs("Ada@Example.com", "ada@example.com"));
        assert!(theirs("ada@old.example.com", "ada@example.com"), "through a .mailmap");
        assert!(theirs("ada@example.com", "ada@new.example.com"), "the address in the commit itself");
        assert!(!theirs("bob@example.com", "bob@example.com"));
    }

    #[test]
    fn a_subject_is_whole_whatever_is_in_it() {
        let authors = ["ada@example.com".to_string()];
        let odd = commit(&line("ada@example.com", "ada@example.com", "fix: a\tb | c"), "orbit", &authors).unwrap();
        assert_eq!(odd.subject, "fix: a\tb | c");
        let none = commit(&line("ada@example.com", "ada@example.com", ""), "orbit", &authors).unwrap();
        assert_eq!(none.subject, "(no message)");
    }

    #[test]
    fn a_commit_a_task_was_made_of_is_told_once() {
        let at = NaiveDateTime::default();
        let one = |subject: &str| Commit {
            repository: "orbit".into(),
            hash: "4da250f".into(),
            at,
            subject: subject.into(),
        };
        let commits = Commits {
            list: vec![one("Draw the map"), one("Fix the tide tables")],
            problems: vec![],
        };
        let left = commits.without(["draw the map."].into_iter());
        assert_eq!(left.iter().map(|commit| commit.subject.as_str()).collect::<Vec<_>>(), ["Fix the tide tables"]);
    }
}
