//! Offline revocation list and pluggable revocation check hook.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use bifolio_core::{BifolioError, Result};
use serde::{Deserialize, Serialize};

/// Single entry in an offline Bifolio licence revocation list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationEntry {
    /// Revoked licence serial ID (e.g. `BFL-2026-000123`).
    pub licence_id: String,
    /// Human-readable reason (e.g. `"subscription_cancelled"`, `"chargeback"`).
    pub reason: String,
    /// Optional RFC 3339 timestamp when revocation took effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_at: Option<String>,
}

/// Offline list of revoked Bifolio licence IDs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationList {
    entries: BTreeMap<String, RevocationEntry>,
}

impl RevocationList {
    /// Create an empty revocation list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a licence ID to the revocation list.
    pub fn revoke(
        &mut self,
        licence_id: impl Into<String>,
        reason: impl Into<String>,
        revoked_at: Option<String>,
    ) {
        let id = licence_id.into();
        self.entries.insert(
            id.clone(),
            RevocationEntry {
                licence_id: id,
                reason: reason.into(),
                revoked_at,
            },
        );
    }

    /// Remove a licence ID from the revocation list (e.g. after reactivation).
    pub fn unrevoke(&mut self, licence_id: &str) -> bool {
        self.entries.remove(licence_id).is_some()
    }

    /// Returns the revocation entry if `licence_id` is revoked.
    pub fn get(&self, licence_id: &str) -> Option<&RevocationEntry> {
        self.entries.get(licence_id)
    }

    /// Returns `true` if `licence_id` is present in the revocation list.
    pub fn is_revoked(&self, licence_id: &str) -> bool {
        self.entries.contains_key(licence_id)
    }

    /// Number of revoked licence IDs.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no licences are revoked.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Parse a JSON array of `RevocationEntry` objects or a `RevocationList` document.
    pub fn from_json_str(json_str: &str) -> Result<Self> {
        if let Ok(list) = serde_json::from_str::<RevocationList>(json_str) {
            return Ok(list);
        }
        let entries: Vec<RevocationEntry> = serde_json::from_str(json_str)
            .map_err(|e| BifolioError::Licence(format!("invalid revocation list JSON: {e}")))?;
        let mut list = Self::new();
        for entry in entries {
            list.entries.insert(entry.licence_id.clone(), entry);
        }
        Ok(list)
    }
}

type RevocationCallback = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Optional dynamic hook for checking whether a licence ID has been revoked.
///
/// Returning `Some(reason)` marks the licence as revoked; `None` allows it.
#[derive(Clone)]
pub struct RevocationHook {
    callback: Arc<RevocationCallback>,
}

impl RevocationHook {
    /// Wrap a closure as a `RevocationHook`.
    pub fn new<F>(f: F) -> Self
    where
        F: Fn(&str) -> Option<String> + Send + Sync + 'static,
    {
        Self {
            callback: Arc::new(f),
        }
    }

    /// Evaluate the hook for `licence_id`.
    pub fn check(&self, licence_id: &str) -> Option<String> {
        (self.callback)(licence_id)
    }
}

impl fmt::Debug for RevocationHook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RevocationHook(<fn>)")
    }
}
