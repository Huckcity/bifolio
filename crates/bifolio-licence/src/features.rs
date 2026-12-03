//! Feature gates, commercial tier pricing, and seat/segment enforcement.

use bifolio_core::{BifolioError, LicenceClaims, LicenceStatus, LicenceTier, Result};

/// Commercial feature flags gated by Bifolio licence tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Feature {
    /// Single-file inspect, check, and extract (available on Free).
    SingleFileCli,
    /// Browser WASM studio up to 500 segments/file (available on Free).
    WasmStudioFree,
    /// Unlimited segments per file (Pro+).
    UnlimitedSegments,
    /// Offline SQLite TMX/TBX translation memory & leverage matrix (Pro+).
    Tm,
    /// Automated batch CI LQA gate with MQM & SARIF 2.1.0 output (Pro+).
    Lqa,
    /// Legacy SDLXLIFF / MQXLIFF / Crowdin / Lokalise migration (Pro+).
    Migration,
    /// Self-hosted / hosted Web CAT & TMS workbench (Team+).
    WebCat,
    /// Shared translation memory & glossaries across team seats (Team+).
    SharedTm,
    /// Bilingual review pack export/re-import and Git/PR bilingual diff (Team+).
    ReviewPack,
    /// GitHub Action PR LQA gate integration (Team+).
    GithubAction,
    /// Enterprise SSO & audit logs (Site).
    SsoAudit,
    /// Commercial SDK / API engine licence (Site).
    SdkApi,
}

impl Feature {
    /// Canonical snake_case feature identifier embedded in licence claims.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SingleFileCli => "single_file_cli",
            Self::WasmStudioFree => "wasm_studio_free",
            Self::UnlimitedSegments => "unlimited_segments",
            Self::Tm => "tm",
            Self::Lqa => "lqa",
            Self::Migration => "migration",
            Self::WebCat => "web_cat",
            Self::SharedTm => "shared_tm",
            Self::ReviewPack => "review_pack",
            Self::GithubAction => "github_action",
            Self::SsoAudit => "sso_audit",
            Self::SdkApi => "sdk_api",
        }
    }

    /// Parse a feature identifier string (case-insensitive, supports common aliases).
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "single_file_cli" | "single_file" | "inspect" | "extract" => Some(Self::SingleFileCli),
            "wasm_studio_free" | "wasm" => Some(Self::WasmStudioFree),
            "unlimited_segments" | "unlimited" => Some(Self::UnlimitedSegments),
            "tm" | "translation_memory" | "leverage" => Some(Self::Tm),
            "lqa" | "lqa_sarif" | "lqa_mqm" | "batch_ci" => Some(Self::Lqa),
            "migration" | "sdlxliff" | "mqxliff" => Some(Self::Migration),
            "web_cat" | "tms" | "tms_server" => Some(Self::WebCat),
            "shared_tm" | "glossary_sync" => Some(Self::SharedTm),
            "review_pack" | "git_diff" | "bilingual_diff" => Some(Self::ReviewPack),
            "github_action" | "pr_checks" => Some(Self::GithubAction),
            "sso_audit" | "sso" | "audit_log" | "audit_logs" => Some(Self::SsoAudit),
            "sdk_api" | "sdk" | "api" => Some(Self::SdkApi),
            _ => None,
        }
    }

    /// Minimum `LicenceTier` required to use this feature.
    pub fn required_tier(self) -> LicenceTier {
        match self {
            Self::SingleFileCli | Self::WasmStudioFree => LicenceTier::Free,
            Self::UnlimitedSegments | Self::Tm | Self::Lqa | Self::Migration => LicenceTier::Pro,
            Self::WebCat | Self::SharedTm | Self::ReviewPack | Self::GithubAction => {
                LicenceTier::Team
            }
            Self::SsoAudit | Self::SdkApi => LicenceTier::Site,
        }
    }
}

/// Annual GBP price (whole pounds) for each commercial tier from `docs/CHARTER.md`.
pub const fn annual_price_gbp(tier: LicenceTier) -> u32 {
    match tier {
        LicenceTier::Free => 0,
        LicenceTier::Pro => 290,
        LicenceTier::Team => 990,
        LicenceTier::Site => 3_900,
    }
}

/// Annual GBP price in minor units (pence) for Stripe billing.
pub const fn annual_price_pence(tier: LicenceTier) -> u32 {
    annual_price_gbp(tier) * 100
}

/// Default feature claim list minted into a licence key for `tier`.
pub fn default_features_for_tier(tier: LicenceTier) -> Vec<String> {
    let mut features = vec![
        "single_file_cli".to_string(),
        "wasm_studio_free".to_string(),
    ];
    if tier >= LicenceTier::Pro {
        features.extend([
            "unlimited_segments".to_string(),
            "tm".to_string(),
            "lqa".to_string(),
            "migration".to_string(),
        ]);
    }
    if tier >= LicenceTier::Team {
        features.extend([
            "web_cat".to_string(),
            "shared_tm".to_string(),
            "review_pack".to_string(),
            "github_action".to_string(),
        ]);
    }
    if tier >= LicenceTier::Site {
        features.extend(["sso_audit".to_string(), "sdk_api".to_string()]);
    }
    features
}

/// Verify that `tier` is permitted to access `feature`.
pub fn check_feature(tier: LicenceTier, feature: Feature) -> Result<()> {
    let required = feature.required_tier();
    if tier >= required {
        Ok(())
    } else {
        Err(BifolioError::TierRequired {
            required_tier: format!("{required:?}"),
            message: format!(
                "feature '{}' requires {:?} tier (current tier: {:?})",
                feature.as_str(),
                required,
                tier
            ),
        })
    }
}

/// Verify that `tier` is permitted to access a feature specified by name.
pub fn check_feature_name(tier: LicenceTier, feature_name: &str) -> Result<()> {
    let feature = Feature::parse(feature_name).ok_or_else(|| {
        BifolioError::Licence(format!("unknown Bifolio feature flag: '{feature_name}'"))
    })?;
    check_feature(tier, feature)
}

/// Check whether a verified `LicenceStatus` allows processing `segment_count` segments in one file.
pub fn check_segment_limit(status: &LicenceStatus, segment_count: usize) -> Result<()> {
    let tier = status.effective_tier();
    if let Some(limit) = tier.max_segments_per_file()
        && segment_count > limit
    {
        return Err(BifolioError::TierRequired {
            required_tier: "Pro".to_string(),
            message: format!(
                "file has {segment_count} segments, exceeding the Free tier limit of {limit}"
            ),
        });
    }
    Ok(())
}

/// Verify that `requested_seats` does not exceed the seat count encoded in `claims`.
pub fn check_seat_limit(claims: &LicenceClaims, requested_seats: u32) -> Result<()> {
    if requested_seats == 0 {
        return Ok(());
    }
    if requested_seats <= claims.seats {
        Ok(())
    } else {
        Err(BifolioError::TierRequired {
            required_tier: format!("{:?}", claims.tier),
            message: format!(
                "requested {requested_seats} seats, but licence {} allows {} seat(s)",
                claims.licence_id, claims.seats
            ),
        })
    }
}

/// Parse a commercial tier name (case-insensitive).
pub fn parse_tier(name: &str) -> Result<LicenceTier> {
    match name.trim().to_ascii_lowercase().as_str() {
        "free" => Ok(LicenceTier::Free),
        "pro" => Ok(LicenceTier::Pro),
        "team" => Ok(LicenceTier::Team),
        "site" | "enterprise" => Ok(LicenceTier::Site),
        other => Err(BifolioError::Licence(format!(
            "unknown licence tier: '{other}'"
        ))),
    }
}
