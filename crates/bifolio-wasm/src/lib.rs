//! Browser WebAssembly bindings for the Bifolio Localization Studio & LQA Engine.
//!
//! Exposes `bifolio-core`, `bifolio-format`, `bifolio-srx`, `bifolio-icu`, `bifolio-lqa`,
//! and an in-memory fuzzy TM matcher (without SQLite) to TypeScript/React via `wasm-bindgen`.

mod fuzzy;
mod tbx;

use bifolio_core::{
    Document, FormatCodec, IcuEngine, IcuNode, LicenceTier, LocaleId, LqaChecker, LqaConfig,
    LqaIssue, LqaReport, Placeholder, PluralCategory, PseudoConfig, SarifReport, SegmentedSpan,
    Segmenter, SourceFormat,
};
use bifolio_format::MultiFormatCodec;
use bifolio_icu::{
    DefaultIcuEngine, FtlDiagnostic, FtlMessageSummary, FtlTermSummary, PluralOperands,
    looks_like_mf2_complex,
};
use bifolio_lqa::DefaultLqaChecker;
use bifolio_srx::SrxSegmenter;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

use crate::fuzzy::{MemoryFuzzyMatch, parse_candidates, rank_candidates};
use crate::tbx::parse_tbx_for_wasm;

#[derive(Debug, Serialize, Deserialize)]
struct InspectResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<SourceFormat>,
    total_segments: usize,
    returned_segments: usize,
    truncated_free_tier: bool,
    free_limit: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    document: Option<Document>,
    validation_issues: Vec<LqaIssue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExportResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<SourceFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extension: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct LqaResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<LqaReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sarif: Option<SarifReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sarif_json: Option<String>,
    rule_count: usize,
    glossary_entries: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct IcuParseResponse {
    ok: bool,
    is_mf2: bool,
    ast: Vec<IcuNode>,
    placeholders: Vec<Placeholder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OperandsSummary {
    i: String,
    v: u64,
    w: u64,
    f: String,
    t: String,
    c: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct EvalPluralResponse {
    ok: bool,
    locale: String,
    value: String,
    ordinal: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<PluralCategory>,
    required_categories: Vec<PluralCategory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    operands: Option<OperandsSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct FluentParseResponse {
    ok: bool,
    messages: Vec<FtlMessageSummary>,
    terms: Vec<FtlTermSummary>,
    diagnostics: Vec<FtlDiagnostic>,
    entry_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SegmentTextResponse {
    ok: bool,
    locale: String,
    matched_rules: Vec<String>,
    segments: Vec<SegmentedSpan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PseudoResponse {
    ok: bool,
    mode: String,
    original: String,
    transformed: String,
    expansion_actual: f32,
    preserved_placeholders: Vec<Placeholder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct FuzzyMatchResponse {
    ok: bool,
    source: String,
    matches: Vec<MemoryFuzzyMatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

fn to_json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value)
        .unwrap_or_else(|e| format!(r#"{{"ok":false,"error":"serialization error: {}"}}"#, e))
}

fn detect_format(filename: &str, content: &str) -> SourceFormat {
    let trimmed = content.trim_start();
    if let Some(hint) = SourceFormat::from_path_hint(filename) {
        if matches!(hint, SourceFormat::Xliff21)
            && (trimmed.contains("version=\"1.2\"") || trimmed.contains("version='1.2'"))
        {
            return SourceFormat::Xliff12;
        }
        if matches!(hint, SourceFormat::Xliff21)
            && (trimmed.contains("version=\"2.0\"") || trimmed.contains("version='2.0'"))
        {
            return SourceFormat::Xliff20;
        }
        return hint;
    }

    if trimmed.starts_with('<') {
        if trimmed.contains("<xliff") {
            if trimmed.contains("version=\"1.2\"") || trimmed.contains("version='1.2'") {
                return SourceFormat::Xliff12;
            }
            if trimmed.contains("version=\"2.0\"") || trimmed.contains("version='2.0'") {
                return SourceFormat::Xliff20;
            }
            return SourceFormat::Xliff21;
        }
        if trimmed.contains("<tmx") {
            return SourceFormat::Tmx14b;
        }
        if trimmed.contains("<tbx") {
            return SourceFormat::TbxV3;
        }
        return SourceFormat::AndroidXml;
    }

    if trimmed.starts_with('{') {
        return SourceFormat::JsonNested;
    }

    if trimmed.contains("msgid ") {
        return SourceFormat::GettextPo;
    }

    SourceFormat::FluentFtl
}

fn parse_format_name(name: &str) -> Option<SourceFormat> {
    match name.trim().to_ascii_lowercase().as_str() {
        "xliff2" | "xliff21" | "xliff_21" | "xlf" => Some(SourceFormat::Xliff21),
        "xliff20" | "xliff_20" => Some(SourceFormat::Xliff20),
        "xliff12" | "xliff_12" => Some(SourceFormat::Xliff12),
        "sdlxliff" | "sdl_xliff" => Some(SourceFormat::SdlXliff),
        "mqxliff" | "mq_xliff" => Some(SourceFormat::MqXliff),
        "po" | "gettext_po" => Some(SourceFormat::GettextPo),
        "pot" | "gettext_pot" => Some(SourceFormat::GettextPot),
        "android" | "android_xml" | "xml" => Some(SourceFormat::AndroidXml),
        "strings" | "apple_strings" => Some(SourceFormat::AppleStrings),
        "xcstrings" | "apple_xcstrings" => Some(SourceFormat::AppleXcstrings),
        "ftl" | "fluent" | "fluent_ftl" => Some(SourceFormat::FluentFtl),
        "json" | "json_nested" => Some(SourceFormat::JsonNested),
        "json_flat" => Some(SourceFormat::JsonFlat),
        "i18next" | "i18next_json" => Some(SourceFormat::I18nextJson),
        "arb" | "flutter_arb" => Some(SourceFormat::FlutterArb),
        "yaml" | "yml" => Some(SourceFormat::Yaml),
        "properties" | "java_properties" => Some(SourceFormat::JavaProperties),
        "tmx" | "tmx14b" | "tmx_14b" => Some(SourceFormat::Tmx14b),
        "tbx" | "tbx_v3" => Some(SourceFormat::TbxV3),
        _ => None,
    }
}

fn truncate_document_to_limit(doc: &mut Document, limit: usize) -> (usize, usize, bool) {
    let total = doc.total_segments();
    if total <= limit {
        return (total, total, false);
    }

    let mut remaining = limit;
    let mut kept_files = Vec::new();
    for mut file in std::mem::take(&mut doc.files) {
        if remaining == 0 {
            break;
        }
        let mut kept_units = Vec::new();
        for mut unit in file.units {
            if remaining == 0 {
                break;
            }
            if unit.segments.len() <= remaining {
                remaining -= unit.segments.len();
                kept_units.push(unit);
            } else {
                unit.segments.truncate(remaining);
                remaining = 0;
                kept_units.push(unit);
            }
        }
        if !kept_units.is_empty() {
            file.units = kept_units;
            kept_files.push(file);
        }
    }
    doc.files = kept_files;
    (total, limit, true)
}

/// Return the Bifolio WASM engine version string.
#[wasm_bindgen]
pub fn bifolio_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Return the free-tier browser segment cap defined in `bifolio-core`.
#[wasm_bindgen]
pub fn free_segment_limit() -> usize {
    LicenceTier::FREE_MAX_SEGMENTS
}

/// Parse and inspect a localization file into Bifolio's `Document` IR JSON.
///
/// Free browser studio tier caps returned segments at 500 and sets `truncated_free_tier: true`.
#[wasm_bindgen]
pub fn inspect_file(filename: &str, content: &str) -> String {
    let format = detect_format(filename, content);
    let codec = MultiFormatCodec;
    let free_limit = LicenceTier::FREE_MAX_SEGMENTS;

    let validation_issues = codec
        .validate(content.as_bytes(), format)
        .unwrap_or_default();

    match codec.parse(content.as_bytes(), format) {
        Ok(mut doc) => {
            if doc.id.is_empty() || doc.id == "doc" {
                doc.id = filename.to_string();
            }
            let (total_segments, returned_segments, truncated_free_tier) =
                truncate_document_to_limit(&mut doc, free_limit);
            to_json(&InspectResponse {
                ok: true,
                format: Some(format),
                total_segments,
                returned_segments,
                truncated_free_tier,
                free_limit,
                document: Some(doc),
                validation_issues,
                error: None,
            })
        }
        Err(err) => to_json(&InspectResponse {
            ok: false,
            format: Some(format),
            total_segments: 0,
            returned_segments: 0,
            truncated_free_tier: false,
            free_limit,
            document: None,
            validation_issues,
            error: Some(err.to_string()),
        }),
    }
}

/// Re-emit an edited `Document` JSON into a native localization format.
#[wasm_bindgen]
pub fn export_file(doc_json: &str, format: &str) -> String {
    let doc: Document = match serde_json::from_str(doc_json) {
        Ok(d) => d,
        Err(err) => {
            return to_json(&ExportResponse {
                ok: false,
                format: None,
                extension: None,
                content: None,
                error: Some(format!("invalid Document JSON: {err}")),
            });
        }
    };

    let target_format = if format.trim().is_empty() || format.eq_ignore_ascii_case("auto") {
        doc.source_format
    } else if let Some(parsed) = parse_format_name(format) {
        parsed
    } else {
        return to_json(&ExportResponse {
            ok: false,
            format: None,
            extension: None,
            content: None,
            error: Some(format!("unsupported export format: {format}")),
        });
    };

    let codec = MultiFormatCodec;
    match codec.emit(&doc, target_format) {
        Ok(bytes) => {
            let content = String::from_utf8_lossy(&bytes).into_owned();
            to_json(&ExportResponse {
                ok: true,
                format: Some(target_format),
                extension: Some(target_format.extension().to_string()),
                content: Some(content),
                error: None,
            })
        }
        Err(err) => to_json(&ExportResponse {
            ok: false,
            format: Some(target_format),
            extension: Some(target_format.extension().to_string()),
            content: None,
            error: Some(err.to_string()),
        }),
    }
}

/// Run Bifolio's 44-rule deterministic LQA engine against a `Document` JSON and optional TBX v3 glossary.
///
/// Returns JSON containing the full `LqaReport`, structured `SarifReport`, and serialized `sarif_json`.
#[wasm_bindgen]
pub fn run_lqa(doc_json: &str, glossary_tbx_opt: Option<String>) -> String {
    let checker = DefaultLqaChecker;
    let rule_count = checker.rule_catalog().len();

    let doc: Document = match serde_json::from_str(doc_json) {
        Ok(d) => d,
        Err(err) => {
            return to_json(&LqaResponse {
                ok: false,
                report: None,
                sarif: None,
                sarif_json: None,
                rule_count,
                glossary_entries: 0,
                error: Some(format!("invalid Document JSON: {err}")),
            });
        }
    };

    let glossary = match glossary_tbx_opt {
        Some(ref raw) if !raw.trim().is_empty() => match parse_tbx_for_wasm(raw) {
            Ok(g) => Some(g),
            Err(err) => {
                return to_json(&LqaResponse {
                    ok: false,
                    report: None,
                    sarif: None,
                    sarif_json: None,
                    rule_count,
                    glossary_entries: 0,
                    error: Some(err),
                });
            }
        },
        _ => None,
    };

    let glossary_entries = glossary.as_ref().map_or(0, |g| g.entries.len());
    let config = LqaConfig::default();

    match checker.check(&doc, &config, glossary.as_ref()) {
        Ok(report) => {
            let artifact_uri = doc
                .files
                .first()
                .map(|f| f.original_path.as_str())
                .filter(|p| !p.is_empty())
                .unwrap_or(&doc.id);
            let sarif = checker.to_sarif(&report, artifact_uri);
            let sarif_json = serde_json::to_string_pretty(&sarif).ok();
            to_json(&LqaResponse {
                ok: true,
                report: Some(report),
                sarif: Some(sarif),
                sarif_json,
                rule_count,
                glossary_entries,
                error: None,
            })
        }
        Err(err) => to_json(&LqaResponse {
            ok: false,
            report: None,
            sarif: None,
            sarif_json: None,
            rule_count,
            glossary_entries,
            error: Some(err.to_string()),
        }),
    }
}

/// Parse an ICU MessageFormat 1 or 2 string into AST nodes and extracted placeholders.
#[wasm_bindgen]
pub fn parse_icu(message: &str) -> String {
    let engine = DefaultIcuEngine;
    let is_mf2 = looks_like_mf2_complex(message);
    let placeholders = engine.extract_placeholders(message);

    match engine.parse_icu(message) {
        Ok(ast) => to_json(&IcuParseResponse {
            ok: true,
            is_mf2,
            ast,
            placeholders,
            error: None,
        }),
        Err(err) => to_json(&IcuParseResponse {
            ok: false,
            is_mf2,
            ast: Vec::new(),
            placeholders,
            error: Some(err.to_string()),
        }),
    }
}

/// Evaluate a CLDR 49 cardinal or ordinal plural category from an exact decimal/compact string.
#[wasm_bindgen]
pub fn eval_plural(locale: &str, value_str: &str, ordinal: bool) -> String {
    let loc = match LocaleId::parse(locale) {
        Ok(l) => l,
        Err(err) => {
            return to_json(&EvalPluralResponse {
                ok: false,
                locale: locale.to_string(),
                value: value_str.to_string(),
                ordinal,
                category: None,
                required_categories: Vec::new(),
                operands: None,
                error: Some(err.to_string()),
            });
        }
    };

    let engine = DefaultIcuEngine;
    let required_categories = engine.plural_categories(&loc, ordinal);

    let operands = match PluralOperands::parse(value_str) {
        Ok(op) => op,
        Err(err) => {
            return to_json(&EvalPluralResponse {
                ok: false,
                locale: locale.to_string(),
                value: value_str.to_string(),
                ordinal,
                category: None,
                required_categories,
                operands: None,
                error: Some(err.to_string()),
            });
        }
    };

    match engine.plural_category_str(&loc, value_str, ordinal) {
        Ok(category) => to_json(&EvalPluralResponse {
            ok: true,
            locale: loc.canonical(),
            value: value_str.to_string(),
            ordinal,
            category: Some(category),
            required_categories,
            operands: Some(OperandsSummary {
                i: operands.i.to_string(),
                v: operands.v,
                w: operands.w,
                f: operands.f.to_string(),
                t: operands.t.to_string(),
                c: operands.c,
            }),
            error: None,
        }),
        Err(err) => to_json(&EvalPluralResponse {
            ok: false,
            locale: loc.canonical(),
            value: value_str.to_string(),
            ordinal,
            category: None,
            required_categories,
            operands: None,
            error: Some(err.to_string()),
        }),
    }
}

/// Parse Mozilla Fluent 1.0 `.ftl` source into messages, terms, and recovery diagnostics.
#[wasm_bindgen]
pub fn parse_fluent(ftl_source: &str) -> String {
    let engine = DefaultIcuEngine;
    let resource = engine.parse_fluent(ftl_source);
    let summary = engine.parse_fluent_summary(ftl_source);

    to_json(&FluentParseResponse {
        ok: summary.ok,
        messages: summary.messages,
        terms: summary.terms,
        diagnostics: summary.diagnostics,
        entry_count: resource.body.len(),
        error: None,
    })
}

/// Segment text using Bifolio's LISA SRX 2.0 ruleset and UAX #29 baseline for `locale`.
#[wasm_bindgen]
pub fn segment_text(locale: &str, text: &str) -> String {
    let loc = match LocaleId::parse(locale) {
        Ok(l) => l,
        Err(err) => {
            return to_json(&SegmentTextResponse {
                ok: false,
                locale: locale.to_string(),
                matched_rules: Vec::new(),
                segments: Vec::new(),
                error: Some(err.to_string()),
            });
        }
    };

    let engine = SrxSegmenter::default_engine();
    let matched_rules: Vec<String> = engine
        .matched_rule_names(&loc)
        .into_iter()
        .map(String::from)
        .collect();

    match SrxSegmenter.segment(text, &loc) {
        Ok(res) => to_json(&SegmentTextResponse {
            ok: true,
            locale: loc.canonical(),
            matched_rules,
            segments: res.segments,
            error: None,
        }),
        Err(err) => to_json(&SegmentTextResponse {
            ok: false,
            locale: loc.canonical(),
            matched_rules,
            segments: Vec::new(),
            error: Some(err.to_string()),
        }),
    }
}

/// Deterministically pseudo-localize `text` while preserving placeholders and inline tags.
///
/// Supported modes: `"accented"`, `"expanded"`, `"rtl"`, `"bidi"`, `"brackets"`, `"compact"`.
#[wasm_bindgen]
pub fn pseudo_localize(text: &str, mode: &str) -> String {
    let normalized = mode.trim().to_ascii_lowercase();
    let config = match normalized.as_str() {
        "rtl" => PseudoConfig {
            expansion_ratio: 1.25,
            accented: false,
            brackets: true,
            mirror_rtl: true,
            bidi_controls: false,
            ..PseudoConfig::default()
        },
        "bidi" | "rtl_bidi" => PseudoConfig {
            expansion_ratio: 1.30,
            accented: false,
            brackets: true,
            mirror_rtl: true,
            bidi_controls: true,
            ..PseudoConfig::default()
        },
        "expanded" => PseudoConfig {
            expansion_ratio: 1.45,
            accented: true,
            brackets: true,
            ..PseudoConfig::default()
        },
        "brackets" => PseudoConfig {
            expansion_ratio: 1.0,
            accented: false,
            brackets: true,
            ..PseudoConfig::default()
        },
        "compact" => PseudoConfig {
            expansion_ratio: 1.0,
            accented: true,
            brackets: false,
            ..PseudoConfig::default()
        },
        _ => PseudoConfig::default(),
    };

    let engine = DefaultIcuEngine;
    match engine.pseudo_localize(text, &config) {
        Ok(res) => to_json(&PseudoResponse {
            ok: true,
            mode: if normalized.is_empty() {
                "accented".to_string()
            } else {
                normalized
            },
            original: res.original,
            transformed: res.transformed,
            expansion_actual: res.expansion_actual,
            preserved_placeholders: res.preserved_placeholders,
            error: None,
        }),
        Err(err) => to_json(&PseudoResponse {
            ok: false,
            mode: normalized,
            original: text.to_string(),
            transformed: String::new(),
            expansion_actual: 0.0,
            preserved_placeholders: Vec::new(),
            error: Some(err.to_string()),
        }),
    }
}

/// Rank in-memory Translation Memory candidates against `source` without SQLite.
#[wasm_bindgen]
pub fn fuzzy_match_memory(source: &str, candidates_json: &str, min_score: u8) -> String {
    match parse_candidates(candidates_json) {
        Ok(candidates) => {
            let matches = rank_candidates(source, &candidates, min_score, 8);
            to_json(&FuzzyMatchResponse {
                ok: true,
                source: source.to_string(),
                matches,
                error: None,
            })
        }
        Err(err) => to_json(&FuzzyMatchResponse {
            ok: false,
            source: source.to_string(),
            matches: Vec::new(),
            error: Some(err),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_and_free_tier_truncation() {
        let mut ftl = String::new();
        for i in 0..520 {
            ftl.push_str(&format!("msg-{i} = Segment number {i}\n"));
        }
        let raw = inspect_file("large.ftl", &ftl);
        let parsed: InspectResponse = serde_json::from_str(&raw).expect("valid JSON");
        assert!(parsed.ok);
        assert_eq!(parsed.total_segments, 520);
        assert_eq!(parsed.returned_segments, 500);
        assert!(parsed.truncated_free_tier);
        assert_eq!(parsed.document.unwrap().total_segments(), 500);
    }

    #[test]
    fn run_lqa_with_tbx_forbidden_term_and_sarif() {
        let xliff = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="de-DE">
  <file id="f1" original="ui.ftl">
    <unit id="u1">
      <segment id="s1">
        <source>Open workspace for {count} files.</source>
        <target>Öffne Workspatz für Dateien.</target>
      </segment>
    </unit>
  </file>
</xliff>"#;

        let inspected: InspectResponse =
            serde_json::from_str(&inspect_file("ui.xlf", xliff)).expect("inspect");
        assert!(inspected.ok);
        let doc_json = serde_json::to_string(&inspected.document.unwrap()).unwrap();

        let tbx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tbx type="TBX-Basic" style="dca" xml:lang="en" xmlns="urn:iso:std:iso:30042:ed-2">
  <tbxHeader><fileDesc><titleStmt><title>Bifolio UI Termbase</title></titleStmt></fileDesc></tbxHeader>
  <text><body>
    <conceptEntry id="c1">
      <langSec xml:lang="en"><termSec><term>workspace</term></termSec></langSec>
      <langSec xml:lang="de">
        <termSec><term>Arbeitsbereich</term><termNote type="administrativeStatus">preferredTerm-admn-sts</termNote></termSec>
        <termSec><term>Workspatz</term><termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote></termSec>
      </langSec>
    </conceptEntry>
  </body></text>
</tbx>"#;

        let res: LqaResponse = serde_json::from_str(&run_lqa(&doc_json, Some(tbx.to_string())))
            .expect("valid lqa json");
        assert!(res.ok);
        assert_eq!(res.glossary_entries, 1);
        let report = res.report.unwrap();
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.rule_id.as_str() == "LQA-TERM-002"),
            "expected forbidden term hit, got: {:?}",
            report.issues
        );
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.rule_id.as_str() == "LQA-ICU-003"
                    || i.rule_id.as_str().starts_with("LQA-PH-")),
            "expected missing variable/placeholder hit, got: {:?}",
            report.issues
        );
        assert!(res.sarif_json.unwrap().contains("sarif-2.1.0"));

        let exported: ExportResponse =
            serde_json::from_str(&export_file(&doc_json, "xliff21")).expect("valid export json");
        assert!(exported.ok);
        assert!(exported.content.unwrap().contains("<xliff"));
    }

    #[test]
    fn icu_plural_fluent_srx_pseudo_and_fuzzy_all_succeed() {
        let icu: IcuParseResponse = serde_json::from_str(&parse_icu(
            "{count, plural, one {# file remaining} other {# files remaining}}",
        ))
        .unwrap();
        assert!(icu.ok);
        assert!(!icu.ast.is_empty());

        let plural: EvalPluralResponse =
            serde_json::from_str(&eval_plural("pl", "2", false)).unwrap();
        assert!(plural.ok);
        assert_eq!(plural.category, Some(PluralCategory::Few));

        let ftl: FluentParseResponse = serde_json::from_str(&parse_fluent(
            "-brand-name = Bifolio\nsave-btn = Save { $count } files\n",
        ))
        .unwrap();
        assert!(ftl.ok);
        assert_eq!(ftl.messages.len(), 1);
        assert_eq!(ftl.terms.len(), 1);

        let srx: SegmentTextResponse = serde_json::from_str(&segment_text(
            "en-US",
            "Dr. Smith exported 3.5 MB. The archive validated cleanly.",
        ))
        .unwrap();
        assert!(srx.ok);
        assert_eq!(srx.segments.len(), 2);

        let pseudo: PseudoResponse =
            serde_json::from_str(&pseudo_localize("Save {count} files", "rtl")).unwrap();
        assert!(pseudo.ok);
        assert!(pseudo.transformed.contains("{count}"));

        let cands = r#"[
            {"id":"tm-1","source":"Save {count} files to workspace","target":"{count} Dateien im Arbeitsbereich speichern"},
            {"id":"tm-2","source":"Delete archive permanently","target":"Archiv dauerhaft löschen"}
        ]"#;
        let fuzzy: FuzzyMatchResponse = serde_json::from_str(&fuzzy_match_memory(
            "Save {count} file to workspace",
            cands,
            60,
        ))
        .unwrap();
        assert!(fuzzy.ok);
        assert_eq!(fuzzy.matches.len(), 1);
        assert_eq!(fuzzy.matches[0].unit_id, "tm-1");
        assert!(fuzzy.matches[0].score >= 85);
    }
}
