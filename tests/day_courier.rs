//! Which days go to the team server with nobody asking, and which stay.
//!
//! Each of these is a day that would go wrong quietly: one that is sent
//! before it is over, one that is never sent, one from before anybody agreed
//! to send it, one that is sent again every minute for ever. The server is a
//! mock that answers the way kasl-server does, and the clock is handed in, so
//! the tests read the same at any hour.

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, NaiveDateTime, TimeDelta};
    use kasl::db::server_days::ServerDays;
    use kasl::db::server_outbox::ServerOutbox;
    use kasl::db::workdays::Workdays;
    use kasl::libs::config::{Config, KaslServerConfig};
    use kasl::libs::day_courier::{Courier, due};
    use kasl::libs::day_delivery::Delivered;
    use serde_json::{Value, json};
    use serial_test::serial;
    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    /// December 2026: the 28th is a Monday.
    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }

    fn at(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        date(day).and_hms_opt(hour, minute, 0).unwrap()
    }

    /// Answers about every day it is sent: takes it, or refuses it with `refuse`.
    struct Server {
        refuse: Option<&'static str>,
    }

    impl Respond for Server {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            let sent: Value = serde_json::from_slice(&request.body).unwrap();
            let results: Vec<Value> = sent["days"]
                .as_array()
                .unwrap()
                .iter()
                .map(|day| match self.refuse {
                    Some(error) => json!({ "status": "rejected", "date": day["date"], "error": error }),
                    None => json!({
                        "status": "accepted",
                        "workday_id": "0f7b6f0e-4f2f-4a3e-9a2c-6a2b1c3d4e5f",
                        "date": day["date"],
                        "pauses": day["pauses"].as_array().unwrap().len(),
                        "tasks": day["tasks"].as_array().unwrap().len(),
                        "deleted_tasks": 0,
                        "privacy_level": "full"
                    }),
                })
                .collect();
            let refused = if self.refuse.is_some() { results.len() } else { 0 };
            ResponseTemplate::new(200).set_body_json(json!({
                "accepted": results.len() - refused,
                "rejected": refused,
                "results": results
            }))
        }
    }

    /// A private data directory, connected to `server` with days going from `from` on.
    struct Desk {
        _dir: TempDir,
        server: MockServer,
        from: Option<NaiveDate>,
    }

    impl Desk {
        async fn connected(from: Option<NaiveDate>) -> Desk {
            let dir = tempfile::tempdir().unwrap();
            // SAFETY: every test here is #[serial], so nothing else is reading
            // the environment while it is being set.
            unsafe {
                std::env::set_var("HOME", dir.path());
                std::env::set_var("LOCALAPPDATA", dir.path());
            }
            let desk = Desk {
                _dir: dir,
                server: MockServer::start().await,
                from,
            };
            let config = Config {
                kasl_server: Some(desk.connection()),
                ..Config::default()
            };
            config.save().unwrap();
            desk
        }

        fn connection(&self) -> KaslServerConfig {
            KaslServerConfig {
                url: self.server.uri(),
                ca_certificate: None,
                pulse: false,
                send_days_from: self.from,
            }
        }

        async fn answers(&self, server: impl Respond + 'static) {
            self.server.reset().await;
            Mock::given(method("POST"))
                .and(path("/api/v1/days/batch"))
                .respond_with(server)
                .mount(&self.server)
                .await;
        }

        /// The dates of each request made since the server was last told how to answer.
        async fn sent(&self) -> Vec<Vec<String>> {
            self.server
                .received_requests()
                .await
                .unwrap()
                .iter()
                .map(|request| {
                    let body: Value = serde_json::from_slice(&request.body).unwrap();
                    body["days"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|day| day["date"].as_str().unwrap().to_string())
                        .collect()
                })
                .collect()
        }
    }

    fn record(start: NaiveDateTime, end: Option<NaiveDateTime>) {
        let mut workdays = Workdays::new().unwrap();
        workdays.insert_start(start.date()).unwrap();
        workdays.update_start(start.date(), start).unwrap();
        workdays.update_end(start.date(), end).unwrap();
    }

    fn courier() -> Courier {
        Courier::with_token(Box::new(|| Some("token".to_string())))
    }

    fn dates(outcomes: &[Delivered]) -> Vec<NaiveDate> {
        outcomes.iter().map(Delivered::date).collect()
    }

    #[serial]
    #[tokio::test]
    async fn a_day_goes_once_it_is_over_and_once() {
        let desk = Desk::connected(Some(date(28))).await;
        desk.answers(Server { refuse: None }).await;
        let mut courier = courier();

        record(at(28, 9, 0), None);
        assert!(courier.look(at(28, 17, 0)).await.unwrap().is_empty(), "still going on");

        record(at(28, 9, 0), Some(at(28, 18, 0)));
        assert!(
            courier.look(at(28, 18, 1)).await.unwrap().is_empty(),
            "whoever ended it is still at the questions"
        );
        assert_eq!(due(&desk.connection(), at(28, 18, 1), true).unwrap(), [date(28)], "and sends it themselves");

        assert_eq!(dates(&courier.look(at(28, 18, 2)).await.unwrap()), [date(28)]);
        assert!(courier.look(at(28, 18, 3)).await.unwrap().is_empty());
        assert_eq!(desk.sent().await, [["2026-12-28"]]);
    }

    #[serial]
    #[tokio::test]
    async fn a_day_that_changed_after_it_went_goes_again() {
        let desk = Desk::connected(Some(date(28))).await;
        desk.answers(Server { refuse: None }).await;
        let mut courier = courier();
        record(at(28, 9, 0), Some(at(28, 18, 0)));
        courier.look(at(28, 20, 0)).await.unwrap();

        // No command announces this one: the day is compared, not listened for.
        record(at(28, 9, 0), Some(at(28, 19, 0)));
        assert_eq!(dates(&courier.look(at(29, 9, 0)).await.unwrap()), [date(28)]);
        assert!(courier.look(at(29, 9, 1)).await.unwrap().is_empty());
    }

    #[serial]
    #[tokio::test]
    async fn a_day_nobody_ended_goes_when_the_next_one_begins() {
        let desk = Desk::connected(Some(date(28))).await;
        desk.answers(Server { refuse: None }).await;
        let mut courier = courier();
        record(at(28, 9, 0), None);
        assert!(courier.look(at(29, 1, 0)).await.unwrap().is_empty(), "somebody may still be at it");

        record(at(29, 8, 55), None);
        assert_eq!(dates(&courier.look(at(29, 9, 0)).await.unwrap()), [date(28)]);
        assert_eq!(desk.sent().await, [["2026-12-28"]], "the one that has begun is not over");
    }

    #[serial]
    #[tokio::test]
    async fn a_day_from_before_the_connection_waits_to_be_asked_for() {
        let desk = Desk::connected(Some(date(29))).await;
        desk.answers(Server { refuse: None }).await;
        let mut courier = courier();
        record(at(28, 9, 0), Some(at(28, 18, 0)));
        assert!(courier.look(at(29, 9, 0)).await.unwrap().is_empty());

        // Correcting it is not sending it.
        let mut outbox = ServerOutbox::new().unwrap();
        outbox.enqueue_changed(date(28), "a pause was added").unwrap();
        assert!(courier.look(at(29, 9, 1)).await.unwrap().is_empty());
        assert_eq!(outbox.count().unwrap(), 1, "it is there for `kasl server flush`");

        // `backfill` and `push` are, whatever became of the first try.
        outbox.enqueue(date(28), "queued by backfill").unwrap();
        assert_eq!(dates(&courier.look(at(29, 9, 2)).await.unwrap()), [date(28)]);
        assert_eq!(outbox.count().unwrap(), 0);

        // And the server has it now, so a correction does go.
        outbox.enqueue_changed(date(28), "a pause was added").unwrap();
        assert_eq!(dates(&courier.look(at(29, 9, 3)).await.unwrap()), [date(28)]);
    }

    #[serial]
    #[tokio::test]
    async fn nothing_goes_by_itself_where_days_are_sent_by_hand() {
        let desk = Desk::connected(None).await;
        desk.answers(Server { refuse: None }).await;
        record(at(28, 9, 0), Some(at(28, 18, 0)));
        ServerOutbox::new().unwrap().enqueue(date(28), "offline").unwrap();

        assert!(courier().look(at(29, 9, 0)).await.unwrap().is_empty());
        assert!(desk.sent().await.is_empty());
    }

    #[serial]
    #[tokio::test]
    async fn a_refused_day_is_not_offered_again_until_it_changes() {
        let desk = Desk::connected(Some(date(28))).await;
        desk.answers(Server {
            refuse: Some("tasks[0]: name is empty"),
        })
        .await;
        let mut courier = courier();
        record(at(28, 9, 0), Some(at(28, 18, 0)));

        let outcomes = courier.look(at(28, 20, 0)).await.unwrap();
        assert!(matches!(outcomes[..], [Delivered::Refused { .. }]), "got {outcomes:?}");
        assert!(courier.look(at(28, 20, 1)).await.unwrap().is_empty());
        assert_eq!(desk.sent().await.len(), 1);
        let refused = ServerDays::new().unwrap().refused(&desk.connection().url).unwrap();
        assert_eq!(refused[0].refused.as_deref(), Some("tasks[0]: name is empty"));

        desk.answers(Server { refuse: None }).await;
        record(at(28, 9, 0), Some(at(28, 18, 30)));
        assert_eq!(dates(&courier.look(at(28, 20, 2)).await.unwrap()), [date(28)]);
        assert!(ServerDays::new().unwrap().refused(&desk.connection().url).unwrap().is_empty());
    }

    #[serial]
    #[tokio::test]
    async fn a_revoked_token_loses_no_day() {
        let desk = Desk::connected(Some(date(28))).await;
        desk.answers(ResponseTemplate::new(401).set_body_json(json!({ "error": "the token is not recognized" })))
            .await;
        record(at(28, 9, 0), Some(at(28, 18, 0)));
        let mut courier = courier();

        let outcomes = courier.look(at(28, 20, 0)).await.unwrap();
        assert!(matches!(outcomes[..], [Delivered::Deferred { .. }]), "got {outcomes:?}");
        assert_eq!(ServerOutbox::new().unwrap().count().unwrap(), 1);
        assert!(courier.look(at(28, 20, 1)).await.unwrap().is_empty(), "and is not asked about every minute");
        assert_eq!(desk.sent().await.len(), 1);

        // A watcher that starts with the token renewed.
        desk.answers(Server { refuse: None }).await;
        assert_eq!(dates(&self::courier().look(at(28, 20, 2)).await.unwrap()), [date(28)]);
        assert_eq!(ServerOutbox::new().unwrap().count().unwrap(), 0);
    }

    #[serial]
    #[tokio::test]
    async fn a_change_taken_back_is_owed_to_nobody() {
        let desk = Desk::connected(Some(date(28))).await;
        desk.answers(Server { refuse: None }).await;
        let mut courier = courier();
        record(at(28, 9, 0), Some(at(28, 18, 0)));
        courier.look(at(28, 20, 0)).await.unwrap();

        let mut outbox = ServerOutbox::new().unwrap();
        outbox.enqueue_changed(date(28), "changed by a removal").unwrap();
        assert!(courier.look(at(28, 20, 1)).await.unwrap().is_empty());
        assert_eq!(outbox.count().unwrap(), 0);
        assert_eq!(desk.sent().await.len(), 1);
    }

    #[serial]
    #[tokio::test]
    async fn no_more_than_two_weeks_are_looked_through() {
        let desk = Desk::connected(Some(date(1))).await;
        desk.answers(Server { refuse: None }).await;
        for day in [10, 15, 16] {
            record(at(day, 9, 0), Some(at(day, 18, 0)));
        }
        let now = at(29, 9, 0);
        assert_eq!(now.date() - date(15), TimeDelta::days(14));
        assert_eq!(dates(&courier().look(now).await.unwrap()), [date(15), date(16)]);
    }
}
