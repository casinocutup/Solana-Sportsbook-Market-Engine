use market_domain::DomainError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error(transparent)]
    Domain(#[from] DomainError),

    #[error("event {0} not found")]
    EventNotFound(String),

    #[error("market {0} not found")]
    MarketNotFound(String),

    #[error("ticket {0} not found")]
    TicketNotFound(String),

    #[error("outcome {0} not found")]
    OutcomeNotFound(String),

    #[error("duplicate resource: {0}")]
    Duplicate(String),

    #[error("odds version mismatch: expected {expected}, got {got}")]
    OddsVersionMismatch { expected: u64, got: u64 },

    #[error("event is not accepting markets in status {0}")]
    EventClosed(String),

    #[error("cashout quote expired")]
    QuoteExpired,

    #[error("unauthorized")]
    Unauthorized,

    #[error("{0}")]
    Invalid(String),
}

pub type EngineResult<T> = Result<T, EngineError>;
