/**
 * Bifolio Billing & Offline Licence Cloudflare Worker.
 *
 * Routes:
 * - GET  /health
 * - POST /api/checkout
 * - POST /api/webhook
 * - GET  /api/licence/retrieve?session_id=...
 * - GET  /api/licence/status?subscription_id=... | ?session_id=...
 * - POST /api/licence/resend
 * - GET  /claim?session_id=...
 */

import {
  TOKEN_PREFIX,
  signLicenceToken,
  verifyStripeSignature,
} from "./crypto.ts";
import type { LicenceClaims } from "./crypto.ts";
import {
  D1StorageBackend,
  KvStorageBackend,
  LicenceRepository,
  MemoryStorageBackend,
} from "./store.ts";
import type { D1Like, KvLike, LicenceRecord, StorageBackend } from "./store.ts";

export type PaidTier = "pro" | "team" | "site";

export interface PlanSpec {
  tier: PaidTier;
  annualPriceGbp: number;
  annualPricePence: number;
  seats: number;
  features: string[];
}

export const PLAN_CATALOG: Record<PaidTier, PlanSpec> = {
  pro: {
    tier: "pro",
    annualPriceGbp: 290,
    annualPricePence: 29_000,
    seats: 1,
    features: ["single_file_cli", "wasm_studio_free", "unlimited_segments", "tm", "lqa", "migration"],
  },
  team: {
    tier: "team",
    annualPriceGbp: 990,
    annualPricePence: 99_000,
    seats: 5,
    features: [
      "single_file_cli",
      "wasm_studio_free",
      "unlimited_segments",
      "tm",
      "lqa",
      "migration",
      "web_cat",
      "shared_tm",
      "review_pack",
      "github_action",
    ],
  },
  site: {
    tier: "site",
    annualPriceGbp: 3_900,
    annualPricePence: 390_000,
    seats: 50,
    features: [
      "single_file_cli",
      "wasm_studio_free",
      "unlimited_segments",
      "tm",
      "lqa",
      "migration",
      "web_cat",
      "shared_tm",
      "review_pack",
      "github_action",
      "sso_audit",
      "sdk_api",
    ],
  },
};

interface EmailAddress {
  email: string;
  name: string;
}

export interface EmailSender {
  send(message: {
    to: string;
    from: string | EmailAddress;
    replyTo?: string;
    subject: string;
    text: string;
  }): Promise<{ messageId: string }>;
}

export interface WorkerEnv {
  STRIPE_KEY?: string;
  /** Alias for STRIPE_KEY (supported for operational parity). */
  STRIPE_SECRET_KEY?: string;
  STRIPE_CONTEXT?: string;
  STRIPE_VERSION?: string;
  STRIPE_API?: string;
  STRIPE_WEBHOOK_SECRET?: string;
  ALLOW_LIVE_STRIPE?: string;
  ED25519_PRIVATE_KEY_HEX?: string;
  /** Alias for ED25519_PRIVATE_KEY_HEX (supported for operational parity). */
  BIFOLIO_ED25519_PRIVATE_KEY?: string;
  LICENCE_KEY_ID?: string;
  STRIPE_PRICE_PRO?: string;
  STRIPE_PRICE_TEAM?: string;
  STRIPE_PRICE_SITE?: string;
  /** Optional JSON map of payment_link_id or price_id -> "pro" | "team" | "site". */
  PLANS?: string;
  PUBLIC_BASE_URL?: string;
  ALLOWED_ORIGIN?: string;
  BILLING_PORTAL_URL?: string;
  /** Cloudflare Email Sending binding that sends lost keys. */
  EMAIL?: EmailSender;
  EMAIL_FROM?: string;
  EMAIL_REPLY_TO?: string;
  LICENCE_STORE?: KvLike;
  /** Workers rate-limiting binding applied per client address to the licence routes. */
  LICENCE_RATE_LIMITER?: { limit(options: { key: string }): Promise<{ success: boolean }> };
  DB?: D1Like;
  /** Optional injected storage backend for local dev/testing. */
  __memoryStore?: StorageBackend;
  /** Optional injected fetch override for unit tests. */
  __fetch?: typeof fetch;
}

function resolveStripeKey(env: WorkerEnv): string {
  return (env.STRIPE_KEY ?? env.STRIPE_SECRET_KEY ?? "").trim();
}

function resolveEd25519SeedHex(env: WorkerEnv): string {
  return (env.ED25519_PRIVATE_KEY_HEX ?? env.BIFOLIO_ED25519_PRIVATE_KEY ?? "").trim();
}

const DEFAULT_DEV_STORE = new MemoryStorageBackend();

/**
 * Guard refusing ALL live Stripe key families unless ALLOW_LIVE_STRIPE === "1".
 * Catches sk_live_, rk_live_, pk_live_, and sk_org_live_.
 */
export function isLiveStripeKey(key: string | undefined): boolean {
  return /^(sk|rk|pk|sk_org)_live_/.test(String(key ?? "").trim());
}

export function assertStripeKeyAllowed(env: WorkerEnv): void {
  const key = resolveStripeKey(env);
  if (isLiveStripeKey(key) && env.ALLOW_LIVE_STRIPE !== "1") {
    throw new HttpError(
      403,
      "Refusing live Stripe key without explicit ALLOW_LIVE_STRIPE=1 guard",
    );
  }
}

export class HttpError extends Error {
  readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

function resolveCorsOrigin(request: Request | undefined, env: WorkerEnv | undefined): string {
  const configured = (env?.ALLOWED_ORIGIN || "").trim();
  if (!configured || configured === "*") return "*";
  const allowed = configured
    .split(",")
    .map((s) => s.trim().replace(/\/+$/, ""))
    .filter(Boolean);
  if (allowed.length === 0) return "*";
  const reqOrigin = request?.headers.get("origin")?.trim().replace(/\/+$/, "");
  if (reqOrigin && allowed.includes(reqOrigin)) {
    return reqOrigin;
  }
  return allowed[0];
}

function jsonResponse(
  payload: unknown,
  status: number = 200,
  corsOrigin: string = "*",
): Response {
  const headers: Record<string, string> = {
    "content-type": "application/json; charset=utf-8",
    "cache-control": "no-store",
    "access-control-allow-origin": corsOrigin,
    "access-control-allow-methods": "GET, POST, OPTIONS",
    "access-control-allow-headers": "content-type, stripe-signature",
  };
  if (corsOrigin !== "*") {
    headers.vary = "Origin";
  }
  return new Response(JSON.stringify(payload, null, 2), { status, headers });
}

function htmlResponse(html: string, status: number = 200): Response {
  return new Response(html, {
    status,
    headers: {
      "content-type": "text/html; charset=utf-8",
      "cache-control": "no-store",
    },
  });
}

function escapeHtml(s: string): string {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function getRepository(env: WorkerEnv): LicenceRepository {
  if (env.__memoryStore) return new LicenceRepository(env.__memoryStore);
  if (env.LICENCE_STORE) return new LicenceRepository(new KvStorageBackend(env.LICENCE_STORE));
  if (env.DB) return new LicenceRepository(new D1StorageBackend(env.DB));
  return new LicenceRepository(DEFAULT_DEV_STORE);
}

function parsePaidTier(input: unknown): PaidTier | null {
  const s = String(input ?? "").trim().toLowerCase();
  if (s === "pro" || s === "team" || s === "site") return s;
  if (s === "enterprise") return "site";
  return null;
}

function parsePlansMap(env: WorkerEnv): Record<string, PaidTier> {
  const map: Record<string, PaidTier> = {};
  if (env.STRIPE_PRICE_PRO) map[env.STRIPE_PRICE_PRO] = "pro";
  if (env.STRIPE_PRICE_TEAM) map[env.STRIPE_PRICE_TEAM] = "team";
  if (env.STRIPE_PRICE_SITE) map[env.STRIPE_PRICE_SITE] = "site";
  if (env.PLANS) {
    try {
      const parsed = JSON.parse(env.PLANS) as Record<string, string>;
      for (const [k, v] of Object.entries(parsed)) {
        const tier = parsePaidTier(v);
        if (tier) map[k] = tier;
      }
    } catch {
      // Ignore malformed PLANS JSON; explicit env vars still apply.
    }
  }
  return map;
}

function resolveTierFromAmountPence(amount: unknown): PaidTier | null {
  const n = Number(amount);
  if (!Number.isFinite(n)) return null;
  if (n >= 390_000) return "site";
  if (n >= 99_000) return "team";
  if (n >= 29_000) return "pro";
  return null;
}

function resolvePriceIdForTier(tier: PaidTier, env: WorkerEnv): string | null {
  if (tier === "pro" && env.STRIPE_PRICE_PRO) return env.STRIPE_PRICE_PRO;
  if (tier === "team" && env.STRIPE_PRICE_TEAM) return env.STRIPE_PRICE_TEAM;
  if (tier === "site" && env.STRIPE_PRICE_SITE) return env.STRIPE_PRICE_SITE;
  const plans = parsePlansMap(env);
  for (const [id, mappedTier] of Object.entries(plans)) {
    if (mappedTier === tier && id.startsWith("price_")) return id;
  }
  return null;
}

async function stripeRequest<T>(
  env: WorkerEnv,
  method: "GET" | "POST",
  path: string,
  formParams?: Record<string, string>,
): Promise<T> {
  assertStripeKeyAllowed(env);
  const apiBase = (env.STRIPE_API || "https://api.stripe.com").replace(/\/+$/, "");
  const stripeKey = resolveStripeKey(env);
  if (!stripeKey) {
    throw new HttpError(500, "STRIPE_KEY is not configured");
  }

  const headers: Record<string, string> = {
    authorization: `Bearer ${stripeKey}`,
  };
  if (env.STRIPE_CONTEXT && env.STRIPE_CONTEXT.trim()) {
    headers["Stripe-Context"] = env.STRIPE_CONTEXT.trim();
    headers["Stripe-Version"] = (env.STRIPE_VERSION || "2025-08-27.basil").trim();
  } else if (env.STRIPE_VERSION && env.STRIPE_VERSION.trim()) {
    headers["Stripe-Version"] = env.STRIPE_VERSION.trim();
  }

  let body: string | undefined;
  if (method === "POST" && formParams) {
    headers["content-type"] = "application/x-www-form-urlencoded";
    const usp = new URLSearchParams();
    for (const [k, v] of Object.entries(formParams)) {
      usp.append(k, v);
    }
    body = usp.toString();
  }

  const fetchImpl = env.__fetch ?? fetch;
  const res = await fetchImpl(`${apiBase}${path}`, {
    method,
    headers,
    body,
  });

  const text = await res.text();
  let parsed: Record<string, unknown> = {};
  try {
    parsed = text ? (JSON.parse(text) as Record<string, unknown>) : {};
  } catch {
    if (!res.ok) {
      throw new HttpError(res.status, `Stripe API ${res.status}: ${text.slice(0, 300)}`);
    }
  }

  if (!res.ok) {
    const errObj = parsed.error as { message?: string } | undefined;
    const msg = errObj?.message ? String(errObj.message).slice(0, 300) : `HTTP ${res.status}`;
    throw new HttpError(res.status >= 400 && res.status < 500 ? res.status : 502, `Stripe API error: ${msg}`);
  }
  return parsed as T;
}

/**
 * Licence id derived from the checkout session id, so the webhook and the /claim redirect
 * agree on it when they race. 96 bits of SHA-256: ids cannot be walked, and two purchases
 * do not land on the same record.
 */
async function deterministicLicenceId(seedKey: string, issuedAt: Date): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(seedKey));
  const suffix = Array.from(new Uint8Array(digest).slice(0, 12), (b) =>
    b.toString(16).padStart(2, "0"),
  )
    .join("")
    .toUpperCase();
  return `BFL-${issuedAt.getUTCFullYear()}-${suffix}`;
}

function addOneYearIso(fromDate: Date): string {
  const d = new Date(fromDate.getTime());
  d.setUTCFullYear(d.getUTCFullYear() + 1);
  return d.toISOString().replace(/\.\d{3}Z$/, "Z");
}

function unixToIso(tsSec: unknown): string | null {
  const n = Number(tsSec);
  if (!Number.isFinite(n) || n <= 0) return null;
  return new Date(n * 1000).toISOString().replace(/\.\d{3}Z$/, "Z");
}

export function computeSeatsForTier(tier: PaidTier, quantity: unknown = 1): number {
  const parsed = Math.floor(Number(quantity));
  const safeQty = Number.isFinite(parsed) && parsed >= 1 ? parsed : 1;
  return tier === "team"
    ? 5 * safeQty
    : tier === "pro"
      ? safeQty
      : 50 * safeQty;
}

function parsePositiveQuantity(value: unknown): number | null {
  if (value === null || value === undefined || value === "") return null;
  const parsed = Math.floor(Number(value));
  return Number.isFinite(parsed) && parsed >= 1 ? parsed : null;
}

async function mintLicenceRecord(
  env: WorkerEnv,
  params: {
    existingLicenceId?: string;
    tier: PaidTier;
    quantity?: number;
    seatsOverride?: number;
    holderEmail: string;
    holderOrg?: string;
    stripeSessionId?: string;
    stripeSubscriptionId?: string;
    stripeCustomerId?: string;
    expiresAtIso?: string;
    status?: "active" | "past_due" | "canceled";
  },
): Promise<LicenceRecord> {
  const privateSeedHex = resolveEd25519SeedHex(env);
  if (!privateSeedHex) {
    throw new HttpError(500, "ED25519_PRIVATE_KEY_HEX is not configured");
  }
  const keyId = (env.LICENCE_KEY_ID || "dev-1").trim();
  const plan = PLAN_CATALOG[params.tier];
  const seats =
    params.seatsOverride !== undefined && Number.isFinite(params.seatsOverride) && params.seatsOverride >= 1
      ? Math.floor(params.seatsOverride)
      : computeSeatsForTier(params.tier, params.quantity ?? 1);
  const now = new Date();
  const issuedAt = now.toISOString().replace(/\.\d{3}Z$/, "Z");
  const expiresAt = params.expiresAtIso || addOneYearIso(now);
  const licenceId =
    params.existingLicenceId ||
    (await deterministicLicenceId(
      params.stripeSessionId || params.stripeSubscriptionId || `${params.holderEmail}:${issuedAt}`,
      now,
    ));

  const claims: LicenceClaims = {
    licence_id: licenceId,
    tier: plan.tier,
    holder_email: params.holderEmail.trim(),
    ...(params.holderOrg ? { holder_org: params.holderOrg.trim() } : {}),
    seats,
    issued_at: issuedAt,
    expires_at: expiresAt,
    features: [...plan.features],
    key_id: keyId,
  };

  const licenceKey = await signLicenceToken(claims, privateSeedHex, TOKEN_PREFIX);
  const status = params.status ?? "active";
  const active = status === "active";

  return {
    licence_id: licenceId,
    licence_key: licenceKey,
    claims,
    tier: plan.tier,
    status,
    active,
    revoked: status === "canceled",
    stripe_session_id: params.stripeSessionId,
    stripe_subscription_id: params.stripeSubscriptionId,
    stripe_customer_id: params.stripeCustomerId,
    holder_email: claims.holder_email,
    holder_org: claims.holder_org,
    created_at: issuedAt,
    updated_at: issuedAt,
  };
}

interface StripeSessionObj {
  id: string;
  payment_status?: string;
  status?: string;
  payment_link?: string | null;
  amount_total?: number | null;
  customer?: string | { id: string; email?: string } | null;
  customer_email?: string | null;
  customer_details?: { email?: string | null; name?: string | null } | null;
  subscription?:
    | string
    | {
        id: string;
        current_period_end?: number;
        status?: string;
        metadata?: Record<string, string>;
        items?: {
          data?: Array<{
            quantity?: number | null;
            price?: { id?: string; unit_amount?: number };
          }>;
        };
      }
    | null;
  metadata?: Record<string, string> | null;
  line_items?: {
    data?: Array<{
      quantity?: number | null;
      price?: { id?: string; unit_amount?: number };
    }>;
  };
}

function extractQuantityFromSession(session: StripeSessionObj): number | null {
  const fromLineItem = parsePositiveQuantity(session.line_items?.data?.[0]?.quantity);
  if (fromLineItem !== null) return fromLineItem;

  if (typeof session.subscription === "object" && session.subscription !== null) {
    const fromSub = parsePositiveQuantity(session.subscription.items?.data?.[0]?.quantity);
    if (fromSub !== null) return fromSub;
  }

  return parsePositiveQuantity(session.metadata?.quantity);
}

/**
 * Tier bought in this session, or null when it is not a Bifolio checkout. The Stripe account
 * sells other products, so only a configured payment link or price counts: an amount or a
 * metadata tier on its own proves nothing.
 */
function inferTierFromSession(session: StripeSessionObj, env: WorkerEnv): PaidTier | null {
  const plans = parsePlansMap(env);
  const sub = typeof session.subscription === "object" ? session.subscription : null;
  const matched = [
    session.payment_link,
    session.line_items?.data?.[0]?.price?.id,
    sub?.items?.data?.[0]?.price?.id,
  ].find((id) => id && plans[id]);
  if (!matched) return null;
  return parsePaidTier(session.metadata?.tier) ?? plans[matched];
}

function extractSessionIds(session: StripeSessionObj): {
  customerId?: string;
  subscriptionId?: string;
  expiresAtIso?: string;
  email: string;
  org?: string;
} {
  const customerId =
    typeof session.customer === "string"
      ? session.customer
      : session.customer?.id || undefined;
  const subscriptionId =
    typeof session.subscription === "string"
      ? session.subscription
      : session.subscription?.id || undefined;
  const expiresAtIso =
    typeof session.subscription === "object" && session.subscription?.current_period_end
      ? unixToIso(session.subscription.current_period_end) ?? undefined
      : undefined;
  const email =
    session.customer_details?.email ||
    session.customer_email ||
    (typeof session.customer === "object" ? session.customer?.email : undefined) ||
    session.metadata?.holder_email ||
    "customer@example.com";
  const org = session.metadata?.holder_org || session.customer_details?.name || undefined;

  return { customerId, subscriptionId, expiresAtIso, email, org };
}

async function fulfillCheckoutSession(
  env: WorkerEnv,
  repo: LicenceRepository,
  session: StripeSessionObj,
): Promise<LicenceRecord | null> {
  const paymentStatus = String(session.payment_status ?? "").toLowerCase();
  if (paymentStatus !== "paid" && paymentStatus !== "no_payment_required") {
    throw new HttpError(
      402,
      `Checkout session ${session.id} is not paid (payment_status=${paymentStatus || "unknown"})`,
    );
  }

  // Mint-once idempotency: if already fulfilled for this session, return existing record.
  const existing = await repo.findBySessionId(session.id);
  if (existing) {
    return existing;
  }

  let enrichedSession = session;
  if (!enrichedSession.line_items?.data?.length && resolveStripeKey(env)) {
    try {
      const fetched = await stripeRequest<StripeSessionObj>(
        env,
        "GET",
        `/v1/checkout/sessions/${encodeURIComponent(session.id)}?expand[]=line_items&expand[]=subscription`,
      );
      if (fetched && fetched.id) {
        enrichedSession = {
          ...session,
          ...fetched,
          line_items: fetched.line_items ?? session.line_items,
          subscription: fetched.subscription ?? session.subscription,
        };
      }
    } catch (err) {
      // Inline webhook fields are enough when they identify the plan. Otherwise fail, so
      // Stripe retries, rather than guess what was bought.
      if (!inferTierFromSession(session, env)) throw err;
    }
  }

  const tier = inferTierFromSession(enrichedSession, env);
  if (!tier) return null;

  const { customerId, subscriptionId, expiresAtIso, email, org } =
    extractSessionIds(enrichedSession);
  let resolvedExpires = expiresAtIso;
  let resolvedQuantity = extractQuantityFromSession(enrichedSession);

  if ((!resolvedExpires || resolvedQuantity === null) && subscriptionId && resolveStripeKey(env)) {
    try {
      const sub = await stripeRequest<StripeSubscriptionObj>(
        env,
        "GET",
        `/v1/subscriptions/${encodeURIComponent(subscriptionId)}`,
      );
      if (!resolvedExpires) {
        resolvedExpires = unixToIso(sub.current_period_end) ?? undefined;
      }
      if (resolvedQuantity === null) {
        resolvedQuantity = extractQuantityFromSubscription(sub);
      }
    } catch {
      // Fall back to 1-year expiry / default quantity when subscription lookup is unavailable.
    }
  }

  const record = await mintLicenceRecord(env, {
    tier,
    quantity: resolvedQuantity ?? 1,
    holderEmail: email,
    holderOrg: org,
    stripeSessionId: enrichedSession.id,
    stripeSubscriptionId: subscriptionId,
    stripeCustomerId: customerId,
    expiresAtIso: resolvedExpires,
    status: "active",
  });
  await repo.saveRecord(record);
  return record;
}

interface StripeSubscriptionObj {
  id: string;
  customer?: string | { id: string } | null;
  status?: string;
  current_period_end?: number;
  metadata?: Record<string, string> | null;
  items?: {
    data?: Array<{
      quantity?: number | null;
      price?: { id?: string; unit_amount?: number };
    }>;
  };
}

function extractQuantityFromSubscription(sub: StripeSubscriptionObj): number | null {
  return parsePositiveQuantity(sub.items?.data?.[0]?.quantity);
}

/** A customer can also hold another product's subscription in the same Stripe account. */
function isBifolioSubscription(sub: StripeSubscriptionObj, env: WorkerEnv): boolean {
  const priceId = sub.items?.data?.[0]?.price?.id;
  return Boolean(priceId && parsePlansMap(env)[priceId]);
}

function inferTierFromSubscription(sub: StripeSubscriptionObj, env: WorkerEnv): PaidTier | null {
  const fromMeta = parsePaidTier(sub.metadata?.tier);
  if (fromMeta) return fromMeta;
  const plans = parsePlansMap(env);
  const priceId = sub.items?.data?.[0]?.price?.id;
  if (priceId && plans[priceId]) return plans[priceId];
  const amount = sub.items?.data?.[0]?.price?.unit_amount;
  return resolveTierFromAmountPence(amount);
}

async function handleCheckoutRoute(request: Request, env: WorkerEnv): Promise<Response> {
  assertStripeKeyAllowed(env);
  let body: Record<string, unknown>;
  try {
    body = (await request.json()) as Record<string, unknown>;
  } catch {
    throw new HttpError(400, "Invalid JSON request body");
  }

  const tier = parsePaidTier(body.tier);
  if (!tier) {
    throw new HttpError(400, "Invalid tier: expected 'pro', 'team', or 'site'");
  }

  const priceId = resolvePriceIdForTier(tier, env);
  if (!priceId) {
    throw new HttpError(500, `Stripe price ID is not configured for tier '${tier}'`);
  }

  // Enforce licensed recurring price per stripe-sandbox rules (refuse metered/one-time).
  const price = await stripeRequest<{
    id: string;
    type?: string;
    active?: boolean;
    recurring?: { interval?: string; usage_type?: string } | null;
  }>(env, "GET", `/v1/prices/${encodeURIComponent(priceId)}`);

  if (price.active === false) {
    throw new HttpError(400, `Stripe price ${priceId} is inactive`);
  }
  if (price.type !== "recurring" || !price.recurring) {
    throw new HttpError(400, `Stripe price ${priceId} must be recurring (got '${price.type ?? "unknown"}')`);
  }
  if (price.recurring.usage_type && price.recurring.usage_type !== "licensed") {
    throw new HttpError(
      400,
      `Stripe price ${priceId} must have usage_type=licensed (got '${price.recurring.usage_type}')`,
    );
  }

  const baseUrl = (env.PUBLIC_BASE_URL || new URL(request.url).origin).replace(/\/+$/, "");
  const successUrl =
    typeof body.success_url === "string" && body.success_url.trim()
      ? body.success_url.trim()
      : `${baseUrl}/#/success?session_id={CHECKOUT_SESSION_ID}`;
  const cancelUrl =
    typeof body.cancel_url === "string" && body.cancel_url.trim()
      ? body.cancel_url.trim()
      : `${baseUrl}/#pricing`;

  const requestedQty = parsePositiveQuantity(body.quantity) ?? 1;
  const quantity = tier === "team" ? Math.min(9, requestedQty) : requestedQty;

  const params: Record<string, string> = {
    mode: "subscription",
    "line_items[0][price]": priceId,
    "line_items[0][quantity]": String(quantity),
    success_url: successUrl,
    cancel_url: cancelUrl,
    "metadata[tier]": tier,
    "subscription_data[metadata][tier]": tier,
  };
  if (tier === "team") {
    params["line_items[0][adjustable_quantity][enabled]"] = "true";
    params["line_items[0][adjustable_quantity][minimum]"] = "1";
    params["line_items[0][adjustable_quantity][maximum]"] = "9";
  }
  if (typeof body.email === "string" && body.email.trim()) {
    params.customer_email = body.email.trim();
    params["metadata[holder_email]"] = body.email.trim();
    params["subscription_data[metadata][holder_email]"] = body.email.trim();
  }
  if (typeof body.org === "string" && body.org.trim()) {
    params["metadata[holder_org]"] = body.org.trim();
    params["subscription_data[metadata][holder_org]"] = body.org.trim();
  }

  const session = await stripeRequest<{ id: string; url?: string }>(
    env,
    "POST",
    "/v1/checkout/sessions",
    params,
  );

  return jsonResponse({
    ok: true,
    session_id: session.id,
    checkout_url: session.url ?? null,
    tier,
    quantity,
    annual_price_gbp: PLAN_CATALOG[tier].annualPriceGbp * quantity,
    seats: computeSeatsForTier(tier, quantity),
  });
}

async function appendEventAudit(
  repo: LicenceRepository,
  entry: { event_id: string; event_type: string; handled_at: string; licence_id?: string; status?: string },
): Promise<void> {
  const log = (await repo.backend.getJson<Array<typeof entry>>("audit:webhook_events")) ?? [];
  log.push(entry);
  await repo.backend.putJson("audit:webhook_events", log.slice(-100));
}

async function handleWebhookRoute(request: Request, env: WorkerEnv): Promise<Response> {
  const rawBody = await request.text();
  const sigHeader = request.headers.get("stripe-signature");
  const secret = (env.STRIPE_WEBHOOK_SECRET || "").trim();

  const verification = await verifyStripeSignature(rawBody, sigHeader, secret);
  if (!verification.ok) {
    throw new HttpError(400, `Webhook signature verification failed: ${verification.error}`);
  }

  let event: {
    id?: string;
    type?: string;
    livemode?: boolean;
    data?: { object?: Record<string, unknown> };
  };
  try {
    event = JSON.parse(rawBody) as {
      id?: string;
      type?: string;
      livemode?: boolean;
      data?: { object?: Record<string, unknown> };
    };
  } catch {
    throw new HttpError(400, "Invalid Stripe event JSON");
  }

  if (!event.id || !event.type || !event.data?.object) {
    throw new HttpError(400, "Malformed Stripe event envelope");
  }

  if (typeof event.livemode === "boolean") {
    const workerLive = isLiveStripeKey(resolveStripeKey(env));
    if (workerLive && !event.livemode) {
      throw new HttpError(400, "Refusing test-mode Stripe webhook event on live worker");
    }
    if (!workerLive && event.livemode) {
      throw new HttpError(400, "Refusing live-mode Stripe webhook event on sandbox worker");
    }
  }

  const repo = getRepository(env);
  if (await repo.hasProcessedEvent(event.id)) {
    return jsonResponse({
      ok: true,
      idempotent_replay: true,
      event_id: event.id,
      event_type: event.type,
    });
  }

  const obj = event.data.object;
  let licenceId: string | undefined;
  let outcomeStatus: string = "ignored";

  if (event.type === "checkout.session.completed") {
    const session = obj as unknown as StripeSessionObj;
    const record = await fulfillCheckoutSession(env, repo, session);
    licenceId = record?.licence_id;
    outcomeStatus = record ? "minted" : "ignored_other_product";
  } else if (event.type === "customer.subscription.created") {
    const sub = obj as unknown as StripeSubscriptionObj;
    const custId = typeof sub.customer === "string" ? sub.customer : sub.customer?.id;
    const existing =
      (await repo.findBySubscriptionId(sub.id)) ||
      (custId && isBifolioSubscription(sub, env) ? await repo.findByCustomerId(custId) : null);
    if (existing) {
      const subTier = inferTierFromSubscription(sub, env) ?? existing.tier;
      const subQty = extractQuantityFromSubscription(sub);
      const expectedSeats =
        subQty !== null
          ? computeSeatsForTier(subTier, subQty)
          : subTier === existing.tier
            ? existing.claims.seats
            : computeSeatsForTier(subTier, 1);
      const newExpires = unixToIso(sub.current_period_end) ?? existing.claims.expires_at;

      if (
        subTier !== existing.tier ||
        expectedSeats !== existing.claims.seats ||
        newExpires !== existing.claims.expires_at
      ) {
        const refreshed = await mintLicenceRecord(env, {
          existingLicenceId: existing.licence_id,
          tier: subTier,
          seatsOverride: expectedSeats,
          holderEmail: existing.holder_email,
          holderOrg: existing.holder_org,
          stripeSessionId: existing.stripe_session_id,
          stripeSubscriptionId: sub.id,
          stripeCustomerId: custId || existing.stripe_customer_id,
          expiresAtIso: newExpires,
          status: existing.status,
        });
        refreshed.created_at = existing.created_at;
        await repo.saveRecord(refreshed);
        licenceId = refreshed.licence_id;
        outcomeStatus = "linked_and_synced";
      } else {
        existing.stripe_subscription_id = sub.id;
        if (custId) existing.stripe_customer_id = custId;
        existing.updated_at = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
        await repo.saveRecord(existing);
        licenceId = existing.licence_id;
        outcomeStatus = "linked";
      }
    } else {
      outcomeStatus = "recorded_pending_checkout";
    }
  } else if (event.type === "customer.subscription.updated") {
    const sub = obj as unknown as StripeSubscriptionObj;
    const custId = typeof sub.customer === "string" ? sub.customer : sub.customer?.id;
    const existing =
      (await repo.findBySubscriptionId(sub.id)) ||
      (custId && isBifolioSubscription(sub, env) ? await repo.findByCustomerId(custId) : null);

    if (existing) {
      const subStatus = String(sub.status ?? "active").toLowerCase();
      const newTier = inferTierFromSubscription(sub, env) ?? existing.tier;
      const newExpires = unixToIso(sub.current_period_end) ?? existing.claims.expires_at;
      const subQty = extractQuantityFromSubscription(sub);
      const effectiveSeats =
        subQty !== null
          ? computeSeatsForTier(newTier, subQty)
          : newTier === existing.tier
            ? existing.claims.seats
            : computeSeatsForTier(newTier, 1);

      if (subStatus === "canceled" || subStatus === "unpaid" || subStatus === "incomplete_expired") {
        existing.status = "canceled";
        existing.active = false;
        existing.revoked = true;
        existing.revoked_at = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
        existing.revocation_reason = `subscription_${subStatus}`;
        existing.updated_at = existing.revoked_at;
        await repo.saveRecord(existing);
        licenceId = existing.licence_id;
        outcomeStatus = "revoked";
      } else {
        const mappedStatus = subStatus === "past_due" ? "past_due" : "active";
        const refreshed = await mintLicenceRecord(env, {
          existingLicenceId: existing.licence_id,
          tier: newTier,
          seatsOverride: effectiveSeats,
          holderEmail: existing.holder_email,
          holderOrg: existing.holder_org,
          stripeSessionId: existing.stripe_session_id,
          stripeSubscriptionId: sub.id,
          stripeCustomerId: custId || existing.stripe_customer_id,
          expiresAtIso: newExpires,
          status: mappedStatus,
        });
        refreshed.created_at = existing.created_at;
        await repo.saveRecord(refreshed);
        licenceId = refreshed.licence_id;
        outcomeStatus = "updated";
      }
    } else {
      outcomeStatus = "no_matching_licence";
    }
  } else if (event.type === "customer.subscription.deleted") {
    const sub = obj as unknown as StripeSubscriptionObj;
    const custId = typeof sub.customer === "string" ? sub.customer : sub.customer?.id;
    const existing =
      (await repo.findBySubscriptionId(sub.id)) ||
      (custId && isBifolioSubscription(sub, env) ? await repo.findByCustomerId(custId) : null);
    if (existing) {
      const nowIso = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
      existing.status = "canceled";
      existing.active = false;
      existing.revoked = true;
      existing.revoked_at = nowIso;
      existing.revocation_reason = "subscription_deleted";
      existing.updated_at = nowIso;
      await repo.saveRecord(existing);
      licenceId = existing.licence_id;
      outcomeStatus = "canceled";
    } else {
      outcomeStatus = "no_matching_licence";
    }
  } else if (event.type === "invoice.paid") {
    const inv = obj as {
      subscription?: string | null;
      customer?: string | null;
      parent?: { subscription_details?: { subscription?: string | null } };
      lines?: {
        data?: Array<{
          quantity?: number | null;
          proration?: boolean;
          period?: { end?: number };
          subscription?: string | null;
        }>;
      };
    };
    const subId =
      (typeof inv.subscription === "string" && inv.subscription) ||
      (typeof inv.parent?.subscription_details?.subscription === "string" &&
        inv.parent.subscription_details.subscription) ||
      (typeof inv.lines?.data?.[0]?.subscription === "string" &&
        inv.lines.data[0].subscription) ||
      undefined;
    const custId = typeof inv.customer === "string" ? inv.customer : undefined;
    // By subscription only: the same customer may be paying for another product.
    const existing = subId ? await repo.findBySubscriptionId(subId) : null;

    if (existing) {
      const periodEnd = inv.lines?.data?.[0]?.period?.end;
      let newExpires = unixToIso(periodEnd) ?? addOneYearIso(new Date());
      let renewedTier: PaidTier = existing.tier;
      let resolvedQty: number | null = null;

      if (subId && resolveStripeKey(env)) {
        try {
          const sub = await stripeRequest<StripeSubscriptionObj>(
            env,
            "GET",
            `/v1/subscriptions/${encodeURIComponent(subId)}`,
          );
          renewedTier = inferTierFromSubscription(sub, env) ?? renewedTier;
          resolvedQty = extractQuantityFromSubscription(sub);
          const subExpires = unixToIso(sub.current_period_end);
          if (subExpires) newExpires = subExpires;
        } catch {
          // Fall back to invoice line items / existing seat count when subscription lookup is unavailable.
        }
      }

      if (resolvedQty === null && inv.lines?.data?.length) {
        const nonProration = inv.lines.data.find((l) => !l.proration && parsePositiveQuantity(l.quantity) !== null);
        resolvedQty = parsePositiveQuantity(nonProration?.quantity ?? inv.lines.data[0]?.quantity);
      }

      const effectiveSeats =
        resolvedQty !== null
          ? computeSeatsForTier(renewedTier, resolvedQty)
          : existing.claims.seats;

      const renewed = await mintLicenceRecord(env, {
        existingLicenceId: existing.licence_id,
        tier: renewedTier,
        seatsOverride: effectiveSeats,
        holderEmail: existing.holder_email,
        holderOrg: existing.holder_org,
        stripeSessionId: existing.stripe_session_id,
        stripeSubscriptionId: subId || existing.stripe_subscription_id,
        stripeCustomerId: custId || existing.stripe_customer_id,
        expiresAtIso: newExpires,
        status: "active",
      });
      renewed.created_at = existing.created_at;
      await repo.saveRecord(renewed);
      licenceId = renewed.licence_id;
      outcomeStatus = "renewed";
    } else {
      outcomeStatus = "no_matching_licence";
    }
  }

  await repo.markEventProcessed(event.id, event.type);
  await appendEventAudit(repo, {
    event_id: event.id,
    event_type: event.type,
    handled_at: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    licence_id: licenceId,
    status: outcomeStatus,
  });

  return jsonResponse({
    ok: true,
    idempotent_replay: false,
    event_id: event.id,
    event_type: event.type,
    licence_id: licenceId ?? null,
    outcome: outcomeStatus,
  });
}

async function resolveOrFetchBySessionId(
  env: WorkerEnv,
  repo: LicenceRepository,
  sessionId: string,
): Promise<LicenceRecord> {
  const cached = await repo.findBySessionId(sessionId);
  if (cached) return cached;

  // Fallback for race where customer redirects to /claim before webhook lands:
  const session = await stripeRequest<StripeSessionObj>(
    env,
    "GET",
    `/v1/checkout/sessions/${encodeURIComponent(sessionId)}?expand[]=subscription&expand[]=line_items`,
  );
  const record = await fulfillCheckoutSession(env, repo, session);
  if (!record) throw new HttpError(404, "No Bifolio licence for this checkout session");
  return record;
}

async function handleRetrieveRoute(url: URL, env: WorkerEnv): Promise<Response> {
  const sessionId = (url.searchParams.get("session_id") || "").trim();
  if (!sessionId) {
    throw new HttpError(400, "Missing required query parameter: session_id");
  }

  const repo = getRepository(env);
  const record = await resolveOrFetchBySessionId(env, repo, sessionId);

  return jsonResponse({
    ok: true,
    licence_id: record.licence_id,
    tier: record.tier,
    seats: record.claims.seats,
    status: record.status,
    active: record.active,
    revoked: record.revoked,
    holder_email: record.holder_email,
    issued_at: record.claims.issued_at,
    expires_at: record.claims.expires_at,
    stripe_session_id: record.stripe_session_id ?? null,
    stripe_subscription_id: record.stripe_subscription_id ?? null,
    licence_key: record.active ? record.licence_key : null,
    cli_command: record.active
      ? `bifolio licence verify "${record.licence_key}" --json`
      : null,
  });
}

async function handleStatusRoute(url: URL, env: WorkerEnv): Promise<Response> {
  const repo = getRepository(env);
  const subscriptionId = (url.searchParams.get("subscription_id") || "").trim();
  const sessionId = (url.searchParams.get("session_id") || "").trim();

  // A licence id is printed on keys and claim pages, so it is not proof of ownership.
  let record: LicenceRecord | null = null;
  if (subscriptionId) record = await repo.findBySubscriptionId(subscriptionId);
  else if (sessionId) record = await repo.findBySessionId(sessionId);
  else throw new HttpError(400, "Provide subscription_id or session_id");

  if (!record) {
    return jsonResponse({ ok: false, found: false, active: false, status: "missing" }, 404);
  }

  // Never return the Stripe session id here: /api/licence/retrieve accepts it as ownership.
  return jsonResponse({
    ok: true,
    found: true,
    licence_id: record.licence_id,
    tier: record.tier,
    seats: record.claims.seats,
    status: record.status,
    active: record.active,
    revoked: record.revoked,
    revoked_at: record.revoked_at ?? null,
    revocation_reason: record.revocation_reason ?? null,
    expires_at: record.claims.expires_at,
  });
}

const MAX_RESENDS_PER_HOUR = 3;

function isoSeconds(ms: number): string {
  return new Date(ms).toISOString().replace(/\.\d{3}Z$/, "Z");
}

async function sendKeysEmail(env: WorkerEnv, to: string, records: LicenceRecord[]): Promise<void> {
  const many = records.length > 1;
  const keys = records.map((r) => {
    const tier = r.tier.charAt(0).toUpperCase() + r.tier.slice(1);
    return `Bifolio ${tier}, licence ${r.licence_id}, valid until ${r.claims.expires_at.slice(0, 10)}\n\n${r.licence_key}`;
  });
  const [, name, address] = /^(.*)<(.+)>$/.exec(env.EMAIL_FROM ?? "") ?? [];
  await env.EMAIL!.send({
    to,
    from: address ? { name: name!.trim(), email: address } : env.EMAIL_FROM!,
    ...(env.EMAIL_REPLY_TO ? { replyTo: env.EMAIL_REPLY_TO } : {}),
    subject: many ? "Your Bifolio licence keys" : "Your Bifolio licence key",
    text: [
      `Someone, probably you, asked for the Bifolio licence ${many ? "keys" : "key"} bought with this address.`,
      ...keys,
      "To use a key on the command line, set BIFOLIO_LICENCE_KEY to it. In the desktop app, paste it into the licence settings.",
      "If you did not ask for this, you can ignore it. Nobody else was sent your key.",
    ].join("\n\n"),
  });
}

async function handleResendRoute(request: Request, env: WorkerEnv): Promise<Response> {
  let body: { email?: string };
  try {
    body = (await request.json()) as { email?: string };
  } catch {
    throw new HttpError(400, "Invalid JSON request body");
  }

  const email = String(body.email ?? "").trim().toLowerCase();
  if (!email || !email.includes("@")) {
    throw new HttpError(400, "Valid email address is required");
  }

  const live = isLiveStripeKey(resolveStripeKey(env));
  const canEmail = Boolean(env.EMAIL && env.EMAIL_FROM);
  if (live && !canEmail) {
    throw new HttpError(
      503,
      "Key resend by email is not available. Write to support@bifolio.io from your billing address.",
    );
  }
  // The live answer is the same whether or not the address holds a licence.
  const liveAnswer = {
    ok: true,
    message: "If an active Bifolio licence exists for this email, it will be sent shortly.",
  };

  const repo = getRepository(env);
  const records = await repo.findByEmail(email);
  const activeRecords = records.filter((r) => r.active && !r.revoked);

  if (activeRecords.length === 0) {
    if (live) return jsonResponse(liveAnswer);
    return jsonResponse({
      ok: true,
      sent: false,
      email,
      licence_count: 0,
      message: "If an active Bifolio licence exists for this email, it will be sent shortly.",
    });
  }

  if (canEmail) {
    // Anyone can type a customer's address here, so cap what reaches one inbox.
    const hourAgo = isoSeconds(Date.now() - 60 * 60 * 1000);
    if (live && (await repo.countResends(email, hourAgo)) >= MAX_RESENDS_PER_HOUR) {
      return jsonResponse(liveAnswer);
    }
    try {
      await sendKeysEmail(env, email, activeRecords);
    } catch (err) {
      console.error("licence resend failed", err);
      throw new HttpError(
        502,
        "The email could not be sent. Try again, or write to support@bifolio.io from your billing address.",
      );
    }
  }

  const deliveryMode = canEmail ? "email" : "dev_memory";
  await repo.recordResend({
    email,
    licence_ids: activeRecords.map((r) => r.licence_id),
    dispatched_at: isoSeconds(Date.now()),
    delivery_mode: deliveryMode,
  });

  if (live) return jsonResponse(liveAnswer);
  return jsonResponse({
    ok: true,
    sent: true,
    email,
    licence_count: activeRecords.length,
    delivery_mode: deliveryMode,
    message: "Your active Bifolio licence key(s) have been queued for delivery.",
  });
}

async function handleClaimPage(url: URL, env: WorkerEnv): Promise<Response> {
  const sessionId = (url.searchParams.get("session_id") || "").trim();
  if (!sessionId) {
    return htmlResponse(
      `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Bifolio Licence Claim</title>` +
        `<style>[hidden]{display:none!important}body{font-family:system-ui,sans-serif;max-width:720px;margin:48px auto;padding:0 20px;color:#111}</style>` +
        `</head><body><h1>Bifolio Licence Claim</h1><p>Missing <code>session_id</code> query parameter.</p></body></html>`,
      400,
    );
  }

  const repo = getRepository(env);
  const record = await resolveOrFetchBySessionId(env, repo, sessionId);
  const keyText = record.active ? record.licence_key : "LICENCE REVOKED / CANCELED";
  const portalUrl = env.BILLING_PORTAL_URL || "https://billing.stripe.com/p/login/5kQdR9eR6fX66zY2X83Ru00";

  return htmlResponse(
    `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>Bifolio Licence Key — ${escapeHtml(record.licence_id)}</title>
  <style>
    [hidden]{display:none!important}
    body{font-family:system-ui,-apple-system,sans-serif;max-width:760px;margin:40px auto;padding:0 20px;line-height:1.5;color:#0f172a;background:#f8fafc}
    .card{background:#fff;border:1px solid #cbd5e1;border-radius:12px;padding:24px}
    .key-box{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px;word-break:break-all;background:#0f172a;color:#e2e8f0;padding:14px;border-radius:8px;margin:12px 0}
    .meta{display:grid;grid-template-columns:repeat(auto-fit,minmax(160px,1fr));gap:12px;margin:16px 0}
    .meta div{background:#f1f5f9;padding:10px 12px;border-radius:8px}
    .label{font-size:12px;color:#475569;text-transform:uppercase;letter-spacing:.04em}
    .val{font-weight:600;margin-top:2px}
    .dl-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:10px;margin:12px 0 18px}
    .dl-btn{display:block;padding:10px 12px;border:1px solid #cbd5e1;border-radius:8px;background:#f8fafc;color:#0f172a;text-decoration:none;font-size:14px;font-weight:600}
    .dl-btn:hover{border-color:#0369a1;background:#eff6ff}
    .dl-sub{display:block;font-size:12px;font-weight:400;color:#475569;margin-top:2px}
    a{color:#0369a1}
  </style>
</head>
<body>
  <div class="card">
    <h1>Your Bifolio ${escapeHtml(record.tier.toUpperCase())} Licence Key</h1>
    <p>Offline Ed25519 licence issued for <strong>${escapeHtml(record.holder_email)}</strong>.</p>
    <div class="meta">
      <div><div class="label">Licence ID</div><div class="val" id="licence-id">${escapeHtml(record.licence_id)}</div></div>
      <div><div class="label">Tier</div><div class="val" id="licence-tier">${escapeHtml(record.tier)}</div></div>
      <div><div class="label">Seats</div><div class="val" id="licence-seats">${record.claims.seats}</div></div>
      <div><div class="label">Status</div><div class="val" id="licence-status">${escapeHtml(record.status)}</div></div>
      <div><div class="label">Expires</div><div class="val" id="licence-expires">${escapeHtml(record.claims.expires_at)}</div></div>
    </div>
    <h2>Offline Licence Token</h2>
    <pre class="key-box" id="licence-key">${escapeHtml(keyText)}</pre>
    <h2>Download Signed Bifolio 0.3.0 Binaries &amp; Desktop App</h2>
    <div class="dl-grid">
      <a class="dl-btn" href="https://github.com/Huckcity/bifolio/releases/tag/v0.3.0">Native Desktop App<span class="dl-sub">macOS .dmg · Windows .msi · Linux .deb/.AppImage</span></a>
      <a class="dl-btn" href="https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-v0.3.0-aarch64-apple-darwin.tar.gz">macOS CLI (Apple Silicon)<span class="dl-sub">Notarised tar.gz</span></a>
      <a class="dl-btn" href="https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-v0.3.0-x86_64-apple-darwin.tar.gz">macOS CLI (Intel x64)<span class="dl-sub">Notarised tar.gz</span></a>
      <a class="dl-btn" href="https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-v0.3.0-x86_64-pc-windows-msvc.zip">Windows CLI (x64)<span class="dl-sub">Signed zip</span></a>
      <a class="dl-btn" href="https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-v0.3.0-x86_64-unknown-linux-musl.tar.gz">Linux CLI (x64 musl)<span class="dl-sub">Static binary</span></a>
      <a class="dl-btn" href="https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-v0.3.0-aarch64-unknown-linux-musl.tar.gz">Linux CLI (arm64 musl)<span class="dl-sub">Static binary</span></a>
      <a class="dl-btn" href="https://github.com/Huckcity/bifolio/releases/download/v0.3.0/bifolio-vscode-v0.3.0.vsix">VS Code Extension<span class="dl-sub">bifolio-vscode-v0.3.0.vsix</span></a>
    </div>
    <p><a href="https://github.com/Huckcity/bifolio/releases/download/v0.3.0/SHA256SUMS.txt">Verify SHA256SUMS.txt</a> · <a href="https://github.com/Huckcity/bifolio/releases/latest">All release assets (CLI + Desktop)</a></p>
    <h2>Activate in Bifolio CLI</h2>
    <pre class="key-box">bifolio licence verify "${escapeHtml(keyText)}" --json</pre>
    <p>Manage billing or cancel anytime in the <a href="${escapeHtml(portalUrl)}">Stripe Customer Portal</a>. Issued by ALGD LTD (company number NI744090).</p>
  </div>
</body>
</html>`,
    200,
  );
}

async function enforceLicenceRateLimit(request: Request, path: string, env: WorkerEnv): Promise<void> {
  if (!env.LICENCE_RATE_LIMITER) return;
  if (path !== "/claim" && !path.startsWith("/api/licence/")) return;
  const client = request.headers.get("cf-connecting-ip") ?? "unknown";
  const { success } = await env.LICENCE_RATE_LIMITER.limit({ key: client });
  if (!success) throw new HttpError(429, "Too many requests. Try again in a minute.");
}

export async function handleRequest(request: Request, env: WorkerEnv): Promise<Response> {
  const corsOrigin = resolveCorsOrigin(request, env);
  const withCors = (res: Response): Response => {
    if (corsOrigin === "*" || !res.headers.has("access-control-allow-origin")) {
      return res;
    }
    const headers = new Headers(res.headers);
    headers.set("access-control-allow-origin", corsOrigin);
    headers.set("vary", "Origin");
    return new Response(res.body, { status: res.status, statusText: res.statusText, headers });
  };

  if (request.method === "OPTIONS") {
    return jsonResponse({ ok: true }, 204, corsOrigin);
  }

  const url = new URL(request.url);
  const path = url.pathname.replace(/\/+$/, "") || "/";

  try {
    await enforceLicenceRateLimit(request, path, env);

    if (request.method === "GET" && path === "/health") {
      const live = isLiveStripeKey(resolveStripeKey(env));
      return jsonResponse(
        {
          ok: true,
          service: "bifolio-billing-worker",
          mode: live ? "live" : "sandbox",
          live_guard_enforced: env.ALLOW_LIVE_STRIPE !== "1",
          key_id: (env.LICENCE_KEY_ID || "dev-1").trim(),
          kv_bound: Boolean(env.LICENCE_STORE),
          plans: Object.values(PLAN_CATALOG).map((p) => ({
            tier: p.tier,
            annual_price_gbp: p.annualPriceGbp,
            seats: p.seats,
          })),
        },
        200,
        corsOrigin,
      );
    }

    if (request.method === "POST" && path === "/api/checkout") {
      return withCors(await handleCheckoutRoute(request, env));
    }

    if (request.method === "POST" && path === "/api/webhook") {
      return withCors(await handleWebhookRoute(request, env));
    }

    if (request.method === "GET" && path === "/api/licence/retrieve") {
      return withCors(await handleRetrieveRoute(url, env));
    }

    if (request.method === "GET" && path === "/api/licence/status") {
      return withCors(await handleStatusRoute(url, env));
    }

    if (request.method === "POST" && path === "/api/licence/resend") {
      return withCors(await handleResendRoute(request, env));
    }

    if (request.method === "GET" && path === "/claim") {
      return await handleClaimPage(url, env);
    }

    return jsonResponse({ ok: false, error: `Not found: ${request.method} ${path}` }, 404, corsOrigin);
  } catch (err) {
    if (err instanceof HttpError) {
      return jsonResponse({ ok: false, error: err.message }, err.status, corsOrigin);
    }
    const msg = err instanceof Error ? err.message : String(err);
    return jsonResponse({ ok: false, error: msg }, 500, corsOrigin);
  }
}

export default {
  async fetch(request: Request, env: WorkerEnv): Promise<Response> {
    return handleRequest(request, env);
  },
};
