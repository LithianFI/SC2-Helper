//! A small synchronous client for OBS Studio's built-in websocket server (obs-websocket v5,
//! OBS 28 and later): list and switch scenes, start and stop recording. Nothing else.

mod auth;
mod client;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod protocol;

pub use auth::authentication_string;
pub use client::{ObsClient, ObsEndpoint};

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObsError {
    /// Nothing answered: OBS isn't running, or its websocket server is off or on another port.
    Unreachable(String),
    /// OBS asks for a password and none was given.
    PasswordNeeded,
    /// OBS refused the password.
    WrongPassword,
    /// The connection dropped or answered with something unexpected.
    ConnectionLost(String),
    /// OBS answered a request with an error, e.g. no scene by that name.
    Refused {
        request: String,
        code: u16,
        comment: Option<String>,
    },
}

impl ObsError {
    /// After this the connection can't be used again.
    pub fn is_fatal(&self) -> bool {
        !matches!(self, Self::Refused { .. })
    }

    /// OBS refused the request with this status code.
    pub fn is_refusal(&self, status: u16) -> bool {
        matches!(self, Self::Refused { code, .. } if *code == status)
    }
}

impl fmt::Display for ObsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(reason) => write!(
                f,
                "OBS isn't answering ({reason}). Is OBS running with its WebSocket server on \
                 (Tools → WebSocket Server Settings)?"
            ),
            Self::PasswordNeeded => write!(f, "OBS asks for a password"),
            Self::WrongPassword => write!(f, "OBS refused the password"),
            Self::ConnectionLost(reason) => write!(f, "lost the connection to OBS: {reason}"),
            Self::Refused {
                request,
                code,
                comment,
            } => match comment {
                Some(comment) => write!(f, "OBS refused {request}: {comment}"),
                None => write!(f, "OBS refused {request} (code {code})"),
            },
        }
    }
}

impl std::error::Error for ObsError {}

pub type ObsResult<T> = Result<T, ObsError>;

pub use protocol::{STATUS_OUTPUT_NOT_RUNNING, STATUS_OUTPUT_RUNNING};

#[cfg(test)]
mod tests;
