//! Shared utilities for XML escaping, validation, line endings, and lossless skeletons.

use std::collections::BTreeMap;

use bifolio_core::{Document, LineEnding, Skeleton, TranslationUnit};

/// Prefix used when embedding a serialized `Skeleton` inside an XLIFF `<skeleton>` element.
pub const XLIFF_SKELETON_PREFIX: &str = "bifolio-skeleton:v1:";

/// Escape XML 1.0 text content (`&`, `<`, `>`), stripping or replacing XML-illegal control chars
/// (for non-XLIFF XML like TMX/TBX/XLIFF 1.2).
pub fn xml_escape_text_safe(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if is_valid_xml10_char(c) => out.push(c),
            _ => {}
        }
    }
    out
}

/// Escape XML 1.0 attribute value safely, stripping XML-illegal control chars.
pub fn xml_escape_attr_safe(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if is_valid_xml10_char(c) => out.push(c),
            _ => {}
        }
    }
    out
}

/// Escape XLIFF 2.x inline text content, encoding XML 1.0-illegal characters as `<cp hex="XXXX"/>`.
pub fn xml_escape_xliff2_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if is_valid_xml10_char(c) => out.push(c),
            c => {
                let code = c as u32;
                out.push_str(&format!("<cp hex=\"{code:04X}\"/>"));
            }
        }
    }
    out
}

/// Returns true if `c` is a legal XML 1.0 Character (W3C XML 1.0 Fifth Edition, production [2]).
pub fn is_valid_xml10_char(c: char) -> bool {
    let u = c as u32;
    u == 0x9
        || u == 0xA
        || u == 0xD
        || (0x20..=0xD7FF).contains(&u)
        || (0xE000..=0xFFFD).contains(&u)
        || (0x10000..=0x10FFFF).contains(&u)
}

/// Detect dominant line ending in text.
pub fn detect_line_ending(text: &str) -> LineEnding {
    if text.contains("\r\n") {
        LineEnding::CrLf
    } else {
        LineEnding::Lf
    }
}

/// Return the raw line-ending string for a `LineEnding`.
pub fn line_ending_str(le: LineEnding) -> &'static str {
    match le {
        LineEnding::Lf => "\n",
        LineEnding::CrLf => "\r\n",
    }
}

/// Encode a `Skeleton` as a compact base64 payload safe for embedding inside XLIFF `<skeleton>`.
pub fn encode_skeleton_b64(skel: &Skeleton) -> Option<String> {
    let json = serde_json::to_vec(skel).ok()?;
    let encoded = b64_encode(&json);
    Some(format!("{XLIFF_SKELETON_PREFIX}{encoded}"))
}

/// Decode an embedded base64 `Skeleton` from XLIFF `<skeleton>` text content.
pub fn decode_skeleton_b64(raw_text: &str) -> Option<Skeleton> {
    let trimmed = raw_text.trim();
    let payload = trimmed.strip_prefix(XLIFF_SKELETON_PREFIX)?;
    let compact: String = payload
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let bytes = b64_decode(&compact)?;
    serde_json::from_slice(&bytes).ok()
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.chunks_exact(4) {
        let v0 = b64_val(chunk[0])?;
        let v1 = b64_val(chunk[1])?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        let v2 = if pad2 { 0 } else { b64_val(chunk[2])? };
        let v3 = if pad3 { 0 } else { b64_val(chunk[3])? };
        let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((triple >> 16) & 0xFF) as u8);
        if !pad2 {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if !pad3 {
            out.push((triple & 0xFF) as u8);
        }
    }
    Some(out)
}

/// Validate an XML 1.0 `NMTOKEN` (used for XLIFF 2.x `id`, `dataRef`, `startRef`, etc.).
pub fn is_valid_nmtoken(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_xml_name_char)
}

/// Check XML 1.0 Fifth Edition `NameChar`.
pub fn is_xml_name_char(c: char) -> bool {
    let u = c as u32;
    c.is_ascii_alphanumeric()
        || matches!(c, ':' | '_' | '-' | '.' | '\u{00B7}')
        || (0x00C0..=0x00D6).contains(&u)
        || (0x00D8..=0x00F6).contains(&u)
        || (0x00F8..=0x02FF).contains(&u)
        || (0x0300..=0x036F).contains(&u)
        || (0x0370..=0x037D).contains(&u)
        || (0x037F..=0x1FFF).contains(&u)
        || (0x200C..=0x200D).contains(&u)
        || (0x203F..=0x2040).contains(&u)
        || (0x2070..=0x218F).contains(&u)
        || (0x2C00..=0x2FEF).contains(&u)
        || (0x3001..=0xD7FF).contains(&u)
        || (0xF900..=0xFDCF).contains(&u)
        || (0xFDF0..=0xFFFD).contains(&u)
        || (0x10000..=0xEFFFF).contains(&u)
}

/// Sanitize an arbitrary string into a valid XML `NMTOKEN`.
pub fn sanitize_nmtoken(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if is_xml_name_char(c) { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

/// Strict RFC 5646 / BCP-47 well-formed language tag validation (for XLIFF 2.1 `srcLang`, `trgLang`,
/// and `xml:lang`).
pub fn is_valid_bcp47_strict(tag: &str) -> bool {
    if tag.is_empty() || !tag.is_ascii() {
        return false;
    }
    if tag.starts_with('-') || tag.ends_with('-') || tag.contains("--") || tag.contains('_') {
        return false;
    }

    // Irregular & regular grandfathered tags (RFC 5646 Section 2.1).
    const GRANDFATHERED: &[&str] = &[
        "en-gb-oed",
        "i-ami",
        "i-bnn",
        "i-default",
        "i-enochian",
        "i-hak",
        "i-klingon",
        "i-lux",
        "i-mingo",
        "i-navajo",
        "i-pwn",
        "i-tao",
        "i-tay",
        "i-tsu",
        "sgn-be-fr",
        "sgn-be-nl",
        "sgn-ch-de",
        "art-lojban",
        "cel-gaulish",
        "no-bok",
        "no-nyn",
        "zh-guoyu",
        "zh-hakka",
        "zh-min",
        "zh-min-nan",
        "zh-xiang",
    ];
    let lower = tag.to_ascii_lowercase();
    if GRANDFATHERED.contains(&lower.as_str()) {
        return true;
    }

    let parts: Vec<&str> = lower.split('-').collect();
    if parts.is_empty() || parts.iter().any(|p| p.is_empty()) {
        return false;
    }

    // Pure private-use tag: "x" 1*("-" 1*8alphanum)
    if parts[0] == "x" {
        return parts.len() >= 2
            && parts[1..].iter().all(|p| {
                (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric())
            });
    }

    let mut idx = 0;

    // 1. Primary language: 2*3ALPHA [extlang] / 4ALPHA / 5*8ALPHA
    let lang = parts[idx];
    if !lang.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    let allow_extlang = match lang.len() {
        2..=3 => true,
        4..=8 => false,
        _ => return false,
    };
    idx += 1;

    // Optional extlang: up to 3 subtags of 3ALPHA (only after 2-3ALPHA primary language)
    if allow_extlang {
        let mut ext_count = 0;
        while idx < parts.len()
            && ext_count < 3
            && parts[idx].len() == 3
            && parts[idx].bytes().all(|b| b.is_ascii_alphabetic())
        {
            idx += 1;
            ext_count += 1;
        }
    }

    // 2. Optional script: 4ALPHA
    if idx < parts.len()
        && parts[idx].len() == 4
        && parts[idx].bytes().all(|b| b.is_ascii_alphabetic())
    {
        idx += 1;
    }

    // 3. Optional region: 2ALPHA / 3DIGIT
    if idx < parts.len()
        && ((parts[idx].len() == 2 && parts[idx].bytes().all(|b| b.is_ascii_alphabetic()))
            || (parts[idx].len() == 3 && parts[idx].bytes().all(|b| b.is_ascii_digit())))
    {
        idx += 1;
    }

    // 4. Optional variants: 5*8alphanum / (DIGIT 3alphanum), no duplicates
    let mut seen_variants: Vec<&str> = Vec::new();
    while idx < parts.len() {
        let sub = parts[idx];
        let is_var = ((5..=8).contains(&sub.len())
            && sub.bytes().all(|b| b.is_ascii_alphanumeric()))
            || (sub.len() == 4
                && sub.as_bytes()[0].is_ascii_digit()
                && sub.as_bytes()[1..]
                    .iter()
                    .all(|b| b.is_ascii_alphanumeric()));
        if !is_var {
            break;
        }
        if seen_variants.contains(&sub) {
            return false;
        }
        seen_variants.push(sub);
        idx += 1;
    }

    // 5. Optional extensions: singleton (not 'x') 1*("-" 2*8alphanum), unique singletons
    let mut seen_singletons: Vec<u8> = Vec::new();
    while idx < parts.len() {
        let sub = parts[idx];
        if sub.len() == 1 && sub != "x" && sub.bytes().all(|b| b.is_ascii_alphanumeric()) {
            let s = sub.as_bytes()[0];
            if seen_singletons.contains(&s) {
                return false;
            }
            seen_singletons.push(s);
            idx += 1;
            let mut ext_subtags = 0;
            while idx < parts.len()
                && (2..=8).contains(&parts[idx].len())
                && parts[idx].bytes().all(|b| b.is_ascii_alphanumeric())
            {
                idx += 1;
                ext_subtags += 1;
            }
            if ext_subtags == 0 {
                return false;
            }
        } else {
            break;
        }
    }

    // 6. Optional privateuse: "x" 1*("-" 1*8alphanum)
    if idx < parts.len() && parts[idx] == "x" {
        idx += 1;
        let mut priv_count = 0;
        while idx < parts.len()
            && (1..=8).contains(&parts[idx].len())
            && parts[idx].bytes().all(|b| b.is_ascii_alphanumeric())
        {
            idx += 1;
            priv_count += 1;
        }
        if priv_count == 0 {
            return false;
        }
    }

    idx == parts.len()
}

/// Join preferred (target if non-empty, else source) plain text across a unit's segments.
pub fn unit_preferred_text(unit: &TranslationUnit) -> String {
    unit.segments
        .iter()
        .map(|s| {
            s.target
                .as_ref()
                .filter(|t| !t.is_empty())
                .unwrap_or(&s.source)
                .plain_text()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Apply a generic unit-level skeleton by substituting markers with preferred unit text.
pub fn apply_skeleton(doc: &Document, skel: &Skeleton) -> String {
    let mut rendered = skel.raw.clone();
    let unit_map: BTreeMap<&str, String> = doc
        .files
        .iter()
        .flat_map(|f| f.units.iter())
        .map(|u| (u.id.as_str(), unit_preferred_text(u)))
        .collect();
    for slot in &skel.slots {
        if let Some(val) = unit_map.get(slot.unit_id.as_str()) {
            rendered = rendered.replace(&slot.marker, val);
        }
    }
    rendered
}
