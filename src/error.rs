use std::{fmt, time::Duration};

/// Request failures. Response bodies, credentials and query URLs are omitted.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The token was missing, empty or invalid for an HTTP header.
    InvalidToken,
    /// Invalid HTTP configuration.
    InvalidConfig,
    /// Automatic paging requires a GET request and a named collection.
    InvalidCollection,
    /// A path parameter was empty or invalid.
    InvalidId,
    /// Required event fields were missing or empty.
    InvalidEvent,
    /// SCIM patches require at least one operation.
    EmptyPatch,
    /// The requested page size is outside the SDK's range of 1 through 100.
    InvalidLimit,
    /// SCIM page indices start at one.
    InvalidStartIndex,
    /// SCIM request failed. The response detail may contain user information and is omitted.
    ScimApi {
        /// HTTP response status.
        status: u16,
        /// Server delay from a numeric or HTTP-date Retry-After header.
        retry_after: Option<Duration>,
    },
    /// A failed request, including a timeout. A write may have reached the server.
    Transport(reqwest::Error),
    /// PagerDuty returned a non-success HTTP status.
    Api {
        /// HTTP response status.
        status: u16,
        /// PagerDuty's numeric error code, when provided.
        code: Option<u64>,
        /// Server delay from a numeric or HTTP-date Retry-After header.
        retry_after: Option<Duration>,
    },
    /// The response did not satisfy the requested endpoint's contract.
    InvalidResponse(&'static str),
}

impl Error {
    pub(crate) fn transport(error: reqwest::Error) -> Self {
        Self::Transport(error.without_url())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCollection => f.write_str("expected a GET collection"),
            Self::InvalidConfig => f.write_str("invalid client configuration"),
            Self::InvalidToken => f.write_str("missing or invalid PagerDuty token"),
            Self::InvalidId => f.write_str("invalid PagerDuty path parameter"),
            Self::EmptyPatch => f.write_str("SCIM patch requires at least one operation"),
            Self::InvalidEvent => f.write_str("missing required event fields"),
            Self::InvalidLimit => f.write_str("page size must be between 1 and 100"),
            Self::InvalidStartIndex => f.write_str("SCIM start index must be positive"),
            Self::ScimApi { status, .. } => write!(f, "PagerDuty SCIM returned HTTP {status}"),
            Self::Transport(err) => write!(f, "PagerDuty request failed: {err}"),
            Self::Api { status, code, .. } => {
                write!(f, "PagerDuty returned HTTP {status}")?;
                if let Some(code) = code {
                    write!(f, " (code {code})")?;
                }
                Ok(())
            }
            Self::InvalidResponse(reason) => write!(f, "invalid PagerDuty response: {reason}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transport(err) => Some(err),
            _ => None,
        }
    }
}

/// Classification suitable for caller recovery decisions without response text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FailureKind {
    Authentication,
    Permission,
    NotFound,
    Conflict,
    Validation,
    RateLimit,
    Server,
    Other,
}

/// Sanitized failure information for REST, Events and SCIM responses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApiFailure {
    pub status: u16,
    pub code: Option<u64>,
    pub kind: FailureKind,
    pub retry_after: Option<Duration>,
}

impl Error {
    /// Classify a server failure without retaining request data or error bodies.
    pub fn api_failure(&self) -> Option<ApiFailure> {
        let (status, code, retry_after) = match *self {
            Self::Api {
                status,
                code,
                retry_after,
            } => (status, code, retry_after),
            Self::ScimApi {
                status,
                retry_after,
            } => (status, None, retry_after),
            _ => return None,
        };
        let kind = match status {
            400 | 422 => FailureKind::Validation,
            401 => FailureKind::Authentication,
            403 => FailureKind::Permission,
            404 => FailureKind::NotFound,
            409 | 412 => FailureKind::Conflict,
            429 => FailureKind::RateLimit,
            500..=599 => FailureKind::Server,
            _ => FailureKind::Other,
        };
        Some(ApiFailure {
            status,
            code,
            kind,
            retry_after,
        })
    }
}
