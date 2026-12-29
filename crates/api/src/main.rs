mod auth;
mod config;
mod error;
mod routes;

use crate::config::ApiConfig;
use crate::routes::router;
use market_domain::{Amount, RiskLimits};
use market_engine::MarketEngine;
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
pub struct AppState {
    pub engine: Arc<MarketEngine>,
    pub config: ApiConfig,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    let config = ApiConfig::from_env();
    let limits = RiskLimits {
        min_stake: Amount::new(config.min_stake),
        max_stake: Amount::new(config.max_stake),
        max_payout: Amount::new(config.max_payout),
        max_market_liability: Amount::new(config.max_market_liability),
        cashout_margin_bps: config.cashout_margin_bps,
        house_margin_bps: config.house_margin_bps,
    };

    let state = AppState {
        engine: Arc::new(MarketEngine::new(limits)),
        config: config.clone(),
    };

    let app = router(state)
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
        .layer(RequestBodyLimitLayer::new(64 * 1024))
        .layer(TimeoutLayer::new(std::time::Duration::from_secs(15)));

    let listener = tokio::net::TcpListener::bind(&config.bind).await?;
    tracing::info!(bind = %config.bind, "market API listening");
    axum::serve(listener, app).await?;
    Ok(())
}
