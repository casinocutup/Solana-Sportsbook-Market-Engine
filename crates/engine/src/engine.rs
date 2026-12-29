use crate::cashout::quote_cashout;
use crate::commands::{
    CashoutRequest, CreateEvent, CreateMarket, PlaceTicket, PublishResult, SettleMarket, UpdateOdds,
    VoidMarket,
};
use crate::error::{EngineError, EngineResult};
use crate::events::EngineEvent;
use crate::store::MemoryStore;
use chrono::Utc;
use market_domain::lifecycle::{
    apply_bet_transition, apply_market_transition, BetTransition, MarketTransition,
};
use market_domain::odds::combine_parlay;
use market_domain::settlement::{reduce_parlay, settle_selection, MarketResult, Scoreline, Settlement};
use market_domain::{
    Amount, BetLeg, BetStatus, BetTicket, CashoutQuote, EventId, EventStatus, Market, MarketId,
    MarketKind, MarketStatus, Outcome, OutcomeId, OutcomeStatus, RiskLimits, SelectionGrade,
    SportEvent, Stake, TicketId,
};
use tracing::{info, warn};

#[derive(Clone)]
pub struct MarketEngine {
    store: MemoryStore,
}

impl MarketEngine {
    pub fn new(limits: RiskLimits) -> Self {
        Self {
            store: MemoryStore::new(limits),
        }
    }

    pub fn with_store(store: MemoryStore) -> Self {
        Self { store }
    }

    pub fn store(&self) -> &MemoryStore {
        &self.store
    }

    pub fn create_event(&self, cmd: CreateEvent) -> EngineResult<SportEvent> {
        if cmd.home.trim().is_empty() || cmd.away.trim().is_empty() {
            return Err(EngineError::Invalid("home and away names are required".into()));
        }
        let event = SportEvent {
            id: EventId::new(),
            sport: cmd.sport,
            competition: cmd.competition,
            home: cmd.home,
            away: cmd.away,
            start_time: cmd.start_time,
            status: EventStatus::Scheduled,
            home_score: None,
            away_score: None,
        };
        let mut snap = self.store.write();
        snap.events.insert(event.id, event.clone());
        snap.journal.push(EngineEvent::EventCreated {
            event_id: event.id,
            at: Utc::now(),
        });
        info!(event_id = %event.id, "event created");
        Ok(event)
    }

    pub fn create_market(&self, cmd: CreateMarket) -> EngineResult<Market> {
        if cmd.outcomes.len() < 2 {
            return Err(EngineError::Invalid(
                "a market requires at least two outcomes".into(),
            ));
        }
        validate_kind_shape(cmd.kind, cmd.line, cmd.outcomes.len())?;

        let mut snap = self.store.write();
        let event = snap
            .events
            .get(&cmd.event_id)
            .ok_or_else(|| EngineError::EventNotFound(cmd.event_id.to_string()))?;
        if matches!(
            event.status,
            EventStatus::Ended | EventStatus::Cancelled | EventStatus::Postponed
        ) {
            return Err(EngineError::EventClosed(format!("{:?}", event.status)));
        }

        let mut keys = std::collections::HashSet::new();
        let mut outcomes = Vec::with_capacity(cmd.outcomes.len());
        for outcome in cmd.outcomes {
            if !keys.insert(outcome.key.clone()) {
                return Err(EngineError::Duplicate(format!("outcome key {}", outcome.key)));
            }
            outcomes.push(Outcome {
                id: OutcomeId::new(),
                key: outcome.key,
                name: outcome.name,
                odds: outcome.odds.to_price()?,
                status: OutcomeStatus::Active,
            });
        }

        let now = Utc::now();
        let market = Market {
            id: MarketId::new(),
            event_id: cmd.event_id,
            kind: cmd.kind,
            name: cmd.name,
            line: cmd.line,
            status: MarketStatus::Draft,
            outcomes,
            odds_version: 1,
            in_play: cmd.in_play,
            created_at: now,
            updated_at: now,
        };
        snap.markets.insert(market.id, market.clone());
        Ok(market)
    }

    pub fn open_market(&self, market_id: MarketId) -> EngineResult<Market> {
        self.transition_market(market_id, MarketTransition::Open, None)
    }

    pub fn suspend_market(&self, market_id: MarketId, reason: impl Into<String>) -> EngineResult<Market> {
        self.transition_market(market_id, MarketTransition::Suspend, Some(reason.into()))
    }

    pub fn resume_market(&self, market_id: MarketId) -> EngineResult<Market> {
        self.transition_market(market_id, MarketTransition::Resume, None)
    }

    pub fn close_market(&self, market_id: MarketId) -> EngineResult<Market> {
        self.transition_market(market_id, MarketTransition::Close, None)
    }

    pub fn update_odds(&self, cmd: UpdateOdds) -> EngineResult<Market> {
        let mut snap = self.store.write();
        let market = snap
            .markets
            .get_mut(&cmd.market_id)
            .ok_or_else(|| EngineError::MarketNotFound(cmd.market_id.to_string()))?;
        if !matches!(market.status, MarketStatus::Open | MarketStatus::Suspended | MarketStatus::Draft)
        {
            return Err(EngineError::Invalid(
                "odds can only be updated before the market is closed".into(),
            ));
        }
        if let Some(expected) = cmd.expected_version {
            if expected != market.odds_version {
                return Err(EngineError::OddsVersionMismatch {
                    expected,
                    got: market.odds_version,
                });
            }
        }
        for update in cmd.updates {
            let outcome = market
                .outcome_mut(update.outcome_id)
                .ok_or_else(|| EngineError::OutcomeNotFound(update.outcome_id.to_string()))?;
            outcome.odds = update.odds.to_price()?;
        }
        market.odds_version = market.odds_version.saturating_add(1);
        market.updated_at = Utc::now();
        let cloned = market.clone();
        snap.journal.push(EngineEvent::OddsUpdated {
            market_id: cloned.id,
            version: cloned.odds_version,
            at: cloned.updated_at,
        });
        Ok(cloned)
    }

    pub fn place_ticket(&self, cmd: PlaceTicket) -> EngineResult<BetTicket> {
        if cmd.bettor.trim().is_empty() {
            return Err(EngineError::Invalid("bettor is required".into()));
        }
        if cmd.selections.is_empty() {
            return Err(EngineError::Invalid("ticket requires at least one selection".into()));
        }

        let stake = Stake::new(Amount::new(cmd.stake_minor))?;
        let mut snap = self.store.write();
        snap.limits.validate_stake(stake)?;

        let mut legs = Vec::new();
        let mut prices = Vec::new();
        let mut event_ids = std::collections::HashSet::new();

        for selection in &cmd.selections {
            let market = snap
                .markets
                .get(&selection.market_id)
                .ok_or_else(|| EngineError::MarketNotFound(selection.market_id.to_string()))?
                .clone();
            if !market.is_bettable() {
                return Err(market_domain::DomainError::MarketNotOpen.into());
            }
            if selection.odds_version != market.odds_version && !cmd.accept_odds_changes {
                return Err(EngineError::OddsVersionMismatch {
                    expected: selection.odds_version,
                    got: market.odds_version,
                });
            }
            let outcome = market
                .outcome(selection.outcome_id)
                .ok_or_else(|| EngineError::OutcomeNotFound(selection.outcome_id.to_string()))?;
            if outcome.status != OutcomeStatus::Active {
                return Err(EngineError::Invalid("outcome is not active".into()));
            }
            let quoted = selection.quoted_odds.to_price()?;
            if quoted != outcome.odds && !cmd.accept_odds_changes {
                return Err(market_domain::DomainError::OddsMoved {
                    quoted: quoted.to_string(),
                    current: outcome.odds.to_string(),
                }
                .into());
            }
            if cmd.selections.len() > 1 && !event_ids.insert(market.event_id) {
                return Err(market_domain::DomainError::CorrelatedParlay.into());
            }

            snap.exposure.preview_accept(
                market.id,
                outcome.id,
                stake,
                outcome.odds,
                &snap.limits,
            )?;

            prices.push(outcome.odds);
            legs.push(BetLeg {
                selection: market_domain::BetSelection {
                    event_id: market.event_id,
                    market_id: market.id,
                    outcome_id: outcome.id,
                    odds: outcome.odds,
                    odds_version: market.odds_version,
                },
                status: BetStatus::Pending,
            });
        }

        let combined = if prices.len() == 1 {
            prices[0]
        } else {
            combine_parlay(&prices)?
        };
        let potential = combined.gross_return(stake)?;
        snap.limits.validate_payout(potential)?;

        for leg in &legs {
            snap.exposure.accept(
                leg.selection.market_id,
                leg.selection.outcome_id,
                stake,
                if legs.len() == 1 {
                    combined
                } else {
                    leg.selection.odds
                },
                &snap.limits,
            )?;
        }

        let now = Utc::now();
        let ticket_id = TicketId::new();
        for leg in &mut legs {
            leg.status = apply_bet_transition(BetStatus::Pending, BetTransition::Accept)?;
        }
        let ticket = BetTicket {
            id: ticket_id,
            bettor: cmd.bettor,
            stake,
            combined_odds: combined,
            potential_payout: potential,
            legs,
            status: BetStatus::Accepted,
            placed_at: now,
            settled_at: None,
            payout: None,
        };
        snap.tickets.insert(ticket.id, ticket.clone());
        snap.journal.push(EngineEvent::TicketAccepted {
            ticket_id: ticket.id,
            bet_id: market_domain::BetId::new(),
            at: now,
        });
        info!(ticket_id = %ticket.id, "ticket accepted");
        Ok(ticket)
    }

    pub fn publish_result(&self, cmd: PublishResult) -> EngineResult<SportEvent> {
        let mut snap = self.store.write();
        let event = snap
            .events
            .get_mut(&cmd.event_id)
            .ok_or_else(|| EngineError::EventNotFound(cmd.event_id.to_string()))?;
        event.home_score = Some(cmd.home_score);
        event.away_score = Some(cmd.away_score);
        event.status = EventStatus::Ended;
        let cloned = event.clone();
        snap.results.insert(
            cmd.event_id,
            MarketResult {
                score: Some(Scoreline {
                    home: cmd.home_score,
                    away: cmd.away_score,
                }),
                winning_keys: cmd.winning_keys,
                voided: false,
            },
        );
        Ok(cloned)
    }

    pub fn settle_market(&self, cmd: SettleMarket) -> EngineResult<Market> {
        let mut snap = self.store.write();
        let market = snap
            .markets
            .get(&cmd.market_id)
            .ok_or_else(|| EngineError::MarketNotFound(cmd.market_id.to_string()))?
            .clone();
        if market.status == MarketStatus::Settled {
            return Err(market_domain::DomainError::MarketAlreadyFinal.into());
        }
        if matches!(market.status, MarketStatus::Open | MarketStatus::Suspended) {
            // Auto-close before settlement so late bets cannot land.
            let closed = apply_market_transition(market.status, MarketTransition::Close)?;
            if let Some(m) = snap.markets.get_mut(&cmd.market_id) {
                m.status = closed;
            }
        }
        let result = snap
            .results
            .get(&market.event_id)
            .cloned()
            .ok_or(market_domain::DomainError::MissingResult)?;

        let mut graded_market = market.clone();
        for outcome in &mut graded_market.outcomes {
            let grade = settle_selection(&graded_market, outcome.id, &result)?;
            outcome.status = match grade {
                SelectionGrade::Win | SelectionGrade::HalfWin => OutcomeStatus::Winner,
                SelectionGrade::Loss | SelectionGrade::HalfLoss => OutcomeStatus::Loser,
                SelectionGrade::Push => OutcomeStatus::Push,
                SelectionGrade::Void => OutcomeStatus::Void,
            };
        }
        graded_market.status = MarketStatus::Settled;
        graded_market.updated_at = Utc::now();
        snap.markets.insert(graded_market.id, graded_market.clone());

        self.grade_tickets_locked(&mut snap, graded_market.id, &result)?;
        snap.journal.push(EngineEvent::MarketSettled {
            market_id: graded_market.id,
            at: Utc::now(),
        });
        info!(market_id = %graded_market.id, "market settled");
        Ok(graded_market)
    }

    pub fn void_market(&self, cmd: VoidMarket) -> EngineResult<Market> {
        let mut snap = self.store.write();
        let market = snap
            .markets
            .get_mut(&cmd.market_id)
            .ok_or_else(|| EngineError::MarketNotFound(cmd.market_id.to_string()))?;
        market.status = apply_market_transition(market.status, MarketTransition::Void)?;
        market.updated_at = Utc::now();
        for outcome in &mut market.outcomes {
            outcome.status = OutcomeStatus::Void;
        }
        let cloned = market.clone();
        let result = MarketResult {
            score: None,
            winning_keys: vec![],
            voided: true,
        };
        self.grade_tickets_locked(&mut snap, cloned.id, &result)?;
        snap.journal.push(EngineEvent::MarketVoided {
            market_id: cloned.id,
            reason: cmd.reason,
            at: Utc::now(),
        });
        warn!(market_id = %cloned.id, "market voided");
        Ok(cloned)
    }

    pub fn quote_ticket_cashout(&self, ticket_id: TicketId) -> EngineResult<CashoutQuote> {
        let snap = self.store.read();
        let ticket = snap
            .tickets
            .get(&ticket_id)
            .ok_or_else(|| EngineError::TicketNotFound(ticket_id.to_string()))?;
        let markets = |id| snap.markets.get(&id).cloned();
        Ok(quote_cashout(ticket, &markets, snap.limits.cashout_margin_bps)?)
    }

    pub fn cashout(&self, cmd: CashoutRequest) -> EngineResult<BetTicket> {
        let mut snap = self.store.write();
        let ticket = snap
            .tickets
            .get(&cmd.ticket_id)
            .ok_or_else(|| EngineError::TicketNotFound(cmd.ticket_id.to_string()))?
            .clone();
        if ticket.bettor != cmd.bettor {
            return Err(EngineError::Unauthorized);
        }
        let quote = {
            let markets = |id| snap.markets.get(&id).cloned();
            quote_cashout(&ticket, &markets, snap.limits.cashout_margin_bps)?
        };
        if quote.expires_at < Utc::now() {
            return Err(EngineError::QuoteExpired);
        }
        if let Some(min) = cmd.min_offer_minor {
            if quote.offer.as_u64() < min {
                return Err(EngineError::Invalid("cashout offer below requested minimum".into()));
            }
        }

        for leg in &ticket.legs {
            if leg.status == BetStatus::Accepted {
                snap.exposure.release(
                    leg.selection.market_id,
                    leg.selection.outcome_id,
                    ticket.stake,
                    if ticket.legs.len() == 1 {
                        ticket.combined_odds
                    } else {
                        leg.selection.odds
                    },
                )?;
            }
        }

        let stored = snap.tickets.get_mut(&cmd.ticket_id).unwrap();
        stored.status = apply_bet_transition(stored.status, BetTransition::Cashout)?;
        stored.payout = Some(quote.offer);
        stored.settled_at = Some(Utc::now());
        for leg in &mut stored.legs {
            if leg.status == BetStatus::Accepted {
                leg.status = BetStatus::CashedOut;
            }
        }
        let cloned = stored.clone();
        snap.journal.push(EngineEvent::TicketCashedOut {
            ticket_id: cloned.id,
            offer: quote.offer.as_u64(),
            at: Utc::now(),
        });
        Ok(cloned)
    }

    pub fn get_event(&self, id: EventId) -> EngineResult<SportEvent> {
        self.store
            .read()
            .events
            .get(&id)
            .cloned()
            .ok_or_else(|| EngineError::EventNotFound(id.to_string()))
    }

    pub fn get_market(&self, id: MarketId) -> EngineResult<Market> {
        self.store
            .read()
            .markets
            .get(&id)
            .cloned()
            .ok_or_else(|| EngineError::MarketNotFound(id.to_string()))
    }

    pub fn get_ticket(&self, id: TicketId) -> EngineResult<BetTicket> {
        self.store
            .read()
            .tickets
            .get(&id)
            .cloned()
            .ok_or_else(|| EngineError::TicketNotFound(id.to_string()))
    }

    pub fn list_markets(&self, event_id: Option<EventId>) -> Vec<Market> {
        self.store
            .read()
            .markets
            .values()
            .filter(|m| event_id.map(|id| m.event_id == id).unwrap_or(true))
            .cloned()
            .collect()
    }

    pub fn list_events(&self) -> Vec<SportEvent> {
        self.store.read().events.values().cloned().collect()
    }

    pub fn list_tickets(&self, bettor: Option<&str>) -> Vec<BetTicket> {
        self.store
            .read()
            .tickets
            .values()
            .filter(|t| bettor.map(|b| t.bettor == b).unwrap_or(true))
            .cloned()
            .collect()
    }

    fn transition_market(
        &self,
        market_id: MarketId,
        transition: MarketTransition,
        reason: Option<String>,
    ) -> EngineResult<Market> {
        let mut snap = self.store.write();
        let market = snap
            .markets
            .get_mut(&market_id)
            .ok_or_else(|| EngineError::MarketNotFound(market_id.to_string()))?;
        market.status = apply_market_transition(market.status, transition)?;
        market.updated_at = Utc::now();
        let cloned = market.clone();
        match cloned.status {
            MarketStatus::Open => snap.journal.push(EngineEvent::MarketOpened {
                market_id,
                at: cloned.updated_at,
            }),
            MarketStatus::Suspended => snap.journal.push(EngineEvent::MarketSuspended {
                market_id,
                reason: reason.unwrap_or_else(|| "trader suspend".into()),
                at: cloned.updated_at,
            }),
            _ => {}
        }
        Ok(cloned)
    }

    fn grade_tickets_locked(
        &self,
        snap: &mut crate::store::EngineSnapshot,
        market_id: MarketId,
        result: &MarketResult,
    ) -> EngineResult<()> {
        let market = snap
            .markets
            .get(&market_id)
            .cloned()
            .ok_or_else(|| EngineError::MarketNotFound(market_id.to_string()))?;

        let ticket_ids: Vec<TicketId> = snap
            .tickets
            .values()
            .filter(|t| {
                t.status == BetStatus::Accepted
                    && t.legs.iter().any(|l| l.selection.market_id == market_id)
            })
            .map(|t| t.id)
            .collect();

        for ticket_id in ticket_ids {
            let ticket = snap.tickets.get(&ticket_id).cloned().unwrap();
            let mut legs = ticket.legs.clone();
            for leg in &mut legs {
                if leg.selection.market_id != market_id || leg.status != BetStatus::Accepted {
                    continue;
                }
                let grade = settle_selection(&market, leg.selection.outcome_id, result)?;
                leg.status = apply_bet_transition(leg.status, grade.to_transition())?;
                snap.exposure.release(
                    leg.selection.market_id,
                    leg.selection.outcome_id,
                    ticket.stake,
                    if ticket.legs.len() == 1 {
                        ticket.combined_odds
                    } else {
                        leg.selection.odds
                    },
                )?;
            }

            let all_final = legs.iter().all(|l| {
                matches!(
                    l.status,
                    BetStatus::Won
                        | BetStatus::Lost
                        | BetStatus::Push
                        | BetStatus::HalfWon
                        | BetStatus::HalfLost
                        | BetStatus::Voided
                        | BetStatus::CashedOut
                )
            });

            let stored = snap.tickets.get_mut(&ticket_id).unwrap();
            stored.legs = legs.clone();
            if !all_final {
                continue;
            }

            let (grade, odds) = if legs.len() == 1 {
                (status_to_grade(legs[0].status), ticket.combined_odds)
            } else {
                let grades: Vec<_> = legs.iter().map(|l| status_to_grade(l.status)).collect();
                let odds: Vec<_> = legs.iter().map(|l| l.selection.odds).collect();
                reduce_parlay(&grades, &odds)?
            };

            let settlement = Settlement::from_grade(grade, ticket.stake, odds)?;
            stored.status = apply_bet_transition(BetStatus::Accepted, grade.to_transition())?;
            stored.payout = Some(settlement.payout);
            stored.settled_at = Some(Utc::now());
            stored.combined_odds = odds;
            snap.journal.push(EngineEvent::TicketSettled {
                ticket_id,
                payout: settlement.payout.as_u64(),
                at: Utc::now(),
            });
        }
        Ok(())
    }
}

fn status_to_grade(status: BetStatus) -> SelectionGrade {
    match status {
        BetStatus::Won => SelectionGrade::Win,
        BetStatus::Lost => SelectionGrade::Loss,
        BetStatus::Push => SelectionGrade::Push,
        BetStatus::HalfWon => SelectionGrade::HalfWin,
        BetStatus::HalfLost => SelectionGrade::HalfLoss,
        BetStatus::Voided => SelectionGrade::Void,
        _ => SelectionGrade::Void,
    }
}

fn validate_kind_shape(
    kind: MarketKind,
    line: Option<rust_decimal::Decimal>,
    outcome_count: usize,
) -> EngineResult<()> {
    match kind {
        MarketKind::Spread | MarketKind::Total => {
            if line.is_none() {
                return Err(EngineError::Invalid("spread and total markets require a line".into()));
            }
            if outcome_count != 2 {
                return Err(EngineError::Invalid(
                    "spread and total markets require exactly two outcomes".into(),
                ));
            }
        }
        MarketKind::Moneyline => {
            if !(2..=3).contains(&outcome_count) {
                return Err(EngineError::Invalid(
                    "moneyline markets require two or three outcomes".into(),
                ));
            }
        }
        MarketKind::BothTeamsToScore | MarketKind::DrawNoBet => {
            if outcome_count != 2 {
                return Err(EngineError::Invalid(
                    "this market kind requires exactly two outcomes".into(),
                ));
            }
        }
        MarketKind::DoubleChance => {
            if outcome_count != 3 {
                return Err(EngineError::Invalid(
                    "double chance requires three outcomes".into(),
                ));
            }
        }
        MarketKind::PlayerProp => {}
    }
    Ok(())
}
