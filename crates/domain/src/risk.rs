use crate::error::{DomainError, DomainResult};
use crate::ids::{MarketId, OutcomeId};
use crate::money::{Amount, OddsPrice, Stake};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiskLimits {
    pub min_stake: Amount,
    pub max_stake: Amount,
    pub max_payout: Amount,
    pub max_market_liability: Amount,
    pub cashout_margin_bps: u16,
    pub house_margin_bps: u16,
}

impl Default for RiskLimits {
    fn default() -> Self {
        Self {
            min_stake: Amount::new(1_000_000),
            max_stake: Amount::new(5_000_000_000),
            max_payout: Amount::new(50_000_000_000),
            max_market_liability: Amount::new(250_000_000_000),
            cashout_margin_bps: 500,
            house_margin_bps: 450,
        }
    }
}

impl RiskLimits {
    pub fn validate_stake(&self, stake: Stake) -> DomainResult<()> {
        let amount = stake.amount();
        if amount < self.min_stake || amount > self.max_stake {
            return Err(DomainError::StakeOutOfRange {
                stake: amount.to_string(),
                min: self.min_stake.to_string(),
                max: self.max_stake.to_string(),
            });
        }
        Ok(())
    }

    pub fn validate_payout(&self, payout: Amount) -> DomainResult<()> {
        if payout > self.max_payout {
            return Err(DomainError::PayoutExceedsMax {
                payout: payout.to_string(),
                max: self.max_payout.to_string(),
            });
        }
        Ok(())
    }
}

/// Tracks accepted stake and worst-case liability per outcome.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExposureBook {
    pub markets: HashMap<MarketId, MarketExposure>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MarketExposure {
    pub total_stake: Amount,
    pub outcomes: HashMap<OutcomeId, OutcomeExposure>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OutcomeExposure {
    pub stake: Amount,
    pub liability: Amount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Liability(pub Amount);

impl ExposureBook {
    pub fn market_liability(&self, market_id: MarketId) -> Amount {
        self.markets
            .get(&market_id)
            .map(|m| {
                m.outcomes
                    .values()
                    .map(|o| o.liability)
                    .max()
                    .unwrap_or(Amount::ZERO)
            })
            .unwrap_or(Amount::ZERO)
    }

    pub fn preview_accept(
        &self,
        market_id: MarketId,
        outcome_id: OutcomeId,
        stake: Stake,
        odds: OddsPrice,
        limits: &RiskLimits,
    ) -> DomainResult<Amount> {
        limits.validate_stake(stake)?;
        let payout = odds.gross_return(stake)?;
        limits.validate_payout(payout)?;
        let profit = payout.checked_sub(stake.amount())?;

        let current = self
            .markets
            .get(&market_id)
            .and_then(|m| m.outcomes.get(&outcome_id))
            .map(|o| o.liability)
            .unwrap_or(Amount::ZERO);
        let next_outcome = current.checked_add(profit)?;

        let mut worst = next_outcome;
        if let Some(market) = self.markets.get(&market_id) {
            for (id, exposure) in &market.outcomes {
                if *id != outcome_id && exposure.liability > worst {
                    worst = exposure.liability;
                }
            }
        }

        if worst > limits.max_market_liability {
            return Err(DomainError::LiabilityExceeded {
                liability: worst.to_string(),
                cap: limits.max_market_liability.to_string(),
            });
        }
        Ok(worst)
    }

    pub fn accept(
        &mut self,
        market_id: MarketId,
        outcome_id: OutcomeId,
        stake: Stake,
        odds: OddsPrice,
        limits: &RiskLimits,
    ) -> DomainResult<()> {
        self.preview_accept(market_id, outcome_id, stake, odds, limits)?;
        let payout = odds.gross_return(stake)?;
        let profit = payout.checked_sub(stake.amount())?;
        let market = self.markets.entry(market_id).or_default();
        market.total_stake = market.total_stake.checked_add(stake.amount())?;
        let outcome = market.outcomes.entry(outcome_id).or_default();
        outcome.stake = outcome.stake.checked_add(stake.amount())?;
        outcome.liability = outcome.liability.checked_add(profit)?;
        Ok(())
    }

    pub fn release(
        &mut self,
        market_id: MarketId,
        outcome_id: OutcomeId,
        stake: Stake,
        odds: OddsPrice,
    ) -> DomainResult<()> {
        let payout = odds.gross_return(stake)?;
        let profit = payout.checked_sub(stake.amount())?;
        if let Some(market) = self.markets.get_mut(&market_id) {
            market.total_stake = market.total_stake.saturating_sub(stake.amount());
            if let Some(outcome) = market.outcomes.get_mut(&outcome_id) {
                outcome.stake = outcome.stake.saturating_sub(stake.amount());
                outcome.liability = outcome.liability.saturating_sub(profit);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn liability_cap_blocks_oversized_ticket() {
        let mut book = ExposureBook::default();
        let limits = RiskLimits {
            max_market_liability: Amount::new(100),
            min_stake: Amount::new(1),
            max_stake: Amount::new(1_000),
            max_payout: Amount::new(10_000),
            ..RiskLimits::default()
        };
        let market = MarketId::new();
        let outcome = OutcomeId::new();
        let stake = Stake::new(Amount::new(80)).unwrap();
        let odds = OddsPrice::from_decimal(dec!(3.00)).unwrap();
        let err = book.accept(market, outcome, stake, odds, &limits).unwrap_err();
        assert!(matches!(err, DomainError::LiabilityExceeded { .. }));
    }
}
