use crate::ids::{BetId, EventId, MarketId, OutcomeId, TicketId};
use crate::money::{Amount, OddsPrice, Stake};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetStatus {
    Pending,
    Accepted,
    Rejected,
    Won,
    Lost,
    Push,
    HalfWon,
    HalfLost,
    Voided,
    CashedOut,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BetSelection {
    pub event_id: EventId,
    pub market_id: MarketId,
    pub outcome_id: OutcomeId,
    pub odds: OddsPrice,
    pub odds_version: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BetLeg {
    pub selection: BetSelection,
    pub status: BetStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bet {
    pub id: BetId,
    pub ticket_id: TicketId,
    pub bettor: String,
    pub stake: Stake,
    pub odds: OddsPrice,
    pub potential_payout: Amount,
    pub selection: BetSelection,
    pub status: BetStatus,
    pub placed_at: DateTime<Utc>,
    pub settled_at: Option<DateTime<Utc>>,
    pub payout: Option<Amount>,
    pub reject_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BetTicket {
    pub id: TicketId,
    pub bettor: String,
    pub stake: Stake,
    pub combined_odds: OddsPrice,
    pub potential_payout: Amount,
    pub legs: Vec<BetLeg>,
    pub status: BetStatus,
    pub placed_at: DateTime<Utc>,
    pub settled_at: Option<DateTime<Utc>>,
    pub payout: Option<Amount>,
}

impl BetTicket {
    pub fn is_parlay(&self) -> bool {
        self.legs.len() > 1
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CashoutQuote {
    pub ticket_id: TicketId,
    pub offer: Amount,
    pub fair_value: Amount,
    pub margin_bps: u16,
    pub expires_at: DateTime<Utc>,
}
