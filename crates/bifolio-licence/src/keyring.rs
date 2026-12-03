//! Ed25519 keyring, key rotation, and hex key parsing helpers.

use std::collections::BTreeMap;

use bifolio_core::{BifolioError, Result};
use ed25519_dalek::{SigningKey, VerifyingKey};

/// Production Ed25519 key identifier embedded for live commercial licence verification.
pub const PROD_KEY_ID: &str = "prod-2026-1";

/// Production Ed25519 verifying public key bytes (`prod-2026-1`).
pub const PROD_PUBLIC_KEY_BYTES: [u8; 32] = [
    0xde, 0x73, 0x75, 0x30, 0xec, 0xa8, 0xff, 0xa1, 0x8c, 0xb0, 0xcf, 0x30, 0x90, 0xda, 0xca, 0x43,
    0x1c, 0x77, 0xe0, 0x3c, 0x08, 0xce, 0xff, 0x82, 0x42, 0x58, 0x99, 0x5a, 0x17, 0xb1, 0xef, 0xc4,
];

/// Hex representation of `PROD_PUBLIC_KEY_BYTES`.
pub const PROD_PUBLIC_KEY_HEX: &str =
    "de737530eca8ffa18cb0cf3090daca431c77e03c08ceff824258995a17b1efc4";

/// Default key identifier embedded for local development and sandbox verification.
pub const DEV_KEY_ID: &str = "dev-1";

/// Deterministic development/sandbox Ed25519 public key (seed `[0u8; 32]`).
pub const DEV_PUBLIC_KEY_BYTES: [u8; 32] = [
    0x3b, 0x6a, 0x27, 0xbc, 0xce, 0xb6, 0xa4, 0x2d, 0x62, 0xa3, 0xa8, 0xd0, 0x2a, 0x6f, 0x0d, 0x73,
    0x65, 0x32, 0x15, 0x77, 0x1d, 0xe2, 0x43, 0xa6, 0x3a, 0xc0, 0x48, 0xa1, 0x8b, 0x59, 0xda, 0x29,
];

/// Hex representation of `DEV_PUBLIC_KEY_BYTES`.
pub const DEV_PUBLIC_KEY_HEX: &str =
    "3b6a27bcceb6a42d62a3a8d02a6f0d73653215771de243a63ac048a18b59da29";

/// Decode a 64-character hex string into a 32-byte array.
pub fn decode_hex_32(hex_str: &str) -> Result<[u8; 32]> {
    let trimmed = hex_str.trim();
    if trimmed.len() != 64 {
        return Err(BifolioError::Licence(format!(
            "expected 64 hex characters (32 bytes), got {}",
            trimmed.len()
        )));
    }
    let bytes = trimmed.as_bytes();
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Ok(out)
}

/// Encode a 32-byte key into lowercase hex.
pub fn encode_hex_32(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_nibble(b: u8) -> Result<u8> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(BifolioError::Licence(format!(
            "invalid hex character '{}'",
            b as char
        ))),
    }
}

/// Parse an Ed25519 `SigningKey` from a 64-character hex seed.
pub fn parse_signing_key_hex(seed_hex: &str) -> Result<SigningKey> {
    let bytes = decode_hex_32(seed_hex)?;
    Ok(SigningKey::from_bytes(&bytes))
}

/// Parse an Ed25519 `VerifyingKey` from a 64-character hex public key.
pub fn parse_verifying_key_hex(pub_hex: &str) -> Result<VerifyingKey> {
    let bytes = decode_hex_32(pub_hex)?;
    VerifyingKey::from_bytes(&bytes)
        .map_err(|e| BifolioError::Licence(format!("invalid Ed25519 public key: {e}")))
}

/// Keyring supporting safe Ed25519 key rotation by `key_id`.
#[derive(Debug, Clone)]
pub struct KeyRing {
    keys: BTreeMap<String, VerifyingKey>,
}

impl Default for KeyRing {
    fn default() -> Self {
        let mut ring = Self::new();
        let prod_vk = VerifyingKey::from_bytes(&PROD_PUBLIC_KEY_BYTES)
            .expect("valid embedded production Ed25519 key");
        ring.insert(PROD_KEY_ID, prod_vk);
        #[cfg(any(test, debug_assertions, feature = "bench-key"))]
        {
            let dev_vk = VerifyingKey::from_bytes(&DEV_PUBLIC_KEY_BYTES)
                .expect("valid embedded development Ed25519 key");
            ring.insert(DEV_KEY_ID, dev_vk);
        }
        ring
    }
}

impl KeyRing {
    /// Create an empty keyring.
    pub fn new() -> Self {
        Self {
            keys: BTreeMap::new(),
        }
    }

    /// Create a keyring containing a single `key_id -> VerifyingKey` entry.
    pub fn single(key_id: impl Into<String>, key: VerifyingKey) -> Self {
        let mut ring = Self::new();
        ring.insert(key_id, key);
        ring
    }

    /// Insert or replace a verifying key under `key_id`.
    pub fn insert(&mut self, key_id: impl Into<String>, key: VerifyingKey) {
        self.keys.insert(key_id.into(), key);
    }

    /// Insert a hex-encoded verifying key under `key_id`.
    pub fn insert_hex(&mut self, key_id: impl Into<String>, pub_hex: &str) -> Result<()> {
        let vk = parse_verifying_key_hex(pub_hex)?;
        self.insert(key_id, vk);
        Ok(())
    }

    /// Retire/remove a rotated key from the keyring.
    pub fn remove(&mut self, key_id: &str) -> Option<VerifyingKey> {
        self.keys.remove(key_id)
    }

    /// Look up a verifying key by `key_id`.
    pub fn get(&self, key_id: &str) -> Option<&VerifyingKey> {
        self.keys.get(key_id)
    }

    /// Iterate over all `(key_id, VerifyingKey)` pairs in deterministic order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &VerifyingKey)> {
        self.keys.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Number of active keys in the keyring.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Returns `true` if no keys are loaded.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}
