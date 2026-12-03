//! Category 3: Format placeholder QA checks (`LQA-PH-001` .. `LQA-PH-006`).
//!
//! Supports C/POSIX/Apple printf (`%s`, `%d`, `%.2f`, `%lld`, `%@`, `%%`),
//! Android/POSIX positional printf (`%1$s`, `%2$d`, `%1$@`),
//! Python named printf (`%(name)s`), Mustache/i18next (`{{var}}`),
//! ES/shell dollar-brace (`${var}`), Mozilla Fluent (`{$var}`), and Ruby (`%{var}`).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use regex::Regex;

use crate::context::{IssueSink, SegmentCtx};
use crate::rules;

#[derive(Debug, Clone, PartialEq, Eq)]
struct NamedPlaceholder {
    family: &'static str,
    name: String,
    ty: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExtractedPlaceholders {
    /// Non-positional printf placeholders in left-to-right order: `(canonical_type, raw, span)`.
    seq_printf: Vec<(String, String, (usize, usize))>,
    /// Positional printf placeholders: `(index, canonical_type, raw, span)`.
    pos_printf: Vec<(usize, String, String, (usize, usize))>,
    /// Named placeholders (`%(k)s`, `{{k}}`, `${k}`, `{$k}`, `%{k}`).
    named: Vec<NamedPlaceholder>,
    /// Malformed / accidentally spaced placeholder hits: `(raw, span)`.
    corrupted: Vec<(String, (usize, usize))>,
}

/// Run all placeholder checks on a segment.
pub fn check_placeholders(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src = extract_all(ctx.source_text);
    let trg = extract_all(ctx.target_text);

    // 1. Corrupted / spaced placeholders in target (e.g., `% s`, `% d`, unclosed `{{var}`)
    // Only flag spaced `% s` when source actually has printf or target isn't a numeric percentage
    for (raw, span) in &trg.corrupted {
        let is_in_src = src.corrupted.iter().any(|(r, _)| r == raw);
        if !is_in_src {
            sink.emit_seg(
                ctx,
                rules::PH_CORRUPTED,
                format!("Corrupted or malformed placeholder syntax '{raw}' in target"),
                Some(*span),
                None,
            );
        }
    }

    // 2. Named placeholders: Python `%(k)s`, Mustache `{{k}}`, Dollar `${k}`, Fluent `{$k}`, Ruby `%{k}`
    check_named_placeholders(&src.named, &trg.named, ctx, sink);

    // 3. Printf placeholders (handling seamless promotion of non-positional -> positional!)
    check_printf_placeholders(&src, &trg, ctx, sink);
}

fn check_named_placeholders(
    src_named: &[NamedPlaceholder],
    trg_named: &[NamedPlaceholder],
    ctx: &SegmentCtx<'_>,
    sink: &mut IssueSink<'_>,
) {
    if src_named.is_empty() && trg_named.is_empty() {
        return;
    }

    type Key<'a> = (&'a str, &'a str, Option<&'a str>);
    let mut src_counts: BTreeMap<Key<'_>, usize> = BTreeMap::new();
    let mut trg_counts: BTreeMap<Key<'_>, usize> = BTreeMap::new();

    for p in src_named {
        *src_counts
            .entry((p.family, p.name.as_str(), p.ty.as_deref()))
            .or_insert(0) += 1;
    }
    for p in trg_named {
        *trg_counts
            .entry((p.family, p.name.as_str(), p.ty.as_deref()))
            .or_insert(0) += 1;
    }

    for (&key, &s_cnt) in &src_counts {
        let t_cnt = trg_counts.get(&key).copied().unwrap_or(0);
        if t_cnt == 0 || (!ctx.is_icu_plural && t_cnt < s_cnt) {
            sink.emit_seg(
                ctx,
                rules::PH_NAMED_MISMATCH,
                format!("Missing {} placeholder '{}' in target", key.0, key.1),
                None,
                None,
            );
        }
    }
    for (&key, &t_cnt) in &trg_counts {
        let s_cnt = src_counts.get(&key).copied().unwrap_or(0);
        if s_cnt == 0 || (!ctx.is_icu_plural && t_cnt > s_cnt) {
            sink.emit_seg(
                ctx,
                rules::PH_NAMED_MISMATCH,
                format!(
                    "Unexpected extra {} placeholder '{}' in target",
                    key.0, key.1
                ),
                None,
                None,
            );
        }
    }
}

fn check_printf_placeholders(
    src: &ExtractedPlaceholders,
    trg: &ExtractedPlaceholders,
    ctx: &SegmentCtx<'_>,
    sink: &mut IssueSink<'_>,
) {
    let src_has_seq = !src.seq_printf.is_empty();
    let src_has_pos = !src.pos_printf.is_empty();
    let trg_has_seq = !trg.seq_printf.is_empty();
    let trg_has_pos = !trg.pos_printf.is_empty();

    if !src_has_seq && !src_has_pos && !trg_has_seq && !trg_has_pos {
        return;
    }

    // Case A: Source uses non-positional printf (`%s`, `%d`), target upgraded to positional (`%2$d ... %1$s`).
    // This is valid in gettext/POSIX as long as every 1..=N index maps to the matching source type!
    if src_has_seq && !src_has_pos && trg_has_pos && !trg_has_seq {
        let expected: BTreeMap<usize, &str> = src
            .seq_printf
            .iter()
            .enumerate()
            .map(|(i, (ty, _, _))| (i + 1, ty.as_str()))
            .collect();
        compare_positional_maps(&expected, &trg.pos_printf, ctx, sink);
        return;
    }

    // Case B: Positional printf in source (e.g. Android `%1$d`, `%2$d`)
    if src_has_pos || trg_has_pos {
        let mut src_map: BTreeMap<usize, &str> = BTreeMap::new();
        for (idx, ty, _, _) in &src.pos_printf {
            src_map.insert(*idx, ty.as_str());
        }
        compare_positional_maps(&src_map, &trg.pos_printf, ctx, sink);
    }

    // Case C: Non-positional printf in source or target (`%s`, `%d`, `%.2f`, `%@`)
    if src_has_seq || trg_has_seq {
        if trg.seq_printf.len() < src.seq_printf.len() {
            let missing_raw: Vec<&str> = src.seq_printf[trg.seq_printf.len()..]
                .iter()
                .map(|(_, r, _)| r.as_str())
                .collect();
            sink.emit_seg(
                ctx,
                rules::PH_MISSING,
                format!(
                    "Missing printf placeholder(s) in target: source has {}, target has {} (e.g. {missing_raw:?})",
                    src.seq_printf.len(),
                    trg.seq_printf.len()
                ),
                None,
                None,
            );
        } else if trg.seq_printf.len() > src.seq_printf.len() {
            let extra_raw: Vec<&str> = trg.seq_printf[src.seq_printf.len()..]
                .iter()
                .map(|(_, r, _)| r.as_str())
                .collect();
            sink.emit_seg(
                ctx,
                rules::PH_EXTRA,
                format!(
                    "Extra printf placeholder(s) in target: source has {}, target has {} ({extra_raw:?})",
                    src.seq_printf.len(),
                    trg.seq_printf.len()
                ),
                None,
                None,
            );
        } else {
            // Same count: positional argument order & types MUST match!
            for (pos, ((s_ty, s_raw, _), (t_ty, t_raw, t_span))) in
                src.seq_printf.iter().zip(trg.seq_printf.iter()).enumerate()
            {
                if s_ty != t_ty {
                    sink.emit_seg(
                        ctx,
                        rules::PH_TYPE_OR_ORDER,
                        format!(
                            "Printf placeholder #{} type mismatch: source expects '{s_raw}' ({s_ty}), target has '{t_raw}' ({t_ty})",
                            pos + 1
                        ),
                        Some(*t_span),
                        Some(s_raw.clone()),
                    );
                }
            }
        }
    }
}

fn compare_positional_maps(
    expected: &BTreeMap<usize, &str>,
    trg_pos: &[(usize, String, String, (usize, usize))],
    ctx: &SegmentCtx<'_>,
    sink: &mut IssueSink<'_>,
) {
    let mut trg_map: BTreeMap<usize, (&str, &str, (usize, usize))> = BTreeMap::new();
    for (idx, ty, raw, span) in trg_pos {
        trg_map.insert(*idx, (ty.as_str(), raw.as_str(), *span));
    }

    for (&idx, &s_ty) in expected {
        match trg_map.get(&idx) {
            None => {
                sink.emit_seg(
                    ctx,
                    rules::PH_POSITIONAL_MISMATCH,
                    format!("Missing positional placeholder '%{idx}${s_ty}' in target"),
                    None,
                    Some(format!("%{idx}${s_ty}")),
                );
            }
            Some(&(t_ty, t_raw, t_span)) if t_ty != s_ty => {
                sink.emit_seg(
                    ctx,
                    rules::PH_POSITIONAL_MISMATCH,
                    format!(
                        "Positional placeholder #{idx} type mismatch: source expects '{s_ty}', target has '{t_raw}' ({t_ty})"
                    ),
                    Some(t_span),
                    Some(format!("%{idx}${s_ty}")),
                );
            }
            _ => {}
        }
    }

    for (&idx, &(_, t_raw, t_span)) in &trg_map {
        if !expected.contains_key(&idx) {
            sink.emit_seg(
                ctx,
                rules::PH_POSITIONAL_MISMATCH,
                format!("Unexpected extra positional placeholder '{t_raw}' in target"),
                Some(t_span),
                None,
            );
        }
    }
}

fn canonical_printf_type(spec: &str) -> String {
    let last = spec.chars().last().unwrap_or('s');
    match last {
        'i' | 'd' => "d".to_string(),
        'u' => "u".to_string(),
        'x' | 'X' => "x".to_string(),
        'o' => "o".to_string(),
        'f' | 'F' | 'e' | 'E' | 'g' | 'G' | 'a' | 'A' => "f".to_string(),
        's' => "s".to_string(),
        'c' => "c".to_string(),
        'p' => "p".to_string(),
        '@' => "@".to_string(),
        other => other.to_string(),
    }
}

fn extract_all(text: &str) -> ExtractedPlaceholders {
    static RE_FLUENT: OnceLock<Regex> = OnceLock::new();
    static RE_MUSTACHE: OnceLock<Regex> = OnceLock::new();
    static RE_DOLLAR: OnceLock<Regex> = OnceLock::new();
    static RE_RUBY: OnceLock<Regex> = OnceLock::new();
    static RE_PYTHON: OnceLock<Regex> = OnceLock::new();
    static RE_ANDROID_POS: OnceLock<Regex> = OnceLock::new();
    static RE_PRINTF: OnceLock<Regex> = OnceLock::new();
    static RE_SPACED_PRINTF: OnceLock<Regex> = OnceLock::new();
    static RE_BROKEN_BRACES: OnceLock<Regex> = OnceLock::new();

    let re_fluent =
        RE_FLUENT.get_or_init(|| Regex::new(r"\{\$([A-Za-z_][A-Za-z0-9_-]*)\}").unwrap());
    let re_mustache = RE_MUSTACHE
        .get_or_init(|| Regex::new(r"\{\{\s*([A-Za-z_][A-Za-z0-9_.-]*)\s*\}\}").unwrap());
    let re_dollar =
        RE_DOLLAR.get_or_init(|| Regex::new(r"\$\{([A-Za-z_][A-Za-z0-9_.-]*)\}").unwrap());
    let re_ruby = RE_RUBY.get_or_init(|| Regex::new(r"%\{([A-Za-z_][A-Za-z0-9_.-]*)\}").unwrap());
    let re_python = RE_PYTHON.get_or_init(|| {
        Regex::new(r"%\(([A-Za-z_][A-Za-z0-9_]*)\)([+#0\-]*[0-9]*(?:\.[0-9]+)?(?:hh|h|ll|l)?[sdifuxXoegEGcpaA@])").unwrap()
    });
    let re_android_pos = RE_ANDROID_POS.get_or_init(|| {
        Regex::new(
            r"%([0-9]+)\$([+#0\-]*[0-9]*(?:\.[0-9]+)?(?:hh|h|ll|l|j|z|t|L)?[sdifuxXoegEGcpaA@])",
        )
        .unwrap()
    });
    let re_printf = RE_PRINTF.get_or_init(|| {
        Regex::new(r"%([+#0\-]*[0-9]*(?:\.[0-9]+)?(?:hh|h|ll|l|j|z|t|L)?[sdifuxXoegEGcpaA@])")
            .unwrap()
    });
    // Spaced printf like `% s` or `% d` where the specifier letter is standalone (not a word like `25 % de`)
    let re_spaced_printf = RE_SPACED_PRINTF
        .get_or_init(|| Regex::new(r"%\s+([sdifuxXoeg@])(?:\b|[^A-Za-z0-9_]|$)").unwrap());
    let re_broken_braces = RE_BROKEN_BRACES.get_or_init(|| {
        Regex::new(r"\{\{\s*[A-Za-z_][A-Za-z0-9_.-]*\s*\}(?:[^}]|$)|\{\s+\$[A-Za-z_][A-Za-z0-9_-]*\}|\$\{\s+[A-Za-z_][A-Za-z0-9_.-]*\}").unwrap()
    });

    let mut claimed: Vec<(usize, usize)> = Vec::new();
    let mut out = ExtractedPlaceholders {
        seq_printf: Vec::new(),
        pos_printf: Vec::new(),
        named: Vec::new(),
        corrupted: Vec::new(),
    };

    // First claim URL percent-escapes (`%20`, `%2F`) and escaped `%%` so they aren't parsed as printf
    let bytes = text.as_bytes();
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes[idx] == b'%' && idx + 1 < bytes.len() && bytes[idx + 1] == b'%' {
            claimed.push((idx, idx + 2));
            idx += 2;
            continue;
        }
        idx += 1;
    }

    // Claim URLs so `%20` / `%3F` inside URLs are ignored
    static RE_URL: OnceLock<Regex> = OnceLock::new();
    let re_url = RE_URL.get_or_init(|| Regex::new(r"https?://[^\s<>)\x22']+").unwrap());
    for m in re_url.find_iter(text) {
        claimed.push((m.start(), m.end()));
    }

    let overlaps = |claimed: &[(usize, usize)], s: usize, e: usize| -> bool {
        claimed.iter().any(|&(cs, ce)| s < ce && cs < e)
    };

    for cap in re_fluent.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if !overlaps(&claimed, m.start(), m.end()) {
            claimed.push((m.start(), m.end()));
            out.named.push(NamedPlaceholder {
                family: "Fluent",
                name: cap[1].to_string(),
                ty: None,
            });
        }
    }

    for cap in re_mustache.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if !overlaps(&claimed, m.start(), m.end()) {
            claimed.push((m.start(), m.end()));
            out.named.push(NamedPlaceholder {
                family: "double-brace",
                name: cap[1].to_string(),
                ty: None,
            });
        }
    }

    for cap in re_dollar.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if !overlaps(&claimed, m.start(), m.end()) {
            claimed.push((m.start(), m.end()));
            out.named.push(NamedPlaceholder {
                family: "dollar-brace",
                name: cap[1].to_string(),
                ty: None,
            });
        }
    }

    for cap in re_ruby.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if !overlaps(&claimed, m.start(), m.end()) {
            claimed.push((m.start(), m.end()));
            out.named.push(NamedPlaceholder {
                family: "Ruby",
                name: cap[1].to_string(),
                ty: None,
            });
        }
    }

    for cap in re_python.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if !overlaps(&claimed, m.start(), m.end()) {
            claimed.push((m.start(), m.end()));
            out.named.push(NamedPlaceholder {
                family: "Python",
                name: cap[1].to_string(),
                ty: Some(canonical_printf_type(&cap[2])),
            });
        }
    }

    for cap in re_android_pos.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if !overlaps(&claimed, m.start(), m.end()) {
            claimed.push((m.start(), m.end()));
            if let Ok(pos) = cap[1].parse::<usize>() {
                out.pos_printf.push((
                    pos,
                    canonical_printf_type(&cap[2]),
                    m.as_str().to_string(),
                    (m.start(), m.end()),
                ));
            }
        }
    }

    for cap in re_printf.captures_iter(text) {
        let m = cap.get(0).unwrap();
        if overlaps(&claimed, m.start(), m.end()) {
            continue;
        }
        // Avoid false positives on percentages immediately preceded by digits like `50%off`
        if m.start() > 0 && bytes[m.start() - 1].is_ascii_digit() {
            continue;
        }
        // Avoid matching `%a` inside something followed immediately by alphabetic chars unless valid
        // Note: in prose `"%s,"` or `"%d."` or `"%s "` next byte is non-alphabetic,
        // while `"%dpx"` or `"%s-based"` can occur in C strings, so only reject when preceded by digit.
        claimed.push((m.start(), m.end()));
        out.seq_printf.push((
            canonical_printf_type(&cap[1]),
            m.as_str().to_string(),
            (m.start(), m.end()),
        ));
    }

    for cap in re_spaced_printf.captures_iter(text) {
        let m = cap.get(0).unwrap();
        let spec_m = cap.get(1).unwrap();
        let span = (m.start(), spec_m.end());
        if overlaps(&claimed, span.0, span.1) {
            continue;
        }
        // Skip French percentages like `25 % d...` preceded by a digit (with optional space)
        let prefix = text[..m.start()].trim_end();
        if prefix.bytes().last().is_some_and(|b| b.is_ascii_digit()) {
            continue;
        }
        // Ensure the specifier letter is not the start of a normal word (e.g. `% de`)
        if spec_m.end() < bytes.len() && bytes[spec_m.end()].is_ascii_alphabetic() {
            continue;
        }
        out.corrupted.push((text[span.0..span.1].to_string(), span));
    }

    for m in re_broken_braces.find_iter(text) {
        if !overlaps(&claimed, m.start(), m.end()) {
            out.corrupted
                .push((m.as_str().to_string(), (m.start(), m.end())));
        }
    }

    out
}
