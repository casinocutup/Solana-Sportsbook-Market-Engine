use crate::error::ApiError;
use axum::http::HeaderMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Operator,
    Oracle,
}

pub fn require_role(headers: &HeaderMap, expected: Role, operator_key: &str, oracle_key: &str) -> Result<(), ApiError> {
    let provided = headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .ok_or(ApiError::Unauthorized)?;

    let ok = match expected {
        Role::Operator => provided == operator_key,
        Role::Oracle => provided == oracle_key || provided == operator_key,
    };
    if ok {
        Ok(())
    } else {
        Err(ApiError::Unauthorized)
    }
}
