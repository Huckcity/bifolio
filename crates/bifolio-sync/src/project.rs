//! Project manifest (`bifolio.toml`) parser, validator, serializer, glob matcher,
//! and multi-locale sync planner with CI gate policy evaluation.

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::{
    BifolioError, Document, LocaleId, LqaConfig, LqaRuleId, LqaSeverity, Result, RichText, Segment,
    SegmentState, SourceFormat,
};
use serde::{Deserialize, Serialize};

use crate::diff::count_words;

/// Predefined LQA strictness profile in `bifolio.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LqaProfile {
    Relaxed,
    #[default]
    Standard,
    Strict,
}

impl LqaProfile {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Relaxed => "relaxed",
            Self::Standard => "standard",
            Self::Strict => "strict",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "relaxed" => Some(Self::Relaxed),
            "standard" | "default" => Some(Self::Standard),
            "strict" => Some(Self::Strict),
            _ => None,
        }
    }
}

/// Top-level `[project]` section of `bifolio.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSection {
    pub name: String,
    pub source_locale: LocaleId,
    pub target_locales: Vec<LocaleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Single `[[files]]` mapping entry describing source globs and target output templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMapping {
    /// Glob matching source localization files (e.g. `locales/en/**/*.json`).
    pub source: String,
    /// Target path template using `{locale}`, `{language}`, `{filename}`, `{stem}`, `{ext}`.
    pub target: String,
    /// Optional explicit format override (otherwise inferred from path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<SourceFormat>,
    /// Glob patterns to exclude from matching.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore: Vec<String>,
    /// If true, only export segments that are `Reviewed`, `Final`, or `SignedOff`.
    #[serde(default)]
    pub export_only_approved: bool,
}

/// `[tm]` Translation Memory configuration section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TmSection {
    #[serde(default)]
    pub paths: Vec<String>,
    pub min_match_score: u8,
    pub auto_pretranslate: bool,
    pub leverage_threshold: u8,
}

impl Default for TmSection {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            min_match_score: 75,
            auto_pretranslate: true,
            leverage_threshold: 95,
        }
    }
}

/// `[glossary]` terminology configuration section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossarySection {
    #[serde(default)]
    pub paths: Vec<String>,
    pub enforce_terminology: bool,
    pub case_sensitive: bool,
}

impl Default for GlossarySection {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            enforce_terminology: true,
            case_sensitive: false,
        }
    }
}

/// `[lqa]` quality profile and threshold configuration section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LqaProfileSection {
    pub profile: LqaProfile,
    pub mqm_pass_threshold: f32,
    pub fail_on_severity: LqaSeverity,
    pub max_expansion_ratio: f32,
    #[serde(default)]
    pub disabled_rules: Vec<String>,
    pub check_glossary: bool,
    pub check_consistency: bool,
}

impl Default for LqaProfileSection {
    fn default() -> Self {
        Self {
            profile: LqaProfile::Standard,
            mqm_pass_threshold: 95.0,
            fail_on_severity: LqaSeverity::Error,
            max_expansion_ratio: 2.0,
            disabled_rules: Vec::new(),
            check_glossary: true,
            check_consistency: true,
        }
    }
}

impl LqaProfileSection {
    /// Convert this manifest section into a `bifolio_core::LqaConfig`.
    pub fn to_lqa_config(&self) -> LqaConfig {
        LqaConfig {
            enabled_categories: Vec::new(),
            disabled_rules: self
                .disabled_rules
                .iter()
                .map(|r| LqaRuleId::new(r.clone()))
                .collect(),
            severity_overrides: BTreeMap::new(),
            max_expansion_ratio: self.max_expansion_ratio,
            fail_on_severity: self.fail_on_severity,
            check_glossary: self.check_glossary,
            check_consistency: self.check_consistency,
            mqm_pass_threshold: self.mqm_pass_threshold,
        }
    }
}

/// `[ci]` continuous localization gate policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CiGatePolicy {
    /// Minimum translation coverage percentage `[0.0, 100.0]` required per locale.
    pub min_coverage_pct: f64,
    /// Optional maximum allowed unreviewed percentage `[0.0, 100.0]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_unreviewed_pct: Option<f64>,
    /// Fail CI if any target segment is stale relative to updated source text.
    pub fail_on_stale_targets: bool,
    /// Fail CI if LQA reports any errors above threshold.
    pub fail_on_lqa_errors: bool,
    /// Fail CI if any pluralized unit is missing target plural branches.
    pub fail_on_missing_plurals: bool,
    /// Subset of locales that must strictly satisfy CI gates (empty = all target locales).
    #[serde(default)]
    pub required_locales: Vec<LocaleId>,
    /// Fail CI if unresolved merge conflict markers exist in any target segment.
    pub block_on_conflicts: bool,
}

impl Default for CiGatePolicy {
    fn default() -> Self {
        Self {
            min_coverage_pct: 100.0,
            max_unreviewed_pct: None,
            fail_on_stale_targets: true,
            fail_on_lqa_errors: true,
            fail_on_missing_plurals: true,
            required_locales: Vec::new(),
            block_on_conflicts: true,
        }
    }
}

/// Optional `[migration]` provenance block recorded when importing from Lokalise/Crowdin/Trados/memoQ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationMetadata {
    pub origin_tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migrated_at: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
}

/// Complete parsed `bifolio.toml` project manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub project: ProjectSection,
    #[serde(default)]
    pub files: Vec<FileMapping>,
    #[serde(default)]
    pub tm: TmSection,
    #[serde(default)]
    pub glossary: GlossarySection,
    #[serde(default)]
    pub lqa: LqaProfileSection,
    #[serde(default)]
    pub ci: CiGatePolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migration: Option<MigrationMetadata>,
}

/// Validation issue found in a [`ProjectManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestValidationIssue {
    pub field: String,
    pub severity: LqaSeverity,
    pub message: String,
}

/// Validate a [`ProjectManifest`], returning all schema, locale, glob, and threshold diagnostics.
pub fn validate_manifest(manifest: &ProjectManifest) -> Vec<ManifestValidationIssue> {
    let mut issues = Vec::new();

    if manifest.project.name.trim().is_empty() {
        issues.push(ManifestValidationIssue {
            field: "project.name".to_string(),
            severity: LqaSeverity::Error,
            message: "project name must not be empty".to_string(),
        });
    }

    if manifest.project.target_locales.is_empty() {
        issues.push(ManifestValidationIssue {
            field: "project.target_locales".to_string(),
            severity: LqaSeverity::Error,
            message: "at least one target locale must be configured".to_string(),
        });
    }

    let mut seen_targets = BTreeSet::new();
    for loc in &manifest.project.target_locales {
        let canon = loc.canonical();
        if loc == &manifest.project.source_locale {
            issues.push(ManifestValidationIssue {
                field: "project.target_locales".to_string(),
                severity: LqaSeverity::Error,
                message: format!("target locale '{canon}' duplicates source_locale"),
            });
        }
        if !seen_targets.insert(canon.clone()) {
            issues.push(ManifestValidationIssue {
                field: "project.target_locales".to_string(),
                severity: LqaSeverity::Warning,
                message: format!("duplicate target locale '{canon}'"),
            });
        }
    }

    for req in &manifest.ci.required_locales {
        if !manifest.project.target_locales.contains(req) {
            issues.push(ManifestValidationIssue {
                field: "ci.required_locales".to_string(),
                severity: LqaSeverity::Error,
                message: format!(
                    "required CI locale '{}' is not listed in project.target_locales",
                    req.canonical()
                ),
            });
        }
    }

    if manifest.files.is_empty() {
        issues.push(ManifestValidationIssue {
            field: "files".to_string(),
            severity: LqaSeverity::Warning,
            message: "no [[files]] mappings configured".to_string(),
        });
    }

    for (idx, f) in manifest.files.iter().enumerate() {
        if f.source.trim().is_empty() {
            issues.push(ManifestValidationIssue {
                field: format!("files[{idx}].source"),
                severity: LqaSeverity::Error,
                message: "source glob must not be empty".to_string(),
            });
        }
        if f.target.trim().is_empty() {
            issues.push(ManifestValidationIssue {
                field: format!("files[{idx}].target"),
                severity: LqaSeverity::Error,
                message: "target template must not be empty".to_string(),
            });
        }
        if f.source.contains('{') && !f.source.contains('}') {
            issues.push(ManifestValidationIssue {
                field: format!("files[{idx}].source"),
                severity: LqaSeverity::Error,
                message: format!("unbalanced brace in source glob '{}'", f.source),
            });
        }
    }

    if manifest.tm.min_match_score > 101 {
        issues.push(ManifestValidationIssue {
            field: "tm.min_match_score".to_string(),
            severity: LqaSeverity::Error,
            message: format!(
                "min_match_score {} exceeds maximum 101",
                manifest.tm.min_match_score
            ),
        });
    }
    if manifest.tm.leverage_threshold > 101 {
        issues.push(ManifestValidationIssue {
            field: "tm.leverage_threshold".to_string(),
            severity: LqaSeverity::Error,
            message: format!(
                "leverage_threshold {} exceeds maximum 101",
                manifest.tm.leverage_threshold
            ),
        });
    }

    if !(0.0..=100.0).contains(&manifest.lqa.mqm_pass_threshold) {
        issues.push(ManifestValidationIssue {
            field: "lqa.mqm_pass_threshold".to_string(),
            severity: LqaSeverity::Error,
            message: format!(
                "mqm_pass_threshold {} must be within 0.0..=100.0",
                manifest.lqa.mqm_pass_threshold
            ),
        });
    }

    if manifest.lqa.max_expansion_ratio <= 0.0 {
        issues.push(ManifestValidationIssue {
            field: "lqa.max_expansion_ratio".to_string(),
            severity: LqaSeverity::Error,
            message: "max_expansion_ratio must be positive".to_string(),
        });
    }

    if !(0.0..=100.0).contains(&manifest.ci.min_coverage_pct) {
        issues.push(ManifestValidationIssue {
            field: "ci.min_coverage_pct".to_string(),
            severity: LqaSeverity::Error,
            message: format!(
                "min_coverage_pct {} must be within 0.0..=100.0",
                manifest.ci.min_coverage_pct
            ),
        });
    }

    if let Some(max_unrev) = manifest.ci.max_unreviewed_pct
        && !(0.0..=100.0).contains(&max_unrev)
    {
        issues.push(ManifestValidationIssue {
            field: "ci.max_unreviewed_pct".to_string(),
            severity: LqaSeverity::Error,
            message: format!("max_unreviewed_pct {max_unrev} must be within 0.0..=100.0"),
        });
    }

    issues
}

/// Validate a [`ProjectManifest`] and return `Err` if any `Error` or `Critical` issue exists.
pub fn validate_manifest_strict(manifest: &ProjectManifest) -> Result<()> {
    let errors: Vec<String> = validate_manifest(manifest)
        .into_iter()
        .filter(|i| matches!(i.severity, LqaSeverity::Error | LqaSeverity::Critical))
        .map(|i| format!("{}: {}", i.field, i.message))
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(BifolioError::Sync(format!(
            "invalid bifolio.toml manifest: {}",
            errors.join("; ")
        )))
    }
}

// ---------------------------------------------------------------------------
// Zero-Extra-Dep TOML Parser & Emitter for `bifolio.toml`
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum TomlVal {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
    Array(Vec<TomlVal>),
}

impl TomlVal {
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    fn as_u8(&self) -> Option<u8> {
        match self {
            Self::Int(i) if (0..=255).contains(i) => Some(*i as u8),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(f) => Some(*f),
            Self::Int(i) => Some(*i as f64),
            _ => None,
        }
    }

    fn as_str_vec(&self) -> Option<Vec<String>> {
        match self {
            Self::Array(arr) => {
                let mut out = Vec::with_capacity(arr.len());
                for item in arr {
                    out.push(item.as_str()?.to_string());
                }
                Some(out)
            }
            _ => None,
        }
    }
}

/// Parse a `bifolio.toml` project manifest string into a validated [`ProjectManifest`].
pub fn parse_bifolio_toml(input: &str) -> Result<ProjectManifest> {
    let mut tables: BTreeMap<String, BTreeMap<String, (usize, TomlVal)>> = BTreeMap::new();
    let mut files_tables: Vec<BTreeMap<String, (usize, TomlVal)>> = Vec::new();
    let mut current_section = String::new();
    let mut in_files_array = false;

    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let line_no = i + 1;
        let stripped = strip_toml_comment(lines[i]).trim();
        if stripped.is_empty() {
            i += 1;
            continue;
        }

        if stripped.starts_with("[[") && stripped.ends_with("]]") {
            let name = stripped[2..stripped.len() - 2].trim();
            if name == "files" {
                in_files_array = true;
                current_section = "files".to_string();
                files_tables.push(BTreeMap::new());
            } else {
                return Err(toml_err(
                    line_no,
                    format!("unsupported array-of-tables '[[{name}]]'"),
                ));
            }
            i += 1;
            continue;
        }

        if stripped.starts_with('[') && stripped.ends_with(']') {
            let name = stripped[1..stripped.len() - 1].trim();
            in_files_array = false;
            current_section = name.to_string();
            tables.entry(current_section.clone()).or_default();
            i += 1;
            continue;
        }

        // Key = Value (possibly multi-line array)
        let Some(eq_idx) = find_unquoted_char(stripped, '=') else {
            return Err(toml_err(
                line_no,
                format!("expected 'key = value', got '{stripped}'"),
            ));
        };
        let key = stripped[..eq_idx].trim().to_string();
        let mut raw_val = stripped[eq_idx + 1..].trim().to_string();

        // Accumulate multi-line array if brackets are unbalanced.
        if raw_val.starts_with('[') && !brackets_balanced(&raw_val) {
            while i + 1 < lines.len() && !brackets_balanced(&raw_val) {
                i += 1;
                let cont = strip_toml_comment(lines[i]).trim();
                if !cont.is_empty() {
                    raw_val.push(' ');
                    raw_val.push_str(cont);
                }
            }
            if !brackets_balanced(&raw_val) {
                return Err(toml_err(
                    line_no,
                    format!("unterminated array for key '{key}'"),
                ));
            }
        }

        let val = parse_toml_value(&raw_val, line_no)?;
        if in_files_array {
            if let Some(last) = files_tables.last_mut() {
                last.insert(key, (line_no, val));
            }
        } else {
            tables
                .entry(current_section.clone())
                .or_default()
                .insert(key, (line_no, val));
        }

        i += 1;
    }

    // Build [project]
    let proj_tbl = tables
        .get("project")
        .ok_or_else(|| toml_err(1, "missing required [project] section".to_string()))?;

    let name = get_req_str(proj_tbl, "name", "project")?;
    let source_locale_str = get_req_str(proj_tbl, "source_locale", "project")?;
    let source_locale = LocaleId::parse(&source_locale_str)?;

    let target_locale_strs = proj_tbl
        .get("target_locales")
        .and_then(|(_, v)| v.as_str_vec())
        .ok_or_else(|| {
            toml_err(
                1,
                "project.target_locales must be an array of strings".to_string(),
            )
        })?;
    let mut target_locales = Vec::with_capacity(target_locale_strs.len());
    for s in target_locale_strs {
        target_locales.push(LocaleId::parse(&s)?);
    }

    let root_dir = get_opt_str(proj_tbl, "root_dir")?;
    let version = get_opt_str(proj_tbl, "version")?;

    let project = ProjectSection {
        name,
        source_locale,
        target_locales,
        root_dir,
        version,
    };

    // Build [[files]]
    let mut files = Vec::with_capacity(files_tables.len());
    for ft in &files_tables {
        let source = get_req_str(ft, "source", "files")?;
        let target = get_req_str(ft, "target", "files")?;
        let format = match get_opt_str(ft, "format")? {
            Some(ref f) => Some(
                parse_source_format(f)
                    .ok_or_else(|| toml_err(1, format!("unknown files.format '{f}'")))?,
            ),
            None => None,
        };
        let ignore = get_opt_str_vec(ft, "ignore")?.unwrap_or_default();
        let export_only_approved = get_opt_bool(ft, "export_only_approved")?.unwrap_or(false);
        files.push(FileMapping {
            source,
            target,
            format,
            ignore,
            export_only_approved,
        });
    }

    // Build [tm]
    let mut tm = TmSection::default();
    if let Some(t) = tables.get("tm") {
        if let Some(paths) = get_opt_str_vec(t, "paths")? {
            tm.paths = paths;
        }
        if let Some(score) = get_opt_u8(t, "min_match_score")? {
            tm.min_match_score = score;
        }
        if let Some(auto) = get_opt_bool(t, "auto_pretranslate")? {
            tm.auto_pretranslate = auto;
        }
        if let Some(thresh) = get_opt_u8(t, "leverage_threshold")? {
            tm.leverage_threshold = thresh;
        }
    }

    // Build [glossary]
    let mut glossary = GlossarySection::default();
    if let Some(g) = tables.get("glossary") {
        if let Some(paths) = get_opt_str_vec(g, "paths")? {
            glossary.paths = paths;
        }
        if let Some(enf) = get_opt_bool(g, "enforce_terminology")? {
            glossary.enforce_terminology = enf;
        }
        if let Some(cs) = get_opt_bool(g, "case_sensitive")? {
            glossary.case_sensitive = cs;
        }
    }

    // Build [lqa]
    let mut lqa = LqaProfileSection::default();
    if let Some(l) = tables.get("lqa") {
        if let Some(prof_str) = get_opt_str(l, "profile")? {
            lqa.profile = LqaProfile::parse(&prof_str)
                .ok_or_else(|| toml_err(1, format!("unknown lqa.profile '{prof_str}'")))?;
            // Apply profile defaults before explicit overrides.
            match lqa.profile {
                LqaProfile::Strict => {
                    lqa.mqm_pass_threshold = 98.0;
                    lqa.fail_on_severity = LqaSeverity::Warning;
                    lqa.max_expansion_ratio = 1.6;
                }
                LqaProfile::Standard => {
                    lqa.mqm_pass_threshold = 95.0;
                    lqa.fail_on_severity = LqaSeverity::Error;
                    lqa.max_expansion_ratio = 2.0;
                }
                LqaProfile::Relaxed => {
                    lqa.mqm_pass_threshold = 85.0;
                    lqa.fail_on_severity = LqaSeverity::Critical;
                    lqa.max_expansion_ratio = 2.5;
                }
            }
        }
        if let Some(mqm) = get_opt_f64(l, "mqm_pass_threshold")? {
            lqa.mqm_pass_threshold = mqm as f32;
        }
        if let Some(sev_str) = get_opt_str(l, "fail_on_severity")? {
            lqa.fail_on_severity = parse_lqa_severity(&sev_str)
                .ok_or_else(|| toml_err(1, format!("unknown lqa.fail_on_severity '{sev_str}'")))?;
        }
        if let Some(exp) = get_opt_f64(l, "max_expansion_ratio")? {
            lqa.max_expansion_ratio = exp as f32;
        }
        if let Some(disabled) = get_opt_str_vec(l, "disabled_rules")? {
            lqa.disabled_rules = disabled;
        }
        if let Some(cg) = get_opt_bool(l, "check_glossary")? {
            lqa.check_glossary = cg;
        }
        if let Some(cc) = get_opt_bool(l, "check_consistency")? {
            lqa.check_consistency = cc;
        }
    }

    // Build [ci]
    let mut ci = CiGatePolicy::default();
    if let Some(c) = tables.get("ci") {
        if let Some(cov) = get_opt_f64(c, "min_coverage_pct")? {
            ci.min_coverage_pct = cov;
        }
        if let Some(unrev) = get_opt_f64(c, "max_unreviewed_pct")? {
            ci.max_unreviewed_pct = Some(unrev);
        }
        if let Some(b) = get_opt_bool(c, "fail_on_stale_targets")? {
            ci.fail_on_stale_targets = b;
        }
        if let Some(b) = get_opt_bool(c, "fail_on_lqa_errors")? {
            ci.fail_on_lqa_errors = b;
        }
        if let Some(b) = get_opt_bool(c, "fail_on_missing_plurals")? {
            ci.fail_on_missing_plurals = b;
        }
        if let Some(reqs) = get_opt_str_vec(c, "required_locales")? {
            let mut parsed = Vec::with_capacity(reqs.len());
            for r in reqs {
                parsed.push(LocaleId::parse(&r)?);
            }
            ci.required_locales = parsed;
        }
        if let Some(b) = get_opt_bool(c, "block_on_conflicts")? {
            ci.block_on_conflicts = b;
        }
    }

    // Build optional [migration]
    let migration = if let Some(m) = tables.get("migration") {
        let origin_tool = get_req_str(m, "origin_tool", "migration")?;
        let origin_project_id = get_opt_str(m, "origin_project_id")?;
        let migrated_at = get_opt_str(m, "migrated_at")?;
        let mut extra = BTreeMap::new();
        for (k, (_, v)) in m {
            if !matches!(
                k.as_str(),
                "origin_tool" | "origin_project_id" | "migrated_at"
            ) && let Some(s) = v.as_str()
            {
                extra.insert(k.clone(), s.to_string());
            }
        }
        Some(MigrationMetadata {
            origin_tool,
            origin_project_id,
            migrated_at,
            extra,
        })
    } else {
        None
    };

    Ok(ProjectManifest {
        project,
        files,
        tm,
        glossary,
        lqa,
        ci,
        migration,
    })
}

/// Emit a canonical, human-readable `bifolio.toml` document from a [`ProjectManifest`].
pub fn emit_bifolio_toml(manifest: &ProjectManifest) -> String {
    let mut out = String::new();
    out.push_str("[project]\n");
    out.push_str(&format!("name = {}\n", toml_quote(&manifest.project.name)));
    out.push_str(&format!(
        "source_locale = {}\n",
        toml_quote(&manifest.project.source_locale.canonical())
    ));
    let targets: Vec<String> = manifest
        .project
        .target_locales
        .iter()
        .map(|l| toml_quote(&l.canonical()))
        .collect();
    out.push_str(&format!("target_locales = [{}]\n", targets.join(", ")));
    if let Some(ref root) = manifest.project.root_dir {
        out.push_str(&format!("root_dir = {}\n", toml_quote(root)));
    }
    if let Some(ref ver) = manifest.project.version {
        out.push_str(&format!("version = {}\n", toml_quote(ver)));
    }

    for f in &manifest.files {
        out.push_str("\n[[files]]\n");
        out.push_str(&format!("source = {}\n", toml_quote(&f.source)));
        out.push_str(&format!("target = {}\n", toml_quote(&f.target)));
        if let Some(fmt) = f.format {
            out.push_str(&format!(
                "format = {}\n",
                toml_quote(format_source_format(fmt))
            ));
        }
        if !f.ignore.is_empty() {
            let ign: Vec<String> = f.ignore.iter().map(|s| toml_quote(s)).collect();
            out.push_str(&format!("ignore = [{}]\n", ign.join(", ")));
        }
        if f.export_only_approved {
            out.push_str("export_only_approved = true\n");
        }
    }

    out.push_str("\n[tm]\n");
    let tm_paths: Vec<String> = manifest.tm.paths.iter().map(|s| toml_quote(s)).collect();
    out.push_str(&format!("paths = [{}]\n", tm_paths.join(", ")));
    out.push_str(&format!(
        "min_match_score = {}\n",
        manifest.tm.min_match_score
    ));
    out.push_str(&format!(
        "auto_pretranslate = {}\n",
        manifest.tm.auto_pretranslate
    ));
    out.push_str(&format!(
        "leverage_threshold = {}\n",
        manifest.tm.leverage_threshold
    ));

    out.push_str("\n[glossary]\n");
    let gl_paths: Vec<String> = manifest
        .glossary
        .paths
        .iter()
        .map(|s| toml_quote(s))
        .collect();
    out.push_str(&format!("paths = [{}]\n", gl_paths.join(", ")));
    out.push_str(&format!(
        "enforce_terminology = {}\n",
        manifest.glossary.enforce_terminology
    ));
    out.push_str(&format!(
        "case_sensitive = {}\n",
        manifest.glossary.case_sensitive
    ));

    out.push_str("\n[lqa]\n");
    out.push_str(&format!(
        "profile = {}\n",
        toml_quote(manifest.lqa.profile.as_str())
    ));
    out.push_str(&format!(
        "mqm_pass_threshold = {:.1}\n",
        manifest.lqa.mqm_pass_threshold
    ));
    out.push_str(&format!(
        "fail_on_severity = {}\n",
        toml_quote(format_lqa_severity(manifest.lqa.fail_on_severity))
    ));
    out.push_str(&format!(
        "max_expansion_ratio = {:.2}\n",
        manifest.lqa.max_expansion_ratio
    ));
    if !manifest.lqa.disabled_rules.is_empty() {
        let dis: Vec<String> = manifest
            .lqa
            .disabled_rules
            .iter()
            .map(|r| toml_quote(r))
            .collect();
        out.push_str(&format!("disabled_rules = [{}]\n", dis.join(", ")));
    }
    out.push_str(&format!(
        "check_glossary = {}\n",
        manifest.lqa.check_glossary
    ));
    out.push_str(&format!(
        "check_consistency = {}\n",
        manifest.lqa.check_consistency
    ));

    out.push_str("\n[ci]\n");
    out.push_str(&format!(
        "min_coverage_pct = {:.1}\n",
        manifest.ci.min_coverage_pct
    ));
    if let Some(unrev) = manifest.ci.max_unreviewed_pct {
        out.push_str(&format!("max_unreviewed_pct = {unrev:.1}\n"));
    }
    out.push_str(&format!(
        "fail_on_stale_targets = {}\n",
        manifest.ci.fail_on_stale_targets
    ));
    out.push_str(&format!(
        "fail_on_lqa_errors = {}\n",
        manifest.ci.fail_on_lqa_errors
    ));
    out.push_str(&format!(
        "fail_on_missing_plurals = {}\n",
        manifest.ci.fail_on_missing_plurals
    ));
    if !manifest.ci.required_locales.is_empty() {
        let reqs: Vec<String> = manifest
            .ci
            .required_locales
            .iter()
            .map(|l| toml_quote(&l.canonical()))
            .collect();
        out.push_str(&format!("required_locales = [{}]\n", reqs.join(", ")));
    }
    out.push_str(&format!(
        "block_on_conflicts = {}\n",
        manifest.ci.block_on_conflicts
    ));

    if let Some(ref mig) = manifest.migration {
        out.push_str("\n[migration]\n");
        out.push_str(&format!("origin_tool = {}\n", toml_quote(&mig.origin_tool)));
        if let Some(ref pid) = mig.origin_project_id {
            out.push_str(&format!("origin_project_id = {}\n", toml_quote(pid)));
        }
        if let Some(ref at) = mig.migrated_at {
            out.push_str(&format!("migrated_at = {}\n", toml_quote(at)));
        }
        for (k, v) in &mig.extra {
            out.push_str(&format!("{k} = {}\n", toml_quote(v)));
        }
    }

    out
}

fn toml_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn toml_err(line: usize, message: String) -> BifolioError {
    BifolioError::FormatParse {
        format: "toml".to_string(),
        message,
        line: Some(line),
        column: None,
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return &line[..idx],
                _ => {}
            }
        }
    }
    line
}

fn find_unquoted_char(s: &str, needle: char) -> Option<usize> {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                c if c == needle => return Some(idx),
                _ => {}
            }
        }
    }
    None
}

fn brackets_balanced(s: &str) -> bool {
    let mut depth = 0i32;
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double {
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
        }
    }
    depth == 0 && !in_double && !in_single
}

fn parse_toml_value(raw: &str, line: usize) -> Result<TomlVal> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(toml_err(line, "empty value".to_string()));
    }
    if s.starts_with('"') {
        if !s.ends_with('"') || s.len() < 2 {
            return Err(toml_err(line, format!("unterminated string {s}")));
        }
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => return Err(toml_err(line, "dangling backslash in string".to_string())),
                }
            } else {
                out.push(ch);
            }
        }
        return Ok(TomlVal::Str(out));
    }
    if s.starts_with('\'') {
        if !s.ends_with('\'') || s.len() < 2 {
            return Err(toml_err(line, format!("unterminated literal string {s}")));
        }
        return Ok(TomlVal::Str(s[1..s.len() - 1].to_string()));
    }
    if s == "true" {
        return Ok(TomlVal::Bool(true));
    }
    if s == "false" {
        return Ok(TomlVal::Bool(false));
    }
    if s.starts_with('[') && s.ends_with(']') {
        let inner = s[1..s.len() - 1].trim();
        if inner.is_empty() {
            return Ok(TomlVal::Array(Vec::new()));
        }
        let items = split_toml_array(inner);
        let mut vals = Vec::with_capacity(items.len());
        for item in items {
            let t = item.trim();
            if t.is_empty() {
                continue;
            }
            vals.push(parse_toml_value(t, line)?);
        }
        return Ok(TomlVal::Array(vals));
    }
    let clean_num = s.replace('_', "");
    if let Ok(i) = clean_num.parse::<i64>() {
        return Ok(TomlVal::Int(i));
    }
    if let Ok(f) = clean_num.parse::<f64>() {
        return Ok(TomlVal::Float(f));
    }
    Err(toml_err(line, format!("cannot parse TOML value '{s}'")))
}

fn split_toml_array(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut depth = 0i32;

    for ch in inner.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if in_double {
            cur.push(ch);
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            cur.push(ch);
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => {
                    in_double = true;
                    cur.push(ch);
                }
                '\'' => {
                    in_single = true;
                    cur.push(ch);
                }
                '[' => {
                    depth += 1;
                    cur.push(ch);
                }
                ']' => {
                    depth -= 1;
                    cur.push(ch);
                }
                ',' if depth == 0 => {
                    parts.push(std::mem::take(&mut cur));
                }
                c => cur.push(c),
            }
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    parts
}

fn get_req_str(
    tbl: &BTreeMap<String, (usize, TomlVal)>,
    key: &str,
    section: &str,
) -> Result<String> {
    let (line, val) = tbl
        .get(key)
        .ok_or_else(|| toml_err(1, format!("missing required '{section}.{key}'")))?;
    val.as_str()
        .map(ToString::to_string)
        .ok_or_else(|| toml_err(*line, format!("'{section}.{key}' must be a string")))
}

fn get_opt_str(tbl: &BTreeMap<String, (usize, TomlVal)>, key: &str) -> Result<Option<String>> {
    match tbl.get(key) {
        None => Ok(None),
        Some((line, val)) => val
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| toml_err(*line, format!("'{key}' must be a string"))),
    }
}

fn get_opt_bool(tbl: &BTreeMap<String, (usize, TomlVal)>, key: &str) -> Result<Option<bool>> {
    match tbl.get(key) {
        None => Ok(None),
        Some((line, val)) => val
            .as_bool()
            .map(Some)
            .ok_or_else(|| toml_err(*line, format!("'{key}' must be a boolean"))),
    }
}

fn get_opt_u8(tbl: &BTreeMap<String, (usize, TomlVal)>, key: &str) -> Result<Option<u8>> {
    match tbl.get(key) {
        None => Ok(None),
        Some((line, val)) => val
            .as_u8()
            .map(Some)
            .ok_or_else(|| toml_err(*line, format!("'{key}' must be an integer in 0..=255"))),
    }
}

fn get_opt_f64(tbl: &BTreeMap<String, (usize, TomlVal)>, key: &str) -> Result<Option<f64>> {
    match tbl.get(key) {
        None => Ok(None),
        Some((line, val)) => val
            .as_f64()
            .map(Some)
            .ok_or_else(|| toml_err(*line, format!("'{key}' must be a number"))),
    }
}

fn get_opt_str_vec(
    tbl: &BTreeMap<String, (usize, TomlVal)>,
    key: &str,
) -> Result<Option<Vec<String>>> {
    match tbl.get(key) {
        None => Ok(None),
        Some((line, val)) => val
            .as_str_vec()
            .map(Some)
            .ok_or_else(|| toml_err(*line, format!("'{key}' must be an array of strings"))),
    }
}

fn parse_lqa_severity(s: &str) -> Option<LqaSeverity> {
    match s.trim().to_ascii_lowercase().as_str() {
        "info" => Some(LqaSeverity::Info),
        "warning" | "warn" => Some(LqaSeverity::Warning),
        "error" => Some(LqaSeverity::Error),
        "critical" => Some(LqaSeverity::Critical),
        _ => None,
    }
}

fn format_lqa_severity(sev: LqaSeverity) -> &'static str {
    match sev {
        LqaSeverity::Info => "info",
        LqaSeverity::Warning => "warning",
        LqaSeverity::Error => "error",
        LqaSeverity::Critical => "critical",
    }
}

pub(crate) fn parse_source_format(s: &str) -> Option<SourceFormat> {
    match s.trim().to_ascii_lowercase().as_str() {
        "xliff21" | "xliff2" | "xliff" => Some(SourceFormat::Xliff21),
        "xliff20" => Some(SourceFormat::Xliff20),
        "xliff12" => Some(SourceFormat::Xliff12),
        "sdlxliff" | "sdl_xliff" => Some(SourceFormat::SdlXliff),
        "mqxliff" | "mq_xliff" => Some(SourceFormat::MqXliff),
        "po" | "gettext_po" => Some(SourceFormat::GettextPo),
        "pot" | "gettext_pot" => Some(SourceFormat::GettextPot),
        "android" | "android_xml" => Some(SourceFormat::AndroidXml),
        "strings" | "apple_strings" => Some(SourceFormat::AppleStrings),
        "xcstrings" | "apple_xcstrings" => Some(SourceFormat::AppleXcstrings),
        "ftl" | "fluent" | "fluent_ftl" => Some(SourceFormat::FluentFtl),
        "json_flat" => Some(SourceFormat::JsonFlat),
        "json" | "json_nested" => Some(SourceFormat::JsonNested),
        "i18next" | "i18next_json" => Some(SourceFormat::I18nextJson),
        "arb" | "flutter_arb" => Some(SourceFormat::FlutterArb),
        "yaml" | "yml" => Some(SourceFormat::Yaml),
        "properties" | "java_properties" => Some(SourceFormat::JavaProperties),
        "tmx" | "tmx14b" => Some(SourceFormat::Tmx14b),
        "tbx" | "tbx_v3" => Some(SourceFormat::TbxV3),
        _ => None,
    }
}

fn format_source_format(fmt: SourceFormat) -> &'static str {
    match fmt {
        SourceFormat::Xliff21 => "xliff21",
        SourceFormat::Xliff20 => "xliff20",
        SourceFormat::Xliff12 => "xliff12",
        SourceFormat::SdlXliff => "sdl_xliff",
        SourceFormat::MqXliff => "mq_xliff",
        SourceFormat::GettextPo => "gettext_po",
        SourceFormat::GettextPot => "gettext_pot",
        SourceFormat::AndroidXml => "android_xml",
        SourceFormat::AppleStrings => "apple_strings",
        SourceFormat::AppleXcstrings => "apple_xcstrings",
        SourceFormat::FluentFtl => "fluent_ftl",
        SourceFormat::JsonFlat => "json_flat",
        SourceFormat::JsonNested => "json_nested",
        SourceFormat::I18nextJson => "i18next_json",
        SourceFormat::FlutterArb => "flutter_arb",
        SourceFormat::Yaml => "yaml",
        SourceFormat::JavaProperties => "java_properties",
        SourceFormat::Tmx14b => "tmx14b",
        SourceFormat::TbxV3 => "tbx_v3",
    }
}

// ---------------------------------------------------------------------------
// Glob Matching & Target Path Expansion
// ---------------------------------------------------------------------------

const MAX_GLOB_EXPANSIONS: usize = 256;
const MAX_GLOB_BRACE_DEPTH: usize = 16;

/// Match a POSIX-style path against a glob pattern supporting `**`, `*`, `?`, and `{a,b}`.
pub fn matches_glob(pattern: &str, path: &str) -> bool {
    let norm_pat = pattern.trim_start_matches("./");
    let norm_path = path.trim_start_matches("./");
    let mut budget = MAX_GLOB_EXPANSIONS;
    matches_glob_bounded(norm_pat, norm_path, 0, &mut budget)
}

fn matches_glob_bounded(pattern: &str, path: &str, depth: usize, budget: &mut usize) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;

    // Expand brace alternatives `{a,b,c}`, bounded in depth and total expansions
    // to prevent exponential CPU/memory blowup on untrusted glob patterns.
    if depth < MAX_GLOB_BRACE_DEPTH
        && let Some(open) = pattern.find('{')
        && let Some(rel_close) = pattern[open + 1..].find('}')
    {
        let close = open + 1 + rel_close;
        let inner_open = pattern[open + 1..close]
            .rfind('{')
            .map(|rel| open + 1 + rel)
            .unwrap_or(open);
        let prefix = &pattern[..inner_open];
        let suffix = &pattern[close + 1..];
        for alt in pattern[inner_open + 1..close].split(',') {
            if *budget == 0 {
                return false;
            }
            let expanded = format!("{prefix}{alt}{suffix}");
            if matches_glob_bounded(&expanded, path, depth + 1, budget) {
                return true;
            }
        }
        return false;
    }

    let pat_segs: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let path_segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match_glob_segments(&pat_segs, &path_segs)
}

fn match_glob_segments(pat: &[&str], path: &[&str]) -> bool {
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_si = 0usize;

    while si < path.len() {
        if pi < pat.len() && pat[pi] == "**" {
            while pi < pat.len() && pat[pi] == "**" {
                pi += 1;
            }
            star_pi = Some(pi);
            star_si = si;
        } else if pi < pat.len() && match_wildcard_segment(pat[pi], path[si]) {
            pi += 1;
            si += 1;
        } else if let Some(sp) = star_pi {
            pi = sp;
            star_si += 1;
            si = star_si;
        } else {
            return false;
        }
    }

    while pi < pat.len() && pat[pi] == "**" {
        pi += 1;
    }
    pi == pat.len()
}

fn match_wildcard_segment(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Expand a `[[files]].target` template using a concrete source path and target [`LocaleId`].
pub fn resolve_target_path(template: &str, source_path: &str, locale: &LocaleId) -> String {
    let canonical = locale.canonical();
    let underscore = canonical.replace('-', "_");
    let filename = source_path.rsplit('/').next().unwrap_or(source_path);
    let (stem, ext) = match filename.rsplit_once('.') {
        Some((s, e)) => (s, e),
        None => (filename, ""),
    };
    let dir = match source_path.rsplit_once('/') {
        Some((d, _)) => d,
        None => "",
    };

    template
        .replace("{locale}", &canonical)
        .replace("{locale_underscore}", &underscore)
        .replace("{language}", &locale.language)
        .replace("{filename}", filename)
        .replace("{stem}", stem)
        .replace("{ext}", ext)
        .replace("{dir}", dir)
}

// ---------------------------------------------------------------------------
// Sync Planner & CI Gate Evaluator
// ---------------------------------------------------------------------------

/// Concrete action required to bring a target locale document into sync with source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncActionKind {
    AddMissing,
    UpdateStale,
    RemoveOrphan,
    ReviewRequired,
    ResolveConflictMarker,
    MissingPluralForm,
}

/// Single actionable item inside a [`LocaleSyncPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncAction {
    pub kind: SyncActionKind,
    pub file_id: String,
    pub unit_id: String,
    pub segment_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub detail: String,
}

/// CI gate violation detected for a locale during sync planning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiGateViolation {
    pub locale: LocaleId,
    pub rule: String,
    pub message: String,
}

/// Sync plan and translation coverage report for a single target locale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocaleSyncPlan {
    pub locale: LocaleId,
    pub total_segments: usize,
    pub translated_segments: usize,
    pub reviewed_segments: usize,
    pub approved_segments: usize,
    pub locked_segments: usize,
    pub missing_segments: usize,
    pub stale_segments: usize,
    pub orphan_segments: usize,
    pub conflict_segments: usize,
    pub unreviewed_segments: usize,
    pub total_source_words: usize,
    pub missing_source_words: usize,
    pub stale_source_words: usize,
    /// Percentage of translatable source segments with a non-empty, non-stale target (`0.0..=100.0`).
    pub coverage_pct: f64,
    /// Percentage of translatable source segments in `Reviewed`/`Final`/`SignedOff` state.
    pub reviewed_pct: f64,
    pub actions: Vec<SyncAction>,
    pub gate_violations: Vec<CiGateViolation>,
    pub ci_passed: bool,
}

/// Multi-locale sync plan produced by [`plan_sync`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncPlan {
    pub project_name: String,
    pub source_locale: LocaleId,
    pub locales: Vec<LocaleSyncPlan>,
    pub overall_coverage_pct: f64,
    pub overall_reviewed_pct: f64,
    pub total_missing_segments: usize,
    pub total_stale_segments: usize,
    pub total_orphan_segments: usize,
    pub total_actions: usize,
    pub ci_passed: bool,
    pub ci_violations: Vec<CiGateViolation>,
}

impl SyncPlan {
    /// Render a concise Markdown sync & CI coverage table suitable for PR comments or CLI output.
    pub fn render_summary_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "## Sync Plan: `{}` (source `{}`)\n\n",
            self.project_name,
            self.source_locale.canonical()
        ));
        out.push_str(&format!(
            "- **Overall Coverage:** {:.1}% | **Reviewed:** {:.1}% | **CI Gate:** {}\n\n",
            self.overall_coverage_pct,
            self.overall_reviewed_pct,
            if self.ci_passed { "PASS" } else { "FAIL" }
        ));
        out.push_str(
            "| Locale | Segments | Coverage | Reviewed | Missing | Stale | Orphans | CI |\n",
        );
        out.push_str("| --- | ---: | ---: | ---: | ---: | ---: | ---: | :---: |\n");
        for lp in &self.locales {
            out.push_str(&format!(
                "| `{}` | {} | {:.1}% | {:.1}% | {} | {} | {} | {} |\n",
                lp.locale.canonical(),
                lp.total_segments,
                lp.coverage_pct,
                lp.reviewed_pct,
                lp.missing_segments,
                lp.stale_segments,
                lp.orphan_segments,
                if lp.ci_passed { "PASS" } else { "FAIL" }
            ));
        }
        if !self.ci_violations.is_empty() {
            out.push_str("\n### CI Gate Violations\n");
            for v in &self.ci_violations {
                out.push_str(&format!(
                    "- **{}** (`{}`): {}\n",
                    v.locale.canonical(),
                    v.rule,
                    v.message
                ));
            }
        }
        out
    }
}

/// Calculate a multi-locale [`SyncPlan`] given the project manifest, current source documents,
/// existing target documents per locale, and an optional previous source snapshot for staleness tracking.
pub fn plan_sync(
    manifest: &ProjectManifest,
    source_docs: &[Document],
    target_docs: &BTreeMap<LocaleId, Vec<Document>>,
    previous_source_docs: Option<&[Document]>,
) -> Result<SyncPlan> {
    validate_manifest_strict(manifest)?;

    // Index current source segments (only translatable units).
    #[derive(Clone)]
    struct SrcSeg<'a> {
        file_id: String,
        unit_id: String,
        segment_id: String,
        key: Option<String>,
        source: &'a RichText,
        source_words: usize,
        has_plurals: bool,
        expected_plural_count: usize,
    }

    let mut src_index: BTreeMap<(String, String, String), SrcSeg<'_>> = BTreeMap::new();
    for doc in source_docs {
        for (file, unit, seg) in doc.all_segments() {
            if !unit.translate {
                continue;
            }
            let (has_plurals, expected_plural_count) = match &unit.plurals {
                Some(p) => (true, p.source_forms.len()),
                None => (false, 0),
            };
            let k = (file.id.clone(), unit.id.clone(), seg.id.clone());
            src_index.insert(
                k,
                SrcSeg {
                    file_id: file.id.clone(),
                    unit_id: unit.id.clone(),
                    segment_id: seg.id.clone(),
                    key: unit.key.clone(),
                    source: &seg.source,
                    source_words: count_words(&seg.source.plain_text()),
                    has_plurals,
                    expected_plural_count,
                },
            );
        }
    }

    // Index previous source snapshot if provided.
    let mut prev_src_index: BTreeMap<(String, String, String), &RichText> = BTreeMap::new();
    if let Some(prev_docs) = previous_source_docs {
        for doc in prev_docs {
            for (file, unit, seg) in doc.all_segments() {
                prev_src_index.insert(
                    (file.id.clone(), unit.id.clone(), seg.id.clone()),
                    &seg.source,
                );
            }
        }
    }

    let mut locale_plans = Vec::with_capacity(manifest.project.target_locales.len());
    let mut all_violations = Vec::new();
    let mut sum_total_segs = 0usize;
    let mut sum_translated_segs = 0usize;
    let mut sum_reviewed_segs = 0usize;
    let mut total_missing = 0usize;
    let mut total_stale = 0usize;
    let mut total_orphans = 0usize;
    let mut total_actions = 0usize;

    let required_set: BTreeSet<LocaleId> = if manifest.ci.required_locales.is_empty() {
        manifest.project.target_locales.iter().cloned().collect()
    } else {
        manifest.ci.required_locales.iter().cloned().collect()
    };

    for locale in &manifest.project.target_locales {
        let mut trg_index: BTreeMap<
            (String, String, String),
            (&Segment, Option<&bifolio_core::PluralForms>),
        > = BTreeMap::new();
        let mut trg_short: BTreeMap<
            (String, String),
            (&Segment, Option<&bifolio_core::PluralForms>),
        > = BTreeMap::new();

        if let Some(docs) = target_docs.get(locale) {
            for doc in docs {
                for (file, unit, seg) in doc.all_segments() {
                    let k = (file.id.clone(), unit.id.clone(), seg.id.clone());
                    trg_index.insert(k, (seg, unit.plurals.as_ref()));
                    trg_short
                        .entry((unit.id.clone(), seg.id.clone()))
                        .or_insert((seg, unit.plurals.as_ref()));
                }
            }
        }

        let mut actions = Vec::new();
        let mut total_segments = 0usize;
        let mut translated_segments = 0usize;
        let mut reviewed_segments = 0usize;
        let mut approved_segments = 0usize;
        let mut locked_segments = 0usize;
        let mut missing_segments = 0usize;
        let mut stale_segments = 0usize;
        let mut conflict_segments = 0usize;
        let mut missing_plural_count = 0usize;
        let mut total_source_words = 0usize;
        let mut missing_source_words = 0usize;
        let mut stale_source_words = 0usize;

        for (k, src) in &src_index {
            total_segments += 1;
            total_source_words += src.source_words;

            let trg_entry = trg_index
                .get(k)
                .copied()
                .or_else(|| trg_short.get(&(k.1.clone(), k.2.clone())).copied());

            match trg_entry {
                None => {
                    missing_segments += 1;
                    missing_source_words += src.source_words;
                    actions.push(SyncAction {
                        kind: SyncActionKind::AddMissing,
                        file_id: src.file_id.clone(),
                        unit_id: src.unit_id.clone(),
                        segment_id: src.segment_id.clone(),
                        key: src.key.clone(),
                        detail: "segment absent from target locale".to_string(),
                    });
                }
                Some((t_seg, t_plurals)) => {
                    if t_seg.locked {
                        locked_segments += 1;
                    }
                    if t_seg.approved {
                        approved_segments += 1;
                    }

                    // Check unresolved conflict markers.
                    if let Some(ref trg_rt) = t_seg.target
                        && crate::diff::has_conflict_markers(&trg_rt.plain_text())
                    {
                        conflict_segments += 1;
                        actions.push(SyncAction {
                            kind: SyncActionKind::ResolveConflictMarker,
                            file_id: src.file_id.clone(),
                            unit_id: src.unit_id.clone(),
                            segment_id: src.segment_id.clone(),
                            key: src.key.clone(),
                            detail: "target contains unresolved 3-way merge conflict markers"
                                .to_string(),
                        });
                    }

                    let has_target = t_seg.target.as_ref().is_some_and(|t| !t.is_empty());

                    // Detect stale target: either target's embedded source diverges from current
                    // source, OR previous source snapshot differs from current source while target
                    // was not reviewed/updated.
                    let source_diverged = !t_seg.source.is_empty() && &t_seg.source != src.source;
                    let prev_changed = prev_src_index
                        .get(k)
                        .is_some_and(|prev| *prev != src.source);
                    let is_stale = has_target
                        && (source_diverged
                            || (prev_changed
                                && !matches!(
                                    t_seg.state,
                                    SegmentState::Reviewed
                                        | SegmentState::Final
                                        | SegmentState::SignedOff
                                )));

                    if !has_target {
                        missing_segments += 1;
                        missing_source_words += src.source_words;
                        actions.push(SyncAction {
                            kind: SyncActionKind::AddMissing,
                            file_id: src.file_id.clone(),
                            unit_id: src.unit_id.clone(),
                            segment_id: src.segment_id.clone(),
                            key: src.key.clone(),
                            detail: "target text is empty".to_string(),
                        });
                    } else if is_stale {
                        stale_segments += 1;
                        stale_source_words += src.source_words;
                        actions.push(SyncAction {
                            kind: SyncActionKind::UpdateStale,
                            file_id: src.file_id.clone(),
                            unit_id: src.unit_id.clone(),
                            segment_id: src.segment_id.clone(),
                            key: src.key.clone(),
                            detail: "source text changed since target was translated".to_string(),
                        });
                    } else {
                        translated_segments += 1;
                        if matches!(
                            t_seg.state,
                            SegmentState::Reviewed | SegmentState::Final | SegmentState::SignedOff
                        ) {
                            reviewed_segments += 1;
                        } else if t_seg.state == SegmentState::NeedsReview {
                            actions.push(SyncAction {
                                kind: SyncActionKind::ReviewRequired,
                                file_id: src.file_id.clone(),
                                unit_id: src.unit_id.clone(),
                                segment_id: src.segment_id.clone(),
                                key: src.key.clone(),
                                detail: "segment flagged as needs_review".to_string(),
                            });
                        }
                    }

                    // Check plural form completeness if source has plurals.
                    if src.has_plurals && src.expected_plural_count > 0 {
                        let trg_plural_count = t_plurals.map(|p| p.target_forms.len()).unwrap_or(0);
                        if trg_plural_count == 0 {
                            missing_plural_count += 1;
                            actions.push(SyncAction {
                                kind: SyncActionKind::MissingPluralForm,
                                file_id: src.file_id.clone(),
                                unit_id: src.unit_id.clone(),
                                segment_id: src.segment_id.clone(),
                                key: src.key.clone(),
                                detail: "target plural forms missing".to_string(),
                            });
                        }
                    }
                }
            }
        }

        // Detect orphan segments present in target but removed from source.
        let mut orphan_segments = 0usize;
        for tk in trg_index.keys() {
            if !src_index.contains_key(tk) {
                orphan_segments += 1;
                actions.push(SyncAction {
                    kind: SyncActionKind::RemoveOrphan,
                    file_id: tk.0.clone(),
                    unit_id: tk.1.clone(),
                    segment_id: tk.2.clone(),
                    key: None,
                    detail: "segment no longer exists in source".to_string(),
                });
            }
        }

        let coverage_pct = if total_segments == 0 {
            100.0
        } else {
            (translated_segments as f64 / total_segments as f64) * 100.0
        };
        let reviewed_pct = if total_segments == 0 {
            100.0
        } else {
            (reviewed_segments as f64 / total_segments as f64) * 100.0
        };
        let unreviewed_segments = total_segments.saturating_sub(reviewed_segments);
        let unreviewed_pct = if total_segments == 0 {
            0.0
        } else {
            (unreviewed_segments as f64 / total_segments as f64) * 100.0
        };

        // Evaluate CI gate policy for this locale.
        let mut gate_violations = Vec::new();
        let enforced = required_set.contains(locale);
        if enforced {
            if coverage_pct + 1e-9 < manifest.ci.min_coverage_pct {
                gate_violations.push(CiGateViolation {
                    locale: locale.clone(),
                    rule: "ci.min_coverage_pct".to_string(),
                    message: format!(
                        "coverage {coverage_pct:.1}% is below required {:.1}%",
                        manifest.ci.min_coverage_pct
                    ),
                });
            }
            if let Some(max_unrev) = manifest.ci.max_unreviewed_pct
                && unreviewed_pct - 1e-9 > max_unrev
            {
                gate_violations.push(CiGateViolation {
                    locale: locale.clone(),
                    rule: "ci.max_unreviewed_pct".to_string(),
                    message: format!(
                        "unreviewed {unreviewed_pct:.1}% exceeds max allowed {max_unrev:.1}%"
                    ),
                });
            }
            if manifest.ci.fail_on_stale_targets && stale_segments > 0 {
                gate_violations.push(CiGateViolation {
                    locale: locale.clone(),
                    rule: "ci.fail_on_stale_targets".to_string(),
                    message: format!("{stale_segments} stale target segment(s) detected"),
                });
            }
            if manifest.ci.block_on_conflicts && conflict_segments > 0 {
                gate_violations.push(CiGateViolation {
                    locale: locale.clone(),
                    rule: "ci.block_on_conflicts".to_string(),
                    message: format!(
                        "{conflict_segments} segment(s) contain unresolved conflict markers"
                    ),
                });
            }
            if manifest.ci.fail_on_missing_plurals && missing_plural_count > 0 {
                gate_violations.push(CiGateViolation {
                    locale: locale.clone(),
                    rule: "ci.fail_on_missing_plurals".to_string(),
                    message: format!("{missing_plural_count} unit(s) missing target plural forms"),
                });
            }
        }

        let locale_ci_passed = gate_violations.is_empty();
        all_violations.extend(gate_violations.clone());

        sum_total_segs += total_segments;
        sum_translated_segs += translated_segments;
        sum_reviewed_segs += reviewed_segments;
        total_missing += missing_segments;
        total_stale += stale_segments;
        total_orphans += orphan_segments;
        total_actions += actions.len();

        locale_plans.push(LocaleSyncPlan {
            locale: locale.clone(),
            total_segments,
            translated_segments,
            reviewed_segments,
            approved_segments,
            locked_segments,
            missing_segments,
            stale_segments,
            orphan_segments,
            conflict_segments,
            unreviewed_segments,
            total_source_words,
            missing_source_words,
            stale_source_words,
            coverage_pct,
            reviewed_pct,
            actions,
            gate_violations,
            ci_passed: locale_ci_passed,
        });
    }

    let overall_coverage_pct = if sum_total_segs == 0 {
        100.0
    } else {
        (sum_translated_segs as f64 / sum_total_segs as f64) * 100.0
    };
    let overall_reviewed_pct = if sum_total_segs == 0 {
        100.0
    } else {
        (sum_reviewed_segs as f64 / sum_total_segs as f64) * 100.0
    };

    Ok(SyncPlan {
        project_name: manifest.project.name.clone(),
        source_locale: manifest.project.source_locale.clone(),
        locales: locale_plans,
        overall_coverage_pct,
        overall_reviewed_pct,
        total_missing_segments: total_missing,
        total_stale_segments: total_stale,
        total_orphan_segments: total_orphans,
        total_actions,
        ci_passed: all_violations.is_empty(),
        ci_violations: all_violations,
    })
}
