//! Category 7: Consistency & Completeness QA checks (`LQA-COMP-001` .. `LQA-CONS-002`).

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::Document;

use crate::context::{IssueSink, SegmentCtx, is_cjk_locale, mask_non_prose};
use crate::icu::extract_icu_prose;
use crate::rules;

/// Run per-segment completeness, untranslated copy, truncation, and duplicate-word checks.
pub fn check_segment_completeness(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    check_untranslated_copy(ctx, sink);
    check_severe_truncation(ctx, sink);
    check_duplicate_words(ctx, sink);
}

fn extract_prose_words(text: &str) -> Vec<String> {
    let base = extract_icu_prose(text).unwrap_or_else(|| text.to_string());
    let masked = mask_non_prose(&base);
    masked
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn check_untranslated_copy(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let Some(trg_loc) = ctx.target_locale else {
        return;
    };
    if ctx.source_locale.same_language(trg_loc) {
        return;
    }

    let src_trim = ctx.source_text.trim();
    let trg_trim = ctx.target_text.trim();
    if src_trim.is_empty() || src_trim != trg_trim {
        return;
    }

    // Extract natural-language prose words (excluding placeholders, ICU keywords, tags, URLs, emails, numbers).
    let prose_words = extract_prose_words(src_trim);
    let prose_chars: usize = prose_words.iter().map(|w| w.chars().count()).sum();

    // Exempt short UI labels, brands, acronyms, cognates (e.g. `Support: help@example.com`,
    // French `{count, plural, one {# message} other {# messages}}`).
    if prose_words.len() >= 4 && prose_chars >= 20 {
        sink.emit_seg(
            ctx,
            rules::COMP_UNTRANSLATED_COPY,
            format!(
                "Target is identical to {} source text in {} translation",
                ctx.source_locale.canonical(),
                trg_loc.canonical()
            ),
            None,
            None,
        );
    }
}

fn check_severe_truncation(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    if ctx.is_icu_plural {
        return;
    }
    let src_prose = mask_non_prose(ctx.source_text);
    let trg_prose = mask_non_prose(ctx.target_text);

    let src_words = src_prose.split_whitespace().count();
    let src_chars = src_prose.trim().chars().count();
    let trg_chars = trg_prose.trim().chars().count();

    if src_words < 6 || src_chars < 40 || trg_chars == 0 {
        return;
    }

    let min_ratio = if ctx.target_locale.is_some_and(is_cjk_locale) {
        0.12
    } else {
        0.25
    };

    let ratio = trg_chars as f32 / src_chars as f32;
    if ratio < min_ratio {
        sink.emit_seg(
            ctx,
            rules::COMP_TRUNCATED,
            format!(
                "Target appears severely truncated ({trg_chars} chars vs {src_chars} source chars, {:.0}%)",
                ratio * 100.0
            ),
            None,
            None,
        );
    }
}

/// Detect consecutive accidentally doubled words (e.g., `the the`, `Den den`, `le le`)
/// separated solely by horizontal whitespace without punctuation.
fn check_duplicate_words(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    // Check inside each ICU branch or plain text separately so adjacent branches don't merge
    let masked = mask_non_prose(ctx.target_text);

    let mut prev_word: Option<String> = None;
    let mut prev_end = 0usize;

    let mut idx = 0usize;
    let bytes = masked.as_bytes();
    while idx < bytes.len() {
        let ch = masked[idx..].chars().next().unwrap();
        if ch.is_alphabetic() {
            let start = idx;
            while idx < bytes.len() {
                let c = masked[idx..].chars().next().unwrap();
                if c.is_alphabetic() {
                    idx += c.len_utf8();
                } else {
                    break;
                }
            }
            let word_raw = &masked[start..idx];
            let word_low = word_raw.to_lowercase();

            if let Some(ref prev) = prev_word {
                let between = &masked[prev_end..start];
                let only_spaces =
                    !between.is_empty() && between.chars().all(|c| c == ' ' || c == '\u{00A0}');
                if only_spaces
                    && word_low == *prev
                    && word_low.chars().count() >= 2
                    && !is_allowed_reduplication(&word_low)
                {
                    sink.emit_seg(
                        ctx,
                        rules::COMP_DUPLICATE_WORD,
                        format!("Repeated consecutive word '{word_raw}' in target"),
                        Some((start, idx)),
                        None,
                    );
                    return;
                }
            }
            prev_word = Some(word_low);
            prev_end = idx;
        } else {
            idx += ch.len_utf8();
        }
    }
}

fn is_allowed_reduplication(word_lower: &str) -> bool {
    matches!(
        word_lower,
        "had" | "that" | "bon" | "ha" | "bye" | "blah" | "can" | "cous" | "no" | "so" | "very"
    )
}

/// Document-level cross-segment consistency checks (`LQA-CONS-001` & `LQA-CONS-002`).
pub fn check_document_consistency(doc: &Document, sink: &mut IssueSink<'_>) {
    // Map `(normalized_source, context)` -> list of `(file_id, unit_id, seg_id, normalized_target, raw_src, raw_trg)`
    type Entry<'a> = (&'a str, &'a str, &'a str, String, String, String);
    let mut by_source: BTreeMap<(String, Option<&str>), Vec<Entry<'_>>> = BTreeMap::new();
    let mut by_target: BTreeMap<(String, Option<&str>), Vec<Entry<'_>>> = BTreeMap::new();

    let mut total_translated = 0usize;
    for (file, unit, seg) in doc.all_segments() {
        if !unit.translate {
            continue;
        }
        let Some(ref trg_rt) = seg.target else {
            continue;
        };
        let src = seg.source.plain_text();
        let trg = trg_rt.plain_text();
        let src_norm = normalize_ws(&src);
        let trg_norm = normalize_ws(&trg);
        if src_norm.is_empty() || trg_norm.is_empty() {
            continue;
        }
        total_translated += 1;

        let ctx_key = unit.context.as_deref();
        by_source
            .entry((src_norm.clone(), ctx_key))
            .or_default()
            .push((
                file.id.as_str(),
                unit.id.as_str(),
                seg.id.as_str(),
                trg_norm.clone(),
                src.clone(),
                trg.clone(),
            ));
        by_target.entry((trg_norm, ctx_key)).or_default().push((
            file.id.as_str(),
            unit.id.as_str(),
            seg.id.as_str(),
            src_norm,
            src,
            trg,
        ));
    }

    if total_translated < 2 {
        return;
    }

    // LQA-CONS-001: Same source -> different targets
    for ((src_norm, _), entries) in &by_source {
        if entries.len() < 2 {
            continue;
        }
        let distinct_targets: BTreeSet<&str> = entries.iter().map(|e| e.3.as_str()).collect();
        if distinct_targets.len() > 1 {
            // Flag subsequent conflicting occurrences
            let canonical = entries[0].3.as_str();
            for (fid, uid, sid, trg_norm, raw_src, raw_trg) in &entries[1..] {
                if trg_norm != canonical {
                    sink.emit(
                        rules::CONS_TARGET_INCONSISTENT,
                        fid,
                        uid,
                        sid,
                        format!(
                            "Inconsistent translation for repeated source '{src_norm}': '{raw_trg}' vs '{canonical}'"
                        ),
                        Some(raw_src),
                        Some(raw_trg),
                        None,
                        Some(canonical.to_string()),
                    );
                }
            }
        }
    }

    // LQA-CONS-002: Distinct multi-word sources -> identical target
    for ((trg_norm, _), entries) in &by_target {
        if entries.len() < 2 || trg_norm.split_whitespace().count() < 2 {
            continue;
        }
        let distinct_sources: BTreeSet<&str> = entries.iter().map(|e| e.3.as_str()).collect();
        if distinct_sources.len() > 1 {
            let first_src = entries[0].3.as_str();
            for (fid, uid, sid, src_norm, raw_src, raw_trg) in &entries[1..] {
                if src_norm != first_src {
                    sink.emit(
                        rules::CONS_SOURCE_INCONSISTENT,
                        fid,
                        uid,
                        sid,
                        format!(
                            "Distinct source segments ('{first_src}' vs '{src_norm}') share identical target '{trg_norm}'"
                        ),
                        Some(raw_src),
                        Some(raw_trg),
                        None,
                        None,
                    );
                }
            }
        }
    }
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
