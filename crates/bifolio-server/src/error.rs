//! Unified HTTP error taxonomy for `bifolio-server`.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use bifolio_core::BifolioError;
use serde::Serialize;
use thiserror::Error;

/// Structured JSON error envelope returned for all API error responses.
#[derive(Debug, Serialize)]
pub struct ErrorEnvelope {
    pub error: ErrorBody,
}

/// Inner error payload.
#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub code: &'static str,
    pub message: String,
}

/// Typed server error converting deterministically to HTTP status codes and JSON envelopes.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("unauthorized: {0}")]
    Unauthorized(String),

    #[error("forbidden: {0}")]
    Forbidden(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("unprocessable entity: {0}")]
    Unprocessable(String),

    #[error("tier or quota limit exceeded: {0}")]
    QuotaExceeded(String),

    #[error("too many requests: retry after {retry_after_secs}s")]
    TooManyRequests { retry_after_secs: u64 },

    #[error("internal server error")]
    Internal(String),
}

/// Convenience `Result` alias for server handlers and services.
pub type ApiResult<T> = std::result::Result<T, ApiError>;

impl ApiError {
    /// HTTP status code and stable machine-readable error code.
    pub fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Self::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            Self::Unauthorized(_) => (StatusCode::UNAUTHORIZED, "unauthorized"),
            Self::Forbidden(_) => (StatusCode::FORBIDDEN, "forbidden"),
            Self::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            Self::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            Self::Unprocessable(_) => (StatusCode::UNPROCESSABLE_ENTITY, "unprocessable_entity"),
            Self::QuotaExceeded(_) => (StatusCode::PAYMENT_REQUIRED, "quota_exceeded"),
            Self::TooManyRequests { .. } => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
            Self::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        let message = match &self {
            // Never leak raw internal SQLite/system errors to untrusted HTTP clients.
            Self::Internal(detail) => {
                tracing::error!(error = %detail, "internal server error");
                "An internal error occurred".to_string()
            }
            Self::BadRequest(msg)
            | Self::Unauthorized(msg)
            | Self::Forbidden(msg)
            | Self::NotFound(msg)
            | Self::Conflict(msg)
            | Self::Unprocessable(msg)
            | Self::QuotaExceeded(msg) => msg.clone(),
            Self::TooManyRequests { retry_after_secs } => {
                format!("Rate limit exceeded. Retry after {retry_after_secs} seconds.")
            }
        };

        let body = Json(ErrorEnvelope {
            error: ErrorBody { code, message },
        });
        let mut resp = (status, body).into_response();
        if let Self::TooManyRequests { retry_after_secs } = self
            && let Ok(val) = retry_after_secs.to_string().parse()
        {
            resp.headers_mut().insert("Retry-After", val);
        }
        resp
    }
}

impl From<BifolioError> for ApiError {
    fn from(err: BifolioError) -> Self {
        match err {
            BifolioError::FormatParse { .. }
            | BifolioError::UnsupportedFormat(_)
            | BifolioError::InvalidLocale { .. }
            | BifolioError::InvalidArgument(_)
            | BifolioError::Icu { .. }
            | BifolioError::Srx(_) => Self::Unprocessable(err.to_string()),
            BifolioError::TierRequired { message, .. } => Self::QuotaExceeded(message),
            BifolioError::Licence(msg) => Self::BadRequest(msg),
            other => Self::Internal(other.to_string()),
        }
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(err: rusqlite::Error) -> Self {
        match err {
            rusqlite::Error::QueryReturnedNoRows => {
                Self::NotFound("Requested resource was not found".to_string())
            }
            rusqlite::Error::SqliteFailure(ref sqlite_err, _)
                if sqlite_err.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Self::Conflict("Resource already exists or violates uniqueness constraint".into())
            }
            other => Self::Internal(format!("database error: {other}")),
        }
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(err: serde_json::Error) -> Self {
        Self::BadRequest(format!("invalid JSON payload: {err}"))
    }
}
