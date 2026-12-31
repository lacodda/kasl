#[cfg(test)]
mod tests {
    use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
    use kasl::db::workdays::Workday;
    use kasl::libs::pause::Pause;
    use kasl::libs::productivity::Productivity;
    use serial_test::serial;
    use tempfile::TempDir;
    use test_context::{TestContext, test_context};

    /// Test context for productivity calculation tests.
    struct ProductivityTestContext {
        _temp_dir: TempDir,
    }

    impl TestContext for ProductivityTestContext {
        fn setup() -> Self {
            let temp_dir = tempfile::tempdir().unwrap();
            // SAFETY: tests touching the env are #[serial] or single-threaded setup
            unsafe {
                std::env::set_var("HOME", temp_dir.path());
            }
            // SAFETY: tests touching the env are #[serial] or single-threaded setup
            unsafe {
                std::env::set_var("LOCALAPPDATA", temp_dir.path());
            }
            ProductivityTestContext { _temp_dir: temp_dir }
        }
    }

    fn create_test_workday() -> Workday {
        let date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
        let start = NaiveDateTime::new(date, NaiveTime::from_hms_opt(9, 0, 0).unwrap());
        let end = NaiveDateTime::new(date, NaiveTime::from_hms_opt(17, 0, 0).unwrap());

        Workday {
            id: 1,
            date,
            start,
            end: Some(end),
        }
    }

    fn create_test_workday_with_duration(duration: Duration) -> Workday {
        let date = NaiveDate::from_ymd_opt(2024, 1, 15).unwrap();
        let start = NaiveDateTime::new(date, NaiveTime::from_hms_opt(9, 0, 0).unwrap());
        let end = start + duration;

        Workday {
            id: 1,
            date,
            start,
            end: Some(end),
        }
    }

    #[test_context(ProductivityTestContext)]
    #[serial]
    #[test]
    fn test_productivity_calculation_no_pauses(_ctx: &mut ProductivityTestContext) {
        let workday = create_test_workday();
        let pauses = vec![];

        let productivity_calc = Productivity::with_test_data(&workday, pauses, vec![]);
        let productivity = productivity_calc.calculate_productivity();
        assert_eq!(productivity, 100.0);
    }

    #[test_context(ProductivityTestContext)]
    #[serial]
    #[test]
    fn test_productivity_calculation_with_pauses(_ctx: &mut ProductivityTestContext) {
        let workday = create_test_workday();
        let pauses = vec![Pause::detected(
            1,
            NaiveDateTime::new(workday.date, NaiveTime::from_hms_opt(10, 0, 0).unwrap()),
            Some(NaiveDateTime::new(workday.date, NaiveTime::from_hms_opt(10, 15, 0).unwrap())),
            Some(Duration::minutes(15)),
        )];

        let productivity_calc = Productivity::with_test_data(&workday, pauses, vec![]);
        let productivity = productivity_calc.calculate_productivity();
        // 8 hours work, 15 minutes pause = 7:45 / 8:00 = 96.875%
        assert!((productivity - 96.875).abs() < 0.001);
    }

    #[test_context(ProductivityTestContext)]
    #[serial]
    #[test]
    fn test_productivity_calculation_with_breaks(_ctx: &mut ProductivityTestContext) {
        let workday = create_test_workday();
        // A manual break is now just a protected long pause.
        let long_pauses = vec![Pause {
            id: 1,
            start: NaiveDateTime::new(workday.date, NaiveTime::from_hms_opt(12, 0, 0).unwrap()),
            end: Some(NaiveDateTime::new(workday.date, NaiveTime::from_hms_opt(13, 0, 0).unwrap())),
            duration: Some(Duration::hours(1)),
            protected: true,
            reason: None,
            work: false,
            source: None,
        }];

        let productivity_calc = Productivity::with_test_data(&workday, vec![], long_pauses);
        let productivity = productivity_calc.calculate_productivity();
        // 8 hours total, 1 hour break excluded = 7/7 = 100%
        assert_eq!(productivity, 100.0);
    }

    #[test_context(ProductivityTestContext)]
    #[serial]
    #[test]
    fn test_productivity_calculation_with_pauses_and_breaks(_ctx: &mut ProductivityTestContext) {
        let workday = create_test_workday();
        let short_pauses = vec![Pause::detected(
            1,
            NaiveDateTime::new(workday.date, NaiveTime::from_hms_opt(10, 0, 0).unwrap()),
            Some(NaiveDateTime::new(workday.date, NaiveTime::from_hms_opt(10, 15, 0).unwrap())),
            Some(Duration::minutes(15)),
        )];
        // A manual break is now just a protected long pause.
        let long_pauses = vec![Pause {
            id: 1,
            start: NaiveDateTime::new(workday.date, NaiveTime::from_hms_opt(12, 0, 0).unwrap()),
            end: Some(NaiveDateTime::new(workday.date, NaiveTime::from_hms_opt(13, 0, 0).unwrap())),
            duration: Some(Duration::hours(1)),
            protected: true,
            reason: None,
            work: false,
            source: None,
        }];

        let productivity_calc = Productivity::with_test_data(&workday, short_pauses, long_pauses);
        let productivity = productivity_calc.calculate_productivity();
        // Available = 8h - 1h long pause = 7h; Net = 7h - 15min short pause = 6h45m
        // Productivity = 405 / 420 * 100 = 96.42857...%
        assert!((productivity - 96.428571).abs() < 0.001);
    }

    #[test_context(ProductivityTestContext)]
    #[serial]
    #[test]
    fn test_productivity_for_intervals_no_pauses(_ctx: &mut ProductivityTestContext) {
        let work_time = Duration::hours(6);
        let workday = create_test_workday_with_duration(work_time);
        let pauses = vec![];

        let productivity_calc = Productivity::with_test_data(&workday, pauses, vec![]);
        let productivity = productivity_calc.calculate_productivity();
        assert_eq!(productivity, 100.0);
    }

    #[test_context(ProductivityTestContext)]
    #[serial]
    #[test]
    fn test_productivity_for_intervals_with_pauses(_ctx: &mut ProductivityTestContext) {
        let work_time = Duration::hours(6);
        let workday = create_test_workday_with_duration(work_time);
        let pauses = vec![Pause::detected(
            1,
            NaiveDate::from_ymd_opt(2024, 1, 15).unwrap().and_hms_opt(10, 0, 0).unwrap(),
            Some(NaiveDate::from_ymd_opt(2024, 1, 15).unwrap().and_hms_opt(10, 15, 0).unwrap()),
            Some(Duration::minutes(15)),
        )];

        let productivity_calc = Productivity::with_test_data(&workday, pauses, vec![]);
        let productivity = productivity_calc.calculate_productivity();
        // 6 hours work, 15 minutes pause = 5:45 / 6:00 = 95.833%
        assert!((productivity - 95.833333).abs() < 0.001);
    }

    #[test_context(ProductivityTestContext)]
    #[serial]
    #[test]
    fn test_productivity_edge_cases(_ctx: &mut ProductivityTestContext) {
        // Test zero work time
        let zero_work = Duration::zero();
        let workday = create_test_workday_with_duration(zero_work);
        let productivity_calc = Productivity::with_test_data(&workday, vec![], vec![]);
        let productivity = productivity_calc.calculate_productivity();
        assert_eq!(productivity, 0.0);

        // Test productivity clamping (should not exceed 100%)
        let work_time = Duration::hours(1);
        let workday = create_test_workday_with_duration(work_time);
        let negative_pause = vec![Pause::detected(
            1,
            NaiveDate::from_ymd_opt(2024, 1, 15).unwrap().and_hms_opt(10, 0, 0).unwrap(),
            Some(NaiveDate::from_ymd_opt(2024, 1, 15).unwrap().and_hms_opt(9, 0, 0).unwrap()), // End before start (invalid)
            Some(Duration::hours(-2)),                                                         // Negative duration
        )];

        let productivity_calc = Productivity::with_test_data(&workday, vec![], negative_pause);
        let productivity = productivity_calc.calculate_productivity();
        assert!((0.0..=100.0).contains(&productivity));
    }

    #[test_context(ProductivityTestContext)]
    #[serial]
    #[test]
    fn test_productivity_boundary_values(_ctx: &mut ProductivityTestContext) {
        let workday = create_test_workday();

        // Test with pauses equal to work time (should be 0% productivity)
        let massive_pause = vec![Pause::detected(1, workday.start, workday.end, Some(Duration::hours(8)))];

        let productivity_calc = Productivity::with_test_data(&workday, vec![], massive_pause);
        let productivity = productivity_calc.calculate_productivity();
        assert_eq!(productivity, 0.0);

        // Test with a manual break (now a protected long pause) equal to work time
        // (should be 0% productivity due to no available time)
        let massive_break = vec![Pause {
            id: 1,
            start: workday.start,
            end: workday.end,
            duration: Some(Duration::hours(8)),
            protected: true,
            reason: None,
            work: false,
            source: None,
        }];

        let productivity_calc = Productivity::with_test_data(&workday, vec![], massive_break);
        let productivity = productivity_calc.calculate_productivity();
        assert_eq!(productivity, 0.0);
    }

    /// An unclosed day ends where the night's pause began, and the night does
    /// not count against it: a pause counts for the part of it inside the day.
    ///
    /// Found on the owner's data: once the day ended at 21:51, the 6-hour
    /// pause from 21:51 to 04:07 the next morning was still subtracted whole,
    /// and a day of 78.7 % read 0 %.
    #[test]
    fn a_pause_past_the_end_counts_only_inside_the_day() {
        let date = NaiveDate::from_ymd_opt(2026, 10, 26).unwrap();
        let at = |d: NaiveDate, h: u32, m: u32| NaiveDateTime::new(d, NaiveTime::from_hms_opt(h, m, 0).unwrap());
        let next = date.succ_opt().unwrap();
        let workday = Workday {
            id: 1,
            date,
            start: at(date, 9, 0),
            end: None,
        };
        let short = Pause::detected(1, at(date, 12, 0), Some(at(date, 12, 30)), Some(Duration::minutes(30)));
        let night = Pause::detected(2, at(date, 17, 0), Some(at(next, 4, 0)), Some(Duration::hours(11)));

        let productivity = Productivity::with_test_data(&workday, vec![short], vec![night]).calculate_productivity();

        // 09:00-17:00 is eight hours, half an hour of it short pauses.
        assert!((productivity - 93.75).abs() < 0.01, "{productivity}");
    }
}
