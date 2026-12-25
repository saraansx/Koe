use axum::{
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

pub type AppResult<T> = Result<T, AppError>;

/// Cloneable because a cached lookup hands the same failure to every waiter.
#[derive(Debug, Clone, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0} was not found")]
    NotFound(&'static str),
    #[error("Too many requests")]
    RateLimited { retry_after_secs: u64 },
    #[error("This track is unavailable: {0}")]
    TrackUnavailable(String),
    /// The source wants a login, a human check or DRM. Reported, never bypassed.
    #[error("The music source refused access: {0}")]
    SourceRefused(String),
    #[error("The music source is limiting requests, try again later")]
    SourceBusy,
    #[error("The music source took too long to respond")]
    SourceTimeout,
    #[error("The music source could not be reached")]
    SourceUnreachable,
    #[error("The music source answered with status {0}")]
    SourceStatus(u16),
    #[error("The music source answered in an unexpected format ({0})")]
    SourceChanged(&'static str),
    #[error("The local library could not be read or written")]
    Database(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "bad_request",
            Self::NotFound(_) => "not_found",
            Self::RateLimited { .. } => "rate_limited",
            Self::TrackUnavailable(_) => "track_unavailable",
            Self::SourceRefused(_) => "source_refused",
            Self::SourceBusy => "source_busy",
            Self::SourceTimeout => "source_timeout",
            Self::SourceUnreachable => "source_unreachable",
            Self::SourceStatus(_) => "source_error",
            Self::SourceChanged(_) => "source_changed",
            Self::Database(_) => "database_error",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) | Self::TrackUnavailable(_) => StatusCode::NOT_FOUND,
            Self::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::SourceBusy => StatusCode::SERVICE_UNAVAILABLE,
            Self::SourceTimeout => StatusCode::GATEWAY_TIMEOUT,
            Self::SourceRefused(_)
            | Self::SourceUnreachable
            | Self::SourceStatus(_)
            | Self::SourceChanged(_) => StatusCode::BAD_GATEWAY,
            Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl From<reqwest::Error> for AppError {
    fn from(error: reqwest::Error) -> Self {
        let error = error.without_url();
        tracing::warn!(?error, "upstream request failed");
        if error.is_timeout() {
            Self::SourceTimeout
        } else if error.is_decode() {
            Self::SourceChanged("invalid JSON")
        } else {
            Self::SourceUnreachable
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error.to_string())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        if status.is_server_error() {
            tracing::warn!(code = self.code(), error = ?self, "request failed");
        }
        let body = Json(json!({ "error": { "code": self.code(), "message": self.to_string() } }));
        let mut response = (status, body).into_response();
        if let Self::RateLimited { retry_after_secs } = self {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
        }
        response
    }
}
