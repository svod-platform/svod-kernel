//! API errors and their representation in HTTP responses.
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Not found")]
    NotFound,
    #[error("Authentication required")]
    Unauthorized,
    #[error("Insufficient permissions for this action")]
    Forbidden,
    #[error("{0}")]
    BadRequest(String),
    /// Invalid request with technical details: a human-readable message for the user and the
    /// original text for the client author. Extractors respond this way (see `crate::extract`):
    /// their own rejection is internal and in English.
    #[error("{0}")]
    BadRequestWithDetails(String, Vec<String>),
    #[error("{0}")]
    Conflict(String),
    #[error("Execution limit exceeded")]
    RateLimited(u32),
    #[error("External service rate limited requests")]
    UpstreamRateLimited(u32),
    /// Error communicating with an external service (for example, SMTP).
    #[error("{0}")]
    BadGateway(String),
    /// Server-side validation of required fields failed.
    #[error("required fields are missing")]
    Validation(Vec<String>),
    /// A capability is not configured in this installation—for example, search without a search
    /// engine. This is not a failure: the system works, but part of it is disabled by
    /// configuration. Previously, this returned an internal error, so users saw “Internal Server
    /// Error” where the correct response is “search is not configured”.
    #[error("{0}")]
    NotConfigured(String),
    #[error("internal error: {0}")]
    Internal(String),
}

#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub details: Option<Vec<String>>,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, body) = match self {
            AppError::RateLimited(seconds) | AppError::UpstreamRateLimited(seconds) => {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    [(axum::http::header::RETRY_AFTER, seconds.max(1).to_string())],
                    Json(ErrorBody {
                        error: self.to_string(),
                        details: None,
                    }),
                )
                    .into_response();
            }
            AppError::NotFound => (
                StatusCode::NOT_FOUND,
                ErrorBody {
                    error: "Object not found".into(),
                    details: None,
                },
            ),
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                ErrorBody {
                    error: "Authentication required".into(),
                    details: None,
                },
            ),
            AppError::Forbidden => (
                StatusCode::FORBIDDEN,
                ErrorBody {
                    error: self.to_string(),
                    details: None,
                },
            ),
            AppError::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                ErrorBody {
                    error: msg,
                    details: None,
                },
            ),
            AppError::BadRequestWithDetails(msg, details) => (
                StatusCode::BAD_REQUEST,
                ErrorBody {
                    error: msg,
                    details: Some(details),
                },
            ),
            AppError::Conflict(msg) => (
                StatusCode::CONFLICT,
                ErrorBody {
                    error: msg,
                    details: None,
                },
            ),
            AppError::NotConfigured(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                ErrorBody {
                    error: msg,
                    details: None,
                },
            ),
            AppError::BadGateway(msg) => (
                StatusCode::BAD_GATEWAY,
                ErrorBody {
                    error: msg,
                    details: None,
                },
            ),
            AppError::Validation(fields) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                ErrorBody {
                    error: "Required fields are missing".into(),
                    details: Some(fields),
                },
            ),
            AppError::Internal(msg) => {
                tracing::error!("internal error: {msg}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ErrorBody {
                        error: "Internal server error".into(),
                        details: None,
                    },
                )
            }
        };
        (status, Json(body)).into_response()
    }
}

pub type ApiResult<T> = Result<T, AppError>;
