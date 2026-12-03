//! Shared segment evaluation context, filtered issue sink, and text masking utilities.

use std::sync::OnceLock;

use bifolio_core::{
    FileUnit, LocaleId, LqaConfig, LqaIssue, LqaRuleId, LqaSeverity, RichText, Segment,
    TranslationUnit,
};
use regex::Regex;

use crate::rules::lookup_rule;

/// Per-segment context shared across all LQA rule modules.
#[derive(Debug)]
pub struct SegmentCtx<'a> {
    pub file: &'a FileUnit,
    pub unit: &'a TranslationUnit,
    pub segment: &'a Segment,
    pub source_locale: &'a LocaleId,
    pub target_locale: Option<&'a LocaleId>,
    pub source_text: &'a str,
    pub target_text: &'a str,
    pub target_rt: &'a RichText,
    pub is_icu_plural: bool,
}

/// Filtered collector applying `LqaConfig` category/rule/severity rules.
#[derive(Debug)]
pub struct IssueSink<'a> {
    config: &'a LqaConfig,
    issues: Vec<LqaIssue>,
}

impl<'a> IssueSink<'a> {
    pub fn new(config: &'a LqaConfig) -> Self {
        Self {
            config,
            issues: Vec::new(),
        }
    }

    pub fn into_issues(self) -> Vec<LqaIssue> {
        self.issues
    }

    /// Emit an issue defined by a catalog rule ID.
    #[allow(clippy::too_many_arguments)]
    pub fn emit(
        &mut self,
        rule_id: &str,
        file_id: &str,
        unit_id: &str,
        segment_id: &str,
        message: impl Into<String>,
        source_excerpt: Option<&str>,
        target_excerpt: Option<&str>,
        span: Option<(usize, usize)>,
        suggestion: Option<String>,
    ) {
        self.emit_with_severity(
            rule_id,
            None,
            file_id,
            unit_id,
            segment_id,
            message,
            source_excerpt,
            target_excerpt,
            span,
            suggestion,
        );
    }

    /// Emit an issue for a `SegmentCtx`.
    pub fn emit_seg(
        &mut self,
        ctx: &SegmentCtx<'_>,
        rule_id: &str,
        message: impl Into<String>,
        span: Option<(usize, usize)>,
        suggestion: Option<String>,
    ) {
        self.emit_with_severity(
            rule_id,
            None,
            &ctx.file.id,
            &ctx.unit.id,
            &ctx.segment.id,
            message,
            Some(ctx.source_text),
            Some(ctx.target_text),
            span,
            suggestion,
        );
    }

    /// Emit an issue for a `SegmentCtx` with an explicit severity override (before user config overrides).
    pub fn emit_seg_sev(
        &mut self,
        ctx: &SegmentCtx<'_>,
        rule_id: &str,
        severity: LqaSeverity,
        message: impl Into<String>,
        span: Option<(usize, usize)>,
        suggestion: Option<String>,
    ) {
        self.emit_with_severity(
            rule_id,
            Some(severity),
            &ctx.file.id,
            &ctx.unit.id,
            &ctx.segment.id,
            message,
            Some(ctx.source_text),
            Some(ctx.target_text),
            span,
            suggestion,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit_with_severity(
        &mut self,
        rule_id: &str,
        explicit_severity: Option<LqaSeverity>,
        file_id: &str,
        unit_id: &str,
        segment_id: &str,
        message: impl Into<String>,
        source_excerpt: Option<&str>,
        target_excerpt: Option<&str>,
        span: Option<(usize, usize)>,
        suggestion: Option<String>,
    ) {
        let Some(desc) = lookup_rule(rule_id) else {
            return;
        };
        if !self.config.enabled_categories.is_empty()
            && !self.config.enabled_categories.contains(&desc.category)
        {
            return;
        }
        let rid = LqaRuleId::new(desc.id);
        if self.config.disabled_rules.contains(&rid) {
            return;
        }

        let mut severity = explicit_severity.unwrap_or(desc.default_severity);
        if let Some(&override_sev) = self.config.severity_overrides.get(desc.id) {
            severity = override_sev;
        }

        self.issues.push(LqaIssue {
            rule_id: rid,
            category: desc.category,
            mqm: desc.mqm,
            severity,
            file_id: Some(file_id.to_string()),
            unit_id: Some(unit_id.to_string()),
            segment_id: segment_id.to_string(),
            message: message.into(),
            source_excerpt: source_excerpt.map(str::to_string),
            target_excerpt: target_excerpt.map(str::to_string),
            span,
            suggestion,
            penalty_weight: severity.default_penalty(),
        });
    }
}

/// Mask inline HTML/XML tags, URLs, emails, and common placeholders with spaces
/// so prose-level rules (glossary, duplicate words, truncation, untranslated copy)
/// operate only on actual translatable natural language text.
pub fn mask_non_prose(text: &str) -> String {
    static NON_PROSE_RE: OnceLock<Regex> = OnceLock::new();
    let re = NON_PROSE_RE.get_or_init(|| {
        Regex::new(concat!(
            r"https?://[^\s<>)\x22']+",
            r"|[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}",
            r"|</?[A-Za-z][A-Za-z0-9_:-]*(?:\s+[^<>]*)?/?>",
            r"|\{\{\s*[A-Za-z_][A-Za-z0-9_.-]*\s*\}\}",
            r"|\{\$[A-Za-z_][A-Za-z0-9_-]*\}",
            r"|\$\{[A-Za-z_][A-Za-z0-9_.-]*\}",
            r"|%\{[A-Za-z_][A-Za-z0-9_.-]*\}",
            r"|%\([A-Za-z_][A-Za-z0-9_]*\)[+#0\-]*[0-9]*(?:\.[0-9]+)?(?:hh|h|ll|l)?[sdifuxXoegEGcpaA@]",
            r"|%[0-9]+\$[+#0\-]*[0-9]*(?:\.[0-9]+)?(?:hh|h|ll|l)?[sdifuxXoegEGcpaA@]",
            r"|%%",
            r"|%[+#0\-]*[0-9]*(?:\.[0-9]+)?(?:hh|h|ll|l)?[sdifuxXoegEGcpaA@]",
            r"|\\[nrt]",
        ))
        .expect("valid non-prose regex")
    });
    re.replace_all(text, " ").into_owned()
}

/// Strip visible markup tags and Unicode bidi controls while keeping placeholders and prose
/// (useful for visible character length and expansion ratio calculations).
pub fn strip_markup_and_bidi(text: &str) -> String {
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    let re = TAG_RE.get_or_init(|| {
        Regex::new(r"</?[A-Za-z][A-Za-z0-9_:-]*(?:\s+[^<>]*)?/?>").expect("valid tag regex")
    });
    let no_tags = re.replace_all(text, "");
    no_tags.chars().filter(|&c| !is_bidi_control(c)).collect()
}

/// True if `c` is a Unicode bidirectional formatting control character.
pub fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{061C}'
    )
}

/// True if the locale primarily uses a CJK script (character density is ~2-3x Latin).
pub fn is_cjk_locale(locale: &LocaleId) -> bool {
    if let Some(ref script) = locale.script {
        return matches!(
            script.as_str(),
            "Hans" | "Hant" | "Hani" | "Jpan" | "Kore" | "Hira" | "Kana" | "Hang"
        );
    }
    matches!(locale.language.as_str(), "zh" | "ja" | "ko")
}

/// True if the locale typically uses a comma as decimal separator and dot/space as thousands separator.
pub fn is_comma_decimal_locale(locale: &LocaleId) -> bool {
    if locale.language == "de" && locale.region.as_deref() == Some("CH") {
        return false;
    }
    matches!(
        locale.language.as_str(),
        "de" | "fr"
            | "es"
            | "it"
            | "pt"
            | "nl"
            | "pl"
            | "ru"
            | "uk"
            | "cs"
            | "sk"
            | "sv"
            | "fi"
            | "da"
            | "nb"
            | "nn"
            | "no"
            | "tr"
            | "ro"
            | "hu"
            | "el"
            | "bg"
            | "hr"
            | "sr"
            | "bs"
            | "sl"
            | "lt"
            | "lv"
            | "et"
            | "vi"
            | "id"
            | "ca"
            | "gl"
            | "eu"
            | "is"
    )
}
