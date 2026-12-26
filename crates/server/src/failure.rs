use std::{borrow::Cow, fmt};

use axum::http::StatusCode;
use perigee_core::address::AddressError;
use perigee_net::TunnelError;
use perigee_store::StoreError;
use serde::Serialize;

/// Why something was not done.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The visitor asked for something impossible and learns why.
    Refused(Refusal),
    /// Something broke. The log says what, the visitor only learns that it did.
    Internal(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub status: StatusCode,
    pub title: Cow<'static, str>,
    pub message: Cow<'static, str>,
    pub retry_after_seconds: Option<u64>,
    /// What to correct in a form.
    pub issues: Vec<Correction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Correction {
    /// As submitted. Empty if it is about the whole form.
    pub field: String,
    pub message: String,
}

const UNTITLED: &str = "Server Error";

/// A refusal that is known by its title, which programs may rely on.
pub fn refuse(status: StatusCode, title: impl Into<Cow<'static, str>>) -> Failure {
    let title = title.into();
    Failure::Refused(Refusal {
        status,
        message: title.clone(),
        title,
        retry_after_seconds: None,
        issues: Vec::new(),
    })
}

/// A refusal that only explains itself to people.
pub fn explain(status: StatusCode, message: impl Into<Cow<'static, str>>) -> Failure {
    explain_as(status, UNTITLED, message)
}

pub fn explain_as(
    status: StatusCode,
    title: &'static str,
    message: impl Into<Cow<'static, str>>,
) -> Failure {
    Failure::Refused(Refusal {
        status,
        title: title.into(),
        message: message.into(),
        retry_after_seconds: None,
        issues: Vec::new(),
    })
}

pub fn explain_form(corrections: Vec<Correction>) -> Failure {
    let sentences = corrections.iter().map(|issue| issue.message.as_str());
    let message = sentences.collect::<Vec<_>>().join("; ");
    Failure::Refused(Refusal {
        status: StatusCode::BAD_REQUEST,
        title: "Validation Error".into(),
        message: message.into(),
        retry_after_seconds: None,
        issues: corrections,
    })
}

pub fn too_many_attempts(retry_after_seconds: u64) -> Failure {
    let title = "Too many attempts";
    Failure::Refused(Refusal {
        status: StatusCode::TOO_MANY_REQUESTS,
        title: title.into(),
        message: format!("{title}. Try again in {retry_after_seconds} seconds.").into(),
        retry_after_seconds: Some(retry_after_seconds),
        issues: Vec::new(),
    })
}

impl Failure {
    #[expect(clippy::needless_pass_by_value, reason = "fits every `map_err`")]
    pub fn internal(cause: impl ToString) -> Self {
        Self::Internal(cause.to_string())
    }
}

/// For the log and the terminal, where the cause belongs.
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => f.write_str(&refusal.message),
            Self::Internal(cause) => f.write_str(cause),
        }
    }
}

impl From<StoreError> for Failure {
    fn from(error: StoreError) -> Self {
        Self::internal(error)
    }
}

impl From<TunnelError> for Failure {
    fn from(error: TunnelError) -> Self {
        match error {
            TunnelError::NeedsAttention(advice) => explain_as(
                StatusCode::SERVICE_UNAVAILABLE,
                "VPN interface needs attention",
                advice,
            ),
            TunnelError::NameTaken(advice) => {
                explain_as(StatusCode::CONFLICT, "Interface name collision", advice)
            }
            TunnelError::RouteTaken(advice) => {
                explain_as(StatusCode::CONFLICT, "Site route update failed", advice)
            }
            TunnelError::DefaultRouteTaken(advice) => {
                explain_as(StatusCode::CONFLICT, "Default route setup failed", advice)
            }
            TunnelError::Failed(_) => Self::internal(error),
        }
    }
}

impl From<AddressError> for Failure {
    fn from(error: AddressError) -> Self {
        explain(StatusCode::UNPROCESSABLE_ENTITY, error.to_string())
    }
}
