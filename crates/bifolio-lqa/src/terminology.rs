//! Category 5: TBX Terminology & Glossary QA checks (`LQA-TERM-001` .. `LQA-TERM-003`).
//!
//! Performs word-boundary-aware source term detection, morphologically tolerant
//! target term verification (supporting compounds and inflections such as German
//! `Festplatten-Verschlüsselung` or `Übersicht-Kennzahlen`), forbidden / Do-Not-Use
//! term violation detection, and Do-Not-Translate (DNT) enforcement.

use bifolio_core::{Glossary, GlossaryTerm};

use crate::context::{IssueSink, SegmentCtx, mask_non_prose};
use crate::icu::extract_icu_prose;
use crate::rules;

/// Run all TBX glossary checks on a segment.
pub fn check_terminology(ctx: &SegmentCtx<'_>, glossary: &Glossary, sink: &mut IssueSink<'_>) {
    let Some(trg_loc) = ctx.target_locale else {
        return;
    };

    let src_prose = prose_text(ctx.source_text);
    let trg_prose = prose_text(ctx.target_text);

    for entry in &glossary.entries {
        // 1. Forbidden / Do-Not-Use target terms (always enforced in target locale!)
        for term in &entry.terms {
            if term.forbidden
                && term.locale.same_language(trg_loc)
                && !term.term.trim().is_empty()
                && contains_term_boundary(&trg_prose, &term.term, term.case_sensitive)
            {
                let preferred = entry
                    .terms
                    .iter()
                    .find(|t| !t.forbidden && t.locale.same_language(trg_loc))
                    .map(|t| t.term.clone());
                let msg = match preferred {
                    Some(ref pref) => format!(
                        "Forbidden glossary term '{}' used in target; use '{}' instead",
                        term.term, pref
                    ),
                    None => format!("Forbidden glossary term '{}' used in target", term.term),
                };
                sink.emit_seg(ctx, rules::TERM_FORBIDDEN, msg, None, preferred);
            }
        }

        // 2. Check if any non-forbidden source term appears in source prose
        let matched_src: Option<&GlossaryTerm> = entry.terms.iter().find(|t| {
            !t.forbidden
                && t.locale.same_language(ctx.source_locale)
                && !t.term.trim().is_empty()
                && contains_source_term(&src_prose, &t.term, t.case_sensitive)
        });
        let Some(src_term) = matched_src else {
            continue;
        };

        // 3. Do-Not-Translate (DNT) check
        let is_dnt = entry
            .metadata
            .get("dnt")
            .or_else(|| entry.metadata.get("do_not_translate"))
            .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
            || src_term.notes.iter().any(|n| {
                n.eq_ignore_ascii_case("dnt") || n.to_ascii_lowercase().contains("do not translate")
            });

        if is_dnt {
            if !contains_target_term(&trg_prose, &src_term.term, src_term.case_sensitive) {
                sink.emit_seg(
                    ctx,
                    rules::TERM_DNT_VIOLATION,
                    format!(
                        "Do-Not-Translate term '{}' must be preserved unmodified in target",
                        src_term.term
                    ),
                    None,
                    Some(src_term.term.clone()),
                );
            }
            continue;
        }

        // 4. Required target term adherence
        let expected: Vec<&GlossaryTerm> = entry
            .terms
            .iter()
            .filter(|t| {
                !t.forbidden && t.locale.same_language(trg_loc) && !t.term.trim().is_empty()
            })
            .collect();
        if expected.is_empty() {
            continue;
        }

        let satisfied = expected
            .iter()
            .any(|t| contains_target_term(&trg_prose, &t.term, t.case_sensitive));
        if !satisfied {
            let names: Vec<&str> = expected.iter().map(|t| t.term.as_str()).collect();
            sink.emit_seg(
                ctx,
                rules::TERM_MISSING,
                format!(
                    "Source term '{}' requires glossary target term {:?}, not found in target",
                    src_term.term, names
                ),
                None,
                expected.first().map(|t| t.term.clone()),
            );
        }
    }
}

fn prose_text(text: &str) -> String {
    let base = extract_icu_prose(text).unwrap_or_else(|| text.to_string());
    mask_non_prose(&base)
}

/// Match source term on Unicode word boundaries (with optional simple English plural `-s`/`-es`
/// when case-insensitive and term length >= 4).
fn contains_source_term(haystack: &str, needle: &str, case_sensitive: bool) -> bool {
    if contains_term_boundary(haystack, needle, case_sensitive) {
        return true;
    }
    if !case_sensitive && needle.chars().count() >= 4 && !needle.contains(' ') {
        let plural_s = format!("{needle}s");
        if contains_term_boundary(haystack, &plural_s, false) {
            return true;
        }
        if needle.ends_with('y') && needle.len() >= 4 {
            let plural_ies = format!("{}ies", &needle[..needle.len() - 1]);
            if contains_term_boundary(haystack, &plural_ies, false) {
                return true;
            }
        }
    }
    false
}

/// Match target term allowing compound words and inflectional suffixes (e.g., German
/// `Festplatten-Verschlüsselung`, `Übersicht-Kennzahlen`, `Arbeitsbereichs`).
fn contains_target_term(haystack: &str, needle: &str, case_sensitive: bool) -> bool {
    if case_sensitive {
        haystack.contains(needle)
    } else {
        haystack.to_lowercase().contains(&needle.to_lowercase())
    }
}

/// Unicode word-boundary aware match (for non-CJK scripts; substring for CJK).
fn contains_term_boundary(haystack: &str, needle: &str, case_sensitive: bool) -> bool {
    let is_cjk = needle.chars().any(is_cjk_char);
    if is_cjk {
        return if case_sensitive {
            haystack.contains(needle)
        } else {
            haystack.to_lowercase().contains(&needle.to_lowercase())
        };
    }

    let (h, n) = if case_sensitive {
        (haystack.to_string(), needle.to_string())
    } else {
        (haystack.to_lowercase(), needle.to_lowercase())
    };
    if n.is_empty() {
        return false;
    }

    let mut search_from = 0usize;
    while let Some(rel) = h[search_from..].find(&n) {
        let start = search_from + rel;
        let end = start + n.len();

        let left_ok = h[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let right_ok = h[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');

        if left_ok && right_ok {
            return true;
        }
        let step = h[start..].chars().next().map_or(1, char::len_utf8);
        search_from = start + step;
    }
    false
}

fn is_cjk_char(c: char) -> bool {
    matches!(
        c as u32,
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF
    )
}
