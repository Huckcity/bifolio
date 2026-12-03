//! ICU / Java regex compatibility layer and fast dual-backend SRX matchers.
//!
//! Compiles SRX `<beforebreak>`, `<afterbreak>`, and `<languagemap>` patterns using
//! linear-time Rust `regex` by default, transparently falling back to `fancy-regex`
//! when a pattern uses lookaround (`(?<=...)`, `(?<!...)`, `(?=...)`, `(?!...)`) or
//! backreferences. Also accelerates common word-list abbreviation rules (`\b(?:...)\.`)
//! and whitespace `<afterbreak>` checks to O(1) without invoking the regex VM.

use std::collections::HashSet;

use bifolio_core::{BifolioError, Result};

/// Translate Java / ICU regex syntax extensions into Rust `regex` / `fancy-regex` syntax.
pub fn translate_icu_regex(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 8);
    let chars: Vec<char> = pattern.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let ch = chars[i];
        if ch == '\\' && i + 1 < len {
            let next = chars[i + 1];
            match next {
                '\\' => {
                    out.push_str("\\\\");
                    i += 2;
                    continue;
                }
                'Q' => {
                    // Quote literal characters until matching \E (or end of pattern).
                    i += 2;
                    while i < len {
                        if chars[i] == '\\' && i + 1 < len && chars[i + 1] == 'E' {
                            i += 2;
                            break;
                        }
                        let lit = chars[i];
                        if matches!(
                            lit,
                            '\\' | '.'
                                | '+'
                                | '*'
                                | '?'
                                | '('
                                | ')'
                                | '|'
                                | '['
                                | ']'
                                | '{'
                                | '}'
                                | '^'
                                | '$'
                        ) {
                            out.push('\\');
                        }
                        out.push(lit);
                        i += 1;
                    }
                    continue;
                }
                'u' if i + 5 < len && chars[i + 2..i + 6].iter().all(|c| c.is_ascii_hexdigit()) => {
                    out.push_str("\\x{");
                    for c in &chars[i + 2..i + 6] {
                        out.push(*c);
                    }
                    out.push('}');
                    i += 6;
                    continue;
                }
                'p' | 'P' if i + 2 < len && chars[i + 2] == '{' => {
                    if let Some(rel_end) = chars[i + 3..].iter().position(|&c| c == '}') {
                        let prop: String = chars[i + 3..i + 3 + rel_end].iter().collect();
                        let negated = next == 'P';
                        if let Some(mapped) = map_java_unicode_property(&prop, negated) {
                            out.push_str(&mapped);
                            i += 4 + rel_end;
                            continue;
                        }
                    }
                }
                _ => {}
            }
        }
        out.push(ch);
        i += 1;
    }

    out
}

fn map_java_unicode_property(prop: &str, negated: bool) -> Option<String> {
    let p = prop.strip_prefix("Is").unwrap_or(prop);
    let prefix = if negated { "\\P" } else { "\\p" };
    match p {
        "Lower" | "Lowercase" => Some(format!("{prefix}{{Ll}}")),
        "Upper" | "Uppercase" => Some(format!("{prefix}{{Lu}}")),
        "Digit" => Some(format!("{prefix}{{Nd}}")),
        "Alpha" | "Alphabetic" | "Letter" => Some(format!("{prefix}{{L}}")),
        "Punct" | "Punctuation" => Some(format!("{prefix}{{P}}")),
        "Space" | "White_Space" | "Whitespace" => {
            Some(if negated { "\\S" } else { "\\s" }.to_string())
        }
        "Alnum" => Some(if negated {
            "[^\\p{L}\\p{N}]".to_string()
        } else {
            "[\\p{L}\\p{N}]".to_string()
        }),
        "Blank" => Some(if negated {
            "[^ \\t\\p{Zs}]".to_string()
        } else {
            "[ \\t\\p{Zs}]".to_string()
        }),
        _ => None,
    }
}

/// Returns `true` for characters treated as `\w` word characters in Unicode regexes.
#[inline]
pub fn is_regex_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_combining_mark(c)
}

#[inline]
fn is_combining_mark(c: char) -> bool {
    matches!(
        c as u32,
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
            | 0x0900..=0x0903
            | 0x093A..=0x094F
            | 0x0951..=0x0957
            | 0x3099..=0x309A
            | 0xFE00..=0xFE0F
    )
}

/// Compiled matcher for an SRX `<languagemap languagepattern="...">`.
#[derive(Debug, Clone)]
pub enum LanguagePatternMatcher {
    MatchAll,
    Fast(regex::Regex),
    Fancy(fancy_regex::Regex),
}

impl LanguagePatternMatcher {
    pub fn compile(pattern: &str) -> Result<Self> {
        if pattern == ".*" || pattern == "^.*$" {
            return Ok(Self::MatchAll);
        }
        let translated = translate_icu_regex(pattern);
        let anchored = format!("\\A(?:{translated})\\z");
        if let Ok(re) = regex::Regex::new(&anchored) {
            return Ok(Self::Fast(re));
        }
        let fancy = fancy_regex::Regex::new(&anchored).map_err(|err| {
            BifolioError::Srx(format!("invalid SRX languagepattern '{pattern}': {err}"))
        })?;
        Ok(Self::Fancy(fancy))
    }

    #[inline]
    pub fn is_match(&self, locale_str: &str) -> bool {
        match self {
            Self::MatchAll => true,
            Self::Fast(re) => re.is_match(locale_str),
            Self::Fancy(re) => re.is_match(locale_str).unwrap_or(false),
        }
    }
}

/// Compiled matcher for an SRX `<beforebreak>` pattern tested against `&text[..pos]`.
#[derive(Debug, Clone)]
pub enum BeforeMatcher {
    Always,
    /// Fast O(1) lookup for `\b(?:w1|w2|...)\.` or `\b(?i:w1|w2|...)\.` word-list rules.
    AbbrevSet {
        case_insensitive: bool,
        words: HashSet<String>,
    },
    Fast(regex::Regex),
    Fancy(fancy_regex::Regex),
}

impl BeforeMatcher {
    pub fn compile(pattern: Option<&str>) -> Result<Self> {
        let Some(raw) = pattern else {
            return Ok(Self::Always);
        };
        if raw.is_empty() {
            return Ok(Self::Always);
        }
        if let Some((case_insensitive, words)) = try_extract_abbrev_set(raw) {
            return Ok(Self::AbbrevSet {
                case_insensitive,
                words,
            });
        }
        let translated = translate_icu_regex(raw);
        let anchored = format!("(?:{translated})\\z");
        if let Ok(re) = regex::Regex::new(&anchored) {
            return Ok(Self::Fast(re));
        }
        let fancy = fancy_regex::Regex::new(&anchored).map_err(|err| {
            BifolioError::Srx(format!("invalid SRX <beforebreak> '{raw}': {err}"))
        })?;
        Ok(Self::Fancy(fancy))
    }

    /// Returns `true` if the pattern matches immediately before the end of `prefix`.
    #[inline]
    pub fn matches_end(&self, prefix: &str) -> bool {
        match self {
            Self::Always => true,
            Self::AbbrevSet {
                case_insensitive,
                words,
            } => matches_abbrev_set(prefix, *case_insensitive, words),
            Self::Fast(re) => re.is_match(prefix),
            Self::Fancy(re) => re.is_match(prefix).unwrap_or(false),
        }
    }
}

/// Compiled matcher for an SRX `<afterbreak>` pattern tested against `&text[pos..]`.
#[derive(Debug, Clone)]
pub enum AfterMatcher {
    Always,
    Whitespace,
    WsThenNonUpper,
    WsThenNonLower,
    WsThenLower,
    WsThenUpper,
    Fast(regex::Regex),
    Fancy(fancy_regex::Regex),
}

impl AfterMatcher {
    pub fn compile(pattern: Option<&str>) -> Result<Self> {
        let Some(raw) = pattern else {
            return Ok(Self::Always);
        };
        match raw {
            "" => return Ok(Self::Always),
            "\\s" | "\\s+" => return Ok(Self::Whitespace),
            "\\s\\P{Lu}" => return Ok(Self::WsThenNonUpper),
            "\\s\\P{Ll}" => return Ok(Self::WsThenNonLower),
            "\\s\\p{Ll}" => return Ok(Self::WsThenLower),
            "\\s\\p{Lu}" => return Ok(Self::WsThenUpper),
            _ => {}
        }
        let translated = translate_icu_regex(raw);
        let anchored = format!("\\A(?:{translated})");
        if let Ok(re) = regex::Regex::new(&anchored) {
            return Ok(Self::Fast(re));
        }
        let fancy = fancy_regex::Regex::new(&anchored)
            .map_err(|err| BifolioError::Srx(format!("invalid SRX <afterbreak> '{raw}': {err}")))?;
        Ok(Self::Fancy(fancy))
    }

    /// Returns `true` if the pattern matches at the start of `suffix`.
    #[inline]
    pub fn matches_start(&self, suffix: &str) -> bool {
        match self {
            Self::Always => true,
            Self::Whitespace => suffix.chars().next().is_some_and(char::is_whitespace),
            Self::WsThenNonUpper => {
                let mut it = suffix.chars();
                matches!((it.next(), it.next()), (Some(a), Some(b)) if a.is_whitespace() && !b.is_uppercase())
            }
            Self::WsThenNonLower => {
                let mut it = suffix.chars();
                matches!((it.next(), it.next()), (Some(a), Some(b)) if a.is_whitespace() && !b.is_lowercase())
            }
            Self::WsThenLower => {
                let mut it = suffix.chars();
                matches!((it.next(), it.next()), (Some(a), Some(b)) if a.is_whitespace() && b.is_lowercase())
            }
            Self::WsThenUpper => {
                let mut it = suffix.chars();
                matches!((it.next(), it.next()), (Some(a), Some(b)) if a.is_whitespace() && b.is_uppercase())
            }
            Self::Fast(re) => re.is_match(suffix),
            Self::Fancy(re) => re.is_match(suffix).unwrap_or(false),
        }
    }
}

/// Sound pre-filter inferred from a `break="yes"` rule's patterns so non-matching
/// paragraphs can skip invoking the regex engine in nanoseconds.
#[derive(Debug, Clone, Copy)]
enum BreakTrigger {
    Any,
    Byte(u8),
    AnyOf3(u8, u8, u8),
    AnyOf3OrEllipsis(u8, u8, u8),
    Char(char),
    EllipsisOrDot,
    AsciiDigit,
    NonAscii,
    ArabicPunct,
}

impl BreakTrigger {
    fn infer(before: &str, after: &str) -> Self {
        // Prefer the rarest (most selective) sound precondition across before/after,
        // checking ONLY patterns without top-level `|` and without matching inside `[...]`.
        for pat in [after, before] {
            if pat.is_empty() || has_top_level_alternation(pat) {
                continue;
            }
            if contains_outside_char_class(pat, "©") {
                return Self::Char('©');
            }
            if contains_outside_char_class(pat, "\\u2026") || contains_outside_char_class(pat, "…")
            {
                return Self::Char('…');
            }
            if pat == "[\\n]+" || pat == "\\n+" || pat == "\\n" {
                return Self::Byte(b'\n');
            }
            if pat.contains("[:]+") {
                return Self::Byte(b':');
            }
            if pat.contains("[0-9]{1,2}") || pat.contains("[0-9]+") {
                return Self::AsciiDigit;
            }
            if pat.contains("[。！？]+") {
                return Self::NonAscii;
            }
            if pat.contains("[؟!۔]+") {
                return Self::ArabicPunct;
            }
        }
        // Ellipsis alternation rule `...(\u2026|\.\s*\.\s*\.)...`
        if before.contains("\\u2026") && before.contains("\\.") {
            return Self::EllipsisOrDot;
        }
        for pat in [before, after] {
            if pat.is_empty() || has_top_level_alternation(pat) {
                continue;
            }
            if pat.contains("[\\.!?…]") || pat.contains("[.!?…]") {
                return Self::AnyOf3OrEllipsis(b'.', b'!', b'?');
            }
            if pat.contains("[.!?]")
                || pat.contains("[.?!]")
                || pat.contains("[\\.!?]")
                || pat.contains("[\\.?!]")
            {
                return Self::AnyOf3(b'.', b'!', b'?');
            }
        }
        Self::Any
    }

    #[inline]
    fn matches(self, text: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Byte(b) => text.as_bytes().contains(&b),
            Self::AnyOf3(a, b, c) => text.as_bytes().iter().any(|&x| x == a || x == b || x == c),
            Self::AnyOf3OrEllipsis(a, b, c) => {
                text.as_bytes().iter().any(|&x| x == a || x == b || x == c) || text.contains('…')
            }
            Self::Char(ch) => text.contains(ch),
            Self::EllipsisOrDot => text.as_bytes().contains(&b'.') || text.contains('…'),
            Self::AsciiDigit => text.as_bytes().iter().any(u8::is_ascii_digit),
            Self::NonAscii => !text.is_ascii(),
            Self::ArabicPunct => {
                text.as_bytes().contains(&b'!') || text.contains('؟') || text.contains('۔')
            }
        }
    }
}

fn contains_outside_char_class(pat: &str, needle: &str) -> bool {
    let bytes = pat.as_bytes();
    let nbytes = needle.as_bytes();
    if nbytes.is_empty() || nbytes.len() > bytes.len() {
        return false;
    }
    let mut in_class = false;
    let mut escaped = false;
    let mut i = 0;
    while i < bytes.len() {
        if !in_class && !escaped && bytes[i..].starts_with(nbytes) {
            return true;
        }
        let b = bytes[i];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if in_class {
            if b == b']' {
                in_class = false;
            }
        } else if b == b'[' {
            in_class = true;
        }
        i += 1;
    }
    false
}

fn has_top_level_alternation(pat: &str) -> bool {
    let mut depth_paren = 0usize;
    let mut in_class = false;
    let mut escaped = false;
    for ch in pat.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if in_class {
            if ch == ']' {
                in_class = false;
            }
            continue;
        }
        match ch {
            '[' => in_class = true,
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            '|' if depth_paren == 0 => return true,
            _ => {}
        }
    }
    false
}

/// Compiled matcher for an SRX `break="yes"` rule that finds all candidate break offsets.
#[derive(Debug, Clone)]
pub struct BreakRuleMatcher {
    trigger: BreakTrigger,
    inner: BreakRuleMatcherInner,
}

#[derive(Debug, Clone)]
enum BreakRuleMatcherInner {
    /// Both `beforebreak` and `afterbreak` empty — matches every interior char boundary.
    Always,
    /// Only `beforebreak` is non-empty; breaks at each match end.
    BeforeOnlyFast(regex::Regex),
    BeforeOnlyFancy(fancy_regex::Regex),
    /// Only `afterbreak` is non-empty; breaks at each match start.
    AfterOnlyFast(regex::Regex),
    AfterOnlyFancy(fancy_regex::Regex),
    /// Both non-empty: `(<before>)(?:<after>)`; breaks at end of capture group 1.
    CombinedFast(regex::Regex),
    CombinedFancy(fancy_regex::Regex),
}

impl BreakRuleMatcher {
    pub fn compile(before: Option<&str>, after: Option<&str>) -> Result<Self> {
        let b = before.unwrap_or("");
        let a = after.unwrap_or("");
        let trigger = BreakTrigger::infer(b, a);
        let inner = match (b.is_empty(), a.is_empty()) {
            (true, true) => BreakRuleMatcherInner::Always,
            (false, true) => {
                let bt = translate_icu_regex(b);
                if let Ok(re) = regex::Regex::new(&bt) {
                    BreakRuleMatcherInner::BeforeOnlyFast(re)
                } else {
                    let fancy = fancy_regex::Regex::new(&bt).map_err(|err| {
                        BifolioError::Srx(format!("invalid SRX <beforebreak> '{b}': {err}"))
                    })?;
                    BreakRuleMatcherInner::BeforeOnlyFancy(fancy)
                }
            }
            (true, false) => {
                let at = translate_icu_regex(a);
                if let Ok(re) = regex::Regex::new(&at) {
                    BreakRuleMatcherInner::AfterOnlyFast(re)
                } else {
                    let fancy = fancy_regex::Regex::new(&at).map_err(|err| {
                        BifolioError::Srx(format!("invalid SRX <afterbreak> '{a}': {err}"))
                    })?;
                    BreakRuleMatcherInner::AfterOnlyFancy(fancy)
                }
            }
            (false, false) => {
                let bt = translate_icu_regex(b);
                let at = translate_icu_regex(a);
                let combined = format!("({bt})(?:{at})");
                if let Ok(re) = regex::Regex::new(&combined) {
                    BreakRuleMatcherInner::CombinedFast(re)
                } else {
                    let fancy = fancy_regex::Regex::new(&combined).map_err(|err| {
                        BifolioError::Srx(format!(
                            "invalid SRX break rule before='{b}' after='{a}': {err}"
                        ))
                    })?;
                    BreakRuleMatcherInner::CombinedFancy(fancy)
                }
            }
        };
        Ok(Self { trigger, inner })
    }

    /// Find all interior UTF-8 byte boundary offsets where this `break="yes"` rule matches.
    pub fn find_breaks(&self, text: &str, out: &mut Vec<usize>) {
        let len = text.len();
        if len <= 1 || !self.trigger.matches(text) {
            return;
        }
        match &self.inner {
            BreakRuleMatcherInner::Always => {
                for (idx, _) in text.char_indices().skip(1) {
                    out.push(idx);
                }
            }
            BreakRuleMatcherInner::BeforeOnlyFast(re) => {
                let mut pos = 0;
                while pos < len {
                    let Some(m) = re.find_at(text, pos) else {
                        break;
                    };
                    let end = m.end();
                    if end > 0 && end < len {
                        out.push(end);
                    }
                    pos = if end > pos {
                        end
                    } else {
                        next_char_boundary(text, pos)
                    };
                }
            }
            BreakRuleMatcherInner::BeforeOnlyFancy(re) => {
                let mut pos = 0;
                while pos < len {
                    let Ok(Some(m)) = re.find_from_pos(text, pos) else {
                        break;
                    };
                    let end = m.end();
                    if end > 0 && end < len {
                        out.push(end);
                    }
                    pos = if end > pos {
                        end
                    } else {
                        next_char_boundary(text, pos)
                    };
                }
            }
            BreakRuleMatcherInner::AfterOnlyFast(re) => {
                let mut pos = 0;
                while pos < len {
                    let Some(m) = re.find_at(text, pos) else {
                        break;
                    };
                    let start = m.start();
                    if start > 0 && start < len {
                        out.push(start);
                    }
                    pos = next_char_boundary(text, start.max(pos));
                }
            }
            BreakRuleMatcherInner::AfterOnlyFancy(re) => {
                let mut pos = 0;
                while pos < len {
                    let Ok(Some(m)) = re.find_from_pos(text, pos) else {
                        break;
                    };
                    let start = m.start();
                    if start > 0 && start < len {
                        out.push(start);
                    }
                    pos = next_char_boundary(text, start.max(pos));
                }
            }
            BreakRuleMatcherInner::CombinedFast(re) => {
                let mut pos = 0;
                let mut locs = re.capture_locations();
                while pos < len {
                    let Some(_) = re.captures_read_at(&mut locs, text, pos) else {
                        break;
                    };
                    let Some((g1_start, g1_end)) = locs.get(1) else {
                        break;
                    };
                    if g1_end > 0 && g1_end < len {
                        out.push(g1_end);
                    }
                    pos = if g1_end > pos {
                        g1_end
                    } else {
                        next_char_boundary(text, g1_start.max(pos))
                    };
                }
            }
            BreakRuleMatcherInner::CombinedFancy(re) => {
                let mut pos = 0;
                while pos < len {
                    let Ok(Some(caps)) = re.captures_from_pos(text, pos) else {
                        break;
                    };
                    let Some(g1) = caps.get(1) else {
                        break;
                    };
                    let g1_end = g1.end();
                    if g1_end > 0 && g1_end < len {
                        out.push(g1_end);
                    }
                    pos = if g1_end > pos {
                        g1_end
                    } else {
                        next_char_boundary(text, g1.start().max(pos))
                    };
                }
            }
        }
    }
}

#[inline]
fn next_char_boundary(text: &str, pos: usize) -> usize {
    if pos >= text.len() {
        return text.len();
    }
    let ch = text[pos..].chars().next().map_or(1, char::len_utf8);
    pos + ch
}

/// Checks whether `prefix` ends with `<word>.` where `<word>` has a preceding `\b` and is in `words`.
#[inline]
fn matches_abbrev_set(prefix: &str, case_insensitive: bool, words: &HashSet<String>) -> bool {
    let Some(without_dot) = prefix.strip_suffix('.') else {
        return false;
    };
    if without_dot.is_empty() {
        return false;
    }
    // Walk backwards across maximal contiguous regex word characters.
    let mut start = without_dot.len();
    for (idx, ch) in without_dot.char_indices().rev() {
        if is_regex_word_char(ch) {
            start = idx;
        } else {
            break;
        }
    }
    if start == without_dot.len() {
        return false;
    }
    let token = &without_dot[start..];
    if !case_insensitive {
        words.contains(token)
    } else if token.is_ascii() {
        // Fast stack-allocated ASCII lowercase for common Latin abbreviations.
        if token.len() <= 32 {
            let mut buf = [0u8; 32];
            for (dst, &src) in buf.iter_mut().zip(token.as_bytes()) {
                *dst = src.to_ascii_lowercase();
            }
            let lower = std::str::from_utf8(&buf[..token.len()]).unwrap_or("");
            words.contains(lower)
        } else {
            words.contains(&token.to_ascii_lowercase())
        }
    } else {
        words.contains(&token.to_lowercase())
    }
}

/// Recognizes pure word-list abbreviation patterns of the form:
/// - `\b(?i:w1|w2|...)\.`
/// - `\b(?:w1|w2|...)\.` or `\b(w1|w2|...)\.`
/// - `\b[Aa][Bb][Ss]\.` (ULI single-word case-insensitive form)
fn try_extract_abbrev_set(pattern: &str) -> Option<(bool, HashSet<String>)> {
    let inner = pattern.strip_prefix("\\b")?.strip_suffix("\\.")?;
    if inner.is_empty() {
        return None;
    }

    // Case 1: ULI single-word `[Aa][Bb][Ss]` pattern.
    if inner.starts_with('[') && !inner.contains('|') {
        if let Some(word) = parse_uli_ci_word(inner) {
            let mut set = HashSet::with_capacity(1);
            set.insert(word);
            return Some((true, set));
        }
        return None;
    }

    // Case 2: `(?i:...)`, `(?:...)`, or `(...)` alternation of plain word tokens.
    let (ci, body) = if let Some(b) = inner.strip_prefix("(?i:").and_then(|s| s.strip_suffix(')')) {
        (true, b)
    } else if let Some(b) = inner.strip_prefix("(?:").and_then(|s| s.strip_suffix(')')) {
        (false, b)
    } else if let Some(b) = inner.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        (false, b)
    } else if inner.chars().all(is_regex_word_char) {
        let mut set = HashSet::with_capacity(1);
        set.insert(inner.to_string());
        return Some((false, set));
    } else {
        return None;
    };

    if body.is_empty() {
        return None;
    }

    let mut words = HashSet::new();
    for part in body.split('|') {
        if part.is_empty() || !part.chars().all(is_regex_word_char) {
            return None;
        }
        if ci {
            words.insert(part.to_lowercase());
        } else {
            words.insert(part.to_string());
        }
    }
    Some((ci, words))
}

fn parse_uli_ci_word(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '[' {
            let a = chars.next()?;
            let b = chars.next()?;
            let close = chars.next()?;
            if close != ']' || !a.is_alphabetic() || !b.is_alphabetic() {
                return None;
            }
            let al = a.to_lowercase().to_string();
            let bl = b.to_lowercase().to_string();
            if al != bl {
                return None;
            }
            out.push_str(&al);
        } else {
            return None;
        }
    }
    if out.is_empty() { None } else { Some(out) }
}
