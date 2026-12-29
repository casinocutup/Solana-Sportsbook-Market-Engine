use chrono::{DateTime, Utc};
use market_domain::{
    AmericanOdds, DecimalOdds, EventId, FractionalOdds, MarketId, MarketKind, OddsFormat,
    OutcomeId, Sport, TicketId,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateEvent {
    pub sport: Sport,
    pub competition: String,
    pub home: String,
    pub away: String,
    pub start_time: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateOutcome {
    pub key: String,
    pub name: String,
    pub odds: OddsInput,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateMarket {
    pub event_id: EventId,
    pub kind: MarketKind,
    pub name: String,
    pub line: Option<Decimal>,
    pub in_play: bool,
    pub outcomes: Vec<CreateOutcome>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum OddsInput {
    Decimal { value: Decimal },
    American { value: i32 },
    Fractional { numerator: u32, denominator: u32 },
}

impl OddsInput {
    pub fn format(&self) -> OddsFormat {
        match self {
            Self::Decimal { .. } => OddsFormat::Decimal,
            Self::American { .. } => OddsFormat::American,
            Self::Fractional { .. } => OddsFormat::Fractional,
        }
    }

    pub fn to_price(&self) -> Result<market_domain::OddsPrice, market_domain::DomainError> {
        match self {
            Self::Decimal { value } => DecimalOdds(*value).to_price(),
            Self::American { value } => AmericanOdds(*value).to_price(),
            Self::Fractional {
                numerator,
                denominator,
            } => FractionalOdds::new(*numerator, *denominator)?.to_price(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutcomeOddsUpdate {
    pub outcome_id: OutcomeId,
    pub odds: OddsInput,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateOdds {
    pub market_id: MarketId,
    pub expected_version: Option<u64>,
    pub updates: Vec<OutcomeOddsUpdate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaceSelection {
    pub market_id: MarketId,
    pub outcome_id: OutcomeId,
    pub quoted_odds: OddsInput,
    pub odds_version: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaceTicket {
    pub bettor: String,
    pub stake_minor: u64,
    pub selections: Vec<PlaceSelection>,
    /// If true, reject when quoted odds no longer match the book.
    pub accept_odds_changes: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PublishResult {
    pub event_id: EventId,
    pub home_score: u16,
    pub away_score: u16,
    pub winning_keys: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SettleMarket {
    pub market_id: MarketId,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoidMarket {
    pub market_id: MarketId,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CashoutRequest {
    pub ticket_id: TicketId,
    pub bettor: String,
    pub min_offer_minor: Option<u64>,
}
