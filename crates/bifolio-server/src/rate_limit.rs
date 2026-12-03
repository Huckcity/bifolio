//! Token-bucket rate limiting (per-IP & per-tenant) and HTTP security response headers middleware.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use uuid::Uuid;

use crate::AppState;
use crate::auth::verify_session_token;
use crate::config::RateLimitConfig;
use crate::error::ApiError;

#[derive(Debug, Clone)]
struct Bucket {
    tokens: f64,
    last_refill: Instant,
}

/// Decision returned by the token-bucket limiter.
#[derive(Debug, Clone, Copy)]
pub struct RateLimitDecision {
    pub allowed: bool,
    pub limit: u32,
    pub remaining: u32,
    pub retry_after_secs: u64,
}

/// Thread-safe in-memory token-bucket rate limiter keyed by client IP and tenant ID.
#[derive(Debug, Clone)]
pub struct RateLimiter {
    config: RateLimitConfig,
    buckets: Arc<Mutex<HashMap<String, Bucket>>>,
}

impl RateLimiter {
    /// Create a new rate limiter with the provided token-bucket parameters.
    pub fn new(config: RateLimitConfig) -> Self {
        Self {
            config,
            buckets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Consume 1 token for `key`, refilling smoothly based on elapsed wall time.
    pub fn check_key(&self, key: &str) -> RateLimitDecision {
        if !self.config.enabled {
            return RateLimitDecision {
                allowed: true,
                limit: self.config.capacity,
                remaining: self.config.capacity,
                retry_after_secs: 0,
            };
        }

        let now = Instant::now();
        let cap = f64::from(self.config.capacity.max(1));
        let refill = self.config.refill_per_sec.max(0.01);

        let mut map = self
            .buckets
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        // Prevent unbounded memory growth from ephemeral client IPs.
        if map.len() > 20_000 {
            map.retain(|_, b| now.duration_since(b.last_refill).as_secs() < 300);
        }

        let bucket = map.entry(key.to_string()).or_insert_with(|| Bucket {
            tokens: cap,
            last_refill: now,
        });

        let elapsed = now.duration_since(bucket.last_refill).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * refill).min(cap);
        bucket.last_refill = now;

        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            RateLimitDecision {
                allowed: true,
                limit: self.config.capacity,
                remaining: bucket.tokens.floor() as u32,
                retry_after_secs: 0,
            }
        } else {
            let deficit = (1.0 - bucket.tokens).max(0.0);
            let wait = (deficit / refill).ceil().max(1.0) as u64;
            RateLimitDecision {
                allowed: false,
                limit: self.config.capacity,
                remaining: 0,
                retry_after_secs: wait,
            }
        }
    }
}

/// Extract the best-effort client IP string for rate-limit bucketing and audit logging.
pub fn extract_client_ip(req: &Request, trust_proxy_headers: bool) -> String {
    if trust_proxy_headers
        && let Some(xff) = req.headers().get("x-forwarded-for")
        && let Ok(val) = xff.to_str()
        && let Some(first) = val.split(',').next().map(str::trim)
        && !first.is_empty()
    {
        return first.to_string();
    }
    if trust_proxy_headers
        && let Some(real_ip) = req.headers().get("x-real-ip")
        && let Ok(val) = real_ip.to_str()
        && !val.trim().is_empty()
    {
        return val.trim().to_string();
    }
    "local".to_string()
}

/// Axum middleware enforcing per-IP and (when a valid bearer token is present) per-tenant
/// token-bucket rate limits, returning `429 Too Many Requests` + `Retry-After`.
pub async fn rate_limit_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    // Health checks remain exempt so orchestrators never flap due to API traffic.
    if req.uri().path() == "/health" {
        return next.run(req).await;
    }

    let ip = extract_client_ip(&req, state.config.trust_proxy_headers);
    let ip_decision = state.rate_limiter.check_key(&format!("ip:{ip}"));
    if !ip_decision.allowed {
        return apply_rate_headers(
            ApiError::TooManyRequests {
                retry_after_secs: ip_decision.retry_after_secs,
            }
            .into_response(),
            ip_decision,
        );
    }

    // If a syntactically valid, verified bearer token is present, also enforce per-tenant quota.
    let mut final_decision = ip_decision;
    if let Some(auth_val) = req.headers().get(AUTHORIZATION)
        && let Ok(auth_str) = auth_val.to_str()
        && let Some(tok) = auth_str
            .strip_prefix("Bearer ")
            .or_else(|| auth_str.strip_prefix("bearer "))
        && let Ok(claims) = verify_session_token(
            tok.trim(),
            &state.config.token_secret,
            Utc::now().timestamp(),
        )
    {
        let tenant_decision = state
            .rate_limiter
            .check_key(&format!("tenant:{}", claims.tid));
        if !tenant_decision.allowed {
            return apply_rate_headers(
                ApiError::TooManyRequests {
                    retry_after_secs: tenant_decision.retry_after_secs,
                }
                .into_response(),
                tenant_decision,
            );
        }
        if tenant_decision.remaining < final_decision.remaining {
            final_decision = tenant_decision;
        }
    }

    let resp = next.run(req).await;
    apply_rate_headers(resp, final_decision)
}

fn apply_rate_headers(mut resp: Response, decision: RateLimitDecision) -> Response {
    let headers = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&decision.limit.to_string()) {
        headers.insert(HeaderName::from_static("x-ratelimit-limit"), v);
    }
    if let Ok(v) = HeaderValue::from_str(&decision.remaining.to_string()) {
        headers.insert(HeaderName::from_static("x-ratelimit-remaining"), v);
    }
    resp
}

/// Axum middleware attaching strict security response headers and a correlation `X-Request-Id`.
pub async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let request_id = Uuid::new_v4().to_string();
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();

    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(
            "default-src 'self'; frame-ancestors 'none'; base-uri 'self'; object-src 'none'",
        ),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static("geolocation=(), microphone=(), camera=()"),
    );
    if let Ok(v) = HeaderValue::from_str(&request_id) {
        headers.insert(HeaderName::from_static("x-request-id"), v);
    }

    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_bucket_enforces_burst_and_returns_retry_after() {
        let limiter = RateLimiter::new(RateLimitConfig {
            capacity: 3,
            refill_per_sec: 0.5,
            enabled: true,
        });
        assert!(limiter.check_key("ip:1.2.3.4").allowed);
        assert!(limiter.check_key("ip:1.2.3.4").allowed);
        assert!(limiter.check_key("ip:1.2.3.4").allowed);
        let denied = limiter.check_key("ip:1.2.3.4");
        assert!(!denied.allowed);
        assert!(denied.retry_after_secs >= 1);
        // Separate key unaffected
        assert!(limiter.check_key("ip:5.6.7.8").allowed);
    }
}
