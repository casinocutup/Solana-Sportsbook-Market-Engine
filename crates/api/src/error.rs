use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use market_engine::EngineError;
use serde::Serialize;

#[derive(Debug)]
pub enum ApiError {
    Engine(EngineError),
    Unauthorized,
    BadRequest(String),
    NotFound(String),
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

impl From<EngineError> for ApiError {
    fn from(value: EngineError) -> Self {
        match value {
            EngineError::EventNotFound(id)
            | EngineError::MarketNotFound(id)
            | EngineError::TicketNotFound(id)
            | EngineError::OutcomeNotFound(id) => ApiError::NotFound(id),
            EngineError::Unauthorized => ApiError::Unauthorized,
            other => ApiError::Engine(other),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized".to_string()),
            ApiError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
            ApiError::NotFound(msg) => (StatusCode::NOT_FOUND, format!("not found: {msg}")),
            ApiError::Engine(err) => (StatusCode::UNPROCESSABLE_ENTITY, err.to_string()),
        };
        (status, Json(ErrorBody { error: message })).into_response()
    }
}
