//! # bifolio-core
//!
//! Frozen contract crate for the Bifolio Localization, Translation Memory (CAT),
//! ICU/Fluent & Automated LQA Engineering Platform.
//!
//! All downstream engine crates (`bifolio-format`, `bifolio-srx`, `bifolio-icu`,
//! `bifolio-tm`, `bifolio-lqa`, `bifolio-sync`, `bifolio-licence`, `bifolio-cli`,
//! `bifolio-wasm`, `bifolio-server`) build exclusively against the IR types,
//! BCP-47 locale normalizer, error taxonomy, and engine traits defined here.

pub mod document;
pub mod error;
pub mod icu;
pub mod locale;
pub mod lqa;
pub mod srx;
pub mod sync;
pub mod tm;
pub mod traits;

pub use document::{
    Document, FileUnit, InlineTag, LineEnding, Note, NoteTarget, PluralForms, RichText, Segment,
    SegmentState, Skeleton, SkeletonSlot, SourceFormat, TagKind, TextPart, TranslationUnit,
};
pub use error::{BifolioError, Result};
pub use icu::{
    IcuNode, Mf2Declaration, Placeholder, PlaceholderKind, PluralCategory, PseudoConfig,
    PseudoResult,
};
pub use locale::LocaleId;
pub use lqa::{
    LqaCategory, LqaConfig, LqaIssue, LqaReport, LqaRuleId, LqaSeverity, MqmDimension,
    SarifArtifactLocation, SarifDriver, SarifLocation, SarifMessage, SarifPhysicalLocation,
    SarifRegion, SarifReport, SarifResult, SarifRule, SarifRun, SarifTool,
};
pub use srx::{LanguageMap, LanguageRule, SegmentationResult, SegmentedSpan, SrxDocument, SrxRule};
pub use sync::{
    BilingualDiff, DiffChangeKind, DiffEntry, LicenceClaims, LicenceStatus, LicenceTier,
};
pub use tm::{
    Glossary, GlossaryEntry, GlossaryTerm, LeverageBucket, LeverageReport, MatchBand, MatchOrigin,
    MatchPenalty, TmMatch, TmQuery, TmUnit, WordCountStats,
};
pub use traits::{
    FormatCodec, IcuEngine, LicenceVerifier, LqaChecker, Segmenter, SyncDiffer, TmStore,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_parse_and_normalize() {
        let zh = LocaleId::parse("zh_hans_cn").expect("valid zh-Hans-CN");
        assert_eq!(zh.canonical(), "zh-Hans-CN");
        assert_eq!(zh.language, "zh");
        assert_eq!(zh.script.as_deref(), Some("Hans"));
        assert_eq!(zh.region.as_deref(), Some("CN"));
        assert!(!zh.is_rtl());

        let ar = LocaleId::parse("ar_EG.UTF-8").expect("valid ar-EG");
        assert_eq!(ar.canonical(), "ar-EG");
        assert!(ar.is_rtl());

        let he = LocaleId::parse("iw-IL").expect("legacy iw maps to he");
        assert_eq!(he.canonical(), "he-IL");
        assert!(he.is_rtl());

        assert!(LocaleId::parse("").is_err());
        assert!(LocaleId::parse("1234").is_err());
    }

    #[test]
    fn core_ir_serde_roundtrip() {
        let doc = Document {
            id: "doc-1".to_string(),
            source_format: SourceFormat::Xliff21,
            source_locale: LocaleId::parse("en-US").unwrap(),
            target_locale: Some(LocaleId::parse("de-DE").unwrap()),
            files: vec![FileUnit {
                id: "f1".to_string(),
                original_path: "messages.ftl".to_string(),
                source_locale: None,
                target_locale: None,
                units: vec![TranslationUnit {
                    id: "u1".to_string(),
                    key: Some("welcome".to_string()),
                    context: None,
                    segments: vec![Segment {
                        id: "s1".to_string(),
                        unit_id: Some("u1".to_string()),
                        source: RichText::plain("Hello {name}!"),
                        target: Some(RichText::plain("Hallo {name}!")),
                        state: SegmentState::Translated,
                        sub_state: None,
                        locked: false,
                        approved: true,
                        match_origin: Some(MatchOrigin::Human),
                        match_score: Some(100),
                        notes: Vec::new(),
                        metadata: Default::default(),
                    }],
                    notes: Vec::new(),
                    plurals: None,
                    max_length: Some(80),
                    max_width_px: None,
                    translate: true,
                    metadata: Default::default(),
                }],
                skeleton: None,
                metadata: Default::default(),
            }],
            skeleton: None,
            metadata: Default::default(),
        };

        let json = serde_json::to_string(&doc).expect("serialize");
        let back: Document = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(doc, back);
        assert_eq!(back.total_segments(), 1);
    }

    #[test]
    fn match_band_mapping() {
        assert_eq!(MatchBand::from_score(101, false), MatchBand::Context101);
        assert_eq!(MatchBand::from_score(100, true), MatchBand::Context101);
        assert_eq!(MatchBand::from_score(100, false), MatchBand::Exact100);
        assert_eq!(MatchBand::from_score(97, false), MatchBand::Fuzzy95_99);
        assert_eq!(MatchBand::from_score(85, false), MatchBand::Fuzzy85_94);
        assert_eq!(MatchBand::from_score(76, false), MatchBand::Fuzzy75_84);
        assert_eq!(MatchBand::from_score(50, false), MatchBand::Fuzzy50_74);
        assert_eq!(MatchBand::from_score(49, false), MatchBand::NoMatch);
    }
}
