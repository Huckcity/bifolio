//! Canonical catalog of Bifolio's 44 deterministic Localization QA rules,
//! mapping each stable `LqaRuleId` to its category, MQM dimension, default severity,
//! and SARIF 2.1.0 descriptor metadata.

use bifolio_core::{LqaCategory, LqaSeverity, MqmDimension};

/// Static descriptor for one LQA rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub short_description: &'static str,
    pub category: LqaCategory,
    pub mqm: MqmDimension,
    pub default_severity: LqaSeverity,
}

// --- Category 1: Tags & Markup ---
pub const TAG_MISSING: &str = "LQA-TAG-001";
pub const TAG_EXTRA: &str = "LQA-TAG-002";
pub const TAG_UNBALANCED: &str = "LQA-TAG-003";
pub const TAG_MISMATCHED: &str = "LQA-TAG-004";
pub const TAG_MALFORMED: &str = "LQA-TAG-005";
pub const TAG_REORDERED: &str = "LQA-TAG-006";
pub const TAG_EMPTY_PAIRED: &str = "LQA-TAG-007";

// --- Category 2: ICU MessageFormat & CLDR Plurals ---
pub const ICU_SYNTAX: &str = "LQA-ICU-001";
pub const ICU_MISSING_PLURAL_CAT: &str = "LQA-ICU-002";
pub const ICU_VAR_MISMATCH: &str = "LQA-ICU-003";
pub const ICU_TYPE_MISMATCH: &str = "LQA-ICU-004";
pub const ICU_HASH_MISSING: &str = "LQA-ICU-005";
pub const ICU_SELECT_MISMATCH: &str = "LQA-ICU-006";

// --- Category 3: Placeholders ---
pub const PH_MISSING: &str = "LQA-PH-001";
pub const PH_EXTRA: &str = "LQA-PH-002";
pub const PH_TYPE_OR_ORDER: &str = "LQA-PH-003";
pub const PH_NAMED_MISMATCH: &str = "LQA-PH-004";
pub const PH_POSITIONAL_MISMATCH: &str = "LQA-PH-005";
pub const PH_CORRUPTED: &str = "LQA-PH-006";

// --- Category 4: Numbers, URLs, Emails & Punctuation ---
pub const NUM_MISSING_OR_MISMATCH: &str = "LQA-NUM-001";
pub const NUM_EXTRA: &str = "LQA-NUM-002";
pub const CURRENCY_MISMATCH: &str = "LQA-NUM-003";
pub const URL_MISMATCH: &str = "LQA-URL-001";
pub const EMAIL_MISMATCH: &str = "LQA-EMAIL-001";
pub const ESCAPE_MISMATCH: &str = "LQA-ESC-001";
pub const WS_EDGE_MISMATCH: &str = "LQA-WS-001";
pub const WS_DOUBLE_SPACE: &str = "LQA-WS-002";
pub const PUNCT_END_MISMATCH: &str = "LQA-PUNCT-001";
pub const PUNCT_UNBALANCED: &str = "LQA-PUNCT-002";
pub const CONTROL_CHAR: &str = "LQA-PUNCT-003";

// --- Category 5: Terminology / TBX Glossary ---
pub const TERM_MISSING: &str = "LQA-TERM-001";
pub const TERM_FORBIDDEN: &str = "LQA-TERM-002";
pub const TERM_DNT_VIOLATION: &str = "LQA-TERM-003";

// --- Category 6: UI Length, Expansion & RTL/Bidi ---
pub const LEN_MAX_CHARS: &str = "LQA-LEN-001";
pub const LEN_MAX_WIDTH_PX: &str = "LQA-LEN-002";
pub const LEN_EXPANSION_RATIO: &str = "LQA-LEN-003";
pub const BIDI_UNBALANCED: &str = "LQA-BIDI-001";
pub const BIDI_OVERRIDE_LEAK: &str = "LQA-BIDI-002";

// --- Category 7: Consistency & Completeness ---
pub const COMP_EMPTY_TARGET: &str = "LQA-COMP-001";
pub const COMP_UNTRANSLATED_COPY: &str = "LQA-COMP-002";
pub const COMP_TRUNCATED: &str = "LQA-COMP-003";
pub const COMP_DUPLICATE_WORD: &str = "LQA-COMP-004";
pub const CONS_TARGET_INCONSISTENT: &str = "LQA-CONS-001";
pub const CONS_SOURCE_INCONSISTENT: &str = "LQA-CONS-002";

/// Complete ordered catalog of all 44 deterministic Bifolio LQA rules.
pub const ALL_RULES: &[RuleDescriptor] = &[
    // Tags (7)
    RuleDescriptor {
        id: TAG_MISSING,
        name: "MissingInlineTag",
        short_description: "Inline markup or XLIFF tag present in source is missing from target",
        category: LqaCategory::Tags,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: TAG_EXTRA,
        name: "ExtraInlineTag",
        short_description: "Unexpected inline markup or XLIFF tag in target not present in source",
        category: LqaCategory::Tags,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: TAG_UNBALANCED,
        name: "UnbalancedInlineTag",
        short_description: "Opening or closing inline markup tag is unbalanced in target",
        category: LqaCategory::Tags,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: TAG_MISMATCHED,
        name: "MismatchedInlineTag",
        short_description: "Closing tag does not match its corresponding opening tag or nesting order",
        category: LqaCategory::Tags,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: TAG_MALFORMED,
        name: "MalformedMarkupTag",
        short_description: "Malformed HTML/XML tag syntax or corrupted attribute in target",
        category: LqaCategory::Tags,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: TAG_REORDERED,
        name: "ReorderedInlineTags",
        short_description: "Inline markup tag sequence was reordered relative to source",
        category: LqaCategory::Tags,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: TAG_EMPTY_PAIRED,
        name: "EmptyPairedTag",
        short_description: "Paired inline tag has empty content in target while source tag had text",
        category: LqaCategory::Tags,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Warning,
    },
    // ICU & Plurals (6)
    RuleDescriptor {
        id: ICU_SYNTAX,
        name: "InvalidIcuSyntax",
        short_description: "Target contains syntactically invalid ICU MessageFormat markup",
        category: LqaCategory::IcuAndPlurals,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: ICU_MISSING_PLURAL_CAT,
        name: "MissingCldrPluralCategory",
        short_description: "Target ICU plural message is missing a CLDR plural category required for the target locale",
        category: LqaCategory::IcuAndPlurals,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: ICU_VAR_MISMATCH,
        name: "IcuVariableMismatch",
        short_description: "ICU MessageFormat argument variable names differ between source and target",
        category: LqaCategory::IcuAndPlurals,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: ICU_TYPE_MISMATCH,
        name: "IcuArgumentTypeMismatch",
        short_description: "ICU MessageFormat argument formatter type differs between source and target",
        category: LqaCategory::IcuAndPlurals,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: ICU_HASH_MISSING,
        name: "MissingIcuPluralHash",
        short_description: "Required '#' numeric substitution token is missing in an ICU plural branch",
        category: LqaCategory::IcuAndPlurals,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: ICU_SELECT_MISMATCH,
        name: "IcuSelectBranchMismatch",
        short_description: "ICU select branch keys in target do not match source branch keys",
        category: LqaCategory::IcuAndPlurals,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Error,
    },
    // Placeholders (6)
    RuleDescriptor {
        id: PH_MISSING,
        name: "MissingPlaceholder",
        short_description: "Format placeholder present in source is missing from target",
        category: LqaCategory::Placeholders,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: PH_EXTRA,
        name: "ExtraPlaceholder",
        short_description: "Unexpected format placeholder in target not present in source",
        category: LqaCategory::Placeholders,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: PH_TYPE_OR_ORDER,
        name: "PlaceholderTypeOrOrderMismatch",
        short_description: "Non-positional printf placeholder type or argument order differs from source",
        category: LqaCategory::Placeholders,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: PH_NAMED_MISMATCH,
        name: "NamedPlaceholderMismatch",
        short_description: "Named placeholder variables differ between source and target",
        category: LqaCategory::Placeholders,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: PH_POSITIONAL_MISMATCH,
        name: "PositionalPlaceholderMismatch",
        short_description: "Positional placeholder indices or types differ between source and target",
        category: LqaCategory::Placeholders,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    RuleDescriptor {
        id: PH_CORRUPTED,
        name: "CorruptedPlaceholderSyntax",
        short_description: "Target contains malformed or accidentally spaced placeholder syntax",
        category: LqaCategory::Placeholders,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Critical,
    },
    // Numbers, URLs, Emails & Punctuation (11)
    RuleDescriptor {
        id: NUM_MISSING_OR_MISMATCH,
        name: "NumericValueMismatch",
        short_description: "Numeric value in source is missing or altered in target",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::Accuracy,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: NUM_EXTRA,
        name: "ExtraNumericValue",
        short_description: "Target contains a numeric value not present in source",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::Accuracy,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: CURRENCY_MISMATCH,
        name: "CurrencySymbolMismatch",
        short_description: "Currency symbol or unit differs between source and target",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::LocaleConventions,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: URL_MISMATCH,
        name: "UrlMismatch",
        short_description: "URL in source is missing or corrupted in target",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::Accuracy,
        default_severity: LqaSeverity::Error,
    },
    RuleDescriptor {
        id: EMAIL_MISMATCH,
        name: "EmailMismatch",
        short_description: "Email address in source is missing or corrupted in target",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::Accuracy,
        default_severity: LqaSeverity::Error,
    },
    RuleDescriptor {
        id: ESCAPE_MISMATCH,
        name: "EscapeSequenceMismatch",
        short_description: "Escape sequence (e.g. \\n, \\t) count differs between source and target",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: WS_EDGE_MISMATCH,
        name: "EdgeWhitespaceMismatch",
        short_description: "Leading or trailing whitespace differs between source and target",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::Fluency,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: WS_DOUBLE_SPACE,
        name: "DoubleSpace",
        short_description: "Target contains consecutive multiple spaces",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::Fluency,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: PUNCT_END_MISMATCH,
        name: "EndPunctuationMismatch",
        short_description: "Terminal sentence punctuation differs between source and target",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::LocaleConventions,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: PUNCT_UNBALANCED,
        name: "UnbalancedBracketsOrQuotes",
        short_description: "Paired brackets, parentheses, or quotation marks are unbalanced in target",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::Fluency,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: CONTROL_CHAR,
        name: "ForbiddenControlCharacter",
        short_description: "Target contains a forbidden Unicode or ASCII control character",
        category: LqaCategory::NumbersDatesPunctuation,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Error,
    },
    // Terminology (3)
    RuleDescriptor {
        id: TERM_MISSING,
        name: "MissingGlossaryTerm",
        short_description: "Mandatory TBX glossary target term is missing from target",
        category: LqaCategory::Terminology,
        mqm: MqmDimension::Terminology,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: TERM_FORBIDDEN,
        name: "ForbiddenGlossaryTerm",
        short_description: "Target contains a forbidden / Do-Not-Use TBX glossary term",
        category: LqaCategory::Terminology,
        mqm: MqmDimension::Terminology,
        default_severity: LqaSeverity::Error,
    },
    RuleDescriptor {
        id: TERM_DNT_VIOLATION,
        name: "DoNotTranslateViolation",
        short_description: "Do-Not-Translate glossary term was omitted or altered in target",
        category: LqaCategory::Terminology,
        mqm: MqmDimension::Terminology,
        default_severity: LqaSeverity::Warning,
    },
    // UI Length & Bidi (5)
    RuleDescriptor {
        id: LEN_MAX_CHARS,
        name: "MaxLengthExceeded",
        short_description: "Target character count exceeds the unit's maximum length constraint",
        category: LqaCategory::UiLengthAndBidi,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Error,
    },
    RuleDescriptor {
        id: LEN_MAX_WIDTH_PX,
        name: "MaxPixelWidthExceeded",
        short_description: "Estimated rendered target width exceeds the unit's maximum pixel width",
        category: LqaCategory::UiLengthAndBidi,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Error,
    },
    RuleDescriptor {
        id: LEN_EXPANSION_RATIO,
        name: "ExcessiveExpansionRatio",
        short_description: "Target text expands far beyond the configured source-to-target ratio",
        category: LqaCategory::UiLengthAndBidi,
        mqm: MqmDimension::DesignAndMarkup,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: BIDI_UNBALANCED,
        name: "UnbalancedBidiControls",
        short_description: "Unicode bidirectional isolate, embedding, or override control is unbalanced",
        category: LqaCategory::UiLengthAndBidi,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Error,
    },
    RuleDescriptor {
        id: BIDI_OVERRIDE_LEAK,
        name: "LeakedBidiOverride",
        short_description: "Unicode bidirectional override (LRO/RLO) leaked into an LTR target locale",
        category: LqaCategory::UiLengthAndBidi,
        mqm: MqmDimension::Internationalization,
        default_severity: LqaSeverity::Warning,
    },
    // Consistency & Completeness (6)
    RuleDescriptor {
        id: COMP_EMPTY_TARGET,
        name: "EmptyOrMissingTarget",
        short_description: "Target translation is missing or empty for a non-empty source segment",
        category: LqaCategory::ConsistencyAndCompleteness,
        mqm: MqmDimension::Accuracy,
        default_severity: LqaSeverity::Error,
    },
    RuleDescriptor {
        id: COMP_UNTRANSLATED_COPY,
        name: "UntranslatedSourceCopy",
        short_description: "Target prose is identical to source across different languages",
        category: LqaCategory::ConsistencyAndCompleteness,
        mqm: MqmDimension::Accuracy,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: COMP_TRUNCATED,
        name: "SevereTargetTruncation",
        short_description: "Target translation appears severely truncated relative to a long source",
        category: LqaCategory::ConsistencyAndCompleteness,
        mqm: MqmDimension::Accuracy,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: COMP_DUPLICATE_WORD,
        name: "ConsecutiveDuplicateWord",
        short_description: "Target contains an accidentally repeated consecutive word",
        category: LqaCategory::ConsistencyAndCompleteness,
        mqm: MqmDimension::Fluency,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: CONS_TARGET_INCONSISTENT,
        name: "InconsistentTargetTranslation",
        short_description: "Identical source segments have inconsistent target translations in this document",
        category: LqaCategory::ConsistencyAndCompleteness,
        mqm: MqmDimension::Style,
        default_severity: LqaSeverity::Warning,
    },
    RuleDescriptor {
        id: CONS_SOURCE_INCONSISTENT,
        name: "InconsistentSourceForTarget",
        short_description: "Distinct source segments share an identical target translation in this document",
        category: LqaCategory::ConsistencyAndCompleteness,
        mqm: MqmDimension::Accuracy,
        default_severity: LqaSeverity::Warning,
    },
];

/// Look up a rule descriptor by its stable rule ID.
pub fn lookup_rule(id: &str) -> Option<&'static RuleDescriptor> {
    ALL_RULES.iter().find(|r| r.id == id)
}
