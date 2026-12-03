//! Offline Ed25519 licence signing, verification & tier gate (Walking Skeleton).

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bifolio_core::{
    BifolioError, LicenceClaims, LicenceStatus, LicenceTier, LicenceVerifier, Result,
};
use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};

/// Token prefix identifying Bifolio v1 Ed25519 offline licence keys (`BFL1.<payload>.<sig>`).
pub const TOKEN_PREFIX: &str = "BFL1";

/// Default grace period (in days) after expiry before hard downgrade to Free.
pub const DEFAULT_GRACE_DAYS: u32 = 14;

/// Deterministic development/sandbox Ed25519 public key (replaced/rotated via key_id in WS-6).
const DEV_PUBLIC_KEY_BYTES: [u8; 32] = [
    0x3b, 0x6a, 0x27, 0xbc, 0xce, 0xb6, 0xa4, 0x2d, 0x62, 0xa3, 0xa8, 0xd0, 0x2a, 0x6f, 0x0d, 0x73,
    0x65, 0x32, 0x15, 0x77, 0x1d, 0xe2, 0x43, 0xa6, 0x3a, 0xc0, 0x48, 0xa1, 0x8b, 0x59, 0xda, 0x29,
];

/// Sign `claims` with an Ed25519 `SigningKey`, producing a `BFL1.<payload>.<sig>` token.
pub fn sign_licence(claims: &LicenceClaims, signing_key: &SigningKey) -> Result<String> {
    let payload_bytes =
        serde_json::to_vec(claims).map_err(|e| BifolioError::Licence(e.to_string()))?;
    let payload_b64 = URL_SAFE_NO_PAD.encode(&payload_bytes);
    let sig: Signature = signing_key.sign(payload_b64.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig.to_bytes());
    Ok(format!("{TOKEN_PREFIX}.{payload_b64}.{sig_b64}"))
}

/// Offline Ed25519 licence verifier implementing `bifolio_core::LicenceVerifier`.
#[derive(Debug, Clone)]
pub struct Ed25519LicenceVerifier {
    verifying_key: VerifyingKey,
    grace_days: u32,
}

impl Default for Ed25519LicenceVerifier {
    fn default() -> Self {
        let verifying_key =
            VerifyingKey::from_bytes(&DEV_PUBLIC_KEY_BYTES).expect("valid embedded Ed25519 key");
        Self {
            verifying_key,
            grace_days: DEFAULT_GRACE_DAYS,
        }
    }
}

impl Ed25519LicenceVerifier {
    /// Create a verifier pinned to an explicit Ed25519 `VerifyingKey`.
    pub fn with_verifying_key(verifying_key: VerifyingKey) -> Self {
        Self {
            verifying_key,
            grace_days: DEFAULT_GRACE_DAYS,
        }
    }
}

impl LicenceVerifier for Ed25519LicenceVerifier {
    fn verify(&self, token: &str, now_rfc3339: &str) -> LicenceStatus {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return LicenceStatus::Missing;
        }
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() != 3 || parts[0] != TOKEN_PREFIX {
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

        if self
            .verifying_key
            .verify(parts[1].as_bytes(), &sig)
            .is_err()
        {
            return LicenceStatus::InvalidSignature("Ed25519 signature mismatch".to_string());
        }

        let Ok(payload_bytes) = URL_SAFE_NO_PAD.decode(parts[1]) else {
            return LicenceStatus::Malformed("invalid base64url payload".to_string());
        };
        let Ok(claims) = serde_json::from_slice::<LicenceClaims>(&payload_bytes) else {
            return LicenceStatus::Malformed("invalid licence claims JSON".to_string());
        };

        let Ok(now) = DateTime::parse_from_rfc3339(now_rfc3339).map(|dt| dt.with_timezone(&Utc))
        else {
            return LicenceStatus::Malformed("invalid verification timestamp".to_string());
        };
        let Ok(exp) =
            DateTime::parse_from_rfc3339(&claims.expires_at).map(|dt| dt.with_timezone(&Utc))
        else {
            return LicenceStatus::Malformed("invalid expires_at timestamp in claims".to_string());
        };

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

    #[test]
    fn sign_verify_and_detect_tamper() {
        let signing = SigningKey::from_bytes(&[0u8; 32]);
        let verifier = Ed25519LicenceVerifier::with_verifying_key(signing.verifying_key());
        let claims = LicenceClaims {
            licence_id: "BFL-2026-0001".to_string(),
            tier: LicenceTier::Pro,
            holder_email: "eng@example.com".to_string(),
            holder_org: Some("Example Ltd".to_string()),
            seats: 1,
            issued_at: "2026-01-01T00:00:00Z".to_string(),
            expires_at: "2027-01-01T00:00:00Z".to_string(),
            features: vec!["tm".to_string(), "lqa".to_string()],
            key_id: "dev-1".to_string(),
        };

        let token = sign_licence(&claims, &signing).expect("sign");
        assert_eq!(
            verifier.verify(&token, "2026-06-01T00:00:00Z"),
            LicenceStatus::Valid(claims.clone())
        );

        let mut tampered = token.clone();
        tampered.replace_range(5..6, if &token[5..6] == "A" { "B" } else { "A" });
        assert!(matches!(
            verifier.verify(&tampered, "2026-06-01T00:00:00Z"),
            LicenceStatus::InvalidSignature(_)
        ));
    }
}
