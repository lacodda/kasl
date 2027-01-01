//! A report sent while SiServer is out of reach.
//!
//! What can go wrong with nobody looking, and is held to here:
//!
//! * a report forgotten, or sent as it was rather than as it is;
//! * a wrong password tried until the account behind it locks;
//! * the sign-in page of somebody else's network taken for SiServer;
//! * the month's report going before the last of its days.

#[cfg(test)]
mod tests {
    use aes::cipher::block_padding::Pkcs7;
    use aes::cipher::{BlockModeEncrypt, KeyIvInit};
    use base64::prelude::*;
    use chrono::{Datelike, Days, Local, NaiveDate, NaiveDateTime};
    use kasl::api::si::{Si, SiConfig};
    use kasl::db::report_deliveries::ReportDeliveries;
    use kasl::db::report_outbox::{Report, ReportOutbox};
    use kasl::db::tasks::Tasks;
    use kasl::db::workdays::Workdays;
    use kasl::libs::config::{Config, ProductivityConfig};
    use kasl::libs::data_storage::DataStorage;
    use kasl::libs::report_courier::{Courier, Outcome, carry};
    use kasl::libs::secret::Secret;
    use kasl::libs::task::Task;
    use serde_json::json;
    use serial_test::serial;
    use std::process::{Command, Output, Stdio};
    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const DAILY: &str = "/report-card/send-daily-report";
    const MONTHLY: &str = "/report-card/send-monthly-report";
    const CALENDAR: &str = "/report-card/get-rest-dates";
    const SIGN_IN: &str = "/auth/ldap";
    const SESSION: &str = ".si_session_id";

    /// Nothing ever listens on port 1.
    const NOWHERE: &str = "http://127.0.0.1:1";

    /// A machine whose reports go to SiServer, signed in to it.
    struct Desk {
        dir: TempDir,
    }

    impl Desk {
        fn new() -> Desk {
            let dir = tempfile::tempdir().unwrap();
            // SAFETY: every test here is #[serial], so nothing else is reading
            // the environment while it is being set.
            unsafe {
                std::env::set_var("HOME", dir.path());
                std::env::set_var("LOCALAPPDATA", dir.path());
            }
            let desk = Desk { dir };
            desk.reports_go_to(NOWHERE);
            desk.signed_in(true);
            desk
        }

        fn reports_go_to(&self, url: &str) {
            Config {
                si: Some(SiConfig {
                    login: "ada".to_string(),
                    auth_url: url.to_string(),
                    api_url: url.to_string(),
                }),
                // A day here is a start, an end and a task: no threshold to meet.
                productivity: Some(ProductivityConfig {
                    min_productivity_threshold: 0.0,
                    ..ProductivityConfig::default()
                }),
                ..Config::default()
            }
            .save()
            .unwrap();
        }

        fn signed_in(&self, signed_in: bool) {
            let file = DataStorage::new().get_path(SESSION).unwrap();
            if signed_in {
                std::fs::write(file, "a-session").unwrap();
            } else {
                let _ = std::fs::remove_file(file);
            }
        }

        fn day(&self, date: NaiveDate, task: &str) {
            let at = |hour| date.and_hms_opt(hour, 0, 0).unwrap();
            let mut workdays = Workdays::new().unwrap();
            workdays.insert_start(date).unwrap();
            workdays.update_start(date, at(9)).unwrap();
            workdays.update_end(date, Some(at(18))).unwrap();
            self.task(date, task);
        }

        fn task(&self, date: NaiveDate, name: &str) {
            let mut tasks = Tasks::new().unwrap();
            tasks.insert(&Task::new(name, "", Some(100))).unwrap();
            let id = tasks.id.unwrap();
            tasks
                .conn
                .execute("UPDATE tasks SET timestamp = ?1 WHERE id = ?2", (format!("{date} 11:00:00"), id))
                .unwrap();
        }

        fn kasl(&self, args: &[&str]) -> Output {
            Command::new(env!("CARGO_BIN_EXE_kasl"))
                .args(args)
                .env("HOME", self.dir.path())
                .env("LOCALAPPDATA", self.dir.path())
                .stdin(Stdio::null())
                .output()
                .unwrap()
        }
    }

    /// SiServer, answering each path with a status and a body.
    async fn server(answers: &[(&str, u16, &str)]) -> MockServer {
        let server = MockServer::start().await;
        for (at, status, body) in answers {
            Mock::given(method("POST"))
                .and(path(*at))
                .respond_with(ResponseTemplate::new(*status).set_body_string(*body))
                .mount(&server)
                .await;
        }
        server
    }

    /// The paths asked for, in order, without the question asked before each report.
    async fn asked(server: &MockServer) -> Vec<String> {
        let requests = server.received_requests().await.unwrap();
        let paths = requests.iter().map(|request| request.url.path().to_string());
        paths.filter(|path| path != CALENDAR).collect()
    }

    /// Wednesday, December 30, 2026: neither the last day worked of its month
    /// nor a weekend.
    fn wednesday() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()
    }

    fn the_next_morning(date: NaiveDate) -> NaiveDateTime {
        (date + Days::new(1)).and_hms_opt(9, 30, 0).unwrap()
    }

    fn waiting() -> Vec<(Report, String, bool)> {
        let waiting = ReportOutbox::new().unwrap().waiting().unwrap();
        waiting.into_iter().map(|waiting| (waiting.report, waiting.why, waiting.held)).collect()
    }

    fn waits(date: NaiveDate) {
        let evening = date.and_hms_opt(18, 5, 0).unwrap();
        ReportOutbox::new().unwrap().wait(Report::Day(date), "connection refused", evening).unwrap();
    }

    const TAKES: &[(&str, u16, &str)] = &[(CALENDAR, 200, "{}"), (DAILY, 200, "{}"), (MONTHLY, 200, "{}")];

    #[serial]
    #[tokio::test]
    async fn a_report_siserver_was_out_of_reach_for_goes_by_itself_as_the_day_is_then() {
        let desk = Desk::new();
        let day = wednesday();
        desk.day(day, "Fix the login");

        let sent = desk.kasl(&["report", "--date", "2026-12-30", "--send"]);
        let said = String::from_utf8_lossy(&sent.stderr).to_string();
        assert_eq!(sent.status.code(), Some(1), "nothing was sent: {said}");
        assert!(
            said.contains("The report of Wednesday, December 30 did not reach SiServer: connection refused"),
            "{said}"
        );
        assert!(said.contains("Nothing is lost"), "{said}");
        assert_eq!(waiting(), [(Report::Day(day), "connection refused".to_string(), false)]);

        // Still out of reach: it goes on waiting, and is tried again in a while.
        let mut courier = Courier::default();
        let outcomes = courier.look(the_next_morning(day)).await.unwrap();
        assert_eq!(outcomes, [(Report::Day(day), Outcome::Waits("connection refused".to_string()))]);
        assert!(courier.look(the_next_morning(day)).await.unwrap().is_empty(), "not once a minute");

        desk.task(day, "Draw the chart");
        let server = server(TAKES).await;
        desk.reports_go_to(&server.uri());
        let outcomes = Courier::default().look(the_next_morning(day)).await.unwrap();
        assert_eq!(outcomes, [(Report::Day(day), Outcome::Went)]);

        assert_eq!(asked(&server).await, [DAILY]);
        let form = String::from_utf8(server.received_requests().await.unwrap()[1].body.clone()).unwrap();
        assert!(form.contains("2026-12-30") && form.contains("Fix the login"), "{form}");
        assert!(form.contains("Draw the chart"), "what was added since goes too: {form}");
        assert_eq!(ReportDeliveries::new().unwrap().channels(day).unwrap(), ["si"]);
        assert!(waiting().is_empty());

        assert!(Courier::default().look(the_next_morning(day)).await.unwrap().is_empty());
        assert_eq!(asked(&server).await.len(), 1, "once is enough");
    }

    /// Writes a password down the way kasl did before 1.0: the one place a
    /// test can put one on a machine without a keyring.
    fn password(text: &str) {
        let cipher = cbc::Encryptor::<aes::Aes256>::new_from_slices(b"kasl_default_encryption_key_32b!", b"kasl_iv_16b!!!!!").unwrap();
        let encrypted = BASE64_STANDARD.encode(cipher.encrypt_padded_vec::<Pkcs7>(text.as_bytes()));
        std::fs::write(DataStorage::new().get_path(".si_secret").unwrap(), encrypted).unwrap();
    }

    #[serial]
    #[tokio::test]
    async fn a_password_siserver_refuses_is_tried_once() {
        let desk = Desk::new();
        desk.signed_in(false);
        password("the old one");
        for day in [28, 29] {
            desk.day(NaiveDate::from_ymd_opt(2026, 12, day).unwrap(), "Fix the login");
            waits(NaiveDate::from_ymd_opt(2026, 12, day).unwrap());
        }
        // Some sign-in services answer a wrong password with a 500.
        let server = server(&[(SIGN_IN, 500, r#"{"error": "invalid credentials"}"#), (CALENDAR, 200, "{}")]).await;
        desk.reports_go_to(&server.uri());

        for _ in 0..3 {
            Courier::default().look(the_next_morning(wednesday())).await.unwrap();
        }
        let tried = asked(&server).await;
        let waiting = waiting();
        Secret::new(".si_secret", "").delete().ok();
        assert_eq!(tried, [SIGN_IN], "two reports and three looks, and one try");
        assert!(
            waiting.iter().all(|(_, why, held)| *held && why == "SiServer refused the stored password"),
            "{waiting:?}"
        );
    }

    #[serial]
    #[tokio::test]
    async fn with_the_vpn_off_nobody_is_told_their_password_is_wrong() {
        let desk = Desk::new();
        desk.signed_in(false);
        password("the right one");
        desk.day(wednesday(), "Fix the login");

        let sent = desk.kasl(&["report", "--date", "2026-12-30", "--send"]);
        let said = String::from_utf8_lossy(&sent.stderr).to_string();
        Secret::new(".si_secret", "").delete().ok();
        assert!(said.contains("did not reach SiServer: connection refused"), "{said}");
        assert!(!said.contains("password"), "{said}");
        assert_eq!(waiting().len(), 1);
    }

    #[serial]
    #[tokio::test]
    async fn a_hotel_s_sign_in_page_gets_neither_the_password_nor_the_report() {
        let desk = Desk::new();
        password("not for a hotel");
        desk.day(wednesday(), "Fix the login");
        waits(wednesday());
        let page = "<html>Welcome! Enter your room number.</html>";
        let hotel = server(&[(CALENDAR, 200, page), (DAILY, 200, page), (SIGN_IN, 200, page)]).await;
        desk.reports_go_to(&hotel.uri());

        let outcomes = Courier::default().look(the_next_morning(wednesday())).await.unwrap();

        let asked = asked(&hotel).await;
        Secret::new(".si_secret", "").delete().ok();
        assert!(matches!(&outcomes[..], [(_, Outcome::Waits(_))]), "{outcomes:?}");
        assert!(asked.is_empty(), "{asked:?}");
    }

    #[serial]
    #[tokio::test]
    async fn a_report_siserver_will_not_take_waits_for_a_person() {
        let desk = Desk::new();
        desk.day(wednesday(), "Fix the login");
        waits(wednesday());
        let server = server(&[(CALENDAR, 200, "{}"), (DAILY, 422, "{}")]).await;
        desk.reports_go_to(&server.uri());

        for _ in 0..2 {
            Courier::default().look(the_next_morning(wednesday())).await.unwrap();
        }
        assert_eq!(asked(&server).await, [DAILY], "asked once, and answered");
        let held = "SiServer answered 422 Unprocessable Entity".to_string();
        assert_eq!(waiting(), [(Report::Day(wednesday()), held, true)]);

        // A gateway's word is not SiServer's.
        let broken = self::server(&[(CALENDAR, 200, "{}"), (DAILY, 503, "{}")]).await;
        let config = SiConfig {
            login: "ada".to_string(),
            auth_url: broken.uri(),
            api_url: broken.uri(),
        };
        let outcomes = carry(&mut Si::new(&config), the_next_morning(wednesday()), true).await.unwrap();
        let waits = Outcome::Waits("it answered 503 Service Unavailable".to_string());
        assert_eq!(outcomes, [(Report::Day(wednesday()), waits)]);
        assert!(!waiting()[0].2, "the network's to settle again");
    }

    #[serial]
    #[tokio::test]
    async fn the_month_goes_after_the_last_of_its_days() {
        let desk = Desk::new();
        let (wednesday, thursday) = (wednesday(), wednesday() + Days::new(1));
        for day in [wednesday, thursday] {
            desk.day(day, "Fix the login");
            waits(day);
        }
        let server = server(TAKES).await;
        desk.reports_go_to(&server.uri());

        let outcomes = Courier::default().look(the_next_morning(thursday)).await.unwrap();

        let december = Report::month_of(thursday);
        assert_eq!(
            outcomes,
            [
                (Report::Day(wednesday), Outcome::Went),
                (Report::Day(thursday), Outcome::Went),
                (december, Outcome::Went)
            ]
        );
        assert_eq!(asked(&server).await, [DAILY, DAILY, MONTHLY]);
        let requests = server.received_requests().await.unwrap();
        let form = String::from_utf8(requests.last().unwrap().body.clone()).unwrap();
        assert!(form.contains("12") && form.contains("2026"), "{form}");

        // One of its days cannot go, and the month waits for it.
        let outbox = ReportOutbox::new().unwrap();
        let now = the_next_morning(thursday);
        outbox.hold(Report::Day(wednesday), "SiServer answered 422", now).unwrap();
        outbox.wait(december, "connection refused", now).unwrap();
        assert!(Courier::default().look(now).await.unwrap().is_empty());
    }

    #[serial]
    #[tokio::test]
    async fn a_day_that_goes_on_is_not_sent_until_it_ends_again() {
        let desk = Desk::new();
        let today = Local::now().date_naive();
        desk.day(today, "Fix the login");
        waits(today);
        Workdays::new().unwrap().update_end(today, None).unwrap();
        let server = server(TAKES).await;
        desk.reports_go_to(&server.uri());

        let noon = today.and_hms_opt(12, 0, 0).unwrap();
        assert!(Courier::default().look(noon).await.unwrap().is_empty());
        assert_eq!(waiting().len(), 1);

        Workdays::new().unwrap().update_end(today, Some(today.and_hms_opt(18, 0, 0).unwrap())).unwrap();
        let outcomes = Courier::default().look(noon).await.unwrap();
        assert_eq!(outcomes[0], (Report::Day(today), Outcome::Went));
    }

    #[serial]
    #[tokio::test]
    async fn one_sent_by_hand_takes_the_waiting_ones_along() {
        let desk = Desk::new();
        let (monday, tuesday) = (wednesday() - Days::new(2), wednesday() - Days::new(1));
        for day in [monday, tuesday, wednesday()] {
            desk.day(day, "Fix the login");
        }
        waits(monday);
        let evening = tuesday.and_hms_opt(18, 0, 0).unwrap();
        ReportOutbox::new()
            .unwrap()
            .hold(Report::Day(tuesday), "SiServer refused the stored password", evening)
            .unwrap();
        let server = server(TAKES).await;
        desk.reports_go_to(&server.uri());

        let sent = desk.kasl(&["report", "--date", "2026-12-30", "--send"]);

        let said = String::from_utf8_lossy(&sent.stdout).to_string();
        assert!(sent.status.success(), "{said}{}", String::from_utf8_lossy(&sent.stderr));
        for day in ["Monday, December 28", "Tuesday, December 29"] {
            assert!(said.contains(&format!("The report of {day} had been waiting, and has gone too.")), "{said}");
        }
        assert_eq!(asked(&server).await, [DAILY, DAILY, DAILY]);
        assert!(waiting().is_empty());
        let since = monday.and_hms_opt(0, 0, 0).unwrap();
        let told = ReportOutbox::new().unwrap().went_since(since).unwrap();
        assert!(told.is_empty(), "said here, and not in a toast as well: {told:?}");
    }

    #[serial]
    #[tokio::test]
    async fn a_waiting_report_can_be_taken_back() {
        let desk = Desk::new();
        desk.day(wednesday(), "Fix the login");
        waits(wednesday());
        let first = wednesday().with_day(1).unwrap();
        ReportOutbox::new()
            .unwrap()
            .wait(Report::Month(first), "connection refused", the_next_morning(wednesday()))
            .unwrap();

        let shown = desk.kasl(&["report", "--date", "2026-12-30"]);
        let shown = String::from_utf8_lossy(&shown.stdout).to_string();
        assert!(
            shown.contains("Still to reach SiServer: Wednesday, December 30 (connection refused)."),
            "{shown}"
        );

        let back = desk.kasl(&["report", "--date", "2026-12-30", "--withdraw"]);
        let said = String::from_utf8_lossy(&back.stdout).to_string();
        assert!(back.status.success(), "{said}");
        assert!(
            said.contains("The report of Wednesday, December 30 stays here. `kasl report --date 2026-12-30 --send` sends it"),
            "{said}"
        );
        assert_eq!(waiting().len(), 1, "the month's is another report");
        let back = desk.kasl(&["report", "--date", "2026-12-30", "--month", "--withdraw"]);
        assert!(back.status.success());
        assert!(waiting().is_empty());

        let again = desk.kasl(&["report", "--date", "2026-12-30", "--withdraw"]);
        assert_eq!(again.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&again.stderr).contains("is not waiting to go to SiServer"));
    }

    #[serial]
    #[test]
    fn the_morning_and_the_doctor_say_what_waits() {
        let desk = Desk::new();
        let yesterday = Local::now().date_naive() - Days::new(1);
        desk.day(yesterday, "Fix the login");
        waits(yesterday);

        let morning = String::from_utf8_lossy(&desk.kasl(&["morning"]).stdout).to_string();
        let named = yesterday.format("%A, %B %-d").to_string();
        assert!(
            morning.contains(&format!("Still to reach SiServer: {named} (connection refused).")),
            "{morning}"
        );
        assert!(!morning.contains("has not been sent"), "it has: {morning}");
        let morning: serde_json::Value = serde_json::from_slice(&desk.kasl(&["morning", "--json"]).stdout).unwrap();
        let waits = &morning["last_day"]["report_waits"];
        assert_eq!((&waits["because"], &waits["needs_you"]), (&json!("connection refused"), &json!(false)));

        let held = "SiServer refused the stored password";
        ReportOutbox::new()
            .unwrap()
            .hold(Report::Day(yesterday), held, Local::now().naive_local())
            .unwrap();
        let morning = String::from_utf8_lossy(&desk.kasl(&["morning"]).stderr).to_string() + &String::from_utf8_lossy(&desk.kasl(&["morning"]).stdout);
        let line =
            format!("The report of {named} waits for you: {held}. `kasl report --last --send` sends it, and `kasl report --last --withdraw` keeps it here.");
        assert!(morning.contains(&line), "{morning}");
    }
}
