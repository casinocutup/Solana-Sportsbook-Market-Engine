use crate::error::{DomainError, DomainResult};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, Sub};

/// Token amount in minor units (for USDC, 1_000_000 = 1 USDC).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Amount(pub u64);

impl Amount {
    pub const ZERO: Self = Self(0);

    pub fn new(minor: u64) -> Self {
        Self(minor)
    }

    pub fn checked_add(self, other: Self) -> DomainResult<Self> {
        self.0
            .checked_add(other.0)
            .map(Self)
            .ok_or(DomainError::Overflow)
    }

    pub fn checked_sub(self, other: Self) -> DomainResult<Self> {
        self.0
            .checked_sub(other.0)
            .map(Self)
            .ok_or(DomainError::Overflow)
    }

    pub fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }

    pub fn as_u64(self) -> u64 {
        self.0
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }
}

impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Add for Amount {
    type Output = Self;
    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0)
    }
}

impl Sub for Amount {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 - rhs.0)
    }
}

/// Stake placed on a ticket. Always strictly positive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Stake(Amount);

impl Stake {
    pub fn new(amount: Amount) -> DomainResult<Self> {
        if amount.is_zero() {
            return Err(DomainError::InvalidStake("stake must be greater than zero".into()));
        }
        Ok(Self(amount))
    }

    pub fn amount(self) -> Amount {
        self.0
    }
}

impl fmt::Display for Stake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Decimal odds stored with 4 decimal places of precision (e.g. 1.9091).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct OddsPrice {
    /// Odds multiplied by 10_000. 2.50 is stored as 25_000.
    pub scaled: u32,
}

impl OddsPrice {
    pub const SCALE: u32 = 10_000;
    pub const MIN: Self = Self { scaled: 10_100 }; // 1.01
    pub const MAX: Self = Self { scaled: 1_000_0000 }; // 1000.00

    pub fn from_decimal(odds: Decimal) -> DomainResult<Self> {
        if odds < Decimal::new(101, 2) {
            return Err(DomainError::InvalidOdds(format!(
                "decimal odds must be >= 1.01, got {odds}"
            )));
        }
        if odds > Decimal::from(1000) {
            return Err(DomainError::InvalidOdds(format!(
                "decimal odds must be <= 1000, got {odds}"
            )));
        }
        let scaled = (odds * Decimal::from(Self::SCALE))
            .round()
            .to_string()
            .parse::<u32>()
            .map_err(|_| DomainError::InvalidOdds("odds overflow".into()))?;
        Ok(Self { scaled })
    }

    pub fn from_scaled(scaled: u32) -> DomainResult<Self> {
        let price = Self { scaled };
        if price < Self::MIN || price > Self::MAX {
            return Err(DomainError::InvalidOdds(format!(
                "scaled odds {scaled} outside allowed range"
            )));
        }
        Ok(price)
    }

    pub fn as_decimal(self) -> Decimal {
        Decimal::from(self.scaled) / Decimal::from(Self::SCALE)
    }

    /// Implied probability before removing overround.
    pub fn implied_probability(self) -> Decimal {
        Decimal::ONE / self.as_decimal()
    }

    /// Gross return including stake: floor(stake * odds).
    pub fn gross_return(self, stake: Stake) -> DomainResult<Amount> {
        let product = Decimal::from(stake.amount().as_u64()) * self.as_decimal();
        let floored = product.floor();
        let minor = floored
            .to_string()
            .parse::<u64>()
            .map_err(|_| DomainError::Overflow)?;
        Ok(Amount::new(minor))
    }

    /// Profit only: gross return minus stake.
    pub fn profit(self, stake: Stake) -> DomainResult<Amount> {
        self.gross_return(stake)?
            .checked_sub(stake.amount())
    }
}

impl fmt::Display for OddsPrice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_decimal().normalize())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn gross_return_floors_fractional_minor_units() {
        let odds = OddsPrice::from_decimal(dec!(1.91)).unwrap();
        let stake = Stake::new(Amount::new(1_000_000)).unwrap();
        assert_eq!(odds.gross_return(stake).unwrap(), Amount::new(1_910_000));
    }

    #[test]
    fn rejects_odds_below_one() {
        assert!(OddsPrice::from_decimal(dec!(1.00)).is_err());
    }
}
