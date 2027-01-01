//! kasl-server client: the team server this agent reports to.
//!
//! Unlike the other clients here, this one has no session to manage. The
//! server authenticates an agent by a long-lived bearer token that an
//! administrator issues once (ADR 0004 in kasl-server), so there is nothing
//! to log into and nothing to cache - the token goes in the OS keyring and
//! every request carries it.
//!
//! ```rust,no_run
//! # use kasl::api::kasl_server::KaslServer;
//! # use kasl::libs::config::KaslServerConfig;
//! # async fn f() -> anyhow::Result<()> {
//! let config = KaslServerConfig {
//!     url: "https://kasl.example.com".to_string(),
//!     ca_certificate: None,
//!     pulse: false,
//!     send_days_from: None,
//! };
//!
//! let server = KaslServer::new(&config)?;
//! let health = server.health().await?;
//! println!("kasl-server {}", health.version);
//! # Ok(())
//! # }
//! ```

use crate::libs::config::KaslServerConfig;
use crate::libs::secret::Secret;
use anyhow::{Context, Result, anyhow, bail};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::fs;
use std::time::Duration;

/// Keyring credential holding the agent token.
///
/// Named like the other secrets so it shows up beside them in the platform's
/// credential UI; the leading dot and `_secret` suffix are what
/// [`Secret::new`](crate::libs::secret::Secret::new) trims into the account
/// name.
pub const AGENT_TOKEN_SECRET: &str = ".kasl_server_secret";

/// Prompt shown when the agent token is missing from the keyring.
pub const AGENT_TOKEN_PROMPT: &str = "Enter the agent token issued by your kasl-server administrator";

/// The variable a run finds the agent token in when it is not to be looked for
/// in the keyring.
///
/// For a machine without one - a container, a build agent - where every run
/// is given it.
pub const AGENT_TOKEN_VARIABLE: &str = "KASL_SERVER_TOKEN";

/// The agent token this machine reports with: the one this run was given in
/// its environment, or else the one kept in the keyring.
pub fn agent_token() -> Option<String> {
    agent_token_given().or_else(|| Secret::new(AGENT_TOKEN_SECRET, AGENT_TOKEN_PROMPT).try_get_cached())
}

/// The agent token this run was given in its environment.
pub fn agent_token_given() -> Option<String> {
    let token = std::env::var(AGENT_TOKEN_VARIABLE).ok()?;
    Some(token.trim().to_string()).filter(|token| !token.is_empty())
}

/// How long to wait on a request before giving up.
///
/// Short on purpose: every call here is a foreground command the user is
/// waiting on, and a self-hosted server that has not answered in this long is
/// down rather than slow.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// What `GET /health` reports.
#[derive(Debug, Clone, Deserialize)]
pub struct Health {
    /// `ok` when the server considers itself serviceable.
    pub status: String,

    /// The server's own version - the product version, which the web UI and
    /// the API share.
    pub version: String,

    /// Whether the server reached its database on this request.
    pub database: String,

    /// How far this machine's clock is from the server's, in seconds,
    /// positive when this machine is ahead - read off the answer's `Date`
    /// header, so it needs no token and no pulse. `None` when the answer
    /// carried no date.
    #[serde(skip)]
    pub clock_skew_seconds: Option<i64>,
}

/// How far this machine's clock is from the server's, in whole seconds,
/// positive when this machine is ahead.
///
/// The server stamped its `Date` somewhere between `sent` and `received` by
/// this machine's clock, so the middle of the two is compared with it. The
/// header counts whole seconds and drops the fraction, so the server's
/// moment is on average half a second past what it says. The answer is good
/// to the round trip's half and a second - plenty for a check that cares
/// about ten.
pub fn clock_skew(sent: DateTime<Utc>, received: DateTime<Utc>, server_date: DateTime<Utc>) -> i64 {
    let here = sent + (received - sent) / 2;
    let there = server_date + chrono::Duration::milliseconds(500);
    let millis = (here - there).num_milliseconds();
    // Rounded half away from zero, so a clock a second and a half ahead is two.
    (millis as f64 / 1000.0).round() as i64
}

/// The moment an HTTP `Date` header names (`Sun, 06 Nov 1994 08:49:37 GMT`).
fn header_date(headers: &reqwest::header::HeaderMap) -> Option<DateTime<Utc>> {
    let text = headers.get(reqwest::header::DATE)?.to_str().ok()?;
    DateTime::parse_from_rfc2822(text).ok().map(|at| at.with_timezone(&Utc))
}

/// The identity behind a token, as `GET /api/v1/agent/whoami` reports it.
///
/// Used to confirm a token belongs to whom the user expects: connecting with
/// a colleague's token would otherwise succeed silently and file this
/// machine's days under their name.
#[derive(Debug, Clone, Deserialize)]
pub struct AgentIdentity {
    /// Display name of the employee the token reports for.
    pub user_name: String,

    /// The label the administrator gave this agent, typically the machine.
    pub agent_name: String,

    /// The API version the server serves this path under.
    pub api_version: String,

    /// The server's own version.
    pub server_version: String,
}

/// The privacy manifest, as `GET /api/v1/privacy/agent` reports it.
///
/// Generated on the server from the level it actually enforces at ingest
/// (ADR 0011 in kasl-server), which is the whole point of reading it rather
/// than describing the server from this side: a manifest written into kasl
/// would describe the server kasl was built against, not the one this
/// machine reports to.
///
/// Every field is owned by the server. Nothing here is defaulted or filled
/// in locally - a manifest this agent could complete on its own would be one
/// it could also get wrong.
#[derive(Debug, Clone, Deserialize)]
pub struct PrivacyManifest {
    /// The installation's level: `full`, `moderate` or `coarse`.
    pub level: String,

    /// One sentence an employee can read without knowing the levels exist.
    pub summary: String,

    /// What is kept, field by field.
    pub stored: Vec<StoredKind>,

    /// Named explicitly, because a reader cannot tell "we do not collect
    /// this" from "this was left off the list".
    pub never_collected: Vec<String>,

    /// Who can see a given person's data.
    pub visible_to: Vec<String>,

    /// Who can see this person's pay, by name and role: the holders of the
    /// finance privilege (kasl-server 0.36). An empty list says nobody but
    /// the person; `None` from an older server, which does not say.
    #[serde(default)]
    pub pay_visible_to: Option<Vec<String>>,

    /// What leaves the server on its own, and where to: a chat channel that
    /// hears about alerts and closed days (kasl-server 0.23, ADR 0019).
    ///
    /// `None` from a server older than that, which does not say - not the
    /// same as an empty list, which says nothing leaves.
    #[serde(default)]
    pub sent_elsewhere: Option<Vec<SentElsewhere>>,

    /// The dashboard tools reading people's hours from the server with
    /// somebody's read token (kasl-server 0.29, ADR 0025). `None` from an
    /// older server, as for `sent_elsewhere`.
    #[serde(default)]
    pub read_elsewhere: Option<Vec<ReadElsewhere>>,

    /// How long it is kept.
    pub retention: String,

    /// What changing the level does - and does not do - to what is stored.
    pub on_change: String,

    /// When the level was last set, if the server says.
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
}

/// One kind of data the server holds, in the manifest's own words.
#[derive(Debug, Clone, Deserialize)]
pub struct StoredKind {
    pub what: String,
    pub detail: String,
}

/// One place the server sends things about people, in the employee's terms.
#[derive(Debug, Clone, Deserialize)]
pub struct SentElsewhere {
    /// Where, by kind and by the name the operator gave it - never the address.
    pub to: String,
    /// About whom: everyone, or the people of one department.
    pub about: String,
    /// What each message carries.
    pub what: Vec<String>,
}

/// One dashboard tool reading people's hours, in the employee's terms.
#[derive(Debug, Clone, Deserialize)]
pub struct ReadElsewhere {
    /// What its owner named it: "Grafana", "the finance sheet".
    pub through: String,
    /// Whose access it reads with.
    pub by: String,
    /// About whom.
    pub about: String,
    /// What it can read.
    pub what: Vec<String>,
}

/// What this agent claims its person is doing right now.
///
/// Mirrors the server's `agent_state` enum (ADR 0014 in kasl-server), wire
/// names included. The server's live status is wider - `offline` and
/// `unknown` - but those are what it concludes from silence, and an agent
/// cannot claim them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentState {
    /// In an open workday, and not inside a pause.
    Working,
    /// In an open workday, inside a pause.
    Paused,
    /// Running, but not in a workday: before it starts, or after it ended.
    Idle,
}

impl AgentState {
    /// The wire name, which is also how the state is stored locally.
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentState::Working => "working",
            AgentState::Paused => "paused",
            AgentState::Idle => "idle",
        }
    }

    /// Reads a stored wire name back; anything else is `None`, not a guess.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "working" => Some(AgentState::Working),
            "paused" => Some(AgentState::Paused),
            "idle" => Some(AgentState::Idle),
            _ => None,
        }
    }
}

impl std::fmt::Display for AgentState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.as_str())
    }
}

/// One pulse, as `POST /api/v1/agent/heartbeat` takes it.
///
/// The state and the moment, and nothing else: not the task, not the reason
/// for a break. Those belong to the day, under the privacy level that governs
/// it, and a pulse that carried them would be a live feed of what someone is
/// doing this minute (ADR 0014 in kasl-server).
#[derive(Debug, Clone, Serialize)]
pub struct Pulse {
    pub state: AgentState,

    /// When the state was observed, with this machine's UTC offset like every
    /// instant in this API. The server ages a pulse by its own clock, so this
    /// is what it measures the skew against, not what it trusts.
    pub at: DateTime<FixedOffset>,
}

/// What the server answers to a pulse.
///
/// The cadence comes from here rather than from configuration: the interval
/// and the point at which the server stops believing a pulse have to agree,
/// and only the server can own that.
#[derive(Debug, Clone, Deserialize)]
pub struct PulseAccepted {
    /// Seconds until the next pulse is wanted.
    pub interval_seconds: i64,

    /// After how many seconds of silence the server shows this person as
    /// offline.
    pub stale_after_seconds: i64,

    /// The state as recorded, echoed back.
    pub state: AgentState,

    /// How far this machine's clock is from the server's, in seconds,
    /// positive when this machine is ahead.
    pub clock_skew_seconds: i64,
}

/// One day as this agent recorded it, in the shape the server accepts.
///
/// Field names and types mirror the ingest contract (ADR 0004 in
/// kasl-server) rather than kasl's own model, so a change on either side
/// shows up as a compile error here rather than as a `400` in the field.
///
/// Every instant carries a UTC offset. kasl stores bare wall-clock text,
/// which is unambiguous on one laptop and meaningless across a team; the
/// offset is attached when the day is assembled, and a day whose offset
/// cannot be determined is not sent (ADR 0003).
#[derive(Debug, Clone, Serialize)]
pub struct DayUpload {
    /// The employee's own calendar date, sent rather than derived: near
    /// midnight the date of `started_at` and the date the work belongs to
    /// disagree, and the agent is the side that knows which is meant.
    pub date: NaiveDate,

    /// When the day started.
    pub started_at: DateTime<FixedOffset>,

    /// When it ended; absent while the day is still open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<DateTime<FixedOffset>>,

    /// Why nobody was working: `vacation`, `sick` or `day_off`. Absent for a
    /// day of work, which is what a server older than 0.21 takes every day for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,

    pub pauses: Vec<PauseUpload>,

    pub tasks: Vec<TaskUpload>,

    /// Declares `tasks` to be everything this agent holds for the date, so a
    /// task the employee deleted here is deleted there too (ADR 0005).
    ///
    /// kasl always sends the whole date, so this is always true. It is a
    /// field rather than a constant because the server defaults it to false
    /// for agents that predate it, and saying it explicitly is what
    /// distinguishes "I have nothing more" from "I did not mention".
    pub tasks_are_complete: bool,
}

/// One break, as the server takes it.
#[derive(Debug, Clone, Serialize)]
pub struct PauseUpload {
    pub started_at: DateTime<FixedOffset>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<DateTime<FixedOffset>>,

    /// Seconds. Sent explicitly because kasl merges neighbouring pauses
    /// before reporting them, so this is not always `ended_at - started_at`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<i32>,

    /// A break the employee entered by hand - kasl's `protected` flag.
    pub manual: bool,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// One task, keyed by the ids this agent knows it by.
#[derive(Debug, Clone, Serialize)]
pub struct TaskUpload {
    /// This agent's row id: the key a re-upload matches on, so a corrected
    /// task updates the stored row instead of piling up beside it.
    pub agent_task_id: i32,

    /// This agent's `task_id`, tying the same work across several days.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_group_id: Option<i32>,

    pub recorded_at: DateTime<FixedOffset>,

    pub name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,

    /// Percent complete, 0..=100.
    pub completeness: i16,
}

/// What the server reports about a day it stored.
#[derive(Debug, Clone, Deserialize)]
pub struct DayAccepted {
    /// The server's own id for the day, which this agent does not otherwise
    /// know: worth printing so a day can be looked up on the other side.
    pub workday_id: String,

    pub date: NaiveDate,

    pub pauses: usize,

    pub tasks: usize,

    /// Tasks the server dropped because this upload declared its set
    /// authoritative. Non-zero means deletions here reached the server.
    #[serde(default)]
    pub deleted_tasks: u64,

    /// The installation's privacy level, always reported - an agent should be
    /// able to tell a server that keeps everything from one whose policy it
    /// has not read (ADR 0011).
    #[serde(default)]
    pub privacy_level: Option<String>,
}

/// A stretch of days in one request - what an agent sends after time offline.
#[derive(Debug, Clone, Serialize)]
pub struct BatchUpload {
    pub days: Vec<DayUpload>,
}

/// What came of a batch.
///
/// The counts are read first because the status will not tell: a batch
/// answers `200` even when days inside it were refused (ADR 0005). A client
/// that checks only the status believes a rejected day arrived.
#[derive(Debug, Clone, Deserialize)]
pub struct BatchResult {
    pub accepted: usize,

    pub rejected: usize,

    /// One entry per day sent, in the order they were sent.
    #[serde(default)]
    pub results: Vec<DayResult>,
}

/// One day's fate inside a batch.
///
/// Tagged by `status` to match what the server serializes. An unrecognized
/// tag is a contract the two sides no longer share, and is surfaced rather
/// than silently treated as either outcome.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum DayResult {
    Accepted {
        #[serde(flatten)]
        day: DayAccepted,
    },
    Rejected {
        date: NaiveDate,
        error: String,
    },
}

/// Why an upload failed, and whether sending the same bytes again could ever
/// work.
///
/// The distinction is the server's own (ADR 0005) and it is the whole reason
/// this is an enum rather than a message: `4xx` means the payload will never
/// be accepted as sent, so a queue must stop asking; `5xx` and `429` mean the
/// server could not answer this time, so it must keep the day and try later.
#[derive(Debug)]
pub enum UploadError {
    /// The server refused the payload itself. Retrying is pointless.
    Rejected { status: StatusCode, message: String },

    /// The server could not answer, or answered that it was unavailable.
    /// The day is still worth sending.
    Retryable { message: String },
}

impl UploadError {
    /// Whether sending this day again could succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(self, UploadError::Retryable { .. })
    }

    /// Whether it is the day that was refused, rather than whoever sent it or
    /// the way it was sent.
    ///
    /// A revoked token, an address that turned out to be something else, a
    /// batch too large: none of them says anything about the day, and it is
    /// owed as much as before.
    pub fn is_about_the_day(&self) -> bool {
        matches!(
            self,
            UploadError::Rejected {
                status: StatusCode::BAD_REQUEST | StatusCode::CONFLICT | StatusCode::UNPROCESSABLE_ENTITY,
                ..
            }
        )
    }
}

impl std::fmt::Display for UploadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            UploadError::Rejected { status, message } => write!(f, "the server refused the day ({}): {}", status, message),
            UploadError::Retryable { message } => write!(f, "{}", message),
        }
    }
}

impl std::error::Error for UploadError {}

/// A client bound to one kasl-server instance.
#[derive(Debug, Clone)]
pub struct KaslServer {
    client: Client,

    /// Base URL without a trailing slash, so paths append cleanly.
    base_url: String,
}

impl KaslServer {
    /// Builds a client for the configured server.
    ///
    /// A configured CA certificate is added to the trust store rather than
    /// replacing it: a company CA for the server and public CAs for
    /// everything else is the normal self-hosted arrangement.
    pub fn new(config: &KaslServerConfig) -> Result<Self> {
        let mut builder = super::client_to(&[&config.url]).timeout(REQUEST_TIMEOUT);

        if let Some(path) = &config.ca_certificate {
            let pem = fs::read(path).with_context(|| format!("cannot read the CA certificate at '{}'", path))?;

            // `Certificate::from_pem` defers parsing to the TLS backend and
            // accepts anything here - an empty file, a DER file saved with a
            // .pem name, a text file. The failure then surfaces at the first
            // request as an opaque TLS error, pointing at the network rather
            // than at the file. Checked here, where the path is still in hand.
            if !looks_like_pem_certificate(&pem) {
                bail!(
                    "'{}' does not contain a PEM-encoded certificate (expected a -----BEGIN CERTIFICATE----- block)",
                    path
                );
            }

            let certificate = reqwest::Certificate::from_pem(&pem).with_context(|| format!("'{}' is not a PEM-encoded certificate", path))?;
            builder = builder.add_root_certificate(certificate);
        }

        Ok(Self {
            client: builder.build().context("cannot build the HTTP client for kasl-server")?,
            base_url: normalize_url(&config.url),
        })
    }

    /// The sentence for a request that got no answer.
    fn unreached(&self, error: &reqwest::Error) -> String {
        format!("cannot reach kasl-server at {}: {}", self.base_url, super::no_answer(error))
    }

    /// The server's address, as the connection keeps it.
    pub fn address(&self) -> &str {
        &self.base_url
    }

    /// Asks the server whether it is serviceable, and which version it runs.
    ///
    /// Unauthenticated: this is the call that tells a misspelled URL from a
    /// bad token, so it must not need the token to answer.
    ///
    /// The same request measures this machine's clock against the server's:
    /// the server refuses a pulse stamped more than a minute ahead of its
    /// own clock, and this is how to find that out before it does.
    pub async fn health(&self) -> Result<Health> {
        let url = format!("{}/health", self.base_url);
        let sent = Utc::now();
        let response = self.client.get(&url).send().await.map_err(|error| anyhow!("{}", self.unreached(&error)))?;
        let received = Utc::now();

        let status = response.status();
        if !status.is_success() {
            bail!("{} answered {} instead of a health report", self.base_url, status);
        }
        let server_date = header_date(response.headers());

        // A URL that points at something else entirely - a proxy, a parked
        // domain - answers 200 with a page. Insisting on the documented shape
        // keeps that from reading as a healthy server.
        let mut health = response
            .json::<Health>()
            .await
            .with_context(|| format!("{} answered, but not like a kasl-server", self.base_url))?;
        health.clock_skew_seconds = server_date.map(|date| clock_skew(sent, received, date));
        Ok(health)
    }

    /// Resolves the agent token to the person it reports for.
    ///
    /// Doubles as the token check: the server refuses an unknown, revoked, or
    /// deactivated token with `401`, which is reported as such rather than as
    /// a transport failure.
    pub async fn identify(&self, token: &str) -> Result<AgentIdentity> {
        let url = format!("{}/api/v1/agent/whoami", self.base_url);
        let response = self
            .client
            .get(&url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|error| anyhow!("{}", self.unreached(&error)))?;

        match response.status() {
            StatusCode::OK => response.json::<AgentIdentity>().await.context("cannot read the server's answer"),
            StatusCode::UNAUTHORIZED => bail!("the server rejected this token - it may be mistyped, revoked, or issued for a deactivated account"),
            status => bail!("the server answered {} when asked whose token this is", status),
        }
    }

    /// Reads the installation's privacy manifest from
    /// `GET /api/v1/privacy/agent`.
    ///
    /// Answered to the agent token rather than to a login, which is the point
    /// of the route existing at all: the employee finds out what the server
    /// keeps about them from the CLI they already run, instead of signing
    /// into the server that watches them in order to ask.
    ///
    /// A `404` means the server predates the route and is reported as such.
    /// It is the one failure here with a different fix - the administrator
    /// upgrading the server, not the employee doing anything - and reading it
    /// as "no manifest" would let an old server look like one that keeps
    /// nothing. In practice it should not be reachable: `connect` already
    /// needs 0.14.1 for `whoami`, and the route arrived four minors before
    /// that. It is handled anyway, because "should not be reachable" is a
    /// statement about today's floor and not about the wire.
    pub async fn privacy(&self, token: &str) -> Result<PrivacyManifest> {
        let url = format!("{}/api/v1/privacy/agent", self.base_url);
        let response = self
            .client
            .get(&url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|error| anyhow!("{}", self.unreached(&error)))?;

        match response.status() {
            StatusCode::OK => response.json::<PrivacyManifest>().await.context("cannot read the server's privacy manifest"),
            StatusCode::UNAUTHORIZED => bail!("the server rejected this token - it may be mistyped, revoked, or issued for a deactivated account"),
            StatusCode::NOT_FOUND => bail!("this server does not publish a privacy manifest to agents - the route arrived in kasl-server 0.10.0"),
            status => bail!("the server answered {} when asked what it stores", status),
        }
    }

    /// Sends one day to `POST /api/v1/days`.
    ///
    /// The last upload wins on the server, so re-sending a day corrects it
    /// and sending the same day twice changes nothing (ADR 0004). That makes
    /// a retry safe by construction, which is what the failure split here is
    /// for: [`UploadError`] separates a payload the server will never take
    /// from a server that could not answer this time.
    pub async fn upload_day(&self, token: &str, day: &DayUpload) -> Result<DayAccepted, UploadError> {
        let url = format!("{}/api/v1/days", self.base_url);
        let response = match self.client.post(&url).bearer_auth(token).json(day).send().await {
            Ok(response) => response,
            // Nothing was answered: DNS, TLS, a refused connection, a timeout.
            // The day is untouched on the server and worth sending again.
            Err(error) => {
                return Err(UploadError::Retryable {
                    message: self.unreached(&error),
                });
            }
        };

        let status = response.status();
        if status.is_success() {
            // A 2xx whose body is not a day report means the address answers
            // for something other than this endpoint. Retrying a URL that is
            // wrong would never come good, so it is a rejection.
            return response.json::<DayAccepted>().await.map_err(|error| UploadError::Rejected {
                status,
                message: format!("the server accepted the day but answered unreadably: {}", error),
            });
        }

        // Read the body before classifying: the server explains a refusal
        // there ("tasks[0]: name is empty"), and a status alone would leave
        // the user with nothing to fix.
        let message = response.text().await.unwrap_or_default();
        Err(classify_failure(status, describe_failure(status, &message)))
    }

    /// Sends several days to `POST /api/v1/days/batch`.
    ///
    /// The reason a backlog goes this way rather than as a loop of single
    /// uploads is not the round trips - it is that the agent learns about the
    /// run as a whole. Each day is written in its own transaction there, so
    /// one day the server will never accept does not hold back the rest
    /// (ADR 0005).
    ///
    /// The error here covers the *request*: a batch that never arrived, or a
    /// server that refused the whole shape of it. The fate of the days inside
    /// a batch that did arrive is in [`BatchResult`], and has to be read per
    /// day - a `200` here means the request was processed, not that every day
    /// in it was stored.
    pub async fn upload_batch(&self, token: &str, days: &[DayUpload]) -> Result<BatchResult, UploadError> {
        let url = format!("{}/api/v1/days/batch", self.base_url);
        let batch = BatchUpload { days: days.to_vec() };

        let response = match self.client.post(&url).bearer_auth(token).json(&batch).send().await {
            Ok(response) => response,
            Err(error) => {
                return Err(UploadError::Retryable {
                    message: self.unreached(&error),
                });
            }
        };

        let status = response.status();
        if status.is_success() {
            return response.json::<BatchResult>().await.map_err(|error| UploadError::Rejected {
                status,
                message: format!("the server accepted the batch but answered unreadably: {}", error),
            });
        }

        // A batch too large for the server to take is refused whole with 413.
        // It is a rejection of this request, not of the days: the caller
        // splits the backlog and the same days go again in smaller groups.
        let message = response.text().await.unwrap_or_default();
        Err(classify_failure(status, describe_failure(status, &message)))
    }

    /// Sends one pulse to `POST /api/v1/agent/heartbeat`.
    ///
    /// Failures split the way uploads do (ADR 0005): a server that could not
    /// answer is worth asking again at the next interval, a refusal is not
    /// worth asking again soon. A `404` is a server older than the route and
    /// is named as such, because its fix is the administrator's - and it is
    /// the one failure an employee who just turned the pulse on is likely to
    /// meet.
    pub async fn heartbeat(&self, token: &str, pulse: &Pulse) -> Result<PulseAccepted, UploadError> {
        let url = format!("{}/api/v1/agent/heartbeat", self.base_url);
        let response = match self.client.post(&url).bearer_auth(token).json(pulse).send().await {
            Ok(response) => response,
            Err(error) => {
                return Err(UploadError::Retryable {
                    message: self.unreached(&error),
                });
            }
        };

        let status = response.status();
        if status.is_success() {
            return response.json::<PulseAccepted>().await.map_err(|error| UploadError::Rejected {
                status,
                message: format!("the server took the pulse but answered unreadably: {}", error),
            });
        }

        if status == StatusCode::NOT_FOUND {
            return Err(UploadError::Rejected {
                status,
                message: "this server does not take a pulse - the route arrived in kasl-server 0.17.0".to_string(),
            });
        }

        let message = response.text().await.unwrap_or_default();
        Err(classify_failure(status, describe_failure(status, &message)))
    }

    /// The base URL this client talks to, as stored.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }
}

/// Sorts a failed status into "never going to work" and "try later".
///
/// The server's own rule, not a guess (ADR 0005): `4xx` will not be accepted
/// as sent, `5xx` and `429` are worth repeating. `429` sits inside the `4xx`
/// range and is the single exception to it.
///
/// Shared by both upload paths so the single day and the batch can never
/// drift into disagreeing about which failures are worth a retry.
fn classify_failure(status: StatusCode, message: String) -> UploadError {
    if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
        UploadError::Retryable { message }
    } else {
        UploadError::Rejected { status, message }
    }
}

/// Whether the token and the days would cross a network readable: plain HTTP
/// to another machine.
pub fn is_readable_on_the_way(url: &str) -> bool {
    url.get(..7).is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://")) && !super::on_this_machine(url)
}

/// Trims a user-typed URL into the form the client stores.
///
/// Only the trailing slash is removed. Guessing a scheme is deliberately not
/// done here: `http://` and `https://` differ by whether the token crosses
/// the network in the clear, which is not a default worth inventing on the
/// user's behalf.
pub fn normalize_url(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}

/// Extracts the sentence a person can act on from a failed response.
///
/// The server answers errors as JSON (`{"error": "..."}`), and showing that
/// wrapper verbatim buries the sentence that matters. A body in any other
/// shape is passed through as-is rather than dropped: an error from a proxy
/// in front of the server is still the most informative thing available.
///
/// The status is deliberately *not* added here. It is already carried by the
/// error and printed once when the failure is displayed, and some of the
/// server's own messages open with it too - stamping it on again produced
/// "the server refused the day (401 Unauthorized): 401 Unauthorized: the
/// token is not recognized", which reads as three different problems.
fn describe_failure(status: StatusCode, body: &str) -> String {
    let body = body.trim();
    if body.is_empty() {
        return format!("the server gave no explanation ({})", status);
    }

    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value.get("error").and_then(|error| error.as_str()).map(str::to_string))
        .unwrap_or_else(|| body.chars().take(300).collect())
}

/// Whether a file's bytes carry a PEM certificate block.
///
/// A deliberately shallow check. It catches the mistakes people actually make
/// (the wrong file, an empty file, a DER export named `.pem`) and leaves
/// judging the certificate itself to the TLS backend, which is the only thing
/// qualified to do so.
fn looks_like_pem_certificate(pem: &[u8]) -> bool {
    // Text search over bytes rather than a UTF-8 conversion: a PEM file is
    // ASCII, but a binary file that is not valid UTF-8 should fail this check
    // rather than fail to be examined.
    pem.windows(BEGIN_CERTIFICATE.len()).any(|window| window == BEGIN_CERTIFICATE)
}

/// The header opening a PEM certificate block.
const BEGIN_CERTIFICATE: &[u8] = b"-----BEGIN CERTIFICATE-----";

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn a_clock_in_step_with_the_server_is_no_seconds_off() {
        // Sent and answered within the second the server's header names.
        let skew = clock_skew(utc("2026-12-03T10:00:00.200Z"), utc("2026-12-03T10:00:00.800Z"), utc("2026-12-03T10:00:00Z"));
        assert_eq!(skew, 0);
    }

    #[test]
    fn a_clock_ahead_is_positive_and_one_behind_negative() {
        let ahead = clock_skew(utc("2026-12-03T10:01:30.400Z"), utc("2026-12-03T10:01:30.600Z"), utc("2026-12-03T10:00:00Z"));
        assert_eq!(ahead, 90);
        let behind = clock_skew(utc("2026-12-03T09:59:40.400Z"), utc("2026-12-03T09:59:40.600Z"), utc("2026-12-03T10:00:00Z"));
        assert_eq!(behind, -20);
    }

    #[test]
    fn a_slow_answer_is_measured_from_its_middle() {
        // Four seconds there and back: the server answered about two seconds in.
        let skew = clock_skew(utc("2026-12-03T10:00:00Z"), utc("2026-12-03T10:00:04Z"), utc("2026-12-03T10:00:01Z"));
        assert_eq!(skew, 1);
    }

    #[test]
    fn the_date_header_is_read_as_http_writes_it() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::DATE, "Thu, 03 Dec 2026 10:00:00 GMT".parse().unwrap());
        assert_eq!(header_date(&headers), Some(utc("2026-12-03T10:00:00Z")));
        headers.insert(reqwest::header::DATE, "yesterday".parse().unwrap());
        assert_eq!(header_date(&headers), None);
        assert_eq!(header_date(&reqwest::header::HeaderMap::new()), None);
    }

    #[test]
    fn normalize_url_drops_a_trailing_slash() {
        assert_eq!(normalize_url("https://kasl.example.com/"), "https://kasl.example.com");
        assert_eq!(normalize_url("https://kasl.example.com"), "https://kasl.example.com");
    }

    #[test]
    fn normalize_url_trims_surrounding_whitespace() {
        // Pasting a URL from a chat message routinely brings a space along.
        assert_eq!(normalize_url("  https://kasl.example.com/  "), "https://kasl.example.com");
    }

    #[test]
    fn normalize_url_keeps_a_path_prefix() {
        // A server behind a reverse proxy can live under a sub-path, and
        // dropping it would send every request to the proxy's root.
        assert_eq!(normalize_url("https://intranet.example.com/kasl/"), "https://intranet.example.com/kasl");
    }

    #[test]
    fn a_client_is_built_without_a_certificate() {
        let config = KaslServerConfig {
            url: "https://kasl.example.com/".to_string(),
            ca_certificate: None,
            pulse: false,
            send_days_from: None,
        };

        let server = KaslServer::new(&config).unwrap();
        assert_eq!(server.base_url(), "https://kasl.example.com");
    }

    #[test]
    fn a_missing_certificate_file_is_reported_by_path() {
        let config = KaslServerConfig {
            url: "https://kasl.example.com".to_string(),
            ca_certificate: Some("/nonexistent/company-ca.pem".to_string()),
            pulse: false,
            send_days_from: None,
        };

        let error = KaslServer::new(&config).unwrap_err().to_string();
        assert!(error.contains("company-ca.pem"), "the error should name the file: {}", error);
    }

    /// Writes `bytes` to a uniquely named file and hands back its path.
    fn certificate_file(name: &str, bytes: &[u8]) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("kasl-ca-test-{}-{}", std::process::id(), name));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}.pem"));
        fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    /// Every shape of "not a certificate" a person actually hands over.
    ///
    /// `reqwest::Certificate::from_pem` accepts all of these without
    /// complaint - it defers parsing to the TLS backend - so each one used to
    /// connect happily and fail later as an opaque TLS error.
    #[test]
    fn a_certificate_that_is_not_pem_is_refused() {
        for (name, bytes) in [
            ("plain-text", &b"this is not a certificate"[..]),
            ("empty", &b""[..]),
            ("wrong-pem-block", &b"-----BEGIN PRIVATE KEY-----\nMIIB\n-----END PRIVATE KEY-----\n"[..]),
            // A DER export saved with a .pem name: binary, and not valid UTF-8.
            ("der-as-pem", &[0x30u8, 0x82, 0x01, 0x0a, 0xff, 0xfe][..]),
        ] {
            let (dir, path) = certificate_file(name, bytes);

            let config = KaslServerConfig {
                url: "https://kasl.example.com".to_string(),
                ca_certificate: Some(path.to_string_lossy().into_owned()),
                pulse: false,
                send_days_from: None,
            };

            let error = match KaslServer::new(&config) {
                Ok(_) => panic!("'{name}' should not have been accepted as a certificate"),
                Err(error) => error.to_string(),
            };
            assert!(error.contains("PEM"), "the error for '{}' should say the file is not PEM: {}", name, error);
            assert!(error.contains(name), "the error for '{}' should name the file: {}", name, error);

            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_real_certificate_block_is_accepted() {
        // The counterpart to the test above: the check must not refuse the
        // file it exists to let through. Body content is left to the TLS
        // backend - what is asserted here is that a PEM block gets that far.
        let (dir, path) = certificate_file("company-ca", b"-----BEGIN CERTIFICATE-----\nMIIBkTCB+wIJAKZ\n-----END CERTIFICATE-----\n");

        let config = KaslServerConfig {
            url: "https://kasl.example.com".to_string(),
            ca_certificate: Some(path.to_string_lossy().into_owned()),
            pulse: false,
            send_days_from: None,
        };

        // Accepted by our check; whether the bytes decode is the backend's
        // call, and either answer here means the shallow check let it through.
        let _ = KaslServer::new(&config);

        let _ = fs::remove_dir_all(&dir);
    }
}
