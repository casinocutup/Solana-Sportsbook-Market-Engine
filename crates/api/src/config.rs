#[derive(Clone, Debug)]
pub struct ApiConfig {
    pub bind: String,
    pub operator_key: String,
    pub oracle_key: String,
    pub min_stake: u64,
    pub max_stake: u64,
    pub max_payout: u64,
    pub max_market_liability: u64,
    pub cashout_margin_bps: u16,
    pub house_margin_bps: u16,
}

impl ApiConfig {
    pub fn from_env() -> Self {
        Self {
            bind: env_or("API_BIND", "0.0.0.0:8080"),
            operator_key: env_or("API_OPERATOR_KEY", "dev-operator-key"),
            oracle_key: env_or("API_ORACLE_KEY", "dev-oracle-key"),
            min_stake: env_parse("ENGINE_MIN_STAKE", 1_000_000),
            max_stake: env_parse("ENGINE_MAX_STAKE", 5_000_000_000),
            max_payout: env_parse("ENGINE_MAX_PAYOUT", 50_000_000_000),
            max_market_liability: env_parse("ENGINE_MAX_MARKET_LIABILITY", 250_000_000_000),
            cashout_margin_bps: env_parse("ENGINE_CASHOUT_MARGIN_BPS", 500),
            house_margin_bps: env_parse("ENGINE_HOUSE_MARGIN_BPS", 450),
        }
    }
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn env_parse<T: std::str::FromStr>(key: &str, default: T) -> T {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
