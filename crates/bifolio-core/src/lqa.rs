//! Automated Localization QA (LQA) IR, MQM dimensions, and SARIF 2.1.0 report schema.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::locale::LocaleId;

/// Severity level for an LQA finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LqaSeverity {
    Info,
    Warning,
    Error,
    Critical,
}

impl LqaSeverity {
    /// Map to SARIF 2.1.0 result level string.
    pub fn sarif_level(&self) -> &'static str {
        match self {
            Self::Critical | Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "note",
        }
    }

    /// Default MQM penalty multiplier for this severity.
    pub fn default_penalty(&self) -> f32 {
        match self {
            Self::Critical => 25.0,
            Self::Error => 5.0,
            Self::Warning => 1.0,
            Self::Info => 0.0,
        }
    }
}

/// High-level category grouping the 35+ deterministic Bifolio LQA checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LqaCategory {
    Tags,
    IcuAndPlurals,
    Placeholders,
    NumbersDatesPunctuation,
    Terminology,
    UiLengthAndBidi,
    ConsistencyAndCompleteness,
    FormatConformance,
}

/// Multidimensional Quality Metrics (MQM) top-level error typology dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MqmDimension {
    Accuracy,
    Fluency,
    Terminology,
    Style,
    LocaleConventions,
    DesignAndMarkup,
    Internationalization,
}

/// Stable identifier for an LQA rule (e.g. `LQA-ICU-001`, `LQA-TAG-002`, `LQA-PH-001`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LqaRuleId(pub String);

impl LqaRuleId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LqaRuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Single LQA issue reported against a document, unit, or segment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LqaIssue {
    pub rule_id: LqaRuleId,
    pub category: LqaCategory,
    pub mqm: MqmDimension,
    pub severity: LqaSeverity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_id: Option<String>,
    pub segment_id: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_excerpt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_excerpt: Option<String>,
    /// Optional UTF-8 byte span `(start, end)` within target text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<(usize, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
    #[serde(default)]
    pub penalty_weight: f32,
}

/// Configuration controlling which LQA rules run and what thresholds fail a CI gate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LqaConfig {
    /// Enabled rule categories (empty means all categories enabled).
    #[serde(default)]
    pub enabled_categories: Vec<LqaCategory>,
    /// Explicit rule IDs to suppress.
    #[serde(default)]
    pub disabled_rules: Vec<LqaRuleId>,
    /// Per-rule severity overrides keyed by rule ID string.
    #[serde(default)]
    pub severity_overrides: BTreeMap<String, LqaSeverity>,
    /// Maximum allowed target-to-source expansion ratio before flagging length warning.
    pub max_expansion_ratio: f32,
    /// Minimum severity that causes `LqaReport::passed` to become `false`.
    pub fail_on_severity: LqaSeverity,
    /// Enable TBX glossary adherence checks when a `Glossary` is provided.
    pub check_glossary: bool,
    /// Enable cross-segment source/target consistency checks.
    pub check_consistency: bool,
    /// Minimum MQM quality score (0.0–100.0) required to pass.
    pub mqm_pass_threshold: f32,
}

impl Default for LqaConfig {
    fn default() -> Self {
        Self {
            enabled_categories: Vec::new(),
            disabled_rules: Vec::new(),
            severity_overrides: BTreeMap::new(),
            max_expansion_ratio: 2.0,
            fail_on_severity: LqaSeverity::Error,
            check_glossary: true,
            check_consistency: true,
            mqm_pass_threshold: 95.0,
        }
    }
}

/// Aggregated Localization QA report with MQM quality score and gate pass/fail verdict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LqaReport {
    pub document_id: String,
    pub source_locale: LocaleId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_locale: Option<LocaleId>,
    pub checked_segments: usize,
    pub checked_words: usize,
    pub issues: Vec<LqaIssue>,
    pub counts_by_severity: BTreeMap<String, usize>,
    pub counts_by_category: BTreeMap<String, usize>,
    /// MQM score in `[0.0, 100.0]` (`100 - (total_penalty / max(checked_words, 1)) * 100`, clamped).
    pub mqm_score: f32,
    pub passed: bool,
}

// ---------------------------------------------------------------------------
// SARIF 2.1.0 Schema Types (for GitHub Code Scanning / CI / VS Code integration)
// ---------------------------------------------------------------------------

/// SARIF 2.1.0 message object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SarifMessage {
    pub text: String,
}

/// SARIF 2.1.0 artifact location reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SarifArtifactLocation {
    pub uri: String,
}

/// SARIF 2.1.0 optional text region.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SarifRegion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_line: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_column: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byte_offset: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byte_length: Option<usize>,
}

/// SARIF 2.1.0 physical location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SarifPhysicalLocation {
    pub artifact_location: SarifArtifactLocation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<SarifRegion>,
}

/// SARIF 2.1.0 location wrapper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SarifLocation {
    pub physical_location: SarifPhysicalLocation,
}

/// SARIF 2.1.0 rule descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SarifRule {
    pub id: String,
    pub name: String,
    pub short_description: SarifMessage,
}

/// SARIF 2.1.0 tool driver metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SarifDriver {
    pub name: String,
    pub version: String,
    pub information_uri: String,
    #[serde(default)]
    pub rules: Vec<SarifRule>,
}

/// SARIF 2.1.0 tool wrapper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SarifTool {
    pub driver: SarifDriver,
}

/// SARIF 2.1.0 single finding result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SarifResult {
    pub rule_id: String,
    pub level: String,
    pub message: SarifMessage,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locations: Vec<SarifLocation>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, String>,
}

/// SARIF 2.1.0 run container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SarifRun {
    pub tool: SarifTool,
    pub results: Vec<SarifResult>,
}

/// Top-level SARIF 2.1.0 log envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SarifReport {
    #[serde(rename = "$schema")]
    pub schema: String,
    pub version: String,
    pub runs: Vec<SarifRun>,
}

impl SarifReport {
    /// Canonical OASIS SARIF 2.1.0 JSON schema URI.
    pub const SCHEMA_URI: &'static str =
        "https://json.schemastore.org/sarif-2.1.0.json";
    /// Canonical SARIF version string.
    pub const VERSION: &'static str = "2.1.0";
}
