//! External API clients (Jira, SiServer, kasl-server) and the shared
//! session-management pattern most of them implement.
//!
//! [`kasl_server`] is the exception: it authenticates with a token an
//! administrator issues, so it has no session to manage and does not
//! implement [`Session`].
//!
//! ```text
//! use kasl::api::{JiraConfig, SiConfig};
//!
//! let jira_module = JiraConfig::module();
//! let jira_config = JiraConfig::init(&existing_config)?;
//! ```

use crate::libs::messages::Message;
use crate::libs::{data_storage::DataStorage, secret::Secret};
use crate::msg_error_anyhow;
use anyhow::Result;
use derive_more::Display;
use std::fs;
use std::io::Write;

pub mod jira;
pub mod kasl_server;
pub mod si;

pub use jira::JiraConfig;
pub use si::SiConfig;

/// Whether `address` leads to this machine.
///
/// `localhost` and the names under it are this machine by definition
/// (RFC 6761, 6.3).
pub fn on_this_machine(address: &str) -> bool {
    let Some(host) = reqwest::Url::parse(address).ok().and_then(|url| url.host_str().map(str::to_ascii_lowercase)) else {
        return false;
    };
    // An IPv6 host comes in brackets.
    let ip = host.trim_start_matches('[').trim_end_matches(']').parse::<std::net::IpAddr>();
    let named = host.strip_suffix("localhost").is_some_and(|under| under.is_empty() || under.ends_with('.'));
    named || ip.is_ok_and(|ip| ip.is_loopback())
}

/// The start of a client for a service at `addresses`.
///
/// What is said to this machine stays on it: no proxy the environment names is
/// asked to pass it on. Plain HTTP is usual there, and a proxy would be handed
/// the password or the token in the clear.
pub(crate) fn client_to(addresses: &[&str]) -> reqwest::ClientBuilder {
    let client = reqwest::Client::builder();
    match addresses.iter().any(|address| on_this_machine(address)) {
        true => client.no_proxy(),
        false => client,
    }
}

/// Why a request got no answer, in a few words: `connection refused`, `the
/// name does not resolve`, `invalid peer certificate: UnknownIssuer`.
///
/// reqwest says that there was an error sending a request and names the whole
/// address; the reason is further down. What the system says of it is in the
/// language of the system, so the kind of the error speaks for it.
pub fn no_answer(error: &reqwest::Error) -> String {
    let mut reason = None;
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        if cause.to_string().contains("dns error") {
            return "the name does not resolve".to_string();
        }
        match cause.downcast_ref::<std::io::Error>() {
            Some(io) if io.raw_os_error().is_some() => return io.kind().to_string(),
            _ => reason = Some(cause.to_string()),
        }
        source = cause.source();
    }
    if error.is_timeout() {
        return "no answer in time".to_string();
    }
    reason.unwrap_or_else(|| error.to_string())
}

/// Authentication attempts before giving up on a password.
const MAX_RETRY_COUNT: i32 = 3;

/// Whether what this machine has stored for a service still signs in -
/// asked without a prompt, so `kasl doctor` can ask it of every service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignIn {
    /// Signed in; the account's name, when the service says it.
    Accepted(Option<String>),
    /// No session and no stored password: nothing to sign in with.
    NothingStored,
    /// The service refused the stored password.
    Refused,
    /// The service could not be reached, or answered with something else.
    Unreachable(String),
}

impl SignIn {
    /// How a failed sign-in reads: a refusal from the service, or a request
    /// that never got an answer to judge.
    pub fn from_login_error(error: &anyhow::Error) -> SignIn {
        if let Some(unreached) = error.downcast_ref::<Unreached>() {
            return SignIn::Unreachable(unreached.0.clone());
        }
        match error.downcast_ref::<reqwest::Error>() {
            Some(error) if error.is_connect() || error.is_timeout() || error.is_request() => SignIn::Unreachable(no_answer(error)),
            _ => SignIn::Refused,
        }
    }
}

/// A service that could not be asked at all, and why.
///
/// Apart from a wrong password, which looks the same to whoever only sees that
/// signing in failed: with the VPN off the password was asked for three times
/// and then called wrong.
#[derive(Debug, Display)]
#[display("the service did not answer: {_0}")]
pub struct Unreached(pub String);

impl std::error::Error for Unreached {}

/// Whether a status is a gateway's word about a service it could not reach.
///
/// Not every 5xx: there are sign-in services that answer 500 to a wrong
/// password, and one taken for an outage would be tried until the account locks.
pub(crate) fn is_gateway(status: reqwest::StatusCode) -> bool {
    use reqwest::StatusCode;
    matches!(status, StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT)
}

/// The answer, unless a gateway gave it.
pub(crate) fn reached(answer: reqwest::Response) -> Result<reqwest::Response> {
    match answer.status() {
        status if is_gateway(status) => Err(Unreached(format!("it answered {status}")).into()),
        _ => Ok(answer),
    }
}

/// Session lifecycle shared by every API client: cache the session id on
/// disk, prompt for the password only when needed, retry a bounded number
/// of times.
///
/// Implementors supply the provider-specific pieces (`login`,
/// `set_credentials`, file names); the provided methods do the rest.
#[allow(async_fn_in_trait)]
pub trait Session {
    /// Authenticates with the stored credentials, returning a session id.
    async fn login(&self) -> Result<String>;

    /// Stores the password (encoded as the provider requires) for `login`.
    fn set_credentials(&mut self, password: &str) -> Result<()>;

    /// Per-provider session cache filename.
    fn session_id_file(&self) -> &str;

    /// Per-provider secret manager (prompt text, cache file).
    fn secret(&self) -> Secret;

    /// Current failed-attempt count.
    fn retry(&self) -> i32;

    /// Bumps the failed-attempt count.
    fn inc_retry(&mut self);

    /// Clears the failed-attempt count after a successful login.
    fn reset_retry(&mut self);

    /// Returns a session id: cached if available, otherwise via login with
    /// up to [`MAX_RETRY_COUNT`] password attempts (a retry always
    /// re-prompts rather than reusing a password that just failed).
    async fn get_session_id(&mut self) -> Result<String> {
        let session_id_file_path = DataStorage::new().get_path(self.session_id_file())?;
        let session_id_file_path_str = session_id_file_path.to_str().unwrap();

        if let Ok(session_id) = Self::read_session_id(session_id_file_path_str) {
            Ok(session_id)
        } else {
            loop {
                let password: String = match self.retry() > 0 {
                    true => self.secret().prompt()?,         // Force new prompt on retry
                    false => self.secret().get_or_prompt()?, // Use cache if available
                };

                self.set_credentials(&password)?;

                let session_id = self.login().await;
                match session_id {
                    Ok(session_id) => {
                        let _ = Self::write_session_id(session_id_file_path_str, &session_id);
                        self.reset_retry();
                        return Ok(session_id);
                    }
                    Err(error) => {
                        // Nothing was said about the password, so it is not asked for.
                        if let SignIn::Unreachable(why) = SignIn::from_login_error(&error) {
                            break Err(Unreached(why).into());
                        }
                        if self.retry() < MAX_RETRY_COUNT {
                            self.inc_retry();
                            continue;
                        }
                        break Err(msg_error_anyhow!(Message::WrongPassword(MAX_RETRY_COUNT)));
                    }
                }
            }
        }
    }

    /// Reads the cached session id.
    fn read_session_id(file_name: &str) -> Result<String> {
        Ok(fs::read_to_string(file_name)?)
    }

    /// Writes the session id to the cache file.
    fn write_session_id(file_name: &str, session_id: &str) -> Result<()> {
        let mut file = fs::OpenOptions::new().write(true).create(true).truncate(true).open(file_name)?;
        file.write_all(session_id.as_bytes())?;
        Ok(())
    }

    /// Drops the cached session, forcing a fresh login next time.
    fn delete_session_id(&self) -> Result<()> {
        let session_id_file_path = DataStorage::new().get_path(self.session_id_file())?;
        fs::remove_file(session_id_file_path)?;
        Ok(())
    }
}
