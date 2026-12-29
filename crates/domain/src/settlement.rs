use crate::error::{DomainError, DomainResult};
use crate::ids::OutcomeId;
use crate::lifecycle::BetTransition;
use crate::market::{Market, MarketKind, Outcome};
use crate::money::{Amount, OddsPrice, Stake};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scoreline {
    pub home: u16,
    pub away: u16,
}

impl Scoreline {
    pub fn total(self) -> u16 {
        self.home.saturating_add(self.away)
    }

    pub fn margin_home(self) -> i16 {
        self.home as i16 - self.away as i16
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketResult {
    pub score: Option<Scoreline>,
    /// Explicit winning outcome keys for prop / custom grading.
    pub winning_keys: Vec<String>,
    pub voided: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectionGrade {
    Win,
    Loss,
    Push,
    HalfWin,
    HalfLoss,
    Void,
}

impl SelectionGrade {
    pub fn to_transition(self) -> BetTransition {
        match self {
            Self::Win => BetTransition::GradeWin,
            Self::Loss => BetTransition::GradeLoss,
            Self::Push => BetTransition::GradePush,
            Self::HalfWin => BetTransition::GradeHalfWin,
            Self::HalfLoss => BetTransition::GradeHalfLoss,
            Self::Void => BetTransition::Void,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settlement {
    pub grade: SelectionGrade,
    pub stake_returned: Amount,
    pub profit: Amount,
    pub payout: Amount,
}

impl Settlement {
    pub fn from_grade(grade: SelectionGrade, stake: Stake, odds: OddsPrice) -> DomainResult<Self> {
        let stake_amt = stake.amount();
        match grade {
            SelectionGrade::Win => {
                let payout = odds.gross_return(stake)?;
                let profit = payout.checked_sub(stake_amt)?;
                Ok(Self {
                    grade,
                    stake_returned: stake_amt,
                    profit,
                    payout,
                })
            }
            SelectionGrade::Loss => Ok(Self {
                grade,
                stake_returned: Amount::ZERO,
                profit: Amount::ZERO,
                payout: Amount::ZERO,
            }),
            SelectionGrade::Push | SelectionGrade::Void => Ok(Self {
                grade,
                stake_returned: stake_amt,
                profit: Amount::ZERO,
                payout: stake_amt,
            }),
            SelectionGrade::HalfWin => {
                // Half the stake wins at full odds; half is pushed.
                let half = Amount::new(stake_amt.as_u64() / 2);
                let remainder = stake_amt.checked_sub(half)?;
                let winning_stake = Stake::new(half)?;
                let win_payout = odds.gross_return(winning_stake)?;
                let payout = win_payout.checked_add(remainder)?;
                let profit = payout.checked_sub(stake_amt)?;
                Ok(Self {
                    grade,
                    stake_returned: stake_amt,
                    profit,
                    payout,
                })
            }
            SelectionGrade::HalfLoss => {
                // Half the stake is lost; half is pushed.
                let half = Amount::new(stake_amt.as_u64() / 2);
                Ok(Self {
                    grade,
                    stake_returned: half,
                    profit: Amount::ZERO,
                    payout: half,
                })
            }
        }
    }
}

pub fn settle_market(market: &Market, result: &MarketResult) -> DomainResult<Vec<(OutcomeId, SelectionGrade)>> {
    if result.voided {
        return Ok(market
            .outcomes
            .iter()
            .map(|o| (o.id, SelectionGrade::Void))
            .collect());
    }

    market
        .outcomes
        .iter()
        .map(|outcome| {
            let grade = grade_outcome(market, outcome, result)?;
            Ok((outcome.id, grade))
        })
        .collect()
}

pub fn settle_selection(
    market: &Market,
    outcome_id: OutcomeId,
    result: &MarketResult,
) -> DomainResult<SelectionGrade> {
    let outcome = market
        .outcome(outcome_id)
        .ok_or_else(|| DomainError::UnknownOutcome(outcome_id.to_string()))?;
    if result.voided {
        return Ok(SelectionGrade::Void);
    }
    grade_outcome(market, outcome, result)
}

fn grade_outcome(market: &Market, outcome: &Outcome, result: &MarketResult) -> DomainResult<SelectionGrade> {
    match market.kind {
        MarketKind::Moneyline => grade_moneyline(outcome, result),
        MarketKind::Spread => grade_spread(market, outcome, result),
        MarketKind::Total => grade_total(market, outcome, result),
        MarketKind::BothTeamsToScore => grade_btts(outcome, result),
        MarketKind::DrawNoBet => grade_draw_no_bet(outcome, result),
        MarketKind::DoubleChance => grade_double_chance(outcome, result),
        MarketKind::PlayerProp => grade_by_winning_keys(outcome, result),
    }
}

fn require_score(result: &MarketResult) -> DomainResult<Scoreline> {
    result.score.ok_or(DomainError::ScoreRequired)
}

fn grade_moneyline(outcome: &Outcome, result: &MarketResult) -> DomainResult<SelectionGrade> {
    if !result.winning_keys.is_empty() {
        return grade_by_winning_keys(outcome, result);
    }
    let score = require_score(result)?;
    let winner = if score.home > score.away {
        "home"
    } else if score.away > score.home {
        "away"
    } else {
        "draw"
    };
    Ok(if outcome.key == winner {
        SelectionGrade::Win
    } else {
        SelectionGrade::Loss
    })
}

fn grade_spread(market: &Market, outcome: &Outcome, result: &MarketResult) -> DomainResult<SelectionGrade> {
    let score = require_score(result)?;
    let line = market
        .line
        .ok_or_else(|| DomainError::InvalidInput("spread market requires a line".into()))?;
    let home_margin = Decimal::from(score.margin_home()) + line;
    grade_asian_line(outcome.key.as_str(), home_margin, line, "home", "away")
}

fn grade_total(market: &Market, outcome: &Outcome, result: &MarketResult) -> DomainResult<SelectionGrade> {
    let score = require_score(result)?;
    let line = market
        .line
        .ok_or_else(|| DomainError::InvalidInput("total market requires a line".into()))?;
    let delta = Decimal::from(score.total()) - line;
    grade_asian_line(outcome.key.as_str(), delta, line, "over", "under")
}

/// Grade a quarter-ball Asian line.
///
/// `signed_delta` is positive when the quoted side of the line is covering
/// (home covering the spread, or the total going over). Quarter lines split
/// the stake across the two adjacent half/whole lines.
fn grade_asian_line(
    key: &str,
    signed_delta: Decimal,
    line: Decimal,
    positive_key: &str,
    negative_key: &str,
) -> DomainResult<SelectionGrade> {
    let is_quarter = (line * Decimal::from(2)).fract() != Decimal::ZERO;

    let covering = if is_quarter {
        grade_quarter(signed_delta)
    } else if signed_delta > Decimal::ZERO {
        Cover::Positive
    } else if signed_delta < Decimal::ZERO {
        Cover::Negative
    } else {
        Cover::Push
    };

    let for_positive = key == positive_key;
    let for_negative = key == negative_key;
    if !for_positive && !for_negative {
        return Err(DomainError::UnknownOutcome(key.to_string()));
    }

    Ok(match (covering, for_positive) {
        (Cover::Positive, true) | (Cover::Negative, false) => SelectionGrade::Win,
        (Cover::Negative, true) | (Cover::Positive, false) => SelectionGrade::Loss,
        (Cover::Push, _) => SelectionGrade::Push,
        (Cover::HalfPositive, true) | (Cover::HalfNegative, false) => SelectionGrade::HalfWin,
        (Cover::HalfNegative, true) | (Cover::HalfPositive, false) => SelectionGrade::HalfLoss,
    })
}

#[derive(Clone, Copy)]
enum Cover {
    Positive,
    Negative,
    Push,
    HalfPositive,
    HalfNegative,
}

fn grade_quarter(delta: Decimal) -> Cover {
    // Split into two half-stakes on floor/ceil to nearest 0.5.
    let lower = (delta - Decimal::new(25, 2)).round_dp(2);
    let upper = (delta + Decimal::new(25, 2)).round_dp(2);
    let a = sign_cover(lower);
    let b = sign_cover(upper);
    match (a, b) {
        (Cover::Positive, Cover::Positive) => Cover::Positive,
        (Cover::Negative, Cover::Negative) => Cover::Negative,
        (Cover::Positive, Cover::Push) | (Cover::Push, Cover::Positive) => Cover::HalfPositive,
        (Cover::Negative, Cover::Push) | (Cover::Push, Cover::Negative) => Cover::HalfNegative,
        _ => Cover::Push,
    }
}

fn sign_cover(delta: Decimal) -> Cover {
    if delta > Decimal::ZERO {
        Cover::Positive
    } else if delta < Decimal::ZERO {
        Cover::Negative
    } else {
        Cover::Push
    }
}

fn grade_btts(outcome: &Outcome, result: &MarketResult) -> DomainResult<SelectionGrade> {
    let score = require_score(result)?;
    let both = score.home > 0 && score.away > 0;
    let yes = outcome.key == "yes";
    let no = outcome.key == "no";
    if !yes && !no {
        return Err(DomainError::UnknownOutcome(outcome.key.clone()));
    }
    Ok(if (yes && both) || (no && !both) {
        SelectionGrade::Win
    } else {
        SelectionGrade::Loss
    })
}

fn grade_draw_no_bet(outcome: &Outcome, result: &MarketResult) -> DomainResult<SelectionGrade> {
    let score = require_score(result)?;
    if score.home == score.away {
        return Ok(SelectionGrade::Push);
    }
    let winner = if score.home > score.away { "home" } else { "away" };
    Ok(if outcome.key == winner {
        SelectionGrade::Win
    } else {
        SelectionGrade::Loss
    })
}

fn grade_double_chance(outcome: &Outcome, result: &MarketResult) -> DomainResult<SelectionGrade> {
    let score = require_score(result)?;
    let home_win = score.home > score.away;
    let away_win = score.away > score.home;
    let draw = score.home == score.away;
    let win = match outcome.key.as_str() {
        "home_draw" | "1x" => home_win || draw,
        "away_draw" | "x2" => away_win || draw,
        "home_away" | "12" => home_win || away_win,
        other => return Err(DomainError::UnknownOutcome(other.to_string())),
    };
    Ok(if win {
        SelectionGrade::Win
    } else {
        SelectionGrade::Loss
    })
}

fn grade_by_winning_keys(outcome: &Outcome, result: &MarketResult) -> DomainResult<SelectionGrade> {
    if result.winning_keys.is_empty() {
        return Err(DomainError::MissingResult);
    }
    Ok(if result.winning_keys.iter().any(|k| k == &outcome.key) {
        SelectionGrade::Win
    } else {
        SelectionGrade::Loss
    })
}

/// Reduce a parlay after individual legs are graded.
/// Push/void legs drop out at odds 1.00. Any loss loses the ticket.
/// Half-win / half-loss are not supported on parlays and void the ticket.
pub fn reduce_parlay(leg_grades: &[SelectionGrade], leg_odds: &[OddsPrice]) -> DomainResult<(SelectionGrade, OddsPrice)> {
    if leg_grades.len() != leg_odds.len() || leg_grades.len() < 2 {
        return Err(DomainError::ParlayTooShort);
    }
    if leg_grades
        .iter()
        .any(|g| matches!(g, SelectionGrade::HalfWin | SelectionGrade::HalfLoss))
    {
        return Ok((
            SelectionGrade::Void,
            OddsPrice::from_scaled(OddsPrice::MIN.scaled)?,
        ));
    }
    if leg_grades.iter().any(|g| *g == SelectionGrade::Loss) {
        return Ok((SelectionGrade::Loss, OddsPrice::from_decimal(Decimal::from(2))?));
    }
    if leg_grades
        .iter()
        .all(|g| matches!(g, SelectionGrade::Push | SelectionGrade::Void))
    {
        return Ok((SelectionGrade::Push, OddsPrice::from_decimal(Decimal::from(2))?));
    }

    let mut product = Decimal::ONE;
    for (grade, odds) in leg_grades.iter().zip(leg_odds.iter()) {
        match grade {
            SelectionGrade::Win => product *= odds.as_decimal(),
            SelectionGrade::Push | SelectionGrade::Void => {}
            _ => {}
        }
    }
    let price = OddsPrice::from_decimal(product.max(Decimal::new(101, 2)).min(Decimal::from(1000)))?;
    Ok((SelectionGrade::Win, price))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{EventId, MarketId};
    use crate::market::{MarketStatus, OutcomeStatus};
    use chrono::Utc;
    use rust_decimal_macros::dec;

    fn outcome(key: &str) -> Outcome {
        Outcome {
            id: OutcomeId::new(),
            key: key.into(),
            name: key.into(),
            odds: OddsPrice::from_decimal(dec!(1.90)).unwrap(),
            status: OutcomeStatus::Active,
        }
    }

    fn market(kind: MarketKind, line: Option<Decimal>, keys: &[&str]) -> Market {
        Market {
            id: MarketId::new(),
            event_id: EventId::new(),
            kind,
            name: "test".into(),
            line,
            status: MarketStatus::Closed,
            outcomes: keys.iter().map(|k| outcome(k)).collect(),
            odds_version: 1,
            in_play: false,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn moneyline_home_win() {
        let m = market(MarketKind::Moneyline, None, &["home", "away"]);
        let result = MarketResult {
            score: Some(Scoreline { home: 2, away: 1 }),
            winning_keys: vec![],
            voided: false,
        };
        let grades = settle_market(&m, &result).unwrap();
        assert_eq!(grades[0].1, SelectionGrade::Win);
        assert_eq!(grades[1].1, SelectionGrade::Loss);
    }

    #[test]
    fn whole_spread_push() {
        let m = market(MarketKind::Spread, Some(dec!(-1)), &["home", "away"]);
        let result = MarketResult {
            score: Some(Scoreline { home: 2, away: 1 }),
            winning_keys: vec![],
            voided: false,
        };
        let home = settle_selection(&m, m.outcomes[0].id, &result).unwrap();
        assert_eq!(home, SelectionGrade::Push);
    }

    #[test]
    fn quarter_total_half_win() {
        // Total 2.25, score 3 -> over half wins (2.0 push + 2.5 win).
        let m = market(MarketKind::Total, Some(dec!(2.25)), &["over", "under"]);
        let result = MarketResult {
            score: Some(Scoreline { home: 2, away: 1 }),
            winning_keys: vec![],
            voided: false,
        };
        let over = settle_selection(&m, m.outcomes[0].id, &result).unwrap();
        assert_eq!(over, SelectionGrade::HalfWin);
    }

    #[test]
    fn win_payout_includes_stake() {
        let stake = Stake::new(Amount::new(100)).unwrap();
        let odds = OddsPrice::from_decimal(dec!(2.50)).unwrap();
        let s = Settlement::from_grade(SelectionGrade::Win, stake, odds).unwrap();
        assert_eq!(s.payout, Amount::new(250));
        assert_eq!(s.profit, Amount::new(150));
    }

    #[test]
    fn draw_no_bet_pushes_on_draw() {
        let m = market(MarketKind::DrawNoBet, None, &["home", "away"]);
        let result = MarketResult {
            score: Some(Scoreline { home: 1, away: 1 }),
            winning_keys: vec![],
            voided: false,
        };
        assert_eq!(
            settle_selection(&m, m.outcomes[0].id, &result).unwrap(),
            SelectionGrade::Push
        );
    }
}
