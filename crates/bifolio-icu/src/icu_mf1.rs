//! Full recursive-descent ICU MessageFormat 1 parser matching the ICU / FormatJS specification.
//!
//! Supports:
//! - Exact ICU apostrophe escaping (`''` -> `'`, `'{...}'` / `'<'` / `'#'` quoted literals)
//! - Simple arguments (`{name}`)
//! - Number, date, and time arguments with styles and skeletons (`{n, number, ::currency/EUR}`)
//! - `select`, `plural`, and `selectordinal` arguments with `offset:N`, `=N` exact selectors,
//!   keyword selectors, duplicate selector detection, mandatory `other` clause, and `#` pound tokens
//! - Arbitrary nesting of `plural`, `select`, `selectordinal`, and XML/HTML tags
//! - Strict XML/HTML rich tag balancing (`<b>...</b>`, `<a-link>...</a-link>`, self-closing `<br/>`)

use std::collections::BTreeMap;

use bifolio_core::{BifolioError, IcuNode, Placeholder, PlaceholderKind, Result};

/// Parse an ICU MessageFormat 1 message into a typed `Vec<IcuNode>` AST.
pub fn parse_icu_mf1(input: &str) -> Result<Vec<IcuNode>> {
    let mut parser = Mf1Parser::new(input);
    let nodes = parser.parse_message(0, None, false)?;
    if !parser.is_eof() {
        return Err(parser.err("unexpected trailing content"));
    }
    Ok(nodes)
}

/// Parse an ICU MessageFormat 1 message and extract all argument placeholders (with exact spans).
pub fn extract_icu_placeholders(input: &str) -> Result<Vec<Placeholder>> {
    let mut parser = Mf1Parser::new(input);
    let _nodes = parser.parse_message(0, None, false)?;
    if !parser.is_eof() {
        return Err(parser.err("unexpected trailing content"));
    }
    Ok(parser.placeholders)
}

const MAX_NESTING_DEPTH: usize = 64;

struct Mf1Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
    placeholders: Vec<Placeholder>,
}

impl<'a> Mf1Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            depth: 0,
            placeholders: Vec::new(),
        }
    }

    fn enter_nested<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= MAX_NESTING_DEPTH {
            return Err(self.err("maximum ICU nesting depth exceeded"));
        }
        self.depth += 1;
        let res = f(self);
        self.depth -= 1;
        res
    }

    #[inline]
    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    #[inline]
    fn peek_byte(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    #[inline]
    fn peek_byte_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    #[inline]
    fn peek_char(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    #[inline]
    fn bump_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn err(&self, msg: impl Into<String>) -> BifolioError {
        BifolioError::Icu {
            message: msg.into(),
            offset: Some(self.pos),
        }
    }

    fn err_at(&self, offset: usize, msg: impl Into<String>) -> BifolioError {
        BifolioError::Icu {
            message: msg.into(),
            offset: Some(offset),
        }
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.peek_char() {
            if is_pattern_whitespace(ch) {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    /// Parse a sequence of ICU elements until EOF, closing `}` (if `nesting_level > 0`),
    /// or matching `</tag>` (if `parent_tag` is `Some`).
    fn parse_message(
        &mut self,
        nesting_level: usize,
        parent_tag: Option<&str>,
        in_plural: bool,
    ) -> Result<Vec<IcuNode>> {
        let mut nodes: Vec<IcuNode> = Vec::new();

        while !self.is_eof() {
            let b = self.bytes[self.pos];
            match b {
                b'}' if nesting_level > 0 => {
                    if let Some(tag) = parent_tag {
                        return Err(self.err(format!("unclosed tag '<{tag}>' before '}}'")));
                    }
                    break;
                }
                b'{' => {
                    let arg = self.parse_argument(nesting_level)?;
                    nodes.push(arg);
                }
                b'#' if in_plural => {
                    self.pos += 1;
                    nodes.push(IcuNode::Pound);
                }
                b'<' => {
                    if self.peek_byte_at(1) == Some(b'/') {
                        // Closing tag
                        let close_start = self.pos;
                        if let Some(expected_tag) = parent_tag {
                            let closed_name = self.parse_closing_tag()?;
                            if closed_name == expected_tag {
                                return Ok(nodes);
                            }
                            return Err(self.err_at(
                                close_start,
                                format!(
                                    "mismatched closing tag '</{closed_name}>', expected '</{expected_tag}>'"
                                ),
                            ));
                        }
                        return Err(self.err_at(close_start, "unmatched closing tag"));
                    } else if self
                        .peek_byte_at(1)
                        .is_some_and(|next| next.is_ascii_alphabetic())
                    {
                        let tag_node = self.parse_tag(nesting_level, in_plural)?;
                        push_or_merge_node(&mut nodes, tag_node);
                    } else {
                        // Plain `<` literal (e.g. `a < b`, `<123>`, `<<b>`).
                        let lit =
                            self.parse_literal(nesting_level, parent_tag.is_some(), in_plural);
                        push_literal(&mut nodes, lit);
                    }
                }
                _ => {
                    let lit = self.parse_literal(nesting_level, parent_tag.is_some(), in_plural);
                    push_literal(&mut nodes, lit);
                }
            }
        }

        if let Some(tag) = parent_tag {
            return Err(self.err(format!("unclosed tag '<{tag}>'")));
        }

        Ok(nodes)
    }

    /// Parse literal text, handling ICU apostrophe escaping (`''` and `'syntax...'`).
    fn parse_literal(&mut self, nesting_level: usize, _in_tag: bool, in_plural: bool) -> String {
        let mut out = String::new();
        let mut is_first = true;

        while let Some(ch) = self.peek_char() {
            match ch {
                '{' => break,
                '}' if nesting_level > 0 => break,
                '#' if in_plural => break,
                '<' if !is_first => {
                    if self.peek_byte_at(1) == Some(b'/')
                        || self
                            .peek_byte_at(1)
                            .is_some_and(|b| b.is_ascii_alphabetic())
                    {
                        break;
                    }
                    self.pos += 1;
                    out.push('<');
                }
                '\'' => {
                    self.pos += 1;
                    match self.peek_byte() {
                        Some(b'\'') => {
                            // `''` -> single literal apostrophe
                            self.pos += 1;
                            out.push('\'');
                        }
                        Some(next) if is_apostrophe_escape_target(next, in_plural) => {
                            // Quoted literal span until next unescaped `'` (or EOF).
                            while let Some(qc) = self.bump_char() {
                                if qc == '\'' {
                                    if self.peek_byte() == Some(b'\'') {
                                        self.pos += 1;
                                        out.push('\'');
                                    } else {
                                        break;
                                    }
                                } else {
                                    out.push(qc);
                                }
                            }
                        }
                        _ => {
                            // Standalone apostrophe before normal char or EOF
                            out.push('\'');
                        }
                    }
                }
                _ => {
                    self.pos += ch.len_utf8();
                    out.push(ch);
                }
            }
            is_first = false;
        }

        out
    }

    /// Parse an opening or self-closing tag `<name>` / `<name/>`.
    fn parse_tag(&mut self, nesting_level: usize, in_plural: bool) -> Result<IcuNode> {
        let tag_start = self.pos;
        self.pos += 1; // consume '<'
        let name_start = self.pos;
        while let Some(ch) = self.peek_char() {
            if is_tag_name_char(ch) {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        let name = &self.src[name_start..self.pos];
        if name.is_empty() {
            return Err(self.err_at(tag_start, "invalid empty tag name"));
        }

        self.skip_whitespace();

        if self.peek_byte() == Some(b'/') && self.peek_byte_at(1) == Some(b'>') {
            self.pos += 2;
            // Self-closing tag produces literal text (matching FormatJS behavior).
            return Ok(IcuNode::Literal {
                value: self.src[tag_start..self.pos].to_string(),
            });
        }

        if self.peek_byte() != Some(b'>') {
            return Err(self.err_at(
                tag_start,
                format!("invalid tag '<{name}': expected '>' or '/>'"),
            ));
        }
        self.pos += 1; // consume '>'

        let name_owned = name.to_string();
        let children =
            self.enter_nested(|p| p.parse_message(nesting_level, Some(&name_owned), in_plural))?;
        Ok(IcuNode::Tag {
            name: name_owned,
            children,
        })
    }

    /// Parse a closing tag `</name>`.
    fn parse_closing_tag(&mut self) -> Result<String> {
        let start = self.pos;
        if self.peek_byte() != Some(b'<') || self.peek_byte_at(1) != Some(b'/') {
            return Err(self.err_at(start, "expected closing tag '</'"));
        }
        self.pos += 2;
        let name_start = self.pos;
        if self.peek_byte().is_some_and(|b| b.is_ascii_alphabetic()) {
            while let Some(ch) = self.peek_char() {
                if is_tag_name_char(ch) {
                    self.pos += ch.len_utf8();
                } else {
                    break;
                }
            }
        }
        let name = self.src[name_start..self.pos].to_string();
        self.skip_whitespace();
        if name.is_empty() || self.peek_byte() != Some(b'>') {
            return Err(self.err_at(start, "malformed closing tag"));
        }
        self.pos += 1; // consume '>'
        Ok(name)
    }

    /// Parse `{arg}` or `{arg, type [, style/options]}`.
    fn parse_argument(&mut self, nesting_level: usize) -> Result<IcuNode> {
        let arg_start = self.pos;
        self.pos += 1; // consume '{'
        self.skip_whitespace();

        if self.is_eof() {
            return Err(self.err_at(arg_start, "unclosed '{' in ICU message"));
        }
        if self.peek_byte() == Some(b'}') {
            return Err(self.err_at(arg_start, "empty argument '{}'"));
        }

        let name = self.parse_identifier()?;
        if name.is_empty() {
            return Err(self.err_at(arg_start, "expected argument name after '{'"));
        }

        self.skip_whitespace();

        match self.peek_byte() {
            Some(b'}') => {
                self.pos += 1;
                let span = (arg_start, self.pos);
                self.placeholders.push(Placeholder {
                    raw: self.src[span.0..span.1].to_string(),
                    name: Some(name.clone()),
                    position: None,
                    kind: PlaceholderKind::IcuNamed,
                    format_spec: None,
                    span,
                });
                Ok(IcuNode::Argument { name })
            }
            Some(b',') => {
                self.pos += 1; // consume ','
                self.skip_whitespace();
                let type_start = self.pos;
                let arg_type = self.parse_identifier()?;
                if arg_type.is_empty() {
                    return Err(self.err_at(type_start, "expected argument type after ','"));
                }
                self.skip_whitespace();

                match arg_type.as_str() {
                    "number" | "date" | "time" => {
                        let style = match self.peek_byte() {
                            Some(b'}') => {
                                self.pos += 1;
                                None
                            }
                            Some(b',') => {
                                self.pos += 1;
                                self.skip_whitespace();
                                let style_str = self.parse_simple_arg_style()?;
                                if style_str.is_empty() {
                                    return Err(self.err(format!(
                                        "expected non-empty style for '{arg_type}' argument"
                                    )));
                                }
                                if self.peek_byte() != Some(b'}') {
                                    return Err(self.err("expected '}' after argument style"));
                                }
                                self.pos += 1;
                                Some(style_str)
                            }
                            _ => {
                                return Err(self.err(format!(
                                    "expected ',' or '}}' after argument type '{arg_type}'"
                                )));
                            }
                        };
                        let span = (arg_start, self.pos);
                        self.placeholders.push(Placeholder {
                            raw: self.src[span.0..span.1].to_string(),
                            name: Some(name.clone()),
                            position: None,
                            kind: PlaceholderKind::IcuNamed,
                            format_spec: style.clone().or_else(|| Some(arg_type.clone())),
                            span,
                        });
                        match arg_type.as_str() {
                            "number" => Ok(IcuNode::Number { name, style }),
                            "date" => Ok(IcuNode::Date { name, style }),
                            _ => Ok(IcuNode::Time { name, style }),
                        }
                    }
                    "select" => {
                        if self.peek_byte() != Some(b',') {
                            return Err(self.err("expected ',' after 'select'"));
                        }
                        self.pos += 1;
                        self.skip_whitespace();
                        let ph_idx = self.placeholders.len();
                        self.placeholders.push(Placeholder {
                            raw: String::new(),
                            name: Some(name.clone()),
                            position: None,
                            kind: PlaceholderKind::IcuSelect,
                            format_spec: Some("select".to_string()),
                            span: (arg_start, arg_start),
                        });
                        let options = self.parse_select_options(nesting_level + 1)?;
                        if self.peek_byte() != Some(b'}') {
                            return Err(self.err("expected '}' closing select argument"));
                        }
                        self.pos += 1;
                        let span = (arg_start, self.pos);
                        self.placeholders[ph_idx].raw = self.src[span.0..span.1].to_string();
                        self.placeholders[ph_idx].span = span;
                        Ok(IcuNode::Select { name, options })
                    }
                    "plural" | "selectordinal" => {
                        let is_ordinal = arg_type == "selectordinal";
                        if self.peek_byte() != Some(b',') {
                            return Err(self.err(format!("expected ',' after '{arg_type}'")));
                        }
                        self.pos += 1;
                        self.skip_whitespace();
                        let ph_idx = self.placeholders.len();
                        self.placeholders.push(Placeholder {
                            raw: String::new(),
                            name: Some(name.clone()),
                            position: None,
                            kind: PlaceholderKind::IcuPlural,
                            format_spec: Some(arg_type.clone()),
                            span: (arg_start, arg_start),
                        });
                        let (offset, options) =
                            self.parse_plural_options(nesting_level + 1, is_ordinal)?;
                        if self.peek_byte() != Some(b'}') {
                            return Err(
                                self.err(format!("expected '}}' closing {arg_type} argument"))
                            );
                        }
                        self.pos += 1;
                        let span = (arg_start, self.pos);
                        self.placeholders[ph_idx].raw = self.src[span.0..span.1].to_string();
                        self.placeholders[ph_idx].span = span;
                        Ok(IcuNode::Plural {
                            name,
                            offset,
                            is_ordinal,
                            options,
                        })
                    }
                    other => {
                        Err(self.err_at(type_start, format!("invalid ICU argument type '{other}'")))
                    }
                }
            }
            Some(_) => Err(self.err("malformed ICU argument: expected ',' or '}'")),
            None => Err(self.err_at(arg_start, "unclosed '{' in ICU argument")),
        }
    }

    /// Parse a simple argument style (`number`/`date`/`time`) until unquoted `}`.
    fn parse_simple_arg_style(&mut self) -> Result<String> {
        let mut out = String::new();
        let mut nested_braces = 0usize;

        while let Some(ch) = self.peek_char() {
            match ch {
                '\'' => {
                    self.pos += 1;
                    out.push('\'');
                    if self.peek_byte() == Some(b'\'') {
                        self.pos += 1;
                        out.push('\'');
                    } else {
                        // Quoted span inside style
                        while let Some(qc) = self.bump_char() {
                            out.push(qc);
                            if qc == '\'' {
                                if self.peek_byte() == Some(b'\'') {
                                    self.pos += 1;
                                    out.push('\'');
                                } else {
                                    break;
                                }
                            }
                        }
                    }
                }
                '{' => {
                    nested_braces += 1;
                    self.pos += 1;
                    out.push('{');
                }
                '}' => {
                    if nested_braces > 0 {
                        nested_braces -= 1;
                        self.pos += 1;
                        out.push('}');
                    } else {
                        break;
                    }
                }
                _ => {
                    self.pos += ch.len_utf8();
                    out.push(ch);
                }
            }
        }

        if nested_braces > 0 {
            return Err(self.err("unclosed '{' inside argument style"));
        }

        Ok(out.trim().to_string())
    }

    /// Parse `select` selector options (`selector {message} ...`).
    fn parse_select_options(
        &mut self,
        nesting_level: usize,
    ) -> Result<BTreeMap<String, Vec<IcuNode>>> {
        self.enter_nested(|p| p.parse_select_options_inner(nesting_level))
    }

    fn parse_select_options_inner(
        &mut self,
        nesting_level: usize,
    ) -> Result<BTreeMap<String, Vec<IcuNode>>> {
        let mut options: BTreeMap<String, Vec<IcuNode>> = BTreeMap::new();

        loop {
            self.skip_whitespace();
            if self.is_eof() || self.peek_byte() == Some(b'}') {
                break;
            }
            let sel_start = self.pos;
            let selector = self.parse_identifier()?;
            if selector.is_empty() {
                return Err(self.err_at(sel_start, "expected select selector identifier"));
            }
            self.skip_whitespace();
            if self.peek_byte() != Some(b'{') {
                return Err(self.err(format!("expected '{{' after select selector '{selector}'")));
            }
            self.pos += 1; // consume '{'
            let branch = self.parse_message(nesting_level, None, false)?;
            if self.peek_byte() != Some(b'}') {
                return Err(self.err(format!("unclosed '{{' for select branch '{selector}'")));
            }
            self.pos += 1; // consume '}'
            if options.insert(selector.clone(), branch).is_some() {
                return Err(
                    self.err_at(sel_start, format!("duplicate select selector '{selector}'"))
                );
            }
        }

        if options.is_empty() {
            return Err(self.err("expected at least one select option"));
        }
        if !options.contains_key("other") {
            return Err(self.err("ICU select missing required 'other' branch"));
        }
        Ok(options)
    }

    /// Parse `plural` / `selectordinal` offset and selector options.
    fn parse_plural_options(
        &mut self,
        nesting_level: usize,
        is_ordinal: bool,
    ) -> Result<(i64, BTreeMap<String, Vec<IcuNode>>)> {
        self.enter_nested(|p| p.parse_plural_options_inner(nesting_level, is_ordinal))
    }

    fn parse_plural_options_inner(
        &mut self,
        nesting_level: usize,
        is_ordinal: bool,
    ) -> Result<(i64, BTreeMap<String, Vec<IcuNode>>)> {
        let mut offset = 0i64;
        let mut has_offset = false;
        let mut options: BTreeMap<String, Vec<IcuNode>> = BTreeMap::new();

        loop {
            self.skip_whitespace();
            if self.is_eof() || self.peek_byte() == Some(b'}') {
                break;
            }

            // Optional `offset:N` (only allowed before any selector branch, once)
            if !has_offset && options.is_empty() && self.src[self.pos..].starts_with("offset:") {
                self.pos += "offset:".len();
                self.skip_whitespace();
                offset = self.parse_signed_int()?;
                has_offset = true;
                continue;
            }

            let sel_start = self.pos;
            let selector = if self.peek_byte() == Some(b'=') {
                self.pos += 1;
                let num = self.parse_signed_int()?;
                format!("={num}")
            } else {
                let kw = self.parse_identifier()?;
                if kw.is_empty() {
                    return Err(self.err_at(sel_start, "expected plural selector"));
                }
                kw
            };

            self.skip_whitespace();
            if self.peek_byte() != Some(b'{') {
                return Err(self.err(format!("expected '{{' after plural selector '{selector}'")));
            }
            self.pos += 1; // consume '{'
            let branch = self.parse_message(nesting_level, None, true)?;
            if self.peek_byte() != Some(b'}') {
                return Err(self.err(format!("unclosed '{{' for plural branch '{selector}'")));
            }
            self.pos += 1; // consume '}'
            if options.insert(selector.clone(), branch).is_some() {
                return Err(
                    self.err_at(sel_start, format!("duplicate plural selector '{selector}'"))
                );
            }
        }

        if options.is_empty() {
            return Err(self.err(format!(
                "expected at least one {} option",
                if is_ordinal {
                    "selectordinal"
                } else {
                    "plural"
                }
            )));
        }
        if !options.contains_key("other") {
            return Err(self.err(format!(
                "ICU {} missing required 'other' branch",
                if is_ordinal {
                    "selectordinal"
                } else {
                    "plural"
                }
            )));
        }
        Ok((offset, options))
    }

    fn parse_signed_int(&mut self) -> Result<i64> {
        let start = self.pos;
        if self.peek_byte() == Some(b'-') {
            self.pos += 1;
        }
        let digit_start = self.pos;
        while self.peek_byte().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == digit_start {
            return Err(self.err_at(start, "expected integer value"));
        }
        self.src[start..self.pos]
            .parse::<i64>()
            .map_err(|_| self.err_at(start, "integer overflow in ICU message"))
    }

    fn parse_identifier(&mut self) -> Result<String> {
        let start = self.pos;
        while let Some(ch) = self.peek_char() {
            if is_pattern_whitespace(ch) || is_pattern_syntax(ch) {
                break;
            }
            self.pos += ch.len_utf8();
        }
        Ok(self.src[start..self.pos].to_string())
    }
}

fn push_literal(nodes: &mut Vec<IcuNode>, text: String) {
    if text.is_empty() {
        return;
    }
    if let Some(IcuNode::Literal { value }) = nodes.last_mut() {
        value.push_str(&text);
    } else {
        nodes.push(IcuNode::Literal { value: text });
    }
}

fn push_or_merge_node(nodes: &mut Vec<IcuNode>, node: IcuNode) {
    match node {
        IcuNode::Literal { value } => push_literal(nodes, value),
        other => nodes.push(other),
    }
}

#[inline]
fn is_apostrophe_escape_target(b: u8, in_plural: bool) -> bool {
    matches!(b, b'{' | b'}' | b'<') || (in_plural && b == b'#')
}

/// Tag name chars matching FormatJS / HTML custom element name rules.
#[inline]
fn is_tag_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(ch, '-' | '.' | '_' | '\u{00B7}')
        || matches!(
            ch as u32,
            0x00C0..=0x00D6
                | 0x00D8..=0x00F6
                | 0x00F8..=0x037D
                | 0x037F..=0x1FFF
                | 0x200C..=0x200D
                | 0x203F..=0x2040
                | 0x2070..=0x218F
                | 0x2C00..=0x2FEF
                | 0x3001..=0xD7FF
                | 0xF900..=0xFDCF
                | 0xFDF0..=0xFFFD
                | 0x10000..=0xEFFFF
        )
}

/// Unicode `Pattern_White_Space` property.
#[inline]
fn is_pattern_whitespace(ch: char) -> bool {
    matches!(
        ch,
        '\u{0009}'
            ..='\u{000D}'
                | '\u{0020}'
                | '\u{0085}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{2028}'
                | '\u{2029}'
    )
}

/// Unicode `Pattern_Syntax` property (ASCII + BMP ranges).
#[inline]
fn is_pattern_syntax(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0021..=0x002F
            | 0x003A..=0x0040
            | 0x005B..=0x005E
            | 0x0060
            | 0x007B..=0x007E
            | 0x00A1..=0x00A7
            | 0x00A9
            | 0x00AB..=0x00AC
            | 0x00AE
            | 0x00B0..=0x00B1
            | 0x00B6
            | 0x00BB
            | 0x00BF
            | 0x00D7
            | 0x00F7
            | 0x2010..=0x2027
            | 0x2030..=0x203E
            | 0x2041..=0x2053
            | 0x2055..=0x205E
            | 0x2190..=0x245F
            | 0x2500..=0x2775
            | 0x2794..=0x2BFF
            | 0x2E00..=0x2E7F
            | 0x3001..=0x3003
            | 0x3008..=0x3020
            | 0x3030
            | 0xFD3E..=0xFD3F
            | 0xFE45..=0xFE46
    )
}
