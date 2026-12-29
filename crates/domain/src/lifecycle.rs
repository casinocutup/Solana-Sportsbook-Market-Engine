use crate::bet::BetStatus;
use crate::error::{DomainError, DomainResult};
use crate::market::MarketStatus;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketTransition {
    Publish,
    Open,
    Suspend,
    Resume,
    Close,
    BeginSettlement,
    Settle,
    Void,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetTransition {
    Accept,
    Reject,
    GradeWin,
    GradeLoss,
    GradePush,
    GradeHalfWin,
    GradeHalfLoss,
    Void,
    Cashout,
}

pub fn apply_market_transition(
    current: MarketStatus,
    transition: MarketTransition,
) -> DomainResult<MarketStatus> {
    use MarketStatus::*;
    use MarketTransition::*;

    let next = match (current, transition) {
        (Draft, Publish) | (Draft, Open) => Open,
        (Open, Suspend) => Suspended,
        (Suspended, Resume) | (Suspended, Open) => Open,
        (Open, Close) | (Suspended, Close) => Closed,
        (Closed, BeginSettlement) => Settling,
        (Settling, Settle) | (Closed, Settle) => Settled,
        (Draft, Void)
        | (Open, Void)
        | (Suspended, Void)
        | (Closed, Void)
        | (Settling, Void) => Voided,
        (from, _) => {
            return Err(DomainError::IllegalMarketTransition {
                from: format!("{from:?}"),
                to: format!("{transition:?}"),
            });
        }
    };
    Ok(next)
}

pub fn apply_bet_transition(current: BetStatus, transition: BetTransition) -> DomainResult<BetStatus> {
    use BetStatus::*;
    use BetTransition::*;

    let next = match (current, transition) {
        (Pending, Accept) => Accepted,
        (Pending, Reject) => Rejected,
        (Accepted, GradeWin) => Won,
        (Accepted, GradeLoss) => Lost,
        (Accepted, GradePush) => Push,
        (Accepted, GradeHalfWin) => HalfWon,
        (Accepted, GradeHalfLoss) => HalfLost,
        (Accepted, Void) | (Pending, Void) => Voided,
        (Accepted, Cashout) => CashedOut,
        (from, _) => {
            return Err(DomainError::IllegalBetTransition {
                from: format!("{from:?}"),
                to: format!("{transition:?}"),
            });
        }
    };
    Ok(next)
}

pub fn market_is_final(status: MarketStatus) -> bool {
    matches!(status, MarketStatus::Settled | MarketStatus::Voided)
}

pub fn bet_is_final(status: BetStatus) -> bool {
    matches!(
        status,
        BetStatus::Rejected
            | BetStatus::Won
            | BetStatus::Lost
            | BetStatus::Push
            | BetStatus::HalfWon
            | BetStatus::HalfLost
            | BetStatus::Voided
            | BetStatus::CashedOut
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_market_can_suspend_and_resume() {
        let suspended = apply_market_transition(MarketStatus::Open, MarketTransition::Suspend).unwrap();
        assert_eq!(suspended, MarketStatus::Suspended);
        let open = apply_market_transition(suspended, MarketTransition::Resume).unwrap();
        assert_eq!(open, MarketStatus::Open);
    }

    #[test]
    fn settled_market_cannot_reopen() {
        let err = apply_market_transition(MarketStatus::Settled, MarketTransition::Open).unwrap_err();
        assert!(matches!(err, DomainError::IllegalMarketTransition { .. }));
    }

    #[test]
    fn accepted_bet_can_cash_out() {
        let next = apply_bet_transition(BetStatus::Accepted, BetTransition::Cashout).unwrap();
        assert_eq!(next, BetStatus::CashedOut);
    }
}
