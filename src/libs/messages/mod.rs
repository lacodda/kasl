//! All user-facing text, one enum away from the code that prints it.
//!
//! Keeping every string behind [`Message`] means the wording lives in one
//! place, the compiler checks the parameters, and a future locale layer has a
//! single seam to hook into.
//!
//! ```rust
//! use kasl::libs::messages::Message;
//! use kasl::{msg_info, msg_error, msg_success};
//!
//! msg_success!(Message::TaskUpdated);
//! msg_error!(Message::TaskUpdateFailed);
//! msg_info!(Message::MonitorStarted {
//!     pause_threshold: 60,
//!     poll_interval: 500,
//!     activity_threshold: 30,
//! });
//! ```

pub mod display;
pub mod macros;
pub mod types;
#[cfg(test)]
mod words_held;

pub use types::Message;
