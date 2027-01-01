//! Finished days going to the team server by themselves.
//!
//! A day used to go when somebody typed `kasl server push`, which is to say
//! that it did not go: the team saw nobody who forgot, and the pages of the
//! server were as full as its most careful people. Now a day goes when it is
//! over. `kasl end` sends the one it closes, and the watcher sends whatever is
//! still to go: a day closed some other way, the day nobody closed, one that
//! was corrected after it went, and the ones a server that was down has missed.
//!
//! Four rules shape it:
//!
//! * **Only finished days.** One that is still going on is not the team's yet:
//!   connecting agrees to that, and to no more ([`crate::libs::pulse`]).
//! * **Only from the day it was agreed to** ([`KaslServerConfig::send_days_from`]).
//!   What was recorded before the connection goes with `kasl server backfill`,
//!   by somebody's own hand, and a correction to such a day does not send it.
//! * **What is there is compared, not what happened.** A day goes when what
//!   would be sent differs from what the server last answered for, whichever
//!   command, button or setting made it differ. Nothing has to remember to
//!   announce a change.
//! * **A day is only refused once.** One the server will not take as it is
//!   waits until something in it changes, and is named where a person looks.
//!
//! The decisions are in `docs/adr/0033-finished-days-go-by-themselves.md`.

use crate::api::kasl_server::{AGENT_TOKEN_PROMPT, AGENT_TOKEN_SECRET, DayUpload, KaslServer};
use crate::db::calendar::CalendarDays;
use crate::db::server_days::{Answer, ServerDays};
use crate::db::server_outbox::ServerOutbox;
use crate::db::workdays::{Workday, Workdays};
use crate::libs::config::{Config, KaslServerConfig};
use crate::libs::daemon;
use crate::libs::day_delivery::{Delivered, deliver};
use crate::libs::day_upload::build_day_upload;
use crate::libs::messages::Message;
use crate::libs::pulse::{StatusLine, format_ago};
use crate::libs::secret::Secret;
use crate::{msg_success, msg_warning};
use anyhow::Result;
use chrono::{DateTime, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use tracing::{debug, warn};

/// How far back a day is looked at for a difference.
///
/// Two weeks of days are read in a few milliseconds, and hold nearly every
/// correction there is. An older day that changes is put in the outbox by the
/// command that changed it ([`crate::libs::day_delivery::queue_changed_days`]).
pub const LOOK_BACK: Days = Days::new(14);

/// How long the watcher leaves a day to whoever has just ended it.
///
/// `kasl end` sends the day itself, after the questions about its tasks; the
/// watcher sending it meanwhile would send it as it was before the answers.
const LEFT_TO_WHOEVER_ENDED_IT: TimeDelta = TimeDelta::minutes(2);

/// How often the watcher looks.
const TICK: Duration = Duration::from_secs(60);

/// How long it leaves a server that did not take a day.
const RETRY: Duration = Duration::from_secs(5 * 60);

/// How long a command waits for the server before leaving the day to go later.
/// Whoever ends a day is on the way out.
const PATIENCE: Duration = Duration::from_secs(5);

/// A day as the server would get it, in a few letters: two that are alike have
/// the same.
///
/// Over the times as they were recorded, without the offset each is sent with.
/// The offset is this machine's today, and somebody who flew two zones east
/// has not worked the last fortnight two hours earlier.
pub fn fingerprint(day: &DayUpload) -> Result<String> {
    let mut content = serde_json::to_value(day)?;
    forget_offsets(&mut content);
    let digest = Sha256::digest(content.to_string().as_bytes());
    Ok(digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect())
}

fn forget_offsets(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(text) => {
            if let Ok(moment) = DateTime::parse_from_rfc3339(text) {
                *text = moment.naive_local().to_string();
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(forget_offsets),
        serde_json::Value::Object(fields) => fields.values_mut().for_each(forget_offsets),
        _ => {}
    }
}

/// Whether nothing more will be added to this day by itself.
///
/// A past day nobody ended is over once a later one has begun, and by noon of
/// the next day whatever happened: until then it may be somebody working into
/// the night.
fn is_over(workday: &Workday, last_begun: NaiveDate, now: NaiveDateTime) -> bool {
    workday.end.is_some()
        || workday.date < last_begun
        || workday
            .date
            .succ_opt()
            .is_some_and(|next| now >= next.and_time(NaiveTime::MIN) + TimeDelta::hours(12))
}

/// The days that should go to `server` now, oldest first.
///
/// `just_ended` has the ones ended a moment ago among them: a command that
/// ended a day sends it, and the watcher gives that command its time.
///
/// On the way the outbox is rid of days the server turns out to have.
pub fn due(server: &KaslServerConfig, now: NaiveDateTime, just_ended: bool) -> Result<Vec<NaiveDate>> {
    let Some(from) = server.send_days_from else {
        return Ok(Vec::new());
    };
    let today = now.date();
    let since = today.checked_sub_days(LOOK_BACK).map_or(from, |back| back.max(from));
    let answers = ServerDays::new()?;
    let mut due = BTreeSet::new();

    let mut workdays = Workdays::new()?;
    let recorded = if since <= today { workdays.fetch_range(since, today)? } else { Vec::new() };
    let last_begun = recorded.last().map_or(today, |workday| workday.date);
    let mut looked_at = BTreeSet::new();
    for workday in &recorded {
        looked_at.insert(workday.date);
        let fresh = workday.date == today && workday.end.is_some_and(|end| now - end < LEFT_TO_WHOEVER_ENDED_IT);
        if is_over(workday, last_begun, now) && (just_ended || !fresh) && differs(&answers, server, workday.date)? {
            due.insert(workday.date);
        }
    }

    // A day off has nothing in it to wait for.
    let days_off = CalendarDays::new()?;
    if since <= today {
        for day in days_off.taken_off(since, today)? {
            if looked_at.insert(day.date) && differs(&answers, server, day.date)? {
                due.insert(day.date);
            }
        }
    }

    let mut outbox = ServerOutbox::new()?;
    for owed in outbox.pending()? {
        if looked_at.contains(&owed.date) {
            // Nothing is owed of a day the server has as it is: a change was
            // taken back before it went. Otherwise it is due already, or is
            // still going on and will be.
            if !differs(&answers, server, owed.date)? {
                outbox.remove(owed.date)?;
            }
            continue;
        }
        if owed.asked || owed.date >= from || answers.answer(&server.url, owed.date)?.is_some() {
            due.insert(owed.date);
        }
    }
    Ok(due.into_iter().collect())
}

/// Whether the server has yet to answer for this day as it is now. One that
/// cannot be put together is due too: sending it is where its reason is said.
fn differs(answers: &ServerDays, server: &KaslServerConfig, date: NaiveDate) -> Result<bool> {
    match build_day_upload(date) {
        Ok(Some(day)) => Ok(!answers.has(&server.url, date, &fingerprint(&day)?)?),
        Ok(None) => Ok(false),
        Err(_) => Ok(true),
    }
}

/// Whether a change to `date` reaches the team server with nobody asking.
pub fn takes(date: NaiveDate) -> Result<bool> {
    let Some(server) = Config::read().unwrap_or_default().kasl_server else {
        return Ok(false);
    };
    let Some(from) = server.send_days_from else {
        return Ok(false);
    };
    Ok(date >= from || ServerDays::new()?.answer(&server.url, date)?.is_some())
}

/// What to say of days a command has just queued because they changed.
///
/// `days` is how the command names them.
pub fn queued(dates: &[NaiveDate], days: String) -> Result<Message> {
    for date in dates {
        if !takes(*date)? {
            return Ok(Message::KaslServerDaysQueued(days));
        }
    }
    Ok(Message::KaslServerDaysGoAgain(days))
}

/// Where the agent token comes from.
type TokenSource = Box<dyn Fn() -> Option<String> + Send + Sync>;

/// The watcher's side of it, one look at a time.
///
/// Everything is read again on each look, so connecting, disconnecting and
/// `kasl server days` take effect without a restart.
pub struct Courier {
    token: TokenSource,
    /// Nothing is tried before this: the server has just failed to take a day.
    waits_until: Option<Instant>,
    last_failure: Option<String>,
}

impl Courier {
    /// A courier taking the token from the OS keyring.
    pub fn new() -> Self {
        Self::with_token(Box::new(stored_token))
    }

    /// A courier taking it from `token` - the keyring is not reachable from
    /// every test runner.
    pub fn with_token(token: TokenSource) -> Self {
        Self {
            token,
            waits_until: None,
            last_failure: None,
        }
    }

    /// One look: sends what is due, and returns what came of each day.
    pub async fn look(&mut self, now: NaiveDateTime) -> Result<Vec<Delivered>> {
        let Some(server) = Config::read()?.kasl_server.filter(|server| server.send_days_from.is_some()) else {
            self.waits_until = None;
            return Ok(Vec::new());
        };
        if self.waits_until.is_some_and(|until| Instant::now() < until) {
            return Ok(Vec::new());
        }
        self.waits_until = None;

        let dates = due(&server, now, false)?;
        if dates.is_empty() {
            return Ok(Vec::new());
        }
        let outcomes = send(&server, (self.token)(), &dates).await;
        if outcomes.as_ref().map_or(true, |outcomes| outcomes.iter().any(Delivered::is_deferred)) {
            self.waits_until = Some(Instant::now() + RETRY);
        }
        let outcomes = outcomes?;
        self.note(&outcomes);
        Ok(outcomes)
    }

    /// Writes down what came of it: each day once, and a failure once for as
    /// long as it stays the same.
    fn note(&mut self, outcomes: &[Delivered]) {
        let mut failure = None;
        for outcome in outcomes {
            match outcome {
                Delivered::Accepted { date, .. } => debug!("{date} went to the team server"),
                Delivered::Refused { date, reason } => warn!("The team server refused {date}: {reason}"),
                Delivered::Deferred { reason, .. } => failure = Some(reason.clone()),
            }
        }
        if failure != self.last_failure
            && let Some(reason) = &failure
        {
            warn!("Days did not reach the team server: {reason}");
        }
        self.last_failure = failure;
    }
}

impl Default for Courier {
    fn default() -> Self {
        Self::new()
    }
}

fn stored_token() -> Option<String> {
    Secret::new(AGENT_TOKEN_SECRET, AGENT_TOKEN_PROMPT).try_get_cached()
}

/// Sends `dates`. What keeps a request from being made at all is a reason the
/// days wait for, like any other.
async fn send(server: &KaslServerConfig, token: Option<String>, dates: &[NaiveDate]) -> Result<Vec<Delivered>> {
    let mut outbox = ServerOutbox::new()?;
    let client = match (KaslServer::new(server), token) {
        (Ok(client), Some(token)) => return deliver(&client, &token, &mut outbox, dates).await,
        (Ok(_), None) => Message::KaslServerTokenMissing.to_string(),
        (Err(error), _) => format!("{error:#}"),
    };
    defer(&mut outbox, dates, &client)
}

fn defer(outbox: &mut ServerOutbox, dates: &[NaiveDate], reason: &str) -> Result<Vec<Delivered>> {
    dates
        .iter()
        .map(|&date| {
            outbox.enqueue(date, reason)?;
            Ok(Delivered::Deferred {
                date,
                reason: reason.to_string(),
            })
        })
        .collect()
}

/// Sends what there is to send after a command has ended a day, and says what
/// came of it.
///
/// Nothing that goes wrong here fails the command: the day has ended, and a
/// team server that is out of reach is not a reason to doubt it.
pub async fn after_an_end() {
    if let Err(error) = send_after_an_end(stored_token).await {
        msg_warning!(Message::KaslServerDaysNotLookedAt(format!("{error:#}")));
    }
}

async fn send_after_an_end(token: impl Fn() -> Option<String>) -> Result<()> {
    let Some(server) = Config::read()?.kasl_server else {
        return Ok(());
    };
    let dates = due(&server, Local::now().naive_local(), true)?;
    if dates.is_empty() {
        return Ok(());
    }
    let outcomes = match tokio::time::timeout(PATIENCE, send(&server, token(), &dates)).await {
        Ok(outcomes) => outcomes?,
        Err(_) => {
            let reason = format!("no answer from {} in {} seconds", server.url, PATIENCE.as_secs());
            defer(&mut ServerOutbox::new()?, &dates, &reason)?
        }
    };
    say(&outcomes);
    Ok(())
}

fn say(outcomes: &[Delivered]) {
    let mut waiting = Vec::new();
    let mut why = None;
    for outcome in outcomes {
        match outcome {
            Delivered::Accepted { date, pauses, tasks, .. } => msg_success!(Message::KaslServerDayPushed {
                date: date.to_string(),
                pauses: *pauses,
                tasks: *tasks,
            }),
            Delivered::Refused { date, reason } => msg_warning!(Message::KaslServerDayNotTaken {
                date: date.to_string(),
                reason: reason.clone(),
            }),
            Delivered::Deferred { date, reason } => {
                waiting.push(date.to_string());
                why = Some(reason.clone());
            }
        }
    }
    if let Some(reason) = why {
        msg_warning!(Message::KaslServerDaysWait {
            days: waiting.join(", "),
            reason,
            watched: daemon::is_running(),
        });
    }
}

/// How the days go, for whoever asks: what `kasl server days` and `status` say.
#[derive(Debug)]
pub struct Standing {
    /// The first day that goes by itself; `None` when none does.
    pub from: Option<NaiveDate>,
    /// The last one the server took.
    pub last: Option<Answer>,
    /// The ones still to go, and why the last try did not take them.
    pub waiting: usize,
    pub waiting_because: Option<String>,
    /// The ones it would not take as they are.
    pub refused: Vec<Answer>,
    /// Whether a watcher is there to carry them.
    pub watched: bool,
}

impl Standing {
    pub fn read(server: &KaslServerConfig) -> Result<Standing> {
        let answers = ServerDays::new()?;
        let owed = ServerOutbox::new()?.pending()?;
        Ok(Standing {
            from: server.send_days_from,
            last: answers.last_taken(&server.url)?,
            waiting: owed.len(),
            waiting_because: owed.iter().max_by_key(|day| day.last_attempt_at).and_then(|day| day.last_error.clone()),
            refused: answers.refused(&server.url)?,
            watched: daemon::is_running(),
        })
    }

    /// The same in sentences.
    pub fn lines(&self, now: NaiveDateTime) -> Vec<StatusLine> {
        let mut lines = vec![StatusLine::info(match (self.from, &self.last) {
            (None, _) => Message::DaysGoByHand,
            (Some(from), None) => Message::DaysNoneYet(from.to_string()),
            (Some(_), Some(last)) => Message::DaysLastTaken {
                date: last.date.to_string(),
                ago: format_ago((now - last.answered_at).num_seconds()),
            },
        })];
        if self.waiting > 0 {
            lines.push(StatusLine::warning(Message::DaysStillToGo {
                count: self.waiting,
                reason: self.waiting_because.clone(),
            }));
        }
        for day in &self.refused {
            lines.push(StatusLine::warning(Message::KaslServerDayNotTaken {
                date: day.date.to_string(),
                reason: day.refused.clone().unwrap_or_default(),
            }));
        }
        if self.from.is_some() && !self.watched {
            lines.push(StatusLine::warning(Message::DaysNoWatcher));
        }
        lines
    }
}

/// Carries days for as long as the watcher runs.
///
/// Nothing that goes wrong here ends it: a day that cannot go is kept where
/// `kasl server status` finds it, and the recording of the next one goes on.
pub async fn run() {
    let mut courier = Courier::new();
    loop {
        if let Err(error) = courier.look(Local::now().naive_local()).await {
            warn!("Days to the team server: {error:#}");
        }
        tokio::time::sleep(TICK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::kasl_server::PauseUpload;

    fn day(offset: &str) -> DayUpload {
        let at = |time: &str| DateTime::parse_from_rfc3339(&format!("2026-12-30T{time}:00{offset}")).unwrap();
        DayUpload {
            date: NaiveDate::from_ymd_opt(2026, 12, 30).unwrap(),
            started_at: at("09:00"),
            ended_at: Some(at("18:00")),
            kind: None,
            pauses: vec![PauseUpload {
                started_at: at("13:00"),
                ended_at: Some(at("14:00")),
                duration_seconds: Some(3600),
                manual: false,
                reason: None,
            }],
            tasks: Vec::new(),
            tasks_are_complete: true,
        }
    }

    #[test]
    fn a_flight_does_not_change_the_days_behind_it() {
        assert_eq!(fingerprint(&day("+03:00")).unwrap(), fingerprint(&day("+05:00")).unwrap());

        let mut moved = day("+03:00");
        moved.pauses[0].duration_seconds = Some(1800);
        assert_ne!(fingerprint(&day("+03:00")).unwrap(), fingerprint(&moved).unwrap());
    }

    #[test]
    fn a_day_is_over_when_it_is_ended_or_another_has_begun_or_it_is_noon() {
        let date = |day| NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
        let at = |day, hour| date(day).and_hms_opt(hour, 0, 0).unwrap();
        let open = Workday {
            id: 1,
            date: date(29),
            start: at(29, 9),
            end: None,
        };
        let ended = Workday {
            end: Some(at(29, 18)),
            ..open.clone()
        };

        assert!(is_over(&ended, date(29), at(29, 18)));
        assert!(!is_over(&open, date(29), at(29, 23)));
        assert!(!is_over(&open, date(29), at(30, 2)), "somebody may still be at it");
        assert!(is_over(&open, date(30), at(30, 9)), "another day has begun");
        assert!(is_over(&open, date(29), at(30, 12)), "nobody came back to it");
    }
}
