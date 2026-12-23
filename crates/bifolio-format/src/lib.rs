//! Multi-format lossless skeleton-preserving localization codec (`bifolio-format`).
//!
//! Supports:
//! - OASIS XLIFF 2.1 / 2.0 (strict Core & Module conformance validation + XSD-valid emission)
//! - OASIS XLIFF 1.2, SDLXLIFF (Trados), and MQXLIFF (memoQ)
//! - GNU Gettext `.po` / `.pot` (lossless skeleton, plurals, context, flags, obsolete entries)
//! - Mozilla Fluent `.ftl` (lossless skeleton + AST summary)
//! - Android `strings.xml` (lossless skeleton, `<string>`, `<plurals>`, `<string-array>`, inline tags)
//! - Apple `.strings` and Xcode String Catalog `.xcstrings`
//! - JSON (Flat, Nested, i18next), Flutter `.arb`, YAML, and Java `.properties`
//! - TMX 1.4b (DTD-valid translation memory exchange) and TBX v3 (ISO 30042 terminology)

mod android;
mod apple;
mod ftl;
mod po;
mod structured;
mod tbx;
mod tmx;
mod util;
mod xliff12;
mod xliff2;

use bifolio_core::{BifolioError, Document, FormatCodec, LqaIssue, Result, SourceFormat};

pub use ftl::{
    FtlDiagnostic, FtlMessageSummary, FtlParseSummary, FtlTermSummary, parse_ftl_summary,
};
pub use tbx::{emit_tbx_glossary, parse_tbx_glossary};
pub use tmx::{emit_tmx_units, parse_tmx_units};

const SUPPORTED_FORMATS: &[SourceFormat] = &[
    SourceFormat::Xliff21,
    SourceFormat::Xliff20,
    SourceFormat::Xliff12,
    SourceFormat::SdlXliff,
    SourceFormat::MqXliff,
    SourceFormat::GettextPo,
    SourceFormat::GettextPot,
    SourceFormat::AndroidXml,
    SourceFormat::AppleStrings,
    SourceFormat::AppleXcstrings,
    SourceFormat::FluentFtl,
    SourceFormat::JsonFlat,
    SourceFormat::JsonNested,
    SourceFormat::I18nextJson,
    SourceFormat::FlutterArb,
    SourceFormat::Yaml,
    SourceFormat::JavaProperties,
    SourceFormat::Tmx14b,
    SourceFormat::TbxV3,
];

/// Multi-format lossless skeleton-preserving codec implementing `bifolio_core::FormatCodec`.
#[derive(Debug, Default, Clone)]
pub struct MultiFormatCodec;

impl FormatCodec for MultiFormatCodec {
    fn supported_formats(&self) -> &[SourceFormat] {
        SUPPORTED_FORMATS
    }

    fn parse(&self, input: &[u8], format: SourceFormat) -> Result<Document> {
        let text = std::str::from_utf8(input).map_err(|e| BifolioError::FormatParse {
            format: format!("{format:?}"),
            message: format!("invalid UTF-8: {e}"),
            line: None,
            column: None,
        })?;

        match format {
            SourceFormat::Xliff21 | SourceFormat::Xliff20 => xliff2::parse_xliff2(text, format),
            SourceFormat::Xliff12 => xliff12::parse_xliff12(text, format),
            SourceFormat::SdlXliff => bifolio_sync::parse_sdlxliff(input),
            SourceFormat::MqXliff => bifolio_sync::parse_mqxliff(input),
            SourceFormat::GettextPo | SourceFormat::GettextPot => po::parse_po(text, format),
            SourceFormat::FluentFtl => ftl::parse_ftl_doc(text),
            SourceFormat::AndroidXml => android::parse_android_xml(text),
            SourceFormat::AppleStrings => apple::parse_apple_strings(text),
            SourceFormat::AppleXcstrings => apple::parse_apple_xcstrings(text),
            SourceFormat::JsonFlat
            | SourceFormat::JsonNested
            | SourceFormat::I18nextJson
            | SourceFormat::FlutterArb => structured::parse_json_family(text, format),
            SourceFormat::Yaml => structured::parse_yaml(text),
            SourceFormat::JavaProperties => structured::parse_java_properties(text),
            SourceFormat::Tmx14b => tmx::parse_tmx_doc(text),
            SourceFormat::TbxV3 => tbx::parse_tbx_doc(text),
        }
    }

    fn emit(&self, doc: &Document, format: SourceFormat) -> Result<Vec<u8>> {
        let rendered = match format {
            SourceFormat::Xliff21 | SourceFormat::Xliff20 => xliff2::emit_xliff21(doc),
            SourceFormat::Xliff12 => xliff12::emit_xliff12(doc),
            SourceFormat::SdlXliff => return bifolio_sync::emit_sdlxliff(doc),
            SourceFormat::MqXliff => return bifolio_sync::emit_mqxliff(doc),
            SourceFormat::GettextPo | SourceFormat::GettextPot => po::emit_po(doc),
            SourceFormat::FluentFtl => ftl::emit_ftl(doc),
            SourceFormat::AndroidXml => android::emit_android_xml(doc),
            SourceFormat::AppleStrings => apple::emit_apple_strings(doc),
            SourceFormat::AppleXcstrings => apple::emit_apple_xcstrings(doc)?,
            SourceFormat::JsonFlat
            | SourceFormat::JsonNested
            | SourceFormat::I18nextJson
            | SourceFormat::FlutterArb => structured::emit_json_family(doc, format)?,
            SourceFormat::Yaml => structured::emit_yaml(doc),
            SourceFormat::JavaProperties => structured::emit_java_properties(doc),
            SourceFormat::Tmx14b => tmx::emit_tmx_doc(doc),
            SourceFormat::TbxV3 => tbx::emit_tbx_doc(doc),
        };
        Ok(rendered.into_bytes())
    }

    fn validate(&self, input: &[u8], format: SourceFormat) -> Result<Vec<LqaIssue>> {
        let _ = self.parse(input, format)?;
        Ok(Vec::new())
    }
}
