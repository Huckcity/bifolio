//! Unicode UAX #29 Sentence Boundary algorithm (SB1–SB12).
//!
//! Provides linear-time Unicode sentence break proposals matching ICU4J's
//! `BreakIterator.getSentenceInstance`, used as the optional baseline underneath
//! explicit LISA SRX 2.0 rules (corresponding to Okapi's `useIcu4jBreakRules="yes"`).

/// Unicode UAX #29 `Sentence_Break` property class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SbClass {
    Cr,
    Lf,
    Extend,
    Sep,
    Format,
    Sp,
    Lower,
    Upper,
    OLetter,
    Numeric,
    ATerm,
    STerm,
    Close,
    SContinue,
    Other,
}

#[derive(Debug, Clone, Copy)]
struct SbToken {
    end: usize,
    class: SbClass,
}

/// Compute interior UTF-8 byte boundary offsets according to Unicode UAX #29 (SB1–SB12).
///
/// Returned offsets are strictly inside `1..text.len()`, sorted in ascending order,
/// and positioned after trailing `Close* Sp* ParaSep?` per UAX #29 SB11.
pub fn sentence_breaks(text: &str, out: &mut Vec<usize>) {
    if text.len() <= 1 {
        return;
    }

    // Build SB5-collapsed token stream: Extend and Format attach to the preceding
    // token unless preceded by Sep | CR | LF (or start of text).
    let mut tokens: Vec<SbToken> = Vec::with_capacity(text.len().min(512));
    for (byte_idx, ch) in text.char_indices() {
        let end = byte_idx + ch.len_utf8();
        let class = classify_sb(ch);
        if matches!(class, SbClass::Extend | SbClass::Format) {
            if let Some(last) = tokens.last_mut()
                && !matches!(last.class, SbClass::Cr | SbClass::Lf | SbClass::Sep)
            {
                last.end = end;
                continue;
            }
            // Format/Extend at sot or immediately after ParaSep stays as Other.
            tokens.push(SbToken {
                end,
                class: SbClass::Other,
            });
        } else {
            tokens.push(SbToken { end, class });
        }
    }

    let n = tokens.len();
    if n <= 1 {
        return;
    }

    // Track whether we are currently inside a `(STerm | ATerm) Close* Sp*` tail.
    let mut term_kind: Option<SbClass> = None;
    let mut seen_sp = false;

    for i in 0..(n - 1) {
        let cur = tokens[i];
        let next = tokens[i + 1];

        // Update terminator-run state for cur.
        match cur.class {
            SbClass::ATerm | SbClass::STerm => {
                term_kind = Some(cur.class);
                seen_sp = false;
            }
            SbClass::Close if term_kind.is_some() && !seen_sp => {}
            SbClass::Sp if term_kind.is_some() => {
                seen_sp = true;
            }
            _ => {
                term_kind = None;
                seen_sp = false;
            }
        }

        // SB3: CR × LF
        if cur.class == SbClass::Cr && next.class == SbClass::Lf {
            continue;
        }
        // SB4: (Sep | CR | LF) ÷
        if matches!(cur.class, SbClass::Sep | SbClass::Cr | SbClass::Lf) {
            out.push(cur.end);
            continue;
        }
        // SB6: ATerm × Numeric
        if cur.class == SbClass::ATerm && next.class == SbClass::Numeric {
            continue;
        }
        // SB7: (Upper | Lower) ATerm × Upper
        if i >= 1
            && cur.class == SbClass::ATerm
            && next.class == SbClass::Upper
            && matches!(tokens[i - 1].class, SbClass::Upper | SbClass::Lower)
        {
            continue;
        }

        let Some(tk) = term_kind else {
            // SB12: Any × Any
            continue;
        };

        // SB8: ATerm Close* Sp* × ( ¬(OLetter | Upper | Lower | ParaSep | SATerm) )* Lower
        if tk == SbClass::ATerm && sb8_matches_lowercase_ahead(&tokens, i + 1) {
            continue;
        }

        // SB8a: (STerm | ATerm) Close* Sp* × (SContinue | STerm | ATerm)
        if matches!(
            next.class,
            SbClass::SContinue | SbClass::STerm | SbClass::ATerm
        ) {
            continue;
        }

        // SB9: (STerm | ATerm) Close* × (Close | Sp | Sep | CR | LF)
        if !seen_sp
            && matches!(
                next.class,
                SbClass::Close | SbClass::Sp | SbClass::Sep | SbClass::Cr | SbClass::Lf
            )
        {
            continue;
        }

        // SB10: (STerm | ATerm) Close* Sp* × (Sp | Sep | CR | LF)
        if matches!(
            next.class,
            SbClass::Sp | SbClass::Sep | SbClass::Cr | SbClass::Lf
        ) {
            continue;
        }

        // SB11: (STerm | ATerm) Close* Sp* ParaSep? ÷
        out.push(cur.end);
    }
}

#[inline]
fn sb8_matches_lowercase_ahead(tokens: &[SbToken], start: usize) -> bool {
    for tok in &tokens[start..] {
        match tok.class {
            SbClass::Lower => return true,
            SbClass::OLetter
            | SbClass::Upper
            | SbClass::Sep
            | SbClass::Cr
            | SbClass::Lf
            | SbClass::ATerm
            | SbClass::STerm => return false,
            _ => continue,
        }
    }
    false
}

#[inline]
fn classify_sb(ch: char) -> SbClass {
    let cp = ch as u32;

    // Fast ASCII path.
    if cp < 0x80 {
        return match ch {
            '\r' => SbClass::Cr,
            '\n' => SbClass::Lf,
            ' ' | '\t' | '\x0B' | '\x0C' => SbClass::Sp,
            '.' => SbClass::ATerm,
            '!' | '?' => SbClass::STerm,
            'a'..='z' => SbClass::Lower,
            'A'..='Z' => SbClass::Upper,
            '0'..='9' => SbClass::Numeric,
            '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' => SbClass::Close,
            ',' | '-' | ':' => SbClass::SContinue,
            _ => SbClass::Other,
        };
    }

    // Paragraph separators.
    if matches!(cp, 0x0085 | 0x2028 | 0x2029) {
        return SbClass::Sep;
    }

    // Space separators.
    if matches!(
        cp,
        0x00A0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000
    ) {
        return SbClass::Sp;
    }

    // ATerm (full stop variants).
    if matches!(cp, 0x2024 | 0xFE52 | 0xFF0E) {
        return SbClass::ATerm;
    }

    // STerm (Unicode Sentence_Terminal property across Latin, Arabic, CJK, Indic, etc.).
    if is_sterm(cp) {
        return SbClass::STerm;
    }

    // SContinue.
    if is_scontinue(cp) {
        return SbClass::SContinue;
    }

    // Close (Ps, Pe, Pi, Pf, Quotation_Mark excluding STerm/ATerm).
    if is_close(cp) {
        return SbClass::Close;
    }

    // Extend / Format (combining marks and invisible format controls).
    if is_extend(cp) {
        return SbClass::Extend;
    }
    if is_format(cp) {
        return SbClass::Format;
    }

    // Numeric (decimal digits, Arabic/Persian digits, fullwidth digits).
    if ch.is_numeric() && is_decimal_or_sb_numeric(cp) {
        return SbClass::Numeric;
    }

    // Cased letters.
    if ch.is_lowercase() {
        return SbClass::Lower;
    }
    if ch.is_uppercase() || is_titlecase(cp) {
        return SbClass::Upper;
    }

    // Other letters (CJK ideographs, Hiragana, Katakana, Arabic, Hebrew, Hangul, etc.).
    if ch.is_alphabetic() || matches!(cp, 0x05F3 | 0x05F4) {
        return SbClass::OLetter;
    }

    SbClass::Other
}

#[inline]
fn is_sterm(cp: u32) -> bool {
    matches!(
        cp,
        0x0589
            | 0x061D..=0x061F
            | 0x06D4
            | 0x0700..=0x0702
            | 0x07F9
            | 0x0837
            | 0x0839
            | 0x083D..=0x083E
            | 0x0964..=0x0965
            | 0x104A..=0x104B
            | 0x1362
            | 0x1367..=0x1368
            | 0x166E
            | 0x1735..=0x1736
            | 0x1803
            | 0x1809
            | 0x1944..=0x1945
            | 0x1AA8..=0x1AAB
            | 0x1B5A..=0x1B5B
            | 0x1B5E..=0x1B5F
            | 0x1C3B..=0x1C3C
            | 0x1C7E..=0x1C7F
            | 0x203C..=0x203D
            | 0x2047..=0x2049
            | 0x2E2E
            | 0x2E3C
            | 0x3002
            | 0xA4FF
            | 0xA60E..=0xA60F
            | 0xA6F3
            | 0xA6F7
            | 0xA876..=0xA877
            | 0xA8CE..=0xA8CF
            | 0xA92F
            | 0xA9C8..=0xA9C9
            | 0xAA5D..=0xAA5F
            | 0xAAF0..=0xAAF1
            | 0xABEB
            | 0xFE56..=0xFE57
            | 0xFF01
            | 0xFF1F
            | 0xFF61
    )
}

#[inline]
fn is_scontinue(cp: u32) -> bool {
    matches!(
        cp,
        0x055D
            | 0x060C..=0x060D
            | 0x07F8
            | 0x1802
            | 0x1808
            | 0x2013..=0x2014
            | 0x3001
            | 0xFE10..=0xFE11
            | 0xFE13
            | 0xFE31..=0xFE32
            | 0xFE50..=0xFE51
            | 0xFE55
            | 0xFE58
            | 0xFE63
            | 0xFF0C..=0xFF0D
            | 0xFF1A
            | 0xFF64
    )
}

#[inline]
fn is_close(cp: u32) -> bool {
    matches!(
        cp,
        0x00AB
            | 0x00BB
            | 0x0F3A..=0x0F3D
            | 0x169B..=0x169C
            | 0x2018..=0x201F
            | 0x2039..=0x203A
            | 0x2045..=0x2046
            | 0x207D..=0x207E
            | 0x208D..=0x208E
            | 0x2308..=0x230B
            | 0x2329..=0x232A
            | 0x275B..=0x2760
            | 0x2768..=0x2775
            | 0x27C5..=0x27C6
            | 0x27E6..=0x27EF
            | 0x2983..=0x2998
            | 0x29D8..=0x29DB
            | 0x29FC..=0x29FD
            | 0x2E00..=0x2E0D
            | 0x2E1C..=0x2E1D
            | 0x2E20..=0x2E29
            | 0x2E42
            | 0x3008..=0x3011
            | 0x3014..=0x301B
            | 0x301D..=0x301F
            | 0xFD3E..=0xFD3F
            | 0xFE17..=0xFE18
            | 0xFE35..=0xFE44
            | 0xFE47..=0xFE48
            | 0xFE59..=0xFE5E
            | 0xFF02
            | 0xFF07..=0xFF09
            | 0xFF3B
            | 0xFF3D
            | 0xFF5B
            | 0xFF5D
            | 0xFF5F..=0xFF60
            | 0xFF62..=0xFF63
    )
}

#[inline]
fn is_extend(cp: u32) -> bool {
    matches!(
        cp,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0711
            | 0x0730..=0x074A
            | 0x0900..=0x0903
            | 0x093A..=0x094F
            | 0x0951..=0x0957
            | 0x0962..=0x0963
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200C..=0x200D
            | 0x20D0..=0x20FF
            | 0x302A..=0x302F
            | 0x3099..=0x309A
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
    )
}

#[inline]
fn is_format(cp: u32) -> bool {
    matches!(
        cp,
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x200E..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
    )
}

#[inline]
fn is_decimal_or_sb_numeric(cp: u32) -> bool {
    matches!(
        cp,
        0x0660..=0x066C
            | 0x06F0..=0x06F9
            | 0x07C0..=0x07C9
            | 0x0966..=0x096F
            | 0x09E6..=0x09EF
            | 0x0A66..=0x0A6F
            | 0x0AE6..=0x0AEF
            | 0x0B66..=0x0B6F
            | 0x0BE6..=0x0BEF
            | 0x0C66..=0x0C6F
            | 0x0CE6..=0x0CEF
            | 0x0D66..=0x0D6F
            | 0x0E50..=0x0E59
            | 0x0ED0..=0x0ED9
            | 0x0F20..=0x0F29
            | 0x1040..=0x1049
            | 0xFF10..=0xFF19
    )
}

#[inline]
fn is_titlecase(cp: u32) -> bool {
    matches!(
        cp,
        0x01C5 | 0x01C8 | 0x01CB | 0x01F2 | 0x1F88..=0x1F8F | 0x1F98..=0x1F9F | 0x1FA8..=0x1FAF | 0x1FBC | 0x1FCC | 0x1FFC
    )
}
