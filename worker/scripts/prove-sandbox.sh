#!/usr/bin/env bash
# Reproducible End-to-End Stripe Sandbox Proof for Bifolio Billing Worker + CLI.
#
# Prerequisites:
# - `stripe` CLI authenticated to the ALGD Tests sandbox (acct_1UKdiKRCupACf0ZE)
# - `node` >= 22, `python3` with `playwright`, `jq`, `curl`
# - Compiled `bifolio` binary (defaults to $BIFOLIO_BIN or target/release/bifolio)
#
# Security:
# - Contains ZERO secrets, private keys, or live Stripe credentials.
# - Captures `stripe listen --print-secret` in memory only and never logs it.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKER_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$WORKER_DIR/.." && pwd)"

BIFOLIO_BIN="${BIFOLIO_BIN:-$REPO_ROOT/target/release/bifolio}"
OUT_FILE="${OUT_FILE:-$REPO_ROOT/bench/out/stripe_sandbox_e2e.json}"
PORT="${PORT:-8787}"
PROXY_PORT="${PROXY_PORT:-12111}"

# Deterministic dev-1 Ed25519 sandbox seed matching bifolio-licence's embedded DEV_PUBLIC_KEY_BYTES.
# NEVER used in production (production rotates to an offline HSM/secret-store key_id).
SANDBOX_ED25519_SEED="${SANDBOX_ED25519_SEED:-0000000000000000000000000000000000000000000000000000000000000000}"

# Sandbox plan objects (overridable via env; created idempotently if omitted)
PRO_PRICE_ID="${STRIPE_PRICE_PRO:-}"
TEAM_PRICE_ID="${STRIPE_PRICE_TEAM:-}"
SITE_PRICE_ID="${STRIPE_PRICE_SITE:-}"
PRO_PLINK_ID="${STRIPE_PLINK_PRO:-}"
PRO_PLINK_URL="${STRIPE_PLINK_PRO_URL:-}"
TEAM_PLINK_ID="${STRIPE_PLINK_TEAM:-}"
SITE_PLINK_ID="${STRIPE_PLINK_SITE:-}"

if [[ ! -x "$BIFOLIO_BIN" ]]; then
  echo "error: bifolio binary not executable at $BIFOLIO_BIN" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d -t bifolio_stripe_e2e_XXXXXX)"
PROXY_PID=""
WORKER_PID=""
LISTEN_PID=""

cleanup() {
  for pid in "$LISTEN_PID" "$WORKER_PID" "$PROXY_PID"; do
    if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
      kill "$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
    fi
  done
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

# 1. Verify Stripe CLI is pointed at ALGD Tests sandbox (never live)
ACCOUNT_JSON="$(stripe get /v1/account 2>/dev/null)"
ACCOUNT_ID="$(printf '%s' "$ACCOUNT_JSON" | jq -r '.id')"
ACCOUNT_NAME="$(printf '%s' "$ACCOUNT_JSON" | jq -r '.settings.dashboard.display_name // "ALGD Tests"')"
if [[ "$ACCOUNT_ID" != "acct_1UKdiKRCupACf0ZE" ]]; then
  echo "error: refusing to run sandbox proof against unexpected Stripe account '$ACCOUNT_ID' (expected ALGD Tests acct_1UKdiKRCupACf0ZE)" >&2
  exit 1
fi

# 2. Ensure sandbox prices/payment link exist (create if not supplied via env)
if [[ -z "$PRO_PRICE_ID" || -z "$PRO_PLINK_URL" ]]; then
  P_PRO="$(stripe products create --name="Bifolio Pro (sandbox)" -d "metadata[tier]=pro" 2>/dev/null | jq -r .id)"
  PRO_PRICE_ID="$(stripe prices create --product="$P_PRO" --currency=gbp --unit-amount=29000 -d "recurring[interval]=year" -d "recurring[usage_type]=licensed" -d "metadata[tier]=pro" 2>/dev/null | jq -r .id)"
  PL_JSON="$(stripe payment_links create -d "line_items[0][price]=$PRO_PRICE_ID" -d "line_items[0][quantity]=1" -d "metadata[tier]=pro" -d "subscription_data[metadata][tier]=pro" -d "after_completion[type]=redirect" -d "after_completion[redirect][url]=http://127.0.0.1:${PORT}/claim?session_id={CHECKOUT_SESSION_ID}" 2>/dev/null)"
  PRO_PLINK_ID="$(printf '%s' "$PL_JSON" | jq -r .id)"
  PRO_PLINK_URL="$(printf '%s' "$PL_JSON" | jq -r .url)"
fi
if [[ -z "$TEAM_PRICE_ID" ]]; then
  P_TEAM="$(stripe products create --name="Bifolio Team (sandbox)" -d "metadata[tier]=team" 2>/dev/null | jq -r .id)"
  TEAM_PRICE_ID="$(stripe prices create --product="$P_TEAM" --currency=gbp --unit-amount=99000 -d "recurring[interval]=year" -d "recurring[usage_type]=licensed" -d "metadata[tier]=team" 2>/dev/null | jq -r .id)"
fi
if [[ -z "$SITE_PRICE_ID" ]]; then
  P_SITE="$(stripe products create --name="Bifolio Site (sandbox)" -d "metadata[tier]=site" 2>/dev/null | jq -r .id)"
  SITE_PRICE_ID="$(stripe prices create --product="$P_SITE" --currency=gbp --unit-amount=390000 -d "recurring[interval]=year" -d "recurring[usage_type]=licensed" -d "metadata[tier]=site" 2>/dev/null | jq -r .id)"
fi

PLANS_JSON="$(jq -cn \
  --arg pro_price "$PRO_PRICE_ID" \
  --arg team_price "$TEAM_PRICE_ID" \
  --arg site_price "$SITE_PRICE_ID" \
  --arg pro_plink "$PRO_PLINK_ID" \
  --arg team_plink "$TEAM_PLINK_ID" \
  --arg site_plink "$SITE_PLINK_ID" \
  '({($pro_price):"pro", ($team_price):"team", ($site_price):"site"}
   + (if $pro_plink != "" then {($pro_plink):"pro"} else {} end)
   + (if $team_plink != "" then {($team_plink):"team"} else {} end)
   + (if $site_plink != "" then {($site_plink):"site"} else {} end))')"

# 3. Capture Stripe CLI webhook signing secret without ever printing it
WHSEC="$(stripe listen --print-secret 2>/dev/null | tr -d '\r\n')"
if [[ -z "$WHSEC" ]]; then
  echo "error: failed to obtain Stripe CLI webhook secret" >&2
  exit 1
fi

# 4. Start CLI-backed GET proxy on 127.0.0.1:$PROXY_PORT
PROXY_SCRIPT="$HOME/.agents/skills/stripe-sandbox/cli-proxy.mjs"
node "$PROXY_SCRIPT" "$PROXY_PORT" >"$TMP_DIR/proxy.log" 2>&1 &
PROXY_PID=$!

# 5. Start Bifolio Billing Worker dev harness on 127.0.0.1:$PORT
PORT="$PORT" \
HOST="127.0.0.1" \
STRIPE_KEY="via-proxy" \
STRIPE_CONTEXT="" \
STRIPE_API="http://127.0.0.1:${PROXY_PORT}" \
STRIPE_WEBHOOK_SECRET="$WHSEC" \
ALLOW_LIVE_STRIPE="0" \
ED25519_PRIVATE_KEY_HEX="$SANDBOX_ED25519_SEED" \
LICENCE_KEY_ID="dev-1" \
STRIPE_PRICE_PRO="$PRO_PRICE_ID" \
STRIPE_PRICE_TEAM="$TEAM_PRICE_ID" \
STRIPE_PRICE_SITE="$SITE_PRICE_ID" \
PLANS="$PLANS_JSON" \
PUBLIC_BASE_URL="http://127.0.0.1:${PORT}" \
  node "$WORKER_DIR/src/dev-server.ts" >"$TMP_DIR/worker.log" 2>&1 &
WORKER_PID=$!

# Wait for Worker /health
for _ in $(seq 1 40); do
  if curl -sf "http://127.0.0.1:${PORT}/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.25
done
curl -sf "http://127.0.0.1:${PORT}/health" >/dev/null

# 6. Start `stripe listen` forwarding real sandbox webhooks to Worker
stripe listen \
  --events checkout.session.completed,customer.subscription.created,customer.subscription.updated,customer.subscription.deleted,invoice.paid \
  --forward-to "http://127.0.0.1:${PORT}/api/webhook" \
  >"$TMP_DIR/listen.log" 2>&1 &
LISTEN_PID=$!
sleep 3

# 7. Complete real 4242 test payment in headless Playwright
PAY_JSON="$(python3 "$SCRIPT_DIR/pay-sandbox-link.py" "$PRO_PLINK_URL" "http://127.0.0.1:${PORT}/claim" "sandbox-e2e@bifolio.example")"
SESSION_ID="$(printf '%s' "$PAY_JSON" | jq -r '.session_id')"
CLAIMED_KEY="$(printf '%s' "$PAY_JSON" | jq -r '.licence_key')"

if [[ -z "$SESSION_ID" || "$CLAIMED_KEY" != BFL1.* ]]; then
  echo "error: Playwright checkout did not return a valid session_id and BFL1 licence key" >&2
  exit 1
fi

# Give Stripe CLI webhook forwarder a moment to deliver checkout.session.completed + invoice.paid
sleep 4

# 8. Retrieve licence record from Worker API
RETRIEVE_JSON="$(curl -sf "http://127.0.0.1:${PORT}/api/licence/retrieve?session_id=${SESSION_ID}")"
LICENCE_ID="$(printf '%s' "$RETRIEVE_JSON" | jq -r '.licence_id')"
SUB_ID="$(printf '%s' "$RETRIEVE_JSON" | jq -r '.stripe_subscription_id')"
PRO_KEY="$(printf '%s' "$RETRIEVE_JSON" | jq -r '.licence_key')"

# 9. Verify minted Pro Ed25519 key with REAL compiled `bifolio` CLI binary!
CLI_VERIFY_PRO="$("$BIFOLIO_BIN" licence verify "$PRO_KEY" --json)"
CLI_STATUS_PRO="$("$BIFOLIO_BIN" licence status --key "$PRO_KEY" --json)"
PRO_CLI_STATUS="$(printf '%s' "$CLI_VERIFY_PRO" | jq -r '.status')"
PRO_CLI_TIER="$(printf '%s' "$CLI_VERIFY_PRO" | jq -r '.detail.tier')"
if [[ "$PRO_CLI_STATUS" != "valid" || "$PRO_CLI_TIER" != "pro" ]]; then
  echo "error: bifolio CLI did not verify Pro key as valid/pro" >&2
  exit 1
fi

# 10. Test lost-key resend flow
RESEND_JSON="$(curl -sf -X POST "http://127.0.0.1:${PORT}/api/licence/resend" \
  -H "content-type: application/json" \
  -d '{"email":"sandbox-e2e@bifolio.example"}')"
RESEND_SENT="$(printf '%s' "$RESEND_JSON" | jq -r '.sent')"

# 11. Trigger real customer.subscription.updated (upgrade Pro -> Team via metadata update)
SUB_UPDATE_OUT="$(stripe subscriptions update "$SUB_ID" -d "metadata[tier]=team" 2>/dev/null)"
UPDATED_SUB_OK="false"
for _ in $(seq 1 24); do
  ST_JSON="$(curl -sf "http://127.0.0.1:${PORT}/api/licence/status?subscription_id=${SUB_ID}" || echo '{}')"
  CUR_TIER="$(printf '%s' "$ST_JSON" | jq -r '.tier // empty')"
  if [[ "$CUR_TIER" == "team" ]]; then
    UPDATED_SUB_OK="true"
    break
  fi
  sleep 0.5
done

UPGRADED_RETRIEVE="$(curl -sf "http://127.0.0.1:${PORT}/api/licence/retrieve?session_id=${SESSION_ID}")"
TEAM_KEY="$(printf '%s' "$UPGRADED_RETRIEVE" | jq -r '.licence_key')"
CLI_VERIFY_TEAM="$("$BIFOLIO_BIN" licence verify "$TEAM_KEY" --json)"
TEAM_CLI_TIER="$(printf '%s' "$CLI_VERIFY_TEAM" | jq -r '.detail.tier')"

# 12. Cancel sandbox subscription (`--confirm </dev/null` per stripe-sandbox rules) -> customer.subscription.deleted
stripe delete "/v1/subscriptions/${SUB_ID}" --confirm </dev/null >/dev/null 2>&1
CANCELED_OK="false"
FINAL_STATUS_JSON="{}"
for _ in $(seq 1 24); do
  FINAL_STATUS_JSON="$(curl -sf "http://127.0.0.1:${PORT}/api/licence/status?subscription_id=${SUB_ID}" || echo '{}')"
  CUR_ACTIVE="$(printf '%s' "$FINAL_STATUS_JSON" | jq -r '.active')"
  CUR_STATUS="$(printf '%s' "$FINAL_STATUS_JSON" | jq -r '.status')"
  if [[ "$CUR_ACTIVE" == "false" && "$CUR_STATUS" == "canceled" ]]; then
    CANCELED_OK="true"
    break
  fi
  sleep 0.5
done

# 13. Inspect Stripe events (sanitized summary — no secrets) and webhook HTTP 200 log count
STRIPE_EVENTS_JSON="$(stripe get "/v1/events?limit=12" 2>/dev/null | jq -c '[.data[] | {id, type, pending_webhooks, created}]')"
WEBHOOK_200_COUNT="$(grep -Ec '<--[[:space:]]+\[200\] POST .*/api/webhook' "$TMP_DIR/listen.log" || true)"

mkdir -p "$(dirname "$OUT_FILE")"
jq -n \
  --arg timestamp "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg account_id "$ACCOUNT_ID" \
  --arg account_name "$ACCOUNT_NAME" \
  --arg pro_price "$PRO_PRICE_ID" \
  --arg team_price "$TEAM_PRICE_ID" \
  --arg site_price "$SITE_PRICE_ID" \
  --arg pro_plink "$PRO_PLINK_ID" \
  --arg pro_plink_url "$PRO_PLINK_URL" \
  --arg session_id "$SESSION_ID" \
  --arg subscription_id "$SUB_ID" \
  --arg licence_id "$LICENCE_ID" \
  --argjson cli_verify_pro "$CLI_VERIFY_PRO" \
  --argjson cli_status_pro "$CLI_STATUS_PRO" \
  --argjson cli_verify_team "$CLI_VERIFY_TEAM" \
  --argjson resend "$RESEND_JSON" \
  --argjson final_status "$FINAL_STATUS_JSON" \
  --argjson recent_events "$STRIPE_EVENTS_JSON" \
  --argjson webhook_200_count "$WEBHOOK_200_COUNT" \
  --argjson updated_ok "$UPDATED_SUB_OK" \
  --argjson canceled_ok "$CANCELED_OK" \
  --argjson resend_ok "$( [[ "$RESEND_SENT" == "true" ]] && echo true || echo false )" \
  '{
    passed: ($cli_verify_pro.status == "valid" and $cli_verify_pro.detail.tier == "pro" and $updated_ok and $cli_verify_team.detail.tier == "team" and $canceled_ok and $resend_ok and ($webhook_200_count >= 3)),
    cli_activated: ($cli_verify_pro.status == "valid" and $cli_status_pro.status == "valid"),
    verified_at: $timestamp,
    stripe_sandbox: {
      account_id: $account_id,
      display_name: $account_name,
      prices: { pro: $pro_price, team: $team_price, site: $site_price },
      pro_payment_link_id: $pro_plink,
      pro_payment_link_url: $pro_plink_url,
      checkout_session_id: $session_id,
      subscription_id: $subscription_id,
      webhook_http_200_deliveries: $webhook_200_count,
      recent_events: $recent_events
    },
    licence_lifecycle: {
      licence_id: $licence_id,
      cli_verify_pro: $cli_verify_pro,
      cli_status_pro: $cli_status_pro,
      resend_check: $resend,
      subscription_updated_to_team: $updated_ok,
      cli_verify_team_after_update: $cli_verify_team,
      subscription_deleted_revoked: $canceled_ok,
      final_worker_status: $final_status
    }
  }' > "$OUT_FILE"

cat "$OUT_FILE"
jq -e '.passed == true and .cli_activated == true' "$OUT_FILE" >/dev/null
