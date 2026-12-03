//! Production LISA SRX 2.0 segmentation and segment merge/split engine for Bifolio.
//!
//! Provides:
//! - Full LISA SRX 2.0 XML parsing and `srx20.xsd`-compliant serialization (`xml`)
//! - ICU / Java regex compatibility with linear-time `regex` + `fancy-regex` fallback (`regex_compat`)
//! - Unicode UAX #29 sentence boundary baseline (`uax29`)
//! - Priority-ordered SRX rule execution with lazy per-locale caching (`engine`)
//! - Inline-tag-aware `RichText` segmentation, `merge_segments`, and `split_segment` (`rich_text`)

pub mod engine;
pub mod regex_compat;
pub mod rich_text;
pub mod uax29;
pub mod xml;

use std::sync::OnceLock;

use bifolio_core::{LocaleId, Result, RichText, Segment, SegmentationResult, Segmenter};

pub use crate::engine::SrxEngine;
pub use crate::rich_text::{
    merge_segments, segment_rich_text, split_segment, split_segment_with_handles,
};
pub use crate::xml::{SrxOptions, parse_srx, parse_srx_with_options, serialize_srx};

/// Built-in default LISA SRX 2.0 ruleset (`srx20.xsd`-valid) covering EN, DE, FR, ES, IT, PT,
/// NL, PL, RU, JA, ZH, AR, and Default fallback rules.
pub const DEFAULT_SRX_XML: &str = include_str!("default_rules.srx");

static DEFAULT_ENGINE: OnceLock<SrxEngine> = OnceLock::new();

/// Default LISA SRX 2.0 segmenter implementing `bifolio_core::Segmenter`.
///
/// Backed by a lazily compiled, thread-safe `SrxEngine` loaded from `DEFAULT_SRX_XML` with
/// Unicode UAX #29 baseline sentence boundaries enabled.
#[derive(Debug, Default, Clone, Copy)]
pub struct SrxSegmenter;

impl SrxSegmenter {
    /// Emit the built-in `srx20.xsd`-valid LISA SRX 2.0 XML ruleset.
    pub fn export_default_srx() -> &'static str {
        DEFAULT_SRX_XML
    }

    /// Return a shared reference to the lazily compiled default `SrxEngine`.
    pub fn default_engine() -> &'static SrxEngine {
        DEFAULT_ENGINE.get_or_init(|| {
            let doc =
                parse_srx(DEFAULT_SRX_XML).expect("built-in default_rules.srx must parse cleanly");
            let opts = SrxOptions {
                use_uax29_baseline: true,
                trim_leading_ws: true,
                trim_trailing_ws: true,
            };
            SrxEngine::from_document_with_options(doc, opts)
                .expect("built-in default_rules.srx must compile cleanly")
        })
    }

    /// Parse and compile a custom LISA SRX 2.0 XML ruleset into an `SrxEngine`.
    pub fn from_srx_xml(xml: &str) -> Result<SrxEngine> {
        SrxEngine::from_srx_xml(xml)
    }

    /// Segment inline-tagged `RichText` according to the default SRX ruleset and `<formathandle>`.
    pub fn segment_rich_text(&self, rich: &RichText, locale: &LocaleId) -> Result<Vec<RichText>> {
        segment_rich_text(Self::default_engine(), rich, locale)
    }
}

impl Segmenter for SrxSegmenter {
    fn segment(&self, text: &str, locale: &LocaleId) -> Result<SegmentationResult> {
        Self::default_engine().segment(text, locale)
    }

    fn merge(&self, segments: &[Segment]) -> Result<Segment> {
        merge_segments(segments)
    }

    fn split(&self, segment: &Segment, byte_offset: usize) -> Result<(Segment, Segment)> {
        Self::default_engine().split(segment, byte_offset)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use bifolio_core::{
        InlineTag, LocaleId, Note, RichText, Segment, SegmentState, Segmenter, TagKind, TextPart,
    };

    use super::*;

    fn loc(s: &str) -> LocaleId {
        LocaleId::parse(s).expect("valid locale")
    }

    fn seg_texts(text: &str, locale: &str) -> Vec<String> {
        let res = SrxSegmenter
            .segment(text, &loc(locale))
            .expect("segmentation succeeds");
        res.segments.into_iter().map(|s| s.text).collect()
    }

    #[test]
    fn default_srx_parses_and_roundtrips() {
        let doc = parse_srx(SrxSegmenter::export_default_srx()).expect("parse default SRX");
        assert_eq!(doc.version, "2.0");
        assert!(doc.cascade);
        assert!(doc.segment_subflows);
        assert!(!doc.include_start_formatting);
        assert!(doc.include_end_formatting);
        assert!(!doc.include_isolated_formatting);
        assert!(doc.language_rules.len() >= 12);
        assert!(doc.language_maps.len() >= 12);

        let serialized = serialize_srx(&doc);
        let reparsed = parse_srx(&serialized).expect("reparse serialized SRX");
        assert_eq!(doc, reparsed);
    }

    #[test]
    fn custom_srx_cascade_yes_vs_no() {
        let xml_no_cascade = r#"<?xml version="1.0" encoding="UTF-8"?>
<srx version="2.0" xmlns="http://www.lisa.org/srx20">
  <header segmentsubflows="yes" cascade="no">
    <formathandle type="start" include="no"/>
    <formathandle type="end" include="yes"/>
    <formathandle type="isolated" include="no"/>
  </header>
  <body>
    <languagerules>
      <languagerule languagerulename="English">
        <rule break="no">
          <beforebreak>\bDr\.</beforebreak>
          <afterbreak>\s</afterbreak>
        </rule>
      </languagerule>
      <languagerule languagerulename="Default">
        <rule break="yes">
          <beforebreak>\.</beforebreak>
          <afterbreak>\s+</afterbreak>
        </rule>
      </languagerule>
    </languagerules>
    <maprules>
      <languagemap languagepattern="[Ee][Nn].*" languagerulename="English"/>
      <languagemap languagepattern=".*" languagerulename="Default"/>
    </maprules>
  </body>
</srx>"#;

        let engine_no = SrxEngine::from_srx_xml(xml_no_cascade).unwrap();
        assert_eq!(engine_no.matched_rule_names(&loc("en-US")), vec!["English"]);
        // With cascade="no", Default break rule is NOT applied to English.
        let r_no = engine_no
            .segment("Dr. Smith left. He returned.", &loc("en-US"))
            .unwrap();
        assert_eq!(r_no.segments.len(), 1);

        let xml_yes_cascade = xml_no_cascade.replace("cascade=\"no\"", "cascade=\"yes\"");
        let engine_yes = SrxEngine::from_srx_xml(&xml_yes_cascade).unwrap();
        assert_eq!(
            engine_yes.matched_rule_names(&loc("en-US")),
            vec!["English", "Default"]
        );
        let r_yes = engine_yes
            .segment("Dr. Smith left. He returned.", &loc("en-US"))
            .unwrap();
        let texts: Vec<_> = r_yes.segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["Dr. Smith left.", "He returned."]);
    }

    #[test]
    fn custom_srx_fancy_regex_lookbehind_fallback() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<srx version="2.0" xmlns="http://www.lisa.org/srx20">
  <header segmentsubflows="yes" cascade="yes"/>
  <body>
    <languagerules>
      <languagerule languagerulename="Default">
        <rule break="no">
          <beforebreak>(?&lt;=foo)\.</beforebreak>
          <afterbreak>\s</afterbreak>
        </rule>
        <rule break="yes">
          <beforebreak>\.</beforebreak>
          <afterbreak>\s+</afterbreak>
        </rule>
      </languagerule>
    </languagerules>
    <maprules>
      <languagemap languagepattern=".*" languagerulename="Default"/>
    </maprules>
  </body>
</srx>"#;

        let engine = SrxEngine::from_srx_xml(xml).unwrap();
        let res = engine
            .segment("Check foo. Bar ends. Next.", &loc("en"))
            .unwrap();
        let texts: Vec<_> = res.segments.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, vec!["Check foo. Bar ends.", "Next."]);
    }

    #[test]
    fn english_abbreviations_decimals_colons_lists() {
        assert_eq!(
            seg_texts(
                "Dr. Smith went to Washington, D.C. yesterday. He met Prof. Jones at 3.5 miles away! Did they talk?",
                "en"
            ),
            vec![
                "Dr. Smith went to Washington, D.C. yesterday.",
                "He met Prof. Jones at 3.5 miles away!",
                "Did they talk?",
            ]
        );
        assert_eq!(
            seg_texts(
                "The U.S. government issued a statement. No. 42 was approved immediately! Are you ready?",
                "en"
            ),
            vec![
                "The U.S. government issued a statement.",
                "No. 42 was approved immediately!",
                "Are you ready?",
            ]
        );
        assert_eq!(
            seg_texts("1. What is Accerciser? Next question.", "en"),
            vec!["1. What is Accerciser?", "Next question."]
        );
        assert_eq!(
            seg_texts("Example: Placing a card here. Done.", "en"),
            vec!["Example:", "Placing a card here.", "Done."]
        );
    }

    #[test]
    fn german_dates_and_abbreviations() {
        assert_eq!(
            seg_texts(
                "Am 12. Mai traf Dr. Müller z. B. Frau Schmidt. Das war sehr wichtig!",
                "de"
            ),
            vec![
                "Am 12. Mai traf Dr. Müller z. B. Frau Schmidt.",
                "Das war sehr wichtig!",
            ]
        );
        assert_eq!(
            seg_texts(
                "Hr. Weber kam um 14.30 Uhr an. Er sagte ca. 50 Wörter! War das genug?",
                "de"
            ),
            vec![
                "Hr. Weber kam um 14.30 Uhr an.",
                "Er sagte ca. 50 Wörter!",
                "War das genug?",
            ]
        );
        assert_eq!(
            seg_texts(
                "Vgl. Abs. 2 bzw. S. 14 im Handbuch. Prof. Klein stimmte zu.",
                "de"
            ),
            vec![
                "Vgl. Abs. 2 bzw. S. 14 im Handbuch.",
                "Prof. Klein stimmte zu.",
            ]
        );
    }

    #[test]
    fn french_spanish_japanese_arabic_segmentation() {
        assert_eq!(
            seg_texts(
                "M. Dupont est arrivé à Paris. Il a parlé avec Mme. Martin! Est-ce vrai?",
                "fr"
            ),
            vec![
                "M. Dupont est arrivé à Paris.",
                "Il a parlé avec Mme. Martin!",
                "Est-ce vrai?",
            ]
        );
        assert_eq!(
            seg_texts(
                "La Dra. López vive en el núm. 8. Ella trabaja allí. ¿Cuándo vuelve?",
                "es"
            ),
            vec![
                "La Dra. López vive en el núm. 8.",
                "Ella trabaja allí.",
                "¿Cuándo vuelve?",
            ]
        );
        assert_eq!(
            seg_texts(
                "今日は良い天気です。明日も晴れるでしょう！本当ですか？",
                "ja"
            ),
            vec![
                "今日は良い天気です。",
                "明日も晴れるでしょう！",
                "本当ですか？",
            ]
        );
        assert_eq!(
            seg_texts("分かったんだ。「転がる石は苔をも」と彼は言った。", "ja"),
            vec!["分かったんだ。「", "転がる石は苔をも」と彼は言った。"]
        );
        assert_eq!(
            seg_texts(
                "ذهب أحمد إلى السوق. اشترى تفاحاً طازجاً! هل تحب الفاكهة؟",
                "ar"
            ),
            vec![
                "ذهب أحمد إلى السوق.",
                "اشترى تفاحاً طازجاً!",
                "هل تحب الفاكهة؟",
            ]
        );
    }

    #[test]
    fn lossless_byte_offsets_and_whitespace_reconstruction() {
        let samples = [
            "  First sentence.   Second sentence!\nThird line.  ",
            "Hello.\n\nWorld.",
            "Dr. Smith went home.\tHe rested.",
        ];
        for text in samples {
            let res = SrxSegmenter.segment(text, &loc("en")).unwrap();
            let mut reconstructed = String::new();
            for span in &res.segments {
                assert_eq!(&text[span.start_byte..span.end_byte], span.text);
                reconstructed.push_str(&span.leading_ws);
                reconstructed.push_str(&span.text);
                reconstructed.push_str(&span.trailing_ws);
            }
            assert_eq!(reconstructed, text);
        }
    }

    #[test]
    fn rich_text_inline_tag_segmentation_merge_and_split() {
        let open_b = InlineTag {
            id: "1".into(),
            kind: TagKind::Open,
            name: Some("b".into()),
            original_data: Some("<b>".into()),
            equiv_text: None,
            disp: None,
            can_copy: true,
            can_delete: true,
            can_reorder: true,
            paired_id: Some("2".into()),
            position: Some(0),
        };
        let close_b = InlineTag {
            id: "2".into(),
            kind: TagKind::Close,
            name: Some("b".into()),
            original_data: Some("</b>".into()),
            equiv_text: None,
            disp: None,
            can_copy: true,
            can_delete: true,
            can_reorder: true,
            paired_id: Some("1".into()),
            position: Some(1),
        };

        let rt = RichText {
            parts: vec![
                TextPart::Tag(open_b.clone()),
                TextPart::Text("Hello world.".into()),
                TextPart::Tag(close_b.clone()),
                TextPart::Text(" Second sentence.".into()),
            ],
        };

        let segs = SrxSegmenter.segment_rich_text(&rt, &loc("en")).unwrap();
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].plain_text(), "Hello world.");
        // End tag belongs to left segment (include_end_formatting = true).
        assert_eq!(segs[0].tags().len(), 2);
        assert_eq!(segs[1].plain_text(), "Second sentence.");
        assert!(segs[1].tags().is_empty());

        let s1 = Segment {
            id: "s1".into(),
            unit_id: Some("u1".into()),
            source: segs[0].clone(),
            target: Some(RichText::plain("Hallo Welt.")),
            state: SegmentState::Translated,
            sub_state: None,
            locked: false,
            approved: true,
            match_origin: None,
            match_score: None,
            notes: vec![Note {
                id: Some("n1".into()),
                applies_to: None,
                category: None,
                priority: None,
                author: None,
                text: "First note".into(),
            }],
            metadata: BTreeMap::from([("k1".into(), "v1".into())]),
        };
        let s2 = Segment {
            id: "s2".into(),
            unit_id: Some("u1".into()),
            source: segs[1].clone(),
            target: Some(RichText::plain("Zweiter Satz.")),
            state: SegmentState::Translated,
            sub_state: None,
            locked: false,
            approved: true,
            match_origin: None,
            match_score: None,
            notes: vec![Note {
                id: Some("n2".into()),
                applies_to: None,
                category: None,
                priority: None,
                author: None,
                text: "Second note".into(),
            }],
            metadata: BTreeMap::from([("k2".into(), "v2".into())]),
        };

        let merged = merge_segments(&[s1, s2]).unwrap();
        assert_eq!(merged.source.plain_text(), "Hello world. Second sentence.");
        assert_eq!(merged.source.tags().len(), 2);
        assert_eq!(
            merged.target.as_ref().unwrap().plain_text(),
            "Hallo Welt. Zweiter Satz."
        );
        assert_eq!(merged.notes.len(), 2);
        assert_eq!(merged.metadata.len(), 2);

        let (left, right) = split_segment(&merged, 12).unwrap();
        assert_eq!(left.source.plain_text(), "Hello world.");
        assert_eq!(left.source.tags().len(), 2);
        assert_eq!(right.source.plain_text(), "Second sentence.");
        assert!(right.source.tags().is_empty());
    }

    #[test]
    fn additional_multilingual_locales_and_edge_cases() {
        // Empty and whitespace-only inputs
        assert!(
            SrxSegmenter
                .segment("", &loc("en"))
                .unwrap()
                .segments
                .is_empty()
        );
        assert!(
            SrxSegmenter
                .segment("   \t\n  ", &loc("en"))
                .unwrap()
                .segments
                .is_empty()
        );

        // Italian, Portuguese, Dutch, Polish, Russian, Chinese
        assert_eq!(
            seg_texts("Il Dott. Rossi è arrivato. Come sta?", "it"),
            vec!["Il Dott. Rossi è arrivato.", "Come sta?"]
        );
        assert_eq!(
            seg_texts("O Sr. Silva chegou ontem. Tudo bem?", "pt"),
            vec!["O Sr. Silva chegou ontem.", "Tudo bem?"]
        );
        assert_eq!(
            seg_texts("Dhr. Jansen kwam aan. Alles goed?", "nl"),
            vec!["Dhr. Jansen kwam aan.", "Alles goed?"]
        );
        assert_eq!(
            seg_texts("Prof. Kowalski wygłosił wykład. To było świetne!", "pl"),
            vec!["Prof. Kowalski wygłosił wykład.", "To było świetne!"]
        );
        assert_eq!(
            seg_texts(
                "Проф. Иванов пришёл в т. д. и начал лекцию. Всё готово!",
                "ru"
            ),
            vec!["Проф. Иванов пришёл в т. д. и начал лекцию.", "Всё готово!",]
        );
        assert_eq!(
            seg_texts("今天天气很好。明天也会放晴！你准备好了吗？", "zh-Hans"),
            vec!["今天天气很好。", "明天也会放晴！", "你准备好了吗？"]
        );
    }

    #[test]
    fn formathandle_and_cjk_merge_and_split_errors() {
        let open_tag = InlineTag {
            id: "1".into(),
            kind: TagKind::Open,
            name: Some("em".into()),
            original_data: Some("<em>".into()),
            equiv_text: None,
            disp: None,
            can_copy: true,
            can_delete: true,
            can_reorder: true,
            paired_id: Some("2".into()),
            position: None,
        };
        let ph_tag = InlineTag {
            id: "3".into(),
            kind: TagKind::Placeholder,
            name: Some("br".into()),
            original_data: Some("<br/>".into()),
            equiv_text: None,
            disp: None,
            can_copy: true,
            can_delete: true,
            can_reorder: true,
            paired_id: None,
            position: None,
        };
        let seg = Segment {
            id: "seg1".into(),
            unit_id: None,
            source: RichText {
                parts: vec![
                    TextPart::Text("Hello.".into()),
                    TextPart::Tag(open_tag),
                    TextPart::Tag(ph_tag),
                    TextPart::Text("World.".into()),
                ],
            },
            target: None,
            state: SegmentState::Initial,
            sub_state: None,
            locked: false,
            approved: false,
            match_origin: None,
            match_score: None,
            notes: Vec::new(),
            metadata: BTreeMap::new(),
        };

        // start=no, isolated=no -> both boundary tags move to right
        let (l1, r1) = split_segment_with_handles(&seg, 6, false, true, false).unwrap();
        assert!(l1.source.tags().is_empty());
        assert_eq!(r1.source.tags().len(), 2);

        // start=yes, isolated=yes -> both boundary tags stay on left
        let (l2, r2) = split_segment_with_handles(&seg, 6, true, true, true).unwrap();
        assert_eq!(l2.source.tags().len(), 2);
        assert!(r2.source.tags().is_empty());

        // CJK merge does not inject ASCII spaces between Japanese segments
        let jp1 = Segment {
            id: "j1".into(),
            source: RichText::plain("今日は晴れです。"),
            ..seg.clone()
        };
        let jp2 = Segment {
            id: "j2".into(),
            source: RichText::plain("明日も晴れです。"),
            ..seg.clone()
        };
        let jp_merged = merge_segments(&[jp1, jp2]).unwrap();
        assert_eq!(
            jp_merged.source.plain_text(),
            "今日は晴れです。明日も晴れです。"
        );

        // Invalid split offsets rejected (0, out-of-bounds, mid-UTF8-char)
        assert!(split_segment(&jp_merged, 0).is_err());
        assert!(split_segment(&jp_merged, 1).is_err());
        assert!(split_segment(&jp_merged, 9999).is_err());
    }

    #[test]
    fn okapi_options_header_parsing() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<srx version="2.0" xmlns="http://www.lisa.org/srx20" xmlns:okpsrx="http://okapi.sf.net/srx-extensions">
  <header segmentsubflows="yes" cascade="yes">
    <formathandle type="start" include="yes"/>
    <okpsrx:options useIcu4jBreakRules="yes" trimLeadingWhitespaces="no" trimTrailingWhitespaces="no"/>
  </header>
  <body>
    <languagerules>
      <languagerule languagerulename="Default">
        <rule break="no"><beforebreak>\bMr\.</beforebreak><afterbreak>\s</afterbreak></rule>
      </languagerule>
    </languagerules>
    <maprules>
      <languagemap languagepattern=".*" languagerulename="Default"/>
    </maprules>
  </body>
</srx>"#;
        let (doc, opts) = parse_srx_with_options(xml).unwrap();
        assert!(doc.include_start_formatting);
        assert!(opts.use_uax29_baseline);
        assert!(!opts.trim_leading_ws);
        assert!(!opts.trim_trailing_ws);

        let engine = SrxEngine::from_srx_xml(xml).unwrap();
        let res = engine
            .segment("Mr. Smith left. He returned.", &loc("en"))
            .unwrap();
        assert_eq!(res.segments.len(), 2);
        assert_eq!(res.segments[0].text, "Mr. Smith left. ");
        assert_eq!(res.segments[1].text, "He returned.");
    }

    #[test]
    fn invalid_srx_rejected() {
        assert!(parse_srx("<not_srx/>").is_err());
        assert!(parse_srx("<srx version=\"1.0\"><header/><body/></srx>").is_err());
        assert!(merge_segments(&[]).is_err());
    }
}
