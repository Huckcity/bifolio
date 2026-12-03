//! Native Tauri v2 in-process Rust engine commands for Bifolio Desktop.
//!
//! Exposes Bifolio's full native Rust localization engine directly in-process:
//! - 19 localization formats (`bifolio-format` + `bifolio-sync` SDLXLIFF/MQXLIFF)
//! - Persistent disk-backed SQLite Translation Memory (`bifolio-tm`)
//! - TBX v3 terminology parsing & matching (`bifolio-tm` / `bifolio-format`)
//! - 44-rule deterministic LQA + MQM + SARIF 2.1.0 (`bifolio-lqa`)
//! - ICU MessageFormat 1/2, CLDR 49 plurals, Fluent 1.0, pseudo-localization (`bifolio-icu`)
//! - LISA SRX 2.0 sentence segmentation (`bifolio-srx`)
//! - Printable HTML / lossless TSV / CSV review packs (`bifolio-sync`)
//! - Offline Ed25519 licence verification & activation (`bifolio-licence`)

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use bifolio_core::{
    Document, FormatCodec, Glossary, IcuEngine, IcuNode, LeverageReport, LicenceClaims,
    LicenceStatus, LicenceTier, LicenceVerifier, LocaleId, LqaChecker, LqaConfig, LqaIssue,
    LqaReport, Placeholder, PluralCategory, PseudoConfig, RichText, SarifReport, SegmentedSpan,
    Segmenter, SourceFormat, TmMatch, TmQuery, TmStore, TmUnit,
};
use bifolio_format::MultiFormatCodec;
use bifolio_icu::{DefaultIcuEngine, PluralOperands, looks_like_mf2_complex};
use bifolio_licence::{
    ENV_LICENCE_KEY, Ed25519LicenceVerifier, Feature, LicenceSource, check_feature,
    default_licence_file_path, load_licence_key_from,
};
use bifolio_lqa::DefaultLqaChecker;
use bifolio_srx::SrxSegmenter;
use bifolio_sync::{
    ReviewPackOptions, emit_mqxliff, emit_sdlxliff, export_csv, export_html_review_pack,
    export_tsv, parse_mqxliff, parse_sdlxliff,
};
use bifolio_tm::{SqliteTmStore, glossary::parse_tbx, tmx::parse_tmx_stream};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::State;

/// Canonical commercial pricing page URL displayed when Free tier limits are reached.
pub const UPGRADE_URL: &str = "https://bifolio.io/#pricing";

/// Shared application state managed by Tauri (and instantiable directly in Rust unit tests).
#[derive(Debug)]
pub struct DesktopState {
    startup_file: Mutex<Option<String>>,
    licence_file_override: Option<PathBuf>,
    ignore_env_licence: bool,
    tm_cache: Mutex<HashMap<PathBuf, SqliteTmStore>>,
}

impl Default for DesktopState {
    fn default() -> Self {
        Self::new(None)
    }
}

impl DesktopState {
    /// Create production desktop state with an optional CLI/OS-associated startup file path.
    pub fn new(startup_file: Option<String>) -> Self {
        Self {
            startup_file: Mutex::new(startup_file),
            licence_file_override: None,
            ignore_env_licence: false,
            tm_cache: Mutex::new(HashMap::new()),
        }
    }

    /// Create an isolated test state pointing at a custom licence file path and ignoring ambient
    /// `BIFOLIO_LICENCE_KEY` environment variables.
    #[cfg(test)]
    pub fn for_test(licence_file: PathBuf, startup_file: Option<String>) -> Self {
        Self {
            startup_file: Mutex::new(startup_file),
            licence_file_override: Some(licence_file),
            ignore_env_licence: true,
            tm_cache: Mutex::new(HashMap::new()),
        }
    }

    /// Update the startup file path (for example from a macOS `RunEvent::Opened` file association).
    pub fn set_startup_file(&self, path: String) {
        if let Ok(mut guard) = self.startup_file.lock() {
            *guard = Some(path);
        }
    }

    /// Read the startup file path if one was passed at launch or via OS file association.
    pub fn startup_file(&self) -> Option<String> {
        self.startup_file.lock().ok().and_then(|g| g.clone())
    }

    /// Resolve the active licence file path (`~/.config/bifolio/licence.key` by default).
    pub fn licence_file_path(&self) -> Option<PathBuf> {
        if let Some(ref custom) = self.licence_file_override {
            return Some(custom.clone());
        }
        default_licence_file_path()
    }

    /// Resolve the default persistent desktop SQLite TM database path.
    pub fn default_tm_db_path(&self) -> PathBuf {
        if let Some(lic_path) = self.licence_file_path()
            && let Some(parent) = lic_path.parent()
        {
            return parent.join("desktop-tm.sqlite");
        }
        std::env::temp_dir().join("bifolio-desktop-tm.sqlite")
    }

    fn resolve_licence(&self) -> (LicenceStatus, Option<LicenceSource>) {
        let verifier = Ed25519LicenceVerifier::from_env().unwrap_or_default();
        let env_val = if self.ignore_env_licence {
            None
        } else {
            std::env::var(ENV_LICENCE_KEY).ok()
        };
        let default_file = self.licence_file_path();

        match load_licence_key_from(None, env_val.as_deref(), default_file.as_deref()) {
            Ok(Some(loaded)) => {
                let now = Utc::now().to_rfc3339();
                let status = verifier.verify(&loaded.token, &now);
                (status, Some(loaded.source))
            }
            Ok(None) => (LicenceStatus::Missing, None),
            Err(err) => (LicenceStatus::Malformed(err.to_string()), None),
        }
    }
}

// ===========================================================================
// Response DTOs
// ===========================================================================

#[derive(Debug, Serialize, Deserialize)]
pub struct OpenFileResponse {
    pub ok: bool,
    pub path: String,
    pub file_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<SourceFormat>,
    pub total_segments: usize,
    pub returned_segments: usize,
    pub truncated_free_tier: bool,
    pub free_limit: usize,
    pub licence_tier: LicenceTier,
    pub licence_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document: Option<Document>,
    pub validation_issues: Vec<LqaIssue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SaveFileResponse {
    pub ok: bool,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<SourceFormat>,
    pub bytes_written: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportTmxResponse {
    pub ok: bool,
    pub tmx_path: String,
    pub db_path: String,
    pub imported_units: usize,
    pub total_units_in_db: usize,
    pub licence_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct QueryTmResponse {
    pub ok: bool,
    pub db_path: String,
    pub source: String,
    pub matches: Vec<TmMatch>,
    pub total_units_in_db: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ConcordanceResponse {
    pub ok: bool,
    pub db_path: String,
    pub term: String,
    pub units: Vec<TmUnit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LeverageResponse {
    pub ok: bool,
    pub db_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<LeverageReport>,
    pub total_units_in_db: usize,
    pub licence_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LoadTbxResponse {
    pub ok: bool,
    pub path: String,
    pub name: String,
    pub source_locale: String,
    pub entry_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glossary: Option<Glossary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glossary_json: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NativeLqaResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<LqaReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sarif: Option<SarifReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sarif_json: Option<String>,
    pub rule_count: usize,
    pub glossary_entries: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IcuParseResponse {
    pub ok: bool,
    pub is_mf2: bool,
    pub ast: Vec<IcuNode>,
    pub placeholders: Vec<Placeholder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OperandsSummary {
    pub i: String,
    pub v: u64,
    pub w: u64,
    pub f: String,
    pub t: String,
    pub c: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EvalPluralResponse {
    pub ok: bool,
    pub locale: String,
    pub value: String,
    pub ordinal: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<PluralCategory>,
    pub required_categories: Vec<PluralCategory>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operands: Option<OperandsSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SegmentSrxResponse {
    pub ok: bool,
    pub locale: String,
    pub matched_rules: Vec<String>,
    pub segments: Vec<SegmentedSpan>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PseudoLocalizeResponse {
    pub ok: bool,
    pub mode: String,
    pub original: String,
    pub transformed: String,
    pub expansion_actual: f32,
    pub preserved_placeholders: Vec<Placeholder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ExportReviewPackResponse {
    pub ok: bool,
    pub out_path: String,
    pub format: String,
    pub bytes_written: usize,
    pub segment_count: usize,
    pub licence_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SaveTextResponse {
    pub ok: bool,
    pub path: String,
    pub bytes_written: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LicenceStatusResponse {
    pub ok: bool,
    pub status_kind: String,
    pub tier: LicenceTier,
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub licence_file_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claims: Option<LicenceClaims>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grace_days_remaining: Option<u32>,
    pub free_segment_limit: usize,
    pub upgrade_url: String,
    pub message: String,
}

// ===========================================================================
// Format & Helper Logic
// ===========================================================================

fn detect_format(path: &str, content: &str) -> SourceFormat {
    let trimmed = content.trim_start();
    if let Some(hint) = SourceFormat::from_path_hint(path) {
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
        if trimmed.contains("sdl:seg-defs") || trimmed.contains("sdlxliff") {
            return SourceFormat::SdlXliff;
        }
        if trimmed.contains("xmlns:mq=") || trimmed.contains("mq:status") {
            return SourceFormat::MqXliff;
        }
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
        "xliff2" | "xliff21" | "xliff_21" | "xlf" | "xliff" => Some(SourceFormat::Xliff21),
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

fn format_licence_source(source: &LicenceSource) -> String {
    match source {
        LicenceSource::CliFlag => "CLI flag".to_string(),
        LicenceSource::CliFile(p) => format!("CLI file ({})", p.display()),
        LicenceSource::EnvVar => format!("Environment ({ENV_LICENCE_KEY})"),
        LicenceSource::ConfigFile(p) => format!("Config file ({})", p.display()),
    }
}

fn build_licence_response(
    status: LicenceStatus,
    source: Option<LicenceSource>,
    licence_file_path: Option<PathBuf>,
) -> LicenceStatusResponse {
    let tier = status.effective_tier();
    let active = tier >= LicenceTier::Pro;
    let path_str = licence_file_path.map(|p| p.display().to_string());
    let src_str = source.as_ref().map(format_licence_source);

    match status {
        LicenceStatus::Valid(claims) => LicenceStatusResponse {
            ok: true,
            status_kind: "valid".to_string(),
            tier,
            active,
            source: src_str,
            licence_file_path: path_str,
            message: format!(
                "Verified {:?} offline licence {} for {} (expires {}).",
                claims.tier, claims.licence_id, claims.holder_email, claims.expires_at
            ),
            claims: Some(claims),
            grace_days_remaining: None,
            free_segment_limit: LicenceTier::FREE_MAX_SEGMENTS,
            upgrade_url: UPGRADE_URL.to_string(),
        },
        LicenceStatus::Expired {
            claims,
            grace_days_remaining,
        } => {
            let msg = if grace_days_remaining > 0 {
                format!(
                    "Licence {} expired on {}; {} grace days remaining.",
                    claims.licence_id, claims.expires_at, grace_days_remaining
                )
            } else {
                format!(
                    "Licence {} expired on {} and is past the 14-day grace period; downgraded to Free tier.",
                    claims.licence_id, claims.expires_at
                )
            };
            LicenceStatusResponse {
                ok: grace_days_remaining > 0,
                status_kind: "expired".to_string(),
                tier,
                active,
                source: src_str,
                licence_file_path: path_str,
                claims: Some(claims),
                grace_days_remaining: Some(grace_days_remaining),
                free_segment_limit: LicenceTier::FREE_MAX_SEGMENTS,
                upgrade_url: UPGRADE_URL.to_string(),
                message: msg,
            }
        }
        LicenceStatus::Missing => LicenceStatusResponse {
            ok: true,
            status_kind: "missing".to_string(),
            tier: LicenceTier::Free,
            active: false,
            source: src_str,
            licence_file_path: path_str,
            claims: None,
            grace_days_remaining: None,
            free_segment_limit: LicenceTier::FREE_MAX_SEGMENTS,
            upgrade_url: UPGRADE_URL.to_string(),
            message: format!(
                "Free tier active (up to {} segments per file). Activate an offline Ed25519 key for unlimited segments, batch TM leverage, and review packs.",
                LicenceTier::FREE_MAX_SEGMENTS
            ),
        },
        LicenceStatus::InvalidSignature(reason) => LicenceStatusResponse {
            ok: false,
            status_kind: "invalid_signature".to_string(),
            tier: LicenceTier::Free,
            active: false,
            source: src_str,
            licence_file_path: path_str,
            claims: None,
            grace_days_remaining: None,
            free_segment_limit: LicenceTier::FREE_MAX_SEGMENTS,
            upgrade_url: UPGRADE_URL.to_string(),
            message: format!("Ed25519 signature verification failed: {reason}"),
        },
        LicenceStatus::Malformed(reason) => LicenceStatusResponse {
            ok: false,
            status_kind: "malformed".to_string(),
            tier: LicenceTier::Free,
            active: false,
            source: src_str,
            licence_file_path: path_str,
            claims: None,
            grace_days_remaining: None,
            free_segment_limit: LicenceTier::FREE_MAX_SEGMENTS,
            upgrade_url: UPGRADE_URL.to_string(),
            message: format!("Malformed licence key: {reason}"),
        },
    }
}

fn write_licence_file_secure(path: &Path, token: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, format!("{token}\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        let _ = fs::set_permissions(path, perms);
    }
    Ok(())
}

// ===========================================================================
// Core Pure-Rust Service Functions (Directly Unit-Testable)
// ===========================================================================

/// Open and parse any of Bifolio's 19 localization formats from disk.
pub fn open_local_file_impl(state: &DesktopState, path: &str) -> OpenFileResponse {
    let file_name = Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    let free_limit = LicenceTier::FREE_MAX_SEGMENTS;
    let (lic_status, _) = state.resolve_licence();
    let tier = lic_status.effective_tier();

    let raw_bytes = match fs::read(path) {
        Ok(b) => b,
        Err(err) => {
            return OpenFileResponse {
                ok: false,
                path: path.to_string(),
                file_name,
                format: None,
                total_segments: 0,
                returned_segments: 0,
                truncated_free_tier: false,
                free_limit,
                licence_tier: tier,
                licence_required: false,
                upgrade_url: None,
                document: None,
                validation_issues: Vec::new(),
                error: Some(format!("Failed to read file '{path}': {err}")),
            };
        }
    };

    let text_preview = String::from_utf8_lossy(&raw_bytes);
    let format = detect_format(path, &text_preview);
    let codec = MultiFormatCodec;

    let parsed = match format {
        SourceFormat::SdlXliff => parse_sdlxliff(&raw_bytes),
        SourceFormat::MqXliff => parse_mqxliff(&raw_bytes),
        _ => codec.parse(&raw_bytes, format),
    };

    let validation_issues = match format {
        SourceFormat::SdlXliff | SourceFormat::MqXliff => Vec::new(),
        _ => codec.validate(&raw_bytes, format).unwrap_or_default(),
    };

    match parsed {
        Ok(mut doc) => {
            if doc.id.is_empty() || doc.id == "doc" {
                doc.id = file_name.clone();
            }
            let total_segments = doc.total_segments();
            let (returned_segments, truncated_free_tier, licence_required) =
                if tier >= LicenceTier::Pro || total_segments <= free_limit {
                    (total_segments, false, false)
                } else {
                    let (_, kept, truncated) = truncate_document_to_limit(&mut doc, free_limit);
                    (kept, truncated, truncated)
                };

            OpenFileResponse {
                ok: true,
                path: path.to_string(),
                file_name,
                format: Some(format),
                total_segments,
                returned_segments,
                truncated_free_tier,
                free_limit,
                licence_tier: tier,
                licence_required,
                upgrade_url: if licence_required {
                    Some(UPGRADE_URL.to_string())
                } else {
                    None
                },
                document: Some(doc),
                validation_issues,
                error: None,
            }
        }
        Err(err) => OpenFileResponse {
            ok: false,
            path: path.to_string(),
            file_name,
            format: Some(format),
            total_segments: 0,
            returned_segments: 0,
            truncated_free_tier: false,
            free_limit,
            licence_tier: tier,
            licence_required: false,
            upgrade_url: None,
            document: None,
            validation_issues,
            error: Some(format!(
                "Could not parse segments from '{path}' ({format:?}): {err}"
            )),
        },
    }
}

/// Losslessly emit a `Document` IR JSON to disk in its native (or overridden) localization format.
pub fn save_local_file_impl(
    doc_json: &str,
    path: &str,
    format_override: Option<&str>,
) -> SaveFileResponse {
    let doc: Document = match serde_json::from_str(doc_json) {
        Ok(d) => d,
        Err(err) => {
            return SaveFileResponse {
                ok: false,
                path: path.to_string(),
                format: None,
                bytes_written: 0,
                error: Some(format!("Invalid Document JSON: {err}")),
            };
        }
    };

    let target_format = if let Some(fmt) = format_override
        && !fmt.trim().is_empty()
        && !fmt.eq_ignore_ascii_case("auto")
    {
        match parse_format_name(fmt) {
            Some(parsed) => parsed,
            None => {
                return SaveFileResponse {
                    ok: false,
                    path: path.to_string(),
                    format: None,
                    bytes_written: 0,
                    error: Some(format!("Unsupported export format '{fmt}'")),
                };
            }
        }
    } else if let Some(hint) = SourceFormat::from_path_hint(path) {
        if matches!(hint, SourceFormat::Xliff21)
            && matches!(
                doc.source_format,
                SourceFormat::Xliff12 | SourceFormat::Xliff20 | SourceFormat::Xliff21
            )
        {
            doc.source_format
        } else {
            hint
        }
    } else {
        doc.source_format
    };

    let emitted = match target_format {
        SourceFormat::SdlXliff => emit_sdlxliff(&doc),
        SourceFormat::MqXliff => emit_mqxliff(&doc),
        _ => MultiFormatCodec.emit(&doc, target_format),
    };

    match emitted {
        Ok(bytes) => {
            let out_path = Path::new(path);
            if let Some(parent) = out_path.parent()
                && !parent.as_os_str().is_empty()
                && let Err(err) = fs::create_dir_all(parent)
            {
                return SaveFileResponse {
                    ok: false,
                    path: path.to_string(),
                    format: Some(target_format),
                    bytes_written: 0,
                    error: Some(format!("Failed to create output directory: {err}")),
                };
            }
            match fs::write(out_path, &bytes) {
                Ok(()) => SaveFileResponse {
                    ok: true,
                    path: path.to_string(),
                    format: Some(target_format),
                    bytes_written: bytes.len(),
                    error: None,
                },
                Err(err) => SaveFileResponse {
                    ok: false,
                    path: path.to_string(),
                    format: Some(target_format),
                    bytes_written: 0,
                    error: Some(format!("Failed to write '{path}': {err}")),
                },
            }
        }
        Err(err) => SaveFileResponse {
            ok: false,
            path: path.to_string(),
            format: Some(target_format),
            bytes_written: 0,
            error: Some(err.to_string()),
        },
    }
}

/// Stream-import a TMX 1.4b file into a persistent SQLite Translation Memory database.
pub fn import_local_tmx_impl(
    state: &DesktopState,
    tmx_path: &str,
    db_path: Option<&str>,
) -> ImportTmxResponse {
    let resolved_db = match db_path.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => PathBuf::from(p),
        None => state.default_tm_db_path(),
    };
    let db_str = resolved_db.display().to_string();

    if let Some(parent) = resolved_db.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = fs::create_dir_all(parent)
    {
        return ImportTmxResponse {
            ok: false,
            tmx_path: tmx_path.to_string(),
            db_path: db_str,
            imported_units: 0,
            total_units_in_db: 0,
            licence_required: false,
            upgrade_url: None,
            error: Some(format!("Failed to create TM database directory: {err}")),
        };
    }

    let file = match fs::File::open(tmx_path) {
        Ok(f) => f,
        Err(err) => {
            return ImportTmxResponse {
                ok: false,
                tmx_path: tmx_path.to_string(),
                db_path: db_str,
                imported_units: 0,
                total_units_in_db: 0,
                licence_required: false,
                upgrade_url: None,
                error: Some(format!("Failed to open TMX file '{tmx_path}': {err}")),
            };
        }
    };

    let reader = std::io::BufReader::with_capacity(64 * 1024, file);
    let units = match parse_tmx_stream(reader) {
        Ok(u) => u,
        Err(err) => {
            return ImportTmxResponse {
                ok: false,
                tmx_path: tmx_path.to_string(),
                db_path: db_str,
                imported_units: 0,
                total_units_in_db: 0,
                licence_required: false,
                upgrade_url: None,
                error: Some(format!("Failed to parse TMX '{tmx_path}': {err}")),
            };
        }
    };

    let (lic_status, _) = state.resolve_licence();
    let tier = lic_status.effective_tier();
    if units.len() > LicenceTier::FREE_MAX_SEGMENTS && check_feature(tier, Feature::Tm).is_err() {
        return ImportTmxResponse {
            ok: false,
            tmx_path: tmx_path.to_string(),
            db_path: db_str,
            imported_units: 0,
            total_units_in_db: 0,
            licence_required: true,
            upgrade_url: Some(UPGRADE_URL.to_string()),
            error: Some(format!(
                "Batch TMX import of {} translation units requires a Pro licence (Free tier preview limit is {} units). Activate an offline Ed25519 key or purchase at {UPGRADE_URL}.",
                units.len(),
                LicenceTier::FREE_MAX_SEGMENTS
            )),
        };
    }

    let mut cache = match state.tm_cache.lock() {
        Ok(c) => c,
        Err(err) => {
            return ImportTmxResponse {
                ok: false,
                tmx_path: tmx_path.to_string(),
                db_path: db_str,
                imported_units: 0,
                total_units_in_db: 0,
                licence_required: false,
                upgrade_url: None,
                error: Some(format!("TM lock poisoned: {err}")),
            };
        }
    };

    let store = match cache.get_mut(&resolved_db) {
        Some(existing) => existing,
        None => match SqliteTmStore::open(&resolved_db) {
            Ok(opened) => cache.entry(resolved_db.clone()).or_insert(opened),
            Err(err) => {
                return ImportTmxResponse {
                    ok: false,
                    tmx_path: tmx_path.to_string(),
                    db_path: db_str.clone(),
                    imported_units: 0,
                    total_units_in_db: 0,
                    licence_required: false,
                    upgrade_url: None,
                    error: Some(format!("Failed to open SQLite TM '{db_str}': {err}")),
                };
            }
        },
    };

    match store.insert_batch(&units) {
        Ok(imported) => {
            let total = store.count().unwrap_or(imported);
            ImportTmxResponse {
                ok: true,
                tmx_path: tmx_path.to_string(),
                db_path: db_str,
                imported_units: imported,
                total_units_in_db: total,
                licence_required: false,
                upgrade_url: None,
                error: None,
            }
        }
        Err(err) => ImportTmxResponse {
            ok: false,
            tmx_path: tmx_path.to_string(),
            db_path: db_str,
            imported_units: 0,
            total_units_in_db: 0,
            licence_required: false,
            upgrade_url: None,
            error: Some(format!("Failed to store TM units: {err}")),
        },
    }
}

/// Query a persistent local SQLite TM database for fuzzy / exact / context matches.
pub fn query_local_tm_impl(
    state: &DesktopState,
    db_path: &str,
    source: &str,
    min_score: u8,
    limit: usize,
    source_locale: Option<&str>,
    target_locale: Option<&str>,
) -> QueryTmResponse {
    let resolved_db = if db_path.trim().is_empty() {
        state.default_tm_db_path()
    } else {
        PathBuf::from(db_path)
    };
    let db_str = resolved_db.display().to_string();

    let mut cache = match state.tm_cache.lock() {
        Ok(c) => c,
        Err(err) => {
            return QueryTmResponse {
                ok: false,
                db_path: db_str,
                source: source.to_string(),
                matches: Vec::new(),
                total_units_in_db: 0,
                error: Some(format!("TM lock poisoned: {err}")),
            };
        }
    };

    let store = match cache.get(&resolved_db) {
        Some(existing) => existing,
        None => match SqliteTmStore::open(&resolved_db) {
            Ok(opened) => {
                cache.insert(resolved_db.clone(), opened);
                cache.get(&resolved_db).expect("just inserted")
            }
            Err(err) => {
                return QueryTmResponse {
                    ok: false,
                    db_path: db_str.clone(),
                    source: source.to_string(),
                    matches: Vec::new(),
                    total_units_in_db: 0,
                    error: Some(format!("Failed to open SQLite TM '{db_str}': {err}")),
                };
            }
        },
    };

    let total_units = store.count().unwrap_or(0);
    if source.trim().is_empty() || total_units == 0 {
        return QueryTmResponse {
            ok: true,
            db_path: db_str,
            source: source.to_string(),
            matches: Vec::new(),
            total_units_in_db: total_units,
            error: None,
        };
    }

    let max_results = limit.clamp(1, 50);

    // If both source & target locales are provided, query that exact pair directly.
    if let (Some(src_l), Some(trg_l)) = (
        source_locale.filter(|s| !s.trim().is_empty()),
        target_locale.filter(|s| !s.trim().is_empty()),
    ) {
        let Ok(sl) = LocaleId::parse(src_l) else {
            return QueryTmResponse {
                ok: false,
                db_path: db_str,
                source: source.to_string(),
                matches: Vec::new(),
                total_units_in_db: total_units,
                error: Some(format!("Invalid source_locale '{src_l}'")),
            };
        };
        let Ok(tl) = LocaleId::parse(trg_l) else {
            return QueryTmResponse {
                ok: false,
                db_path: db_str,
                source: source.to_string(),
                matches: Vec::new(),
                total_units_in_db: total_units,
                error: Some(format!("Invalid target_locale '{trg_l}'")),
            };
        };
        let query = TmQuery {
            source: RichText::plain(source),
            source_locale: sl,
            target_locale: tl,
            prev_context: None,
            next_context: None,
            key_context: None,
            min_score,
            max_results,
            domain: None,
        };
        return match store.query(&query) {
            Ok(matches) => QueryTmResponse {
                ok: true,
                db_path: db_str,
                source: source.to_string(),
                matches,
                total_units_in_db: total_units,
                error: None,
            },
            Err(err) => QueryTmResponse {
                ok: false,
                db_path: db_str,
                source: source.to_string(),
                matches: Vec::new(),
                total_units_in_db: total_units,
                error: Some(err.to_string()),
            },
        };
    }

    // Otherwise discover stored locale pairs and aggregate top matches across them.
    let pairs: BTreeSet<(String, String)> = store
        .export_units(None, None)
        .unwrap_or_default()
        .into_iter()
        .map(|u| (u.source_locale.canonical(), u.target_locale.canonical()))
        .collect();

    let mut combined: Vec<TmMatch> = Vec::new();
    for (sl_str, tl_str) in pairs {
        if let Some(req_src) = source_locale.filter(|s| !s.trim().is_empty())
            && let (Ok(a), Ok(b)) = (LocaleId::parse(req_src), LocaleId::parse(&sl_str))
            && !a.same_language(&b)
        {
            continue;
        }
        if let Some(req_trg) = target_locale.filter(|s| !s.trim().is_empty())
            && let (Ok(a), Ok(b)) = (LocaleId::parse(req_trg), LocaleId::parse(&tl_str))
            && !a.same_language(&b)
        {
            continue;
        }
        let (Ok(sl), Ok(tl)) = (LocaleId::parse(&sl_str), LocaleId::parse(&tl_str)) else {
            continue;
        };
        let query = TmQuery {
            source: RichText::plain(source),
            source_locale: sl,
            target_locale: tl,
            prev_context: None,
            next_context: None,
            key_context: None,
            min_score,
            max_results,
            domain: None,
        };
        if let Ok(mut hits) = store.query(&query) {
            combined.append(&mut hits);
        }
    }

    combined.sort_by_key(|a| std::cmp::Reverse(a.score));
    combined.truncate(max_results);

    QueryTmResponse {
        ok: true,
        db_path: db_str,
        source: source.to_string(),
        matches: combined,
        total_units_in_db: total_units,
        error: None,
    }
}

/// Run a live concordance search across a local SQLite TM database.
pub fn concordance_local_tm_impl(
    state: &DesktopState,
    db_path: &str,
    term: &str,
    locale: Option<&str>,
    limit: usize,
) -> ConcordanceResponse {
    let resolved_db = if db_path.trim().is_empty() {
        state.default_tm_db_path()
    } else {
        PathBuf::from(db_path)
    };
    let db_str = resolved_db.display().to_string();

    if term.trim().is_empty() {
        return ConcordanceResponse {
            ok: true,
            db_path: db_str,
            term: term.to_string(),
            units: Vec::new(),
            error: None,
        };
    }

    let loc = match locale
        .filter(|s| !s.trim().is_empty())
        .map(LocaleId::parse)
        .transpose()
    {
        Ok(Some(l)) => l,
        Ok(None) => LocaleId::parse("en").expect("valid en locale"),
        Err(err) => {
            return ConcordanceResponse {
                ok: false,
                db_path: db_str,
                term: term.to_string(),
                units: Vec::new(),
                error: Some(err.to_string()),
            };
        }
    };

    let mut cache = match state.tm_cache.lock() {
        Ok(c) => c,
        Err(err) => {
            return ConcordanceResponse {
                ok: false,
                db_path: db_str,
                term: term.to_string(),
                units: Vec::new(),
                error: Some(format!("TM lock poisoned: {err}")),
            };
        }
    };

    let store = match cache.get(&resolved_db) {
        Some(existing) => existing,
        None => match SqliteTmStore::open(&resolved_db) {
            Ok(opened) => {
                cache.insert(resolved_db.clone(), opened);
                cache.get(&resolved_db).expect("just inserted")
            }
            Err(err) => {
                return ConcordanceResponse {
                    ok: false,
                    db_path: db_str,
                    term: term.to_string(),
                    units: Vec::new(),
                    error: Some(err.to_string()),
                };
            }
        },
    };

    match store.concordance(term, &loc, limit.clamp(1, 100)) {
        Ok(units) => ConcordanceResponse {
            ok: true,
            db_path: db_str,
            term: term.to_string(),
            units,
            error: None,
        },
        Err(err) => ConcordanceResponse {
            ok: false,
            db_path: db_str,
            term: term.to_string(),
            units: Vec::new(),
            error: Some(err.to_string()),
        },
    }
}

/// Analyze full-document Translation Memory leverage against a local SQLite TM database (Pro+).
pub fn analyze_leverage_impl(
    state: &DesktopState,
    doc_json: &str,
    db_path: &str,
    min_score: u8,
) -> LeverageResponse {
    let resolved_db = if db_path.trim().is_empty() {
        state.default_tm_db_path()
    } else {
        PathBuf::from(db_path)
    };
    let db_str = resolved_db.display().to_string();

    let (lic_status, _) = state.resolve_licence();
    if check_feature(lic_status.effective_tier(), Feature::Tm).is_err() {
        return LeverageResponse {
            ok: false,
            db_path: db_str,
            report: None,
            total_units_in_db: 0,
            licence_required: true,
            upgrade_url: Some(UPGRADE_URL.to_string()),
            error: Some(format!(
                "Batch TM leverage analysis requires a Bifolio Pro licence. Activate your offline Ed25519 key or purchase at {UPGRADE_URL}."
            )),
        };
    }

    let doc: Document = match serde_json::from_str(doc_json) {
        Ok(d) => d,
        Err(err) => {
            return LeverageResponse {
                ok: false,
                db_path: db_str,
                report: None,
                total_units_in_db: 0,
                licence_required: false,
                upgrade_url: None,
                error: Some(format!("Invalid Document JSON: {err}")),
            };
        }
    };

    let mut cache = match state.tm_cache.lock() {
        Ok(c) => c,
        Err(err) => {
            return LeverageResponse {
                ok: false,
                db_path: db_str,
                report: None,
                total_units_in_db: 0,
                licence_required: false,
                upgrade_url: None,
                error: Some(format!("TM lock poisoned: {err}")),
            };
        }
    };

    let store = match cache.get(&resolved_db) {
        Some(existing) => existing,
        None => match SqliteTmStore::open(&resolved_db) {
            Ok(opened) => {
                cache.insert(resolved_db.clone(), opened);
                cache.get(&resolved_db).expect("just inserted")
            }
            Err(err) => {
                return LeverageResponse {
                    ok: false,
                    db_path: db_str,
                    report: None,
                    total_units_in_db: 0,
                    licence_required: false,
                    upgrade_url: None,
                    error: Some(err.to_string()),
                };
            }
        },
    };

    let total_units = store.count().unwrap_or(0);
    match store.leverage(&doc, min_score) {
        Ok(report) => LeverageResponse {
            ok: true,
            db_path: db_str,
            report: Some(report),
            total_units_in_db: total_units,
            licence_required: false,
            upgrade_url: None,
            error: None,
        },
        Err(err) => LeverageResponse {
            ok: false,
            db_path: db_str,
            report: None,
            total_units_in_db: total_units,
            licence_required: false,
            upgrade_url: None,
            error: Some(err.to_string()),
        },
    }
}

/// Load and parse a local TBX v3 (or TBX v2) termbase file from disk.
pub fn load_local_tbx_impl(path: &str) -> LoadTbxResponse {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(err) => {
            return LoadTbxResponse {
                ok: false,
                path: path.to_string(),
                name: String::new(),
                source_locale: String::new(),
                entry_count: 0,
                glossary: None,
                glossary_json: None,
                error: Some(format!("Failed to read TBX file '{path}': {err}")),
            };
        }
    };

    let parsed = parse_tbx(&raw).or_else(|_| bifolio_format::parse_tbx_glossary(&raw));
    match parsed {
        Ok(glossary) => {
            let entry_count = glossary.entries.len();
            let name = glossary.name.clone();
            let source_locale = glossary.source_locale.canonical();
            let glossary_json = serde_json::to_string(&glossary).ok();
            LoadTbxResponse {
                ok: true,
                path: path.to_string(),
                name,
                source_locale,
                entry_count,
                glossary: Some(glossary),
                glossary_json,
                error: None,
            }
        }
        Err(err) => LoadTbxResponse {
            ok: false,
            path: path.to_string(),
            name: String::new(),
            source_locale: String::new(),
            entry_count: 0,
            glossary: None,
            glossary_json: None,
            error: Some(format!("Failed to parse TBX '{path}': {err}")),
        },
    }
}

/// Run Bifolio's 44-rule deterministic LQA engine + MQM scoring + SARIF 2.1.0 generation.
pub fn run_native_lqa_impl(doc_json: &str, glossary_json: Option<&str>) -> NativeLqaResponse {
    let checker = DefaultLqaChecker;
    let rule_count = checker.rule_catalog().len();

    let doc: Document = match serde_json::from_str(doc_json) {
        Ok(d) => d,
        Err(err) => {
            return NativeLqaResponse {
                ok: false,
                report: None,
                sarif: None,
                sarif_json: None,
                rule_count,
                glossary_entries: 0,
                error: Some(format!("Invalid Document JSON: {err}")),
            };
        }
    };

    let glossary = match glossary_json.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) if raw.starts_with('<') => match parse_tbx(raw) {
            Ok(g) => Some(g),
            Err(err) => {
                return NativeLqaResponse {
                    ok: false,
                    report: None,
                    sarif: None,
                    sarif_json: None,
                    rule_count,
                    glossary_entries: 0,
                    error: Some(format!("Invalid TBX glossary XML: {err}")),
                };
            }
        },
        Some(raw) => match serde_json::from_str::<Glossary>(raw) {
            Ok(g) => Some(g),
            Err(err) => {
                return NativeLqaResponse {
                    ok: false,
                    report: None,
                    sarif: None,
                    sarif_json: None,
                    rule_count,
                    glossary_entries: 0,
                    error: Some(format!("Invalid Glossary JSON: {err}")),
                };
            }
        },
        None => None,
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
            NativeLqaResponse {
                ok: true,
                report: Some(report),
                sarif: Some(sarif),
                sarif_json,
                rule_count,
                glossary_entries,
                error: None,
            }
        }
        Err(err) => NativeLqaResponse {
            ok: false,
            report: None,
            sarif: None,
            sarif_json: None,
            rule_count,
            glossary_entries,
            error: Some(err.to_string()),
        },
    }
}

/// Parse an ICU MessageFormat 1 or 2 string into AST nodes and extracted placeholders.
pub fn parse_icu_native_impl(msg: &str) -> IcuParseResponse {
    let engine = DefaultIcuEngine;
    let is_mf2 = looks_like_mf2_complex(msg);
    let placeholders = engine.extract_placeholders(msg);
    match engine.parse_icu(msg) {
        Ok(ast) => IcuParseResponse {
            ok: true,
            is_mf2,
            ast,
            placeholders,
            error: None,
        },
        Err(err) => IcuParseResponse {
            ok: false,
            is_mf2,
            ast: Vec::new(),
            placeholders,
            error: Some(err.to_string()),
        },
    }
}

/// Evaluate a CLDR 49 cardinal or ordinal plural category from an exact numeric string.
pub fn eval_plural_native_impl(locale: &str, value: &str, ordinal: bool) -> EvalPluralResponse {
    let loc = match LocaleId::parse(locale) {
        Ok(l) => l,
        Err(err) => {
            return EvalPluralResponse {
                ok: false,
                locale: locale.to_string(),
                value: value.to_string(),
                ordinal,
                category: None,
                required_categories: Vec::new(),
                operands: None,
                error: Some(err.to_string()),
            };
        }
    };

    let engine = DefaultIcuEngine;
    let required_categories = engine.plural_categories(&loc, ordinal);
    let operands = match PluralOperands::parse(value) {
        Ok(op) => op,
        Err(err) => {
            return EvalPluralResponse {
                ok: false,
                locale: loc.canonical(),
                value: value.to_string(),
                ordinal,
                category: None,
                required_categories,
                operands: None,
                error: Some(err.to_string()),
            };
        }
    };

    match engine.plural_category_str(&loc, value, ordinal) {
        Ok(category) => EvalPluralResponse {
            ok: true,
            locale: loc.canonical(),
            value: value.to_string(),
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
        },
        Err(err) => EvalPluralResponse {
            ok: false,
            locale: loc.canonical(),
            value: value.to_string(),
            ordinal,
            category: None,
            required_categories,
            operands: None,
            error: Some(err.to_string()),
        },
    }
}

/// Segment text using Bifolio's LISA SRX 2.0 ruleset for `locale`.
pub fn segment_srx_native_impl(locale: &str, text: &str) -> SegmentSrxResponse {
    let loc = match LocaleId::parse(locale) {
        Ok(l) => l,
        Err(err) => {
            return SegmentSrxResponse {
                ok: false,
                locale: locale.to_string(),
                matched_rules: Vec::new(),
                segments: Vec::new(),
                error: Some(err.to_string()),
            };
        }
    };

    let engine = SrxSegmenter::default_engine();
    let matched_rules = engine
        .matched_rule_names(&loc)
        .into_iter()
        .map(String::from)
        .collect();

    match SrxSegmenter.segment(text, &loc) {
        Ok(res) => SegmentSrxResponse {
            ok: true,
            locale: loc.canonical(),
            matched_rules,
            segments: res.segments,
            error: None,
        },
        Err(err) => SegmentSrxResponse {
            ok: false,
            locale: loc.canonical(),
            matched_rules,
            segments: Vec::new(),
            error: Some(err.to_string()),
        },
    }
}

/// Deterministically pseudo-localize `text` while preserving ICU/printf placeholders and tags.
pub fn pseudo_localize_native_impl(text: &str, mode: &str) -> PseudoLocalizeResponse {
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
        Ok(res) => PseudoLocalizeResponse {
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
        },
        Err(err) => PseudoLocalizeResponse {
            ok: false,
            mode: normalized,
            original: text.to_string(),
            transformed: String::new(),
            expansion_actual: 0.0,
            preserved_placeholders: Vec::new(),
            error: Some(err.to_string()),
        },
    }
}

/// Export a printable HTML, lossless TSV, or lossless CSV bilingual review pack to disk (Pro+).
pub fn export_review_pack_impl(
    state: &DesktopState,
    doc_json: &str,
    out_path: &str,
    format: &str,
    reviewer_name: Option<&str>,
) -> ExportReviewPackResponse {
    let normalized = format.trim().to_ascii_lowercase();
    let (lic_status, _) = state.resolve_licence();
    if lic_status.effective_tier() < LicenceTier::Pro {
        return ExportReviewPackResponse {
            ok: false,
            out_path: out_path.to_string(),
            format: normalized,
            bytes_written: 0,
            segment_count: 0,
            licence_required: true,
            upgrade_url: Some(UPGRADE_URL.to_string()),
            error: Some(format!(
                "Exporting HTML/TSV/CSV review packs requires a Bifolio Pro licence. Activate an offline Ed25519 key or purchase at {UPGRADE_URL}."
            )),
        };
    }

    let doc: Document = match serde_json::from_str(doc_json) {
        Ok(d) => d,
        Err(err) => {
            return ExportReviewPackResponse {
                ok: false,
                out_path: out_path.to_string(),
                format: normalized,
                bytes_written: 0,
                segment_count: 0,
                licence_required: false,
                upgrade_url: None,
                error: Some(format!("Invalid Document JSON: {err}")),
            };
        }
    };

    let options = ReviewPackOptions {
        title: format!("Bifolio Review Pack — {}", doc.id),
        reviewer_name: reviewer_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
        ..ReviewPackOptions::default()
    };

    let rendered = match normalized.as_str() {
        "html" => export_html_review_pack(&doc, None, &options),
        "tsv" => export_tsv(&doc, &options),
        "csv" => export_csv(&doc, &options),
        other => {
            return ExportReviewPackResponse {
                ok: false,
                out_path: out_path.to_string(),
                format: other.to_string(),
                bytes_written: 0,
                segment_count: 0,
                licence_required: false,
                upgrade_url: None,
                error: Some(format!(
                    "Unsupported review pack format '{other}' (expected html, tsv, or csv)"
                )),
            };
        }
    };

    let path_ref = Path::new(out_path);
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = fs::create_dir_all(parent)
    {
        return ExportReviewPackResponse {
            ok: false,
            out_path: out_path.to_string(),
            format: normalized,
            bytes_written: 0,
            segment_count: 0,
            licence_required: false,
            upgrade_url: None,
            error: Some(format!("Failed to create output directory: {err}")),
        };
    }

    match fs::write(path_ref, rendered.as_bytes()) {
        Ok(()) => ExportReviewPackResponse {
            ok: true,
            out_path: out_path.to_string(),
            format: normalized,
            bytes_written: rendered.len(),
            segment_count: doc.total_segments(),
            licence_required: false,
            upgrade_url: None,
            error: None,
        },
        Err(err) => ExportReviewPackResponse {
            ok: false,
            out_path: out_path.to_string(),
            format: normalized,
            bytes_written: 0,
            segment_count: 0,
            licence_required: false,
            upgrade_url: None,
            error: Some(format!("Failed to write review pack '{out_path}': {err}")),
        },
    }
}

/// Inspect active offline Ed25519 licence status.
pub fn get_licence_status_impl(state: &DesktopState) -> LicenceStatusResponse {
    let (status, source) = state.resolve_licence();
    build_licence_response(status, source, state.licence_file_path())
}

/// Verify an Ed25519 licence token offline and persist it to `~/.config/bifolio/licence.key`.
pub fn activate_licence_key_impl(state: &DesktopState, key: &str) -> LicenceStatusResponse {
    let trimmed = key.trim();
    let verifier = Ed25519LicenceVerifier::from_env().unwrap_or_default();
    let now = Utc::now().to_rfc3339();
    let status = verifier.verify(trimmed, &now);
    let file_path = state.licence_file_path();

    if status.effective_tier() < LicenceTier::Pro {
        let mut resp = build_licence_response(status, None, file_path);
        resp.ok = false;
        return resp;
    }

    let Some(path) = file_path.clone() else {
        return LicenceStatusResponse {
            ok: false,
            status_kind: "storage_error".to_string(),
            tier: LicenceTier::Free,
            active: false,
            source: None,
            licence_file_path: None,
            claims: None,
            grace_days_remaining: None,
            free_segment_limit: LicenceTier::FREE_MAX_SEGMENTS,
            upgrade_url: UPGRADE_URL.to_string(),
            message: "Unable to resolve user config directory for saving licence.key.".to_string(),
        };
    };

    if let Err(err) = write_licence_file_secure(&path, trimmed) {
        return LicenceStatusResponse {
            ok: false,
            status_kind: "storage_error".to_string(),
            tier: LicenceTier::Free,
            active: false,
            source: None,
            licence_file_path: Some(path.display().to_string()),
            claims: None,
            grace_days_remaining: None,
            free_segment_limit: LicenceTier::FREE_MAX_SEGMENTS,
            upgrade_url: UPGRADE_URL.to_string(),
            message: format!("Failed to save licence key to '{}': {err}", path.display()),
        };
    }

    build_licence_response(
        status,
        Some(LicenceSource::ConfigFile(path.clone())),
        Some(path),
    )
}

/// Save arbitrary UTF-8 text (such as a SARIF 2.1.0 report) to disk.
pub fn save_text_file_impl(path: &str, content: &str) -> SaveTextResponse {
    let p = Path::new(path);
    if let Some(parent) = p.parent()
        && !parent.as_os_str().is_empty()
        && let Err(err) = fs::create_dir_all(parent)
    {
        return SaveTextResponse {
            ok: false,
            path: path.to_string(),
            bytes_written: 0,
            error: Some(format!("Failed to create parent directory: {err}")),
        };
    }
    match fs::write(p, content.as_bytes()) {
        Ok(()) => SaveTextResponse {
            ok: true,
            path: path.to_string(),
            bytes_written: content.len(),
            error: None,
        },
        Err(err) => SaveTextResponse {
            ok: false,
            path: path.to_string(),
            bytes_written: 0,
            error: Some(format!("Failed to write '{path}': {err}")),
        },
    }
}

// ===========================================================================
// Tauri Command Wrappers
// ===========================================================================

#[tauri::command]
pub fn open_local_file(state: State<'_, DesktopState>, path: String) -> OpenFileResponse {
    open_local_file_impl(&state, &path)
}

#[tauri::command]
pub fn save_local_file(
    doc_json: String,
    path: String,
    format_override: Option<String>,
) -> SaveFileResponse {
    save_local_file_impl(&doc_json, &path, format_override.as_deref())
}

#[tauri::command]
pub fn import_local_tmx(
    state: State<'_, DesktopState>,
    tmx_path: String,
    db_path: Option<String>,
) -> ImportTmxResponse {
    import_local_tmx_impl(&state, &tmx_path, db_path.as_deref())
}

#[tauri::command]
pub fn query_local_tm(
    state: State<'_, DesktopState>,
    db_path: String,
    source: String,
    min_score: u8,
    limit: usize,
    source_locale: Option<String>,
    target_locale: Option<String>,
) -> QueryTmResponse {
    query_local_tm_impl(
        &state,
        &db_path,
        &source,
        min_score,
        limit,
        source_locale.as_deref(),
        target_locale.as_deref(),
    )
}

#[tauri::command]
pub fn concordance_local_tm(
    state: State<'_, DesktopState>,
    db_path: String,
    term: String,
    locale: Option<String>,
    limit: usize,
) -> ConcordanceResponse {
    concordance_local_tm_impl(&state, &db_path, &term, locale.as_deref(), limit)
}

#[tauri::command]
pub fn analyze_leverage(
    state: State<'_, DesktopState>,
    doc_json: String,
    db_path: String,
    min_score: Option<u8>,
) -> LeverageResponse {
    analyze_leverage_impl(&state, &doc_json, &db_path, min_score.unwrap_or(50))
}

#[tauri::command]
pub fn load_local_tbx(path: String) -> LoadTbxResponse {
    load_local_tbx_impl(&path)
}

#[tauri::command]
pub fn run_native_lqa(doc_json: String, glossary_json: Option<String>) -> NativeLqaResponse {
    run_native_lqa_impl(&doc_json, glossary_json.as_deref())
}

#[tauri::command]
pub fn parse_icu_native(msg: String) -> IcuParseResponse {
    parse_icu_native_impl(&msg)
}

#[tauri::command]
pub fn eval_plural_native(locale: String, value: String, ordinal: bool) -> EvalPluralResponse {
    eval_plural_native_impl(&locale, &value, ordinal)
}

#[tauri::command]
pub fn segment_srx_native(locale: String, text: String) -> SegmentSrxResponse {
    segment_srx_native_impl(&locale, &text)
}

#[tauri::command]
pub fn pseudo_localize_native(text: String, mode: String) -> PseudoLocalizeResponse {
    pseudo_localize_native_impl(&text, &mode)
}

#[tauri::command]
pub fn export_review_pack(
    state: State<'_, DesktopState>,
    doc_json: String,
    out_path: String,
    format: String,
    reviewer_name: Option<String>,
) -> ExportReviewPackResponse {
    export_review_pack_impl(
        &state,
        &doc_json,
        &out_path,
        &format,
        reviewer_name.as_deref(),
    )
}

#[tauri::command]
pub fn save_text_file(path: String, content: String) -> SaveTextResponse {
    save_text_file_impl(&path, &content)
}

#[tauri::command]
pub fn get_licence_status(state: State<'_, DesktopState>) -> LicenceStatusResponse {
    get_licence_status_impl(&state)
}

#[tauri::command]
pub fn activate_licence_key(state: State<'_, DesktopState>, key: String) -> LicenceStatusResponse {
    activate_licence_key_impl(&state, &key)
}

#[tauri::command]
pub fn get_startup_file(state: State<'_, DesktopState>) -> Option<String> {
    state.startup_file()
}

#[tauri::command]
pub fn get_default_tm_db_path(state: State<'_, DesktopState>) -> String {
    state.default_tm_db_path().display().to_string()
}

// ===========================================================================
// Comprehensive Unit & Integration Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use bifolio_core::{LicenceClaims, LicenceTier};
    use bifolio_licence::{DEV_KEY_ID, default_features_for_tier, sign_licence};
    use ed25519_dalek::SigningKey;
    use std::process::Command;

    fn make_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bifolio_desktop_test_{label}_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn sign_dev_licence(tier: LicenceTier) -> String {
        let signing = SigningKey::from_bytes(&[0u8; 32]);
        let claims = LicenceClaims {
            licence_id: "BFL-2026-000101".to_string(),
            tier,
            holder_email: "lead@example.com".to_string(),
            holder_org: Some("Bifolio QA".to_string()),
            seats: tier.default_seats(),
            issued_at: "2025-01-01T00:00:00Z".to_string(),
            expires_at: "2030-01-01T00:00:00Z".to_string(),
            features: default_features_for_tier(tier),
            key_id: DEV_KEY_ID.to_string(),
        };
        sign_licence(&claims, &signing).expect("sign dev licence")
    }

    #[test]
    fn open_and_losslessly_save_xliff21_with_xmllint() {
        let dir = make_temp_dir("xliff21");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let in_path = dir.join("release.xlf");
        let out_path = dir.join("release.out.xlf");

        let xliff = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="de-DE">
  <file id="f1" original="ui.ftl">
    <unit id="u1">
      <segment id="s1">
        <source>Save {count} files to disk.</source>
        <target>Speichere {count} Dateien auf Datenträger.</target>
      </segment>
    </unit>
  </file>
</xliff>"#;
        fs::write(&in_path, xliff).unwrap();

        let opened = open_local_file_impl(&state, in_path.to_str().unwrap());
        assert!(opened.ok, "open failed: {:?}", opened.error);
        assert_eq!(opened.format, Some(SourceFormat::Xliff21));
        assert_eq!(opened.total_segments, 1);

        let mut doc = opened.document.unwrap();
        doc.files[0].units[0].segments[0].target =
            Some(RichText::plain("{count} Dateien lokal speichern."));
        let doc_json = serde_json::to_string(&doc).unwrap();

        let saved = save_local_file_impl(&doc_json, out_path.to_str().unwrap(), None);
        assert!(saved.ok, "save failed: {:?}", saved.error);
        assert_eq!(saved.format, Some(SourceFormat::Xliff21));
        assert!(saved.bytes_written > 100);

        let out_xml = fs::read_to_string(&out_path).unwrap();
        assert!(out_xml.contains("{count} Dateien lokal speichern."));

        if let Ok(output) = Command::new("xmllint")
            .arg("--noout")
            .arg(&out_path)
            .output()
        {
            assert!(
                output.status.success(),
                "xmllint rejected emitted XLIFF: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_and_losslessly_save_gettext_po_with_msgfmt() {
        let dir = make_temp_dir("gettext_po");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let in_path = dir.join("messages.po");
        let out_path = dir.join("messages.out.po");
        let mo_path = dir.join("messages.out.mo");

        let po = r#"msgid ""
msgstr ""
"Project-Id-Version: Bifolio Desktop 0.3\n"
"Language: de\n"
"MIME-Version: 1.0\n"
"Content-Type: text/plain; charset=UTF-8\n"
"Content-Transfer-Encoding: 8bit\n"

#: src/app.rs:14
msgid "Open localization file"
msgstr "Lokalisierungsdatei öffnen"

#: src/app.rs:28
msgid "Export review pack"
msgstr "Prüfpaket exportieren"
"#;
        fs::write(&in_path, po).unwrap();

        let opened = open_local_file_impl(&state, in_path.to_str().unwrap());
        assert!(opened.ok, "open PO failed: {:?}", opened.error);
        assert_eq!(opened.format, Some(SourceFormat::GettextPo));
        assert_eq!(opened.total_segments, 2);

        let doc_json = serde_json::to_string(&opened.document.unwrap()).unwrap();
        let saved = save_local_file_impl(&doc_json, out_path.to_str().unwrap(), None);
        assert!(saved.ok, "save PO failed: {:?}", saved.error);

        if let Ok(output) = Command::new("msgfmt")
            .arg("--check")
            .arg("-o")
            .arg(&mo_path)
            .arg(&out_path)
            .output()
        {
            assert!(
                output.status.success(),
                "msgfmt rejected emitted PO: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_and_save_fluent_ftl_file() {
        let dir = make_temp_dir("fluent_ftl");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let in_path = dir.join("workbench.ftl");
        let out_path = dir.join("workbench.out.ftl");

        let ftl = "-brand-name = Bifolio\nopen-btn = Open local file\nsave-count = Saved { $count } segments\n";
        fs::write(&in_path, ftl).unwrap();

        let opened = open_local_file_impl(&state, in_path.to_str().unwrap());
        assert!(opened.ok, "open FTL failed: {:?}", opened.error);
        assert_eq!(opened.format, Some(SourceFormat::FluentFtl));
        assert!(opened.total_segments >= 2);

        let doc_json = serde_json::to_string(&opened.document.unwrap()).unwrap();
        let saved = save_local_file_impl(&doc_json, out_path.to_str().unwrap(), None);
        assert!(saved.ok, "save FTL failed: {:?}", saved.error);
        let emitted = fs::read_to_string(&out_path).unwrap();
        assert!(emitted.contains("open-btn"));
        assert!(emitted.contains("save-count"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_and_roundtrip_trados_sdlxliff() {
        let dir = make_temp_dir("sdlxliff");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let in_path = dir.join("trados.sdlxliff");
        let out_path = dir.join("trados.out.sdlxliff");

        let sdlxliff = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2" sdl:version="1.0">
  <file original="manual.docx" source-language="en-US" target-language="de-DE" datatype="x-sdlfilterframework2">
    <body>
      <trans-unit id="tu-1">
        <source><mrk mtype="seg" mid="1">Verify offline licence key</mrk></source>
        <seg-source><mrk mtype="seg" mid="1">Verify offline licence key</mrk></seg-source>
        <target><mrk mtype="seg" mid="1">Offline-Lizenzschlüssel prüfen</mrk></target>
        <sdl:seg-defs>
          <sdl:seg id="1" conf="Translated" origin="tm" percent="92"/>
        </sdl:seg-defs>
      </trans-unit>
    </body>
  </file>
</xliff>"#;
        fs::write(&in_path, sdlxliff).unwrap();

        let opened = open_local_file_impl(&state, in_path.to_str().unwrap());
        assert!(opened.ok, "open SDLXLIFF failed: {:?}", opened.error);
        assert_eq!(opened.format, Some(SourceFormat::SdlXliff));
        assert_eq!(opened.total_segments, 1);

        let doc = opened.document.unwrap();
        assert_eq!(doc.files[0].units[0].segments[0].match_score, Some(92));

        let doc_json = serde_json::to_string(&doc).unwrap();
        let saved = save_local_file_impl(&doc_json, out_path.to_str().unwrap(), None);
        assert!(saved.ok, "save SDLXLIFF failed: {:?}", saved.error);
        let out_xml = fs::read_to_string(&out_path).unwrap();
        assert!(out_xml.contains("sdl:seg-defs"));
        assert!(out_xml.contains("Offline-Lizenzschlüssel prüfen"));

        if let Ok(output) = Command::new("xmllint")
            .arg("--noout")
            .arg(&out_path)
            .output()
        {
            assert!(
                output.status.success(),
                "xmllint rejected emitted SDLXLIFF: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn free_tier_caps_at_500_segments_and_pro_licence_unlocks_all() {
        let dir = make_temp_dir("licence_cap");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let large_ftl = dir.join("large.ftl");

        let mut content = String::new();
        for i in 0..540 {
            content.push_str(&format!("seg-{i} = Translation segment number {i}\n"));
        }
        fs::write(&large_ftl, &content).unwrap();

        // Free tier: cleanly capped at 500 segments with upgrade_url
        let free_open = open_local_file_impl(&state, large_ftl.to_str().unwrap());
        assert!(free_open.ok);
        assert_eq!(free_open.total_segments, 540);
        assert_eq!(free_open.returned_segments, 500);
        assert!(free_open.truncated_free_tier);
        assert!(free_open.licence_required);
        assert_eq!(free_open.upgrade_url.as_deref(), Some(UPGRADE_URL));

        // Activate valid Ed25519 Pro licence
        let pro_key = sign_dev_licence(LicenceTier::Pro);
        let activated = activate_licence_key_impl(&state, &pro_key);
        assert!(activated.ok, "activation failed: {}", activated.message);
        assert_eq!(activated.tier, LicenceTier::Pro);
        assert!(activated.active);
        assert!(dir.join("licence.key").is_file());

        // Re-open: all 540 segments loaded without truncation
        let pro_open = open_local_file_impl(&state, large_ftl.to_str().unwrap());
        assert!(pro_open.ok);
        assert_eq!(pro_open.total_segments, 540);
        assert_eq!(pro_open.returned_segments, 540);
        assert!(!pro_open.truncated_free_tier);
        assert!(!pro_open.licence_required);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tampered_licence_key_rejected_and_not_persisted() {
        let dir = make_temp_dir("tampered_licence");
        let lic_path = dir.join("licence.key");
        let state = DesktopState::for_test(lic_path.clone(), None);

        let valid = sign_dev_licence(LicenceTier::Pro);
        let tampered = format!("{valid}X");
        let resp = activate_licence_key_impl(&state, &tampered);
        assert!(!resp.ok);
        assert!(!resp.active);
        assert_eq!(resp.tier, LicenceTier::Free);
        assert!(
            !lic_path.exists(),
            "tampered licence must never be written to disk"
        );

        let status = get_licence_status_impl(&state);
        assert_eq!(status.tier, LicenceTier::Free);
        assert_eq!(status.status_kind, "missing");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_sqlite_tmx_import_fuzzy_query_concordance_and_leverage() {
        let dir = make_temp_dir("sqlite_tm");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let tmx_path = dir.join("memory.tmx");
        let db_path = dir.join("memory.sqlite");
        let xlf_path = dir.join("doc.xlf");

        let tmx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4">
  <header creationtool="Bifolio" creationtoolversion="0.3" segtype="sentence" o-tmf="Bifolio" adminlang="en-US" srclang="en-US" datatype="PlainText"/>
  <body>
    <tu tuid="tu-1">
      <tuv xml:lang="en-US"><seg>Open workspace settings</seg></tuv>
      <tuv xml:lang="de-DE"><seg>Arbeitsbereich-Einstellungen öffnen</seg></tuv>
    </tu>
    <tu tuid="tu-2">
      <tuv xml:lang="en-US"><seg>Export localization archive for {count} files</seg></tuv>
      <tuv xml:lang="de-DE"><seg>Lokalisierungsarchiv für {count} Dateien exportieren</seg></tuv>
    </tu>
  </body>
</tmx>"#;
        fs::write(&tmx_path, tmx).unwrap();

        let imported = import_local_tmx_impl(&state, tmx_path.to_str().unwrap(), db_path.to_str());
        assert!(imported.ok, "import failed: {:?}", imported.error);
        assert_eq!(imported.imported_units, 2);
        assert_eq!(imported.total_units_in_db, 2);

        // Fuzzy query against persistent SQLite store
        let queried = query_local_tm_impl(
            &state,
            db_path.to_str().unwrap(),
            "Open workspace preferences",
            55,
            5,
            Some("en-US"),
            Some("de-DE"),
        );
        assert!(queried.ok, "query failed: {:?}", queried.error);
        assert!(!queried.matches.is_empty(), "expected fuzzy match");
        assert!(queried.matches[0].score >= 55);
        assert_eq!(
            queried.matches[0].target.plain_text(),
            "Arbeitsbereich-Einstellungen öffnen"
        );

        // Concordance search
        let conc = concordance_local_tm_impl(
            &state,
            db_path.to_str().unwrap(),
            "workspace",
            Some("en-US"),
            10,
        );
        assert!(conc.ok);
        assert_eq!(conc.units.len(), 1);

        // Leverage gated on Free tier, unlocked on Pro tier
        let xlf = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="de-DE">
  <file id="f1" original="ui.ftl">
    <unit id="u1"><segment id="s1"><source>Open workspace settings</source><target></target></segment></unit>
    <unit id="u2"><segment id="s2"><source>Brand new unique copy</source><target></target></segment></unit>
  </file>
</xliff>"#;
        fs::write(&xlf_path, xlf).unwrap();
        let doc = open_local_file_impl(&state, xlf_path.to_str().unwrap())
            .document
            .unwrap();
        let doc_json = serde_json::to_string(&doc).unwrap();

        let free_lev = analyze_leverage_impl(&state, &doc_json, db_path.to_str().unwrap(), 50);
        assert!(!free_lev.ok);
        assert!(free_lev.licence_required);

        activate_licence_key_impl(&state, &sign_dev_licence(LicenceTier::Pro));
        let pro_lev = analyze_leverage_impl(&state, &doc_json, db_path.to_str().unwrap(), 50);
        assert!(pro_lev.ok, "leverage failed: {:?}", pro_lev.error);
        let report = pro_lev.report.unwrap();
        assert_eq!(report.total.segments, 2);
        assert!(report.estimated_savings_pct > 0.0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tbx_load_and_44_rule_lqa_with_sarif_export() {
        let dir = make_temp_dir("tbx_lqa");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let xlf_path = dir.join("lqa.xlf");
        let tbx_path = dir.join("terms.tbx");

        let xlf = r#"<?xml version="1.0" encoding="UTF-8"?>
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
        let tbx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tbx type="TBX-Basic" style="dca" xml:lang="en" xmlns="urn:iso:std:iso:30042:ed-2">
  <tbxHeader><fileDesc><titleStmt><title>Bifolio Termbase</title></titleStmt></fileDesc></tbxHeader>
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
        fs::write(&xlf_path, xlf).unwrap();
        fs::write(&tbx_path, tbx).unwrap();

        let loaded_tbx = load_local_tbx_impl(tbx_path.to_str().unwrap());
        assert!(loaded_tbx.ok, "TBX load failed: {:?}", loaded_tbx.error);
        assert_eq!(loaded_tbx.entry_count, 1);

        let doc = open_local_file_impl(&state, xlf_path.to_str().unwrap())
            .document
            .unwrap();
        let doc_json = serde_json::to_string(&doc).unwrap();

        let lqa = run_native_lqa_impl(&doc_json, loaded_tbx.glossary_json.as_deref());
        assert!(lqa.ok, "LQA failed: {:?}", lqa.error);
        assert!(
            lqa.rule_count >= 44,
            "expected >= 44 rules, got {}",
            lqa.rule_count
        );
        assert_eq!(lqa.glossary_entries, 1);

        let report = lqa.report.unwrap();
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.rule_id.as_str() == "LQA-TERM-002")
        );
        assert!(report.issues.iter().any(|i| {
            i.rule_id.as_str() == "LQA-ICU-003" || i.rule_id.as_str().starts_with("LQA-PH-")
        }));
        assert!(lqa.sarif_json.unwrap().contains("sarif-2.1.0"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_html_tsv_and_csv_review_packs_gated_by_pro_licence() {
        let dir = make_temp_dir("review_pack");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let xlf_path = dir.join("review.xlf");
        let html_out = dir.join("pack.html");
        let tsv_out = dir.join("pack.tsv");
        let csv_out = dir.join("pack.csv");

        let xlf = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="fr-FR">
  <file id="f1" original="app.ftl">
    <unit id="u1">
      <segment id="s1">
        <source>Publish release</source>
        <target>Publier la version</target>
      </segment>
    </unit>
  </file>
</xliff>"#;
        fs::write(&xlf_path, xlf).unwrap();
        let doc_json = serde_json::to_string(
            &open_local_file_impl(&state, xlf_path.to_str().unwrap())
                .document
                .unwrap(),
        )
        .unwrap();

        // Free tier blocked cleanly
        let free_res =
            export_review_pack_impl(&state, &doc_json, html_out.to_str().unwrap(), "html", None);
        assert!(!free_res.ok);
        assert!(free_res.licence_required);

        // Activate Pro licence -> HTML, TSV, CSV all succeed
        activate_licence_key_impl(&state, &sign_dev_licence(LicenceTier::Pro));

        let html_res = export_review_pack_impl(
            &state,
            &doc_json,
            html_out.to_str().unwrap(),
            "html",
            Some("Clara"),
        );
        assert!(html_res.ok, "html export failed: {:?}", html_res.error);
        let html = fs::read_to_string(&html_out).unwrap();
        assert!(html.contains("<html") && html.contains("Publier la version"));

        let tsv_res =
            export_review_pack_impl(&state, &doc_json, tsv_out.to_str().unwrap(), "tsv", None);
        assert!(tsv_res.ok);
        let tsv = fs::read_to_string(&tsv_out).unwrap();
        assert!(
            tsv.contains("source\ttarget") && tsv.contains("Publish release\tPublier la version")
        );

        let csv_res =
            export_review_pack_impl(&state, &doc_json, csv_out.to_str().unwrap(), "csv", None);
        assert!(csv_res.ok);
        let csv = fs::read_to_string(&csv_out).unwrap();
        assert!(csv.contains("Publish release") && csv.contains("Publier la version"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn icu_parse_and_cldr49_plural_eval_native() {
        let icu = parse_icu_native_impl(
            "{count, plural, one {# file remaining} other {# files remaining}}",
        );
        assert!(icu.ok);
        assert!(!icu.ast.is_empty());
        assert!(!icu.placeholders.is_empty());

        // Polish cardinal plural for 2 -> Few
        let pl = eval_plural_native_impl("pl", "2", false);
        assert!(pl.ok);
        assert_eq!(pl.category, Some(PluralCategory::Few));
        assert!(pl.operands.is_some());

        // English ordinal plural for 2 -> Two (2nd)
        let en_ord = eval_plural_native_impl("en", "2", true);
        assert!(en_ord.ok);
        assert_eq!(en_ord.category, Some(PluralCategory::Two));
    }

    #[test]
    fn srx_segmentation_and_pseudo_localization_native() {
        let srx = segment_srx_native_impl(
            "en-US",
            "Dr. Smith shipped v0.3.0 today. Every segment verified cleanly.",
        );
        assert!(srx.ok);
        assert_eq!(srx.segments.len(), 2);

        let pseudo = pseudo_localize_native_impl("Save {count} files to %s", "expanded");
        assert!(pseudo.ok);
        assert!(pseudo.transformed.contains("{count}"));
        assert!(pseudo.transformed.contains("%s"));
        assert!(pseudo.expansion_actual > 1.0);
    }

    #[test]
    fn startup_file_and_text_file_save_roundtrip() {
        let dir = make_temp_dir("startup_text");
        let state = DesktopState::for_test(
            dir.join("licence.key"),
            Some("/tmp/sample.sdlxliff".to_string()),
        );
        assert_eq!(
            state.startup_file().as_deref(),
            Some("/tmp/sample.sdlxliff")
        );
        state.set_startup_file("/tmp/opened.xlf".to_string());
        assert_eq!(state.startup_file().as_deref(), Some("/tmp/opened.xlf"));

        let sarif_path = dir.join("out.sarif.json");
        let saved = save_text_file_impl(sarif_path.to_str().unwrap(), r#"{"version":"2.1.0"}"#);
        assert!(saved.ok);
        assert_eq!(
            fs::read_to_string(&sarif_path).unwrap(),
            r#"{"version":"2.1.0"}"#
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_local_file_handles_missing_path_cleanly() {
        let dir = make_temp_dir("missing_file");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let res = open_local_file_impl(&state, dir.join("nonexistent.xlf").to_str().unwrap());
        assert!(!res.ok);
        assert!(res.error.unwrap().contains("Failed to read file"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_and_roundtrip_memoq_mqxliff() {
        let dir = make_temp_dir("mqxliff");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let in_path = dir.join("memoq.mqxliff");
        let out_path = dir.join("memoq.out.mqxliff");

        let mqxliff = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:mq="MQXliff">
  <file original="guide.html" source-language="en-US" target-language="fr-FR" datatype="x-memoq">
    <body>
      <trans-unit id="1" mq:status="ManuallyConfirmed" mq:percent="95" mq:locked="false">
        <source>Download signed installer</source>
        <target>Télécharger le programme d'installation signé</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;
        fs::write(&in_path, mqxliff).unwrap();

        let opened = open_local_file_impl(&state, in_path.to_str().unwrap());
        assert!(opened.ok, "open MQXLIFF failed: {:?}", opened.error);
        assert_eq!(opened.format, Some(SourceFormat::MqXliff));
        assert_eq!(opened.total_segments, 1);

        let doc_json = serde_json::to_string(&opened.document.unwrap()).unwrap();
        let saved = save_local_file_impl(&doc_json, out_path.to_str().unwrap(), None);
        assert!(saved.ok, "save MQXLIFF failed: {:?}", saved.error);
        let reopened = open_local_file_impl(&state, out_path.to_str().unwrap());
        assert!(reopened.ok, "reopen MQXLIFF failed: {:?}", reopened.error);
        assert_eq!(
            reopened.document.unwrap().files[0].units[0].segments[0]
                .target
                .as_ref()
                .unwrap()
                .plain_text(),
            "Télécharger le programme d'installation signé"
        );
        if let Ok(output) = Command::new("xmllint")
            .arg("--noout")
            .arg(&out_path)
            .output()
        {
            assert!(
                output.status.success(),
                "xmllint rejected emitted MQXLIFF: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn query_local_tm_auto_discovers_locales_when_omitted() {
        let dir = make_temp_dir("tm_autoloc");
        let state = DesktopState::for_test(dir.join("licence.key"), None);
        let tmx_path = dir.join("auto.tmx");
        let db_path = dir.join("auto.sqlite");

        let tmx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4">
  <header creationtool="Bifolio" creationtoolversion="0.3" segtype="sentence" o-tmf="Bifolio" adminlang="en-US" srclang="en-US" datatype="PlainText"/>
  <body>
    <tu tuid="tu-auto">
      <tuv xml:lang="en-US"><seg>Confirm segment and advance</seg></tuv>
      <tuv xml:lang="es-ES"><seg>Confirmar segmento y avanzar</seg></tuv>
    </tu>
  </body>
</tmx>"#;
        fs::write(&tmx_path, tmx).unwrap();
        let imported = import_local_tmx_impl(&state, tmx_path.to_str().unwrap(), db_path.to_str());
        assert!(imported.ok);

        let queried = query_local_tm_impl(
            &state,
            db_path.to_str().unwrap(),
            "Confirm segment and advance",
            70,
            5,
            None,
            None,
        );
        assert!(queried.ok);
        assert_eq!(queried.matches.len(), 1);
        assert_eq!(queried.matches[0].score, 100);
        assert_eq!(
            queried.matches[0].target.plain_text(),
            "Confirmar segmento y avanzar"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_multiple_structured_formats_android_apple_json_yaml() {
        let dir = make_temp_dir("multi_fmt");
        let state = DesktopState::for_test(dir.join("licence.key"), None);

        let android = dir.join("strings.xml");
        fs::write(
            &android,
            r#"<?xml version="1.0" encoding="utf-8"?><resources><string name="app_name">Bifolio</string></resources>"#,
        )
        .unwrap();
        let a_res = open_local_file_impl(&state, android.to_str().unwrap());
        assert!(a_res.ok, "android xml failed: {:?}", a_res.error);
        assert_eq!(a_res.format, Some(SourceFormat::AndroidXml));

        let apple = dir.join("Localizable.strings");
        fs::write(&apple, "\"open_doc\" = \"Open Document\";\n").unwrap();
        let s_res = open_local_file_impl(&state, apple.to_str().unwrap());
        assert!(s_res.ok, "apple strings failed: {:?}", s_res.error);
        assert_eq!(s_res.format, Some(SourceFormat::AppleStrings));

        let json = dir.join("en.json");
        fs::write(&json, r#"{"nav":{"open":"Open","save":"Save"}}"#).unwrap();
        let j_res = open_local_file_impl(&state, json.to_str().unwrap());
        assert!(j_res.ok, "json failed: {:?}", j_res.error);
        assert_eq!(j_res.format, Some(SourceFormat::JsonNested));

        let yaml = dir.join("en.yaml");
        fs::write(&yaml, "toolbar:\n  export: Export Review Pack\n").unwrap();
        let y_res = open_local_file_impl(&state, yaml.to_str().unwrap());
        assert!(y_res.ok, "yaml failed: {:?}", y_res.error);
        assert_eq!(y_res.format, Some(SourceFormat::Yaml));

        let _ = fs::remove_dir_all(&dir);
    }
}
