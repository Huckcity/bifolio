//! BCP-47 locale identifier parser, canonical normalizer, and script/direction helpers.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{BifolioError, Result};

/// Canonicalized BCP-47 locale identifier (e.g. `en-US`, `zh-Hans-CN`, `sr-Latn-RS`, `ar`).
///
/// Accepts hyphens or underscores (`en_US` -> `en-US`), normalizes casing per RFC 5646:
/// - `language`: lowercase (2–3 ASCII letters, e.g. `en`, `zh`, `fil`)
/// - `script`: Titlecase (4 ASCII letters, e.g. `Hans`, `Latn`, `Cyrl`)
/// - `region`: UPPERCASE (2 ASCII letters or 3 digits, e.g. `US`, `GB`, `419`)
/// - `variants`: lowercase (5–8 alphanumeric or digit + 3 alphanumeric)
/// - `extensions`: lowercase singleton + subtags (e.g. `u-ca-gregory`, `x-pseudo`)
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LocaleId {
    /// Primary ISO 639 language subtag (lowercase).
    pub language: String,
    /// Optional ISO 15924 script subtag (Titlecase).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// Optional ISO 3166-1 alpha-2 or UN M.49 numeric region subtag (UPPERCASE).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// Optional BCP-47 variant subtags (lowercase).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<String>,
    /// Optional BCP-47 extension or private-use subtags (lowercase).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
}

impl LocaleId {
    /// Parse and normalize a BCP-47 locale tag (accepting `-` or `_` separators and optional
    /// POSIX encoding suffixes like `.UTF-8`).
    pub fn parse(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(BifolioError::InvalidLocale {
                input: raw.to_string(),
                reason: "empty locale string".to_string(),
            });
        }

        // Strip optional POSIX codeset/modifier suffix (e.g. `de_DE.UTF-8@euro`).
        let base = trimmed
            .split('.')
            .next()
            .unwrap_or(trimmed)
            .split('@')
            .next()
            .unwrap_or(trimmed);

        // Handle POSIX "C" / "POSIX" gracefully by mapping to `en`.
        if base.eq_ignore_ascii_case("c") || base.eq_ignore_ascii_case("posix") {
            return Ok(Self {
                language: "en".to_string(),
                script: None,
                region: None,
                variants: Vec::new(),
                extensions: Vec::new(),
            });
        }

        let parts: Vec<&str> = base.split(['-', '_']).filter(|s| !s.is_empty()).collect();

        if parts.is_empty() {
            return Err(BifolioError::InvalidLocale {
                input: raw.to_string(),
                reason: "no subtags found".to_string(),
            });
        }

        let lang = parts[0];
        if !((2..=3).contains(&lang.len()) && lang.bytes().all(|b| b.is_ascii_alphabetic())) {
            return Err(BifolioError::InvalidLocale {
                input: raw.to_string(),
                reason: format!("invalid primary language subtag '{lang}'"),
            });
        }

        let language = normalize_legacy_language(&lang.to_ascii_lowercase());
        let mut idx = 1;
        let mut script = None;
        let mut region = None;
        let mut variants = Vec::new();
        let mut extensions = Vec::new();

        // Optional script (4 alphabetic)
        if idx < parts.len()
            && parts[idx].len() == 4
            && parts[idx].bytes().all(|b| b.is_ascii_alphabetic())
        {
            script = Some(title_case(parts[idx]));
            idx += 1;
        }

        // Optional region (2 alphabetic or 3 numeric)
        if idx < parts.len() && is_region(parts[idx]) {
            region = Some(parts[idx].to_ascii_uppercase());
            idx += 1;
        }

        // Variants and extensions/private-use
        while idx < parts.len() {
            let sub = parts[idx];
            if sub.len() == 1 && sub.bytes().all(|b| b.is_ascii_alphanumeric()) {
                // Singleton starts an extension or private-use sequence; consume remaining subtags.
                let ext = parts[idx..]
                    .iter()
                    .map(|p| p.to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join("-");
                extensions.push(ext);
                break;
            } else if is_variant(sub) {
                variants.push(sub.to_ascii_lowercase());
                idx += 1;
            } else {
                return Err(BifolioError::InvalidLocale {
                    input: raw.to_string(),
                    reason: format!("unrecognized subtag '{sub}'"),
                });
            }
        }

        Ok(Self {
            language,
            script,
            region,
            variants,
            extensions,
        })
    }

    /// Construct a language-only `LocaleId` for well-known valid tags or return an error.
    pub fn new(language: &str) -> Result<Self> {
        Self::parse(language)
    }

    /// Return the canonical BCP-47 hyphen-separated tag string (e.g. `zh-Hans-CN`).
    pub fn canonical(&self) -> String {
        let mut out = self.language.clone();
        if let Some(ref s) = self.script {
            out.push('-');
            out.push_str(s);
        }
        if let Some(ref r) = self.region {
            out.push('-');
            out.push_str(r);
        }
        for v in &self.variants {
            out.push('-');
            out.push_str(v);
        }
        for e in &self.extensions {
            out.push('-');
            out.push_str(e);
        }
        out
    }

    /// Return the language-only parent locale (e.g. `en-US` -> `en`).
    pub fn language_only(&self) -> Self {
        Self {
            language: self.language.clone(),
            script: None,
            region: None,
            variants: Vec::new(),
            extensions: Vec::new(),
        }
    }

    /// Return ordered CLDR-style fallback chain from most specific to least specific.
    pub fn fallback_chain(&self) -> Vec<String> {
        let mut chain = Vec::new();
        let full = self.canonical();
        chain.push(full);
        if self.script.is_some() && self.region.is_some() {
            chain.push(format!(
                "{}-{}",
                self.language,
                self.script.as_deref().unwrap_or("")
            ));
        }
        if !chain.contains(&self.language) {
            chain.push(self.language.clone());
        }
        chain
    }

    /// Returns true if the locale's primary script or language is right-to-left (RTL).
    pub fn is_rtl(&self) -> bool {
        if let Some(ref script) = self.script {
            return matches!(
                script.as_str(),
                "Arab" | "Hebr" | "Syrc" | "Thaa" | "Nkoo" | "Adlm"
            );
        }
        matches!(
            self.language.as_str(),
            "ar" | "he" | "fa" | "ur" | "ps" | "sd" | "ug" | "yi" | "dv" | "ku" | "ckb" | "syr"
        )
    }

    /// Returns true if two locales share the same primary language subtag.
    pub fn same_language(&self, other: &Self) -> bool {
        self.language == other.language
    }
}

impl fmt::Display for LocaleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

impl FromStr for LocaleId {
    type Err = BifolioError;

    fn from_str(s: &str) -> Result<Self> {
        Self::parse(s)
    }
}

fn normalize_legacy_language(lang: &str) -> String {
    match lang {
        "iw" => "he".to_string(),
        "in" => "id".to_string(),
        "ji" => "yi".to_string(),
        "mo" => "ro".to_string(),
        other => other.to_string(),
    }
}

fn title_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::with_capacity(s.len());
            out.push(first.to_ascii_uppercase());
            for c in chars {
                out.push(c.to_ascii_lowercase());
            }
            out
        }
        None => String::new(),
    }
}

fn is_region(sub: &str) -> bool {
    (sub.len() == 2 && sub.bytes().all(|b| b.is_ascii_alphabetic()))
        || (sub.len() == 3 && sub.bytes().all(|b| b.is_ascii_digit()))
}

fn is_variant(sub: &str) -> bool {
    let bytes = sub.as_bytes();
    if (5..=8).contains(&bytes.len()) && bytes.iter().all(|b| b.is_ascii_alphanumeric()) {
        return true;
    }
    bytes.len() == 4
        && bytes[0].is_ascii_digit()
        && bytes[1..].iter().all(|b| b.is_ascii_alphanumeric())
}
