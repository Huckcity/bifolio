//! Unified Localization Intermediate Representation (IR) for documents, segments, inline tags,
//! plural forms, notes, and lossless skeletons.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::icu::PluralCategory;
use crate::locale::LocaleId;
use crate::tm::MatchOrigin;

/// Supported localization, translation memory, and terminology file formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    Xliff21,
    Xliff20,
    Xliff12,
    SdlXliff,
    MqXliff,
    GettextPo,
    GettextPot,
    AndroidXml,
    AppleStrings,
    AppleXcstrings,
    FluentFtl,
    JsonFlat,
    JsonNested,
    I18nextJson,
    FlutterArb,
    Yaml,
    JavaProperties,
    Tmx14b,
    TbxV3,
}

impl SourceFormat {
    /// Default canonical file extension for this format.
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Xliff21 | Self::Xliff20 | Self::Xliff12 => "xlf",
            Self::SdlXliff => "sdlxliff",
            Self::MqXliff => "mqxliff",
            Self::GettextPo => "po",
            Self::GettextPot => "pot",
            Self::AndroidXml => "xml",
            Self::AppleStrings => "strings",
            Self::AppleXcstrings => "xcstrings",
            Self::FluentFtl => "ftl",
            Self::JsonFlat | Self::JsonNested | Self::I18nextJson => "json",
            Self::FlutterArb => "arb",
            Self::Yaml => "yaml",
            Self::JavaProperties => "properties",
            Self::Tmx14b => "tmx",
            Self::TbxV3 => "tbx",
        }
    }

    /// True if the format natively stores paired source and target text in one file.
    pub fn is_bilingual(&self) -> bool {
        matches!(
            self,
            Self::Xliff21
                | Self::Xliff20
                | Self::Xliff12
                | Self::SdlXliff
                | Self::MqXliff
                | Self::GettextPo
                | Self::AppleXcstrings
                | Self::Tmx14b
                | Self::TbxV3
        )
    }

    /// Infer the `SourceFormat` of a file from its name and, where the name is ambiguous,
    /// its content. XLIFF 1.2 and 2.x share the `.xlf` and `.xliff` extensions.
    pub fn detect(path: &str, content: &[u8]) -> Option<Self> {
        match Self::from_path_hint(path)? {
            Self::Xliff21 => Some(Self::xliff_version(content).unwrap_or(Self::Xliff21)),
            other => Some(other),
        }
    }

    /// Read the XLIFF version declared on the root element of `content`, if it has one.
    pub fn xliff_version(content: &[u8]) -> Option<Self> {
        let text = String::from_utf8_lossy(content);
        let root = xliff_root_tag(&text)?;
        let version = root.match_indices("version").find_map(|(at, name)| {
            // Skip prefixed attributes such as `sdl:version`.
            if !root[..at].ends_with(|c: char| c.is_ascii_whitespace()) {
                return None;
            }
            let value = root[at + name.len()..].trim_start().strip_prefix('=')?;
            let value = value.trim_start();
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            value[1..].split(quote).next()
        })?;
        match version.trim() {
            "2.0" => Some(Self::Xliff20),
            v if v.starts_with("1.") => Some(Self::Xliff12),
            v if v.starts_with("2.") => Some(Self::Xliff21),
            _ => None,
        }
    }

    /// Infer a likely `SourceFormat` from a filename or extension.
    ///
    /// Use [`SourceFormat::detect`] when the content is to hand: an `.xlf` file is reported
    /// here as XLIFF 2.1 whatever version it holds.
    pub fn from_path_hint(path: &str) -> Option<Self> {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".sdlxliff") {
            Some(Self::SdlXliff)
        } else if lower.ends_with(".mqxliff") {
            Some(Self::MqXliff)
        } else if lower.ends_with(".xlf") || lower.ends_with(".xliff") {
            Some(Self::Xliff21)
        } else if lower.ends_with(".po") {
            Some(Self::GettextPo)
        } else if lower.ends_with(".pot") {
            Some(Self::GettextPot)
        } else if lower.ends_with(".ftl") {
            Some(Self::FluentFtl)
        } else if lower.ends_with(".strings") {
            Some(Self::AppleStrings)
        } else if lower.ends_with(".xcstrings") {
            Some(Self::AppleXcstrings)
        } else if lower.ends_with(".arb") {
            Some(Self::FlutterArb)
        } else if lower.ends_with(".yaml") || lower.ends_with(".yml") {
            Some(Self::Yaml)
        } else if lower.ends_with(".properties") {
            Some(Self::JavaProperties)
        } else if lower.ends_with(".tmx") {
            Some(Self::Tmx14b)
        } else if lower.ends_with(".tbx") {
            Some(Self::TbxV3)
        } else if lower.ends_with(".xml") {
            Some(Self::AndroidXml)
        } else if lower.ends_with(".json") {
            Some(Self::JsonNested)
        } else {
            None
        }
    }
}

/// The attributes of the root `<xliff>` start tag, ignoring any prolog and comments.
fn xliff_root_tag(text: &str) -> Option<&str> {
    let mut rest = text;
    loop {
        rest = &rest[rest.find('<')? + 1..];
        let end = if rest.starts_with("!--") {
            "-->"
        } else if rest.starts_with(['?', '!']) {
            ">"
        } else {
            break;
        };
        rest = &rest[rest.find(end)? + end.len()..];
    }
    let (tag, _) = rest.split_once('>')?;
    let (name, attributes) = tag.split_at(tag.find(|c: char| c.is_ascii_whitespace())?);
    (name == "xliff" || name.ends_with(":xliff")).then_some(attributes)
}

/// Preserved line-ending convention for lossless skeleton reconstruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

/// Named placeholder slot inside a raw skeleton template pointing back to a unit or segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkeletonSlot {
    /// Unique slot marker embedded in `Skeleton::raw`.
    pub marker: String,
    /// Target `TranslationUnit::id` (or `Segment::id`) to splice into this slot on emit.
    pub unit_id: String,
    /// Optional plural category when a slot represents a single plural branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plural_category: Option<PluralCategory>,
}

/// Lossless original-file skeleton preserving comments, ordering, indentation, and directives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skeleton {
    /// Format of the raw skeleton payload.
    pub format: SourceFormat,
    /// Raw template text with slot markers where translated text is reconstructed.
    pub raw: String,
    /// Character encoding label (normally `"UTF-8"`).
    pub encoding: String,
    /// Original line-ending style.
    #[serde(default)]
    pub line_ending: LineEnding,
    /// Whether the original input started with a UTF-8 BOM.
    #[serde(default)]
    pub bom: bool,
    /// Ordered list of slot bindings within `raw`.
    #[serde(default)]
    pub slots: Vec<SkeletonSlot>,
}

/// Workflow state of a translation segment (aligned with XLIFF 2.1 `state` & CAT review lifecycle).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SegmentState {
    #[default]
    Initial,
    NeedsTranslation,
    Translated,
    NeedsReview,
    Reviewed,
    Final,
    SignedOff,
    Locked,
}

/// Inline tag structural role (aligned with XLIFF 2.1 `<sc>`, `<ec>`, `<ph>`, `<pc>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagKind {
    /// Opening half of a spanning tag (`<sc>` / `<bpt>`).
    Open,
    /// Closing half of a spanning tag (`<ec>` / `<ept>`).
    Close,
    /// Standalone self-closing inline placeholder (`<ph>` / `<x>`).
    Placeholder,
    /// Paired spanning container tag (`<pc>` / `<g>`).
    Paired,
}

/// Inline formatting or code tag inside a segment's `RichText`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineTag {
    /// Tag identifier unique within its containing unit.
    pub id: String,
    /// Structural tag kind (`Open`, `Close`, `Placeholder`, `Paired`).
    pub kind: TagKind,
    /// Optional human/markup tag name (e.g. `b`, `a`, `span`, `ph`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Original native code stored in XLIFF `<originalData>` or format skeleton.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_data: Option<String>,
    /// Plain-text equivalent used during TM fuzzy matching (`equiv` in XLIFF 2.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equiv_text: Option<String>,
    /// Display hint for CAT editors (`disp` in XLIFF 2.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disp: Option<String>,
    /// Whether translators are permitted to duplicate this tag.
    #[serde(default = "default_true")]
    pub can_copy: bool,
    /// Whether translators are permitted to omit this tag.
    #[serde(default = "default_true")]
    pub can_delete: bool,
    /// Whether translators are permitted to reorder this tag.
    #[serde(default = "default_true")]
    pub can_reorder: bool,
    /// Matching start/end tag ID for `Open`/`Close` pairs (`startRef`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired_id: Option<String>,
    /// Optional ordinal display index inside the segment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
}

fn default_true() -> bool {
    true
}

/// Atomic part of a `RichText` sequence: either literal text or an inline tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum TextPart {
    Text(String),
    Tag(InlineTag),
}

/// Structured bilingual text representation preserving exact inline tag positions.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RichText {
    /// Ordered sequence of text spans and inline tags.
    pub parts: Vec<TextPart>,
}

impl RichText {
    /// Create an empty `RichText`.
    pub fn empty() -> Self {
        Self { parts: Vec::new() }
    }

    /// Create a `RichText` containing a single plain text part.
    pub fn plain(text: impl Into<String>) -> Self {
        let s = text.into();
        if s.is_empty() {
            Self::empty()
        } else {
            Self {
                parts: vec![TextPart::Text(s)],
            }
        }
    }

    /// Concatenate all literal text spans (ignoring inline tags).
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for part in &self.parts {
            if let TextPart::Text(t) = part {
                out.push_str(t);
            }
        }
        out
    }

    /// Concatenate literal text spans plus each inline tag's `equiv_text` (for TM matching).
    pub fn text_with_equiv(&self) -> String {
        let mut out = String::new();
        for part in &self.parts {
            match part {
                TextPart::Text(t) => out.push_str(t),
                TextPart::Tag(tag) => {
                    if let Some(ref eq) = tag.equiv_text {
                        out.push_str(eq);
                    }
                }
            }
        }
        out
    }

    /// Iterate over all inline tags in document order.
    pub fn tags(&self) -> Vec<&InlineTag> {
        self.parts
            .iter()
            .filter_map(|p| match p {
                TextPart::Tag(tag) => Some(tag),
                TextPart::Text(_) => None,
            })
            .collect()
    }

    /// True if there are no text characters and no inline tags.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
            || self.parts.iter().all(|p| match p {
                TextPart::Text(t) => t.is_empty(),
                TextPart::Tag(_) => false,
            })
    }
}

/// Target scope of a translator/reviewer note (aligned with XLIFF 2.1 `appliesTo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteTarget {
    Source,
    Target,
    Unit,
}

/// Translator, developer, or reviewer comment attached to a file, unit, or segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applies_to: Option<NoteTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Priority 1 (highest) to 10 (lowest), per XLIFF 2.1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub text: String,
}

/// Pluralized source and target variants keyed by CLDR `PluralCategory`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PluralForms {
    /// Variable controlling plural selection (e.g. `count`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    /// Source-language plural forms (e.g. `One`, `Other`).
    #[serde(default)]
    pub source_forms: BTreeMap<PluralCategory, RichText>,
    /// Target-language plural forms (e.g. `One`, `Few`, `Many`, `Other` for Slavic/Arabic locales).
    #[serde(default)]
    pub target_forms: BTreeMap<PluralCategory, RichText>,
}

/// Bilingual translation segment (the atomic unit of TM lookup, CAT editing, and LQA checks).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    /// Segment identifier unique within its parent `TranslationUnit`.
    pub id: String,
    /// Optional back-reference to parent `TranslationUnit::id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_id: Option<String>,
    /// Source text with inline tags.
    pub source: RichText,
    /// Target translation (None if untranslated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<RichText>,
    /// Workflow state.
    #[serde(default)]
    pub state: SegmentState,
    /// Optional tool-specific sub-state (e.g. `sdl:Draft`, `mq:Confirmed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_state: Option<String>,
    /// Whether segment editing is locked.
    #[serde(default)]
    pub locked: bool,
    /// Whether the segment has been explicitly approved/confirmed.
    #[serde(default)]
    pub approved: bool,
    /// Provenance of the current target text, if populated from TM/MT/human.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_origin: Option<MatchOrigin>,
    /// Last applied TM match percentage (0–101).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_score: Option<u8>,
    /// Segment-level notes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// Format-specific extension attributes preserved across round-trips.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

/// Logical resource unit (e.g. XLIFF `<unit>`, PO `msgid`, Android `<string>`, Fluent message).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranslationUnit {
    /// Unit identifier unique within its parent `FileUnit`.
    pub id: String,
    /// Resource key / message identifier (e.g. `login.button.submit`, `app_name`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Disambiguation context (e.g. PO `msgctxt`, XLIFF `name`/group path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// Ordered segments belonging to this unit (1 segment if unsegmented, N after SRX).
    pub segments: Vec<Segment>,
    /// Developer/translator notes attached to the unit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// Optional structured plural variants (PO `msgid_plural`, Android `<plurals>`, xcstrings).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plurals: Option<PluralForms>,
    /// Optional maximum character length constraint for UI LQA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
    /// Optional maximum rendered pixel width constraint for UI LQA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width_px: Option<f32>,
    /// Whether this unit should be translated (`translate="yes"` default in XLIFF).
    #[serde(default = "default_true")]
    pub translate: bool,
    /// Format-specific metadata attributes preserved across round-trips.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

/// Single logical file container within a `Document` (corresponds to XLIFF `<file>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileUnit {
    /// File identifier unique within the document.
    pub id: String,
    /// Original source path (e.g. `res/values/strings.xml`, `locales/en/common.json`).
    pub original_path: String,
    /// Optional file-level source locale override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_locale: Option<LocaleId>,
    /// Optional file-level target locale override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_locale: Option<LocaleId>,
    /// Ordered translation units in this file.
    pub units: Vec<TranslationUnit>,
    /// Optional file-level lossless skeleton.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton: Option<Skeleton>,
    /// Format-specific file-level metadata.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

/// Top-level unified Bifolio localization document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    /// Document identifier.
    pub id: String,
    /// Original parsed source format.
    pub source_format: SourceFormat,
    /// Primary source language.
    pub source_locale: LocaleId,
    /// Optional target language (present for bilingual documents).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_locale: Option<LocaleId>,
    /// Ordered file containers.
    pub files: Vec<FileUnit>,
    /// Optional document-level lossless skeleton.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton: Option<Skeleton>,
    /// Document-level metadata (XLIFF version, PO headers, tool info, etc.).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

impl Document {
    /// Total number of segments across all files and units in this document.
    pub fn total_segments(&self) -> usize {
        self.files
            .iter()
            .flat_map(|f| f.units.iter())
            .map(|u| u.segments.len())
            .sum()
    }

    /// Iterate over every segment across all files and units in document order.
    pub fn all_segments(&self) -> impl Iterator<Item = (&FileUnit, &TranslationUnit, &Segment)> {
        self.files.iter().flat_map(|f| {
            f.units
                .iter()
                .flat_map(move |u| u.segments.iter().map(move |s| (f, u, s)))
        })
    }
}

#[cfg(test)]
mod format_detection_tests {
    use super::SourceFormat;

    #[test]
    fn xliff_version_comes_from_the_root_element() {
        let detect = |content: &str| SourceFormat::detect("de.xlf", content.as_bytes());
        for (content, expected) in [
            (r#"<xliff version="1.2" xmlns="x">"#, SourceFormat::Xliff12),
            (
                "<xliff xmlns='x'\n  version = '1.2'>",
                SourceFormat::Xliff12,
            ),
            (r#"<xliff version="1.1">"#, SourceFormat::Xliff12),
            (r#"<xliff version="2.0">"#, SourceFormat::Xliff20),
            (r#"<xliff version="2.1">"#, SourceFormat::Xliff21),
            (
                r#"<x:xliff xmlns:x="u" version="1.2">"#,
                SourceFormat::Xliff12,
            ),
            (
                "\u{feff}<?xml version=\"1.0\"?>\n<!-- <xliff version=\"2.0\"> -->\n<!DOCTYPE xliff>\n<xliff version=\"1.2\">",
                SourceFormat::Xliff12,
            ),
            // Only the root element counts, not text that mentions another version.
            (
                r#"<xliff sdl:version="1.0" version="2.1"><note>version="1.2"</note>"#,
                SourceFormat::Xliff21,
            ),
            // Nothing usable: fall back to the extension.
            ("", SourceFormat::Xliff21),
            ("<xliff", SourceFormat::Xliff21),
            ("<xliff version=\"", SourceFormat::Xliff21),
        ] {
            assert_eq!(detect(content), Some(expected), "{content}");
        }
    }

    #[test]
    fn unambiguous_extensions_ignore_the_content() {
        let xliff12 = br#"<xliff version="1.2">"#;
        assert_eq!(
            SourceFormat::detect("a.sdlxliff", xliff12),
            Some(SourceFormat::SdlXliff)
        );
        assert_eq!(
            SourceFormat::detect("a.po", xliff12),
            Some(SourceFormat::GettextPo)
        );
        assert_eq!(SourceFormat::detect("a.bin", xliff12), None);
    }
}
