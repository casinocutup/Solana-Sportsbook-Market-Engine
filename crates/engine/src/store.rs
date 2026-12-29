use crate::events::EngineEvent;
use market_domain::{
    BetTicket, EventId, ExposureBook, Market, MarketId, MarketResult, RiskLimits, SportEvent,
    TicketId,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EngineSnapshot {
    pub events: HashMap<EventId, SportEvent>,
    pub markets: HashMap<MarketId, Market>,
    pub tickets: HashMap<TicketId, BetTicket>,
    pub results: HashMap<EventId, MarketResult>,
    pub exposure: ExposureBook,
    pub limits: RiskLimits,
    pub journal: Vec<EngineEvent>,
}

#[derive(Clone, Default)]
pub struct MemoryStore {
    inner: Arc<RwLock<EngineSnapshot>>,
}

impl MemoryStore {
    pub fn new(limits: RiskLimits) -> Self {
        let mut snapshot = EngineSnapshot::default();
        snapshot.limits = limits;
        Self {
            inner: Arc::new(RwLock::new(snapshot)),
        }
    }

    pub fn read(&self) -> parking_lot::RwLockReadGuard<'_, EngineSnapshot> {
        self.inner.read()
    }

    pub fn write(&self) -> parking_lot::RwLockWriteGuard<'_, EngineSnapshot> {
        self.inner.write()
    }

    pub fn snapshot(&self) -> EngineSnapshot {
        self.inner.read().clone()
    }
}
