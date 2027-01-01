//! Days on a network that breaks the way networks do.
//!
//! A mock that answers `503` is a server with something to say. A laptop that
//! leaves the office has the other kind of failure: a request torn partway
//! up, an answer lost after the server has done the work, no network at all.
//! A proxy (`lacodda-tear`) stands between kasl and the server here and tears
//! the connection on cue, and what the server holds afterwards is what
//! counts: every day once, as it is now.

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, NaiveDateTime};
    use kasl::db::server_outbox::ServerOutbox;
    use kasl::db::workdays::Workdays;
    use kasl::libs::config::{Config, KaslServerConfig};
    use kasl::libs::day_courier::Courier;
    use kasl::libs::day_delivery::Delivered;
    use lacodda_tear::{Cut, Tear};
    use serde_json::{Value, json};
    use serial_test::serial;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    /// December 2026: the 28th is a Monday.
    fn at(day: u32, hour: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(hour, 0, 0).unwrap()
    }

    /// What a server that keeps the last upload of each date has been told.
    #[derive(Clone, Default)]
    struct Kept {
        days: Arc<Mutex<BTreeMap<String, Value>>>,
        requests: Arc<Mutex<Vec<usize>>>,
    }

    impl Kept {
        fn dates(&self) -> Vec<String> {
            self.days.lock().unwrap().keys().cloned().collect()
        }

        /// How many days each request had in it.
        fn requests(&self) -> Vec<usize> {
            self.requests.lock().unwrap().clone()
        }

        fn end_of(&self, date: &str) -> String {
            self.days.lock().unwrap()[date]["ended_at"].as_str().unwrap().to_string()
        }
    }

    impl Respond for Kept {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            let sent: Value = serde_json::from_slice(&request.body).unwrap();
            let days = sent["days"].as_array().unwrap();
            self.requests.lock().unwrap().push(days.len());
            let results: Vec<Value> = days
                .iter()
                .map(|day| {
                    self.days.lock().unwrap().insert(day["date"].as_str().unwrap().to_string(), day.clone());
                    json!({
                        "status": "accepted",
                        "workday_id": "0f7b6f0e-4f2f-4a3e-9a2c-6a2b1c3d4e5f",
                        "date": day["date"],
                        "pauses": 0,
                        "tasks": 0,
                        "deleted_tasks": 0,
                        "privacy_level": "full"
                    })
                })
                .collect();
            ResponseTemplate::new(200).set_body_json(json!({ "accepted": results.len(), "rejected": 0, "results": results }))
        }
    }

    /// A machine connected to a server over a line that can be torn.
    struct Line {
        _dir: TempDir,
        _server: MockServer,
        kept: Kept,
        tear: Tear,
    }

    impl Line {
        async fn new() -> Line {
            let dir = tempfile::tempdir().unwrap();
            // SAFETY: every test here is #[serial], so nothing else is reading
            // the environment while it is being set.
            unsafe {
                std::env::set_var("HOME", dir.path());
                std::env::set_var("LOCALAPPDATA", dir.path());
            }
            let kept = Kept::default();
            let server = MockServer::start().await;
            Mock::given(method("POST"))
                .and(path("/api/v1/days/batch"))
                .respond_with(kept.clone())
                .mount(&server)
                .await;
            let tear = Tear::start(*server.address()).await.unwrap();
            Config {
                kasl_server: Some(KaslServerConfig {
                    url: format!("http://{}", tear.addr()),
                    ca_certificate: None,
                    pulse: false,
                    send_days_from: Some(at(28, 0).date()),
                }),
                ..Config::default()
            }
            .save()
            .unwrap();
            Line {
                _dir: dir,
                _server: server,
                kept,
                tear,
            }
        }
    }

    fn work(day: u32, until: u32) {
        let mut workdays = Workdays::new().unwrap();
        let date = at(day, 0).date();
        workdays.insert_start(date).unwrap();
        workdays.update_start(date, at(day, 9)).unwrap();
        workdays.update_end(date, Some(at(day, until))).unwrap();
    }

    /// One look by a watcher that has just started, so that it waits for nothing.
    async fn look(now: NaiveDateTime) -> Vec<Delivered> {
        Courier::with_token(Box::new(|| Some("token".to_string()))).look(now).await.unwrap()
    }

    fn owed() -> i64 {
        ServerOutbox::new().unwrap().count().unwrap()
    }

    #[serial]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_day_torn_on_its_way_up_goes_again_whole() {
        let line = Line::new().await;
        work(28, 18);

        line.tear.cut(Cut::Up(200));
        let outcomes = look(at(28, 20)).await;
        assert!(outcomes.iter().all(Delivered::is_deferred), "got {outcomes:?}");
        assert_eq!(line.tear.torn(), 1, "the request was not torn");
        assert!(line.kept.dates().is_empty());
        assert_eq!(owed(), 1);

        look(at(28, 21)).await;
        assert_eq!(line.kept.dates(), ["2026-12-28"]);
        assert_eq!(owed(), 0);
    }

    #[serial]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_day_whose_answer_was_lost_is_sent_again_as_it_is_now() {
        let line = Line::new().await;
        work(28, 18);

        // The server writes the day and answers; the answer never arrives.
        line.tear.cut(Cut::Down(0));
        let outcomes = look(at(28, 20)).await;
        assert!(outcomes.iter().all(Delivered::is_deferred), "got {outcomes:?}");
        assert_eq!(line.kept.dates(), ["2026-12-28"], "the server did write it");
        assert_eq!(owed(), 1, "and kasl does not know that it did");

        // Corrected before the next try: what goes is the day, not the letter.
        work(28, 19);
        look(at(28, 21)).await;
        assert!(line.kept.end_of("2026-12-28").starts_with("2026-12-28T19:00:00"));
        assert_eq!((owed(), line.kept.requests()), (0, vec![1, 1]));
        assert!(look(at(28, 22)).await.is_empty(), "nothing is left to send");
    }

    #[serial]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_week_without_a_network_goes_in_one_request() {
        let line = Line::new().await;
        line.tear.offline();
        for day in 28..=31 {
            work(day, 18);
            let outcomes = look(at(day, 20)).await;
            assert!(outcomes.iter().all(Delivered::is_deferred), "got {outcomes:?}");
        }
        assert_eq!(owed(), 4);
        assert!(line.kept.requests().is_empty());

        // Back, and the first answer breaks off in the middle: the whole of it
        // is asked for again, and the server has each day once.
        line.tear.online();
        line.tear.cut(Cut::Down(300));
        look(at(31, 21)).await;
        assert_eq!(owed(), 4, "half an answer is no answer");

        look(at(31, 22)).await;
        assert_eq!(line.kept.dates(), ["2026-12-28", "2026-12-29", "2026-12-30", "2026-12-31"]);
        assert_eq!((owed(), line.kept.requests()), (0, vec![4, 4]));
    }
}
