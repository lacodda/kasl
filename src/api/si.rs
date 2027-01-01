//! SiServer client: daily/monthly report submission and the company
//! rest-date calendar.
//!
//! ```rust,no_run
//! # use kasl::api::si::{Si, SiConfig};
//! # use chrono::Local;
//! # async fn f() -> anyhow::Result<()> {
//! let config = SiConfig {
//!     login: "username".to_string(),
//!     auth_url: "https://auth.company.com".to_string(),
//!     api_url: "https://api.company.com".to_string(),
//! };
//!
//! let mut si = Si::new(&config);
//! let today = Local::now().date_naive();
//! let rest_dates = si.rest_dates(today).await?;
//! # Ok(())
//! # }
//! ```

use crate::{
    api::{Session, Unreached},
    libs::{config::ConfigModule, data_storage::DataStorage, messages::Message, secret::Secret},
    msg_error, msg_print,
};
use anyhow::Result;
use base64::prelude::*;
use chrono::{Datelike, Duration, NaiveDate};
use dialoguer::{Input, theme::ColorfulTheme};
use reqwest::{
    Client, StatusCode,
    header::{self, COOKIE, HeaderMap, HeaderValue},
    multipart,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_RETRY_COUNT: i32 = 3;
/// How long a connection is waited for. An address behind a VPN that is down
/// does not refuse: it says nothing.
const CONNECT_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);
/// How long the whole of an answer is. SiServer writes its e-mail first.
const ANSWER_PATIENCE: std::time::Duration = std::time::Duration::from_secs(120);
const COOKIE_KEY: &str = "PORTALSESSID=";
const SESSION_ID_FILE: &str = ".si_session_id";
const SECRET_FILE: &str = ".si_secret";
const AUTH_URL: &str = "auth/ldap";
const LOGIN_URL: &str = "auth/login-by-token";
const REPORT_URL: &str = "report-card/send-daily-report";
const MONTHLY_REPORT_URL: &str = "report-card/send-monthly-report";
const REST_DATES_URL: &str = "report-card/get-rest-dates";

/// Login and the double-base64-encoded password SiServer expects.
#[derive(Serialize, Clone, Debug)]
pub struct LoginCredentials {
    login: String,
    password: String,
}

/// First-stage (LDAP) response carrying the temporary token.
#[derive(Deserialize)]
pub struct AuthSession {
    payload: AuthPayload,
}

#[derive(Deserialize)]
pub struct AuthPayload {
    token: String,
}

/// Rest-date calendar response: three categories of non-working days.
#[derive(Debug, Deserialize)]
pub struct RestDatesResponse {
    /// Regular rest dates (general holidays)
    dates: Vec<String>,
    /// Vacation dates (company-specific holidays)
    v_dates: Vec<String>,
    /// Weekend dates (extended weekend periods)
    w_dates: Vec<String>,
}

impl RestDatesResponse {
    /// Merges all three categories into one deduplicated set; date strings
    /// that fail to parse are skipped rather than failing the calendar.
    pub fn unique_dates(&self) -> Result<HashSet<NaiveDate>> {
        let mut date_set = HashSet::new();

        self.process_dates(&self.dates, &mut date_set)?;
        self.process_dates(&self.v_dates, &mut date_set)?;
        self.process_dates(&self.w_dates, &mut date_set)?;

        Ok(date_set)
    }

    fn process_dates(&self, dates: &[String], date_set: &mut HashSet<NaiveDate>) -> Result<()> {
        dates
            .iter()
            .filter_map(|date_str| NaiveDate::parse_from_str(date_str, "%Y-%m-%d").ok())
            .for_each(|date| {
                date_set.insert(date);
            });
        Ok(())
    }
}

/// SiServer client. Authentication is two-stage: LDAP login yields a
/// token, the token is exchanged for a `PORTALSESSID` cookie, and the
/// cookie rides on every API call.
#[derive(Debug)]
pub struct Si {
    client: Client,
    config: SiConfig,
    /// Held in memory only while authenticating.
    credentials: Option<LoginCredentials>,
    retries: i32,
}

impl Session for Si {
    /// Runs the two-stage login and returns the session id extracted from
    /// the `Set-Cookie` header.
    async fn login(&self) -> Result<String> {
        let credentials = self.credentials.clone().expect("Credentials not set!");

        // Stage 1: LDAP authentication yields a bearer token.
        let auth_url = format!("{}/{}", self.config.auth_url, AUTH_URL);
        let auth_res = super::reached(self.client.post(auth_url).json(&credentials).send().await?)?;
        let auth_body = auth_res.text().await?;
        let auth_session: AuthSession = serde_json::from_str(&auth_body)?;

        // Stage 2: the token buys a session cookie.
        let login_url = format!("{}/{}", self.config.api_url, LOGIN_URL);
        let login_res = self
            .client
            .post(login_url)
            .header(header::AUTHORIZATION, format!("Bearer {}", auth_session.payload.token))
            .send()
            .await?;
        let login_res = super::reached(login_res)?;

        if let Some(cookie) = login_res.headers().get("Set-Cookie")
            && let Ok(cookie_val) = cookie.to_str()
            && let Some(portalsessid) = cookie_val.split(";").find(|c| c.starts_with(COOKIE_KEY))
        {
            let session_id = portalsessid.trim_start_matches(COOKIE_KEY);
            return Ok(session_id.to_string());
        }

        anyhow::bail!("Login failed")
    }

    /// Stores the credentials, double-base64-encoding the password as
    /// SiServer requires.
    fn set_credentials(&mut self, password: &str) -> Result<()> {
        let encoded_password = BASE64_STANDARD.encode(BASE64_STANDARD.encode(password));

        self.credentials = Some(LoginCredentials {
            login: self.config.login.to_string(),
            password: encoded_password,
        });
        Ok(())
    }

    fn session_id_file(&self) -> &str {
        SESSION_ID_FILE
    }

    fn secret(&self) -> Secret {
        Secret::new(SECRET_FILE, "Enter your SiServer password")
    }

    fn retry(&self) -> i32 {
        self.retries
    }

    fn inc_retry(&mut self) {
        self.retries += 1;
    }

    fn reset_retry(&mut self) {
        self.retries = 0;
    }
}

impl Si {
    /// Builds a client from the config; no network activity yet.
    ///
    /// ```rust,no_run
    /// use kasl::api::si::{Si, SiConfig};
    ///
    /// let config = SiConfig {
    ///     login: "username".to_string(),
    ///     auth_url: "https://auth.company.com".to_string(),
    ///     api_url: "https://api.company.com".to_string(),
    /// };
    /// let si = Si::new(&config);
    /// ```
    pub fn new(config: &SiConfig) -> Self {
        Self {
            client: super::client_to(&[&config.auth_url, &config.api_url])
                .connect_timeout(CONNECT_PATIENCE)
                .timeout(ANSWER_PATIENCE)
                .build()
                .unwrap_or_else(|_| Client::new()),
            config: config.clone(),
            credentials: None,
            retries: 0,
        }
    }

    /// The address the daily report is posted to.
    ///
    /// Read by `kasl report --send --show`, so the preview names where the
    /// payload is going rather than only what is in it. Where it goes is half
    /// of "what leaves this machine".
    pub fn daily_report_url(&self) -> String {
        format!("{}/{}", self.config.api_url, REPORT_URL)
    }

    /// Submits the daily report (tasks as JSON) for the date. On a 401 the
    /// cached session is dropped and the call retried up to the limit.
    ///
    /// ```rust,no_run
    /// # use kasl::api::si::{Posted, Si, SiConfig};
    /// # use chrono::Local;
    /// # use anyhow::Result;
    /// # async fn example() -> Result<()> {
    /// # let config = SiConfig {
    /// #     login: "username".to_string(),
    /// #     auth_url: "https://auth.company.com".to_string(),
    /// #     api_url: "https://api.company.com".to_string(),
    /// # };
    /// let mut si = Si::new(&config);
    /// let report_data = r#"{"hours": 8, "tasks": 5}"#.to_string();
    /// let today = Local::now().date_naive();
    ///
    /// let posted = si.send(&report_data, &today).await?;
    /// if posted == Posted::Taken {
    ///     println!("Report submitted successfully");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn send(&mut self, data: &str, date: &NaiveDate) -> Result<Posted> {
        self.post(REPORT_URL, daily_fields(data, date)).await
    }

    /// [`Si::send`] for a caller with nobody to ask: once, in the session that
    /// [`Si::check_sign_in`] has just found good.
    pub async fn send_unattended(&self, data: &str, date: &NaiveDate) -> Result<Posted> {
        self.post_once(REPORT_URL, &daily_fields(data, date)).await
    }

    /// Posts a form, signing in first, and again when the session has expired.
    async fn post(&mut self, path: &str, fields: Fields) -> Result<Posted> {
        let mut retries = 0;
        loop {
            if let Err(error) = self.get_session_id().await {
                return match error.downcast::<Unreached>() {
                    Ok(unreached) => Ok(Posted::Unreached(unreached.0)),
                    Err(error) => Err(error),
                };
            }
            match self.post_once(path, &fields).await? {
                Posted::Refused(StatusCode::UNAUTHORIZED) if retries < MAX_RETRY_COUNT => {
                    // Session expired - clear cache and retry
                    self.delete_session_id()?;
                    tokio::time::sleep(Duration::seconds(1).to_std()?).await;
                    retries += 1;
                }
                posted => return Ok(posted),
            }
        }
    }

    /// Posts a form once, in the session this machine keeps.
    async fn post_once(&self, path: &str, fields: &Fields) -> Result<Posted> {
        let file = DataStorage::new().get_path(SESSION_ID_FILE)?;
        let session_id = Self::read_session_id(&file.to_string_lossy())?;
        let cookie = HeaderValue::from_str(&format!("{COOKIE_KEY}{session_id}"))?;
        let form = fields
            .iter()
            .fold(multipart::Form::new(), |form, (name, value)| form.text(*name, value.clone()));
        let url = format!("{}/{path}", self.config.api_url);
        Ok(match self.client.post(url).header(COOKIE, cookie).multipart(form).send().await {
            Ok(answer) => Posted::of(answer.status()),
            Err(error) => Posted::Unreached(super::no_answer(&error)),
        })
    }

    /// Submits the monthly report for the month containing `date`, with
    /// the same 401-retry behavior as [`Si::send`].
    ///
    /// ```rust,no_run
    /// # use kasl::api::si::{Posted, Si, SiConfig};
    /// # use chrono::Local;
    /// # use anyhow::Result;
    /// # async fn example() -> Result<()> {
    /// # let config = SiConfig {
    /// #     login: "username".to_string(),
    /// #     auth_url: "https://auth.company.com".to_string(),
    /// #     api_url: "https://api.company.com".to_string(),
    /// # };
    /// let mut si = Si::new(&config);
    ///
    /// let posted = si.send_monthly(&Local::now().date_naive()).await?;
    /// if posted == Posted::Taken {
    ///     println!("Monthly report submitted");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn send_monthly(&mut self, date: &NaiveDate) -> Result<Posted> {
        self.post(MONTHLY_REPORT_URL, monthly_fields(date)).await
    }

    /// [`Si::send_monthly`] for a caller with nobody to ask.
    pub async fn send_monthly_unattended(&self, date: &NaiveDate) -> Result<Posted> {
        self.post_once(MONTHLY_REPORT_URL, &monthly_fields(date)).await
    }

    /// Fetches the company rest-date calendar for the year of `date`.
    ///
    /// Every failure path - session, network, parsing - logs and returns
    /// an empty set: the calendar makes reports nicer, and its absence
    /// must not break them.
    ///
    /// ```rust,no_run
    /// # use kasl::api::si::{Si, SiConfig};
    /// # use chrono::Local;
    /// # use anyhow::Result;
    /// # async fn example() -> Result<()> {
    /// # let config = SiConfig {
    /// #     login: "username".to_string(),
    /// #     auth_url: "https://auth.company.com".to_string(),
    /// #     api_url: "https://api.company.com".to_string(),
    /// # };
    /// let mut si = Si::new(&config);
    /// let this_year = Local::now().date_naive();
    ///
    /// let rest_dates = si.rest_dates(this_year).await?;
    /// println!("Found {} rest dates this year", rest_dates.len());
    ///
    /// let today = Local::now().date_naive();
    /// if rest_dates.contains(&today) {
    ///     println!("Today is a company rest day");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn rest_dates(&mut self, year: NaiveDate) -> Result<HashSet<NaiveDate>> {
        let mut local_retries = 0;
        loop {
            let session_id = match self.get_session_id().await {
                Ok(id) => id,
                Err(e) => {
                    msg_error!(Message::SiServerSessionFailed(e.to_string()));
                    return Ok(HashSet::new());
                }
            };

            let url = format!("{}/{}", self.config.api_url, REST_DATES_URL);
            let form = multipart::Form::new().text("year", year.format("%Y").to_string());
            let mut headers = HeaderMap::new();
            headers.insert(COOKIE, HeaderValue::from_str(&format!("{}{}", COOKIE_KEY, session_id))?);

            let res = match self.client.post(url).headers(headers).multipart(form).send().await {
                Ok(resp) => resp,
                Err(e) => {
                    msg_error!(Message::SiServerRestDatesFailed(e.to_string()));
                    return Ok(HashSet::new());
                }
            };

            match res.status() {
                StatusCode::UNAUTHORIZED if local_retries < MAX_RETRY_COUNT => {
                    self.delete_session_id()?;
                    local_retries += 1;
                    continue;
                }
                _ => {
                    return match res.json::<RestDatesResponse>().await {
                        Ok(response) => Ok(response.unique_dates()?),
                        Err(e) => {
                            msg_error!(Message::SiServerRestDatesParsingFailed(e.to_string()));
                            Ok(HashSet::new())
                        }
                    };
                }
            }
        }
    }

    /// Whether the session or password stored on this machine still signs in.
    ///
    /// Never prompts: the cached session is tried first, then the stored
    /// password. Asked of the rest-date calendar, which only reads.
    pub async fn check_sign_in(&mut self) -> super::SignIn {
        use super::SignIn;
        let Ok(path) = DataStorage::new().get_path(SESSION_ID_FILE) else {
            return SignIn::NothingStored;
        };
        let path = path.to_string_lossy().to_string();

        if let Ok(session_id) = Self::read_session_id(&path) {
            match self.probe(&session_id).await {
                Ok(true) => return SignIn::Accepted(None),
                Ok(false) => {
                    let _ = self.delete_session_id();
                }
                Err(error) => return SignIn::Unreachable(error),
            }
        }

        let Some(password) = self.secret().try_get_cached() else {
            return SignIn::NothingStored;
        };
        if self.set_credentials(&password).is_err() {
            return SignIn::NothingStored;
        }
        match self.login().await {
            Ok(session_id) => {
                let _ = Self::write_session_id(&path, &session_id);
                match self.probe(&session_id).await {
                    Ok(true) => SignIn::Accepted(None),
                    Ok(false) => SignIn::Refused,
                    Err(error) => SignIn::Unreachable(error),
                }
            }
            Err(error) => SignIn::from_login_error(&error),
        }
    }

    /// Whether SiServer honours a session: asks this year's rest dates with it.
    async fn probe(&self, session_id: &str) -> std::result::Result<bool, String> {
        let url = format!("{}/{}", self.config.api_url, REST_DATES_URL);
        let year = chrono::Local::now().format("%Y").to_string();
        let form = multipart::Form::new().text("year", year);
        let cookie = HeaderValue::from_str(&format!("{}{}", COOKIE_KEY, session_id)).map_err(|error| format!("invalid session cookie: {error}"))?;
        let res = self
            .client
            .post(url)
            .header(COOKIE, cookie)
            .multipart(form)
            .send()
            .await
            .map_err(|error| super::no_answer(&error))?;
        match res.status() {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Ok(false),
            // A hotel's sign-in page answers 200 to everything. It is not
            // where the password or a report goes.
            status if status.is_success() => match res.json::<serde_json::Value>().await {
                Ok(_) => Ok(true),
                Err(_) => Err("something other than SiServer answers at its address".to_string()),
            },
            status => Err(format!("it answered {status}")),
        }
    }
}

/// What became of a report posted to SiServer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Posted {
    Taken,
    /// SiServer answered, and did not take it.
    Refused(StatusCode),
    /// It was not reached: no answer, or that of a gateway in front of it. The
    /// report may be tried again as it is.
    Unreached(String),
}

impl Posted {
    fn of(status: StatusCode) -> Posted {
        match status {
            _ if status.is_success() => Posted::Taken,
            _ if super::is_gateway(status) => Posted::Unreached(format!("it answered {status}")),
            _ => Posted::Refused(status),
        }
    }
}

type Fields = Vec<(&'static str, String)>;

fn daily_fields(data: &str, date: &NaiveDate) -> Fields {
    daily_report_fields(&date.format("%Y-%m-%d").to_string(), data)
}

fn monthly_fields(date: &NaiveDate) -> Fields {
    vec![("month", date.month().to_string()), ("year", date.year().to_string())]
}

/// Every field of the daily report form, in the order it is sent.
///
/// One list rather than a literal inside [`Si::send`], because
/// `kasl report --send --show` prints this and a payload preview assembled
/// separately would eventually describe a request that is no longer the one
/// made. The preview and the request read the same function, so they cannot
/// disagree - only the transport differs.
///
/// The constants are the corporate form's, not kasl's: `day_type` 1 is a
/// working day, `duty` 0 is not on call, `only_save` 0 means submit rather
/// than keep as a draft. They are sent as text because the endpoint takes a
/// multipart form.
pub fn daily_report_fields(date: &str, tasks: &str) -> Vec<(&'static str, String)> {
    vec![
        ("date", date.to_string()),
        ("tasks", tasks.to_string()),
        ("comment", String::new()),
        ("day_type", "1".to_string()),
        ("duty", "0".to_string()),
        ("only_save", "0".to_string()),
    ]
}

/// SiServer connection settings; auth and API live on separate hosts.
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug)]
pub struct SiConfig {
    /// Corporate username for LDAP authentication.
    pub login: String,

    /// LDAP authentication endpoint.
    pub auth_url: String,

    /// Base URL for reports and calendar data.
    pub api_url: String,
}

impl SiConfig {
    /// Module metadata for the setup wizard.
    pub fn module() -> ConfigModule {
        ConfigModule {
            key: "si".to_string(),
            name: "SiServer".to_string(),
        }
    }

    /// Interactive setup; existing values become the prompt defaults.
    ///
    /// ```rust,no_run
    /// # use kasl::api::SiConfig;
    /// # use anyhow::Result;
    /// # fn example() -> Result<()> {
    /// let existing_config = Some(SiConfig {
    ///     login: "olduser".to_string(),
    ///     auth_url: "https://old-auth.com".to_string(),
    ///     api_url: "https://old-api.com".to_string(),
    /// });
    ///
    /// let new_config = SiConfig::init(&existing_config)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn init(config: &Option<SiConfig>) -> Result<Self> {
        let config = config.clone().unwrap_or(Self {
            login: "".to_string(),
            auth_url: "".to_string(),
            api_url: "".to_string(),
        });

        msg_print!(Message::ConfigModuleSiServer);

        Ok(Self {
            login: Input::with_theme(&ColorfulTheme::default())
                .with_prompt("Enter your SiServer login")
                .default(config.login)
                .interact_text()?,
            auth_url: Input::with_theme(&ColorfulTheme::default())
                .with_prompt("Enter your SiServer login URL")
                .default(config.auth_url)
                .interact_text()?,
            api_url: Input::with_theme(&ColorfulTheme::default())
                .with_prompt("Enter the SiServer API URL")
                .default(config.api_url)
                .interact_text()?,
        })
    }
}
