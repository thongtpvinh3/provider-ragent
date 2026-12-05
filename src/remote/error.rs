use std::{error::Error, fmt};
use reqwest::StatusCode;
use super::model::ErrorResponse;

pub struct HttpError {
    pub status: StatusCode,
    pub response: Option<ErrorResponse>,
    pub retry_after: Option<u64>,
}

impl fmt::Debug for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpError").field("status", &self.status).field("retry_after", &self.retry_after).finish_non_exhaustive()
    }
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Control Plane returned HTTP {}", self.status)
    }
}

impl Error for HttpError {}

#[derive(Debug)]
pub struct TransportError;

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Cannot send request to Control Plane")
    }
}

impl Error for TransportError {}

pub fn is_retryable(error: &anyhow::Error) -> bool {
    if error.is::<TransportError>() {
        return true;
    }

    error.downcast_ref::<HttpError>().is_some_and(|error| {
        error.status.is_server_error() || matches!(error.status, StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS)
    })
}

pub fn is_authentication_error(error: &anyhow::Error) -> bool {
    error.downcast_ref::<HttpError>().is_some_and(|error| {
        matches!(error.status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
    })
}

pub(super) fn registration_rejected(error: &anyhow::Error) -> bool {
    error.downcast_ref::<HttpError>().is_some_and(|error| {
        matches!(error.status, StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::UNPROCESSABLE_ENTITY)
    })
}

pub fn retry_after(error: &anyhow::Error) -> Option<u64> {
    error.downcast_ref::<HttpError>().and_then(|error| error.retry_after)
}