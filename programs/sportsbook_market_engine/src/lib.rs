use anchor_lang::prelude::*;
use anchor_spl::token::{self, Mint, Token, TokenAccount, Transfer};

declare_id!("SbkMktEng111111111111111111111111111111111");

pub const MAX_OUTCOMES: usize = 8;
pub const ODDS_SCALE: u32 = 10_000;
pub const MIN_ODDS: u32 = 10_100;
pub const MAX_ODDS: u32 = 10_000_000;

#[program]
pub mod sportsbook_market_engine {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>, fee_bps: u16, min_stake: u64, max_stake: u64) -> Result<()> {
        require!(fee_bps <= 1_000, EngineError::InvalidFee);
        require!(min_stake > 0 && min_stake <= max_stake, EngineError::InvalidStake);

        let config = &mut ctx.accounts.config;
        config.admin = ctx.accounts.admin.key();
        config.oracle = ctx.accounts.oracle.key();
        config.treasury = ctx.accounts.treasury.key();
        config.collateral_mint = ctx.accounts.collateral_mint.key();
        config.fee_bps = fee_bps;
        config.min_stake = min_stake;
        config.max_stake = max_stake;
        config.paused = false;
        config.market_count = 0;
        config.bump = ctx.bumps.config;
        config.vault_bump = ctx.bumps.vault_authority;
        Ok(())
    }

    pub fn set_paused(ctx: Context<AdminOnly>, paused: bool) -> Result<()> {
        ctx.accounts.config.paused = paused;
        Ok(())
    }

    pub fn create_market(
        ctx: Context<CreateMarket>,
        market_id: u64,
        kind: MarketKind,
        line_scaled: i32,
        outcome_count: u8,
        odds: Vec<u32>,
        close_ts: i64,
    ) -> Result<()> {
        require!(!ctx.accounts.config.paused, EngineError::Paused);
        require!(
            outcome_count as usize >= 2 && outcome_count as usize <= MAX_OUTCOMES,
            EngineError::InvalidOutcomeCount
        );
        require!(odds.len() == outcome_count as usize, EngineError::InvalidOutcomeCount);
        for price in &odds {
            require!(*price >= MIN_ODDS && *price <= MAX_ODDS, EngineError::InvalidOdds);
        }

        let market = &mut ctx.accounts.market;
        market.market_id = market_id;
        market.authority = ctx.accounts.admin.key();
        market.kind = kind;
        market.line_scaled = line_scaled;
        market.status = MarketStatus::Open;
        market.outcome_count = outcome_count;
        market.odds = [0u32; MAX_OUTCOMES];
        for (i, price) in odds.iter().enumerate() {
            market.odds[i] = *price;
        }
        market.odds_version = 1;
        market.total_stake = 0;
        market.winning_outcome = None;
        market.close_ts = close_ts;
        market.bump = ctx.bumps.market;
        market.vault_bump = ctx.bumps.market_vault_authority;

        let config = &mut ctx.accounts.config;
        config.market_count = config.market_count.saturating_add(1);

        emit!(MarketCreated {
            market: market.key(),
            market_id,
            kind,
        });
        Ok(())
    }

    pub fn update_odds(ctx: Context<TraderOnly>, odds: Vec<u32>) -> Result<()> {
        let market = &mut ctx.accounts.market;
        require!(
            matches!(market.status, MarketStatus::Open | MarketStatus::Suspended),
            EngineError::MarketNotMutable
        );
        require!(odds.len() == market.outcome_count as usize, EngineError::InvalidOutcomeCount);
        for price in &odds {
            require!(*price >= MIN_ODDS && *price <= MAX_ODDS, EngineError::InvalidOdds);
        }
        for (i, price) in odds.iter().enumerate() {
            market.odds[i] = *price;
        }
        market.odds_version = market.odds_version.saturating_add(1);
        emit!(OddsUpdated {
            market: market.key(),
            version: market.odds_version,
        });
        Ok(())
    }

    pub fn set_market_status(ctx: Context<TraderOnly>, status: MarketStatus) -> Result<()> {
        let market = &mut ctx.accounts.market;
        require!(
            matches!(
                (market.status, status),
                (MarketStatus::Open, MarketStatus::Suspended)
                    | (MarketStatus::Suspended, MarketStatus::Open)
                    | (MarketStatus::Open, MarketStatus::Closed)
                    | (MarketStatus::Suspended, MarketStatus::Closed)
            ),
            EngineError::IllegalMarketTransition
        );
        market.status = status;
        Ok(())
    }

    pub fn place_bet(
        ctx: Context<PlaceBet>,
        ticket_id: u64,
        outcome_index: u8,
        stake: u64,
        quoted_odds: u32,
        odds_version: u64,
    ) -> Result<()> {
        let config = &ctx.accounts.config;
        require!(!config.paused, EngineError::Paused);
        require!(stake >= config.min_stake && stake <= config.max_stake, EngineError::InvalidStake);

        let market = &mut ctx.accounts.market;
        require!(market.status == MarketStatus::Open, EngineError::MarketNotOpen);
        require!(
            Clock::get()?.unix_timestamp < market.close_ts,
            EngineError::MarketClosed
        );
        require!(outcome_index < market.outcome_count, EngineError::InvalidOutcome);
        require!(odds_version == market.odds_version, EngineError::OddsMoved);
        let live_odds = market.odds[outcome_index as usize];
        require!(quoted_odds == live_odds, EngineError::OddsMoved);

        let payout = gross_return(stake, live_odds)?;

        token::transfer(
            CpiContext::new(
                ctx.accounts.token_program.to_account_info(),
                Transfer {
                    from: ctx.accounts.bettor_ata.to_account_info(),
                    to: ctx.accounts.market_vault.to_account_info(),
                    authority: ctx.accounts.bettor.to_account_info(),
                },
            ),
            stake,
        )?;

        let ticket = &mut ctx.accounts.ticket;
        ticket.ticket_id = ticket_id;
        ticket.bettor = ctx.accounts.bettor.key();
        ticket.market = market.key();
        ticket.outcome_index = outcome_index;
        ticket.stake = stake;
        ticket.odds = live_odds;
        ticket.odds_version = odds_version;
        ticket.potential_payout = payout;
        ticket.status = TicketStatus::Accepted;
        ticket.payout = 0;
        ticket.placed_ts = Clock::get()?.unix_timestamp;
        ticket.bump = ctx.bumps.ticket;

        market.total_stake = market
            .total_stake
            .checked_add(stake)
            .ok_or(EngineError::MathOverflow)?;

        emit!(TicketAccepted {
            ticket: ticket.key(),
            market: market.key(),
            bettor: ticket.bettor,
            stake,
            odds: live_odds,
        });
        Ok(())
    }

    pub fn settle_market(ctx: Context<OracleOnly>, winning_outcome: u8) -> Result<()> {
        require!(
            ctx.accounts.oracle.key() == ctx.accounts.config.oracle
                || ctx.accounts.oracle.key() == ctx.accounts.config.admin,
            EngineError::Unauthorized
        );
        let market = &mut ctx.accounts.market;
        require!(
            matches!(market.status, MarketStatus::Closed | MarketStatus::Open | MarketStatus::Suspended),
            EngineError::IllegalMarketTransition
        );
        require!(winning_outcome < market.outcome_count, EngineError::InvalidOutcome);
        market.status = MarketStatus::Settled;
        market.winning_outcome = Some(winning_outcome);
        emit!(MarketSettled {
            market: market.key(),
            winning_outcome,
        });
        Ok(())
    }

    pub fn void_market(ctx: Context<OracleOnly>) -> Result<()> {
        require!(
            ctx.accounts.oracle.key() == ctx.accounts.config.oracle
                || ctx.accounts.oracle.key() == ctx.accounts.config.admin,
            EngineError::Unauthorized
        );
        let market = &mut ctx.accounts.market;
        require!(market.status != MarketStatus::Settled, EngineError::IllegalMarketTransition);
        market.status = MarketStatus::Voided;
        market.winning_outcome = None;
        emit!(MarketVoided {
            market: market.key(),
        });
        Ok(())
    }

    pub fn claim(ctx: Context<Claim>) -> Result<()> {
        let market = &ctx.accounts.market;
        let ticket = &mut ctx.accounts.ticket;
        require!(ticket.status == TicketStatus::Accepted, EngineError::TicketAlreadyFinal);
        require!(ticket.bettor == ctx.accounts.bettor.key(), EngineError::Unauthorized);
        require!(ticket.market == market.key(), EngineError::InvalidMarket);

        let payout = match market.status {
            MarketStatus::Settled => {
                let winner = market.winning_outcome.ok_or(EngineError::MissingResult)?;
                if ticket.outcome_index == winner {
                    ticket.status = TicketStatus::Won;
                    ticket.potential_payout
                } else {
                    ticket.status = TicketStatus::Lost;
                    0
                }
            }
            MarketStatus::Voided => {
                ticket.status = TicketStatus::Voided;
                ticket.stake
            }
            _ => return err!(EngineError::MarketNotFinal),
        };

        ticket.payout = payout;
        if payout > 0 {
            let market_key = market.key();
            let seeds: &[&[u8]] = &[b"market_vault", market_key.as_ref(), &[market.vault_bump]];
            token::transfer(
                CpiContext::new_with_signer(
                    ctx.accounts.token_program.to_account_info(),
                    Transfer {
                        from: ctx.accounts.market_vault.to_account_info(),
                        to: ctx.accounts.bettor_ata.to_account_info(),
                        authority: ctx.accounts.market_vault_authority.to_account_info(),
                    },
                    &[seeds],
                ),
                payout,
            )?;
        }

        emit!(TicketClaimed {
            ticket: ticket.key(),
            payout,
            status: ticket.status,
        });
        Ok(())
    }
}

fn gross_return(stake: u64, odds_scaled: u32) -> Result<u64> {
    let product = (stake as u128)
        .checked_mul(odds_scaled as u128)
        .ok_or(EngineError::MathOverflow)?;
    let payout = product
        .checked_div(ODDS_SCALE as u128)
        .ok_or(EngineError::MathOverflow)?;
    u64::try_from(payout).map_err(|_| EngineError::MathOverflow.into())
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    /// CHECK: oracle authority stored on config
    pub oracle: UncheckedAccount<'info>,
    /// CHECK: treasury wallet
    pub treasury: UncheckedAccount<'info>,
    pub collateral_mint: Account<'info, Mint>,
    #[account(
        init,
        payer = admin,
        space = 8 + GlobalConfig::INIT_SPACE,
        seeds = [b"config"],
        bump
    )]
    pub config: Account<'info, GlobalConfig>,
    /// CHECK: PDA vault authority
    #[account(seeds = [b"vault_authority"], bump)]
    pub vault_authority: UncheckedAccount<'info>,
    #[account(
        init,
        payer = admin,
        seeds = [b"vault", collateral_mint.key().as_ref()],
        bump,
        token::mint = collateral_mint,
        token::authority = vault_authority
    )]
    pub vault: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
pub struct AdminOnly<'info> {
    pub admin: Signer<'info>,
    #[account(mut, seeds = [b"config"], bump = config.bump, has_one = admin)]
    pub config: Account<'info, GlobalConfig>,
}

#[derive(Accounts)]
#[instruction(market_id: u64)]
pub struct CreateMarket<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(mut, seeds = [b"config"], bump = config.bump, has_one = admin, has_one = collateral_mint)]
    pub config: Account<'info, GlobalConfig>,
    pub collateral_mint: Account<'info, Mint>,
    #[account(
        init,
        payer = admin,
        space = 8 + Market::INIT_SPACE,
        seeds = [b"market", market_id.to_le_bytes().as_ref()],
        bump
    )]
    pub market: Account<'info, Market>,
    /// CHECK: PDA authority for the market vault
    #[account(seeds = [b"market_vault", market.key().as_ref()], bump)]
    pub market_vault_authority: UncheckedAccount<'info>,
    #[account(
        init,
        payer = admin,
        seeds = [b"market_vault_ata", market.key().as_ref()],
        bump,
        token::mint = collateral_mint,
        token::authority = market_vault_authority
    )]
    pub market_vault: Account<'info, TokenAccount>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

#[derive(Accounts)]
pub struct TraderOnly<'info> {
    pub admin: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump, has_one = admin)]
    pub config: Account<'info, GlobalConfig>,
    #[account(mut)]
    pub market: Account<'info, Market>,
}

#[derive(Accounts)]
pub struct OracleOnly<'info> {
    pub oracle: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, GlobalConfig>,
    #[account(mut)]
    pub market: Account<'info, Market>,
}

impl<'info> OracleOnly<'info> {
    // has_one cannot express admin-or-oracle; the handler checks via constraint below.
}

#[derive(Accounts)]
#[instruction(ticket_id: u64)]
pub struct PlaceBet<'info> {
    #[account(mut)]
    pub bettor: Signer<'info>,
    #[account(seeds = [b"config"], bump = config.bump)]
    pub config: Account<'info, GlobalConfig>,
    #[account(mut)]
    pub market: Account<'info, Market>,
    #[account(
        mut,
        seeds = [b"market_vault_ata", market.key().as_ref()],
        bump
    )]
    pub market_vault: Account<'info, TokenAccount>,
    #[account(
        mut,
        constraint = bettor_ata.owner == bettor.key() @ EngineError::Unauthorized,
        constraint = bettor_ata.mint == config.collateral_mint @ EngineError::InvalidMint
    )]
    pub bettor_ata: Account<'info, TokenAccount>,
    #[account(
        init,
        payer = bettor,
        space = 8 + Ticket::INIT_SPACE,
        seeds = [b"ticket", bettor.key().as_ref(), ticket_id.to_le_bytes().as_ref()],
        bump
    )]
    pub ticket: Account<'info, Ticket>,
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct Claim<'info> {
    pub bettor: Signer<'info>,
    #[account(mut)]
    pub market: Account<'info, Market>,
    /// CHECK: PDA authority
    #[account(seeds = [b"market_vault", market.key().as_ref()], bump = market.vault_bump)]
    pub market_vault_authority: UncheckedAccount<'info>,
    #[account(
        mut,
        seeds = [b"market_vault_ata", market.key().as_ref()],
        bump
    )]
    pub market_vault: Account<'info, TokenAccount>,
    #[account(
        mut,
        constraint = bettor_ata.owner == bettor.key() @ EngineError::Unauthorized
    )]
    pub bettor_ata: Account<'info, TokenAccount>,
    #[account(
        mut,
        seeds = [b"ticket", bettor.key().as_ref(), ticket.ticket_id.to_le_bytes().as_ref()],
        bump = ticket.bump,
        has_one = bettor,
        has_one = market
    )]
    pub ticket: Account<'info, Ticket>,
    pub token_program: Program<'info, Token>,
}

#[account]
#[derive(InitSpace)]
pub struct GlobalConfig {
    pub admin: Pubkey,
    pub oracle: Pubkey,
    pub treasury: Pubkey,
    pub collateral_mint: Pubkey,
    pub fee_bps: u16,
    pub min_stake: u64,
    pub max_stake: u64,
    pub paused: bool,
    pub market_count: u64,
    pub bump: u8,
    pub vault_bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Market {
    pub market_id: u64,
    pub authority: Pubkey,
    pub kind: MarketKind,
    pub line_scaled: i32,
    pub status: MarketStatus,
    pub outcome_count: u8,
    pub odds: [u32; MAX_OUTCOMES],
    pub odds_version: u64,
    pub total_stake: u64,
    pub winning_outcome: Option<u8>,
    pub close_ts: i64,
    pub bump: u8,
    pub vault_bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Ticket {
    pub ticket_id: u64,
    pub bettor: Pubkey,
    pub market: Pubkey,
    pub outcome_index: u8,
    pub stake: u64,
    pub odds: u32,
    pub odds_version: u64,
    pub potential_payout: u64,
    pub status: TicketStatus,
    pub payout: u64,
    pub placed_ts: i64,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, InitSpace)]
pub enum MarketKind {
    Moneyline,
    Spread,
    Total,
    Prop,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, InitSpace)]
pub enum MarketStatus {
    Open,
    Suspended,
    Closed,
    Settled,
    Voided,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, InitSpace)]
pub enum TicketStatus {
    Accepted,
    Won,
    Lost,
    Voided,
    CashedOut,
}

#[event]
pub struct MarketCreated {
    pub market: Pubkey,
    pub market_id: u64,
    pub kind: MarketKind,
}

#[event]
pub struct OddsUpdated {
    pub market: Pubkey,
    pub version: u64,
}

#[event]
pub struct TicketAccepted {
    pub ticket: Pubkey,
    pub market: Pubkey,
    pub bettor: Pubkey,
    pub stake: u64,
    pub odds: u32,
}

#[event]
pub struct MarketSettled {
    pub market: Pubkey,
    pub winning_outcome: u8,
}

#[event]
pub struct MarketVoided {
    pub market: Pubkey,
}

#[event]
pub struct TicketClaimed {
    pub ticket: Pubkey,
    pub payout: u64,
    pub status: TicketStatus,
}

#[error_code]
pub enum EngineError {
    #[msg("program is paused")]
    Paused,
    #[msg("invalid fee")]
    InvalidFee,
    #[msg("invalid stake")]
    InvalidStake,
    #[msg("invalid odds")]
    InvalidOdds,
    #[msg("invalid outcome count")]
    InvalidOutcomeCount,
    #[msg("invalid outcome")]
    InvalidOutcome,
    #[msg("market is not open")]
    MarketNotOpen,
    #[msg("market is closed")]
    MarketClosed,
    #[msg("market cannot be mutated")]
    MarketNotMutable,
    #[msg("illegal market transition")]
    IllegalMarketTransition,
    #[msg("odds have moved")]
    OddsMoved,
    #[msg("math overflow")]
    MathOverflow,
    #[msg("ticket already final")]
    TicketAlreadyFinal,
    #[msg("unauthorized")]
    Unauthorized,
    #[msg("invalid mint")]
    InvalidMint,
    #[msg("invalid market")]
    InvalidMarket,
    #[msg("market is not final")]
    MarketNotFinal,
    #[msg("missing result")]
    MissingResult,
}
