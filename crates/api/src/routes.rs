use crate::auth::{require_role, Role};
use crate::error::ApiError;
use crate::AppState;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::{Json, Router};
use market_domain::{EventId, MarketId, TicketId};
use market_engine::{
    CashoutRequest, CreateEvent, CreateMarket, PlaceTicket, PublishResult, SettleMarket, UpdateOdds,
    VoidMarket,
};
use serde::Deserialize;
use serde_json::{json, Value};

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/events", get(list_events).post(create_event))
        .route("/v1/events/:id", get(get_event))
        .route("/v1/events/:id/result", post(publish_result))
        .route("/v1/markets", get(list_markets).post(create_market))
        .route("/v1/markets/:id", get(get_market))
        .route("/v1/markets/:id/open", post(open_market))
        .route("/v1/markets/:id/suspend", post(suspend_market))
        .route("/v1/markets/:id/resume", post(resume_market))
        .route("/v1/markets/:id/close", post(close_market))
        .route("/v1/markets/:id/odds", post(update_odds))
        .route("/v1/markets/:id/settle", post(settle_market))
        .route("/v1/markets/:id/void", post(void_market))
        .route("/v1/tickets", get(list_tickets).post(place_ticket))
        .route("/v1/tickets/:id", get(get_ticket))
        .route("/v1/tickets/:id/cashout/quote", get(quote_cashout))
        .route("/v1/tickets/:id/cashout", post(cashout))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "solana-sportsbook-market-engine" }))
}

async fn create_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateEvent>,
) -> Result<Json<Value>, ApiError> {
    require_role(
        &headers,
        Role::Operator,
        &state.config.operator_key,
        &state.config.oracle_key,
    )?;
    let event = state.engine.create_event(body)?;
    Ok(Json(json!(event)))
}

async fn list_events(State(state): State<AppState>) -> Json<Value> {
    Json(json!(state.engine.list_events()))
}

async fn get_event(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    let event = state.engine.get_event(parse_event(&id)?)?;
    Ok(Json(json!(event)))
}

async fn publish_result(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(mut body): Json<PublishResult>,
) -> Result<Json<Value>, ApiError> {
    require_role(
        &headers,
        Role::Oracle,
        &state.config.operator_key,
        &state.config.oracle_key,
    )?;
    body.event_id = parse_event(&id)?;
    let event = state.engine.publish_result(body)?;
    Ok(Json(json!(event)))
}

async fn create_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateMarket>,
) -> Result<Json<Value>, ApiError> {
    require_role(
        &headers,
        Role::Operator,
        &state.config.operator_key,
        &state.config.oracle_key,
    )?;
    let market = state.engine.create_market(body)?;
    Ok(Json(json!(market)))
}

#[derive(Deserialize)]
struct MarketQuery {
    event_id: Option<String>,
}

async fn list_markets(
    State(state): State<AppState>,
    Query(query): Query<MarketQuery>,
) -> Result<Json<Value>, ApiError> {
    let event_id = match query.event_id {
        Some(id) => Some(parse_event(&id)?),
        None => None,
    };
    Ok(Json(json!(state.engine.list_markets(event_id))))
}

async fn get_market(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(state.engine.get_market(parse_market(&id)?)?)))
}

async fn open_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    operator(&state, &headers)?;
    Ok(Json(json!(state.engine.open_market(parse_market(&id)?)?)))
}

#[derive(Deserialize)]
struct ReasonBody {
    reason: Option<String>,
}

async fn suspend_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<ReasonBody>,
) -> Result<Json<Value>, ApiError> {
    operator(&state, &headers)?;
    let reason = body.reason.unwrap_or_else(|| "operator suspend".into());
    Ok(Json(json!(state.engine.suspend_market(parse_market(&id)?, reason)?)))
}

async fn resume_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    operator(&state, &headers)?;
    Ok(Json(json!(state.engine.resume_market(parse_market(&id)?)?)))
}

async fn close_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    operator(&state, &headers)?;
    Ok(Json(json!(state.engine.close_market(parse_market(&id)?)?)))
}

async fn update_odds(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(mut body): Json<UpdateOdds>,
) -> Result<Json<Value>, ApiError> {
    operator(&state, &headers)?;
    body.market_id = parse_market(&id)?;
    Ok(Json(json!(state.engine.update_odds(body)?)))
}

async fn settle_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_role(
        &headers,
        Role::Oracle,
        &state.config.operator_key,
        &state.config.oracle_key,
    )?;
    Ok(Json(json!(
        state.engine.settle_market(SettleMarket {
            market_id: parse_market(&id)?
        })?
    )))
}

async fn void_market(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<ReasonBody>,
) -> Result<Json<Value>, ApiError> {
    operator(&state, &headers)?;
    Ok(Json(json!(state.engine.void_market(VoidMarket {
        market_id: parse_market(&id)?,
        reason: body.reason.unwrap_or_else(|| "operator void".into()),
    })?)))
}

async fn place_ticket(
    State(state): State<AppState>,
    Json(body): Json<PlaceTicket>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(state.engine.place_ticket(body)?)))
}

#[derive(Deserialize)]
struct TicketQuery {
    bettor: Option<String>,
}

async fn list_tickets(
    State(state): State<AppState>,
    Query(query): Query<TicketQuery>,
) -> Json<Value> {
    Json(json!(state.engine.list_tickets(query.bettor.as_deref())))
}

async fn get_ticket(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(state.engine.get_ticket(parse_ticket(&id)?)?)))
}

async fn quote_cashout(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(state.engine.quote_ticket_cashout(parse_ticket(&id)?)?)))
}

async fn cashout(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(mut body): Json<CashoutRequest>,
) -> Result<Json<Value>, ApiError> {
    body.ticket_id = parse_ticket(&id)?;
    Ok(Json(json!(state.engine.cashout(body)?)))
}

fn operator(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    require_role(
        headers,
        Role::Operator,
        &state.config.operator_key,
        &state.config.oracle_key,
    )
}

fn parse_event(id: &str) -> Result<EventId, ApiError> {
    id.parse()
        .map_err(|_| ApiError::BadRequest("invalid event id".into()))
}

fn parse_market(id: &str) -> Result<MarketId, ApiError> {
    id.parse()
        .map_err(|_| ApiError::BadRequest("invalid market id".into()))
}

fn parse_ticket(id: &str) -> Result<TicketId, ApiError> {
    id.parse()
        .map_err(|_| ApiError::BadRequest("invalid ticket id".into()))
}
