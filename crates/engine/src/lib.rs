//! Off-chain sportsbook market engine.
//!
//! The engine owns the live catalog, trader odds, risk book, and ticket
//! lifecycle. Funds custody and final payouts are designed to be mirrored
//! by the on-chain program; this crate is the operational control plane.

pub mod cashout;
pub mod commands;
pub mod engine;
pub mod error;
pub mod events;
pub mod store;

pub use commands::*;
pub use engine::MarketEngine;
pub use error::EngineError;
pub use events::EngineEvent;
pub use store::{EngineSnapshot, MemoryStore};
