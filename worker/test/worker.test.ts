import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  computeStripeSignatureHeader,
  verifyLicenceToken,
  verifyStripeSignature,
} from "../src/crypto.ts";
import { computeSeatsForTier, handleRequest, isLiveStripeKey } from "../src/index.ts";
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
    // Stripe is unreachable unless a test says otherwise; never touch the network.
    __fetch: (async () => {
      throw new Error("network disabled in tests");
    }) as typeof fetch,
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
          line_items: { data: [{ quantity: 1, price: { id: "price_pro_annual", unit_amount: 29000 } }] },
        },
      },
    };
    const r1 = await handleRequest(await signedWebhookRequest(checkoutEvent), env);
    assert.equal(r1.status, 200);
    const b1 = (await r1.json()) as { ok: boolean; idempotent_replay: boolean; licence_id: string };
    assert.equal(b1.ok, true);
    assert.equal(b1.idempotent_replay, false);
    assert.match(b1.licence_id, /^BFL-\d{4}-[0-9A-F]{24}$/);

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

    // 4. HTML /claim page renders key by text and v0.3.0 download links
    const rClaim = await handleRequest(
      new Request("http://127.0.0.1:8787/claim?session_id=cs_test_life_001"),
      env,
    );
    assert.equal(rClaim.status, 200);
    const claimHtml = await rClaim.text();
    assert.ok(claimHtml.includes(ret.licence_key));
    assert.ok(claimHtml.includes("[hidden]{display:none!important}"));
    assert.ok(claimHtml.includes("Download Signed Bifolio 0.3.0 Binaries"));
    assert.ok(claimHtml.includes("Native Desktop App"));
    assert.ok(claimHtml.includes("bifolio-v0.3.0-aarch64-apple-darwin.tar.gz"));
    assert.ok(claimHtml.includes("https://github.com/Huckcity/bifolio/releases/latest"));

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

  it("scales Team seats across 1x (5), 3x (15), and 9x (45) packs including expand[]=line_items", async () => {
    assert.equal(computeSeatsForTier("team", 1), 5);
    assert.equal(computeSeatsForTier("team", 2), 10);
    assert.equal(computeSeatsForTier("team", 3), 15);
    assert.equal(computeSeatsForTier("team", 9), 45);
    assert.equal(computeSeatsForTier("team", 0), 5);
    assert.equal(computeSeatsForTier("pro", 1), 1);
    assert.equal(computeSeatsForTier("pro", 3), 3);
    assert.equal(computeSeatsForTier("site", 1), 50);
    assert.equal(computeSeatsForTier("site", 2), 100);

    const expandedUrls: string[] = [];
    const sessionQtyMap: Record<string, number> = {
      cs_test_team_q1: 1,
      cs_test_team_q3: 3,
      cs_test_team_q9: 9,
    };

    const mockFetch = (async (input: string | URL | Request) => {
      const url = String(input);
      expandedUrls.push(url);
      for (const [sid, qty] of Object.entries(sessionQtyMap)) {
        if (url.includes(`/v1/checkout/sessions/${sid}`) && url.includes("expand[]=line_items")) {
          return new Response(
            JSON.stringify({
              id: sid,
              payment_status: "paid",
              payment_link: "plink_team_live",
              amount_total: 99000 * qty,
              customer: `cus_${sid}`,
              subscription: {
                id: `sub_${sid}`,
                status: "active",
                current_period_end: Math.floor(Date.now() / 1000) + 365 * 86400,
                items: {
                  data: [
                    {
                      quantity: qty,
                      price: { id: "price_team_annual", unit_amount: 99000 },
                    },
                  ],
                },
              },
              customer_details: { email: `team-${qty}@example.com`, name: `Team ${qty}x Ltd` },
              line_items: {
                data: [
                  {
                    quantity: qty,
                    price: { id: "price_team_annual", unit_amount: 99000 },
                  },
                ],
              },
            }),
            { status: 200 },
          );
        }
      }
      return new Response(JSON.stringify({ error: { message: `unexpected mock url: ${url}` } }), {
        status: 404,
      });
    }) as typeof fetch;

    const env = makeEnv({
      __fetch: mockFetch,
      PLANS: JSON.stringify({ plink_team_live: "team" }),
    });

    const cases: Array<{ sessionId: string; quantity: number; expectedSeats: number }> = [
      { sessionId: "cs_test_team_q1", quantity: 1, expectedSeats: 5 },
      { sessionId: "cs_test_team_q3", quantity: 3, expectedSeats: 15 },
      { sessionId: "cs_test_team_q9", quantity: 9, expectedSeats: 45 },
    ];

    for (const c of cases) {
      // Simulate real Stripe checkout.session.completed webhook where line_items is omitted
      const webhookEvent = {
        id: `evt_team_${c.quantity}`,
        type: "checkout.session.completed",
        data: {
          object: {
            id: c.sessionId,
            payment_status: "paid",
            payment_link: "plink_team_live",
            amount_total: 99000 * c.quantity,
            customer: `cus_${c.sessionId}`,
            subscription: `sub_${c.sessionId}`,
            customer_details: { email: `team-${c.quantity}@example.com`, name: `Team ${c.quantity}x Ltd` },
          },
        },
      };
      const res = await handleRequest(await signedWebhookRequest(webhookEvent), env);
      assert.equal(res.status, 200);

      const retRes = await handleRequest(
        new Request(`http://127.0.0.1:8787/api/licence/retrieve?session_id=${c.sessionId}`),
        env,
      );
      assert.equal(retRes.status, 200);
      const ret = (await retRes.json()) as {
        tier: string;
        seats: number;
        licence_key: string;
      };
      assert.equal(ret.tier, "team", `quantity=${c.quantity} must stay on team tier even when total >= £3,900`);
      assert.equal(ret.seats, c.expectedSeats, `expected ${c.expectedSeats} seats for quantity=${c.quantity}`);

      const verified = await verifyLicenceToken(ret.licence_key, DEV_PUB_HEX);
      assert.equal(verified.valid, true);
      assert.equal(verified.claims?.tier, "team");
      assert.equal(verified.claims?.seats, c.expectedSeats);
    }

    assert.equal(
      expandedUrls.filter((u) => u.includes("expand[]=line_items")).length,
      3,
      "expected expand[]=line_items fetch for each webhook missing line_items",
    );
  });

  it("re-mints exact seats on Team subscription quantity update (1 -> 4 -> 20 seats) and preserves on invoice.paid", async () => {
    let liveSubQty = 1;
    const periodEnd = Math.floor(Date.now() / 1000) + 365 * 86400;
    const renewedPeriodEnd = periodEnd + 365 * 86400;

    const mockFetch = (async (input: string | URL | Request) => {
      const url = String(input);
      if (url.includes("/v1/subscriptions/sub_team_scale_001")) {
        return new Response(
          JSON.stringify({
            id: "sub_team_scale_001",
            customer: "cus_team_scale_001",
            status: "active",
            current_period_end: renewedPeriodEnd,
            items: {
              data: [
                {
                  quantity: liveSubQty,
                  price: { id: "price_team_annual", unit_amount: 99000 },
                },
              ],
            },
          }),
          { status: 200 },
        );
      }
      return new Response(JSON.stringify({ error: { message: `unexpected mock url: ${url}` } }), {
        status: 404,
      });
    }) as typeof fetch;

    const env = makeEnv({ __fetch: mockFetch });

    // 1. Initial 1x Team checkout (5 seats) with inline line_items
    const checkoutEvent = {
      id: "evt_scale_checkout_1",
      type: "checkout.session.completed",
      data: {
        object: {
          id: "cs_team_scale_001",
          payment_status: "paid",
          customer: "cus_team_scale_001",
          subscription: "sub_team_scale_001",
          customer_details: { email: "ops@teamscale.example", name: "TeamScale Ltd" },
          line_items: {
            data: [{ quantity: 1, price: { id: "price_team_annual", unit_amount: 99000 } }],
          },
        },
      },
    };
    const rCheckout = await handleRequest(await signedWebhookRequest(checkoutEvent), env);
    assert.equal(rCheckout.status, 200);

    const rInit = await handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/retrieve?session_id=cs_team_scale_001"),
      env,
    );
    const init = (await rInit.json()) as { licence_id: string; tier: string; seats: number; licence_key: string };
    assert.equal(init.tier, "team");
    assert.equal(init.seats, 5);

    // 2. customer.subscription.created arrives with quantity=2 -> syncs to 10 seats
    liveSubQty = 2;
    const createdEvent = {
      id: "evt_scale_sub_created",
      type: "customer.subscription.created",
      data: {
        object: {
          id: "sub_team_scale_001",
          customer: "cus_team_scale_001",
          status: "active",
          current_period_end: periodEnd,
          items: {
            data: [{ quantity: 2, price: { id: "price_team_annual", unit_amount: 99000 } }],
          },
        },
      },
    };
    const rCreated = await handleRequest(await signedWebhookRequest(createdEvent), env);
    assert.equal(rCreated.status, 200);
    const rAfterCreated = await handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/retrieve?session_id=cs_team_scale_001"),
      env,
    );
    const afterCreated = (await rAfterCreated.json()) as { licence_id: string; seats: number; licence_key: string };
    assert.equal(afterCreated.licence_id, init.licence_id);
    assert.equal(afterCreated.seats, 10);

    // 3. Billing Portal upgrade: quantity 1/2 -> 4 packs -> 20 seats
    liveSubQty = 4;
    const updEvent = {
      id: "evt_scale_sub_upd_4",
      type: "customer.subscription.updated",
      data: {
        object: {
          id: "sub_team_scale_001",
          customer: "cus_team_scale_001",
          status: "active",
          current_period_end: periodEnd,
          items: {
            data: [{ quantity: 4, price: { id: "price_team_annual", unit_amount: 99000 } }],
          },
        },
      },
    };
    const rUpd = await handleRequest(await signedWebhookRequest(updEvent), env);
    assert.equal(rUpd.status, 200);

    const rAfterUpd = await handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/retrieve?session_id=cs_team_scale_001"),
      env,
    );
    const afterUpd = (await rAfterUpd.json()) as { licence_id: string; tier: string; seats: number; licence_key: string };
    assert.equal(afterUpd.licence_id, init.licence_id);
    assert.equal(afterUpd.tier, "team");
    assert.equal(afterUpd.seats, 20);
    const verifiedUpd = await verifyLicenceToken(afterUpd.licence_key, DEV_PUB_HEX);
    assert.equal(verifiedUpd.valid, true);
    assert.equal(verifiedUpd.claims?.seats, 20);

    // 4. Annual renewal invoice.paid keeps 20 seats (4 packs)
    const invEvent = {
      id: "evt_scale_inv_paid",
      type: "invoice.paid",
      data: {
        object: {
          subscription: "sub_team_scale_001",
          customer: "cus_team_scale_001",
          lines: { data: [{ quantity: 4, period: { end: renewedPeriodEnd } }] },
        },
      },
    };
    const rInv = await handleRequest(await signedWebhookRequest(invEvent), env);
    assert.equal(rInv.status, 200);

    const rAfterInv = await handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/retrieve?session_id=cs_team_scale_001"),
      env,
    );
    const afterInv = (await rAfterInv.json()) as { licence_id: string; tier: string; seats: number; licence_key: string };
    assert.equal(afterInv.licence_id, init.licence_id);
    assert.equal(afterInv.seats, 20);
    const verifiedInv = await verifyLicenceToken(afterInv.licence_key, DEV_PUB_HEX);
    assert.equal(verifiedInv.valid, true);
    assert.equal(verifiedInv.claims?.seats, 20);
  });

  async function mintPro(env: WorkerEnv, id: string, email: string, livemode = false): Promise<string> {
    const res = await handleRequest(
      await signedWebhookRequest({
        id: `evt_${id}`,
        type: "checkout.session.completed",
        livemode,
        data: {
          object: {
            id: `cs_${id}`,
            payment_status: "paid",
            customer: `cus_${id}`,
            customer_details: { email },
            metadata: { tier: "pro" },
            line_items: { data: [{ quantity: 1, price: { id: "price_pro_annual" } }] },
          },
        },
      }),
      env,
    );
    assert.equal(res.status, 200);
    return ((await res.json()) as { licence_id: string }).licence_id;
  }
  const get = (env: WorkerEnv, path: string) =>
    handleRequest(new Request(`http://127.0.0.1:8787${path}`), env);
  const resend = (env: WorkerEnv, email: string) =>
    handleRequest(
      new Request("http://127.0.0.1:8787/api/licence/resend", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ email }),
      }),
      env,
    );

  it("does not answer a licence id lookup or leak the session id that unlocks the key", async () => {
    const env = makeEnv();
    const licenceId = await mintPro(env, "leak_1", "owner@example.com");

    const byId = await get(env, `/api/licence/status?licence_id=${licenceId}`);
    assert.equal(byId.status, 400);
    const unknown = await get(env, "/api/licence/status?licence_id=BFL-2026-000000");
    assert.equal(unknown.status, 400);
    assert.equal(await byId.text(), await unknown.text(), "issued and unknown ids must look the same");

    const bySession = await get(env, "/api/licence/status?session_id=cs_leak_1");
    assert.equal(bySession.status, 200);
    const text = await bySession.text();
    assert.ok(text.includes(licenceId));
    for (const secret of ["cs_leak_1", "owner@example.com", "BFL1.", "stripe_"]) {
      assert.ok(!text.includes(secret), `status response must not contain ${secret}`);
    }
  });

  it("keeps purchases apart that shared a six-digit licence id", async () => {
    const old = (seed: string): number => {
      let hash = 2166136261;
      for (let i = 0; i < seed.length; i++) hash = Math.imul(hash ^ seed.charCodeAt(i), 16777619);
      return (hash >>> 0) % 1_000_000;
    };
    const seen = new Map<number, string>();
    let pair: [string, string] | undefined;
    for (let i = 0; !pair && i < 100_000; i++) {
      const id = `collide_${i}`;
      const n = old(`cs_${id}`);
      const other = seen.get(n);
      if (other) pair = [other, id];
      seen.set(n, id);
    }
    assert.ok(pair, "expected a collision under the old scheme");
    const env = makeEnv();
    const a = await mintPro(env, pair[0], "first@example.com");
    const b = await mintPro(env, pair[1], "second@example.com");
    assert.notEqual(a, b);
    const first = (await (await get(env, `/api/licence/retrieve?session_id=cs_${pair[0]}`)).json()) as {
      holder_email: string;
    };
    assert.equal(first.holder_email, "first@example.com");
  });

  it("gives the same live resend answer for holders and strangers, and never claims an unsent email", async () => {
    const live = { STRIPE_KEY: "rk_live_test_resend", ALLOW_LIVE_STRIPE: "1" };
    const sent: Parameters<NonNullable<WorkerEnv["EMAIL"]>["send"]>[0][] = [];
    let mailerDown = false;
    const env = makeEnv({
      ...live,
      EMAIL_FROM: "Bifolio <licence@mail.example.com>",
      EMAIL_REPLY_TO: "support@example.com",
      EMAIL: {
        send: async (message) => {
          if (mailerDown) throw new Error("internal detail");
          sent.push(message);
          return { messageId: "m1" };
        },
      },
    });
    await mintPro(env, "resend_1", "holder@example.com", true);
    const holder = await resend(env, "holder@example.com");
    const stranger = await resend(env, "stranger@example.com");
    assert.equal(holder.status, stranger.status);
    assert.equal(await holder.text(), await stranger.text());
    assert.equal(sent.length, 1);
    assert.equal(sent[0]!.to, "holder@example.com");
    assert.deepEqual(sent[0]!.from, { name: "Bifolio", email: "licence@mail.example.com" });
    assert.equal(sent[0]!.replyTo, "support@example.com");
    const record = (await (await get(env, "/api/licence/retrieve?session_id=cs_resend_1")).json()) as {
      licence_key: string;
    };
    assert.ok(sent[0]!.text.includes(record.licence_key), "the email must carry the whole key");

    mailerDown = true;
    const failed = await resend(env, "holder@example.com");
    assert.equal(failed.status, 502);
    assert.ok(!(await failed.text()).includes("internal detail"));
    mailerDown = false;

    // One inbox gets at most three an hour, and the answer does not change.
    for (let i = 0; i < 5; i++) {
      assert.equal((await resend(env, "holder@example.com")).status, 200);
    }
    assert.equal(sent.length, 3);

    const noMailer = await resend(makeEnv(live), "holder@example.com");
    assert.equal(noMailer.status, 503);
    assert.match(((await noMailer.json()) as { error: string }).error, /support@bifolio\.io/);
  });

  it("rate limits the licence routes per client and leaves health and webhooks alone", async () => {
    const keys: string[] = [];
    const env = makeEnv({
      LICENCE_RATE_LIMITER: {
        limit: async ({ key }) => {
          keys.push(key);
          return { success: false };
        },
      },
    });
    for (const path of ["/claim?session_id=x", "/api/licence/status?session_id=x", "/api/licence/retrieve?session_id=x"]) {
      assert.equal((await get(env, path)).status, 429, path);
    }
    assert.equal((await resend(env, "a@b.co")).status, 429);
    assert.equal(keys.length, 4);
    assert.equal((await get(env, "/health")).status, 200);
    await mintPro(env, "limited_1", "ok@example.com");
    assert.equal(keys.length, 4);
  });

  it("mints nothing for another product sold through the same Stripe account", async () => {
    const other = {
      id: "cs_other_1",
      mode: "payment",
      payment_status: "paid",
      amount_total: 99000,
      payment_link: "plink_other_product",
      customer: "cus_shared",
      customer_details: { email: "buyer@example.com" },
      metadata: { product: "other", tier: "pro" },
      line_items: { data: [{ quantity: 1, price: { id: "price_other", unit_amount: 99000 } }] },
    };
    const env = makeEnv({
      __fetch: (async () => new Response(JSON.stringify(other), { status: 200 })) as typeof fetch,
    });
    const store = env.__memoryStore as MemoryStorageBackend;
    const event = (id: string, type: string, object: Record<string, unknown>) =>
      signedWebhookRequest({ id, type, data: { object } });

    const res = await handleRequest(await event("evt_other", "checkout.session.completed", other), env);
    assert.equal(res.status, 200);
    assert.equal(((await res.json()) as { outcome: string }).outcome, "ignored_other_product");
    assert.equal((await get(env, "/api/licence/retrieve?session_id=cs_other_1")).status, 404);
    assert.equal((await get(env, "/claim?session_id=cs_other_1")).status, 404);
    assert.ok(![...store.data.keys()].some((k) => k.startsWith("licence:")));

    // The same customer holds Bifolio too: the other product's events must not touch it.
    await mintPro(env, "shared", "buyer@example.com");
    const before = await (await get(env, "/api/licence/retrieve?session_id=cs_shared")).text();
    const otherSub = {
      id: "sub_other",
      customer: "cus_shared",
      status: "canceled",
      items: { data: [{ quantity: 9, price: { id: "price_other" } }] },
    };
    for (const type of ["created", "updated", "deleted"]) {
      await handleRequest(await event(`evt_s_${type}`, `customer.subscription.${type}`, otherSub), env);
    }
    await handleRequest(
      await event("evt_inv_other", "invoice.paid", { customer: "cus_shared", subscription: "sub_other" }),
      env,
    );
    assert.equal(await (await get(env, "/api/licence/retrieve?session_id=cs_shared")).text(), before);
  });

  it("asks Stripe to retry when it cannot tell what was bought", async () => {
    const env = makeEnv();
    const res = await handleRequest(
      await signedWebhookRequest({
        id: "evt_unknown",
        type: "checkout.session.completed",
        data: { object: { id: "cs_unknown", payment_status: "paid", metadata: { tier: "pro" } } },
      }),
      env,
    );
    assert.equal(res.status, 500);
    assert.equal((await get(env, "/api/licence/status?session_id=cs_unknown")).status, 404);
  });
});
