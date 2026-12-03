//! Lossless skeleton-preserving Mozilla Fluent `.ftl` codec and AST summary parser.

use std::collections::BTreeMap;

use bifolio_core::{
    Document, FileUnit, LocaleId, Result, RichText, Segment, SegmentState, Skeleton, SkeletonSlot,
    SourceFormat, TranslationUnit,
};
use serde::{Deserialize, Serialize};

use crate::util::{apply_skeleton, detect_line_ending, unit_preferred_text};

/// Summary of a Fluent message for `bifolio ftl-parse`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlMessageSummary {
    pub id: String,
    pub has_value: bool,
    pub attributes: Vec<String>,
    pub variables: Vec<String>,
}

/// Summary of a Fluent term (`-term-id`) for `bifolio ftl-parse`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlTermSummary {
    pub id: String,
    pub attributes: Vec<String>,
}

/// Diagnostic produced while parsing a Fluent `.ftl` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlDiagnostic {
    pub message: String,
    pub offset: usize,
}

/// Structured Fluent parse report matching `docs/CLI_CONTRACT.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlParseSummary {
    pub ok: bool,
    pub messages: Vec<FtlMessageSummary>,
    pub terms: Vec<FtlTermSummary>,
    pub diagnostics: Vec<FtlDiagnostic>,
}

/// Parse Mozilla Fluent `.ftl` into message/term summaries and diagnostics (for `bifolio ftl-parse`).
pub fn parse_ftl_summary(source: &str) -> FtlParseSummary {
    let mut messages: Vec<FtlMessageSummary> = Vec::new();
    let mut terms: Vec<FtlTermSummary> = Vec::new();
    let mut diagnostics: Vec<FtlDiagnostic> = Vec::new();

    let mut cur_is_term = false;
    let mut cur_id: Option<String> = None;
    let mut cur_has_value = false;
    let mut cur_attrs: Vec<String> = Vec::new();
    let mut cur_vars: Vec<String> = Vec::new();

    let flush = |messages: &mut Vec<FtlMessageSummary>,
                 terms: &mut Vec<FtlTermSummary>,
                 cur_is_term: &mut bool,
                 cur_id: &mut Option<String>,
                 cur_has_value: &mut bool,
                 cur_attrs: &mut Vec<String>,
                 cur_vars: &mut Vec<String>| {
        if let Some(id) = cur_id.take() {
            if *cur_is_term {
                terms.push(FtlTermSummary {
                    id,
                    attributes: std::mem::take(cur_attrs),
                });
                cur_vars.clear();
            } else {
                messages.push(FtlMessageSummary {
                    id,
                    has_value: *cur_has_value,
                    attributes: std::mem::take(cur_attrs),
                    variables: std::mem::take(cur_vars),
                });
            }
            *cur_has_value = false;
            *cur_is_term = false;
        }
    };

    let mut offset = 0usize;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let leading = trimmed.trim_start();
        if leading.is_empty() || leading.starts_with('#') {
            offset += line.len();
            continue;
        }

        if !trimmed.starts_with(' ') && !trimmed.starts_with('\t') {
            flush(
                &mut messages,
                &mut terms,
                &mut cur_is_term,
                &mut cur_id,
                &mut cur_has_value,
                &mut cur_attrs,
                &mut cur_vars,
            );
            if let Some((lhs, rhs)) = trimmed.split_once('=') {
                let id = lhs.trim();
                let is_term = id.starts_with('-');
                let bare = id.trim_start_matches('-');
                let valid_id = !bare.is_empty()
                    && bare.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                    && bare
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if valid_id {
                    cur_is_term = is_term;
                    cur_id = Some(id.to_string());
                    cur_has_value = !rhs.trim().is_empty();
                    collect_ftl_vars(rhs, &mut cur_vars);
                } else {
                    diagnostics.push(FtlDiagnostic {
                        message: format!("invalid Fluent identifier '{id}'"),
                        offset,
                    });
                }
            } else {
                diagnostics.push(FtlDiagnostic {
                    message: "expected '=' after Fluent entry identifier".to_string(),
                    offset,
                });
            }
        } else if let Some(rest) = leading.strip_prefix('.')
            && let Some((attr_name, rhs)) = rest.split_once('=')
        {
            cur_attrs.push(attr_name.trim().to_string());
            collect_ftl_vars(rhs, &mut cur_vars);
        } else {
            if !leading.is_empty() && cur_id.is_some() && cur_attrs.is_empty() {
                cur_has_value = true;
            }
            collect_ftl_vars(leading, &mut cur_vars);
        }
        offset += line.len();
    }

    flush(
        &mut messages,
        &mut terms,
        &mut cur_is_term,
        &mut cur_id,
        &mut cur_has_value,
        &mut cur_attrs,
        &mut cur_vars,
    );

    FtlParseSummary {
        ok: diagnostics.is_empty(),
        messages,
        terms,
        diagnostics,
    }
}

fn collect_ftl_vars(text: &str, out: &mut Vec<String>) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'$' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'-' || bytes[end] == b'_')
            {
                end += 1;
            }
            if end > start {
                let var = text[start..end].to_string();
                if !out.contains(&var) {
                    out.push(var);
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
}

/// Parse Mozilla Fluent `.ftl` into a lossless skeleton-backed `Document`.
pub fn parse_ftl_doc(text: &str) -> Result<Document> {
    let bom = text.starts_with('\u{feff}');
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut units = Vec::new();
    let mut raw_skel = String::with_capacity(body.len());
    let mut slots = Vec::new();

    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if !trimmed.starts_with(' ')
            && !trimmed.starts_with('\t')
            && !trimmed.starts_with('#')
            && let Some((lhs, rhs)) = trimmed.split_once('=')
            && !rhs.trim().is_empty()
        {
            let id = lhs.trim();
            let bare = id.trim_start_matches('-');
            let valid_id = !bare.is_empty()
                && bare.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && bare
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            // Avoid breaking multiline select expressions `{ $var ->` on single-line slots
            if valid_id && !rhs.trim_end().ends_with("->") {
                let uid = format!("u{}", units.len() + 1);
                let marker = format!("__BIFOLIO_FTL_SLOT_{uid}__");
                let val = rhs.trim();
                units.push(TranslationUnit {
                    id: uid.clone(),
                    key: Some(id.to_string()),
                    context: None,
                    segments: vec![Segment {
                        id: "s1".to_string(),
                        unit_id: Some(uid.clone()),
                        source: RichText::plain(val),
                        target: None,
                        state: SegmentState::Initial,
                        sub_state: None,
                        locked: false,
                        approved: false,
                        match_origin: None,
                        match_score: None,
                        notes: Vec::new(),
                        metadata: BTreeMap::new(),
                    }],
                    notes: Vec::new(),
                    plurals: None,
                    max_length: None,
                    max_width_px: None,
                    translate: true,
                    metadata: BTreeMap::new(),
                });
                slots.push(SkeletonSlot {
                    marker: marker.clone(),
                    unit_id: uid,
                    plural_category: None,
                });
                let ending = if line.ends_with("\r\n") {
                    "\r\n"
                } else if line.ends_with('\n') {
                    "\n"
                } else {
                    ""
                };
                raw_skel.push_str(&format!("{id} = {marker}{ending}"));
                continue;
            }
        }
        raw_skel.push_str(line);
    }

    Ok(Document {
        id: "ftl-doc".to_string(),
        source_format: SourceFormat::FluentFtl,
        source_locale: LocaleId::parse("en")?,
        target_locale: None,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "messages.ftl".to_string(),
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: Some(Skeleton {
            format: SourceFormat::FluentFtl,
            raw: raw_skel,
            encoding: "UTF-8".to_string(),
            line_ending: detect_line_ending(body),
            bom,
            slots,
        }),
        metadata: BTreeMap::new(),
    })
}

/// Emit a `Document` as Mozilla Fluent `.ftl`, using its lossless skeleton when present.
pub fn emit_ftl(doc: &Document) -> String {
    if let Some(ref skel) = doc.skeleton
        && skel.format == SourceFormat::FluentFtl
    {
        let out = apply_skeleton(doc, skel);
        return if skel.bom {
            format!("\u{feff}{out}")
        } else {
            out
        };
    }
    let mut out = String::new();
    for file in &doc.files {
        for unit in &file.units {
            let key = unit.key.as_deref().unwrap_or(&unit.id);
            let val = unit_preferred_text(unit);
            out.push_str(&format!("{key} = {val}\n"));
        }
    }
    out
}
