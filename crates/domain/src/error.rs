use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    #[error("invalid odds: {0}")]
    InvalidOdds(String),

    #[error("invalid stake: {0}")]
    InvalidStake(String),

    #[error("invalid amount: {0}")]
    InvalidAmount(String),

    #[error("market is not open for betting")]
    MarketNotOpen,

    #[error("market is already settled or voided")]
    MarketAlreadyFinal,

    #[error("illegal market transition from {from} to {to}")]
    IllegalMarketTransition { from: String, to: String },

    #[error("illegal bet transition from {from} to {to}")]
    IllegalBetTransition { from: String, to: String },

    #[error("outcome {0} does not belong to this market")]
    UnknownOutcome(String),

    #[error("odds have moved: quoted {quoted}, current {current}")]
    OddsMoved { quoted: String, current: String },

    #[error("stake {stake} is outside allowed range {min}..={max}")]
    StakeOutOfRange { stake: String, min: String, max: String },

    #[error("potential payout {payout} exceeds maximum {max}")]
    PayoutExceedsMax { payout: String, max: String },

    #[error("market liability {liability} would exceed cap {cap}")]
    LiabilityExceeded { liability: String, cap: String },

    #[error("selection is not eligible for cashout")]
    CashoutUnavailable,

    #[error("parlay requires at least two legs")]
    ParlayTooShort,

    #[error("parlay legs must belong to distinct events")]
    CorrelatedParlay,

    #[error("cannot settle market without a published result")]
    MissingResult,

    #[error("scoreline is required to settle this market kind")]
    ScoreRequired,

    #[error("arithmetic overflow in payout calculation")]
    Overflow,

    #[error("{0}")]
    InvalidInput(String),
}

pub type DomainResult<T> = Result<T, DomainError>;
