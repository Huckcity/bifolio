//! Translation Memory (TMX 1.4b), fuzzy match scoring, leverage analysis, and TBX v3 glossary IR.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::document::RichText;
use crate::locale::LocaleId;

/// Provenance of a translation candidate or applied target segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchOrigin {
    Tm,
    ContextTm,
    Glossary,
    MachineTranslation,
    Human,
    Seeded,
    Migrated,
}

/// Industry-standard CAT / Trados / Okapi match percentage band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchBand {
    /// 101% In-Context Exact (ICE) match (exact source + matching surrounding/key context).
    Context101,
    /// 100% exact source match.
    Exact100,
    /// 95–99% fuzzy match.
    Fuzzy95_99,
    /// 85–94% fuzzy match.
    Fuzzy85_94,
    /// 75–84% fuzzy match.
    Fuzzy75_84,
    /// 50–74% fuzzy match.
    Fuzzy50_74,
    /// < 50% new/no match.
    NoMatch,
    /// Repeated segment within the same document/project.
    Repetition,
}

impl MatchBand {
    /// Map a numeric percentage score (0–101) and context-match flag to its canonical `MatchBand`.
    pub fn from_score(score: u8, context_matched: bool) -> Self {
        if score >= 101 || (score == 100 && context_matched) {
            Self::Context101
        } else if score == 100 {
            Self::Exact100
        } else if score >= 95 {
            Self::Fuzzy95_99
        } else if score >= 85 {
            Self::Fuzzy85_94
        } else if score >= 75 {
            Self::Fuzzy75_84
        } else if score >= 50 {
            Self::Fuzzy50_74
        } else {
            Self::NoMatch
        }
    }

    /// Standard CAT weighted-word factor for cost/effort estimation.
    pub fn default_weight(&self) -> f64 {
        match self {
            Self::Context101 => 0.0,
            Self::Exact100 => 0.20,
            Self::Repetition => 0.25,
            Self::Fuzzy95_99 => 0.30,
            Self::Fuzzy85_94 => 0.60,
            Self::Fuzzy75_84 => 0.80,
            Self::Fuzzy50_74 => 1.00,
            Self::NoMatch => 1.00,
        }
    }
}

/// Stored Translation Memory unit (corresponds to TMX `<tu>` pair for a source/target locale).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TmUnit {
    /// Stable TM unit identifier.
    pub id: String,
    /// Source locale.
    pub source_locale: LocaleId,
    /// Target locale.
    pub target_locale: LocaleId,
    /// Source segment text with inline tags.
    pub source: RichText,
    /// Target segment text with inline tags.
    pub target: RichText,
    /// Preceding segment plain text for 101% ICE context matching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_context: Option<String>,
    /// Following segment plain text for 101% ICE context matching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_context: Option<String>,
    /// Optional resource key context (e.g. `settings.title`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_context: Option<String>,
    /// Provenance of this TM unit.
    pub origin: MatchOrigin,
    /// Optional subject/domain tag (e.g. `legal`, `ui`, `docs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Optional originating project identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Optional creation author.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<String>,
    /// Optional RFC 3339 creation timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    /// Optional last modifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<String>,
    /// Optional RFC 3339 last modification timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// Number of times this unit has been confirmed/reused.
    #[serde(default)]
    pub usage_count: u64,
    /// Custom TMX `<prop>` properties.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

/// Explanation of a single penalty deducted from a raw similarity score (e.g. tag mismatch,
/// casing difference, punctuation mismatch, multiple-translation penalty).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchPenalty {
    pub reason: String,
    pub points: u8,
}

/// Query parameters for Translation Memory fuzzy lookup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TmQuery {
    pub source: RichText,
    pub source_locale: LocaleId,
    pub target_locale: LocaleId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_context: Option<String>,
    /// Minimum match percentage to return (typically 50–75).
    pub min_score: u8,
    /// Maximum number of ranked matches to return.
    pub max_results: usize,
    /// Optional domain filter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
}

/// Ranked candidate returned by a Translation Memory fuzzy query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TmMatch {
    /// Matched `TmUnit::id`.
    pub unit_id: String,
    /// Matched TM source text.
    pub source: RichText,
    /// Matched TM target translation.
    pub target: RichText,
    /// Final percentage score (`0..=101`, where `101` denotes ICE context match).
    pub score: u8,
    /// Canonical CAT match band.
    pub band: MatchBand,
    /// Provenance of the matched unit.
    pub origin: MatchOrigin,
    /// Penalties deducted during scoring.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub penalties: Vec<MatchPenalty>,
    /// True if surrounding or key context matched for ICE eligibility.
    #[serde(default)]
    pub context_matched: bool,
    /// Optional word-level diff hints for CAT editor highlighting.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diff_hints: Vec<String>,
}

/// Aggregate segment, word, and character counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WordCountStats {
    pub segments: usize,
    pub source_words: usize,
    pub source_chars: usize,
    pub target_words: usize,
    pub target_chars: usize,
}

/// Per-band breakdown row within a `LeverageReport`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeverageBucket {
    pub band: MatchBand,
    pub segments: usize,
    pub words: usize,
    pub chars: usize,
    pub weighted_words: f64,
}

/// Project or document Translation Memory leverage & word-count analysis matrix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeverageReport {
    pub source_locale: LocaleId,
    pub target_locale: LocaleId,
    pub total: WordCountStats,
    pub buckets: Vec<LeverageBucket>,
    pub repetitions: WordCountStats,
    pub weighted_word_count: f64,
    pub estimated_savings_pct: f64,
}

/// Single language-specific term inside a TBX v3 terminology entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryTerm {
    pub locale: LocaleId,
    pub term: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_of_speech: Option<String>,
    #[serde(default)]
    pub case_sensitive: bool,
    /// True for Do-Not-Use / forbidden target terms (triggers LQA terminology error).
    #[serde(default)]
    pub forbidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Concept-level multilingual terminology entry (corresponds to TBX `<conceptEntry>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryEntry {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    pub terms: Vec<GlossaryTerm>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

/// Multilingual glossary / termbase (TBX v3 compatible).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Glossary {
    pub id: String,
    pub name: String,
    pub source_locale: LocaleId,
    pub entries: Vec<GlossaryEntry>,
}
