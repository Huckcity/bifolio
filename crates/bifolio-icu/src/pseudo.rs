//! Deterministic pseudo-localization & RTL/Bidi UI stress simulator.
//!
//! Features:
//! - Full ASCII Latin diacritic accenting (`a-z` / `A-Z`) for encoding & font-fallback testing
//! - Deterministic seeded length expansion (`expansion_ratio`) to catch UI truncation
//! - `[ ... ]` boundary bracketing to expose hardcoded or clipped strings
//! - RTL mirroring & balanced Unicode Bidi isolation controls (`RLI`/`LRI`/`PDI`, `RLM`)
//! - Strict preservation of all inline placeholders and HTML/XML tags untouched

use bifolio_core::{Placeholder, PlaceholderKind, PseudoConfig, PseudoResult, Result};

use crate::placeholders::extract_all_placeholders;

const RLI: char = '\u{2067}';
const LRI: char = '\u{2066}';
const PDI: char = '\u{2069}';
const RLM: char = '\u{200F}';

/// Deterministically pseudo-localize `input` according to `config`.
pub fn pseudo_localize(input: &str, config: &PseudoConfig) -> Result<PseudoResult> {
    let all_detected = extract_all_placeholders(input);

    let preserved_placeholders: Vec<Placeholder> = all_detected
        .into_iter()
        .filter(|p| {
            let is_tag = matches!(p.kind, PlaceholderKind::HtmlTag | PlaceholderKind::XmlTag);
            if is_tag {
                config.preserve_tags
            } else {
                config.preserve_placeholders
            }
        })
        .collect();

    // Coalesce overlapping/nested protected spans into disjoint sorted intervals.
    let protected_spans = merge_spans(&preserved_placeholders);

    // Split input into alternating Plain / Protected pieces.
    let mut pieces: Vec<(bool, &str)> = Vec::new();
    let mut cursor = 0usize;
    for (start, end) in protected_spans {
        if start > cursor {
            pieces.push((false, &input[cursor..start]));
        }
        pieces.push((true, &input[start..end]));
        cursor = end;
    }
    if cursor < input.len() {
        pieces.push((false, &input[cursor..]));
    }

    // If `mirror_rtl` is enabled, reverse piece order so visual layout mirrors right-to-left
    // while keeping each protected placeholder/tag token completely intact.
    if config.mirror_rtl {
        pieces.reverse();
    }

    let mut body = String::with_capacity(input.len() * 2);
    for (is_protected, slice) in pieces {
        if is_protected {
            if config.mirror_rtl && config.bidi_controls {
                body.push(LRI);
                body.push_str(slice);
                body.push(PDI);
            } else {
                body.push_str(slice);
            }
        } else {
            let accented = if config.accented {
                accent_text(slice)
            } else {
                slice.to_string()
            };
            if config.mirror_rtl {
                body.push_str(&mirror_plain_rtl(&accented));
            } else {
                body.push_str(&accented);
            }
        }
    }

    // Deterministic seeded length expansion (before brackets / outer bidi controls).
    let orig_chars = input.chars().count();
    let bracket_overhead = if config.brackets { 2 } else { 0 };
    let bidi_overhead = if config.mirror_rtl && config.bidi_controls {
        3 // RLI + RLM + PDI
    } else {
        0
    };
    let desired_total =
        ((orig_chars.max(1) as f32) * config.expansion_ratio.max(0.0)).ceil() as usize;
    let current_total = body.chars().count() + bracket_overhead + bidi_overhead;
    if orig_chars > 0 && desired_total > current_total {
        let pad_len = desired_total - current_total;
        let pad = generate_deterministic_padding(pad_len, config.seed, input);
        body.push_str(&pad);
    }

    let mut out = String::with_capacity(body.len() + 16);
    if config.brackets {
        out.push('[');
    }
    if config.mirror_rtl && config.bidi_controls {
        out.push(RLI);
        out.push(RLM);
        out.push_str(&body);
        out.push(PDI);
    } else {
        out.push_str(&body);
    }
    if config.brackets {
        out.push(']');
    }

    let expansion_actual = if orig_chars == 0 {
        if out.is_empty() {
            1.0
        } else {
            out.chars().count() as f32
        }
    } else {
        out.chars().count() as f32 / orig_chars as f32
    };

    Ok(PseudoResult {
        original: input.to_string(),
        transformed: out,
        expansion_actual,
        preserved_placeholders,
    })
}

fn merge_spans(placeholders: &[Placeholder]) -> Vec<(usize, usize)> {
    if placeholders.is_empty() {
        return Vec::new();
    }
    let mut spans: Vec<(usize, usize)> = placeholders.iter().map(|p| p.span).collect();
    spans.sort_unstable();

    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
    for (s, e) in spans {
        if let Some(last) = merged.last_mut()
            && s <= last.1
        {
            if e > last.1 {
                last.1 = e;
            }
            continue;
        }
        merged.push((s, e));
    }
    merged
}

fn accent_text(text: &str) -> String {
    text.chars().map(accent_char).collect()
}

fn accent_char(c: char) -> char {
    match c {
        'a' => 'å',
        'b' => 'ƀ',
        'c' => 'ç',
        'd' => 'đ',
        'e' => 'é',
        'f' => 'ƒ',
        'g' => 'ĝ',
        'h' => 'ĥ',
        'i' => 'î',
        'j' => 'ĵ',
        'k' => 'ķ',
        'l' => 'ł',
        'm' => 'ɱ',
        'n' => 'ñ',
        'o' => 'ö',
        'p' => 'þ',
        'q' => 'ǫ',
        'r' => 'ŕ',
        's' => 'š',
        't' => 'ţ',
        'u' => 'ü',
        'v' => 'ṽ',
        'w' => 'ŵ',
        'x' => 'ẋ',
        'y' => 'ý',
        'z' => 'ž',
        'A' => 'Å',
        'B' => 'Ɓ',
        'C' => 'Ç',
        'D' => 'Đ',
        'E' => 'É',
        'F' => 'Ƒ',
        'G' => 'Ĝ',
        'H' => 'Ĥ',
        'I' => 'Î',
        'J' => 'Ĵ',
        'K' => 'Ķ',
        'L' => 'Ł',
        'M' => 'Ɱ',
        'N' => 'Ñ',
        'O' => 'Ö',
        'P' => 'Þ',
        'Q' => 'Ǫ',
        'R' => 'Ŕ',
        'S' => 'Š',
        'T' => 'Ţ',
        'U' => 'Ü',
        'V' => 'Ṽ',
        'W' => 'Ŵ',
        'X' => 'Ẋ',
        'Y' => 'Ý',
        'Z' => 'Ž',
        other => other,
    }
}

fn mirror_plain_rtl(text: &str) -> String {
    text.chars()
        .rev()
        .map(|c| match c {
            '(' => ')',
            ')' => '(',
            '[' => ']',
            ']' => '[',
            '{' => '}',
            '}' => '{',
            '<' => '>',
            '>' => '<',
            '«' => '»',
            '»' => '«',
            other => other,
        })
        .collect()
}

fn generate_deterministic_padding(len: usize, seed: u64, input: &str) -> String {
    const ALPHABET: &[char] = &['~', '·', 'å', 'é', 'î', 'ö', 'ü', 'ñ'];
    // Mix seed with FNV-1a hash of input for stable per-string deterministic padding.
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    for b in input.as_bytes() {
        state ^= u64::from(*b);
        state = state.wrapping_mul(0x1000_0000_01B3);
    }
    if state == 0 {
        state = 0xB1F0_1100_CAFE_BABE;
    }

    let mut out = String::with_capacity(len * 2);
    for idx in 0..len {
        if idx == 0 && len > 1 {
            out.push(' ');
            continue;
        }
        // xorshift64*
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let rnd = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        let ch = ALPHABET[(rnd as usize) % ALPHABET.len()];
        out.push(ch);
    }
    out
}
