import type {
  CashoutRequest,
  CreateEventRequest,
  CreateMarketRequest,
  PlaceTicketRequest,
  PublishResultRequest,
} from "./types";

export interface ClientOptions {
  baseUrl: string;
  operatorKey?: string;
  oracleKey?: string;
  fetchImpl?: typeof fetch;
}

export class MarketEngineClient {
  private readonly baseUrl: string;
  private readonly operatorKey?: string;
  private readonly oracleKey?: string;
  private readonly fetchImpl: typeof fetch;

  constructor(options: ClientOptions) {
    this.baseUrl = options.baseUrl.replace(/\/$/, "");
    this.operatorKey = options.operatorKey;
    this.oracleKey = options.oracleKey;
    this.fetchImpl = options.fetchImpl ?? fetch;
  }

  health() {
    return this.request("GET", "/health");
  }

  listEvents() {
    return this.request("GET", "/v1/events");
  }

  createEvent(body: CreateEventRequest) {
    return this.request("POST", "/v1/events", body, this.operatorKey);
  }

  publishResult(eventId: string, body: PublishResultRequest) {
    return this.request("POST", `/v1/events/${eventId}/result`, {
      event_id: eventId,
      winning_keys: [],
      ...body,
    }, this.oracleKey ?? this.operatorKey);
  }

  listMarkets(eventId?: string) {
    const query = eventId ? `?event_id=${encodeURIComponent(eventId)}` : "";
    return this.request("GET", `/v1/markets${query}`);
  }

  createMarket(body: CreateMarketRequest) {
    return this.request("POST", "/v1/markets", body, this.operatorKey);
  }

  openMarket(marketId: string) {
    return this.request("POST", `/v1/markets/${marketId}/open`, {}, this.operatorKey);
  }

  suspendMarket(marketId: string, reason = "sdk suspend") {
    return this.request("POST", `/v1/markets/${marketId}/suspend`, { reason }, this.operatorKey);
  }

  resumeMarket(marketId: string) {
    return this.request("POST", `/v1/markets/${marketId}/resume`, {}, this.operatorKey);
  }

  closeMarket(marketId: string) {
    return this.request("POST", `/v1/markets/${marketId}/close`, {}, this.operatorKey);
  }

  settleMarket(marketId: string) {
    return this.request(
      "POST",
      `/v1/markets/${marketId}/settle`,
      {},
      this.oracleKey ?? this.operatorKey,
    );
  }

  voidMarket(marketId: string, reason = "sdk void") {
    return this.request("POST", `/v1/markets/${marketId}/void`, { reason }, this.operatorKey);
  }

  placeTicket(body: PlaceTicketRequest) {
    return this.request("POST", "/v1/tickets", body);
  }

  getTicket(ticketId: string) {
    return this.request("GET", `/v1/tickets/${ticketId}`);
  }

  quoteCashout(ticketId: string) {
    return this.request("GET", `/v1/tickets/${ticketId}/cashout/quote`);
  }

  cashout(ticketId: string, body: CashoutRequest) {
    return this.request("POST", `/v1/tickets/${ticketId}/cashout`, {
      ticket_id: ticketId,
      ...body,
    });
  }

  private async request(method: string, path: string, body?: unknown, apiKey?: string) {
    const headers: Record<string, string> = { accept: "application/json" };
    if (body !== undefined) {
      headers["content-type"] = "application/json";
    }
    if (apiKey) {
      headers["x-api-key"] = apiKey;
    }

    const response = await this.fetchImpl(`${this.baseUrl}${path}`, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
    });

    const payload = await response.json().catch(() => ({}));
    if (!response.ok) {
      const message = typeof payload?.error === "string" ? payload.error : response.statusText;
      throw new Error(`market engine ${response.status}: ${message}`);
    }
    return payload;
  }
}
