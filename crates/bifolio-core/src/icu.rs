//! ICU MessageFormat 1 & 2, CLDR 49 plural categories, placeholders, and pseudo-localization IR.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Unicode CLDR plural / ordinal keyword categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl PluralCategory {
    /// Canonical CLDR lowercase keyword string.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::One => "one",
            Self::Two => "two",
            Self::Few => "few",
            Self::Many => "many",
            Self::Other => "other",
        }
    }

    /// Parse a CLDR plural category keyword (case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "zero" => Some(Self::Zero),
            "one" => Some(Self::One),
            "two" => Some(Self::Two),
            "few" => Some(Self::Few),
            "many" => Some(Self::Many),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

impl fmt::Display for PluralCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Variable declaration in an ICU MessageFormat 2 (MF2) message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mf2Declaration {
    /// Variable identifier (without leading `$`).
    pub name: String,
    /// Expression or function annotation text.
    pub expression: String,
    /// True for `.input`, false for `.local`.
    pub is_input: bool,
}

/// Abstract syntax tree node for ICU MessageFormat 1 & 2 messages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IcuNode {
    /// Unescaped literal text span.
    Literal { value: String },
    /// Simple placeholder argument (`{name}`).
    Argument { name: String },
    /// Number argument (`{count, number, ::currency/EUR}`).
    Number {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<String>,
    },
    /// Date argument (`{d, date, short}`).
    Date {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<String>,
    },
    /// Time argument (`{t, time, medium}`).
    Time {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<String>,
    },
    /// Select branch (`{gender, select, female {...} male {...} other {...}}`).
    Select {
        name: String,
        options: BTreeMap<String, Vec<IcuNode>>,
    },
    /// Cardinal plural or ordinal selectordinal branch.
    Plural {
        name: String,
        #[serde(default)]
        offset: i64,
        #[serde(default)]
        is_ordinal: bool,
        options: BTreeMap<String, Vec<IcuNode>>,
    },
    /// `#` numeric substitution token inside a plural/selectordinal branch.
    Pound,
    /// Rich XML-like tag node inside ICU message (`<b>...</b>`).
    Tag {
        name: String,
        children: Vec<IcuNode>,
    },
    /// MessageFormat 2 structured message wrapper.
    Mf2Message {
        #[serde(default)]
        declarations: Vec<Mf2Declaration>,
        body: Vec<IcuNode>,
    },
}

/// Classification of an extracted placeholder or inline variable token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceholderKind {
    /// C/POSIX printf-style (`%s`, `%d`, `%1$s`, `%.2f`).
    Printf,
    /// Python/Ruby named printf (`%(name)s`, `%{name}`).
    PythonNamed,
    /// ICU MessageFormat simple variable (`{name}`).
    IcuNamed,
    /// ICU plural / selectordinal variable (`{count, plural, ...}`).
    IcuPlural,
    /// ICU select variable (`{gender, select, ...}`).
    IcuSelect,
    /// Mozilla Fluent variable reference (`{$count}`).
    FluentVariable,
    /// Mozilla Fluent term/message reference (`{-brand-name}`, `{other-msg}`).
    FluentTerm,
    /// Mustache / Handlebars / i18next double-brace (`{{name}}`).
    DoubleBrace,
    /// ES template / shell / Android / Fluent-like dollar brace (`${name}`).
    DollarBrace,
    /// Android positional/formatted placeholder (`%1$s`, `%2$d`).
    AndroidPositional,
    /// Apple Objective-C / Swift format specifier (`%@`, `%1$@`, `%lld`).
    AppleFormat,
    /// Inline HTML markup tag (`<b>`, `</a>`, `<br/>`).
    HtmlTag,
    /// Generic XML / XLIFF inline tag.
    XmlTag,
    /// Custom user-configured regex placeholder.
    Custom,
}

/// Single placeholder token extracted from a source or target string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placeholder {
    /// Exact raw matched substring (e.g. `%1$s`, `{$count}`, `{{user}}`).
    pub raw: String,
    /// Logical variable name when named (e.g. `count`, `user`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 1-based positional index when ordered (e.g. `1` for `%1$s`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<usize>,
    /// Placeholder syntax family.
    pub kind: PlaceholderKind,
    /// Format specifier or type suffix (e.g. `s`, `d`, `.2f`, `@`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_spec: Option<String>,
    /// Byte span `(start, end)` within the inspected string.
    pub span: (usize, usize),
}

/// Configuration for deterministic pseudo-localization & RTL/bidi UI stress simulation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PseudoConfig {
    /// Target string length multiplier (e.g. `1.35` simulates ~35% German/Finnish UI expansion).
    pub expansion_ratio: f32,
    /// Replace ASCII Latin letters with readable accented diacritics (e.g. `a` -> `å`).
    pub accented: bool,
    /// Wrap output with `[ ... ]` markers to detect truncation and unlocalized hardcoded text.
    pub brackets: bool,
    /// Simulate RTL mirrored layout / bidi markers (e.g. Arabic/Hebrew UI testing).
    pub mirror_rtl: bool,
    /// Inject Unicode RLM/RLO/PDF bidi isolation controls when `mirror_rtl` is enabled.
    pub bidi_controls: bool,
    /// Keep printf/ICU/Fluent/mustache placeholders intact without accenting or expanding them.
    pub preserve_placeholders: bool,
    /// Keep inline HTML/XML tags intact.
    pub preserve_tags: bool,
    /// Deterministic PRNG seed for reproducible padding output.
    pub seed: u64,
}

impl Default for PseudoConfig {
    fn default() -> Self {
        Self {
            expansion_ratio: 1.35,
            accented: true,
            brackets: true,
            mirror_rtl: false,
            bidi_controls: false,
            preserve_placeholders: true,
            preserve_tags: true,
            seed: 0xB1F0_1100,
        }
    }
}

/// Deterministic pseudo-localization transformation result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PseudoResult {
    /// Input text prior to transformation.
    pub original: String,
    /// Pseudo-localized output text.
    pub transformed: String,
    /// Measured character-length ratio (`transformed.chars().count() / original.chars().count()`).
    pub expansion_actual: f32,
    /// Placeholders detected and kept unmodified.
    #[serde(default)]
    pub preserved_placeholders: Vec<Placeholder>,
}
