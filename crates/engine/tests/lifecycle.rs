use chrono::{Duration, Utc};
use market_domain::{Amount, BetStatus, MarketKind, MarketStatus, Sport};
use market_engine::{
    CreateEvent, CreateMarket, CreateOutcome, MarketEngine, OddsInput, PlaceSelection, PlaceTicket,
    PublishResult, SettleMarket,
};
use rust_decimal_macros::dec;

fn engine() -> MarketEngine {
    let mut limits = market_domain::RiskLimits::default();
    limits.min_stake = Amount::new(1);
    limits.max_stake = Amount::new(1_000_000);
    limits.max_payout = Amount::new(10_000_000);
    limits.max_market_liability = Amount::new(10_000_000);
    MarketEngine::new(limits)
}

fn decimal(value: rust_decimal::Decimal) -> OddsInput {
    OddsInput::Decimal { value }
}

#[test]
fn moneyline_ticket_settles_as_win() {
    let engine = engine();
    let event = engine
        .create_event(CreateEvent {
            sport: Sport::Soccer,
            competition: "Demo League".into(),
            home: "Home FC".into(),
            away: "Away FC".into(),
            start_time: Utc::now() + Duration::hours(2),
        })
        .unwrap();

    let market = engine
        .create_market(CreateMarket {
            event_id: event.id,
            kind: MarketKind::Moneyline,
            name: "Match winner".into(),
            line: None,
            in_play: false,
            outcomes: vec![
                CreateOutcome {
                    key: "home".into(),
                    name: "Home".into(),
                    odds: decimal(dec!(2.10)),
                },
                CreateOutcome {
                    key: "away".into(),
                    name: "Away".into(),
                    odds: decimal(dec!(1.80)),
                },
            ],
        })
        .unwrap();
    let market = engine.open_market(market.id).unwrap();
    assert_eq!(market.status, MarketStatus::Open);

    let ticket = engine
        .place_ticket(PlaceTicket {
            bettor: "bettor1".into(),
            stake_minor: 100,
            selections: vec![PlaceSelection {
                market_id: market.id,
                outcome_id: market.outcomes[0].id,
                quoted_odds: decimal(dec!(2.10)),
                odds_version: market.odds_version,
            }],
            accept_odds_changes: false,
        })
        .unwrap();
    assert_eq!(ticket.status, BetStatus::Accepted);
    assert_eq!(ticket.potential_payout, Amount::new(210));

    engine
        .publish_result(PublishResult {
            event_id: event.id,
            home_score: 2,
            away_score: 0,
            winning_keys: vec![],
        })
        .unwrap();
    engine.settle_market(SettleMarket { market_id: market.id }).unwrap();

    let settled = engine.get_ticket(ticket.id).unwrap();
    assert_eq!(settled.status, BetStatus::Won);
    assert_eq!(settled.payout, Some(Amount::new(210)));
}

#[test]
fn rejects_ticket_when_odds_moved() {
    let engine = engine();
    let event = engine
        .create_event(CreateEvent {
            sport: Sport::Basketball,
            competition: "Demo".into(),
            home: "A".into(),
            away: "B".into(),
            start_time: Utc::now() + Duration::hours(1),
        })
        .unwrap();
    let market = engine
        .create_market(CreateMarket {
            event_id: event.id,
            kind: MarketKind::Moneyline,
            name: "Winner".into(),
            line: None,
            in_play: false,
            outcomes: vec![
                CreateOutcome {
                    key: "home".into(),
                    name: "Home".into(),
                    odds: decimal(dec!(1.90)),
                },
                CreateOutcome {
                    key: "away".into(),
                    name: "Away".into(),
                    odds: decimal(dec!(1.90)),
                },
            ],
        })
        .unwrap();
    let market = engine.open_market(market.id).unwrap();
    engine
        .update_odds(market_engine::UpdateOdds {
            market_id: market.id,
            expected_version: Some(market.odds_version),
            updates: vec![market_engine::OutcomeOddsUpdate {
                outcome_id: market.outcomes[0].id,
                odds: decimal(dec!(1.70)),
            }],
        })
        .unwrap();

    let err = engine
        .place_ticket(PlaceTicket {
            bettor: "bettor1".into(),
            stake_minor: 50,
            selections: vec![PlaceSelection {
                market_id: market.id,
                outcome_id: market.outcomes[0].id,
                quoted_odds: decimal(dec!(1.90)),
                odds_version: market.odds_version,
            }],
            accept_odds_changes: false,
        })
        .unwrap_err();
    let message = err.to_string();
    assert!(message.contains("odds") || message.contains("version"));
}
