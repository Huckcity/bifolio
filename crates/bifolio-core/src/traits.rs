//! Frozen public engine trait contracts implemented by downstream Bifolio crates.

use crate::document::{Document, Segment, SourceFormat};
use crate::error::Result;
use crate::icu::{IcuNode, Placeholder, PluralCategory, PseudoConfig, PseudoResult};
use crate::locale::LocaleId;
use crate::lqa::{LqaConfig, LqaIssue, LqaReport, SarifReport};
use crate::srx::SegmentationResult;
use crate::sync::{BilingualDiff, LicenceStatus, LicenceTier};
use crate::tm::{Glossary, LeverageReport, TmMatch, TmQuery, TmUnit};

/// Multi-format lossless skeleton-preserving localization codec (`crates/bifolio-format`).
pub trait FormatCodec {
    /// Formats handled by this codec instance.
    fn supported_formats(&self) -> &[SourceFormat];

    /// Parse raw file bytes into the unified Bifolio `Document` IR, preserving a lossless skeleton.
    fn parse(&self, input: &[u8], format: SourceFormat) -> Result<Document>;

    /// Emit a `Document` into the requested `SourceFormat` (using its skeleton when matching the
    /// original format, or generating clean spec-conformant output when converting).
    fn emit(&self, doc: &Document, format: SourceFormat) -> Result<Vec<u8>>;

    /// Perform format-specific structural validation without requiring full LQA rules.
    fn validate(&self, input: &[u8], format: SourceFormat) -> Result<Vec<LqaIssue>>;
}

/// LISA SRX 2.0 sentence/paragraph segmenter and segment split/merge engine (`crates/bifolio-srx`).
pub trait Segmenter {
    /// Segment a block of text according to the loaded SRX 2.0 rules for `locale`.
    fn segment(&self, text: &str, locale: &LocaleId) -> Result<SegmentationResult>;

    /// Merge adjacent segments into a single segment, preserving inline tags and notes.
    fn merge(&self, segments: &[Segment]) -> Result<Segment>;

    /// Split a segment at a UTF-8 character/byte boundary inside its source text.
    fn split(&self, segment: &Segment, byte_offset: usize) -> Result<(Segment, Segment)>;
}

/// ICU MessageFormat 1 & 2, CLDR 49 plural/ordinal evaluator, placeholder extractor, and
/// pseudo-localization engine (`crates/bifolio-icu`).
pub trait IcuEngine {
    /// Parse an ICU MessageFormat 1 or 2 string into a typed `IcuNode` AST.
    fn parse_icu(&self, input: &str) -> Result<Vec<IcuNode>>;

    /// Validate ICU MessageFormat syntax without returning the full AST.
    fn validate_icu(&self, input: &str) -> Result<()>;

    /// Evaluate the CLDR 49 cardinal (`ordinal == false`) or ordinal (`ordinal == true`) plural
    /// category for a numeric operand in `locale`.
    fn plural_category(
        &self,
        locale: &LocaleId,
        value: f64,
        ordinal: bool,
    ) -> Result<PluralCategory>;

    /// Extract all printf, ICU, Fluent, Android, Apple, mustache, and inline markup placeholders.
    fn extract_placeholders(&self, input: &str) -> Vec<Placeholder>;

    /// Deterministically pseudo-localize a string while preserving placeholders and inline tags.
    fn pseudo_localize(&self, input: &str, config: &PseudoConfig) -> Result<PseudoResult>;
}

/// High-speed Translation Memory & leverage engine (`crates/bifolio-tm`).
pub trait TmStore {
    /// Insert or update a `TmUnit`, returning its stored unit ID.
    fn upsert(&mut self, unit: TmUnit) -> Result<String>;

    /// Query ranked exact (101%/100%) and fuzzy matches above `query.min_score`.
    fn query(&self, query: &TmQuery) -> Result<Vec<TmMatch>>;

    /// Substring / token concordance search across stored source or target text for `locale`.
    fn concordance(&self, term: &str, locale: &LocaleId, limit: usize) -> Result<Vec<TmUnit>>;

    /// Compute full CAT word-count, repetition, and match-band leverage analysis for a `Document`.
    fn leverage(&self, doc: &Document, min_score: u8) -> Result<LeverageReport>;

    /// Total number of translation units stored in this TM.
    fn count(&self) -> Result<usize>;
}

/// Automated Localization QA engine emitting MQM scores and SARIF 2.1.0 (`crates/bifolio-lqa`).
pub trait LqaChecker {
    /// Run all enabled LQA checks against `doc` using `config` and an optional TBX `glossary`.
    fn check(
        &self,
        doc: &Document,
        config: &LqaConfig,
        glossary: Option<&Glossary>,
    ) -> Result<LqaReport>;

    /// Convert an `LqaReport` into a schema-valid SARIF 2.1.0 report for CI/editor ingestion.
    fn to_sarif(&self, report: &LqaReport, artifact_uri: &str) -> SarifReport;
}

/// Git/PR bilingual diff engine (`crates/bifolio-sync`).
pub trait SyncDiffer {
    /// Compute segment-level bilingual differences between `base` and `head` revisions.
    fn diff(
        &self,
        base: &Document,
        head: &Document,
        base_ref: &str,
        head_ref: &str,
    ) -> Result<BilingualDiff>;
}

/// Offline Ed25519 licence key verifier and tier gate (`crates/bifolio-licence`).
pub trait LicenceVerifier {
    /// Verify an encoded Bifolio licence token against the embedded Ed25519 public key(s) at
    /// timestamp `now_rfc3339`.
    fn verify(&self, token: &str, now_rfc3339: &str) -> LicenceStatus;

    /// Enforce that `status` grants at least `required` tier, returning `BifolioError::TierRequired`
    /// otherwise.
    fn enforce_tier(&self, status: &LicenceStatus, required: LicenceTier) -> Result<()>;
}
