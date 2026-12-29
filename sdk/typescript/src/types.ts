export type Sport =
  | "soccer"
  | "basketball"
  | "tennis"
  | "american_football"
  | "baseball"
  | "ice_hockey"
  | "mma"
  | "esports"
  | "other";

export type MarketKind =
  | "moneyline"
  | "spread"
  | "total"
  | "both_teams_to_score"
  | "draw_no_bet"
  | "double_chance"
  | "player_prop";

export type OddsInput =
  | { format: "decimal"; value: string | number }
  | { format: "american"; value: number }
  | { format: "fractional"; numerator: number; denominator: number };

export interface CreateEventRequest {
  sport: Sport;
  competition: string;
  home: string;
  away: string;
  start_time: string;
}

export interface CreateOutcomeRequest {
  key: string;
  name: string;
  odds: OddsInput;
}

export interface CreateMarketRequest {
  event_id: string;
  kind: MarketKind;
  name: string;
  line?: string | number | null;
  in_play: boolean;
  outcomes: CreateOutcomeRequest[];
}

export interface PlaceSelectionRequest {
  market_id: string;
  outcome_id: string;
  quoted_odds: OddsInput;
  odds_version: number;
}

export interface PlaceTicketRequest {
  bettor: string;
  stake_minor: number;
  selections: PlaceSelectionRequest[];
  accept_odds_changes: boolean;
}

export interface PublishResultRequest {
  home_score: number;
  away_score: number;
  winning_keys?: string[];
}

export interface CashoutRequest {
  bettor: string;
  min_offer_minor?: number;
}
