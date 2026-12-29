use chrono::{Duration, Utc};
use market_domain::{
    Amount, BetStatus, BetTicket, CashoutQuote, DomainError, DomainResult, Market,
};
use rust_decimal::Decimal;

/// Price a cashout from the live book.
///
/// Fair value for a live leg is `stake * locked_odds / current_odds`. Won legs
/// keep their locked odds; pushed or voided legs drop out. The house then
/// applies `margin_bps`.
pub fn quote_cashout(
    ticket: &BetTicket,
    markets: &dyn Fn(market_domain::MarketId) -> Option<Market>,
    margin_bps: u16,
) -> DomainResult<CashoutQuote> {
    if ticket.status != BetStatus::Accepted {
        return Err(DomainError::CashoutUnavailable);
    }

    let mut multiplier = Decimal::ONE;
    for leg in &ticket.legs {
        match leg.status {
            BetStatus::Won => {
                multiplier *= leg.selection.odds.as_decimal();
            }
            BetStatus::Push | BetStatus::Voided => {}
            BetStatus::Accepted => {
                let market = markets(leg.selection.market_id).ok_or(DomainError::CashoutUnavailable)?;
                if !market.is_bettable() {
                    return Err(DomainError::CashoutUnavailable);
                }
                let outcome = market
                    .outcome(leg.selection.outcome_id)
                    .ok_or(DomainError::CashoutUnavailable)?;
                multiplier *= leg.selection.odds.as_decimal() / outcome.odds.as_decimal();
            }
            _ => return Err(DomainError::CashoutUnavailable),
        }
    }

    let fair_dec = Decimal::from(ticket.stake.amount().as_u64()) * multiplier;
    let fair = Amount::new(fair_dec.floor().to_string().parse().unwrap_or(0));
    let margin = Decimal::from(margin_bps) / Decimal::from(10_000);
    let offer_dec = Decimal::from(fair.as_u64()) * (Decimal::ONE - margin);
    let offer = Amount::new(offer_dec.floor().to_string().parse().unwrap_or(0));

    // Never offer more than the original potential payout, and never less than zero.
    let capped = if offer > ticket.potential_payout {
        ticket.potential_payout
    } else {
        offer
    };

    Ok(CashoutQuote {
        ticket_id: ticket.id,
        offer: capped,
        fair_value: fair,
        margin_bps,
        expires_at: Utc::now() + Duration::seconds(8),
    })
}
