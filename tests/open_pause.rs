//! The pause the running watcher has open, told apart from one an earlier
//! watcher left open when it was killed mid-pause - a row that keeps
//! `end IS NULL` for good, and must not read as a break happening now.

use chrono::{Duration, Local, Timelike};
use kasl::db::pauses::{Pauses, left_open_in};
use serial_test::serial;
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

#[test]
#[serial]
fn only_the_running_watchers_pause_is_open() {
    let _dir = sandbox();
    let pauses = Pauses::new().unwrap();
    let now = Local::now().naive_local().with_nanosecond(0).unwrap();
    let watcher_started = now - Duration::hours(1);

    pauses.insert_start_with_time(now - Duration::hours(3)).unwrap();
    assert_eq!(
        pauses.open_since(watcher_started).unwrap(),
        None,
        "a pause left open by an earlier watcher is not a break now"
    );

    let started = now - Duration::minutes(12);
    pauses.insert_start_with_time(started).unwrap();
    assert_eq!(pauses.open_since(watcher_started).unwrap(), Some(started));

    pauses.insert_end().unwrap();
    assert_eq!(pauses.open_since(watcher_started).unwrap(), None, "a closed pause is over");
}

#[test]
#[serial]
fn a_pause_stamped_in_the_watchers_first_second_is_its_own() {
    // Stamps are whole seconds and the PID file's time is not: a pause
    // stamped 10:00:00 belongs to a watcher that started at 10:00:00.7.
    let _dir = sandbox();
    let pauses = Pauses::new().unwrap();
    let second = Local::now().naive_local().with_nanosecond(0).unwrap() - Duration::minutes(5);
    pauses.insert_start_with_time(second).unwrap();

    let watcher_started = second + Duration::milliseconds(700);
    assert_eq!(pauses.open_since(watcher_started).unwrap(), Some(second));
}

/// Writes the last moment a watcher was seen in the newest open pause.
fn seen_at(pauses: &Pauses, at: chrono::NaiveDateTime) {
    let conn = pauses.conn.lock();
    conn.execute("UPDATE pauses SET seen = ?1 WHERE end IS NULL", [at.format("%Y-%m-%d %H:%M:%S").to_string()])
        .unwrap();
}

#[test]
#[serial]
fn a_pause_left_open_reads_as_ending_where_its_watcher_was_last_seen() {
    let _dir = sandbox();
    let pauses = Pauses::new().unwrap();
    let now = Local::now().naive_local().with_nanosecond(0).unwrap();
    let start = now - Duration::hours(2);
    pauses.insert_start_with_time(start).unwrap();
    seen_at(&pauses, start + Duration::minutes(25));

    // No watcher runs here, so the open pause is one a watcher left behind:
    // it lasted as long as that watcher saw it, and no longer.
    let read = pauses.get_daily_pauses(start.date()).unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].end, Some(start + Duration::minutes(25)));
    assert_eq!(read[0].duration, Some(Duration::minutes(25)));
}

#[test]
#[serial]
fn a_pause_left_open_and_never_seen_is_no_pause() {
    // A row from before kasl noted `seen`: every report read it as nothing,
    // and it still reads as nothing.
    let _dir = sandbox();
    let pauses = Pauses::new().unwrap();
    let start = Local::now().naive_local().with_nanosecond(0).unwrap() - Duration::hours(1);
    pauses.insert_start_with_time(start).unwrap();
    assert!(pauses.get_daily_pauses(start.date()).unwrap().is_empty());
}

#[test]
#[serial]
fn pauses_left_open_close_where_they_were_last_seen_and_the_running_watchers_stays_open() {
    let _dir = sandbox();
    let pauses = Pauses::new().unwrap();
    let now = Local::now().naive_local().with_nanosecond(0).unwrap();

    let old = now - Duration::hours(5);
    pauses.insert_start_with_time(old).unwrap();
    let older_seen = old + Duration::minutes(40);
    seen_at(&pauses, older_seen);

    let never_seen = now - Duration::hours(3);
    pauses.insert_start_with_time(never_seen).unwrap();

    let watcher_started = now - Duration::hours(1);
    let own = now - Duration::minutes(10);
    pauses.insert_start_with_time(own).unwrap();

    let left = pauses.left_open(Some(watcher_started)).unwrap();
    assert_eq!(left.len(), 2, "the running watcher's own pause is not left open: {left:?}");
    assert_eq!((left[0].start, left[0].until), (old, older_seen));
    assert_eq!((left[1].start, left[1].until), (never_seen, never_seen));

    assert_eq!(pauses.close_left_open(Some(watcher_started)).unwrap(), 2);
    assert_eq!(pauses.open_since(watcher_started).unwrap(), Some(own), "the running watcher's pause stays open");
    assert!(pauses.left_open(Some(watcher_started)).unwrap().is_empty());

    let closed: Vec<(String, Option<String>, i64)> = {
        let conn = pauses.conn.lock();
        let mut statement = conn
            .prepare("SELECT start, end, duration FROM pauses WHERE end IS NOT NULL ORDER BY start")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let stamp = |at: chrono::NaiveDateTime| at.format("%Y-%m-%d %H:%M:%S").to_string();
    assert_eq!(
        closed,
        vec![(stamp(old), Some(stamp(older_seen)), 40 * 60), (stamp(never_seen), Some(stamp(never_seen)), 0)]
    );

    // A second pass finds nothing more to do.
    assert_eq!(pauses.close_left_open(Some(watcher_started)).unwrap(), 0);
}

#[test]
#[serial]
fn with_no_watcher_running_every_open_pause_was_left_open() {
    let _dir = sandbox();
    let pauses = Pauses::new().unwrap();
    let start = Local::now().naive_local().with_nanosecond(0).unwrap() - Duration::minutes(30);
    pauses.insert_start_with_time(start).unwrap();
    pauses.mark_seen().unwrap();
    let left = pauses.left_open(None).unwrap();
    assert_eq!(left.len(), 1);
    assert!(left[0].until > start, "marked seen now, after it began");
}

/// A pause as the first releases stamped it: RFC 3339, with an offset.
fn old_form(pauses: &Pauses, start: &str, end: Option<&str>) -> i64 {
    let conn = pauses.conn.lock();
    conn.execute("INSERT INTO pauses (start, end) VALUES (?1, ?2)", rusqlite::params![start, end])
        .unwrap();
    conn.last_insert_rowid()
}

#[test]
#[serial]
fn one_old_or_broken_row_does_not_keep_the_others_open() {
    let _dir = sandbox();
    let pauses = Pauses::new().unwrap();
    let old = old_form(&pauses, "2025-06-20T21:17:07.661213600+02:00", None);
    let broken = old_form(&pauses, "after lunch", None);
    let left = Local::now().naive_local().with_nanosecond(0).unwrap() - Duration::hours(2);
    pauses.insert_start_with_time(left).unwrap();
    seen_at(&pauses, left + Duration::minutes(25));

    let open = left_open_in(&pauses.conn.lock(), None).unwrap();
    assert_eq!(open.unreadable, [broken]);
    assert_eq!(open.left.iter().map(|pause| pause.id).collect::<Vec<_>>(), [old, broken + 1]);
    assert_eq!(
        open.left[0].start.to_string(),
        "2025-06-20 21:17:07.661213600",
        "the time the wall clock showed"
    );

    assert_eq!(pauses.close_left_open(None).unwrap(), 2);
    let open = left_open_in(&pauses.conn.lock(), None).unwrap();
    assert!(open.left.is_empty());
    assert_eq!(open.unreadable, [broken], "what is no time stays, and is named");
}

#[test]
#[serial]
fn old_stamps_are_brought_to_the_one_form() {
    let _dir = sandbox();
    let pauses = Pauses::new().unwrap();
    let evening = old_form(&pauses, "2025-06-20T21:17:07.661213600+02:00", Some("2025-06-20T21:40:00.000000001+02:00"));
    // At half past midnight, which `date()` read as the day before.
    let night = old_form(&pauses, "2025-06-21T00:30:00.5+02:00", Some("2025-06-21T01:00:00.5+02:00"));
    let broken = old_form(&pauses, "after lunch", None);
    pauses.conn.lock().execute("DELETE FROM migrations WHERE version >= 25", []).unwrap();

    // The next time kasl opens the database.
    let pauses = Pauses::new().unwrap();
    let stored = |id: i64| -> (String, Option<String>) {
        pauses
            .conn
            .lock()
            .query_row("SELECT start, end FROM pauses WHERE id = ?1", [id], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
    };
    assert_eq!(stored(evening), ("2025-06-20 21:17:07".into(), Some("2025-06-20 21:40:00".into())));
    assert_eq!(stored(night), ("2025-06-21 00:30:00".into(), Some("2025-06-21 01:00:00".into())));
    assert_eq!(stored(broken), ("after lunch".into(), None));
    let day = chrono::NaiveDate::from_ymd_opt(2025, 6, 21).unwrap();
    assert_eq!(pauses.get_daily_pauses(day).unwrap().len(), 1);
}
