//! Category 2: ICU MessageFormat & CLDR 49 Plural QA checks (`LQA-ICU-001` .. `LQA-ICU-006`).
//!
//! Includes a self-contained strict ICU MessageFormat 1 recursive-descent validator
//! (handling apostrophe quoting, `offset:`, strict CLDR / `=N` plural selectors,
//! required `other` branch, `#` pound tokens, nested sub-messages) and CLDR 49
//! target-locale required plural category verification.

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::{IcuEngine, LocaleId, PluralCategory};
use bifolio_icu::DefaultIcuEngine;

use crate::context::{IssueSink, SegmentCtx};
use crate::rules;

/// Parsed ICU AST node tailored for LQA validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IcuAst {
    Literal(String),
    Pound,
    SimpleArg {
        name: String,
    },
    TypedArg {
        name: String,
        arg_type: String,
        style: Option<String>,
    },
    Plural {
        name: String,
        is_ordinal: bool,
        offset: Option<u64>,
        branches: BTreeMap<String, Vec<IcuAst>>,
    },
    Select {
        name: String,
        branches: BTreeMap<String, Vec<IcuAst>>,
    },
}

/// Inspect whether text contains ICU MessageFormat constructs (excluding Mustache `{{...}}`,
/// Fluent `{$...}`, ES `${...}`, and Ruby `%{...}` placeholders).
pub fn contains_icu_braces(text: &str) -> bool {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        // Skip well-formed non-ICU brace syntaxes
        if bytes[i] == b'{' && i + 1 < len && bytes[i + 1] == b'{' {
            if let Some(rel_end) = text[i + 2..].find("}}") {
                i = i + 2 + rel_end + 2;
                continue;
            }
            // Broken `{{` is handled by placeholder checks, unless single braces also appear
            return false;
        }
        if bytes[i] == b'{' && i + 1 < len && bytes[i + 1] == b'$' {
            if let Some(rel_end) = text[i + 2..].find('}') {
                i = i + 2 + rel_end + 1;
                continue;
            }
            return false;
        }
        if (bytes[i] == b'$' || bytes[i] == b'%') && i + 1 < len && bytes[i + 1] == b'{' {
            if let Some(rel_end) = text[i + 2..].find('}') {
                i = i + 2 + rel_end + 1;
                continue;
            }
            return false;
        }
        if bytes[i] == b'{' || bytes[i] == b'}' {
            return true;
        }
        i += 1;
    }
    false
}

/// True if text parses as an ICU message containing at least one `plural` or `selectordinal` node.
pub fn has_icu_plural(text: &str) -> bool {
    if !contains_icu_braces(text) {
        return false;
    }
    let Ok(ast) = parse_icu_strict(text) else {
        return text.contains(", plural,") || text.contains(", selectordinal,");
    };
    ast_has_plural(&ast)
}

fn ast_has_plural(nodes: &[IcuAst]) -> bool {
    for node in nodes {
        match node {
            IcuAst::Plural { .. } => return true,
            IcuAst::Select { branches, .. } if branches.values().any(|b| ast_has_plural(b)) => {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// Extract only human prose literals from an ICU message (dropping argument names,
/// `plural`/`select` keywords, and branch keys so word-count/copy rules don't count ICU syntax).
pub fn extract_icu_prose(text: &str) -> Option<String> {
    if !contains_icu_braces(text) {
        return None;
    }
    let nodes = parse_icu_strict(text).ok()?;
    let mut out = String::new();
    collect_prose(&nodes, &mut out);
    Some(out)
}

fn collect_prose(nodes: &[IcuAst], out: &mut String) {
    for node in nodes {
        match node {
            IcuAst::Literal(s) => {
                if !out.is_empty() && !out.ends_with(' ') && !s.starts_with(' ') {
                    out.push(' ');
                }
                out.push_str(s);
            }
            IcuAst::Plural { branches, .. } | IcuAst::Select { branches, .. } => {
                for b in branches.values() {
                    collect_prose(b, out);
                }
            }
            IcuAst::Pound | IcuAst::SimpleArg { .. } | IcuAst::TypedArg { .. } => {}
        }
    }
}

/// Run all ICU MessageFormat & CLDR plural checks against a segment.
pub fn check_icu(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    // Also check structured unit.plurals (for PO/Android/xcstrings documents)
    if let Some(ref plurals) = ctx.unit.plurals
        && !plurals.target_forms.is_empty()
        && let Some(trg_loc) = ctx.target_locale
    {
        let required = required_cardinal_categories(trg_loc);
        for req in required {
            if !plurals.target_forms.contains_key(req) {
                sink.emit_seg(
                    ctx,
                    rules::ICU_MISSING_PLURAL_CAT,
                    format!(
                        "Structured plural unit is missing CLDR category '{}' required for locale '{}'",
                        req.as_str(),
                        trg_loc.canonical()
                    ),
                    None,
                    None,
                );
            }
        }
    }

    // Delegate ICU MessageFormat 2 (.input / .local / .match) validation to bifolio-icu.
    let trg_trim = ctx.target_text.trim_start();
    if trg_trim.starts_with(".input")
        || trg_trim.starts_with(".local")
        || trg_trim.starts_with(".match")
    {
        if let Err(err) = DefaultIcuEngine.validate_icu(ctx.target_text) {
            sink.emit_seg(
                ctx,
                rules::ICU_SYNTAX,
                format!("Invalid ICU MessageFormat 2 syntax in target: {err}"),
                None,
                None,
            );
        }
        return;
    }

    let src_has = contains_icu_braces(ctx.source_text);
    let trg_has = contains_icu_braces(ctx.target_text);
    if !src_has && !trg_has {
        return;
    }

    let trg_parsed = parse_icu_strict(ctx.target_text);
    let trg_ast = match trg_parsed {
        Ok(ast) => ast,
        Err((msg, offset)) => {
            sink.emit_seg(
                ctx,
                rules::ICU_SYNTAX,
                format!("Invalid ICU MessageFormat syntax in target: {msg}"),
                Some((offset, (offset + 1).min(ctx.target_text.len()))),
                None,
            );
            return;
        }
    };

    // Check required CLDR plural categories on target plural nodes
    if let Some(trg_loc) = ctx.target_locale {
        check_cldr_plural_categories(&trg_ast, trg_loc, ctx, sink);
    }

    // If source is also valid ICU, compare arguments, types, '#' tokens, and select branches
    if let Ok(src_ast) = parse_icu_strict(ctx.source_text) {
        let mut src_args: BTreeMap<String, &'static str> = BTreeMap::new();
        let mut trg_args: BTreeMap<String, &'static str> = BTreeMap::new();
        collect_args(&src_ast, &mut src_args);
        collect_args(&trg_ast, &mut trg_args);

        let src_names: BTreeSet<&str> = src_args.keys().map(String::as_str).collect();
        let trg_names: BTreeSet<&str> = trg_args.keys().map(String::as_str).collect();

        if src_names != trg_names {
            let missing: Vec<&str> = src_names.difference(&trg_names).copied().collect();
            let extra: Vec<&str> = trg_names.difference(&src_names).copied().collect();
            sink.emit_seg(
                ctx,
                rules::ICU_VAR_MISMATCH,
                format!("ICU variable mismatch (missing={missing:?}, extra={extra:?})"),
                None,
                missing.first().map(|m| format!("{{{m}}}")),
            );
        }

        for (name, &s_kind) in &src_args {
            if let Some(&t_kind) = trg_args.get(name)
                && s_kind != t_kind
            {
                sink.emit_seg(
                    ctx,
                    rules::ICU_TYPE_MISMATCH,
                    format!(
                        "ICU argument '{name}' changed formatter type from '{s_kind}' to '{t_kind}'"
                    ),
                    None,
                    None,
                );
            }
        }

        // Compare plural '#' tokens and select keys by argument name
        let mut src_plurals: BTreeMap<String, &BTreeMap<String, Vec<IcuAst>>> = BTreeMap::new();
        let mut trg_plurals: BTreeMap<String, &BTreeMap<String, Vec<IcuAst>>> = BTreeMap::new();
        collect_plurals(&src_ast, &mut src_plurals);
        collect_plurals(&trg_ast, &mut trg_plurals);

        for (name, src_branches) in &src_plurals {
            if let Some(trg_branches) = trg_plurals.get(name) {
                let src_other_uses_hash = src_branches
                    .get("other")
                    .is_some_and(|nodes| ast_uses_count_ref(nodes, name));
                if src_other_uses_hash {
                    // `other`, `few`, and `many` branches represent arbitrary quantities and
                    // must preserve `#` (or `{name}`). Exact/small lexical forms (`zero`, `one`,
                    // `two`, `=0`, `=1`, `=2`) may spell out the number lexically (e.g. Arabic
                    // `ملف واحد`, `ملفان`, German `ein Element`).
                    for branch_key in ["other", "few", "many"] {
                        if let Some(nodes) = trg_branches.get(branch_key)
                            && !ast_uses_count_ref(nodes, name)
                        {
                            sink.emit_seg(
                                ctx,
                                rules::ICU_HASH_MISSING,
                                format!(
                                    "ICU plural '{name}' branch '{branch_key}' is missing '#' numeric substitution"
                                ),
                                None,
                                Some("#".to_string()),
                            );
                        }
                    }
                }
            }
        }

        let mut src_selects: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        let mut trg_selects: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        collect_selects(&src_ast, &mut src_selects);
        collect_selects(&trg_ast, &mut trg_selects);

        for (name, src_keys) in &src_selects {
            if let Some(trg_keys) = trg_selects.get(name)
                && src_keys != trg_keys
            {
                sink.emit_seg(
                    ctx,
                    rules::ICU_SELECT_MISMATCH,
                    format!(
                        "ICU select '{name}' branch keys differ: source={src_keys:?}, target={trg_keys:?}"
                    ),
                    None,
                    None,
                );
            }
        }
    }
}

fn check_cldr_plural_categories(
    nodes: &[IcuAst],
    target_locale: &LocaleId,
    ctx: &SegmentCtx<'_>,
    sink: &mut IssueSink<'_>,
) {
    for node in nodes {
        match node {
            IcuAst::Plural {
                name,
                is_ordinal,
                branches,
                ..
            } => {
                let required = if *is_ordinal {
                    required_ordinal_categories(target_locale)
                } else {
                    required_cardinal_categories(target_locale)
                };
                let missing: Vec<&str> = required
                    .iter()
                    .map(PluralCategory::as_str)
                    .filter(|k| !branches.contains_key(*k))
                    .collect();
                if !missing.is_empty() {
                    sink.emit_seg(
                        ctx,
                        rules::ICU_MISSING_PLURAL_CAT,
                        format!(
                            "ICU {} '{name}' for locale '{}' is missing required CLDR plural categories: {:?}",
                            if *is_ordinal { "selectordinal" } else { "plural" },
                            target_locale.canonical(),
                            missing
                        ),
                        None,
                        None,
                    );
                }
                for branch_nodes in branches.values() {
                    check_cldr_plural_categories(branch_nodes, target_locale, ctx, sink);
                }
            }
            IcuAst::Select { branches, .. } => {
                for branch_nodes in branches.values() {
                    check_cldr_plural_categories(branch_nodes, target_locale, ctx, sink);
                }
            }
            _ => {}
        }
    }
}

/// CLDR 49 required cardinal plural categories for standard integer counts in software localization.
///
/// Note: Languages like `fr`, `es`, `it`, `pt`, `ca` introduced a compact-decimal `many` category
/// in CLDR 38+ exclusively for `e = 6` (millions, e.g. "1 million de fichiers"); standard UI
/// integer plural messages require `one` and `other`.
pub fn required_cardinal_categories(locale: &LocaleId) -> &'static [PluralCategory] {
    use PluralCategory::*;
    match locale.language.as_str() {
        // 1 category: other
        "ja" | "zh" | "ko" | "vi" | "th" | "id" | "ms" | "my" | "km" | "lo" | "bo" | "dz"
        | "jv" | "su" | "yo" | "ig" | "wo" | "ka" | "tr" | "az" | "kk" | "ky" | "uz" | "hu"
        | "fa" | "bm" | "kde" | "kea" | "ses" | "sg" | "to" | "ii" => &[Other],

        // 6 categories: zero, one, two, few, many, other
        "ar" | "cy" => &[Zero, One, Two, Few, Many, Other],

        // 5 categories: one, two, few, many, other
        "ga" | "mt" | "br" => &[One, Two, Few, Many, Other],

        // 4 categories: one, few, many, other (East & West Slavic, Baltic)
        "pl" | "ru" | "uk" | "be" | "cs" | "sk" | "lt" => &[One, Few, Many, Other],

        // 4 categories: one, two, few, other
        "sl" | "gd" | "dsb" | "hsb" => &[One, Two, Few, Other],

        // 3 categories: one, few, other
        "hr" | "sr" | "bs" | "ro" => &[One, Few, Other],

        // 3 categories: zero, one, other
        "lv" | "prg" => &[Zero, One, Other],

        // 3 categories: one, two, other
        "he" | "se" | "smj" | "smn" | "sms" | "iu" | "kw" => &[One, Two, Other],

        // 2 categories: one, other (Germanic, Romance, Greek, Indic, etc.)
        _ => &[One, Other],
    }
}

/// CLDR 49 required ordinal plural categories.
pub fn required_ordinal_categories(locale: &LocaleId) -> &'static [PluralCategory] {
    use PluralCategory::*;
    match locale.language.as_str() {
        "en" => &[One, Two, Few, Other],
        "cy" => &[Zero, One, Two, Few, Many, Other],
        "fr" | "sv" | "ga" | "hy" | "lo" | "ms" | "ne" | "sq" | "vi" => &[One, Other],
        "ca" => &[One, Two, Few, Other],
        "it" => &[Many, Other],
        "ka" => &[One, Many, Other],
        "uk" => &[Few, Other],
        "hu" => &[One, Other],
        _ => &[Other],
    }
}

fn collect_args(nodes: &[IcuAst], out: &mut BTreeMap<String, &'static str>) {
    for node in nodes {
        match node {
            IcuAst::SimpleArg { name } => {
                out.entry(name.clone()).or_insert("simple");
            }
            IcuAst::TypedArg { name, arg_type, .. } => {
                let kind = match arg_type.as_str() {
                    "number" => "number",
                    "date" => "date",
                    "time" => "time",
                    "spellout" => "spellout",
                    "ordinal" => "ordinal",
                    "duration" => "duration",
                    _ => "other",
                };
                out.insert(name.clone(), kind);
            }
            IcuAst::Plural {
                name,
                is_ordinal,
                branches,
                ..
            } => {
                out.insert(
                    name.clone(),
                    if *is_ordinal {
                        "selectordinal"
                    } else {
                        "plural"
                    },
                );
                for b in branches.values() {
                    collect_args(b, out);
                }
            }
            IcuAst::Select { name, branches } => {
                out.insert(name.clone(), "select");
                for b in branches.values() {
                    collect_args(b, out);
                }
            }
            IcuAst::Literal(_) | IcuAst::Pound => {}
        }
    }
}

fn collect_plurals<'a>(
    nodes: &'a [IcuAst],
    out: &mut BTreeMap<String, &'a BTreeMap<String, Vec<IcuAst>>>,
) {
    for node in nodes {
        match node {
            IcuAst::Plural { name, branches, .. } => {
                out.insert(name.clone(), branches);
                for b in branches.values() {
                    collect_plurals(b, out);
                }
            }
            IcuAst::Select { branches, .. } => {
                for b in branches.values() {
                    collect_plurals(b, out);
                }
            }
            _ => {}
        }
    }
}

fn collect_selects<'a>(nodes: &'a [IcuAst], out: &mut BTreeMap<String, BTreeSet<&'a str>>) {
    for node in nodes {
        match node {
            IcuAst::Select { name, branches } => {
                out.insert(name.clone(), branches.keys().map(String::as_str).collect());
                for b in branches.values() {
                    collect_selects(b, out);
                }
            }
            IcuAst::Plural { branches, .. } => {
                for b in branches.values() {
                    collect_selects(b, out);
                }
            }
            _ => {}
        }
    }
}

fn ast_uses_count_ref(nodes: &[IcuAst], var_name: &str) -> bool {
    for node in nodes {
        match node {
            IcuAst::Pound => return true,
            IcuAst::SimpleArg { name } | IcuAst::TypedArg { name, .. } if name == var_name => {
                return true;
            }
            IcuAst::Plural { branches, .. } | IcuAst::Select { branches, .. }
                if branches.values().any(|b| ast_uses_count_ref(b, var_name)) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Strict recursive-descent ICU MessageFormat 1 parser
// ---------------------------------------------------------------------------

/// Same limit as the `bifolio-icu` parsers. It also bounds the recursive AST walks above.
const MAX_NESTING_DEPTH: usize = 64;

struct IcuParser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

pub fn parse_icu_strict(input: &str) -> std::result::Result<Vec<IcuAst>, (String, usize)> {
    let mut parser = IcuParser {
        input,
        bytes: input.as_bytes(),
        pos: 0,
        depth: 0,
    };
    let nodes = parser.parse_message(false, false)?;
    if parser.pos < parser.bytes.len() {
        return Err((
            format!(
                "unexpected trailing character '{}'",
                parser.input[parser.pos..].chars().next().unwrap_or(' ')
            ),
            parser.pos,
        ));
    }
    Ok(nodes)
}

impl<'a> IcuParser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_message(
        &mut self,
        stop_at_brace: bool,
        in_plural: bool,
    ) -> std::result::Result<Vec<IcuAst>, (String, usize)> {
        let mut nodes = Vec::new();
        let mut lit = String::new();

        while self.pos < self.bytes.len() {
            // Skip non-ICU placeholder forms ({{var}}, {$var}, ${var}, %{var})
            if let Some(raw_len) = self.match_non_icu_placeholder() {
                lit.push_str(&self.input[self.pos..self.pos + raw_len]);
                self.pos += raw_len;
                continue;
            }

            let ch = self.input[self.pos..].chars().next().unwrap();
            match ch {
                '\'' => {
                    if self.pos + 1 < self.bytes.len() && self.bytes[self.pos + 1] == b'\'' {
                        lit.push('\'');
                        self.pos += 2;
                    } else if self.pos + 1 < self.bytes.len()
                        && (matches!(self.bytes[self.pos + 1], b'{' | b'}')
                            || (in_plural && self.bytes[self.pos + 1] == b'#'))
                    {
                        // Quoted literal escape block in ICU
                        let quote_start = self.pos;
                        self.pos += 1;
                        let mut closed = false;
                        while self.pos < self.bytes.len() {
                            let c = self.input[self.pos..].chars().next().unwrap();
                            if c == '\'' {
                                if self.pos + 1 < self.bytes.len()
                                    && self.bytes[self.pos + 1] == b'\''
                                {
                                    lit.push('\'');
                                    self.pos += 2;
                                } else {
                                    self.pos += 1;
                                    closed = true;
                                    break;
                                }
                            } else {
                                lit.push(c);
                                self.pos += c.len_utf8();
                            }
                        }
                        if !closed {
                            return Err((
                                "unclosed apostrophe escape in ICU message".to_string(),
                                quote_start,
                            ));
                        }
                    } else {
                        lit.push('\'');
                        self.pos += 1;
                    }
                }
                '#' if in_plural => {
                    if !lit.is_empty() {
                        nodes.push(IcuAst::Literal(std::mem::take(&mut lit)));
                    }
                    nodes.push(IcuAst::Pound);
                    self.pos += 1;
                }
                '{' => {
                    if !lit.is_empty() {
                        nodes.push(IcuAst::Literal(std::mem::take(&mut lit)));
                    }
                    let arg = self.parse_argument()?;
                    nodes.push(arg);
                }
                '}' => {
                    if stop_at_brace {
                        break;
                    }
                    return Err(("unmatched closing brace '}'".to_string(), self.pos));
                }
                other => {
                    lit.push(other);
                    self.pos += other.len_utf8();
                }
            }
        }

        if !lit.is_empty() {
            nodes.push(IcuAst::Literal(lit));
        }
        Ok(nodes)
    }

    fn match_non_icu_placeholder(&self) -> Option<usize> {
        let rest = &self.input[self.pos..];
        if let Some(after) = rest.strip_prefix("{{") {
            let end = after.find("}}")?;
            let inner = after[..end].trim();
            if !inner.is_empty()
                && inner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            {
                return Some(2 + end + 2);
            }
        } else if let Some(after) = rest.strip_prefix("{$") {
            let end = after.find('}')?;
            let inner = &after[..end];
            if !inner.is_empty()
                && inner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return Some(2 + end + 1);
            }
        } else if let Some(after) = rest.strip_prefix("${").or_else(|| rest.strip_prefix("%{")) {
            let end = after.find('}')?;
            let inner = &after[..end];
            if !inner.is_empty()
                && inner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            {
                return Some(2 + end + 1);
            }
        }
        None
    }

    fn parse_argument(&mut self) -> std::result::Result<IcuAst, (String, usize)> {
        let open_pos = self.pos;
        debug_assert_eq!(self.peek(), Some(b'{'));
        self.pos += 1;
        self.skip_ws();

        let name = self.parse_arg_name()?;
        self.skip_ws();

        match self.peek() {
            Some(b'}') => {
                self.pos += 1;
                Ok(IcuAst::SimpleArg { name })
            }
            Some(b',') => {
                self.pos += 1;
                self.skip_ws();
                let arg_type_pos = self.pos;
                let arg_type = self.parse_ident()?;
                self.skip_ws();

                match arg_type.as_str() {
                    "number" | "date" | "time" | "spellout" | "ordinal" | "duration" => {
                        let style = match self.peek() {
                            Some(b'}') => {
                                self.pos += 1;
                                None
                            }
                            Some(b',') => {
                                self.pos += 1;
                                self.skip_ws();
                                let style_start = self.pos;
                                while let Some(b) = self.peek() {
                                    if b == b'}' {
                                        break;
                                    }
                                    if b == b'{' {
                                        return Err((
                                            "unexpected '{' inside ICU style".to_string(),
                                            self.pos,
                                        ));
                                    }
                                    self.pos += 1;
                                }
                                if self.peek() != Some(b'}') {
                                    return Err((
                                        "unclosed '{' in ICU typed argument".to_string(),
                                        open_pos,
                                    ));
                                }
                                let s = self.input[style_start..self.pos].trim().to_string();
                                self.pos += 1;
                                if s.is_empty() {
                                    return Err((
                                        "empty style after comma in ICU argument".to_string(),
                                        style_start,
                                    ));
                                }
                                Some(s)
                            }
                            _ => {
                                return Err((
                                    "expected ',' or '}' after ICU argument type".to_string(),
                                    self.pos,
                                ));
                            }
                        };
                        Ok(IcuAst::TypedArg {
                            name,
                            arg_type,
                            style,
                        })
                    }
                    "plural" | "selectordinal" => {
                        if self.peek() != Some(b',') {
                            return Err((format!("expected ',' after ICU '{arg_type}'"), self.pos));
                        }
                        self.pos += 1;
                        self.skip_ws();

                        let mut offset = None;
                        if self.input[self.pos..].starts_with("offset:") {
                            self.pos += "offset:".len();
                            let num_start = self.pos;
                            while let Some(b) = self.peek() {
                                if b.is_ascii_whitespace() || b == b'{' || b == b'}' {
                                    break;
                                }
                                self.pos += 1;
                            }
                            let num_str = &self.input[num_start..self.pos];
                            let parsed_off = num_str.parse::<u64>().map_err(|_| {
                                (format!("invalid ICU plural offset '{num_str}'"), num_start)
                            })?;
                            offset = Some(parsed_off);
                            self.skip_ws();
                        }

                        let branches = self.parse_branches(true)?;
                        if self.peek() != Some(b'}') {
                            return Err((format!("unclosed '{{' in ICU {arg_type}"), open_pos));
                        }
                        self.pos += 1;
                        if !branches.contains_key("other") {
                            return Err((
                                format!("ICU {arg_type} missing required 'other' branch"),
                                open_pos,
                            ));
                        }
                        Ok(IcuAst::Plural {
                            name,
                            is_ordinal: arg_type == "selectordinal",
                            offset,
                            branches,
                        })
                    }
                    "select" => {
                        if self.peek() != Some(b',') {
                            return Err(("expected ',' after ICU 'select'".to_string(), self.pos));
                        }
                        self.pos += 1;
                        self.skip_ws();
                        let branches = self.parse_branches(false)?;
                        if self.peek() != Some(b'}') {
                            return Err(("unclosed '{' in ICU select".to_string(), open_pos));
                        }
                        self.pos += 1;
                        if !branches.contains_key("other") {
                            return Err((
                                "ICU select missing required 'other' branch".to_string(),
                                open_pos,
                            ));
                        }
                        Ok(IcuAst::Select { name, branches })
                    }
                    other => Err((
                        format!("unsupported ICU argument type '{other}'"),
                        arg_type_pos,
                    )),
                }
            }
            _ => Err((
                "unclosed '{' or unexpected token in ICU argument".to_string(),
                open_pos,
            )),
        }
    }

    fn parse_arg_name(&mut self) -> std::result::Result<String, (String, usize)> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(("expected ICU argument name".to_string(), start));
        }
        Ok(self.input[start..self.pos].to_string())
    }

    fn parse_ident(&mut self) -> std::result::Result<String, (String, usize)> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(("expected ICU argument type identifier".to_string(), start));
        }
        Ok(self.input[start..self.pos].to_string())
    }

    fn parse_branches(
        &mut self,
        is_plural: bool,
    ) -> std::result::Result<BTreeMap<String, Vec<IcuAst>>, (String, usize)> {
        let mut branches = BTreeMap::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None | Some(b'}') => break,
                _ => {}
            }
            let key_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() || b == b'{' || b == b'}' {
                    break;
                }
                self.pos += 1;
            }
            let key = self.input[key_start..self.pos].to_string();
            if key.is_empty() {
                return Err((
                    "expected selector keyword before '{'".to_string(),
                    key_start,
                ));
            }

            if is_plural && !is_valid_plural_selector(&key) {
                return Err((format!("invalid ICU plural selector '{key}'"), key_start));
            }

            self.skip_ws();
            if self.peek() != Some(b'{') {
                return Err((format!("expected '{{' after selector '{key}'"), self.pos));
            }
            let branch_open = self.pos;
            if self.depth >= MAX_NESTING_DEPTH {
                return Err((
                    format!("ICU message is nested too deeply (limit {MAX_NESTING_DEPTH})"),
                    branch_open,
                ));
            }
            self.pos += 1;
            self.depth += 1;
            let body = self.parse_message(true, is_plural)?;
            self.depth -= 1;
            if self.peek() != Some(b'}') {
                return Err((format!("unclosed '{{' in branch '{key}'"), branch_open));
            }
            self.pos += 1;
            if branches.insert(key.clone(), body).is_some() {
                return Err((format!("duplicate ICU selector '{key}'"), key_start));
            }
        }
        if branches.is_empty() {
            return Err(("expected at least one ICU branch".to_string(), self.pos));
        }
        Ok(branches)
    }
}

fn is_valid_plural_selector(key: &str) -> bool {
    if matches!(key, "zero" | "one" | "two" | "few" | "many" | "other") {
        return true;
    }
    if let Some(num) = key.strip_prefix('=') {
        if num.is_empty() {
            return false;
        }
        let mut saw_dot = false;
        let mut saw_digit = false;
        for b in num.bytes() {
            if b.is_ascii_digit() {
                saw_digit = true;
            } else if b == b'.' && !saw_dot {
                saw_dot = true;
            } else {
                return false;
            }
        }
        return saw_digit && !num.ends_with('.');
    }
    false
}
