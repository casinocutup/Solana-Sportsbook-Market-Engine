use crate::error::{DomainError, DomainResult};
use crate::money::OddsPrice;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OddsFormat {
    Decimal,
    American,
    Fractional,
    Implied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecimalOdds(pub Decimal);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmericanOdds(pub i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FractionalOdds {
    pub numerator: u32,
    pub denominator: u32,
}

impl DecimalOdds {
    pub fn to_price(self) -> DomainResult<OddsPrice> {
        OddsPrice::from_decimal(self.0)
    }
}

impl AmericanOdds {
    pub fn to_decimal(self) -> DomainResult<DecimalOdds> {
        if self.0 == 0 || (self.0 > -100 && self.0 < 100) {
            return Err(DomainError::InvalidOdds(format!(
                "american odds must be <= -100 or >= +100, got {}",
                self.0
            )));
        }
        let decimal = if self.0 > 0 {
            Decimal::ONE + Decimal::from(self.0) / Decimal::from(100)
        } else {
            Decimal::ONE + Decimal::from(100) / Decimal::from(self.0.unsigned_abs())
        };
        Ok(DecimalOdds(decimal))
    }

    pub fn to_price(self) -> DomainResult<OddsPrice> {
        self.to_decimal()?.to_price()
    }
}

impl FractionalOdds {
    pub fn new(numerator: u32, denominator: u32) -> DomainResult<Self> {
        if numerator == 0 || denominator == 0 {
            return Err(DomainError::InvalidOdds(
                "fractional odds require positive numerator and denominator".into(),
            ));
        }
        Ok(Self {
            numerator,
            denominator,
        })
    }

    pub fn to_decimal(self) -> DecimalOdds {
        DecimalOdds(Decimal::ONE + Decimal::from(self.numerator) / Decimal::from(self.denominator))
    }

    pub fn to_price(self) -> DomainResult<OddsPrice> {
        self.to_decimal().to_price()
    }
}

impl OddsPrice {
    pub fn to_american(self) -> AmericanOdds {
        let decimal = self.as_decimal();
        if decimal >= Decimal::from(2) {
            let american = ((decimal - Decimal::ONE) * Decimal::from(100)).round();
            AmericanOdds(american.to_string().parse().unwrap_or(100))
        } else {
            let american = (Decimal::from(-100) / (decimal - Decimal::ONE)).round();
            AmericanOdds(american.to_string().parse().unwrap_or(-100))
        }
    }
}

/// Convert a book of decimal prices into overround (vig). 1.00 means a fair book.
pub fn overround(prices: &[OddsPrice]) -> DomainResult<Decimal> {
    if prices.is_empty() {
        return Err(DomainError::InvalidOdds("cannot compute overround of empty book".into()));
    }
    Ok(prices.iter().map(|p| p.implied_probability()).sum())
}

/// Remove overround proportionally so implied probabilities sum to 1.
pub fn true_probabilities(prices: &[OddsPrice]) -> DomainResult<Vec<Decimal>> {
    let book = overround(prices)?;
    if book <= Decimal::ZERO {
        return Err(DomainError::InvalidOdds("overround must be positive".into()));
    }
    Ok(prices
        .iter()
        .map(|p| p.implied_probability() / book)
        .collect())
}

/// Combine independent decimal odds for a parlay: product of leg odds.
pub fn combine_parlay(prices: &[OddsPrice]) -> DomainResult<OddsPrice> {
    if prices.len() < 2 {
        return Err(DomainError::ParlayTooShort);
    }
    let product = prices
        .iter()
        .fold(Decimal::ONE, |acc, p| acc * p.as_decimal());
    OddsPrice::from_decimal(product.min(Decimal::from(1000)))
}

impl fmt::Display for AmericanOdds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 > 0 {
            write!(f, "+{}", self.0)
        } else {
            write!(f, "{}", self.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn american_plus_150_is_2_50() {
        let price = AmericanOdds(150).to_price().unwrap();
        assert_eq!(price.as_decimal(), dec!(2.50));
    }

    #[test]
    fn american_minus_200_is_1_50() {
        let price = AmericanOdds(-200).to_price().unwrap();
        assert_eq!(price.as_decimal(), dec!(1.50));
    }

    #[test]
    fn fractional_5_2_is_3_50() {
        let price = FractionalOdds::new(5, 2).unwrap().to_price().unwrap();
        assert_eq!(price.as_decimal(), dec!(3.50));
    }

    #[test]
    fn two_leg_parlay_multiplies() {
        let a = OddsPrice::from_decimal(dec!(2.00)).unwrap();
        let b = OddsPrice::from_decimal(dec!(1.50)).unwrap();
        let combined = combine_parlay(&[a, b]).unwrap();
        assert_eq!(combined.as_decimal(), dec!(3.00));
    }
}
