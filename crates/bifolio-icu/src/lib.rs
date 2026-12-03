//! ICU MessageFormat 1 & 2, CLDR plural/ordinal, placeholder, and pseudo-l10n engine (Walking Skeleton).

use std::collections::BTreeMap;

use bifolio_core::{
    BifolioError, IcuEngine, IcuNode, LocaleId, Placeholder, PlaceholderKind, PluralCategory,
    PseudoConfig, PseudoResult, Result,
};
use regex::Regex;

/// Walking-skeleton ICU/CLDR engine implementing `bifolio_core::IcuEngine`.
#[derive(Debug, Default, Clone)]
pub struct DefaultIcuEngine;

impl IcuEngine for DefaultIcuEngine {
    fn parse_icu(&self, input: &str) -> Result<Vec<IcuNode>> {
        parse_icu_slice(input, 0)
    }

    fn validate_icu(&self, input: &str) -> Result<()> {
        let _ = self.parse_icu(input)?;
        Ok(())
    }

    fn plural_category(
        &self,
        locale: &LocaleId,
        value: f64,
        ordinal: bool,
    ) -> Result<PluralCategory> {
        let abs = value.abs();
        let is_int = (abs.fract()).abs() < f64::EPSILON;
        let i = abs.trunc() as u64;
        let lang = locale.language.as_str();

        if ordinal {
            return Ok(match lang {
                "en" => match (i % 10, i % 100) {
                    (1, n) if n != 11 => PluralCategory::One,
                    (2, n) if n != 12 => PluralCategory::Two,
                    (3, n) if n != 13 => PluralCategory::Few,
                    _ => PluralCategory::Other,
                },
                "fr" | "sv" => {
                    if i == 1 {
                        PluralCategory::One
                    } else {
                        PluralCategory::Other
                    }
                }
                _ => PluralCategory::Other,
            });
        }

        let cat = match lang {
            "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" | "tr" => PluralCategory::Other,
            "fr" | "pt" => {
                if i == 0 || i == 1 {
                    PluralCategory::One
                } else {
                    PluralCategory::Other
                }
            }
            "ru" | "uk" | "sr" | "hr" | "bs" => {
                if !is_int {
                    PluralCategory::Other
                } else if i % 10 == 1 && i % 100 != 11 {
                    PluralCategory::One
                } else if (2..=4).contains(&(i % 10)) && !(12..=14).contains(&(i % 100)) {
                    PluralCategory::Few
                } else {
                    PluralCategory::Many
                }
            }
            "pl" => {
                if !is_int {
                    PluralCategory::Other
                } else if i == 1 {
                    PluralCategory::One
                } else if (2..=4).contains(&(i % 10)) && !(12..=14).contains(&(i % 100)) {
                    PluralCategory::Few
                } else {
                    PluralCategory::Many
                }
            }
            "ar" => {
                if !is_int {
                    PluralCategory::Other
                } else if i == 0 {
                    PluralCategory::Zero
                } else if i == 1 {
                    PluralCategory::One
                } else if i == 2 {
                    PluralCategory::Two
                } else if (3..=10).contains(&(i % 100)) {
                    PluralCategory::Few
                } else if (11..=99).contains(&(i % 100)) {
                    PluralCategory::Many
                } else {
                    PluralCategory::Other
                }
            }
            "cs" | "sk" => {
                if is_int && i == 1 {
                    PluralCategory::One
                } else if is_int && (2..=4).contains(&i) {
                    PluralCategory::Few
                } else if !is_int {
                    PluralCategory::Many
                } else {
                    PluralCategory::Other
                }
            }
            _ => {
                if is_int && i == 1 {
                    PluralCategory::One
                } else {
                    PluralCategory::Other
                }
            }
        };
        Ok(cat)
    }

    fn extract_placeholders(&self, input: &str) -> Vec<Placeholder> {
        let mut out = Vec::new();
        let patterns: &[(PlaceholderKind, &str)] = &[
            (
                PlaceholderKind::FluentVariable,
                r"\{\$[A-Za-z_][A-Za-z0-9_-]*\}",
            ),
            (
                PlaceholderKind::DoubleBrace,
                r"\{\{\s*[A-Za-z_][A-Za-z0-9_.-]*\s*\}\}",
            ),
            (
                PlaceholderKind::DollarBrace,
                r"\$\{[A-Za-z_][A-Za-z0-9_.-]*\}",
            ),
            (
                PlaceholderKind::PythonNamed,
                r"%\([A-Za-z_][A-Za-z0-9_]*\)[sdifuxXoeg%]",
            ),
            (
                PlaceholderKind::AndroidPositional,
                r"%[0-9]+\$[sdifuxXoeg@]",
            ),
            (
                PlaceholderKind::Printf,
                r"%[+#0\- ]?[0-9]*(?:\.[0-9]+)?(?:ll|l|h)?[sdifuxXoeg@]",
            ),
            (
                PlaceholderKind::IcuNamed,
                r"\{[A-Za-z_][A-Za-z0-9_]*(?:,\s*(?:number|date|time|plural|select|selectordinal)[^}]*)?\}",
            ),
        ];

        for &(kind, pat) in patterns {
            if let Ok(re) = Regex::new(pat) {
                for m in re.find_iter(input) {
                    let span = (m.start(), m.end());
                    if out
                        .iter()
                        .any(|p: &Placeholder| span.0 < p.span.1 && p.span.0 < span.1)
                    {
                        continue;
                    }
                    let raw = m.as_str().to_string();
                    let name = extract_name(&raw, kind);
                    out.push(Placeholder {
                        raw,
                        name,
                        position: None,
                        kind,
                        format_spec: None,
                        span,
                    });
                }
            }
        }
        out.sort_by_key(|p| p.span.0);
        out
    }

    fn pseudo_localize(&self, input: &str, config: &PseudoConfig) -> Result<PseudoResult> {
        let placeholders = if config.preserve_placeholders {
            self.extract_placeholders(input)
        } else {
            Vec::new()
        };

        let mut out = String::new();
        if config.brackets {
            out.push('[');
        }

        let mut cursor = 0usize;
        for ph in &placeholders {
            if ph.span.0 > cursor {
                out.push_str(&transform_plain(&input[cursor..ph.span.0], config.accented));
            }
            out.push_str(&ph.raw);
            cursor = ph.span.1;
        }
        if cursor < input.len() {
            out.push_str(&transform_plain(&input[cursor..], config.accented));
        }

        let orig_chars = input.chars().count().max(1);
        let desired = ((orig_chars as f32) * config.expansion_ratio).ceil() as usize;
        let cur_chars = out.chars().count();
        if desired > cur_chars {
            let pad_needed = desired - cur_chars;
            for idx in 0..pad_needed {
                out.push(if idx % 3 == 0 { ' ' } else { '~' });
            }
        }
        if config.brackets {
            out.push(']');
        }

        let actual = out.chars().count() as f32 / orig_chars as f32;
        Ok(PseudoResult {
            original: input.to_string(),
            transformed: out,
            expansion_actual: actual,
            preserved_placeholders: placeholders,
        })
    }
}

fn transform_plain(text: &str, accented: bool) -> String {
    if !accented {
        return text.to_string();
    }
    text.chars()
        .map(|c| match c {
            'a' => 'å',
            'e' => 'é',
            'i' => 'î',
            'o' => 'ö',
            'u' => 'ü',
            'A' => 'Å',
            'E' => 'É',
            'I' => 'Î',
            'O' => 'Ö',
            'U' => 'Ü',
            other => other,
        })
        .collect()
}

fn extract_name(raw: &str, kind: PlaceholderKind) -> Option<String> {
    match kind {
        PlaceholderKind::FluentVariable => Some(
            raw.trim_start_matches("{$")
                .trim_end_matches('}')
                .to_string(),
        ),
        PlaceholderKind::DoubleBrace => Some(
            raw.trim_start_matches("{{")
                .trim_end_matches("}}")
                .trim()
                .to_string(),
        ),
        PlaceholderKind::DollarBrace => Some(
            raw.trim_start_matches("${")
                .trim_end_matches('}')
                .to_string(),
        ),
        PlaceholderKind::IcuNamed => raw
            .trim_start_matches('{')
            .trim_end_matches('}')
            .split(',')
            .next()
            .map(|s| s.trim().to_string()),
        _ => None,
    }
}

fn parse_icu_slice(input: &str, base_offset: usize) -> Result<Vec<IcuNode>> {
    let mut nodes = Vec::new();
    let mut literal = String::new();
    let bytes = input.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let ch = input[i..].chars().next().unwrap();
        match ch {
            '\'' => {
                // ICU apostrophe quoting
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    literal.push('\'');
                    i += 2;
                } else if i + 1 < bytes.len() && matches!(bytes[i + 1], b'{' | b'}' | b'#' | b'<') {
                    i += 1;
                    while i < bytes.len() {
                        let c = input[i..].chars().next().unwrap();
                        if c == '\'' {
                            i += 1;
                            break;
                        }
                        literal.push(c);
                        i += c.len_utf8();
                    }
                } else {
                    literal.push('\'');
                    i += 1;
                }
            }
            '{' => {
                if !literal.is_empty() {
                    nodes.push(IcuNode::Literal {
                        value: std::mem::take(&mut literal),
                    });
                }
                let start = i;
                let end = find_matching_brace(input, start, base_offset)?;
                let inner = input[start + 1..end].trim();
                if inner.is_empty() {
                    return Err(BifolioError::Icu {
                        message: "empty placeholder '{}'".to_string(),
                        offset: Some(base_offset + start),
                    });
                }
                nodes.push(parse_icu_arg(inner, base_offset + start + 1)?);
                i = end + 1;
            }
            '}' => {
                return Err(BifolioError::Icu {
                    message: "unmatched closing brace '}'".to_string(),
                    offset: Some(base_offset + i),
                });
            }
            other => {
                literal.push(other);
                i += other.len_utf8();
            }
        }
    }

    if !literal.is_empty() {
        nodes.push(IcuNode::Literal { value: literal });
    }
    Ok(nodes)
}

fn find_matching_brace(input: &str, open_idx: usize, base_offset: usize) -> Result<usize> {
    let bytes = input.as_bytes();
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    Err(BifolioError::Icu {
        message: "unclosed '{' in ICU message".to_string(),
        offset: Some(base_offset + open_idx),
    })
}

fn parse_icu_arg(inner: &str, base_offset: usize) -> Result<IcuNode> {
    let mut parts = inner.splitn(3, ',');
    let name = parts.next().unwrap_or("").trim();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(BifolioError::Icu {
            message: format!("invalid ICU argument name '{name}'"),
            offset: Some(base_offset),
        });
    }

    let Some(arg_type) = parts.next().map(str::trim) else {
        return Ok(IcuNode::Argument {
            name: name.to_string(),
        });
    };

    let rest = parts.next().map(str::trim).unwrap_or("");
    match arg_type {
        "number" => Ok(IcuNode::Number {
            name: name.to_string(),
            style: (!rest.is_empty()).then(|| rest.to_string()),
        }),
        "date" => Ok(IcuNode::Date {
            name: name.to_string(),
            style: (!rest.is_empty()).then(|| rest.to_string()),
        }),
        "time" => Ok(IcuNode::Time {
            name: name.to_string(),
            style: (!rest.is_empty()).then(|| rest.to_string()),
        }),
        "select" => {
            let options = parse_icu_options(rest, base_offset)?;
            if !options.contains_key("other") {
                return Err(BifolioError::Icu {
                    message: "ICU select missing required 'other' branch".to_string(),
                    offset: Some(base_offset),
                });
            }
            Ok(IcuNode::Select {
                name: name.to_string(),
                options,
            })
        }
        "plural" | "selectordinal" => {
            let mut body = rest;
            let mut offset_val = 0i64;
            if let Some(after_off) = body.strip_prefix("offset:") {
                let mut split = after_off.splitn(2, char::is_whitespace);
                let num_s = split.next().unwrap_or("").trim();
                offset_val = num_s.parse::<i64>().map_err(|_| BifolioError::Icu {
                    message: format!("invalid plural offset '{num_s}'"),
                    offset: Some(base_offset),
                })?;
                body = split.next().unwrap_or("").trim();
            }
            let options = parse_icu_options(body, base_offset)?;
            if !options.contains_key("other") {
                return Err(BifolioError::Icu {
                    message: format!("ICU {arg_type} missing required 'other' branch"),
                    offset: Some(base_offset),
                });
            }
            Ok(IcuNode::Plural {
                name: name.to_string(),
                offset: offset_val,
                is_ordinal: arg_type == "selectordinal",
                options,
            })
        }
        other => Err(BifolioError::Icu {
            message: format!("unsupported ICU argument type '{other}'"),
            offset: Some(base_offset),
        }),
    }
}

fn parse_icu_options(body: &str, base_offset: usize) -> Result<BTreeMap<String, Vec<IcuNode>>> {
    let mut options = BTreeMap::new();
    let bytes = body.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'{' {
            i += 1;
        }
        let key = body[key_start..i].trim().to_string();
        if key.is_empty() {
            return Err(BifolioError::Icu {
                message: "expected selector keyword before '{'".to_string(),
                offset: Some(base_offset + i),
            });
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'{' {
            return Err(BifolioError::Icu {
                message: format!("expected '{{' after selector '{key}'"),
                offset: Some(base_offset + i),
            });
        }
        let end = find_matching_brace(body, i, base_offset)?;
        let branch_nodes = parse_icu_slice(&body[i + 1..end], base_offset + i + 1)?;
        options.insert(key, branch_nodes);
        i = end + 1;
    }

    if options.is_empty() {
        return Err(BifolioError::Icu {
            message: "expected at least one selector branch".to_string(),
            offset: Some(base_offset),
        });
    }
    Ok(options)
}
