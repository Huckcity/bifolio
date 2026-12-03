//! Bilingual Git/PR diff, migration review pack, and Ed25519 offline licensing IR.

use serde::{Deserialize, Serialize};

use crate::document::{RichText, SegmentState};
use crate::locale::LocaleId;

/// Classification of a bilingual segment change between two revisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffChangeKind {
    Added,
    Removed,
    ModifiedSource,
    ModifiedTarget,
    ModifiedBoth,
    ModifiedState,
    Unchanged,
}

/// Single segment-level bilingual diff entry between base and head revisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffEntry {
    pub unit_id: String,
    pub segment_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub change: DiffChangeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_source: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_source: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_target: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_target: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_state: Option<SegmentState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_state: Option<SegmentState>,
}

/// Complete bilingual diff between two versions of a localization document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilingualDiff {
    pub base_ref: String,
    pub head_ref: String,
    pub file_path: String,
    pub source_locale: LocaleId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_locale: Option<LocaleId>,
    pub entries: Vec<DiffEntry>,
    pub added_count: usize,
    pub removed_count: usize,
    pub modified_source_count: usize,
    pub modified_target_count: usize,
    pub words_changed: usize,
}

/// Bifolio commercial licence tier (from `docs/PICK.md`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum LicenceTier {
    #[default]
    Free,
    Pro,
    Team,
    Site,
}

impl LicenceTier {
    /// Maximum segments per file allowed on the Free tier (`None` = unlimited).
    pub const FREE_MAX_SEGMENTS: usize = 500;

    /// Returns the per-file segment limit, or `None` when unlimited.
    pub fn max_segments_per_file(&self) -> Option<usize> {
        match self {
            Self::Free => Some(Self::FREE_MAX_SEGMENTS),
            Self::Pro | Self::Team | Self::Site => None,
        }
    }

    /// Standard seat allocation for the tier.
    pub fn default_seats(&self) -> u32 {
        match self {
            Self::Free | Self::Pro => 1,
            Self::Team => 5,
            Self::Site => 50,
        }
    }

    /// True if tier unlocks offline TMX/TBX fuzzy TM, leverage, batch CI LQA, and SDLXLIFF/MQXLIFF migration.
    pub fn allows_pro_features(&self) -> bool {
        matches!(self, Self::Pro | Self::Team | Self::Site)
    }

    /// True if tier unlocks the hosted/self-hosted Web CAT & TMS workbench and GitHub Action PR checks.
    pub fn allows_team_features(&self) -> bool {
        matches!(self, Self::Team | Self::Site)
    }

    /// True if tier unlocks Site/Enterprise SSO, audit logs, and SDK/API engine licence.
    pub fn allows_site_features(&self) -> bool {
        matches!(self, Self::Site)
    }
}

/// Cryptographically signed payload embedded inside a Bifolio offline Ed25519 licence key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenceClaims {
    /// Unique licence serial identifier (e.g. `BFL-2026-000123`).
    pub licence_id: String,
    /// Commercial tier.
    pub tier: LicenceTier,
    /// Licensee contact email.
    pub holder_email: String,
    /// Optional licensee organization name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder_org: Option<String>,
    /// Licensed seat count.
    pub seats: u32,
    /// RFC 3339 issuance timestamp.
    pub issued_at: String,
    /// RFC 3339 expiration timestamp.
    pub expires_at: String,
    /// Optional fine-grained feature flags.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    /// Signing key identifier (supports safe key rotation).
    pub key_id: String,
}

/// Offline Ed25519 licence verification outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum LicenceStatus {
    /// Cryptographically valid and within expiry window.
    Valid(LicenceClaims),
    /// Cryptographically valid signature, but past `expires_at`.
    Expired {
        claims: LicenceClaims,
        grace_days_remaining: u32,
    },
    /// Signature verification failed or payload was tampered with.
    InvalidSignature(String),
    /// Token structure or JSON claims could not be decoded.
    Malformed(String),
    /// No licence key supplied (falls back to `LicenceTier::Free`).
    Missing,
}

impl LicenceStatus {
    /// Effective active tier granted by this licence status.
    pub fn effective_tier(&self) -> LicenceTier {
        match self {
            Self::Valid(claims) => claims.tier,
            Self::Expired {
                claims,
                grace_days_remaining,
            } if *grace_days_remaining > 0 => claims.tier,
            _ => LicenceTier::Free,
        }
    }
}
