//! Billing, offline Ed25519 licence activation, and Stripe webhook verification with live-key guard
//! and idempotent event replay protection.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use bifolio_core::{LicenceStatus, LicenceTier, LicenceVerifier};
use bifolio_licence::Ed25519LicenceVerifier;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::auth::{AuthContext, Role, ct_eq, hex_decode, hex_encode, hmac_sha256};
use crate::db::{NewAuditLogInput, TenantRecord, str_to_tier};
use crate::error::{ApiError, ApiResult};

/// Subscription & quota summary for `GET /api/v1/billing/subscription`.
#[derive(Debug, Serialize)]
pub struct SubscriptionResponse {
    pub tenant: TenantRecord,
    pub seats_used: u32,
    pub seat_limit: u32,
    pub max_segments_per_file: Option<usize>,
    pub allows_pro_features: bool,
    pub allows_team_features: bool,
    pub allows_site_features: bool,
}

/// Request body for `POST /api/v1/billing/licence`.
#[derive(Debug, Deserialize)]
pub struct ApplyLicenceRequest {
    pub licence_key: String,
}

/// Response for `POST /api/v1/billing/licence`.
#[derive(Debug, Serialize)]
pub struct ApplyLicenceResponse {
    pub status: LicenceStatus,
    pub tenant: TenantRecord,
}

/// Response for `POST /api/v1/billing/webhook`.
#[derive(Debug, Serialize)]
pub struct WebhookResponse {
    pub received: bool,
    pub event_id: String,
    pub event_type: String,
    pub idempotent_replay: bool,
    pub tenant_id: Option<String>,
    pub updated_plan: Option<LicenceTier>,
    pub updated_seats: Option<u32>,
}

/// Minimal strongly-typed view of a Stripe webhook event envelope.
#[derive(Debug, Deserialize)]
struct StripeEventEnvelope {
    id: String,
    #[serde(rename = "type")]
    event_type: String,
    #[serde(default)]
    livemode: bool,
    data: StripeEventData,
}

#[derive(Debug, Deserialize)]
struct StripeEventData {
    object: serde_json::Value,
}

/// `GET /api/v1/billing/subscription` — view tenant plan, seat quota, and feature gates (Admin/Manager).
pub async fn get_subscription(
    State(state): State<AppState>,
    auth: AuthContext,
) -> ApiResult<Json<SubscriptionResponse>> {
    auth.require(
        Role::can_view_audit_logs,
        "view subscription and billing details",
    )?;

    let tenant = state
        .db
        .get_tenant(&auth.tenant_id)?
        .ok_or_else(|| ApiError::NotFound("tenant not found".to_string()))?;
    let seats_used = state.db.count_active_members(&auth.tenant_id)?;

    Ok(Json(SubscriptionResponse {
        seat_limit: tenant.seat_limit,
        seats_used,
        max_segments_per_file: tenant.plan.max_segments_per_file(),
        allows_pro_features: tenant.plan.allows_pro_features(),
        allows_team_features: tenant.plan.allows_team_features(),
        allows_site_features: tenant.plan.allows_site_features(),
        tenant,
    }))
}

/// `POST /api/v1/billing/licence` — Admin-only activation of a signed offline Ed25519 licence key.
pub async fn apply_licence(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<ApplyLicenceRequest>,
) -> ApiResult<Json<ApplyLicenceResponse>> {
    auth.require(Role::can_manage_billing, "apply a commercial licence key")?;

    let key = req.licence_key.trim();
    if key.is_empty() {
        return Err(ApiError::BadRequest(
            "licence_key must not be empty".to_string(),
        ));
    }

    let verifier = Ed25519LicenceVerifier::default();
    let now = Utc::now().to_rfc3339();
    let status = verifier.verify(key, &now);

    let (tier, seats) = match &status {
        LicenceStatus::Valid(claims) => (claims.tier, claims.seats.max(1)),
        LicenceStatus::Expired {
            claims,
            grace_days_remaining,
        } if *grace_days_remaining > 0 => (claims.tier, claims.seats.max(1)),
        LicenceStatus::Expired { .. } => {
            return Err(ApiError::BadRequest(
                "licence key has expired beyond grace window".to_string(),
            ));
        }
        LicenceStatus::InvalidSignature(msg) | LicenceStatus::Malformed(msg) => {
            return Err(ApiError::BadRequest(format!("invalid licence key: {msg}")));
        }
        LicenceStatus::Missing => {
            return Err(ApiError::BadRequest("licence key is missing".to_string()));
        }
    };

    let tenant = state
        .db
        .update_tenant_licence(&auth.tenant_id, tier, seats, key)?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "billing.licence_applied",
        resource_type: "tenant",
        resource_id: Some(&auth.tenant_id),
        detail: serde_json::json!({ "plan": tenant.plan, "seat_limit": tenant.seat_limit }),
        ip_addr: None,
    });

    Ok(Json(ApplyLicenceResponse { status, tenant }))
}

/// Compute a valid Stripe `Stripe-Signature` header value (`t=<ts>,v1=<hex>`) for a payload.
/// Useful for both signature verification tests and local Stripe webhook harness tooling.
pub fn compute_stripe_signature_header(secret: &str, timestamp: i64, payload: &[u8]) -> String {
    let mut signed = Vec::with_capacity(32 + payload.len());
    signed.extend_from_slice(timestamp.to_string().as_bytes());
    signed.push(b'.');
    signed.extend_from_slice(payload);
    let mac = hmac_sha256(secret.as_bytes(), &signed);
    format!("t={timestamp},v1={}", hex_encode(&mac))
}

/// Verify a Stripe `Stripe-Signature` header using HMAC-SHA256 in constant time and enforce
/// replay window tolerance against `now_unix`.
pub fn verify_stripe_signature(
    header_val: &str,
    payload: &[u8],
    secret: &str,
    now_unix: i64,
    tolerance_secs: i64,
) -> ApiResult<()> {
    let mut timestamp: Option<i64> = None;
    let mut v1_sigs: Vec<&str> = Vec::new();

    for part in header_val.split(',') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            match k.trim() {
                "t" => {
                    timestamp = v.trim().parse::<i64>().ok();
                }
                "v1" => {
                    v1_sigs.push(v.trim());
                }
                _ => {}
            }
        }
    }

    let ts = timestamp
        .ok_or_else(|| ApiError::Unauthorized("missing timestamp in Stripe-Signature".into()))?;
    if v1_sigs.is_empty() {
        return Err(ApiError::Unauthorized(
            "missing v1 signature in Stripe-Signature".into(),
        ));
    }

    if tolerance_secs > 0 && (now_unix - ts).abs() > tolerance_secs {
        return Err(ApiError::Unauthorized(
            "Stripe-Signature timestamp outside replay tolerance window".into(),
        ));
    }

    let mut signed = Vec::with_capacity(32 + payload.len());
    signed.extend_from_slice(ts.to_string().as_bytes());
    signed.push(b'.');
    signed.extend_from_slice(payload);
    let expected = hmac_sha256(secret.as_bytes(), &signed);

    let matched = v1_sigs.into_iter().any(|hex_sig| {
        hex_decode(hex_sig)
            .map(|decoded| ct_eq(&decoded, &expected))
            .unwrap_or(false)
    });

    if !matched {
        return Err(ApiError::Unauthorized(
            "Stripe-Signature HMAC verification failed".into(),
        ));
    }
    Ok(())
}

/// `POST /api/v1/billing/webhook` — verify Stripe signature, enforce live-mode guard,
/// deduplicate replays idempotently, and update tenant plan & seat quotas.
pub async fn stripe_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<WebhookResponse>> {
    // Enforce live-Stripe code guard on server configuration as well.
    state
        .config
        .validate_stripe_guard()
        .map_err(ApiError::Forbidden)?;

    let secret = state
        .config
        .stripe_webhook_secret
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ApiError::Internal("STRIPE_WEBHOOK_SECRET is not configured".to_string()))?;

    let sig_header = headers
        .get("stripe-signature")
        .ok_or_else(|| ApiError::Unauthorized("missing Stripe-Signature header".to_string()))?
        .to_str()
        .map_err(|_| ApiError::Unauthorized("invalid Stripe-Signature header".to_string()))?;

    let now = Utc::now().timestamp();
    verify_stripe_signature(
        sig_header,
        &body,
        secret,
        now,
        state.config.stripe_webhook_tolerance_secs,
    )?;

    let event: StripeEventEnvelope = serde_json::from_slice(&body)?;
    if event.id.trim().is_empty() {
        return Err(ApiError::BadRequest("Stripe event id is empty".to_string()));
    }

    // Live-mode webhook code guard: refuse `livemode: true` unless ALLOW_LIVE_STRIPE=1.
    if event.livemode && !state.config.allow_live_stripe {
        return Err(ApiError::Forbidden(
            "refusing live-mode Stripe webhook event without ALLOW_LIVE_STRIPE=1".to_string(),
        ));
    }

    let obj = &event.data.object;
    let tenant_id = resolve_webhook_tenant_id(&state, obj)?;
    let payload_hash = hex_encode(&Sha256::digest(&body));

    // Idempotent replay protection: if event_id was already recorded, succeed without re-applying.
    let is_new = state.db.record_stripe_event_if_new(
        &event.id,
        &event.event_type,
        tenant_id.as_deref(),
        &payload_hash,
    )?;
    if !is_new {
        return Ok(Json(WebhookResponse {
            received: true,
            event_id: event.id,
            event_type: event.event_type,
            idempotent_replay: true,
            tenant_id,
            updated_plan: None,
            updated_seats: None,
        }));
    }

    let mut updated_plan = None;
    let mut updated_seats = None;

    if let Some(ref tid) = tenant_id {
        let customer_id = obj.get("customer").and_then(|v| v.as_str());
        let subscription_id = obj
            .get("subscription")
            .and_then(|v| v.as_str())
            .or_else(|| {
                if event.event_type.starts_with("customer.subscription.") {
                    obj.get("id").and_then(|v| v.as_str())
                } else {
                    None
                }
            });

        match event.event_type.as_str() {
            "checkout.session.completed" | "customer.subscription.updated" | "invoice.paid" => {
                let status = obj
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("active");
                let (plan, seats) =
                    if matches!(status, "canceled" | "unpaid" | "incomplete_expired") {
                        (LicenceTier::Free, LicenceTier::Free.default_seats())
                    } else {
                        let plan = extract_plan_from_object(obj);
                        let seats = extract_seats_from_object(obj, plan);
                        (plan, seats)
                    };

                let updated =
                    state
                        .db
                        .update_tenant_plan(tid, plan, seats, customer_id, subscription_id)?;
                updated_plan = Some(updated.plan);
                updated_seats = Some(updated.seat_limit);

                let _ = state.db.append_audit_log(NewAuditLogInput {
                    tenant_id: tid,
                    actor_user_id: None,
                    actor_email: Some("stripe-webhook"),
                    action: "billing.plan_updated",
                    resource_type: "tenant",
                    resource_id: Some(tid),
                    detail: serde_json::json!({
                        "event_id": event.id,
                        "event_type": event.event_type,
                        "plan": updated.plan,
                        "seat_limit": updated.seat_limit,
                    }),
                    ip_addr: None,
                });
            }
            "customer.subscription.deleted" => {
                let plan = LicenceTier::Free;
                let seats = plan.default_seats();
                let updated =
                    state
                        .db
                        .update_tenant_plan(tid, plan, seats, customer_id, subscription_id)?;
                updated_plan = Some(updated.plan);
                updated_seats = Some(updated.seat_limit);

                let _ = state.db.append_audit_log(NewAuditLogInput {
                    tenant_id: tid,
                    actor_user_id: None,
                    actor_email: Some("stripe-webhook"),
                    action: "billing.subscription_canceled",
                    resource_type: "tenant",
                    resource_id: Some(tid),
                    detail: serde_json::json!({
                        "event_id": event.id,
                        "plan": updated.plan,
                        "seat_limit": updated.seat_limit,
                    }),
                    ip_addr: None,
                });
            }
            _ => {}
        }
    }

    Ok(Json(WebhookResponse {
        received: true,
        event_id: event.id,
        event_type: event.event_type,
        idempotent_replay: false,
        tenant_id,
        updated_plan,
        updated_seats,
    }))
}

fn resolve_webhook_tenant_id(
    state: &AppState,
    obj: &serde_json::Value,
) -> ApiResult<Option<String>> {
    if let Some(tid) = obj
        .get("metadata")
        .and_then(|m| m.get("tenant_id"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return Ok(Some(tid.to_string()));
    }
    if let Some(ref_id) = obj
        .get("client_reference_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return Ok(Some(ref_id.to_string()));
    }
    if let Some(cust) = obj.get("customer").and_then(|v| v.as_str())
        && let Some(tenant) = state.db.find_tenant_by_stripe_customer(cust)?
    {
        return Ok(Some(tenant.id));
    }
    Ok(None)
}

fn extract_plan_from_object(obj: &serde_json::Value) -> LicenceTier {
    if let Some(tier_s) = obj
        .get("metadata")
        .and_then(|m| m.get("plan").or_else(|| m.get("tier")))
        .and_then(|v| v.as_str())
    {
        return str_to_tier(tier_s);
    }
    if let Some(price_tier) = obj
        .pointer("/items/data/0/price/metadata/tier")
        .and_then(|v| v.as_str())
    {
        return str_to_tier(price_tier);
    }
    LicenceTier::Pro
}

fn extract_seats_from_object(obj: &serde_json::Value, plan: LicenceTier) -> u32 {
    if let Some(seats_val) = obj.get("metadata").and_then(|m| m.get("seats")) {
        if let Some(n) = seats_val.as_u64() {
            return (n as u32).max(1);
        }
        if let Some(s) = seats_val.as_str()
            && let Ok(n) = s.parse::<u32>()
        {
            return n.max(1);
        }
    }
    if let Some(qty) = obj
        .pointer("/items/data/0/quantity")
        .and_then(|v| v.as_u64())
    {
        return (qty as u32).max(plan.default_seats());
    }
    plan.default_seats()
}
