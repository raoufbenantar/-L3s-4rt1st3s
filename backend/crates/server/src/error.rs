use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use matchpay_collect::CollectError;
use serde_json::{json, Value};

/// Errors shared by workspace operations and HTTP handlers.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error(transparent)]
    Collect(#[from] CollectError),
    #[error(transparent)]
    Platform(#[from] matchpay_platform::PlatformError),
    #[error(transparent)]
    Automation(#[from] matchpay_automations::AutomationError),
    #[error(transparent)]
    Model(#[from] matchpay_automations::bank_match::model::ModelError),
    #[error(transparent)]
    Core(#[from] matchpay_core::CoreError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    NotFound(String),
}

/// FastAPI-compatible error body consumed by `web/src/lib/api.ts`.
pub struct ApiError {
    pub status: StatusCode,
    pub detail: Value,
}

impl ApiError {
    pub fn new(status: StatusCode, detail: impl Into<Value>) -> Self {
        Self {
            status,
            detail: detail.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({"detail": self.detail}))).into_response()
    }
}

impl From<ServerError> for ApiError {
    fn from(error: ServerError) -> Self {
        let (status, detail) = match error {
            ServerError::BadRequest(message) => (StatusCode::BAD_REQUEST, Value::String(message)),
            ServerError::NotFound(message) => (StatusCode::NOT_FOUND, Value::String(message)),
            ServerError::Collect(CollectError::Validation(problems)) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({"message": CollectError::Validation(problems.clone()).to_string(), "problems": problems}),
            ),
            ServerError::Collect(CollectError::Disabled) => (
                StatusCode::LOCKED,
                Value::String(CollectError::Disabled.to_string()),
            ),
            ServerError::Collect(CollectError::OutsideAllowedFolders) => (
                StatusCode::FORBIDDEN,
                Value::String(CollectError::OutsideAllowedFolders.to_string()),
            ),
            ServerError::Collect(error @ CollectError::UnknownProfile { .. }) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Value::String(error.to_string()),
            ),
            other => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Value::String(other.to_string()),
            ),
        };
        Self { status, detail }
    }
}

macro_rules! api_error_from {
    ($type:ty, $variant:ident) => {
        impl From<$type> for ApiError {
            fn from(error: $type) -> Self {
                ServerError::$variant(error).into()
            }
        }
    };
}

api_error_from!(CollectError, Collect);
api_error_from!(matchpay_platform::PlatformError, Platform);
api_error_from!(matchpay_automations::AutomationError, Automation);
api_error_from!(matchpay_automations::bank_match::model::ModelError, Model);
api_error_from!(matchpay_core::CoreError, Core);
api_error_from!(std::io::Error, Io);
api_error_from!(serde_json::Error, Json);

pub type ApiResult<T> = std::result::Result<T, ApiError>;
pub type ServerResult<T> = std::result::Result<T, ServerError>;
