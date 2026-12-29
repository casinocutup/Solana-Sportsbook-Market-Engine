use chrono::{DateTime, Utc};
use market_domain::{BetId, EventId, MarketId, TicketId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    EventCreated {
        event_id: EventId,
        at: DateTime<Utc>,
    },
    MarketOpened {
        market_id: MarketId,
        at: DateTime<Utc>,
    },
    OddsUpdated {
        market_id: MarketId,
        version: u64,
        at: DateTime<Utc>,
    },
    MarketSuspended {
        market_id: MarketId,
        reason: String,
        at: DateTime<Utc>,
    },
    TicketAccepted {
        ticket_id: TicketId,
        bet_id: BetId,
        at: DateTime<Utc>,
    },
    TicketRejected {
        ticket_id: TicketId,
        reason: String,
        at: DateTime<Utc>,
    },
    TicketSettled {
        ticket_id: TicketId,
        payout: u64,
        at: DateTime<Utc>,
    },
    TicketCashedOut {
        ticket_id: TicketId,
        offer: u64,
        at: DateTime<Utc>,
    },
    MarketSettled {
        market_id: MarketId,
        at: DateTime<Utc>,
    },
    MarketVoided {
        market_id: MarketId,
        reason: String,
        at: DateTime<Utc>,
    },
}
