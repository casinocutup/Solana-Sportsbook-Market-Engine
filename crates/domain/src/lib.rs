//! Shared sportsbook domain model.
//!
//! This crate is the source of truth for market types, odds conversion,
//! settlement rules, payout math, and bet/market lifecycle transitions.
//! On-chain and off-chain components consume the same rules so a settled
//! ticket cannot diverge between the engine and the program.

pub mod bet;
pub mod error;
pub mod ids;
pub mod lifecycle;
pub mod market;
pub mod money;
pub mod odds;
pub mod risk;
pub mod settlement;

pub use bet::{Bet, BetLeg, BetSelection, BetStatus, BetTicket, CashoutQuote};
pub use error::DomainError;
pub use ids::{BetId, EventId, MarketId, OutcomeId, TicketId};
pub use lifecycle::{BetTransition, MarketTransition};
pub use market::{
    EventStatus, Market, MarketKind, MarketStatus, Outcome, OutcomeStatus, Sport, SportEvent,
};
pub use money::{Amount, OddsPrice, Stake};
pub use odds::{AmericanOdds, DecimalOdds, FractionalOdds, OddsFormat};
pub use risk::{ExposureBook, Liability, RiskLimits};
pub use settlement::{
    settle_market, settle_selection, MarketResult, Scoreline, SelectionGrade, Settlement,
};

pub use settlement::reduce_parlay;
