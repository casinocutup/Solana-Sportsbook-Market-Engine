-- Persistence schema for the off-chain market engine.
-- The default runtime uses an in-memory store; apply this schema before
-- switching STORE_BACKEND to postgres.

CREATE TABLE IF NOT EXISTS events (
    id UUID PRIMARY KEY,
    sport TEXT NOT NULL,
    competition TEXT NOT NULL,
    home TEXT NOT NULL,
    away TEXT NOT NULL,
    start_time TIMESTAMPTZ NOT NULL,
    status TEXT NOT NULL,
    home_score INTEGER,
    away_score INTEGER,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS markets (
    id UUID PRIMARY KEY,
    event_id UUID NOT NULL REFERENCES events(id),
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    line NUMERIC,
    status TEXT NOT NULL,
    odds_version BIGINT NOT NULL,
    in_play BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE IF NOT EXISTS outcomes (
    id UUID PRIMARY KEY,
    market_id UUID NOT NULL REFERENCES markets(id),
    key TEXT NOT NULL,
    name TEXT NOT NULL,
    odds_scaled INTEGER NOT NULL,
    status TEXT NOT NULL,
    UNIQUE (market_id, key)
);

CREATE TABLE IF NOT EXISTS tickets (
    id UUID PRIMARY KEY,
    bettor TEXT NOT NULL,
    stake_minor BIGINT NOT NULL,
    combined_odds_scaled INTEGER NOT NULL,
    potential_payout_minor BIGINT NOT NULL,
    status TEXT NOT NULL,
    payout_minor BIGINT,
    placed_at TIMESTAMPTZ NOT NULL,
    settled_at TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS ticket_legs (
    ticket_id UUID NOT NULL REFERENCES tickets(id),
    leg_index INTEGER NOT NULL,
    event_id UUID NOT NULL REFERENCES events(id),
    market_id UUID NOT NULL REFERENCES markets(id),
    outcome_id UUID NOT NULL REFERENCES outcomes(id),
    odds_scaled INTEGER NOT NULL,
    odds_version BIGINT NOT NULL,
    status TEXT NOT NULL,
    PRIMARY KEY (ticket_id, leg_index)
);

CREATE TABLE IF NOT EXISTS engine_journal (
    id BIGSERIAL PRIMARY KEY,
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_markets_event ON markets(event_id);
CREATE INDEX IF NOT EXISTS idx_tickets_bettor ON tickets(bettor);
CREATE INDEX IF NOT EXISTS idx_tickets_status ON tickets(status);
