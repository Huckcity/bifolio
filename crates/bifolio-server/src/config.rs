//! Server configuration with environment loading and secret redaction.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Default maximum HTTP request body size (8 MiB) to protect against payload exhaustion.
pub const DEFAULT_MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// Default PBKDF2-HMAC-SHA256 password derivation iterations (OWASP baseline).
pub const DEFAULT_PBKDF2_ITERATIONS: u32 = 100_000;

/// Default session token TTL in seconds (24 hours).
pub const DEFAULT_TOKEN_TTL_SECS: i64 = 24 * 60 * 60;

/// Default Stripe webhook timestamp replay window in seconds (5 minutes).
pub const DEFAULT_WEBHOOK_TOLERANCE_SECS: i64 = 300;

/// Token-bucket rate limiter settings applied per IP and per authenticated tenant.
#[derive(Debug, Clone)]
pub struct RateLimitConfig {
    /// Maximum burst tokens per key (IP or tenant).
    pub capacity: u32,
    /// Sustained refill rate in tokens per second.
    pub refill_per_sec: f64,
    /// Whether rate limiting is active.
    pub enabled: bool,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            capacity: 120,
            refill_per_sec: 40.0,
            enabled: true,
        }
    }
}

/// Complete runtime configuration for `bifolio-server`.
#[derive(Clone)]
pub struct ServerConfig {
    /// TCP socket address to listen on (e.g. `127.0.0.1:8080`).
    pub bind_addr: SocketAddr,
    /// Path to the multi-tenant SQLite WAL database (`None` = in-memory database).
    pub db_path: Option<PathBuf>,
    /// HMAC-SHA256 secret used to sign and verify session bearer tokens.
    pub token_secret: String,
    /// Session token lifetime in seconds.
    pub token_ttl_secs: i64,
    /// PBKDF2-HMAC-SHA256 iteration count for password hashing.
    pub pbkdf2_iterations: u32,
    /// Hard upper bound on HTTP request body size.
    pub max_body_bytes: usize,
    /// Per-IP and per-tenant token-bucket rate limiter settings.
    pub rate_limit: RateLimitConfig,
    /// Stripe webhook signing secret (`whsec_...`) for `POST /api/v1/billing/webhook`.
    pub stripe_webhook_secret: Option<String>,
    /// Optional Stripe API key (strictly guarded against accidental live keys).
    pub stripe_api_key: Option<String>,
    /// Explicit opt-in flag (`ALLOW_LIVE_STRIPE=1`) required before live Stripe keys or
    /// `livemode: true` webhook payloads are accepted.
    pub allow_live_stripe: bool,
    /// Maximum timestamp drift allowed on Stripe webhook signatures.
    pub stripe_webhook_tolerance_secs: i64,
    /// Whether to trust `X-Forwarded-For` when identifying client IP for rate limiting.
    pub trust_proxy_headers: bool,
}

impl fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerConfig")
            .field("bind_addr", &self.bind_addr)
            .field("db_path", &self.db_path)
            .field("token_secret", &"[REDACTED]")
            .field("token_ttl_secs", &self.token_ttl_secs)
            .field("pbkdf2_iterations", &self.pbkdf2_iterations)
            .field("max_body_bytes", &self.max_body_bytes)
            .field("rate_limit", &self.rate_limit)
            .field(
                "stripe_webhook_secret",
                &self.stripe_webhook_secret.as_ref().map(|_| "[REDACTED]"),
            )
            .field(
                "stripe_api_key",
                &self.stripe_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field("allow_live_stripe", &self.allow_live_stripe)
            .field(
                "stripe_webhook_tolerance_secs",
                &self.stripe_webhook_tolerance_secs,
            )
            .field("trust_proxy_headers", &self.trust_proxy_headers)
            .finish()
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 8080)),
            db_path: None,
            token_secret: "bifolio-dev-only-change-in-production-secret-key-32b".to_string(),
            token_ttl_secs: DEFAULT_TOKEN_TTL_SECS,
            pbkdf2_iterations: DEFAULT_PBKDF2_ITERATIONS,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            rate_limit: RateLimitConfig::default(),
            stripe_webhook_secret: None,
            stripe_api_key: None,
            allow_live_stripe: false,
            stripe_webhook_tolerance_secs: DEFAULT_WEBHOOK_TOLERANCE_SECS,
            trust_proxy_headers: false,
        }
    }
}

impl ServerConfig {
    /// Load configuration from environment variables with safe defaults for local/self-hosted use.
    pub fn from_env() -> Result<Self, String> {
        let mut cfg = Self::default();

        if let Ok(addr_str) = std::env::var("BIFOLIO_BIND_ADDR") {
            cfg.bind_addr = addr_str
                .parse::<SocketAddr>()
                .map_err(|e| format!("invalid BIFOLIO_BIND_ADDR '{addr_str}': {e}"))?;
        }

        if let Ok(db) = std::env::var("BIFOLIO_DB_PATH")
            && !db.trim().is_empty()
        {
            cfg.db_path = Some(PathBuf::from(db));
        }

        if let Ok(secret) = std::env::var("BIFOLIO_TOKEN_SECRET")
            && !secret.is_empty()
        {
            if secret.len() < 32 {
                return Err(
                    "BIFOLIO_TOKEN_SECRET must be at least 32 characters for HMAC-SHA256 security"
                        .to_string(),
                );
            }
            cfg.token_secret = secret;
        }

        if let Ok(ttl) = std::env::var("BIFOLIO_TOKEN_TTL_SECS") {
            cfg.token_ttl_secs = ttl
                .parse::<i64>()
                .map_err(|e| format!("invalid BIFOLIO_TOKEN_TTL_SECS: {e}"))?;
        }

        if let Ok(max_body) = std::env::var("BIFOLIO_MAX_BODY_BYTES") {
            cfg.max_body_bytes = max_body
                .parse::<usize>()
                .map_err(|e| format!("invalid BIFOLIO_MAX_BODY_BYTES: {e}"))?;
        }

        if let Ok(cap) = std::env::var("BIFOLIO_RATE_LIMIT_CAPACITY") {
            cfg.rate_limit.capacity = cap
                .parse::<u32>()
                .map_err(|e| format!("invalid BIFOLIO_RATE_LIMIT_CAPACITY: {e}"))?;
        }

        if let Ok(rate) = std::env::var("BIFOLIO_RATE_LIMIT_PER_SEC") {
            cfg.rate_limit.refill_per_sec = rate
                .parse::<f64>()
                .map_err(|e| format!("invalid BIFOLIO_RATE_LIMIT_PER_SEC: {e}"))?;
        }

        if let Ok(wh) = std::env::var("STRIPE_WEBHOOK_SECRET")
            && !wh.trim().is_empty()
        {
            cfg.stripe_webhook_secret = Some(wh);
        }

        if let Ok(sk) = std::env::var("STRIPE_API_KEY")
            && !sk.trim().is_empty()
        {
            cfg.stripe_api_key = Some(sk);
        }

        cfg.allow_live_stripe = std::env::var("ALLOW_LIVE_STRIPE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        cfg.trust_proxy_headers = std::env::var("BIFOLIO_TRUST_PROXY_HEADERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        cfg.validate_stripe_guard()?;
        Ok(cfg)
    }

    /// Enforce the live-Stripe code guard: refuse any `sk_live_` or `rk_live_` key unless
    /// `ALLOW_LIVE_STRIPE=1` is explicitly enabled.
    pub fn validate_stripe_guard(&self) -> Result<(), String> {
        if let Some(ref key) = self.stripe_api_key {
            let trimmed = key.trim();
            if (trimmed.starts_with("sk_live_") || trimmed.starts_with("rk_live_"))
                && !self.allow_live_stripe
            {
                return Err(
                    "refusing to start with a live Stripe API key (sk_live_/rk_live_) without ALLOW_LIVE_STRIPE=1"
                        .to_string(),
                );
            }
        }
        Ok(())
    }

    /// Helper preset tuned for fast, deterministic unit & integration tests.
    pub fn for_tests() -> Self {
        Self {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            db_path: None,
            token_secret: "test-hmac-secret-key-at-least-32-bytes-long-0123456789".to_string(),
            token_ttl_secs: 3600,
            pbkdf2_iterations: 2_000,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            rate_limit: RateLimitConfig {
                capacity: 500,
                refill_per_sec: 500.0,
                enabled: true,
            },
            stripe_webhook_secret: Some("whsec_test_bifolio_signing_secret_2026".to_string()),
            stripe_api_key: Some("sk_test_bifolio_sandbox_only".to_string()),
            allow_live_stripe: false,
            stripe_webhook_tolerance_secs: DEFAULT_WEBHOOK_TOLERANCE_SECS,
            trust_proxy_headers: true,
        }
    }
}
