//! LISA SRX 2.0 (Segmentation Rules eXchange) IR and segmentation output types.

use serde::{Deserialize, Serialize};

use crate::locale::LocaleId;

/// Single SRX 2.0 `<rule break="yes|no">` with optional `<beforebreak>` and `<afterbreak>` regexes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SrxRule {
    /// True for a break rule (`break="yes"`), false for an exception (`break="no"`).
    pub is_break: bool,
    /// Regular expression matching text immediately before the candidate split boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_break: Option<String>,
    /// Regular expression matching text immediately after the candidate split boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_break: Option<String>,
}

/// Named collection of ordered SRX rules (`<languagerule languagerulename="...">`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageRule {
    pub name: String,
    pub rules: Vec<SrxRule>,
}

/// Mapping from a BCP-47 language pattern regex to a `LanguageRule::name` (`<languagemap>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageMap {
    /// Regular expression matching locale codes (e.g. `^[Ee][Nn].*` or `.*`).
    pub language_pattern: String,
    /// Name of the referenced `LanguageRule`.
    pub language_rule_name: String,
}

/// Parsed LISA SRX 2.0 rule set document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SrxDocument {
    /// SRX specification version (normally `"2.0"`).
    pub version: String,
    /// Whether matching `<languagemap>` entries cascade (`cascade="yes"`).
    pub cascade: bool,
    /// Header `segmentsubflows` flag.
    #[serde(default = "default_true")]
    pub segment_subflows: bool,
    /// Header `formathandle` preference for start tags.
    #[serde(default)]
    pub include_start_formatting: bool,
    /// Header `formathandle` preference for end tags.
    #[serde(default = "default_true")]
    pub include_end_formatting: bool,
    /// Header `formathandle` preference for isolated tags.
    #[serde(default)]
    pub include_isolated_formatting: bool,
    /// All named `<languagerule>` definitions.
    pub language_rules: Vec<LanguageRule>,
    /// Ordered `<languagemap>` rules evaluated against target locale.
    pub language_maps: Vec<LanguageMap>,
}

fn default_true() -> bool {
    true
}

/// Individual segmented span with lossless byte offsets and boundary whitespace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentedSpan {
    /// Segment text content.
    pub text: String,
    /// Inclusive UTF-8 byte start offset in `SegmentationResult::original`.
    pub start_byte: usize,
    /// Exclusive UTF-8 byte end offset in `SegmentationResult::original`.
    pub end_byte: usize,
    /// Optional leading whitespace stripped from the editable segment (preserved for lossless merge).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub leading_ws: String,
    /// Optional trailing whitespace stripped from the editable segment (preserved for lossless merge).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub trailing_ws: String,
}

/// Complete result of applying SRX 2.0 segmentation to a source text block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentationResult {
    pub locale: LocaleId,
    pub original: String,
    pub segments: Vec<SegmentedSpan>,
}
