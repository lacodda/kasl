//! Plan and fact: how long a task was expected to take, how long it took, and
//! what a day's work went on.
//!
//! The watcher sees hours and not what they were for, so both are only ever
//! what somebody said: `task add --estimate 2h`, `task edit 5 --spent 45m`.
//! The hours nobody said anything of are shown as just that, rather than
//! shared out among the tasks by a guess.
//!
//! An estimate is of the whole task and goes along when it is carried into
//! another day; the time spent is of the one day it was said for.

use crate::libs::formatter::format_span;
use crate::libs::report::Away;
use crate::libs::task::Task;
use chrono::Duration;
use std::collections::HashMap;

/// The longest estimate, in minutes: what is longer is a typing slip.
pub const MAX_ESTIMATE: u32 = 999 * 60;

/// The most one day can have taken, in minutes.
pub const MAX_SPENT: u32 = 24 * 60;

/// Reads an estimate from a command line, in minutes; `0` is none.
pub fn estimate(text: &str) -> Result<u32, String> {
    at_most(text, MAX_ESTIMATE, "no task is estimated at more than 999 hours here")
}

/// Reads the time one day took from a command line, in minutes; `0` is none.
pub fn spent(text: &str) -> Result<u32, String> {
    at_most(text, MAX_SPENT, "it is the time of one day, which has 24 hours")
}

fn at_most(text: &str, most: u32, why: &str) -> Result<u32, String> {
    match minutes(text)? {
        said if said > most => Err(why.to_string()),
        said => Ok(said),
    }
}

/// Reads `2h`, `45m`, `1h30m`, `1h 30m`, `1.5h`, `1:30` and `0`.
///
/// A number alone is refused: 2 may be hours and 90 minutes. So is a day:
/// whether `1d` is eight hours is the reader's rule and not kasl's.
fn minutes(text: &str) -> Result<u32, String> {
    let said = text.trim().to_lowercase().replace(',', ".");
    let misread = || format!("'{}' is not a length of time; say it as 2h, 45m or 1h30m", text.trim());
    if said == "0" {
        return Ok(0);
    }
    if let Some((hours, minutes)) = said.split_once(':') {
        let (hours, minutes): (u32, u32) = (hours.parse().map_err(|_| misread())?, minutes.parse().map_err(|_| misread())?);
        return if minutes < 60 {
            together(hours, minutes).ok_or_else(misread)
        } else {
            Err(misread())
        };
    }
    let is_number = |text: &str| text.starts_with(|c: char| c.is_ascii_digit()) && text.parse::<f64>().is_ok();
    if is_number(&said) {
        return Err(format!("'{said}' has no unit; say {said}h or {said}m"));
    }
    if said.strip_suffix(['d', 'w']).is_some_and(|amount| is_number(amount.trim())) {
        return Err(format!("'{said}' is as long as your day is; say it in hours"));
    }

    let (hours, rest) = match said.split_once('h') {
        Some((hours, rest)) => (Some(hours.trim()), rest.trim()),
        None => (None, said.as_str()),
    };
    let rest = (!rest.is_empty()).then_some(rest);
    let minutes = match rest {
        Some(rest) => rest.strip_suffix('m').ok_or_else(misread)?.trim().parse().map_err(|_| misread())?,
        None => 0,
    };
    match hours {
        None if rest.is_none() => Err(misread()),
        None => Ok(minutes),
        // A part of an hour is said one way: 1.5h, or 1h30m.
        Some(hours) if hours.contains('.') => match hours.parse::<f64>() {
            Ok(hours) if rest.is_none() && (0.0..=100_000.0).contains(&hours) => Ok((hours * 60.0).round() as u32),
            _ => Err(misread()),
        },
        Some(hours) => together(hours.parse().map_err(|_| misread())?, minutes).ok_or_else(misread),
    }
}

fn together(hours: u32, minutes: u32) -> Option<u32> {
    hours.checked_mul(60)?.checked_add(minutes)
}

/// Minutes in words: `1h 30m`.
pub fn said(minutes: u32) -> String {
    format_span(&Duration::minutes(i64::from(minutes)))
}

/// What a day's work went on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayWent {
    /// What somebody said a time of, the longest first.
    pub parts: Vec<Part>,
    /// The work nobody said anything of.
    pub unsaid: Duration,
    /// By how much what was said is more than was worked.
    pub over: Duration,
}

/// One thing a day went on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub what: What,
    /// What it took of this day.
    pub took: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// A task, by its place among the day's, with its estimate and all it has
    /// taken up to this day's end, in minutes.
    Task { at: usize, estimate: Option<u32>, so_far: u32 },
    /// Time away that is work, such as a meeting, by its reason.
    Away(Option<String>),
}

impl DayWent {
    /// Adds the day up; `None` when no task of it says a time.
    ///
    /// `before` is what each chain took on the days before this one.
    pub fn of(tasks: &[Task], away: &[Away], work: Duration, before: &HashMap<i32, u32>) -> Option<DayWent> {
        let mut parts: Vec<Part> = Vec::new();
        for (at, task) in tasks.iter().enumerate() {
            let Some(spent) = task.spent else { continue };
            let chain = task.chain();
            // Two rows of one task on a day are one thing it went on.
            let there = parts
                .iter_mut()
                .find(|part| matches!(part.what, What::Task { at, .. } if chain.is_some() && tasks[at].chain() == chain));
            match there {
                Some(Part {
                    what: What::Task { at: last, estimate, so_far },
                    took,
                }) => {
                    *last = at;
                    *estimate = task.estimate.or(*estimate);
                    *so_far += spent;
                    *took += Duration::minutes(i64::from(spent));
                }
                _ => parts.push(Part {
                    what: What::Task {
                        at,
                        estimate: task.estimate,
                        so_far: spent + chain.and_then(|chain| before.get(&chain)).copied().unwrap_or(0),
                    },
                    took: Duration::minutes(i64::from(spent)),
                }),
            }
        }
        if parts.is_empty() {
            return None;
        }
        parts.extend(away.iter().filter(|away| away.work).map(|away| Part {
            what: What::Away(away.reason.clone()),
            took: away.time,
        }));
        parts.sort_by_key(|part| std::cmp::Reverse(part.took));
        let told = parts.iter().fold(Duration::zero(), |sum, part| sum + part.took);
        Some(DayWent {
            parts,
            unsaid: (work - told).max(Duration::zero()),
            over: (told - work).max(Duration::zero()),
        })
    }
}

/// How a task stands against its plan: `3h of 2h planned, 1h over`. `None`
/// when there is nothing to add to what today took.
pub fn standing(estimate: Option<u32>, so_far: u32, took: Duration) -> Option<String> {
    let Some(estimate) = estimate else {
        return (i64::from(so_far) > took.num_minutes()).then(|| format!("{} so far", said(so_far)));
    };
    let over = match so_far.saturating_sub(estimate) {
        0 => String::new(),
        over => format!(", {} over", said(over)),
    };
    Some(format!("{} of {} planned{over}", said(so_far), said(estimate)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: i32, chain: i32, estimate: Option<u32>, spent: Option<u32>) -> Task {
        Task {
            id: Some(id),
            task_id: Some(chain),
            estimate,
            spent,
            ..Task::new("A task", "", Some(50))
        }
    }

    #[test]
    fn a_length_of_time_is_read_the_ways_people_write_it() {
        for (text, minutes) in [
            ("2h", 120),
            ("45m", 45),
            ("1h30m", 90),
            (" 1H 30M ", 90),
            ("1.5h", 90),
            ("1,5h", 90),
            ("0.25h", 15),
            ("1:30", 90),
            ("90m", 90),
            ("0", 0),
            ("0m", 0),
        ] {
            assert_eq!(estimate(text), Ok(minutes), "{text}");
        }
    }

    #[test]
    fn what_could_be_two_things_is_refused_with_what_to_say() {
        for (text, says) in [
            ("90", "say 90h or 90m"),
            ("1.5", "no unit"),
            ("1d", "in hours"),
            ("2w", "in hours"),
            ("", "2h, 45m or 1h30m"),
            ("h", "2h, 45m or 1h30m"),
            ("m", "2h, 45m or 1h30m"),
            ("1h30", "2h, 45m or 1h30m"),
            ("1.5h30m", "2h, 45m or 1h30m"),
            ("1:75", "2h, 45m or 1h30m"),
            ("-2h", "2h, 45m or 1h30m"),
            ("nanh", "2h, 45m or 1h30m"),
            ("1e9h", "2h, 45m or 1h30m"),
            ("soon", "2h, 45m or 1h30m"),
            ("1000h", "999 hours"),
            ("99999999h", "2h, 45m or 1h30m"),
        ] {
            let error = estimate(text).unwrap_err();
            assert!(error.contains(says), "{text}: {error}");
        }
        assert!(spent("25h").unwrap_err().contains("24 hours"));
        assert_eq!(spent("24h"), Ok(MAX_SPENT));
    }

    #[test]
    fn a_day_is_told_by_what_was_said_and_the_rest_is_not_guessed() {
        let tasks = [task(5, 2, Some(240), Some(190)), task(6, 6, None, None), task(7, 7, Some(60), Some(30))];
        let meeting = Away {
            reason: Some("meeting".into()),
            work: true,
            time: Duration::minutes(60),
        };
        let lunch = Away {
            reason: Some("lunch".into()),
            work: false,
            time: Duration::minutes(50),
        };
        let went = DayWent::of(&tasks, &[meeting, lunch], Duration::minutes(460), &HashMap::from([(2, 120)])).unwrap();
        let told: Vec<(What, i64)> = went.parts.iter().map(|part| (part.what.clone(), part.took.num_minutes())).collect();
        assert_eq!(
            told,
            [
                (
                    What::Task {
                        at: 0,
                        estimate: Some(240),
                        so_far: 310
                    },
                    190
                ),
                (What::Away(Some("meeting".into())), 60),
                (
                    What::Task {
                        at: 2,
                        estimate: Some(60),
                        so_far: 30
                    },
                    30
                ),
            ]
        );
        assert_eq!((went.unsaid.num_minutes(), went.over.num_minutes()), (180, 0));
    }

    #[test]
    fn two_rows_of_one_task_are_one_thing_and_too_much_said_is_told() {
        let tasks = [task(5, 5, Some(60), Some(30)), task(6, 5, Some(90), Some(45))];
        let went = DayWent::of(&tasks, &[], Duration::minutes(60), &HashMap::new()).unwrap();
        assert_eq!(went.parts.len(), 1);
        assert_eq!(
            went.parts[0].what,
            What::Task {
                at: 1,
                estimate: Some(90),
                so_far: 75
            }
        );
        assert_eq!((went.unsaid.num_minutes(), went.over.num_minutes()), (0, 15));
    }

    #[test]
    fn a_day_nobody_said_a_time_of_has_nothing_to_tell() {
        let meeting = Away {
            reason: None,
            work: true,
            time: Duration::minutes(60),
        };
        assert_eq!(
            DayWent::of(&[task(1, 1, Some(120), None)], &[meeting], Duration::minutes(400), &HashMap::new()),
            None
        );
    }

    #[test]
    fn a_task_stands_by_its_plan() {
        let hour = Duration::minutes(60);
        assert_eq!(standing(Some(120), 180, hour).as_deref(), Some("3h of 2h planned, 1h over"));
        assert_eq!(standing(Some(120), 60, hour).as_deref(), Some("1h of 2h planned"));
        assert_eq!(standing(None, 180, hour).as_deref(), Some("3h so far"));
        assert_eq!(standing(None, 60, hour), None);
    }
}
