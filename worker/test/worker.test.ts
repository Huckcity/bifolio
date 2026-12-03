import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  computeStripeSignatureHeader,
  verifyLicenceToken,
  verifyStripeSignature,
} from "../src/crypto.ts";
import { handleRequest, isLiveStripeKey } from "../src/index.ts";
import type { WorkerEnv } from "../src/index.ts";
import { MemoryStorageBackend } from "../src/store.ts";

const DEV_SEED_HEX = "00".repeat(32);
const DEV_PUB_HEX = "3b6a27bcceb6a42d62a3a8d02a6f0d73653215771de243a63ac048a18b59da29";
const TEST_WHSEC = "whsec_test_bifolio_unit_signing_secret_0123456789";

function makeEnv(overrides: Partial<WorkerEnv> = {}): WorkerEnv {
  return {
    STRIPE_KEY: "sk_test_mock_sandbox_key",
    STRIPE_CONTEXT: "",
    STRIPE_API: "https://stripe.mock.local",
    STRIPE_WEBHOOK_SECRET: TEST_WHSEC,
    ALLOW_LIVE_STRIPE: "0",
    ED25519_PRIVATE_KEY_HEX: DEV_SEED_HEX,
    LICENCE_KEY_ID: "dev-1",
    STRIPE_PRICE_PRO: "price_pro_annual",
    STRIPE_PRICE_TEAM: "price_team_annual",
    STRIPE_PRICE_SITE: "price_site_annual",
    PUBLIC_BASE_URL: "http://127.0.0.1:8787",
    __memoryStore: new MemoryStorageBackend(),
    ...overrides,
  };
}

async function signedWebhookRequest(
  event: Record<string, unknown>,
  secret: string = TEST_WHSEC,
  timestampSec?: number,
): Promise<Request> {
  const raw = JSON.stringify(event);
  const sig = await computeStripeSignatureHeader(raw, secret, timestampSec);
  return new Request("http://127.0.0.1:8787/api/webhook", {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "stripe-signature": sig,
    },
    body: raw,
  });
}

describe("Bifolio Billing Worker", () => {
  it("refuses all four live Stripe key shapes unless ALLOW_LIVE_STRIPE=1", async () => {
    const liveKeys = [
      "sk_live_1234567890",
      "rk_live_1234567890",
      "pk_live_1234567890",
      "sk_org_live_1234567890",
    ];
    for (const k of liveKeys) {
      assert.equal(isLiveStripeKey(k), true, `expected ${k} to be flagged as live`);
      const env = makeEnv({ STRIPE_KEY: k, ALLOW_LIVE_STRIPE: "0" });
      const res = await handleRequest(
        new Request("http://127.0.0.1:8787/api/checkout", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ tier: "pro" }),
        }),
        env,
      );
      assert.equal(res.status, 403, `expected 403 for live key ${k}`);
      const body = (await res.json()) as { error: string };
      assert.match(body.error, /ALLOW_LIVE_STRIPE=1/);
    }

    const safeKeys = ["sk_test_123", "rk_test_123", "pk_test_123", "via-proxy"];
    for (const k of safeKeys) {
      assert.equal(isLiveStripeKey(k), false, `expected ${k} to pass live guard`);
    }
  });

  it("serves /health with commercial tiers and pricing", async () => {
    const res = await handleRequest(new Request("http://127.0.0.1:8787/health"), makeEnv());
    assert.equal(res.status, 200);
    const body = (await res.json()) as { ok: boolean; mode: string; plans: Array<{ tier: string; annual_price_gbp: number; seats: number }> };
    assert.equal(body.ok, true);
    assert.equal(body.mode, "sandbox");
    assert.deepEqual(body.plans, [
      { tier: "pro", annual_price_gbp: 290, seats: 1 },
      { tier: "team", annual_price_gbp: 990, seats: 5 },
      { tier: "site", annual_price_gbp: 3900, seats: 50 },
    ]);
  });

  it("validates licensed recurring prices on /api/checkout and rejects metered/one-time prices", async () => {
    const capturedCalls: Array<{ url: string; method: string; body?: string }> = [];
    const mockFetch = (async (input: string | URL | Request, init?: RequestInit) => {
      const url = String(input);
      const method = init?.method || "GET";
      capturedCalls.push({ url, method, body: typeof init?.body === "string" ? init.body : undefined });
      if (url.endsWith("/v1/prices/price_pro_annual")) {
        return new Response(
          JSON.stringify({
            id: "price_pro_annual",
            active: true,
            type: "recurring",
            recurring: { interval: "year", usage_type: "licensed" },
          }),
          { status: 200 },
        );
      }
      if (url.endsWith("/v1/prices/price_metered")) {
        return new Response(
          JSON.stringify({
            id: "price_metered",
            active: true,
            type: "recurring",
            recurring: { interval: "year", usage_type: "metered" },
          }),
          { status: 200 },
        );
      }
      if (url.endsWith("/v1/checkout/sessions") && method === "POST") {
        return new Response(
          JSON.stringify({ id: "cs_test_checkout_001", url: "https://checkout.stripe.com/c/pay/cs_test_checkout_001" }),
          { status: 200 },
        );
      }
      return new Response(JSON.stringify({ error: { message: "unexpected mock url" } }), { status: 404 });
    }) as typeof fetch;

    const env = makeEnv({ __fetch: mockFetch, STRIPE_PRICE_TEAM: "price_metered" });

    // Valid Pro checkout
    const okRes = await handleRequest(
      new Request("http://127.0.0.1:8787/api/checkout", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ tier: "pro", email: "buyer@example.com", org: "Acme L10n" }),
      }),
      env,
    );
    assert.equal(okRes.status, 200);
    const okBody = (await okRes.json()) as { session_id: string; annual_price_gbp: number };
    assert.equal(okBody.session_id, "cs_test_checkout_001");
    assert.equal(okBody.annual_price_gbp, 290);
    const postCall = capturedCalls.find((c) => c.method === "POST");
    assert.ok(postCall?.body?.includes("subscription_data%5Bmetadata%5D%5Btier%5D=pro"));
    assert.ok(postCall?.body?.includes("line_items%5B0%5D%5Bquantity%5D=1"));

    // Metered price refused
    const badRes = await handleRequest(
      new Request("http://127.0.0.1:8787/api/checkout", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ tier: "team" }),
      }),
      env,
    );
    assert.equal(badRes.status, 400);
    const badBody = (await badRes.json()) as { error: string };
    assert.match(badBody.error, /usage_type=licensed/);
  });

  it("verifies Stripe-Signature HMAC-SHA256 and rejects tampered or stale webhooks", async () => {
    const raw = JSON.stringify({ id: "evt_sig_1", type: "ping", data: { object: {} } });
    const now = Math.floor(Date.now() / 1000);
    const validSig = await computeStripeSignatureHeader(raw, TEST_WHSEC, now);
    assert.equal((await verifyStripeSignature(raw, validSig, TEST_WHSEC, 300, now)).ok, true);
    assert.equal((await verifyStripeSignature(raw + " ", validSig, TEST_WHSEC, 300, now)).ok, false);
    assert.equal((await verifyStripeSignature(raw, validSig, "whsec_wrong", 300, now)).ok, false);

    const staleSig = await computeStripeSignatureHeader(raw, TEST_WHSEC, now - 600);
    assert.equal((await verifyStripeSignature(raw, staleSig, TEST_WHSEC, 300, now)).ok, false);

    const res = await handleRequest(
      new Request("http://127.0.0.1:8787/api/webhook", {
        method: "POST",
        headers: { "content-type": "application/json", "stripe-signature": "t=123,v1=deadbeef" },
        body: raw,
      }),
      makeEnv(),
    );
    assert.equal(res.status, 400);
  });

  it("runs full lifecycle: checkout webhook -> Ed25519 mint -> replay idempotency -> retrieve -> resend -> upgrade -> invoice renewal -> delete", async () => {
    const env = makeEnv();

    // 1. checkout.session.completed mints Ed25519 Pro licence
    const checkoutEvent = {
      id: "evt_checkout_001",
      type: "checkout.session.completed",
      data: {
        object: {
          id: "cs_test_life_001",
          payment_status: "paid",
          amount_total: 29000,
          customer: "cus_test_001",
          subscription: "sub_test_001",
          customer_details: { email: "Alice@Example.COM", name: "Alice L10n Ltd" },
          metadata: { tier: "pro" },
        },
      },
    };
    const r1 = await handleRequest(await signedWebhookRequest(checkoutEvent), env);
    assert.equal(r1.status, 200);
    const b1 = (await r1.json()) as { ok: boolean; idempotent_replay: boolean; licence_id: string };
    assert.equal(b1.ok, true);
    assert.equal(b1.idempotent_replay, false);
    assert.match(b1.licence_id, /^BFL-\d{4}-\d{6}$/);

    // 2. Idempotent replay returns same status without double-minting
    const rReplay = await handleRequest(await signedWebhookRequest(checkoutEvent), env);
    assert.equal(rReplay.status, 200);
    const bReplay = (await rReplay.json()) as { idempotent_replay: boolean };
    assert.equal(bReplay.idempotent_replay, true);

    // 3. Retrieve minted key & cryptographically verify Ed25519 signature
    const rRetrieve = await handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/retrieve?session_id=cs_test_life_001"),
      env,
    );
    assert.equal(rRetrieve.status, 200);
    const ret = (await rRetrieve.json()) as {
      licence_key: string;
      licence_id: string;
      tier: string;
      seats: number;
      active: boolean;
    };
    assert.equal(ret.active, true);
    assert.equal(ret.tier, "pro");
    assert.equal(ret.seats, 1);
    assert.ok(ret.licence_key.startsWith("BFL1."));
    const verified = await verifyLicenceToken(ret.licence_key, DEV_PUB_HEX);
    assert.equal(verified.valid, true);
    assert.equal(verified.claims?.licence_id, ret.licence_id);
    assert.equal(verified.claims?.tier, "pro");

    // 4. HTML /claim page renders key by text
    const rClaim = await handleRequest(
      new Request("http://127.0.0.1:8787/claim?session_id=cs_test_life_001"),
      env,
    );
    assert.equal(rClaim.status, 200);
    const claimHtml = await rClaim.text();
    assert.ok(claimHtml.includes(ret.licence_key));
    assert.ok(claimHtml.includes("[hidden]{display:none!important}"));

    // 5. Lost-key resend finds active licence case-insensitively
    const rResend = await handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/resend", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ email: "alice@example.com" }),
      }),
      env,
    );
    assert.equal(rResend.status, 200);
    const resendBody = (await rResend.json()) as { sent: boolean; licence_count: number };
    assert.equal(resendBody.sent, true);
    assert.equal(resendBody.licence_count, 1);

    // 6. customer.subscription.updated upgrades Pro -> Team (5 seats)
    const updateEvent = {
      id: "evt_sub_upd_001",
      type: "customer.subscription.updated",
      data: {
        object: {
          id: "sub_test_001",
          customer: "cus_test_001",
          status: "active",
          current_period_end: Math.floor(Date.now() / 1000) + 400 * 86400,
          items: { data: [{ price: { id: "price_team_annual", unit_amount: 99000 } }] },
        },
      },
    };
    const rUpd = await handleRequest(await signedWebhookRequest(updateEvent), env);
    assert.equal(rUpd.status, 200);
    const rRet2 = await handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/retrieve?session_id=cs_test_life_001"),
      env,
    );
    const ret2 = (await rRet2.json()) as { tier: string; seats: number; licence_id: string; licence_key: string };
    assert.equal(ret2.licence_id, ret.licence_id);
    assert.equal(ret2.tier, "team");
    assert.equal(ret2.seats, 5);
    assert.equal((await verifyLicenceToken(ret2.licence_key, DEV_PUB_HEX)).valid, true);

    // 7. invoice.paid renews expiry
    const newPeriodEnd = Math.floor(Date.now() / 1000) + 730 * 86400;
    const invEvent = {
      id: "evt_inv_paid_001",
      type: "invoice.paid",
      data: {
        object: {
          subscription: "sub_test_001",
          customer: "cus_test_001",
          lines: { data: [{ period: { end: newPeriodEnd } }] },
        },
      },
    };
    const rInv = await handleRequest(await signedWebhookRequest(invEvent), env);
    assert.equal(rInv.status, 200);

    // 8. customer.subscription.deleted cancels/revokes licence
    const delEvent = {
      id: "evt_sub_del_001",
      type: "customer.subscription.deleted",
      data: {
        object: {
          id: "sub_test_001",
          customer: "cus_test_001",
          status: "canceled",
        },
      },
    };
    const rDel = await handleRequest(await signedWebhookRequest(delEvent), env);
    assert.equal(rDel.status, 200);

    const rStatus = await handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/status?subscription_id=sub_test_001"),
      env,
    );
    assert.equal(rStatus.status, 200);
    const st = (await rStatus.json()) as { active: boolean; revoked: boolean; status: string };
    assert.equal(st.active, false);
    assert.equal(st.revoked, true);
    assert.equal(st.status, "canceled");
  });

  it("enforces livemode matching on webhook events and reflects ALLOWED_ORIGIN CORS", async () => {
    const liveEnv = makeEnv({
      STRIPE_KEY: "rk_live_test_guard_check",
      ALLOW_LIVE_STRIPE: "1",
      ALLOWED_ORIGIN: "https://bifolio.io,https://huckcity.github.io",
    });

    const healthReq = new Request("http://127.0.0.1:8787/health", {
      headers: { origin: "https://bifolio.io" },
    });
    const healthRes = await handleRequest(healthReq, liveEnv);
    assert.equal(healthRes.status, 200);
    assert.equal(healthRes.headers.get("access-control-allow-origin"), "https://bifolio.io");
    const hBody = (await healthRes.json()) as { mode: string };
    assert.equal(hBody.mode, "live");

    // Test-mode webhook event must be rejected on a live worker
    const testEventOnLive = {
      id: "evt_livemode_mismatch_1",
      type: "checkout.session.completed",
      livemode: false,
      data: { object: { id: "cs_test_1", payment_status: "paid" } },
    };
    const rBad = await handleRequest(await signedWebhookRequest(testEventOnLive), liveEnv);
    assert.equal(rBad.status, 400);
    const badBody = (await rBad.json()) as { error: string };
    assert.match(badBody.error, /test-mode/i);

    // Live-mode webhook event must be rejected on a sandbox worker
    const liveEventOnSandbox = {
      id: "evt_livemode_mismatch_2",
      type: "checkout.session.completed",
      livemode: true,
      data: { object: { id: "cs_live_1", payment_status: "paid" } },
    };
    const rBad2 = await handleRequest(await signedWebhookRequest(liveEventOnSandbox), makeEnv());
    assert.equal(rBad2.status, 400);
    const badBody2 = (await rBad2.json()) as { error: string };
    assert.match(badBody2.error, /live-mode/i);
  });
});
