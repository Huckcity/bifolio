//! Multi-format localization placeholder & inline markup extractor.
//!
//! Supports:
//! - ICU MessageFormat 1 (AST-aware: respects apostrophe escaping and nested plural/select)
//! - Mozilla Fluent variables (`{$var}`) and terms (`{-term}`)
//! - Mustache / Handlebars / i18next double-brace (`{{var}}`)
//! - ES template / shell / dollar-brace (`${var}`)
//! - Python / Ruby named printf (`%(name)s`, `%{name}`)
//! - Android positional format (`%1$s`, `%2$.2f`)
//! - Apple Objective-C / Swift format (`%@`, `%1$@`, `%lld`, `%zu`)
//! - C / POSIX printf (`%s`, `%d`, `%.2f`, skipping `%%`)
//! - Inline HTML and XML / XLIFF tags (`<b>`, `</a>`, `<br/>`, `<ph id="1"/>`)

use std::sync::OnceLock;

use bifolio_core::{Placeholder, PlaceholderKind};
use regex::Regex;

use crate::icu_mf1::extract_icu_placeholders;

/// Extract all placeholders and inline tags from `input`, sorted by byte start offset.
pub fn extract_all_placeholders(input: &str) -> Vec<Placeholder> {
    let mut out: Vec<Placeholder> = Vec::new();

    // 1. If `input` is a valid ICU MessageFormat 1 string containing `{`, extract ICU arguments
    //    using the full recursive-descent AST parser so quoted literals (`'{x}'`) are ignored
    //    and arbitrarily nested plural/select variables are captured accurately.
    let icu_parsed = if input.contains('{') {
        match extract_icu_placeholders(input) {
            Ok(icu_phs) => {
                out.extend(icu_phs);
                true
            }
            Err(_) => false,
        }
    } else {
        false
    };

    // 2. Scan non-ICU placeholder families (Fluent, Mustache/i18next, DollarBrace, Python,
    //    Android, Apple, Printf, HTML/XML tags).
    //    When `icu_parsed` is true, skip `{...}` families (already handled accurately by ICU AST)
    //    and allow non-brace placeholders (printf/tags) only if non-overlapping with simple ICU args.
    if !icu_parsed {
        scan_regex(
            input,
            re_fluent_var(),
            PlaceholderKind::FluentVariable,
            &mut out,
            |raw| {
                let name = raw
                    .trim_start_matches("{$")
                    .trim_end_matches('}')
                    .to_string();
                (Some(name), None, None)
            },
        );
        scan_regex(
            input,
            re_fluent_term(),
            PlaceholderKind::FluentTerm,
            &mut out,
            |raw| {
                let name = raw
                    .trim_start_matches('{')
                    .trim_end_matches('}')
                    .to_string();
                (Some(name), None, None)
            },
        );
        scan_regex(
            input,
            re_double_brace(),
            PlaceholderKind::DoubleBrace,
            &mut out,
            |raw| {
                let inner = raw.trim_start_matches("{{").trim_end_matches("}}").trim();
                let name = inner.split(',').next().unwrap_or(inner).trim().to_string();
                let fmt = inner
                    .split_once(',')
                    .map(|(_, rest)| rest.trim().to_string());
                (Some(name), None, fmt)
            },
        );
    }

    scan_regex(
        input,
        re_dollar_brace(),
        PlaceholderKind::DollarBrace,
        &mut out,
        |raw| {
            let name = raw
                .trim_start_matches("${")
                .trim_end_matches('}')
                .to_string();
            (Some(name), None, None)
        },
    );

    scan_regex(
        input,
        re_python_named(),
        PlaceholderKind::PythonNamed,
        &mut out,
        |raw| {
            if let Some(rest) = raw.strip_prefix("%(")
                && let Some((name, spec)) = rest.split_once(')')
            {
                return (
                    Some(name.to_string()),
                    None,
                    (!spec.is_empty()).then(|| spec.to_string()),
                );
            }
            if let Some(rest) = raw.strip_prefix("%{") {
                let name = rest.trim_end_matches('}').to_string();
                return (Some(name), None, None);
            }
            (None, None, None)
        },
    );

    // Percent-based specifiers: walk manually so `%%` escapes are cleanly skipped.
    scan_percent_placeholders(input, &mut out, icu_parsed);

    // Fallback simple ICU-style `{name}` when full ICU parsing failed (e.g. broken message in LQA).
    if !icu_parsed {
        scan_regex(
            input,
            re_simple_brace(),
            PlaceholderKind::IcuNamed,
            &mut out,
            |raw| {
                let inner = raw.trim_start_matches('{').trim_end_matches('}');
                let name = inner.split(',').next().unwrap_or(inner).trim().to_string();
                (Some(name), None, None)
            },
        );
    }

    // Inline HTML / XML tags (always with `name: None` so variable-name extraction stays pure).
    scan_tags(input, &mut out, icu_parsed);

    out.sort_by_key(|p| (p.span.0, p.span.1));
    out
}

fn scan_regex<F>(
    input: &str,
    re: &Regex,
    kind: PlaceholderKind,
    out: &mut Vec<Placeholder>,
    extract: F,
) where
    F: Fn(&str) -> (Option<String>, Option<usize>, Option<String>),
{
    for m in re.find_iter(input) {
        let span = (m.start(), m.end());
        if overlaps_existing(out, span) {
            continue;
        }
        let raw = m.as_str().to_string();
        let (name, position, format_spec) = extract(&raw);
        out.push(Placeholder {
            raw,
            name,
            position,
            kind,
            format_spec,
            span,
        });
    }
}

fn scan_percent_placeholders(input: &str, out: &mut Vec<Placeholder>, icu_parsed: bool) {
    let bytes = input.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'%' {
            i += 1;
            continue;
        }
        // Skip literal `%%`
        if i + 1 < bytes.len() && bytes[i + 1] == b'%' {
            i += 2;
            continue;
        }

        let slice = &input[i..];
        // Skip if already covered by Python named or simple ICU placeholder
        if let Some(m) = re_percent_spec().find(slice)
            && m.start() == 0
        {
            let span = (i, i + m.end());
            let overlaps = if icu_parsed {
                overlaps_non_container_icu(out, span)
            } else {
                overlaps_existing(out, span)
            };
            if !overlaps {
                let raw = m.as_str().to_string();
                let (kind, pos, spec) = classify_percent_spec(&raw);
                out.push(Placeholder {
                    raw,
                    name: None,
                    position: pos,
                    kind,
                    format_spec: spec,
                    span,
                });
            }
            i += m.end();
            continue;
        }

        i += 1;
    }
}

fn classify_percent_spec(raw: &str) -> (PlaceholderKind, Option<usize>, Option<String>) {
    let body = raw.strip_prefix('%').unwrap_or(raw);
    let (position, after_pos) = if let Some((pos_s, rest)) = body.split_once('$')
        && !pos_s.is_empty()
        && pos_s.bytes().all(|b| b.is_ascii_digit())
    {
        (pos_s.parse::<usize>().ok(), rest)
    } else {
        (None, body)
    };

    let spec = Some(after_pos.to_string());
    if after_pos.ends_with('@') || after_pos.starts_with("ll") || after_pos.starts_with('z') {
        return (PlaceholderKind::AppleFormat, position, spec);
    }
    if position.is_some() {
        return (PlaceholderKind::AndroidPositional, position, spec);
    }
    (PlaceholderKind::Printf, None, spec)
}

fn scan_tags(input: &str, out: &mut Vec<Placeholder>, icu_parsed: bool) {
    for m in re_inline_tag().find_iter(input) {
        let span = (m.start(), m.end());
        let overlaps = if icu_parsed {
            overlaps_non_container_icu(out, span)
        } else {
            overlaps_existing(out, span)
        };
        if overlaps {
            continue;
        }
        let raw = m.as_str();
        let kind = if raw.contains(':') {
            PlaceholderKind::XmlTag
        } else {
            PlaceholderKind::HtmlTag
        };
        out.push(Placeholder {
            raw: raw.to_string(),
            name: None,
            position: None,
            kind,
            format_spec: None,
            span,
        });
    }
}

fn overlaps_existing(existing: &[Placeholder], span: (usize, usize)) -> bool {
    existing
        .iter()
        .any(|p| span.0 < p.span.1 && p.span.0 < span.1)
}

/// For valid ICU messages, a plural/select span wraps its entire `{count, plural, ...}` body,
/// so tags or printf tokens inside branches should still be detectable if needed, while
/// tokens inside simple `{name}` / `{n, number, ...}` spans are excluded.
fn overlaps_non_container_icu(existing: &[Placeholder], span: (usize, usize)) -> bool {
    existing.iter().any(|p| {
        if matches!(
            p.kind,
            PlaceholderKind::IcuPlural | PlaceholderKind::IcuSelect
        ) {
            false
        } else {
            span.0 < p.span.1 && p.span.0 < span.1
        }
    })
}

fn re_fluent_var() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{\$[A-Za-z][A-Za-z0-9_-]*\}").expect("valid regex"))
}

fn re_fluent_term() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\{-[A-Za-z][A-Za-z0-9_-]*(?:\.[A-Za-z][A-Za-z0-9_-]*)?\}")
            .expect("valid regex")
    })
}

fn re_double_brace() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\{\{\s*[A-Za-z_][A-Za-z0-9_.-]*(?:\s*,\s*[^}]+)?\s*\}\}").expect("valid regex")
    })
}

fn re_dollar_brace() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\$\{[A-Za-z_][A-Za-z0-9_.-]*\}").expect("valid regex"))
}

fn re_python_named() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:%\([A-Za-z_][A-Za-z0-9_]*\)[#0\- +]?(?:[0-9]+|\*)?(?:\.(?:[0-9]+|\*))?[hlL]?[diouxXeEfFgGcrsa%]|%\{[A-Za-z_][A-Za-z0-9_.-]*\})")
            .expect("valid regex")
    })
}

fn re_percent_spec() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // Avoid matching `"50% complete"` by disallowing space flag before non-numeric `c`/`s`/`@`.
    RE.get_or_init(|| {
        Regex::new(r"^%(?:[1-9][0-9]*\$)?(?:[+#0\-]*(?:[0-9]+)?(?:\.[0-9]+)?(?:ll|hh|l|h|z|t)?[sdifuxXoegEGc@]| [0-9]*(?:\.[0-9]+)?(?:ll|l|h)?[difegEG])")
            .expect("valid regex")
    })
}

fn re_simple_brace() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{[A-Za-z_][A-Za-z0-9_]*\}").expect("valid regex"))
}

fn re_inline_tag() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"</?[A-Za-z][A-Za-z0-9_.:-]*(?:\s+[^<>]*)?/?>").expect("valid regex")
    })
}
