//! Offline Ed25519 licence signing, verification, key rotation, revocation, and tier gating.
//!
//! # Token Format
//!
//! Bifolio offline licence keys use deterministic dot-delimited tokens:
//! - Canonical format: `BFL1.<base64url-no-pad(JSON claims)>.<base64url-no-pad(Ed25519 sig)>`
//! - Accepted alias prefix: `BIFOLIO-v1.<base64url-no-pad(JSON claims)>.<base64url-no-pad(Ed25519 sig)>`
//!
//! The Ed25519 signature is computed over the exact ASCII bytes of `<base64url-no-pad(JSON claims)>`.

pub mod features;
pub mod keyring;
pub mod loader;
pub mod revocation;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bifolio_core::{
    BifolioError, LicenceClaims, LicenceStatus, LicenceTier, LicenceVerifier, Result,
};
use chrono::{DateTime, Duration, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};

pub use features::{
    Feature, annual_price_gbp, annual_price_pence, check_feature, check_feature_name,
    check_seat_limit, check_segment_limit, default_features_for_tier, parse_tier,
};
pub use keyring::{
    DEV_KEY_ID, DEV_PUBLIC_KEY_BYTES, DEV_PUBLIC_KEY_HEX, KeyRing, PROD_KEY_ID,
    PROD_PUBLIC_KEY_BYTES, PROD_PUBLIC_KEY_HEX, decode_hex_32, encode_hex_32,
    parse_signing_key_hex, parse_verifying_key_hex,
};
pub use loader::{
    DEFAULT_LICENCE_DISPLAY_PATH, ENV_LICENCE_KEY, LicenceSource, LoadedLicence,
    default_licence_file_path, load_licence_key, load_licence_key_from, resolve_key_or_file,
};
pub use revocation::{RevocationEntry, RevocationHook, RevocationList};

/// Canonical token prefix identifying Bifolio v1 Ed25519 offline licence keys (`BFL1.<payload>.<sig>`).
pub const TOKEN_PREFIX: &str = "BFL1";

/// Long-form alias token prefix also accepted during verification (`BIFOLIO-v1.<payload>.<sig>`).
pub const ALT_TOKEN_PREFIX: &str = "BIFOLIO-v1";

/// Default grace period (in days) after expiry before hard downgrade to Free.
pub const DEFAULT_GRACE_DAYS: u32 = 14;

/// Default maximum future clock skew tolerated for `issued_at` (5 minutes).
pub const DEFAULT_MAX_CLOCK_SKEW_SECS: i64 = 300;

/// Sign `claims` with an Ed25519 `SigningKey`, producing a deterministic `BFL1.<payload>.<sig>` token.
pub fn sign_licence(claims: &LicenceClaims, signing_key: &SigningKey) -> Result<String> {
    sign_licence_with_prefix(TOKEN_PREFIX, claims, signing_key)
}

/// Sign `claims` with an explicit token prefix (`BFL1` or `BIFOLIO-v1`).
pub fn sign_licence_with_prefix(
    prefix: &str,
    claims: &LicenceClaims,
    signing_key: &SigningKey,
) -> Result<String> {
    if prefix != TOKEN_PREFIX && prefix != ALT_TOKEN_PREFIX {
        return Err(BifolioError::Licence(format!(
            "unsupported licence token prefix '{prefix}' (expected '{TOKEN_PREFIX}' or '{ALT_TOKEN_PREFIX}')"
        )));
    }
    validate_claims_structure(claims)?;
    let payload_bytes =
        serde_json::to_vec(claims).map_err(|e| BifolioError::Licence(e.to_string()))?;
    let payload_b64 = URL_SAFE_NO_PAD.encode(&payload_bytes);
    let sig: Signature = signing_key.sign(payload_b64.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig.to_bytes());
    Ok(format!("{prefix}.{payload_b64}.{sig_b64}"))
}

/// Decode claims from a licence token **without** verifying the cryptographic signature.
///
/// Intended strictly for diagnostics and support tooling; never use for authorization.
pub fn inspect_claims_unverified(token: &str) -> Result<LicenceClaims> {
    let trimmed = token.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 || !is_supported_prefix(parts[0]) {
        return Err(BifolioError::Licence(
            "expected BFL1.<payload_b64url>.<sig_b64url> or BIFOLIO-v1.<payload_b64url>.<sig_b64url>"
                .to_string(),
        ));
    }
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(parts[1])
        .map_err(|e| BifolioError::Licence(format!("invalid base64url payload: {e}")))?;
    serde_json::from_slice::<LicenceClaims>(&payload_bytes)
        .map_err(|e| BifolioError::Licence(format!("invalid licence claims JSON: {e}")))
}

/// Format a deterministic Bifolio licence serial ID (e.g. `BFL-2026-000042`).
pub fn format_licence_id(year: u16, sequence: u64) -> String {
    format!("BFL-{year:04}-{sequence:06}")
}

fn is_supported_prefix(prefix: &str) -> bool {
    prefix == TOKEN_PREFIX || prefix == ALT_TOKEN_PREFIX
}

fn validate_claims_structure(claims: &LicenceClaims) -> Result<()> {
    if claims.licence_id.trim().is_empty() {
        return Err(BifolioError::Licence(
            "licence_id must not be empty".to_string(),
        ));
    }
    if claims.holder_email.trim().is_empty() {
        return Err(BifolioError::Licence(
            "holder_email must not be empty".to_string(),
        ));
    }
    if claims.seats == 0 {
        return Err(BifolioError::Licence(
            "seats must be at least 1".to_string(),
        ));
    }
    if claims.key_id.trim().is_empty() {
        return Err(BifolioError::Licence(
            "key_id must not be empty".to_string(),
        ));
    }
    let issued = DateTime::parse_from_rfc3339(&claims.issued_at)
        .map_err(|e| BifolioError::Licence(format!("invalid issued_at timestamp: {e}")))?;
    let expires = DateTime::parse_from_rfc3339(&claims.expires_at)
        .map_err(|e| BifolioError::Licence(format!("invalid expires_at timestamp: {e}")))?;
    if expires <= issued {
        return Err(BifolioError::Licence(
            "expires_at must be strictly after issued_at".to_string(),
        ));
    }
    Ok(())
}

/// Best-effort extraction of `key_id` from an untrusted base64url JSON payload for key lookup.
/// Returns `None` on any decode/parse error so tampered payloads always proceed to signature failure.
fn peek_key_id(payload_b64: &str) -> Option<String> {
    let raw = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    let val: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    val.get("key_id")?.as_str().map(ToOwned::to_owned)
}

/// Offline Ed25519 licence verifier implementing `bifolio_core::LicenceVerifier`.
///
/// Supports multi-key rotation via [`KeyRing`], configurable expiry grace periods,
/// clock-skew bounds, offline [`RevocationList`], and dynamic [`RevocationHook`].
#[derive(Debug, Clone)]
pub struct Ed25519LicenceVerifier {
    keyring: KeyRing,
    strict_key_id: bool,
    grace_days: u32,
    max_clock_skew_secs: i64,
    revocations: RevocationList,
    revocation_hook: Option<RevocationHook>,
}

impl Default for Ed25519LicenceVerifier {
    fn default() -> Self {
        Self {
            keyring: KeyRing::default(),
            strict_key_id: true,
            grace_days: DEFAULT_GRACE_DAYS,
            max_clock_skew_secs: DEFAULT_MAX_CLOCK_SKEW_SECS,
            revocations: RevocationList::new(),
            revocation_hook: None,
        }
    }
}

impl Ed25519LicenceVerifier {
    /// Create a verifier pinned to a single explicit Ed25519 `VerifyingKey` (accepts any `key_id`
    /// signed by that key).
    pub fn with_verifying_key(verifying_key: VerifyingKey) -> Self {
        Self {
            keyring: KeyRing::single("pinned", verifying_key),
            strict_key_id: false,
            grace_days: DEFAULT_GRACE_DAYS,
            max_clock_skew_secs: DEFAULT_MAX_CLOCK_SKEW_SECS,
            revocations: RevocationList::new(),
            revocation_hook: None,
        }
    }

    /// Create a verifier backed by a multi-key [`KeyRing`] with strict `key_id` binding.
    pub fn with_keyring(keyring: KeyRing) -> Self {
        Self {
            keyring,
            strict_key_id: true,
            grace_days: DEFAULT_GRACE_DAYS,
            max_clock_skew_secs: DEFAULT_MAX_CLOCK_SKEW_SECS,
            revocations: RevocationList::new(),
            revocation_hook: None,
        }
    }

    /// Build a verifier starting from [`Self::default()`] and loading optional rotated keys from
    /// `BIFOLIO_LICENCE_PUBLIC_KEYS` (`key_id=hex,key_id2=hex2`) and revocations from
    /// `BIFOLIO_REVOCATIONS_JSON`.
    pub fn from_env() -> Result<Self> {
        let mut verifier = Self::default();
        if let Ok(extra_keys) = std::env::var("BIFOLIO_LICENCE_PUBLIC_KEYS") {
            for entry in extra_keys
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let (key_id, hex) = entry.split_once('=').ok_or_else(|| {
                    BifolioError::Licence(format!(
                        "invalid BIFOLIO_LICENCE_PUBLIC_KEYS entry '{entry}' (expected key_id=hex)"
                    ))
                })?;
                verifier.keyring.insert_hex(key_id.trim(), hex.trim())?;
            }
        }
        if let Ok(rev_json) = std::env::var("BIFOLIO_REVOCATIONS_JSON")
            && !rev_json.trim().is_empty()
        {
            verifier.revocations = RevocationList::from_json_str(&rev_json)?;
        }
        Ok(verifier)
    }

    /// Add or rotate a verifying key under `key_id`.
    pub fn add_key(mut self, key_id: impl Into<String>, key: VerifyingKey) -> Self {
        self.keyring.insert(key_id, key);
        self
    }

    /// Add or rotate a hex-encoded verifying key under `key_id`.
    pub fn add_key_hex(mut self, key_id: impl Into<String>, pub_hex: &str) -> Result<Self> {
        self.keyring.insert_hex(key_id, pub_hex)?;
        Ok(self)
    }

    /// Remove a retired key from the verifier's keyring.
    pub fn remove_key(mut self, key_id: &str) -> Self {
        self.keyring.remove(key_id);
        self
    }

    /// Configure the post-expiry grace period in days.
    pub fn with_grace_days(mut self, grace_days: u32) -> Self {
        self.grace_days = grace_days;
        self
    }

    /// Configure the maximum allowed future clock skew for `issued_at` in seconds.
    pub fn with_max_clock_skew_secs(mut self, secs: i64) -> Self {
        self.max_clock_skew_secs = secs.max(0);
        self
    }

    /// Attach an offline revocation list.
    pub fn with_revocation_list(mut self, revocations: RevocationList) -> Self {
        self.revocations = revocations;
        self
    }

    /// Attach a dynamic revocation check hook.
    pub fn with_revocation_hook(mut self, hook: RevocationHook) -> Self {
        self.revocation_hook = Some(hook);
        self
    }

    /// Borrow the active keyring.
    pub fn keyring(&self) -> &KeyRing {
        &self.keyring
    }

    /// Check whether a verified `LicenceStatus` grants access to `feature`.
    pub fn enforce_feature(&self, status: &LicenceStatus, feature: Feature) -> Result<()> {
        check_feature(status.effective_tier(), feature)
    }

    /// Check whether a verified `LicenceStatus` grants access to a named feature.
    pub fn enforce_feature_name(&self, status: &LicenceStatus, feature_name: &str) -> Result<()> {
        check_feature_name(status.effective_tier(), feature_name)
    }

    fn verify_signature_against_keyring(
        &self,
        payload_b64: &str,
        sig: &Signature,
    ) -> std::result::Result<String, String> {
        if self.keyring.is_empty() {
            return Err("no trusted Ed25519 public keys configured".to_string());
        }

        // Fast path: if the payload hints a known key_id, verify against that key first.
        if let Some(hint_id) = peek_key_id(payload_b64) {
            if let Some(vk) = self.keyring.get(&hint_id) {
                return vk
                    .verify(payload_b64.as_bytes(), sig)
                    .map(|()| hint_id)
                    .map_err(|_| "Ed25519 signature mismatch".to_string());
            }
            if self.strict_key_id {
                return Err(format!("unknown signing key_id '{hint_id}'"));
            }
        }

        // Fallback (also covers tampered payloads whose JSON/key_id can no longer be parsed):
        // attempt verification across all configured keys so tampered payloads reliably return
        // InvalidSignature instead of Malformed.
        for (key_id, vk) in self.keyring.iter() {
            if vk.verify(payload_b64.as_bytes(), sig).is_ok() {
                return Ok(key_id.to_string());
            }
        }
        Err("Ed25519 signature mismatch".to_string())
    }
}

impl LicenceVerifier for Ed25519LicenceVerifier {
    fn verify(&self, token: &str, now_rfc3339: &str) -> LicenceStatus {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return LicenceStatus::Missing;
        }
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() != 3
            || !is_supported_prefix(parts[0])
            || parts[1].is_empty()
            || parts[2].is_empty()
        {
            return LicenceStatus::Malformed(
                "expected BFL1.<payload_b64url>.<sig_b64url>".to_string(),
            );
        }

        let Ok(sig_bytes) = URL_SAFE_NO_PAD.decode(parts[2]) else {
            return LicenceStatus::Malformed("invalid base64url signature".to_string());
        };
        let Ok(sig) = Signature::from_slice(&sig_bytes) else {
            return LicenceStatus::Malformed("invalid Ed25519 signature length".to_string());
        };

        let matched_key_id = match self.verify_signature_against_keyring(parts[1], &sig) {
            Ok(kid) => kid,
            Err(reason) => return LicenceStatus::InvalidSignature(reason),
        };

        let Ok(payload_bytes) = URL_SAFE_NO_PAD.decode(parts[1]) else {
            return LicenceStatus::Malformed("invalid base64url payload".to_string());
        };
        let Ok(claims) = serde_json::from_slice::<LicenceClaims>(&payload_bytes) else {
            return LicenceStatus::Malformed("invalid licence claims JSON".to_string());
        };

        if self.strict_key_id && claims.key_id != matched_key_id {
            return LicenceStatus::InvalidSignature(format!(
                "key_id mismatch: claims specify '{}', verified with '{}'",
                claims.key_id, matched_key_id
            ));
        }

        if let Err(err) = validate_claims_structure(&claims) {
            return LicenceStatus::Malformed(err.to_string());
        }

        let Ok(now) = DateTime::parse_from_rfc3339(now_rfc3339).map(|dt| dt.with_timezone(&Utc))
        else {
            return LicenceStatus::Malformed("invalid verification timestamp".to_string());
        };
        let Ok(issued) =
            DateTime::parse_from_rfc3339(&claims.issued_at).map(|dt| dt.with_timezone(&Utc))
        else {
            return LicenceStatus::Malformed("invalid issued_at timestamp in claims".to_string());
        };
        let Ok(exp) =
            DateTime::parse_from_rfc3339(&claims.expires_at).map(|dt| dt.with_timezone(&Utc))
        else {
            return LicenceStatus::Malformed("invalid expires_at timestamp in claims".to_string());
        };

        let max_allowed_issued = now + Duration::seconds(self.max_clock_skew_secs);
        if issued > max_allowed_issued {
            return LicenceStatus::Malformed(format!(
                "licence issued_at ({}) is in the future beyond {}s clock skew tolerance",
                claims.issued_at, self.max_clock_skew_secs
            ));
        }

        if let Some(entry) = self.revocations.get(&claims.licence_id) {
            return LicenceStatus::InvalidSignature(format!(
                "licence {} revoked: {}",
                claims.licence_id, entry.reason
            ));
        }
        if let Some(hook) = &self.revocation_hook
            && let Some(reason) = hook.check(&claims.licence_id)
        {
            return LicenceStatus::InvalidSignature(format!(
                "licence {} revoked: {reason}",
                claims.licence_id
            ));
        }

        if now <= exp {
            LicenceStatus::Valid(claims)
        } else {
            let overdue_days = (now - exp).num_days().max(0) as u32;
            let remaining = self.grace_days.saturating_sub(overdue_days);
            LicenceStatus::Expired {
                claims,
                grace_days_remaining: remaining,
            }
        }
    }

    fn enforce_tier(&self, status: &LicenceStatus, required: LicenceTier) -> Result<()> {
        let actual = status.effective_tier();
        if actual >= required {
            Ok(())
        } else {
            Err(BifolioError::TierRequired {
                required_tier: format!("{required:?}"),
                message: format!("current tier is {actual:?}"),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_claims(tier: LicenceTier) -> LicenceClaims {
        LicenceClaims {
            licence_id: "BFL-2026-000001".to_string(),
            tier,
            holder_email: "eng@example.com".to_string(),
            holder_org: Some("Example Localization Ltd".to_string()),
            seats: tier.default_seats(),
            issued_at: "2026-01-01T00:00:00Z".to_string(),
            expires_at: "2027-01-01T00:00:00Z".to_string(),
            features: default_features_for_tier(tier),
            key_id: DEV_KEY_ID.to_string(),
        }
    }

    #[test]
    fn valid_pro_team_site_tokens() {
        let signing = SigningKey::from_bytes(&[0u8; 32]);
        let verifier = Ed25519LicenceVerifier::default();

        for (tier, expected_seats, expected_gbp) in [
            (LicenceTier::Pro, 1, 290),
            (LicenceTier::Team, 5, 990),
            (LicenceTier::Site, 50, 3_900),
        ] {
            let claims = sample_claims(tier);
            assert_eq!(claims.seats, expected_seats);
            assert_eq!(annual_price_gbp(tier), expected_gbp);
            assert_eq!(annual_price_pence(tier), expected_gbp * 100);

            let token = sign_licence(&claims, &signing).expect("sign");
            assert!(token.starts_with("BFL1."));
            let status = verifier.verify(&token, "2026-06-01T00:00:00Z");
            assert_eq!(status, LicenceStatus::Valid(claims.clone()));
            assert_eq!(status.effective_tier(), tier);
            assert!(verifier.enforce_tier(&status, tier).is_ok());

            // Also verify long-form BIFOLIO-v1 prefix alias
            let alt_token =
                sign_licence_with_prefix(ALT_TOKEN_PREFIX, &claims, &signing).expect("sign alt");
            assert!(alt_token.starts_with("BIFOLIO-v1."));
            assert_eq!(
                verifier.verify(&alt_token, "2026-06-01T00:00:00Z"),
                LicenceStatus::Valid(claims)
            );
        }
    }

    #[test]
    fn tamper_payload_and_signature_rejected() {
        let signing = SigningKey::from_bytes(&[0u8; 32]);
        let verifier = Ed25519LicenceVerifier::default();
        let claims = sample_claims(LicenceTier::Pro);
        let token = sign_licence(&claims, &signing).expect("sign");
        let parts: Vec<&str> = token.split('.').collect();

        // Flip 1 character in payload
        let flipped_p = if parts[1].starts_with('B') { "C" } else { "B" };
        let tampered_payload = format!("{}.{flipped_p}{}.{}", parts[0], &parts[1][1..], parts[2]);
        assert!(matches!(
            verifier.verify(&tampered_payload, "2026-06-01T00:00:00Z"),
            LicenceStatus::InvalidSignature(_)
        ));

        // Flip 1 character in signature
        let flipped_s = if parts[2].starts_with('B') { "C" } else { "B" };
        let tampered_sig = format!("{}.{}.{flipped_s}{}", parts[0], parts[1], &parts[2][1..]);
        assert!(matches!(
            verifier.verify(&tampered_sig, "2026-06-01T00:00:00Z"),
            LicenceStatus::InvalidSignature(_)
        ));

        // Elevate tier in payload without re-signing
        let mut escalated = claims;
        escalated.tier = LicenceTier::Site;
        let escalated_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&escalated).unwrap());
        let escalated_token = format!("{}.{}.{}", parts[0], escalated_b64, parts[2]);
        assert!(matches!(
            verifier.verify(&escalated_token, "2026-06-01T00:00:00Z"),
            LicenceStatus::InvalidSignature(_)
        ));
    }

    #[test]
    fn wrong_signing_key_rejected() {
        let wrong_signing = SigningKey::from_bytes(&[0x11u8; 32]);
        let verifier = Ed25519LicenceVerifier::default();
        let claims = sample_claims(LicenceTier::Team);
        let token = sign_licence(&claims, &wrong_signing).expect("sign");

        assert!(matches!(
            verifier.verify(&token, "2026-06-01T00:00:00Z"),
            LicenceStatus::InvalidSignature(_)
        ));
    }

    #[test]
    fn key_rotation_supports_multiple_keys_and_retirement() {
        let key_v1 = SigningKey::from_bytes(&[0u8; 32]);
        let key_v2 = SigningKey::from_bytes(&[0x42u8; 32]);

        let verifier =
            Ed25519LicenceVerifier::default().add_key("prod-2026-q4", key_v2.verifying_key());

        let claims_v1 = sample_claims(LicenceTier::Pro);
        let tok_v1 = sign_licence(&claims_v1, &key_v1).expect("sign v1");

        let mut claims_v2 = sample_claims(LicenceTier::Site);
        claims_v2.key_id = "prod-2026-q4".to_string();
        let tok_v2 = sign_licence(&claims_v2, &key_v2).expect("sign v2");

        // Both active keys verify cleanly
        assert_eq!(
            verifier.verify(&tok_v1, "2026-06-01T00:00:00Z"),
            LicenceStatus::Valid(claims_v1)
        );
        assert_eq!(
            verifier.verify(&tok_v2, "2026-06-01T00:00:00Z"),
            LicenceStatus::Valid(claims_v2.clone())
        );

        // Cross-key forgery (claims say prod-2026-q4, signed by dev-1) must fail
        let forged = sign_licence(&claims_v2, &key_v1).expect("sign forged");
        assert!(matches!(
            verifier.verify(&forged, "2026-06-01T00:00:00Z"),
            LicenceStatus::InvalidSignature(_)
        ));

        // Retiring dev-1 rejects old tokens while prod-2026-q4 stays valid
        let rotated = verifier.remove_key(DEV_KEY_ID);
        assert!(matches!(
            rotated.verify(&tok_v1, "2026-06-01T00:00:00Z"),
            LicenceStatus::InvalidSignature(_)
        ));
        assert_eq!(
            rotated.verify(&tok_v2, "2026-06-01T00:00:00Z"),
            LicenceStatus::Valid(claims_v2)
        );
    }

    #[test]
    fn expiry_grace_period_and_hard_downgrade() {
        let signing = SigningKey::from_bytes(&[0u8; 32]);
        let verifier = Ed25519LicenceVerifier::default();
        let claims = sample_claims(LicenceTier::Pro);
        let token = sign_licence(&claims, &signing).expect("sign");

        // Exact expiry instant is still valid
        assert!(matches!(
            verifier.verify(&token, "2027-01-01T00:00:00Z"),
            LicenceStatus::Valid(_)
        ));

        // 4 days after expiry -> within 14-day grace period, retains Pro tier
        let in_grace = verifier.verify(&token, "2027-01-05T00:00:00Z");
        assert_eq!(
            in_grace,
            LicenceStatus::Expired {
                claims: claims.clone(),
                grace_days_remaining: 10,
            }
        );
        assert_eq!(in_grace.effective_tier(), LicenceTier::Pro);

        // 15 days after expiry -> past grace period, hard downgrade to Free
        let past_grace = verifier.verify(&token, "2027-01-16T00:00:00Z");
        assert_eq!(
            past_grace,
            LicenceStatus::Expired {
                claims,
                grace_days_remaining: 0,
            }
        );
        assert_eq!(past_grace.effective_tier(), LicenceTier::Free);
        assert!(
            verifier
                .enforce_tier(&past_grace, LicenceTier::Pro)
                .is_err()
        );
    }

    #[test]
    fn clock_skew_future_issued_at_rejected() {
        let signing = SigningKey::from_bytes(&[0u8; 32]);
        let verifier = Ed25519LicenceVerifier::default().with_max_clock_skew_secs(300);
        let claims = sample_claims(LicenceTier::Pro); // issued_at: 2026-01-01T00:00:00Z
        let token = sign_licence(&claims, &signing).expect("sign");

        // 2 minutes before issued_at -> within 5-minute clock skew tolerance
        assert!(matches!(
            verifier.verify(&token, "2025-12-31T23:58:00Z"),
            LicenceStatus::Valid(_)
        ));

        // 1 hour before issued_at -> exceeds clock skew tolerance
        assert!(matches!(
            verifier.verify(&token, "2025-12-31T23:00:00Z"),
            LicenceStatus::Malformed(_)
        ));
    }

    #[test]
    fn malformed_empty_unknown_tier_rejected() {
        let signing = SigningKey::from_bytes(&[0u8; 32]);
        let verifier = Ed25519LicenceVerifier::default();

        assert_eq!(
            verifier.verify("   ", "2026-06-01T00:00:00Z"),
            LicenceStatus::Missing
        );
        assert!(matches!(
            verifier.verify("NOT-A-KEY", "2026-06-01T00:00:00Z"),
            LicenceStatus::Malformed(_)
        ));
        assert!(matches!(
            verifier.verify("BFL1.only_two_parts", "2026-06-01T00:00:00Z"),
            LicenceStatus::Malformed(_)
        ));
        assert!(matches!(
            verifier.verify("BFL1.abc.!!!bad-base64!!!", "2026-06-01T00:00:00Z"),
            LicenceStatus::Malformed(_)
        ));
        assert!(matches!(
            verifier.verify("BFL1.abc.AAAA", "2026-06-01T00:00:00Z"),
            LicenceStatus::Malformed(_)
        ));

        // Validly signed payload with an unknown tier must fail JSON deserialization as Malformed
        let unknown_tier_json = serde_json::json!({
            "licence_id": "BFL-2026-999999",
            "tier": "ultra_platinum",
            "holder_email": "test@example.com",
            "seats": 1,
            "issued_at": "2026-01-01T00:00:00Z",
            "expires_at": "2027-01-01T00:00:00Z",
            "key_id": DEV_KEY_ID,
        });
        let payload_b64 = URL_SAFE_NO_PAD.encode(unknown_tier_json.to_string().as_bytes());
        let sig = signing.sign(payload_b64.as_bytes());
        let bad_tier_tok = format!(
            "{TOKEN_PREFIX}.{payload_b64}.{}",
            URL_SAFE_NO_PAD.encode(sig.to_bytes())
        );
        assert!(matches!(
            verifier.verify(&bad_tier_tok, "2026-06-01T00:00:00Z"),
            LicenceStatus::Malformed(_)
        ));
    }

    #[test]
    fn revocation_list_and_hook_block_revoked_licences() {
        let signing = SigningKey::from_bytes(&[0u8; 32]);
        let claims = sample_claims(LicenceTier::Pro);
        let token = sign_licence(&claims, &signing).expect("sign");

        let mut list = RevocationList::new();
        list.revoke(&claims.licence_id, "subscription_cancelled", None);
        let v_list = Ed25519LicenceVerifier::default().with_revocation_list(list);
        let status = v_list.verify(&token, "2026-06-01T00:00:00Z");
        assert!(
            matches!(status, LicenceStatus::InvalidSignature(ref msg) if msg.contains("revoked"))
        );
        assert_eq!(status.effective_tier(), LicenceTier::Free);

        let hook = RevocationHook::new(|id| {
            if id == "BFL-2026-000001" {
                Some("chargeback".to_string())
            } else {
                None
            }
        });
        let v_hook = Ed25519LicenceVerifier::default().with_revocation_hook(hook);
        assert!(matches!(
            v_hook.verify(&token, "2026-06-01T00:00:00Z"),
            LicenceStatus::InvalidSignature(ref msg) if msg.contains("chargeback")
        ));
    }

    #[test]
    fn feature_and_seat_and_segment_gating() {
        assert!(check_feature(LicenceTier::Free, Feature::SingleFileCli).is_ok());
        assert!(check_feature(LicenceTier::Free, Feature::Tm).is_err());
        assert!(check_feature(LicenceTier::Pro, Feature::Tm).is_ok());
        assert!(check_feature(LicenceTier::Pro, Feature::Lqa).is_ok());
        assert!(check_feature(LicenceTier::Pro, Feature::Migration).is_ok());
        assert!(check_feature(LicenceTier::Pro, Feature::WebCat).is_err());
        assert!(check_feature(LicenceTier::Team, Feature::WebCat).is_ok());
        assert!(check_feature(LicenceTier::Team, Feature::GithubAction).is_ok());
        assert!(check_feature(LicenceTier::Team, Feature::SsoAudit).is_err());
        assert!(check_feature(LicenceTier::Site, Feature::SsoAudit).is_ok());
        assert!(check_feature(LicenceTier::Site, Feature::SdkApi).is_ok());
        assert!(check_feature_name(LicenceTier::Pro, "lqa_sarif").is_ok());
        assert!(check_feature_name(LicenceTier::Pro, "nonexistent_flag").is_err());

        assert!(check_segment_limit(&LicenceStatus::Missing, 500).is_ok());
        assert!(check_segment_limit(&LicenceStatus::Missing, 501).is_err());

        let pro_claims = sample_claims(LicenceTier::Pro);
        assert!(check_segment_limit(&LicenceStatus::Valid(pro_claims.clone()), 100_000).is_ok());
        assert!(check_seat_limit(&pro_claims, 1).is_ok());
        assert!(check_seat_limit(&pro_claims, 2).is_err());
    }

    #[test]
    fn hex_key_roundtrip_matches_dev_and_prod_constants() {
        let signing = parse_signing_key_hex(&"00".repeat(32)).expect("parse dev seed");
        let pub_hex = encode_hex_32(signing.verifying_key().as_bytes());
        assert_eq!(pub_hex, DEV_PUBLIC_KEY_HEX);
        let parsed_vk = parse_verifying_key_hex(&pub_hex).expect("parse pub hex");
        assert_eq!(parsed_vk.as_bytes(), &DEV_PUBLIC_KEY_BYTES);

        let prod_vk = parse_verifying_key_hex(PROD_PUBLIC_KEY_HEX).expect("parse prod pub hex");
        assert_eq!(prod_vk.as_bytes(), &PROD_PUBLIC_KEY_BYTES);
        assert_eq!(encode_hex_32(prod_vk.as_bytes()), PROD_PUBLIC_KEY_HEX);

        let default_ring = KeyRing::default();
        assert_eq!(default_ring.get(PROD_KEY_ID), Some(&prod_vk));
    }
}
