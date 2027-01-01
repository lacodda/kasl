//! Copies of the database, and putting one back.
//!
//! The database is one file, and the days in it are recorded nowhere else. So
//! a copy of it is taken without being asked for: once a day, by the watcher
//! or, where none runs, by the first command of the day; and before a newer
//! kasl changes the schema. They lie in `copies` beside the database and are
//! thinned out as they age, and the day's copy goes to a second folder too -
//! another disk, a synced folder - when `backup.folder` names one.
//!
//! A copy is an ordinary database file made by SQLite itself (`VACUUM INTO`):
//! whole whatever is being written meanwhile, and read through before it is
//! given its name, so what carries the name of a copy can be put back.
//! Why it is done this way: ADR 0032.
//!
//! ```rust,no_run
//! use kasl::libs::copies::{self, Why};
//!
//! # fn main() -> anyhow::Result<()> {
//! let taken = copies::take(Why::Kept)?;
//! println!("{}", taken.copy.path.display());
//! for copy in copies::list()? {
//!     println!("{} {}", copy.name, copy.bytes);
//! }
//! # Ok(())
//! # }
//! ```

use crate::db::db::DB_FILE_NAME;
use crate::db::migrations;
use crate::libs::config::Config;
use crate::libs::data_storage::DataStorage;
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tracing::{debug, warn};

/// The folder of the copies, beside the database.
pub const DIR: &str = "copies";

/// How the moment stands in a copy's name: UTC, so that names sort by age
/// through a change of the clocks.
const STAMP: &str = "%Y%m%dT%H%M%SZ";

/// How long one is kept that was made because something was about to change.
const KEPT_ASIDE_DAYS: i64 = 60;

/// How long a copy waits for a database somebody is writing.
const BUSY: Duration = Duration::from_secs(10);

/// How often the watcher asks whether the day has its copy.
const TICK: Duration = Duration::from_secs(10 * 60);

/// What a copy was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The day's, or one asked for with `kasl backup`.
    Kept,
    /// A newer kasl was about to bring the schema to this version.
    BeforeUpgrade(u32),
    /// Another copy was about to be put in its place.
    BeforeRestore,
    /// Either of the two, of a file that could not be read whole: its bytes as
    /// they were.
    Damaged,
}

impl Why {
    /// What the name of the file says of it.
    fn mark(self) -> String {
        match self {
            Why::Kept => String::new(),
            Why::BeforeUpgrade(to) => format!(".before-v{to}"),
            Why::BeforeRestore => ".before-restore".to_string(),
            Why::Damaged => ".damaged".to_string(),
        }
    }

    /// Why it was made, for a person choosing one; nothing for the day's.
    pub fn words(self) -> String {
        match self {
            Why::Kept => String::new(),
            Why::BeforeUpgrade(to) => format!("before schema {to}"),
            Why::BeforeRestore => "before a restore".to_string(),
            Why::Damaged => "damaged, as it was".to_string(),
        }
    }

    /// The word for it in a JSON document.
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Kept => "kept",
            Why::BeforeUpgrade(_) => "before_upgrade",
            Why::BeforeRestore => "before_restore",
            Why::Damaged => "damaged",
        }
    }

    fn read(mark: &str) -> Option<Why> {
        match mark {
            "" => Some(Why::Kept),
            ".before-restore" => Some(Why::BeforeRestore),
            ".damaged" => Some(Why::Damaged),
            _ => mark.strip_prefix(".before-v")?.parse().ok().map(Why::BeforeUpgrade),
        }
    }
}

/// One copy, as its file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub path: PathBuf,
    pub name: String,
    pub taken_at: DateTime<Utc>,
    /// The version of the schema in it.
    pub schema: u32,
    pub why: Why,
    pub bytes: u64,
}

impl Copy {
    /// Reads a copy by its name; anything else in the folder is not one.
    fn at(path: &Path) -> Option<Copy> {
        let name = path.file_name()?.to_str()?;
        let rest = name.strip_prefix("kasl-")?.strip_suffix(".db")?;
        let (stamp, rest) = rest.split_once(".v")?;
        let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        Some(Copy {
            path: path.to_path_buf(),
            name: name.to_string(),
            taken_at: NaiveDateTime::parse_from_str(stamp, STAMP).ok()?.and_utc(),
            schema: rest[..digits].parse().ok()?,
            why: Why::read(&rest[digits..])?,
            bytes: fs::metadata(path).ok()?.len(),
        })
    }

    /// What a person calls it: the moment in its name, or the file's name when
    /// that says no moment.
    pub fn stamp(&self) -> String {
        match self.name.strip_prefix("kasl-").and_then(|rest| rest.split_once(".v")) {
            Some((stamp, _)) => stamp.to_string(),
            None => self.name.clone(),
        }
    }

    /// The day it was taken on, by the clock on the wall.
    pub fn day(&self) -> NaiveDate {
        self.taken_at.with_timezone(&Local).date_naive()
    }
}

/// What came of taking a copy.
#[derive(Debug)]
pub struct Taken {
    pub copy: Copy,
    /// The copies that had their time.
    pub removed: Vec<Copy>,
    /// Where it went besides, when a second folder is named; or why it did not.
    pub elsewhere: Option<Result<PathBuf>>,
}

/// What a copy holds, for choosing one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holds {
    pub days: u32,
    pub last_day: Option<NaiveDate>,
    pub tasks: u32,
}

/// What came of putting a copy back.
#[derive(Debug)]
pub struct Restored {
    pub copy: Copy,
    pub holds: Holds,
    /// The database as it was, kept; `None` when there was none.
    pub kept: Option<Copy>,
}

fn database() -> Result<PathBuf> {
    DataStorage::new().get_path(DB_FILE_NAME)
}

/// The folder of the copies, whether or not there is one yet.
pub fn folder() -> PathBuf {
    DataStorage::new().base().join(DIR)
}

/// The second folder, when one is named.
pub fn second_folder() -> Option<PathBuf> {
    let folder = Config::read().ok()?.backup?.folder?;
    let folder = folder.trim();
    (!folder.is_empty()).then(|| PathBuf::from(folder))
}

/// The copies beside the database, the newest first.
pub fn list() -> Result<Vec<Copy>> {
    list_in(&folder())
}

/// The copies in a folder, the newest first; one that is not there has none.
pub fn list_in(folder: &Path) -> Result<Vec<Copy>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", folder.display())),
    };
    let mut copies: Vec<Copy> = entries.flatten().filter_map(|entry| Copy::at(&entry.path())).collect();
    copies.sort_by(|a, b| b.taken_at.cmp(&a.taken_at).then_with(|| b.name.cmp(&a.name)));
    Ok(copies)
}

/// Takes a copy now, carries it to the second folder, and lets the old ones go.
pub fn take(why: Why) -> Result<Taken> {
    let database = database()?;
    if !database.is_file() {
        bail!("there is no database to copy yet: {} is not there", database.display());
    }
    let folder = folder();
    let copy = copy_into(&database, &folder, why)?;
    Ok(Taken {
        elsewhere: second_folder().map(|second| carry(&copy, &second)),
        removed: thin_out(&folder)?,
        copy,
    })
}

/// Takes the day's copy unless the day has one; what the watcher asks for.
pub fn daily() -> Result<Option<Taken>> {
    let today = Local::now().date_naive();
    if !database()?.is_file() || list()?.iter().any(|copy| copy.why == Why::Kept && copy.day() == today) {
        return Ok(None);
    }
    take(Why::Kept).map(Some)
}

/// Keeps the day's copy for as long as the watcher runs.
///
/// Nothing that goes wrong here ends it: the day is still to be recorded, and
/// `kasl doctor` says how old the newest copy is.
pub async fn run() {
    // The copy the second folder has not got: the disk is not plugged in, the
    // network is not there yet.
    let mut owed: Option<Copy> = None;
    loop {
        tokio::time::sleep(TICK).await;
        let waiting = owed.take();
        match tokio::task::spawn_blocking(move || look(waiting)).await {
            Ok(Ok(still)) => owed = still,
            Ok(Err(error)) => warn!("The day's copy of the database was not taken: {error:#}"),
            Err(error) => warn!("The day's copy of the database was not taken: {error}"),
        }
    }
}

/// One look of the watcher: takes the day's copy if it is due, and answers the
/// one the second folder still has to get.
fn look(waiting: Option<Copy>) -> Result<Option<Copy>> {
    if let Some(taken) = daily()? {
        debug!("The day's copy of the database: {}", taken.copy.path.display());
        return Ok(match taken.elsewhere {
            Some(Err(error)) => {
                warn!("The day's copy did not get to the second folder: {error:#}");
                Some(taken.copy)
            }
            _ => None,
        });
    }
    let Some((copy, second)) = waiting.zip(second_folder()) else {
        return Ok(None);
    };
    Ok(carry(&copy, &second).is_err().then_some(copy))
}

/// Keeps the database as it is before its schema is brought up to date.
pub fn before_upgrade(database: &Path, to: u32) -> Result<Copy> {
    let folder = database.parent().unwrap_or(Path::new(".")).join(DIR);
    keep(database, &folder, Why::BeforeUpgrade(to))
}

/// Makes a copy of `database` in `folder` and gives it a name once it is proven.
fn copy_into(database: &Path, folder: &Path, why: Why) -> Result<Copy> {
    fs::create_dir_all(folder).with_context(|| format!("cannot make {}", folder.display()))?;
    // Able to write, so that a change a crash left half done is taken back
    // before it is copied; unable to make a database where there is none.
    let conn = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_WRITE).with_context(|| format!("{} does not open", database.display()))?;
    conn.busy_timeout(BUSY)?;
    let schema = migrations::get_db_version(&conn)?;

    let unfinished = Unfinished(folder.join(format!(".kasl-{}.part", std::process::id())));
    let _ = fs::remove_file(&unfinished.0);
    conn.execute("VACUUM INTO ?1", [unfinished.0.to_string_lossy().as_ref()])
        .with_context(|| format!("cannot copy {}", database.display()))?;
    ensure_whole(&unfinished.0)?;
    fs::OpenOptions::new().write(true).open(&unfinished.0)?.sync_all()?;
    name_it(&unfinished.0, folder, schema, why)
}

/// Gives a finished file the name of a copy.
///
/// The moment in it is what a person calls the copy by, so no two in a folder
/// have the same one: of two made within a second the later is given the next.
fn name_it(file: &Path, folder: &Path, schema: u32, why: Why) -> Result<Copy> {
    let taken: HashSet<String> = list_in(folder)?.iter().map(Copy::stamp).collect();
    let mut at = Utc::now();
    while taken.contains(&at.format(STAMP).to_string()) {
        at += chrono::Duration::seconds(1);
    }
    let path = folder.join(format!("kasl-{}.v{schema}{}.db", at.format(STAMP), why.mark()));
    fs::rename(file, &path).with_context(|| format!("cannot make {}", path.display()))?;
    Copy::at(&path).with_context(|| format!("{} is not the name of a copy", path.display()))
}

/// A file that goes away unless it was given its name.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Reads every page of a database; one that is not whole is an error.
fn ensure_whole(file: &Path) -> Result<()> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY).with_context(|| format!("{} does not open", file.display()))?;
    let found: Vec<String> = conn
        .prepare("PRAGMA integrity_check(3)")
        .and_then(|mut check| check.query_map([], |row| row.get(0))?.collect())
        .with_context(|| format!("{} cannot be read", file.display()))?;
    if found != ["ok"] {
        bail!("{} is damaged: {}", file.display(), found.join("; "));
    }
    Ok(())
}

/// Puts a copy into the second folder, whole or not at all.
fn carry(copy: &Copy, second: &Path) -> Result<PathBuf> {
    // Not made when it is gone: a disk that is not plugged in would get a
    // folder of its name on the disk that is.
    if !second.is_dir() {
        bail!("{} is not there", second.display());
    }
    let unfinished = Unfinished(second.join(format!(".kasl-{}.part", std::process::id())));
    fs::copy(&copy.path, &unfinished.0).with_context(|| format!("cannot write into {}", second.display()))?;
    fs::OpenOptions::new().write(true).open(&unfinished.0)?.sync_all()?;
    let path = second.join(&copy.name);
    fs::rename(&unfinished.0, &path).with_context(|| format!("cannot make {}", path.display()))?;
    thin_out(second)?;
    Ok(path)
}

/// Removes from a folder the copies that had their time, and says which.
fn thin_out(folder: &Path) -> Result<Vec<Copy>> {
    let mut removed = had_their_time(list_in(folder)?, Local::now().date_naive());
    removed.retain(|copy| match fs::remove_file(&copy.path) {
        Ok(()) => true,
        Err(error) => {
            warn!("{} stays: {error}", copy.path.display());
            false
        }
    });
    Ok(removed)
}

/// Which of the copies, the newest first, are not worth their place any more.
///
/// All of today's and yesterday's are kept, since two of a day are two moments
/// somebody chose; then one a day to the end of a week, one a week to the end
/// of a month, and one a month for half a year. A day spoilt is noticed soon,
/// and the older a loss the less it matters which day is come back to.
fn had_their_time(copies: Vec<Copy>, today: NaiveDate) -> Vec<Copy> {
    let (mut days, mut weeks, mut months) = (HashSet::new(), HashSet::new(), HashSet::new());
    copies
        .into_iter()
        .filter(|copy| {
            let day = copy.day();
            let age = (today - day).num_days();
            let kept = match (copy.why, age) {
                (Why::Kept, ..2) => true,
                (Why::Kept, ..7) => days.insert(day),
                (Why::Kept, ..35) => weeks.insert(day.iso_week()),
                (Why::Kept, ..190) => months.insert((day.year(), day.month())),
                (Why::Kept, _) => false,
                _ => age < KEPT_ASIDE_DAYS,
            };
            !kept
        })
        .collect()
}

/// Finds the copy a person named: `latest`, a name as listed or the beginning
/// of one, or the path of a file.
pub fn find(named: &str) -> Result<Copy> {
    let mut copies = list()?;
    if let Some(second) = second_folder() {
        let beside: HashSet<String> = copies.iter().map(|copy| copy.name.clone()).collect();
        copies.extend(list_in(&second).unwrap_or_default().into_iter().filter(|copy| !beside.contains(&copy.name)));
        copies.sort_by_key(|copy| std::cmp::Reverse(copy.taken_at));
    }
    if named == "latest" {
        // Not one set aside: the newest of those is what was just replaced.
        return copies
            .into_iter()
            .find(|copy| copy.why == Why::Kept)
            .context("there is no copy yet; `kasl backup` takes one");
    }
    let path = Path::new(named);
    if path.is_file() {
        return of_a_file(path);
    }
    let wanted = named.strip_prefix("kasl-").unwrap_or(named);
    let mut found = copies
        .into_iter()
        .filter(|copy| copy.name == named || copy.name.trim_start_matches("kasl-").starts_with(wanted));
    match (found.next(), found.next()) {
        (Some(copy), None) => Ok(copy),
        (Some(_), Some(_)) => bail!("`{named}` begins the name of more than one copy; `kasl restore` lists them"),
        _ => bail!("no copy is called `{named}`; `kasl restore` lists them"),
    }
}

/// A database a person names by its path, whatever it is called.
fn of_a_file(path: &Path) -> Result<Copy> {
    if let Some(copy) = Copy::at(path) {
        return Ok(copy);
    }
    let meta = fs::metadata(path)?;
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok(Copy {
        path: path.to_path_buf(),
        name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        taken_at: meta.modified()?.into(),
        schema: migrations::get_db_version(&conn)?,
        why: Why::Kept,
        bytes: meta.len(),
    })
}

/// What a database file holds.
pub fn holds(file: &Path) -> Result<Holds> {
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(BUSY)?;
    let (days, last_day) = conn.query_row("SELECT COUNT(*), MAX(date) FROM workdays", [], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(Holds {
        days,
        last_day,
        tasks: conn.query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))?,
    })
}

/// Whether a copy can be put back: whole, with kasl's tables in it, and not
/// written by a newer kasl. Says what is in it.
pub fn ensure_usable(copy: &Copy) -> Result<Holds> {
    ensure_whole(&copy.path)?;
    let latest = migrations::latest_version();
    let conn = Connection::open_with_flags(&copy.path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let schema = migrations::get_db_version(&conn)?;
    if schema == 0 {
        bail!("{} is not a kasl database", copy.path.display());
    }
    if schema > latest {
        bail!(
            "{} was written by a newer kasl: its schema is {schema}, and this kasl knows {latest}; run `{}` first",
            copy.path.display(),
            crate::libs::install::update_command()
        );
    }
    holds(&copy.path)
}

/// Puts a copy in the database's place, and keeps what was there.
///
/// Nothing may have the database open: the watcher is the caller's to stop.
pub fn restore(copy: &Copy) -> Result<Restored> {
    let holds = ensure_usable(copy)?;
    let database = database()?;
    let folder = folder();
    fs::create_dir_all(&folder)?;

    // Made ready before anything is moved, on the database's own disk, so that
    // the change itself is one rename.
    let ready = Unfinished(database.with_extension("db.part"));
    fs::copy(&copy.path, &ready.0).with_context(|| format!("cannot copy {}", copy.path.display()))?;
    fs::OpenOptions::new().write(true).open(&ready.0)?.sync_all()?;
    ensure_whole(&ready.0)?;

    let kept = match database.is_file() {
        true => Some(keep(&database, &folder, Why::BeforeRestore)?),
        false => None,
    };
    // What a crash left beside the old file must not be played into the new one.
    for beside in ["-journal", "-wal", "-shm"] {
        let mut name = database.clone().into_os_string();
        name.push(beside);
        let _ = fs::remove_file(PathBuf::from(name));
    }
    fs::rename(&ready.0, &database).with_context(|| {
        format!(
            "{} is open in another program - `kasl mcp` started by an assistant, a database viewer; close it and run this again",
            database.display()
        )
    })?;
    Ok(Restored {
        copy: copy.clone(),
        holds,
        kept,
    })
}

/// Keeps the database that is about to be changed: as a copy when it reads
/// whole, byte for byte when it does not.
fn keep(database: &Path, folder: &Path, why: Why) -> Result<Copy> {
    match copy_into(database, folder, why) {
        Ok(copy) => Ok(copy),
        // Somebody is in the middle of writing it: its bytes now are neither
        // what it was nor what it will be.
        Err(error) if is_busy(&error) => Err(error),
        Err(error) => {
            debug!("The database is kept as it is: {error:#}");
            let unfinished = Unfinished(folder.join(format!(".kasl-{}.part", std::process::id())));
            fs::copy(database, &unfinished.0).with_context(|| format!("cannot keep {}", database.display()))?;
            name_it(&unfinished.0, folder, 0, Why::Damaged)
        }
    }
}

/// Whether an error is another program holding the database.
fn is_busy(error: &anyhow::Error) -> bool {
    error.chain().filter_map(|cause| cause.downcast_ref::<rusqlite::Error>()).any(|error| {
        matches!(
            error.sqlite_error_code(),
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn taken(on: NaiveDate, hour: u32, why: Why) -> Copy {
        // Noon is the same day in every zone a test machine is likely to be in.
        let taken_at = on.and_hms_opt(hour, 0, 0).unwrap().and_local_timezone(Local).earliest().unwrap().to_utc();
        let name = format!("kasl-{}.v31{}.db", taken_at.format(STAMP), why.mark());
        Copy {
            path: PathBuf::from(&name),
            name,
            taken_at,
            schema: 31,
            why,
            bytes: 0,
        }
    }

    #[test]
    fn a_name_says_when_what_schema_and_why() {
        let dir = tempfile::tempdir().unwrap();
        for (name, schema, why) in [
            ("kasl-20270101T091230Z.v31.db", 31, Why::Kept),
            ("kasl-20270101T091230Z.v9.before-v31.db", 9, Why::BeforeUpgrade(31)),
            ("kasl-20270101T091230Z.v31.before-restore.db", 31, Why::BeforeRestore),
            ("kasl-20270101T091230Z.v0.damaged.db", 0, Why::Damaged),
        ] {
            let path = dir.path().join(name);
            fs::write(&path, "").unwrap();
            let copy = Copy::at(&path).unwrap_or_else(|| panic!("{name} is a copy"));
            assert_eq!((copy.schema, copy.why), (schema, why), "{name}");
            assert_eq!(copy.taken_at.to_rfc3339(), "2027-01-01T09:12:30+00:00");
        }
        for other in [
            "kasl.db",
            "kasl-20270101T091230Z.v31.db.part",
            "kasl-yesterday.v31.db",
            "kasl-20270101T091230Z.v31.mine.db",
        ] {
            let path = dir.path().join(other);
            fs::write(&path, "").unwrap();
            assert_eq!(Copy::at(&path), None, "{other}");
        }
    }

    /// A year of days, a copy each, thinned out every day as the watcher does.
    #[test]
    fn a_year_of_copies_leaves_days_then_weeks_then_months() {
        let today = day("2026-12-31");
        let mut kept: Vec<Copy> = Vec::new();
        for back in (0..365).rev() {
            let on = today - chrono::Duration::days(back);
            kept.insert(0, taken(on, 12, Why::Kept));
            let gone = had_their_time(kept.clone(), on);
            kept.retain(|copy| !gone.contains(copy));
        }
        let ages: Vec<i64> = kept.iter().map(|copy| (today - copy.day()).num_days()).collect();
        assert_eq!(ages[..7], [0, 1, 2, 3, 4, 5, 6], "a week of days: {ages:?}");
        assert!(ages.len() <= 20, "a year leaves {} copies: {ages:?}", ages.len());
        // No gap is longer than the step of its age.
        for pair in ages.windows(2) {
            let (newer, older) = (pair[0], pair[1]);
            let step = if older < 7 {
                1
            } else if older < 35 {
                7
            } else {
                62
            };
            assert!(older - newer <= step, "{newer} days ago and then {older}: {ages:?}");
        }
        assert!(*ages.last().unwrap() > 150, "half a year back can be come back to: {ages:?}");
    }

    #[test]
    fn of_an_older_day_the_last_is_kept_and_what_was_set_aside_stays_by_it() {
        let today = day("2026-12-31");
        let ago = |days: i64| today - chrono::Duration::days(days);
        let copies = vec![
            taken(today, 18, Why::Kept),
            taken(today, 9, Why::Kept),
            taken(ago(1), 9, Why::Kept),
            taken(ago(1), 8, Why::Kept),
            taken(ago(2), 18, Why::Kept),
            taken(ago(2), 17, Why::BeforeRestore),
            taken(ago(2), 9, Why::Kept),
            taken(ago(59), 12, Why::BeforeUpgrade(31)),
            taken(ago(60), 12, Why::BeforeUpgrade(30)),
        ];
        let gone = had_their_time(copies.clone(), today);
        assert_eq!(gone, [copies[6].clone(), copies[8].clone()]);
    }
}
