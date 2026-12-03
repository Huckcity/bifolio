//! Offline Ed25519 licence signing & verification engine (stub — implemented in WS-6).

use bifolio_core::{LicenceStatus, LicenceTier, LicenceVerifier, Result};

/// Placeholder Ed25519 licence verifier implementing `bifolio_core::LicenceVerifier`.
#[derive(Debug, Default, Clone)]
pub struct Ed25519LicenceVerifier;

impl LicenceVerifier for Ed25519LicenceVerifier {
    fn verify(&self, _token: &str, _now_rfc3339: &str) -> LicenceStatus {
        todo!("WS-6: implement Ed25519 offline licence verification")
    }

    fn enforce_tier(&self, _status: &LicenceStatus, _required: LicenceTier) -> Result<()> {
        todo!("WS-6: implement commercial tier gate")
    }
}
