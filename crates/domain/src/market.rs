use crate::ids::{EventId, MarketId, OutcomeId};
use crate::money::OddsPrice;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sport {
    Soccer,
    Basketball,
    Tennis,
    AmericanFootball,
    Baseball,
    IceHockey,
    Mma,
    Esports,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventStatus {
    Scheduled,
    Live,
    Ended,
    Cancelled,
    Postponed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketKind {
    /// Two-way or three-way winner.
    Moneyline,
    /// Point spread / Asian handicap. `line` is from the home side.
    Spread,
    /// Over/Under total. `line` is the total.
    Total,
    BothTeamsToScore,
    DrawNoBet,
    DoubleChance,
    PlayerProp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketStatus {
    Draft,
    Open,
    Suspended,
    Closed,
    Settling,
    Settled,
    Voided,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutcomeStatus {
    Active,
    Suspended,
    Winner,
    Loser,
    Push,
    Void,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub id: OutcomeId,
    pub key: String,
    pub name: String,
    pub odds: OddsPrice,
    pub status: OutcomeStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SportEvent {
    pub id: EventId,
    pub sport: Sport,
    pub competition: String,
    pub home: String,
    pub away: String,
    pub start_time: DateTime<Utc>,
    pub status: EventStatus,
    pub home_score: Option<u16>,
    pub away_score: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Market {
    pub id: MarketId,
    pub event_id: EventId,
    pub kind: MarketKind,
    pub name: String,
    /// Spread or total line. Unused for moneyline-style markets.
    pub line: Option<Decimal>,
    pub status: MarketStatus,
    pub outcomes: Vec<Outcome>,
    pub odds_version: u64,
    pub in_play: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Market {
    pub fn outcome(&self, id: OutcomeId) -> Option<&Outcome> {
        self.outcomes.iter().find(|o| o.id == id)
    }

    pub fn outcome_mut(&mut self, id: OutcomeId) -> Option<&mut Outcome> {
        self.outcomes.iter_mut().find(|o| o.id == id)
    }

    pub fn outcome_by_key(&self, key: &str) -> Option<&Outcome> {
        self.outcomes.iter().find(|o| o.key == key)
    }

    pub fn is_bettable(&self) -> bool {
        self.status == MarketStatus::Open
    }
}
