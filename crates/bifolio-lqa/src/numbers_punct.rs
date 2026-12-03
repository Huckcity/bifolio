//! Category 4: Numbers, currencies, URLs, emails, escapes, whitespace, punctuation & control
//! character QA checks (`LQA-NUM-001` .. `LQA-PUNCT-003`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use bifolio_core::LocaleId;
use regex::Regex;

use crate::context::{
    IssueSink, SegmentCtx, is_bidi_control, is_comma_decimal_locale, mask_non_prose,
};
use crate::icu::extract_icu_prose;
use crate::rules;

/// Run all Category 4 checks against a segment.
pub fn check_numbers_and_punctuation(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    check_urls(ctx, sink);
    check_emails(ctx, sink);
    check_numbers(ctx, sink);
    check_currencies(ctx, sink);
    check_escapes(ctx, sink);
    check_whitespace(ctx, sink);
    check_end_punctuation(ctx, sink);
    check_balanced_delimiters(ctx, sink);
    check_control_chars(ctx, sink);
}

// ---------------------------------------------------------------------------
// URLs & Emails
// ---------------------------------------------------------------------------

fn extract_urls(text: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"https?://[^\s<>\x22']+").unwrap());
    re.find_iter(text)
        .map(|m| trim_trailing_url_punct(m.as_str()).to_string())
        .filter(|u| u.len() > "http://".len())
        .collect()
}

fn trim_trailing_url_punct(mut s: &str) -> &str {
    while let Some(last) = s.chars().last() {
        let should_strip = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '。' | '，' | '；' | '！' | '？' => true,
            ')' => {
                let opens = s.chars().filter(|&c| c == '(').count();
                let closes = s.chars().filter(|&c| c == ')').count();
                closes > opens
            }
            ']' => {
                let opens = s.chars().filter(|&c| c == '[').count();
                let closes = s.chars().filter(|&c| c == ']').count();
                closes > opens
            }
            _ => false,
        };
        if should_strip {
            s = &s[..s.len() - last.len_utf8()];
        } else {
            break;
        }
    }
    s
}

fn check_urls(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src_urls: BTreeSet<String> = extract_urls(ctx.source_text).into_iter().collect();
    let trg_urls: BTreeSet<String> = extract_urls(ctx.target_text).into_iter().collect();
    if src_urls != trg_urls {
        let missing: Vec<&String> = src_urls.difference(&trg_urls).collect();
        let extra: Vec<&String> = trg_urls.difference(&src_urls).collect();
        sink.emit_seg(
            ctx,
            rules::URL_MISMATCH,
            format!(
                "URL mismatch between source and target (missing={missing:?}, extra={extra:?})"
            ),
            None,
            missing.first().map(|u| (*u).clone()),
        );
    }
}

fn extract_emails(text: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE
        .get_or_init(|| Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b").unwrap());
    re.find_iter(text)
        .map(|m| m.as_str().to_ascii_lowercase())
        .collect()
}

fn check_emails(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src_emails: BTreeSet<String> = extract_emails(ctx.source_text).into_iter().collect();
    let trg_emails: BTreeSet<String> = extract_emails(ctx.target_text).into_iter().collect();
    if src_emails != trg_emails {
        let missing: Vec<&String> = src_emails.difference(&trg_emails).collect();
        let extra: Vec<&String> = trg_emails.difference(&src_emails).collect();
        sink.emit_seg(
            ctx,
            rules::EMAIL_MISMATCH,
            format!(
                "Email address mismatch between source and target (missing={missing:?}, extra={extra:?})"
            ),
            None,
            missing.first().map(|e| (*e).clone()),
        );
    }
}

// ---------------------------------------------------------------------------
// Locale-aware Numbers
// ---------------------------------------------------------------------------

fn text_for_number_scan(text: &str) -> String {
    let base = extract_icu_prose(text).unwrap_or_else(|| {
        // Mask simple `{ident}` / `offset:N` / `=N` if ICU didn't cleanly parse
        static RE_SIMPLE_BRACE: OnceLock<Regex> = OnceLock::new();
        let re =
            RE_SIMPLE_BRACE.get_or_init(|| Regex::new(r"\{[A-Za-z_][A-Za-z0-9_-]*\}").unwrap());
        re.replace_all(text, " ").into_owned()
    });
    mask_non_prose(&base)
}

fn normalize_digits(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{0660}'..='\u{0669}' => {
                out.push(char::from_u32('0' as u32 + (c as u32 - 0x0660)).unwrap_or(c));
            }
            '\u{06F0}'..='\u{06F9}' => {
                out.push(char::from_u32('0' as u32 + (c as u32 - 0x06F0)).unwrap_or(c));
            }
            '\u{066B}' => out.push('.'), // Arabic decimal separator
            '\u{066C}' => out.push(','), // Arabic thousands separator
            _ => out.push(c),
        }
    }
    out
}

fn extract_canonical_numbers(text: &str, locale: Option<&LocaleId>) -> Vec<String> {
    static RE_NUM: OnceLock<Regex> = OnceLock::new();
    let re = RE_NUM.get_or_init(|| {
        // Match either grouped thousands (e.g. `1 234,56`, `1,234.56`, `1'234.56`) or plain numbers (`4.2`, `128`)
        Regex::new(
            r"(?:\b\d{1,3}(?:[\u{00A0}\u{202F}\u{2009} '’]\d{3})+(?:[.,]\d+)?\b|\b\d+(?:[.,]\d+)*\b)",
        )
        .unwrap()
    });
    let cleaned = normalize_digits(&text_for_number_scan(text));
    let comma_dec = locale.is_some_and(is_comma_decimal_locale);

    re.find_iter(&cleaned)
        .map(|m| canonicalize_number(m.as_str(), comma_dec))
        .collect()
}

fn canonicalize_number(raw: &str, comma_decimal_locale: bool) -> String {
    // Strip space / NBSP / apostrophe thousands separators
    let stripped: String = raw
        .chars()
        .filter(|&c| !matches!(c, ' ' | '\u{00A0}' | '\u{202F}' | '\u{2009}' | '\'' | '’'))
        .collect();

    let dot_count = stripped.bytes().filter(|&b| b == b'.').count();
    let comma_count = stripped.bytes().filter(|&b| b == b',').count();

    if dot_count > 0 && comma_count > 0 {
        // Whichever appears last is the decimal separator
        let last_dot = stripped.rfind('.').unwrap_or(0);
        let last_comma = stripped.rfind(',').unwrap_or(0);
        if last_comma > last_dot {
            // e.g. `1.234,56` -> `1234.56`
            return stripped.replace('.', "").replace(',', ".");
        } else {
            // e.g. `1,234.56` -> `1234.56`
            return stripped.replace(',', "");
        }
    }

    if dot_count > 1 {
        // Version/IP like `1.2.3` or European thousands `1.234.567`
        let parts: Vec<&str> = stripped.split('.').collect();
        if comma_decimal_locale && parts[0].len() <= 3 && parts[1..].iter().all(|p| p.len() == 3) {
            return stripped.replace('.', "");
        }
        return stripped;
    }

    if comma_count > 1 {
        // Multiple commas like `1,234,567` -> thousands separators
        let parts: Vec<&str> = stripped.split(',').collect();
        if parts[0].len() <= 3 && parts[1..].iter().all(|p| p.len() == 3) {
            return stripped.replace(',', "");
        }
        return stripped;
    }

    if comma_count == 1 {
        let mut split = stripped.split(',');
        let left = split.next().unwrap_or("");
        let right = split.next().unwrap_or("");
        if !comma_decimal_locale && left.len() <= 3 && !left.starts_with('0') && right.len() == 3 {
            // English `1,234` -> `1234`
            return format!("{left}{right}");
        }
        // Decimal comma `49,99` or `4,2` -> `49.99` / `4.2`
        return format!("{left}.{right}");
    }

    if dot_count == 1 {
        let mut split = stripped.split('.');
        let left = split.next().unwrap_or("");
        let right = split.next().unwrap_or("");
        if comma_decimal_locale && left.len() <= 3 && !left.starts_with('0') && right.len() == 3 {
            // German `1.234` -> `1234`
            return format!("{left}{right}");
        }
        return stripped;
    }

    stripped
}

fn check_numbers(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src_nums = extract_canonical_numbers(ctx.source_text, Some(ctx.source_locale));
    let trg_nums = extract_canonical_numbers(ctx.target_text, ctx.target_locale);

    if src_nums.is_empty() && trg_nums.is_empty() {
        return;
    }

    if ctx.is_icu_plural {
        let src_set: BTreeSet<&str> = src_nums.iter().map(String::as_str).collect();
        let trg_set: BTreeSet<&str> = trg_nums.iter().map(String::as_str).collect();
        let missing: Vec<&str> = src_set.difference(&trg_set).copied().collect();
        let extra: Vec<&str> = trg_set.difference(&src_set).copied().collect();
        if !missing.is_empty() {
            sink.emit_seg(
                ctx,
                rules::NUM_MISSING_OR_MISMATCH,
                format!("Missing or altered numeric values in target: {missing:?}"),
                None,
                missing.first().map(|s| (*s).to_string()),
            );
        }
        if !extra.is_empty() {
            sink.emit_seg(
                ctx,
                rules::NUM_EXTRA,
                format!("Extra numeric values in target not in source: {extra:?}"),
                None,
                None,
            );
        }
        return;
    }

    let mut src_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut trg_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for n in &src_nums {
        *src_counts.entry(n.as_str()).or_insert(0) += 1;
    }
    for n in &trg_nums {
        *trg_counts.entry(n.as_str()).or_insert(0) += 1;
    }

    let mut missing = Vec::new();
    let mut extra = Vec::new();
    for (&n, &sc) in &src_counts {
        let tc = trg_counts.get(n).copied().unwrap_or(0);
        if tc < sc {
            missing.push(n);
        }
    }
    for (&n, &tc) in &trg_counts {
        let sc = src_counts.get(n).copied().unwrap_or(0);
        if tc > sc {
            extra.push(n);
        }
    }

    if !missing.is_empty() {
        sink.emit_seg(
            ctx,
            rules::NUM_MISSING_OR_MISMATCH,
            format!(
                "Numeric value mismatch: source={src_nums:?}, target={trg_nums:?} (missing={missing:?})"
            ),
            None,
            missing.first().map(|s| (*s).to_string()),
        );
    } else if !extra.is_empty() {
        sink.emit_seg(
            ctx,
            rules::NUM_EXTRA,
            format!("Unexpected extra numeric value(s) in target: {extra:?}"),
            None,
            None,
        );
    }
}

// ---------------------------------------------------------------------------
// Currency Symbols
// ---------------------------------------------------------------------------

fn extract_currencies(text: &str) -> BTreeSet<&'static str> {
    static RE_SYM: OnceLock<Regex> = OnceLock::new();
    let re = RE_SYM.get_or_init(|| {
        Regex::new(
            r"(?:(?P<pre>[$€£¥₹₽₩])\s*\d|\d\s*(?P<post>[$€£¥₹₽₩])|\b(?P<code_pre>USD|EUR|GBP|JPY|CHF|CAD|AUD)\s+\d|\d\s+(?P<code_post>USD|EUR|GBP|JPY|CHF|CAD|AUD)\b)",
        )
        .unwrap()
    });
    let masked = mask_non_prose(text);
    let mut out = BTreeSet::new();
    for cap in re.captures_iter(&masked) {
        let tok = cap
            .name("pre")
            .or_else(|| cap.name("post"))
            .or_else(|| cap.name("code_pre"))
            .or_else(|| cap.name("code_post"))
            .map(|m| m.as_str())
            .unwrap_or("");
        let canonical = match tok {
            "$" | "USD" => "USD/$",
            "€" | "EUR" => "EUR/€",
            "£" | "GBP" => "GBP/£",
            "¥" | "JPY" => "JPY/¥",
            "₹" => "INR/₹",
            "₽" => "RUB/₽",
            "₩" => "KRW/₩",
            "CHF" => "CHF",
            "CAD" => "CAD",
            "AUD" => "AUD",
            _ => continue,
        };
        out.insert(canonical);
    }
    out
}

fn check_currencies(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src_cur = extract_currencies(ctx.source_text);
    let trg_cur = extract_currencies(ctx.target_text);
    if !src_cur.is_empty() && src_cur != trg_cur {
        sink.emit_seg(
            ctx,
            rules::CURRENCY_MISMATCH,
            format!("Currency symbol mismatch: source={src_cur:?}, target={trg_cur:?}"),
            None,
            None,
        );
    }
}

// ---------------------------------------------------------------------------
// Escape Sequences (\n, \t, \r)
// ---------------------------------------------------------------------------

fn count_escapes(text: &str) -> (usize, usize, usize, usize) {
    let bytes = text.as_bytes();
    let mut lit_n = 0usize;
    let mut lit_t = 0usize;
    let mut lit_r = 0usize;
    let mut raw_nl = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'\\' => {
                    i += 2;
                    continue;
                }
                b'n' => {
                    lit_n += 1;
                    i += 2;
                    continue;
                }
                b't' => {
                    lit_t += 1;
                    i += 2;
                    continue;
                }
                b'r' => {
                    lit_r += 1;
                    i += 2;
                    continue;
                }
                _ => {}
            }
        } else if bytes[i] == b'\n' {
            raw_nl += 1;
        }
        i += 1;
    }
    (lit_n, lit_t, lit_r, raw_nl)
}

fn check_escapes(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let (sn, st, sr, snl) = count_escapes(ctx.source_text);
    let (tn, tt, tr, tnl) = count_escapes(ctx.target_text);

    if ctx.is_icu_plural {
        if (sn > 0) != (tn > 0) || (st > 0) != (tt > 0) || (snl > 0) != (tnl > 0) {
            sink.emit_seg(
                ctx,
                rules::ESCAPE_MISMATCH,
                "Escape sequence presence differs between source and target",
                None,
                None,
            );
        }
        return;
    }

    if sn != tn || st != tt || sr != tr || snl != tnl {
        sink.emit_seg(
            ctx,
            rules::ESCAPE_MISMATCH,
            format!(
                "Escape sequence count differs (\\n: {sn} vs {tn}, \\t: {st} vs {tt}, \\r: {sr} vs {tr}, newline: {snl} vs {tnl})"
            ),
            None,
            None,
        );
    }
}

// ---------------------------------------------------------------------------
// Whitespace
// ---------------------------------------------------------------------------

fn check_whitespace(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src_lead = ctx
        .source_text
        .chars()
        .take_while(|c| c.is_whitespace())
        .count();
    let trg_lead = ctx
        .target_text
        .chars()
        .take_while(|c| c.is_whitespace())
        .count();

    let src_trail = ctx
        .source_text
        .chars()
        .rev()
        .take_while(|c| c.is_whitespace())
        .count();
    let trg_trail = ctx
        .target_text
        .chars()
        .rev()
        .take_while(|c| c.is_whitespace())
        .count();

    if (src_lead > 0) != (trg_lead > 0) || (src_lead != trg_lead && trg_lead > 1) {
        sink.emit_seg(
            ctx,
            rules::WS_EDGE_MISMATCH,
            format!("Leading whitespace mismatch (source={src_lead}, target={trg_lead})"),
            Some((0, trg_lead)),
            None,
        );
    }
    if (src_trail > 0) != (trg_trail > 0) || (src_trail != trg_trail && trg_trail > 1) {
        sink.emit_seg(
            ctx,
            rules::WS_EDGE_MISMATCH,
            format!("Trailing whitespace mismatch (source={src_trail}, target={trg_trail})"),
            None,
            None,
        );
    }

    // Internal double spaces in trimmed target when source has no double spaces
    let src_trimmed = ctx.source_text.trim();
    let trg_trimmed = ctx.target_text.trim();
    if let Some(pos) = trg_trimmed.find("  ")
        && !src_trimmed.contains("  ")
    {
        sink.emit_seg(
            ctx,
            rules::WS_DOUBLE_SPACE,
            "Target contains consecutive double spaces",
            Some((pos, pos + 2)),
            Some(" ".to_string()),
        );
    }
}

// ---------------------------------------------------------------------------
// Terminal Punctuation (locale-aware: CJK 。？！, Arabic ؟؛۔, French space before ?!:)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EndPunct {
    Period,
    Question,
    Exclamation,
    Colon,
    Semicolon,
    Ellipsis,
}

fn strip_trailing_ws_and_bidi(s: &str) -> &str {
    s.trim_end_matches(|c: char| c.is_whitespace() || is_bidi_control(c))
}

fn classify_end_punct(text: &str) -> Option<EndPunct> {
    let trimmed = strip_trailing_ws_and_bidi(text);
    if trimmed.is_empty() || trimmed.ends_with('}') {
        return None;
    }
    if trimmed.ends_with("...") || trimmed.ends_with('…') {
        return Some(EndPunct::Ellipsis);
    }
    match trimmed.chars().last()? {
        '.' | '。' | '۔' | '।' => Some(EndPunct::Period),
        '?' | '？' | '؟' | ';' => Some(EndPunct::Question),
        '!' | '！' => Some(EndPunct::Exclamation),
        ':' | '：' => Some(EndPunct::Colon),
        ';' | '；' | '؛' => Some(EndPunct::Semicolon),
        _ => None,
    }
}

fn check_end_punctuation(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    if ctx.is_icu_plural {
        return;
    }
    let sp = classify_end_punct(ctx.source_text);
    let tp = classify_end_punct(ctx.target_text);

    match (sp, tp) {
        (Some(s), Some(t)) if s != t => {
            sink.emit_seg(
                ctx,
                rules::PUNCT_END_MISMATCH,
                format!(
                    "Terminal punctuation mismatch: source ends with {s:?}, target ends with {t:?}"
                ),
                None,
                None,
            );
        }
        (Some(s), None) if !strip_trailing_ws_and_bidi(ctx.target_text).ends_with('>') => {
            // Strong punctuation (?, !, :, ;) or sentence-ending period dropped
            let src_words = ctx.source_text.split_whitespace().count();
            if s != EndPunct::Period || src_words >= 3 {
                sink.emit_seg(
                    ctx,
                    rules::PUNCT_END_MISMATCH,
                    format!("Terminal punctuation {s:?} present in source is missing in target"),
                    None,
                    None,
                );
            }
        }
        (None, Some(t)) if !strip_trailing_ws_and_bidi(ctx.source_text).ends_with('>') => {
            if matches!(t, EndPunct::Question | EndPunct::Exclamation) {
                sink.emit_seg(
                    ctx,
                    rules::PUNCT_END_MISMATCH,
                    format!("Unexpected terminal punctuation {t:?} added in target"),
                    None,
                    None,
                );
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Paired Brackets, Parentheses & Quotation Marks
// ---------------------------------------------------------------------------

fn check_balanced_delimiters(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src_clean = text_for_number_scan(ctx.source_text);
    let trg_clean = text_for_number_scan(ctx.target_text);

    const PAIRS: &[(char, char, &str)] = &[
        ('(', ')', "parentheses"),
        ('[', ']', "square brackets"),
        ('（', '）', "fullwidth parentheses"),
        ('「', '」', "corner brackets"),
        ('『', '』', "white corner brackets"),
        ('【', '】', "lenticular brackets"),
    ];

    for &(open, close, label) in PAIRS {
        if is_pair_balanced(&src_clean, open, close) && !is_pair_balanced(&trg_clean, open, close) {
            sink.emit_seg(
                ctx,
                rules::PUNCT_UNBALANCED,
                format!("Unbalanced {label} '{open}{close}' in target"),
                None,
                None,
            );
        }
    }

    // Equal-count delimiter pairs (guillemets may point inward in some locales)
    let src_guil_ok = src_clean.chars().filter(|&c| c == '«').count()
        == src_clean.chars().filter(|&c| c == '»').count();
    let trg_guil_ok = trg_clean.chars().filter(|&c| c == '«').count()
        == trg_clean.chars().filter(|&c| c == '»').count();
    if src_guil_ok && !trg_guil_ok {
        sink.emit_seg(
            ctx,
            rules::PUNCT_UNBALANCED,
            "Unbalanced guillemets '«»' in target",
            None,
            None,
        );
    }

    // Curly double quotes supporting English (“…”), German/Czech („…“), and Polish/Hungarian („…”)
    if curly_double_quotes_balanced(&src_clean) && !curly_double_quotes_balanced(&trg_clean) {
        sink.emit_seg(
            ctx,
            rules::PUNCT_UNBALANCED,
            "Unbalanced curly double quotation marks in target",
            None,
            None,
        );
    }

    // Straight ASCII double quotes (even count outside HTML tags/attributes)
    let src_dq = src_clean.chars().filter(|&c| c == '"').count();
    let trg_dq = trg_clean.chars().filter(|&c| c == '"').count();
    if src_dq % 2 == 0 && trg_dq % 2 != 0 {
        sink.emit_seg(
            ctx,
            rules::PUNCT_UNBALANCED,
            "Unbalanced double quotation marks '\"' in target",
            None,
            None,
        );
    }
}

fn is_pair_balanced(text: &str, open: char, close: char) -> bool {
    let mut depth = 0isize;
    for c in text.chars() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth < 0 {
                return false;
            }
        }
    }
    depth == 0
}

fn curly_double_quotes_balanced(text: &str) -> bool {
    let low = text.chars().filter(|&c| c == '„').count();
    let left = text.chars().filter(|&c| c == '“').count();
    let right = text.chars().filter(|&c| c == '”').count();
    if low == 0 && left == 0 && right == 0 {
        return true;
    }
    if low > 0 {
        low == left + right
    } else {
        left == right
    }
}

// ---------------------------------------------------------------------------
// Forbidden Control Characters
// ---------------------------------------------------------------------------

fn check_control_chars(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    for (idx, c) in ctx.target_text.char_indices() {
        let is_bad = (c.is_control() && !matches!(c, '\n' | '\r' | '\t')) || c == '\u{FFFD}';
        if is_bad && !ctx.source_text.contains(c) {
            sink.emit_seg(
                ctx,
                rules::CONTROL_CHAR,
                format!(
                    "Target contains forbidden control/replacement character U+{:04X}",
                    c as u32
                ),
                Some((idx, idx + c.len_utf8())),
                None,
            );
            break;
        }
    }
}
