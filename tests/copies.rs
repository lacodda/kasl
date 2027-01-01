//! Copies of the database: taken by themselves, and put back by one command.
//!
//! What is under test is what a person leans on after something went wrong: the
//! copy is whole, the restore brings back the days that were in it, and the
//! file it replaced is not lost either - also when that file is damaged, which
//! is the day a copy is wanted for.

#[cfg(test)]
mod tests {
    use chrono::{Duration, Local, Utc};
    use kasl::db::db::{DB_FILE_NAME, Db};
    use kasl::db::migrations::{MigrationManager, get_db_version, latest_version};
    use kasl::db::tasks::Tasks;
    use kasl::db::workdays::Workdays;
    use kasl::libs::copies::{self, DIR, Why};
    use kasl::libs::data_storage::DataStorage;
    use kasl::libs::task::{Task, TaskFilter};
    use serde_json::{Value, json};
    use serial_test::serial;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output, Stdio};
    use tempfile::TempDir;
    use test_context::{TestContext, test_context};

    struct CopiesTestContext {
        temp_dir: TempDir,
    }

    impl TestContext for CopiesTestContext {
        fn setup() -> Self {
            let temp_dir = tempfile::tempdir().unwrap();
            // SAFETY: tests touching the env are #[serial] or single-threaded setup
            unsafe {
                std::env::set_var("HOME", temp_dir.path());
                std::env::set_var("LOCALAPPDATA", temp_dir.path());
            }
            CopiesTestContext { temp_dir }
        }
    }

    fn database() -> PathBuf {
        DataStorage::new().get_path(DB_FILE_NAME).unwrap()
    }

    fn add_task(name: &str) {
        Tasks::new().unwrap().insert(&Task::new(name, "", Some(40))).unwrap();
    }

    fn task_names() -> Vec<String> {
        Tasks::new()
            .unwrap()
            .fetch(TaskFilter::All)
            .unwrap()
            .into_iter()
            .map(|task| task.name)
            .collect()
    }

    fn kasl(dir: &Path, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kasl"))
            .args(args)
            .env("HOME", dir)
            .env("LOCALAPPDATA", dir)
            .stdin(Stdio::null())
            .output()
            .expect("kasl runs")
    }

    fn answer(output: &Output) -> Value {
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        serde_json::from_slice(&output.stdout).expect("a JSON document")
    }

    /// Writes over the pages after the first, as a dying disk does.
    fn damage(file: &Path) {
        let mut bytes = std::fs::read(file).unwrap();
        for byte in &mut bytes[4096..] {
            *byte = 0x5a;
        }
        std::fs::write(file, bytes).unwrap();
    }

    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn a_copy_put_back_brings_its_days_and_keeps_the_others(ctx: &mut CopiesTestContext) {
        add_task("before the copy");
        let taken = answer(&kasl(ctx.temp_dir.path(), &["backup", "--json"]));
        assert_eq!(taken["taken"]["tasks"], 1);
        assert_eq!(taken["second"], Value::Null);
        add_task("after the copy");

        // `latest` names a copy, and never what a restore set aside.
        let back = answer(&kasl(ctx.temp_dir.path(), &["restore", "latest", "--yes", "--json"]));
        assert_eq!(back["restored"], true);
        assert_eq!(back["copy"]["name"], taken["taken"]["name"]);
        assert_eq!(task_names(), ["before the copy"]);
        assert_eq!((&back["kept"]["reason"], &back["kept"]["tasks"]), (&json!("before_restore"), &json!(2)));
        let again = answer(&kasl(ctx.temp_dir.path(), &["restore", "latest", "--check", "--json"]));
        assert_eq!(again["copy"]["name"], taken["taken"]["name"]);

        // And the restore itself is taken back by its name.
        let kept = back["kept"]["name"].as_str().unwrap();
        answer(&kasl(ctx.temp_dir.path(), &["restore", kept, "--yes", "--json"]));
        assert_eq!(task_names().len(), 2);
    }

    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn a_database_that_cannot_be_read_is_replaced_and_kept_byte_for_byte(ctx: &mut CopiesTestContext) {
        add_task("worth keeping");
        copies::take(Why::Kept).unwrap();
        damage(&database());
        let damaged = std::fs::read(database()).unwrap();
        assert!(copies::take(Why::Kept).is_err(), "a damaged file is no copy to lean on");

        let back = answer(&kasl(ctx.temp_dir.path(), &["restore", "latest", "--yes", "--json"]));
        assert_eq!(task_names(), ["worth keeping"]);
        assert_eq!((&back["kept"]["reason"], &back["kept"]["tasks"]), (&json!("damaged"), &Value::Null));
        assert!(
            std::fs::read(back["kept"]["path"].as_str().unwrap()).unwrap() == damaged,
            "not the bytes that were there"
        );
    }

    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn a_copy_that_cannot_be_used_changes_nothing(ctx: &mut CopiesTestContext) {
        add_task("still here");
        let taken = copies::take(Why::Kept).unwrap().copy;

        let refuse = |args: &[&str], says: &str| {
            let refused = kasl(ctx.temp_dir.path(), args);
            let words = String::from_utf8_lossy(&refused.stderr).into_owned();
            assert!(!refused.status.success() && words.contains(says), "{args:?}: {words}");
            assert_eq!(task_names(), ["still here"]);
        };
        refuse(&["restore", "latest"], "refusing to replace the database without --yes");
        refuse(&["restore", "19990101", "--yes"], "no copy is called `19990101`");

        let other = ctx.temp_dir.path().join("other.db");
        rusqlite::Connection::open(&other).unwrap().execute("CREATE TABLE t (a)", []).unwrap();
        refuse(&["restore", other.to_str().unwrap(), "--yes"], "is not a kasl database");

        let newer = ctx.temp_dir.path().join("newer.db");
        std::fs::copy(&taken.path, &newer).unwrap();
        rusqlite::Connection::open(&newer)
            .unwrap()
            .execute("INSERT INTO migrations (version, name) VALUES (?1, 'of a later kasl')", [latest_version() + 1])
            .unwrap();
        refuse(&["restore", newer.to_str().unwrap(), "--yes"], "was written by a newer kasl");

        damage(&taken.path);
        refuse(&["restore", "latest", "--yes"], "cannot be read");
    }

    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn a_newer_schema_leaves_a_copy_of_the_old_one(_ctx: &mut CopiesTestContext) {
        // A database made new has nothing to keep.
        add_task("from before");
        assert_eq!(copies::list().unwrap(), []);

        let mut conn = Db::new_without_migrations().unwrap();
        MigrationManager::new().rollback_to(&mut conn, latest_version() - 1).unwrap();
        drop(conn);
        add_task("from after");

        let [copy] = &copies::list().unwrap()[..] else { panic!("one copy") };
        assert_eq!((copy.why, copy.schema), (Why::BeforeUpgrade(latest_version()), latest_version() - 1));
        let old = rusqlite::Connection::open(&copy.path).unwrap();
        assert_eq!(get_db_version(&old).unwrap(), latest_version() - 1);
        assert_eq!(copies::holds(&copy.path).unwrap().tasks, 1);
    }

    /// Without a copy there is no way back, so there is no upgrade either.
    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn no_copy_no_newer_schema(_ctx: &mut CopiesTestContext) {
        add_task("from before");
        let mut conn = Db::new_without_migrations().unwrap();
        MigrationManager::new().rollback_to(&mut conn, latest_version() - 1).unwrap();
        // A file where the folder would be.
        std::fs::write(copies::folder(), "").unwrap();

        let Err(error) = Db::new() else { panic!("upgraded without a copy") };
        assert!(
            format!("{error:#}").contains("the database is not upgraded: no copy of it could be kept"),
            "{error:#}"
        );
        assert_eq!(get_db_version(&conn).unwrap(), latest_version() - 1);
    }

    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn the_day_has_one_copy_and_the_second_folder_has_it_too(ctx: &mut CopiesTestContext) {
        assert!(copies::daily().unwrap().is_none(), "no database, no copy");
        assert!(!copies::folder().exists());
        Workdays::new().unwrap().insert_start(Local::now().date_naive()).unwrap();

        // Not made for the person: a disk that is away would get a folder in its stead.
        let second = ctx.temp_dir.path().join("second");
        let config = DataStorage::new().get_path("config.json").unwrap();
        std::fs::write(&config, json!({ "backup": { "folder": second } }).to_string()).unwrap();
        let taken = copies::daily().unwrap().expect("the day's first");
        let error = taken.elsewhere.expect("a second folder is named").unwrap_err();
        assert!(format!("{error:#}").contains("is not there") && !second.exists(), "{error:#}");
        assert!(copies::daily().unwrap().is_none(), "the day has its copy");

        std::fs::create_dir(&second).unwrap();
        let said = kasl(ctx.temp_dir.path(), &["backup"]);
        assert!(said.status.success());
        let [carried] = &copies::list_in(&second).unwrap()[..] else {
            panic!("one copy")
        };
        assert_eq!(copies::holds(&carried.path).unwrap().last_day, Some(Local::now().date_naive()));

        // The folder beside the database may go altogether: the second one
        // still answers for it.
        assert_eq!(copies::list().unwrap().len(), 2);
        std::fs::remove_dir_all(copies::folder()).unwrap();
        answer(&kasl(ctx.temp_dir.path(), &["restore", "latest", "--yes", "--json"]));
    }

    /// The day's copy comes with the first command of a day without a watcher,
    /// and a prompt is not made to wait for it.
    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn a_command_takes_the_copy_where_no_watcher_does(ctx: &mut CopiesTestContext) {
        add_task("anything");
        assert!(kasl(ctx.temp_dir.path(), &["status"]).status.success());
        assert!(!copies::folder().exists(), "the prompt waited for a copy");
        let said = kasl(ctx.temp_dir.path(), &["task", "list"]);
        assert!(said.status.success());
        assert_eq!(copies::list().unwrap().len(), 1);
        assert!(!String::from_utf8_lossy(&said.stderr).contains("cop"), "it goes quietly");
    }

    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn the_doctor_says_how_old_the_newest_copy_is(ctx: &mut CopiesTestContext) {
        let checks = || {
            let said = kasl(ctx.temp_dir.path(), &["doctor", "--json"]);
            let doctor: Value = serde_json::from_slice(&said.stdout).unwrap();
            let of = |name: &str| doctor["checks"].as_array().unwrap().iter().find(|check| check["check"] == name).cloned();
            (of("copies"), of("file").unwrap())
        };
        add_task("anything");
        assert_eq!(checks().0.unwrap()["state"], "info");
        let copy = copies::take(Why::Kept).unwrap().copy;
        assert_eq!(checks().0.unwrap()["state"], "ok");

        let old = (Utc::now() - Duration::days(8)).format("%Y%m%dT%H%M%SZ");
        std::fs::rename(&copy.path, copies::folder().join(format!("kasl-{old}.v{}.db", copy.schema))).unwrap();
        let said = checks().0.unwrap();
        assert_eq!((&said["state"], &said["fix"]), (&json!("warning"), &json!("kasl backup")), "{said}");

        std::fs::remove_file(database()).unwrap();
        let said = checks().1;
        assert_eq!((&said["state"], &said["fix"]), (&json!("problem"), &json!("kasl restore latest")), "{said}");
    }

    /// After a step back to an older kasl the database is from its future: it
    /// is left alone, and the way out either way is said.
    #[test_context(CopiesTestContext)]
    #[serial]
    #[test]
    fn a_database_a_newer_kasl_wrote_is_not_touched(ctx: &mut CopiesTestContext) {
        let dir = ctx.temp_dir.path().to_path_buf();
        add_task("from before the upgrade");
        let copy = copies::take(Why::Kept).unwrap().copy;
        let next = latest_version() + 1;
        Db::new()
            .unwrap()
            .conn
            .execute("INSERT INTO migrations (version, name) VALUES (?1, 'of a newer kasl')", [next])
            .unwrap();
        let before = std::fs::read(database()).unwrap();

        for args in [&["task", "list"][..], &["task", "add", "--name", "lost"], &["sum", "--json"]] {
            let said = kasl(&dir, args);
            assert_eq!(said.status.code(), Some(1), "{args:?}");
            let why = String::from_utf8_lossy(&said.stderr).into_owned();
            for part in ["written by a newer kasl", "kasl self-update", &format!("kasl restore {}", copy.name)] {
                assert!(why.contains(part), "{args:?} does not say `{part}`: {why}");
            }
        }
        assert_eq!(std::fs::read(database()).unwrap(), before, "the database was written to");

        // The doctor still reads it, and the copy still goes back.
        let doctor: Value = serde_json::from_slice(&kasl(&dir, &["doctor", "--json"]).stdout).unwrap();
        let schema = doctor["checks"].as_array().unwrap().iter().find(|check| check["check"] == "schema").unwrap();
        assert_eq!(schema["state"], "problem", "{schema}");
        let restored = kasl(&dir, &["restore", &copy.name, "--yes"]);
        assert!(restored.status.success(), "{}", String::from_utf8_lossy(&restored.stderr));
        assert_eq!(task_names(), ["from before the upgrade"]);
    }

    #[test]
    fn the_folder_of_the_copies_is_named_in_the_docs() {
        let page = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/src/content/docs/reference/backup.md")).unwrap();
        assert!(page.contains(&format!("`{DIR}`")));
    }
}
