//! Cryptographic authentication, salted PBKDF2-HMAC-SHA256 password hashing,
//! HMAC-SHA256 signed session tokens, and strict RBAC authorization.

use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::AppState;
use crate::db::UserRecord;
use crate::error::{ApiError, ApiResult};

/// Prefix for Bifolio TMS HMAC-SHA256 signed session tokens.
pub const SESSION_TOKEN_PREFIX: &str = "bfl_tok_v1";

/// Prefix for stored PBKDF2-HMAC-SHA256 password hashes.
const PASSWORD_HASH_SCHEME: &str = "pbkdf2_sha256";

/// Multi-tenant Role-Based Access Control (RBAC) roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Translator,
    Reviewer,
    Manager,
    Admin,
}

impl Role {
    /// Parse a canonical role string stored in SQLite or JSON.
    pub fn parse(s: &str) -> ApiResult<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "admin" => Ok(Self::Admin),
            "manager" => Ok(Self::Manager),
            "reviewer" => Ok(Self::Reviewer),
            "translator" => Ok(Self::Translator),
            other => Err(ApiError::BadRequest(format!(
                "invalid role '{other}' (expected admin, manager, reviewer, or translator)"
            ))),
        }
    }

    /// Canonical lowercase representation for persistence.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Manager => "manager",
            Self::Reviewer => "reviewer",
            Self::Translator => "translator",
        }
    }

    /// Only tenant Admins can manage billing, licences, or delete projects.
    pub fn can_manage_billing(&self) -> bool {
        matches!(self, Self::Admin)
    }

    /// Only tenant Admins can invite, deactivate, or re-role members.
    pub fn can_manage_members(&self) -> bool {
        matches!(self, Self::Admin)
    }

    /// Only tenant Admins can permanently delete projects.
    pub fn can_delete_project(&self) -> bool {
        matches!(self, Self::Admin)
    }

    /// Admins and Managers can create/update projects, import/delete documents, and manage glossaries.
    pub fn can_manage_projects(&self) -> bool {
        matches!(self, Self::Admin | Self::Manager)
    }

    /// Admins and Managers can inspect tenant audit logs and member lists.
    pub fn can_view_audit_logs(&self) -> bool {
        matches!(self, Self::Admin | Self::Manager)
    }

    /// Reviewers, Managers, and Admins can approve segments, sign off, and unlock locked segments.
    pub fn can_approve_segments(&self) -> bool {
        matches!(self, Self::Admin | Self::Manager | Self::Reviewer)
    }

    /// All four roles can edit unlocked segment target text and add comments.
    pub fn can_edit_segments(&self) -> bool {
        true
    }

    /// Translators, Reviewers, Managers, and Admins can add/query TM entries.
    pub fn can_edit_tm(&self) -> bool {
        true
    }
}

/// Signed claims embedded in a bearer session token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenClaims {
    /// Unique JWT/session identifier (used for server-side logout revocation).
    pub jti: String,
    /// Subject user UUID.
    pub sub: String,
    /// Verified tenant UUID (the sole authority for tenant scoping).
    pub tid: String,
    /// Authenticated user's email.
    pub email: String,
    /// User's RBAC role within `tid`.
    pub role: Role,
    /// Issued-at Unix timestamp (seconds).
    pub iat: i64,
    /// Expiration Unix timestamp (seconds).
    pub exp: i64,
}

/// Verified caller identity injected by Axum's `FromRequestParts` extractor.
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: String,
    pub tenant_id: String,
    pub email: String,
    pub role: Role,
    pub token_jti: String,
    pub token_exp: i64,
}

impl AuthContext {
    /// Require that the caller satisfies a predicate on their role, returning `403 Forbidden` otherwise.
    pub fn require<F>(&self, check: F, action: &str) -> ApiResult<()>
    where
        F: FnOnce(&Role) -> bool,
    {
        if check(&self.role) {
            Ok(())
        } else {
            Err(ApiError::Forbidden(format!(
                "role '{}' is not permitted to {action}",
                self.role.as_str()
            )))
        }
    }
}

/// RFC 2104 HMAC-SHA256 implemented cleanly over `sha2::Sha256` with zero extra crypto deps.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;

    let mut key_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = Sha256::digest(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut o_key_pad = [0x5cu8; BLOCK_SIZE];
    let mut i_key_pad = [0x36u8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        o_key_pad[i] ^= key_block[i];
        i_key_pad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(i_key_pad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(o_key_pad);
    outer.update(inner_hash);
    let outer_hash = outer.finalize();

    let mut out = [0u8; 32];
    out.copy_from_slice(&outer_hash);
    out
}

/// Constant-time equality comparison for digests and signatures.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    bool::from(a.ct_eq(b))
}

/// RFC 2898 PBKDF2-HMAC-SHA256 deriving a 32-byte key from `password` and `salt`.
pub fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let iters = iterations.max(1);
    let mut salt_block = Vec::with_capacity(salt.len() + 4);
    salt_block.extend_from_slice(salt);
    salt_block.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac_sha256(password, &salt_block);
    let mut dk = u;

    for _ in 1..iters {
        u = hmac_sha256(password, &u);
        for (acc, byte) in dk.iter_mut().zip(u.iter()) {
            *acc ^= *byte;
        }
    }

    dk
}

/// Hash a plaintext password with a fresh 128-bit random salt (from UUIDv4 CSPRNG bytes)
/// using PBKDF2-HMAC-SHA256.
pub fn hash_password(password: &str, iterations: u32) -> ApiResult<String> {
    validate_password_strength(password)?;
    let salt = *Uuid::new_v4().as_bytes();
    let dk = pbkdf2_hmac_sha256(password.as_bytes(), &salt, iterations);
    let salt_b64 = URL_SAFE_NO_PAD.encode(salt);
    let dk_b64 = URL_SAFE_NO_PAD.encode(dk);
    Ok(format!(
        "{PASSWORD_HASH_SCHEME}${iterations}${salt_b64}${dk_b64}"
    ))
}

/// Verify a plaintext password against a stored `pbkdf2_sha256$<iter>$<salt>$<dk>` hash in constant time.
pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    let parts: Vec<&str> = stored_hash.split('$').collect();
    if parts.len() != 4 || parts[0] != PASSWORD_HASH_SCHEME {
        return false;
    }
    let Ok(iterations) = parts[1].parse::<u32>() else {
        return false;
    };
    if iterations == 0 {
        return false;
    }
    let Ok(salt) = URL_SAFE_NO_PAD.decode(parts[2]) else {
        return false;
    };
    let Ok(expected) = URL_SAFE_NO_PAD.decode(parts[3]) else {
        return false;
    };
    let actual = pbkdf2_hmac_sha256(password.as_bytes(), &salt, iterations);
    ct_eq(&actual, &expected)
}

/// Enforce baseline password hygiene for user creation and signup.
pub fn validate_password_strength(password: &str) -> ApiResult<()> {
    if password.len() < 8 {
        return Err(ApiError::BadRequest(
            "password must be at least 8 characters long".to_string(),
        ));
    }
    if password.len() > 256 {
        return Err(ApiError::BadRequest(
            "password must be at most 256 characters long".to_string(),
        ));
    }
    Ok(())
}

/// Validate and normalize an email address.
pub fn normalize_email(raw: &str) -> ApiResult<String> {
    let email = raw.trim().to_ascii_lowercase();
    if email.len() < 5 || email.len() > 254 {
        return Err(ApiError::BadRequest("invalid email address".to_string()));
    }
    let mut parts = email.split('@');
    let local = parts.next().unwrap_or("");
    let domain = parts.next().unwrap_or("");
    if local.is_empty()
        || domain.is_empty()
        || parts.next().is_some()
        || !domain.contains('.')
        || email.chars().any(char::is_whitespace)
    {
        return Err(ApiError::BadRequest("invalid email address".to_string()));
    }
    Ok(email)
}

/// Encode a byte slice as lowercase hexadecimal (used for Stripe HMAC signatures and hashes).
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Decode a lowercase/uppercase hexadecimal string into raw bytes.
pub fn hex_decode(input: &str) -> Option<Vec<u8>> {
    #[allow(clippy::manual_is_multiple_of)]
    if input.len() % 2 != 0 {
        return None;
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.chunks_exact(2) {
        let hi = hex_nibble(chunk[0])?;
        let lo = hex_nibble(chunk[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Sign `TokenClaims` using HMAC-SHA256 with `secret`.
pub fn sign_session_token(claims: &TokenClaims, secret: &str) -> ApiResult<String> {
    let payload_json = serde_json::to_vec(claims).map_err(|e| ApiError::Internal(e.to_string()))?;
    let payload_b64 = URL_SAFE_NO_PAD.encode(payload_json);
    let sig = hmac_sha256(secret.as_bytes(), payload_b64.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig);
    Ok(format!("{SESSION_TOKEN_PREFIX}.{payload_b64}.{sig_b64}"))
}

/// Verify token syntax, HMAC-SHA256 signature, and expiration against `now_unix`.
pub fn verify_session_token(token: &str, secret: &str, now_unix: i64) -> ApiResult<TokenClaims> {
    let trimmed = token.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 || parts[0] != SESSION_TOKEN_PREFIX {
        return Err(ApiError::Unauthorized(
            "malformed session token".to_string(),
        ));
    }

    let provided_sig = URL_SAFE_NO_PAD
        .decode(parts[2])
        .map_err(|_| ApiError::Unauthorized("invalid session token signature encoding".into()))?;
    let expected_sig = hmac_sha256(secret.as_bytes(), parts[1].as_bytes());
    if !ct_eq(&provided_sig, &expected_sig) {
        return Err(ApiError::Unauthorized(
            "invalid session token signature".to_string(),
        ));
    }

    let payload_bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|_| ApiError::Unauthorized("invalid session token payload encoding".into()))?;
    let claims: TokenClaims = serde_json::from_slice(&payload_bytes)
        .map_err(|_| ApiError::Unauthorized("invalid session token claims".into()))?;

    if now_unix >= claims.exp {
        return Err(ApiError::Unauthorized(
            "session token has expired".to_string(),
        ));
    }
    if claims.tid.is_empty() || claims.sub.is_empty() || claims.jti.is_empty() {
        return Err(ApiError::Unauthorized(
            "incomplete session token claims".into(),
        ));
    }

    Ok(claims)
}

/// Issue a fresh signed token for a user within a tenant.
pub fn issue_session_token(
    user_id: &str,
    tenant_id: &str,
    email: &str,
    role: Role,
    secret: &str,
    ttl_secs: i64,
) -> ApiResult<(String, TokenClaims)> {
    let now = Utc::now().timestamp();
    let claims = TokenClaims {
        jti: Uuid::new_v4().to_string(),
        sub: user_id.to_string(),
        tid: tenant_id.to_string(),
        email: email.to_string(),
        role,
        iat: now,
        exp: now + ttl_secs.max(1),
    };
    let token = sign_session_token(&claims, secret)?;
    Ok((token, claims))
}

/// Verify a raw bearer token against HMAC secret, expiry, revocation list, and active DB membership.
pub fn authenticate_token(state: &AppState, raw_token: &str) -> ApiResult<AuthContext> {
    let now = Utc::now().timestamp();
    let claims = verify_session_token(raw_token, &state.config.token_secret, now)?;

    if state.db.is_token_revoked(&claims.jti)? {
        return Err(ApiError::Unauthorized(
            "session token has been revoked".to_string(),
        ));
    }

    // Re-check user active state & live role from the database scoped by verified tenant_id.
    let user = state
        .db
        .get_user_by_id(&claims.tid, &claims.sub)?
        .ok_or_else(|| ApiError::Unauthorized("account no longer exists".to_string()))?;

    if !user.active {
        return Err(ApiError::Unauthorized("account is deactivated".to_string()));
    }
    require_seat(state, &user)?;

    Ok(AuthContext {
        user_id: user.id,
        tenant_id: user.tenant_id,
        email: user.email,
        role: user.role,
        token_jti: claims.jti,
        token_exp: claims.exp,
    })
}

/// Refuse an active member whose organisation has more active members than paid seats.
pub fn require_seat(state: &AppState, user: &UserRecord) -> ApiResult<()> {
    if state.db.member_has_seat(&user.tenant_id, &user.id)? {
        return Ok(());
    }
    Err(ApiError::QuotaExceeded(
        "your organisation has more active members than seats; \
         ask an admin to free a seat or upgrade the plan"
            .to_string(),
    ))
}

/// Extract bearer token string from `Authorization: Bearer <token>`.
pub fn extract_bearer_header(parts: &Parts) -> ApiResult<&str> {
    let header = parts
        .headers
        .get(AUTHORIZATION)
        .ok_or_else(|| ApiError::Unauthorized("missing Authorization header".to_string()))?
        .to_str()
        .map_err(|_| ApiError::Unauthorized("invalid Authorization header encoding".to_string()))?;

    let token = header
        .strip_prefix("Bearer ")
        .or_else(|| header.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            ApiError::Unauthorized("expected Authorization: Bearer <token>".to_string())
        })?;
    Ok(token)
}

impl FromRequestParts<AppState> for AuthContext {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let raw_token = extract_bearer_header(parts)?;
        authenticate_token(state, raw_token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_rfc4231_case_2() {
        // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            hex_encode(&mac),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn pbkdf2_password_hash_and_verify() {
        let hash = hash_password("correct-horse-battery-staple", 1_000).unwrap();
        assert!(verify_password("correct-horse-battery-staple", &hash));
        assert!(!verify_password("wrong-password", &hash));
        assert!(!verify_password(
            "correct-horse-battery-staple",
            "corrupted"
        ));
    }

    #[test]
    fn session_token_sign_verify_tamper_and_expiry() {
        let secret = "unit-test-hmac-secret-at-least-32-bytes-long";
        let claims = TokenClaims {
            jti: "jti-1".into(),
            sub: "user-1".into(),
            tid: "tenant-1".into(),
            email: "alice@example.com".into(),
            role: Role::Admin,
            iat: 1_700_000_000,
            exp: 1_700_003_600,
        };
        let token = sign_session_token(&claims, secret).unwrap();
        let verified = verify_session_token(&token, secret, 1_700_001_000).unwrap();
        assert_eq!(verified, claims);

        // Expired token rejected
        assert!(verify_session_token(&token, secret, 1_700_003_600).is_err());

        // Wrong secret rejected
        assert!(verify_session_token(&token, "different-secret", 1_700_001_000).is_err());

        // Tampered payload rejected
        let mut parts: Vec<&str> = token.split('.').collect();
        let tampered_payload = URL_SAFE_NO_PAD.encode(b"{\"tid\":\"tenant-2\"}");
        parts[1] = &tampered_payload;
        let tampered = parts.join(".");
        assert!(verify_session_token(&tampered, secret, 1_700_001_000).is_err());
    }
}
