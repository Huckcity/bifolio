//! Full spec-compliant Mozilla Fluent 1.0 (`.ftl`) recursive-descent parser.
//!
//! Matches `@fluent/syntax` / Fluent 1.0 EBNF:
//! - Entries: `Message`, `Term`, `Comment`, `GroupComment`, `ResourceComment`, `Junk` recovery
//! - Patterns with multiline continuation, blank-line preservation, and common-indent stripping
//! - Expressions: String literals (with `\"`, `\\`, `\uXXXX`, `\UXXXXXX` validation), Number literals,
//!   Variable references, Message/Term references with attribute accessors, uppercase Function calls
//!   with positional & unique literal-valued named arguments, nested Placeables, and Select expressions
//!   with strict selector validation and single-default `*` variant enforcement.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Summary of a Fluent message matching `docs/CLI_CONTRACT.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlMessageSummary {
    pub id: String,
    pub has_value: bool,
    pub attributes: Vec<String>,
    pub variables: Vec<String>,
}

/// Summary of a Fluent term (`-term-id`) matching `docs/CLI_CONTRACT.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlTermSummary {
    pub id: String,
    pub attributes: Vec<String>,
}

/// Diagnostic produced while parsing a Fluent `.ftl` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlDiagnostic {
    pub message: String,
    pub offset: usize,
}

/// Structured Fluent parse report matching `docs/CLI_CONTRACT.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlParseSummary {
    pub ok: bool,
    pub messages: Vec<FtlMessageSummary>,
    pub terms: Vec<FtlTermSummary>,
    pub diagnostics: Vec<FtlDiagnostic>,
}

/// Parsed Fluent 1.0 Resource AST.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlResource {
    pub body: Vec<FtlEntry>,
    pub diagnostics: Vec<FtlDiagnostic>,
}

/// Top-level entry in a Fluent resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FtlEntry {
    Message(FtlMessage),
    Term(FtlTerm),
    Comment { level: u8, content: String },
    Junk { content: String, offset: usize },
}

/// Fluent Message entry (`id = value .attr = ...`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlMessage {
    pub id: String,
    pub value: Option<FtlPattern>,
    pub attributes: Vec<FtlAttribute>,
}

/// Fluent Term entry (`-id = value .attr = ...`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlTerm {
    pub id: String,
    pub value: FtlPattern,
    pub attributes: Vec<FtlAttribute>,
}

/// Message or Term attribute (`.name = value`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlAttribute {
    pub id: String,
    pub value: FtlPattern,
}

/// Fluent Pattern composed of text and placeable elements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlPattern {
    pub elements: Vec<FtlPatternElement>,
}

/// Element inside a Fluent pattern.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FtlPatternElement {
    Text(String),
    Placeable(FtlExpression),
}

/// Fluent expression inside `{ ... }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FtlExpression {
    Inline(FtlInlineExpression),
    Select {
        selector: FtlInlineExpression,
        variants: Vec<FtlVariant>,
    },
}

/// Inline Fluent expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FtlInlineExpression {
    StringLiteral(String),
    NumberLiteral(String),
    VariableReference(String),
    MessageReference {
        id: String,
        attribute: Option<String>,
    },
    TermReference {
        id: String,
        attribute: Option<String>,
        arguments: Option<FtlCallArguments>,
    },
    FunctionReference {
        id: String,
        arguments: FtlCallArguments,
    },
    Placeable(Box<FtlExpression>),
}

/// Select expression variant (`*[key] pattern`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlVariant {
    pub key: FtlVariantKey,
    pub value: FtlPattern,
    pub default: bool,
}

/// Variant key (identifier or number literal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FtlVariantKey {
    Identifier(String),
    NumberLiteral(String),
}

/// Call arguments for FunctionReference or TermReference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlCallArguments {
    pub positional: Vec<FtlInlineExpression>,
    pub named: Vec<FtlNamedArgument>,
}

/// Named argument (`name: literal`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlNamedArgument {
    pub name: String,
    pub value: FtlInlineExpression,
}

/// Parse a Fluent `.ftl` source string into a full `FtlResource` AST.
pub fn parse_ftl(source: &str) -> FtlResource {
    let mut parser = FtlParser::new(source);
    parser.parse_resource()
}

/// Parse a Fluent `.ftl` source string into the CLI summary format (`FtlParseSummary`).
pub fn parse_ftl_summary(source: &str) -> FtlParseSummary {
    let resource = parse_ftl(source);
    let mut messages = Vec::new();
    let mut terms = Vec::new();
    let mut has_junk = false;

    for entry in &resource.body {
        match entry {
            FtlEntry::Message(m) => {
                let mut vars = BTreeSet::new();
                if let Some(ref pat) = m.value {
                    collect_pattern_vars(pat, &mut vars);
                }
                for attr in &m.attributes {
                    collect_pattern_vars(&attr.value, &mut vars);
                }
                let mut attrs: Vec<String> = m.attributes.iter().map(|a| a.id.clone()).collect();
                attrs.sort();
                messages.push(FtlMessageSummary {
                    id: m.id.clone(),
                    has_value: m.value.is_some(),
                    attributes: attrs,
                    variables: vars.into_iter().collect(),
                });
            }
            FtlEntry::Term(t) => {
                let mut attrs: Vec<String> = t.attributes.iter().map(|a| a.id.clone()).collect();
                attrs.sort();
                terms.push(FtlTermSummary {
                    id: format!("-{}", t.id),
                    attributes: attrs,
                });
            }
            FtlEntry::Junk { .. } => {
                has_junk = true;
            }
            FtlEntry::Comment { .. } => {}
        }
    }

    FtlParseSummary {
        ok: !has_junk && resource.diagnostics.is_empty(),
        messages,
        terms,
        diagnostics: resource.diagnostics,
    }
}

fn collect_pattern_vars(pattern: &FtlPattern, out: &mut BTreeSet<String>) {
    for el in &pattern.elements {
        if let FtlPatternElement::Placeable(expr) = el {
            collect_expr_vars(expr, out);
        }
    }
}

fn collect_expr_vars(expr: &FtlExpression, out: &mut BTreeSet<String>) {
    match expr {
        FtlExpression::Inline(inl) => collect_inline_vars(inl, out),
        FtlExpression::Select { selector, variants } => {
            collect_inline_vars(selector, out);
            for v in variants {
                collect_pattern_vars(&v.value, out);
            }
        }
    }
}

fn collect_inline_vars(inl: &FtlInlineExpression, out: &mut BTreeSet<String>) {
    match inl {
        FtlInlineExpression::VariableReference(name) => {
            out.insert(name.clone());
        }
        FtlInlineExpression::FunctionReference { arguments, .. } => {
            for arg in &arguments.positional {
                collect_inline_vars(arg, out);
            }
            for named in &arguments.named {
                collect_inline_vars(&named.value, out);
            }
        }
        FtlInlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => {
            for arg in &arguments.positional {
                collect_inline_vars(arg, out);
            }
            for named in &arguments.named {
                collect_inline_vars(&named.value, out);
            }
        }
        FtlInlineExpression::Placeable(inner) => collect_expr_vars(inner, out),
        _ => {}
    }
}

#[derive(Debug)]
struct ParseErr {
    code: &'static str,
    message: String,
    offset: usize,
}

impl ParseErr {
    fn new(code: &'static str, message: impl Into<String>, offset: usize) -> Self {
        Self {
            code,
            message: message.into(),
            offset,
        }
    }
}

type PResult<T> = std::result::Result<T, ParseErr>;

enum RawPatItem {
    Text(String),
    Placeable(FtlExpression),
    Indent { blank_lines: String, spaces: usize },
}

const MAX_NESTING_DEPTH: usize = 64;

struct FtlParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> FtlParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn enter_nested<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        if self.depth >= MAX_NESTING_DEPTH {
            return Err(ParseErr::new(
                "E0030",
                "maximum nesting depth exceeded",
                self.pos,
            ));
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
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    #[inline]
    fn peek_at(&self, off: usize) -> Option<u8> {
        self.bytes.get(self.pos + off).copied()
    }

    /// True if at `\n`, `\r\n`, or EOF.
    #[inline]
    fn is_eol(&self) -> bool {
        match self.peek() {
            None | Some(b'\n') => true,
            Some(b'\r') => self.peek_at(1) == Some(b'\n'),
            _ => false,
        }
    }

    /// Consume `\n` or `\r\n`, returning true if consumed.
    #[inline]
    fn skip_eol(&mut self) -> bool {
        match self.peek() {
            Some(b'\n') => {
                self.pos += 1;
                true
            }
            Some(b'\r') if self.peek_at(1) == Some(b'\n') => {
                self.pos += 2;
                true
            }
            _ => false,
        }
    }

    /// Fluent `blank_inline ::= "\u0020"+` (ASCII space ONLY, never `\t`).
    fn skip_blank_inline(&mut self) -> usize {
        let start = self.pos;
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
        self.pos - start
    }

    /// Fluent `blank_block ::= (blank_inline? line_end)+`.
    /// Returns string of `\n` for each blank line consumed.
    fn skip_blank_block(&mut self) -> String {
        let mut newlines = String::new();
        loop {
            let saved = self.pos;
            self.skip_blank_inline();
            if self.skip_eol() {
                newlines.push('\n');
            } else {
                self.pos = saved;
                break;
            }
        }
        newlines
    }

    /// Fluent `blank ::= (blank_inline | line_end)+`.
    fn skip_blank(&mut self) {
        loop {
            if self.peek() == Some(b' ') {
                self.pos += 1;
            } else if !self.skip_eol() {
                break;
            }
        }
    }

    /// Consume a final whitespace-only line at EOF (Fluent `line_end` includes EOF).
    fn skip_trailing_spaces_at_eof(&mut self) {
        let saved = self.pos;
        self.skip_blank_inline();
        if !self.is_eof() {
            self.pos = saved;
        }
    }

    fn parse_resource(&mut self) -> FtlResource {
        let mut body = Vec::new();
        let mut diagnostics = Vec::new();

        self.skip_blank_block();
        self.skip_trailing_spaces_at_eof();

        while !self.is_eof() {
            let entry_start = self.pos;
            match self.parse_entry() {
                Ok(entry) => {
                    body.push(entry);
                }
                Err(err) => {
                    diagnostics.push(FtlDiagnostic {
                        message: format!("{}: {}", err.code, err.message),
                        offset: err.offset,
                    });
                    self.skip_to_next_entry_start(entry_start);
                    let slice = &self.src[entry_start..self.pos];
                    // Strip trailing blank lines from junk (matching @fluent/syntax)
                    let trimmed_end = trim_trailing_blank_lines(slice);
                    let junk_text = slice[..trimmed_end].to_string();
                    self.pos = entry_start + trimmed_end;
                    body.push(FtlEntry::Junk {
                        content: junk_text,
                        offset: entry_start,
                    });
                }
            }
            self.skip_blank_block();
            self.skip_trailing_spaces_at_eof();
        }

        FtlResource { body, diagnostics }
    }

    fn parse_entry(&mut self) -> PResult<FtlEntry> {
        let start = self.pos;
        match self.peek() {
            Some(b'#') => {
                let comment = self.parse_comment()?;
                // Check if single `#` comment is immediately followed (no blank line) by Message or Term.
                if let FtlEntry::Comment { level: 1, .. } = comment
                    && matches!(self.peek(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'-'))
                {
                    let next_start = self.pos;
                    match self.parse_message_or_term() {
                        Ok(entry) => return Ok(entry),
                        Err(e) => {
                            // Rewind to next_start? No, let error propagate from message/term?
                            // In @fluent/syntax, if a comment precedes a malformed entry, the comment
                            // stays valid as a standalone Comment and the malformed entry becomes Junk!
                            self.pos = next_start;
                            let _ = e;
                            return Ok(comment);
                        }
                    }
                }
                Ok(comment)
            }
            Some(b'-') => self.parse_term(),
            Some(b'a'..=b'z' | b'A'..=b'Z') => self.parse_message(),
            _ => Err(ParseErr::new("E0002", "expected an entry start", start)),
        }
    }

    fn parse_message_or_term(&mut self) -> PResult<FtlEntry> {
        match self.peek() {
            Some(b'-') => self.parse_term(),
            Some(b'a'..=b'z' | b'A'..=b'Z') => self.parse_message(),
            _ => Err(ParseErr::new("E0002", "expected message or term", self.pos)),
        }
    }

    fn parse_comment(&mut self) -> PResult<FtlEntry> {
        let mut level = 0u8;
        let mut content = String::new();

        loop {
            let line_start = self.pos;
            let mut hashes = 0u8;
            while self.peek() == Some(b'#') && hashes < 4 {
                self.pos += 1;
                hashes += 1;
            }
            if hashes == 0 || hashes > 3 {
                if level == 0 {
                    return Err(ParseErr::new("E0003", "invalid comment start", line_start));
                }
                self.pos = line_start;
                break;
            }
            if level != 0 && hashes != level {
                self.pos = line_start;
                break;
            }
            // Must be followed by space or line end / EOF
            if self.peek() == Some(b' ') {
                self.pos += 1;
            } else if !self.is_eol() {
                if level == 0 {
                    return Err(ParseErr::new(
                        "E0003",
                        "expected space or newline after '#'",
                        self.pos,
                    ));
                }
                self.pos = line_start;
                break;
            }

            if level == 0 {
                level = hashes;
            } else {
                content.push('\n');
            }

            let text_start = self.pos;
            while !self.is_eol() {
                self.pos += 1;
            }
            content.push_str(&self.src[text_start..self.pos]);
            if !self.skip_eol() {
                break;
            }
            if self.peek() != Some(b'#') {
                break;
            }
        }

        Ok(FtlEntry::Comment { level, content })
    }

    fn parse_message(&mut self) -> PResult<FtlEntry> {
        let id = self.parse_identifier()?;
        self.skip_blank_inline();
        if self.peek() != Some(b'=') {
            return Err(ParseErr::new("E0003", "expected '='", self.pos));
        }
        self.pos += 1;

        let value = self.parse_pattern()?;
        let attributes = self.parse_attributes()?;

        if value.is_none() && attributes.is_empty() {
            return Err(ParseErr::new(
                "E0005",
                format!("expected message '{id}' to have a value or attributes"),
                self.pos,
            ));
        }

        Ok(FtlEntry::Message(FtlMessage {
            id,
            value,
            attributes,
        }))
    }

    fn parse_term(&mut self) -> PResult<FtlEntry> {
        if self.peek() != Some(b'-') {
            return Err(ParseErr::new("E0003", "expected '-'", self.pos));
        }
        self.pos += 1;
        let id = self.parse_identifier()?;
        self.skip_blank_inline();
        if self.peek() != Some(b'=') {
            return Err(ParseErr::new("E0003", "expected '='", self.pos));
        }
        self.pos += 1;

        let value = self.parse_pattern()?.ok_or_else(|| {
            ParseErr::new(
                "E0006",
                format!("expected term '-{id}' to have a value"),
                self.pos,
            )
        })?;
        let attributes = self.parse_attributes()?;

        Ok(FtlEntry::Term(FtlTerm {
            id,
            value,
            attributes,
        }))
    }

    fn parse_attributes(&mut self) -> PResult<Vec<FtlAttribute>> {
        let mut attrs = Vec::new();
        loop {
            let saved = self.pos;
            let blanks = self.skip_blank_block();
            if blanks.is_empty() {
                self.pos = saved;
                break;
            }
            self.skip_blank_inline();
            if self.peek() != Some(b'.') {
                self.pos = saved;
                break;
            }
            self.pos += 1; // consume '.'
            let id = self.parse_identifier()?;
            self.skip_blank_inline();
            if self.peek() != Some(b'=') {
                return Err(ParseErr::new(
                    "E0003",
                    "expected '=' in attribute",
                    self.pos,
                ));
            }
            self.pos += 1;
            let value = self.parse_pattern()?.ok_or_else(|| {
                ParseErr::new(
                    "E0012",
                    format!("expected value for attribute '.{id}'"),
                    self.pos,
                )
            })?;
            attrs.push(FtlAttribute { id, value });
        }
        Ok(attrs)
    }

    fn parse_pattern(&mut self) -> PResult<Option<FtlPattern>> {
        let mut items: Vec<RawPatItem> = Vec::new();
        let mut common_indent: Option<usize> = None;

        // Always skip optional `blank_inline` after `=` or `[key]` (never part of pattern text).
        self.skip_blank_inline();

        loop {
            if self.is_eol() {
                let before_blank = self.pos;
                let blank_lines = self.skip_blank_block();
                if blank_lines.is_empty() {
                    break;
                }
                let spaces = self.skip_blank_inline();
                let is_indented_cont = spaces > 0
                    && !self.is_eol()
                    && !matches!(self.peek(), Some(b'.' | b'*' | b'[' | b'}'));
                let is_unindented_placeable = spaces == 0 && self.peek() == Some(b'{');
                if !is_indented_cont && !is_unindented_placeable {
                    self.pos = before_blank;
                    break;
                }
                if is_indented_cont {
                    common_indent = Some(match common_indent {
                        Some(prev) => prev.min(spaces),
                        None => spaces,
                    });
                }
                items.push(RawPatItem::Indent {
                    blank_lines,
                    spaces,
                });
                continue;
            }

            match self.peek() {
                Some(b'{') => {
                    let expr = self.parse_placeable()?;
                    items.push(RawPatItem::Placeable(expr));
                }
                Some(b'}') => {
                    return Err(ParseErr::new(
                        "E0027",
                        "unbalanced closing brace '}' in pattern",
                        self.pos,
                    ));
                }
                Some(_) => {
                    let text = self.parse_text_slice();
                    items.push(RawPatItem::Text(text));
                }
                None => break,
            }
        }

        if items.is_empty() {
            return Ok(None);
        }

        // Dedent continuation lines & assemble final PatternElement list.
        let min_indent = common_indent.unwrap_or(0);
        let mut elements: Vec<FtlPatternElement> = Vec::new();
        let mut is_first = true;
        for item in items {
            match item {
                RawPatItem::Indent {
                    blank_lines,
                    spaces,
                } => {
                    let extra = spaces.saturating_sub(min_indent);
                    let mut s = String::new();
                    if !is_first {
                        s.push_str(&blank_lines);
                    }
                    for _ in 0..extra {
                        s.push(' ');
                    }
                    if !s.is_empty() {
                        push_ftl_text(&mut elements, s);
                    }
                }
                RawPatItem::Text(t) => {
                    push_ftl_text(&mut elements, t);
                }
                RawPatItem::Placeable(expr) => {
                    elements.push(FtlPatternElement::Placeable(expr));
                }
            }
            is_first = false;
        }

        // Trim trailing inline spaces on the very last text element if any?
        // In Fluent, trailing spaces at the end of a pattern are trimmed only on blank lines
        // (already not included). Single-line trailing spaces in Fluent are preserved in TextElement.
        Ok(Some(FtlPattern { elements }))
    }

    fn parse_text_slice(&mut self) -> String {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if matches!(b, b'{' | b'}' | b'\n') {
                break;
            }
            if b == b'\r' && self.peek_at(1) == Some(b'\n') {
                break;
            }
            self.pos += 1;
        }
        self.src[start..self.pos].to_string()
    }

    fn parse_placeable(&mut self) -> PResult<FtlExpression> {
        self.enter_nested(|p| {
            if p.peek() != Some(b'{') {
                return Err(ParseErr::new("E0003", "expected '{'", p.pos));
            }
            p.pos += 1;
            p.skip_blank();
            let expr = p.parse_expression()?;
            p.skip_blank();
            if p.peek() != Some(b'}') {
                return Err(ParseErr::new("E0003", "expected '}'", p.pos));
            }
            p.pos += 1;
            Ok(expr)
        })
    }

    fn parse_expression(&mut self) -> PResult<FtlExpression> {
        let expr_start = self.pos;
        let selector = self.parse_inline_expression()?;
        self.skip_blank();

        if self.peek() == Some(b'-') && self.peek_at(1) == Some(b'>') {
            // Select expression! Validate selector per Fluent 1.0 spec.
            match &selector {
                FtlInlineExpression::MessageReference {
                    attribute: None, ..
                } => {
                    return Err(ParseErr::new(
                        "E0016",
                        "message references cannot be used as selectors",
                        expr_start,
                    ));
                }
                FtlInlineExpression::MessageReference {
                    attribute: Some(_), ..
                } => {
                    return Err(ParseErr::new(
                        "E0018",
                        "attributes of messages cannot be used as selectors",
                        expr_start,
                    ));
                }
                FtlInlineExpression::TermReference {
                    attribute: None, ..
                } => {
                    return Err(ParseErr::new(
                        "E0017",
                        "terms cannot be used as selectors",
                        expr_start,
                    ));
                }
                FtlInlineExpression::Placeable(_) => {
                    return Err(ParseErr::new(
                        "E0029",
                        "expected simple expression as selector",
                        expr_start,
                    ));
                }
                FtlInlineExpression::StringLiteral(_)
                | FtlInlineExpression::NumberLiteral(_)
                | FtlInlineExpression::VariableReference(_)
                | FtlInlineExpression::FunctionReference { .. }
                | FtlInlineExpression::TermReference {
                    attribute: Some(_), ..
                } => {}
            }

            self.pos += 2; // consume "->"
            self.skip_blank_inline();
            if !self.skip_eol() {
                return Err(ParseErr::new(
                    "E0003",
                    "expected newline after '->'",
                    self.pos,
                ));
            }
            let variants = self.parse_variant_list()?;
            return Ok(FtlExpression::Select { selector, variants });
        }

        // Not a select expression: TermReference WITH attribute cannot be used as a placeable!
        if let FtlInlineExpression::TermReference {
            attribute: Some(_), ..
        } = &selector
        {
            return Err(ParseErr::new(
                "E0019",
                "attributes of terms cannot be used as placeables",
                expr_start,
            ));
        }

        Ok(FtlExpression::Inline(selector))
    }

    fn parse_inline_expression(&mut self) -> PResult<FtlInlineExpression> {
        let start = self.pos;
        match self.peek() {
            Some(b'"') => Ok(FtlInlineExpression::StringLiteral(
                self.parse_string_literal()?,
            )),
            Some(b'0'..=b'9') => Ok(FtlInlineExpression::NumberLiteral(
                self.parse_number_literal()?,
            )),
            Some(b'-') => {
                // Could be a negative NumberLiteral OR a TermReference (`-id`).
                if self.peek_at(1).is_some_and(|b| b.is_ascii_alphabetic()) {
                    self.pos += 1; // consume '-'
                    let id = self.parse_identifier()?;
                    let attribute = self.parse_attribute_accessor()?;
                    let saved_before_args = self.pos;
                    self.skip_blank();
                    let arguments = if self.peek() == Some(b'(') {
                        Some(self.parse_call_arguments()?)
                    } else {
                        self.pos = saved_before_args;
                        None
                    };
                    Ok(FtlInlineExpression::TermReference {
                        id,
                        attribute,
                        arguments,
                    })
                } else {
                    Ok(FtlInlineExpression::NumberLiteral(
                        self.parse_number_literal()?,
                    ))
                }
            }
            Some(b'$') => {
                self.pos += 1;
                let id = self.parse_identifier()?;
                Ok(FtlInlineExpression::VariableReference(id))
            }
            Some(b'a'..=b'z' | b'A'..=b'Z') => {
                let id = self.parse_identifier()?;
                // Note: check for call arguments first (FunctionReference vs invalid callee).
                let saved_after_id = self.pos;
                self.skip_blank();
                if self.peek() == Some(b'(') {
                    if !is_function_identifier(&id) {
                        return Err(ParseErr::new(
                            "E0008",
                            format!("function name '{id}' must be uppercase"),
                            start,
                        ));
                    }
                    let arguments = self.parse_call_arguments()?;
                    return Ok(FtlInlineExpression::FunctionReference { id, arguments });
                }
                self.pos = saved_after_id;

                let attribute = self.parse_attribute_accessor()?;
                // Calling `msg.attr(...)` is invalid (`E0008`)!
                let saved_after_attr = self.pos;
                self.skip_blank();
                if self.peek() == Some(b'(') {
                    return Err(ParseErr::new(
                        "E0008",
                        "message attribute cannot be called as a function",
                        start,
                    ));
                }
                self.pos = saved_after_attr;

                Ok(FtlInlineExpression::MessageReference { id, attribute })
            }
            Some(b'{') => {
                let inner = self.parse_placeable()?;
                Ok(FtlInlineExpression::Placeable(Box::new(inner)))
            }
            _ => Err(ParseErr::new(
                "E0028",
                "expected an inline expression",
                start,
            )),
        }
    }

    fn parse_attribute_accessor(&mut self) -> PResult<Option<String>> {
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let attr = self.parse_identifier()?;
            Ok(Some(attr))
        } else {
            Ok(None)
        }
    }

    fn parse_call_arguments(&mut self) -> PResult<FtlCallArguments> {
        self.enter_nested(Self::parse_call_arguments_inner)
    }

    fn parse_call_arguments_inner(&mut self) -> PResult<FtlCallArguments> {
        if self.peek() != Some(b'(') {
            return Err(ParseErr::new("E0003", "expected '('", self.pos));
        }
        self.pos += 1;

        let mut positional = Vec::new();
        let mut named = Vec::new();
        let mut named_names = BTreeSet::new();

        loop {
            self.skip_blank();
            if self.peek() == Some(b')') {
                self.pos += 1;
                break;
            }

            let arg_start = self.pos;
            let expr = self.parse_inline_expression()?;
            self.skip_blank();

            if self.peek() == Some(b':') {
                // Named argument! Key must be a plain MessageReference without attribute (simple identifier).
                let name = match expr {
                    FtlInlineExpression::MessageReference {
                        id,
                        attribute: None,
                    } => id,
                    _ => {
                        return Err(ParseErr::new(
                            "E0009",
                            "named argument name must be a simple identifier",
                            arg_start,
                        ));
                    }
                };
                if !named_names.insert(name.clone()) {
                    return Err(ParseErr::new(
                        "E0022",
                        format!("duplicate named argument '{name}'"),
                        arg_start,
                    ));
                }
                self.pos += 1; // consume ':'
                self.skip_blank();
                let val_start = self.pos;
                let value = self.parse_inline_expression()?;
                match value {
                    FtlInlineExpression::StringLiteral(_)
                    | FtlInlineExpression::NumberLiteral(_) => {}
                    _ => {
                        return Err(ParseErr::new(
                            "E0014",
                            "named argument value must be a string or number literal",
                            val_start,
                        ));
                    }
                }
                named.push(FtlNamedArgument { name, value });
            } else {
                // Positional argument: cannot follow named arguments, and cannot be term attribute!
                if !named.is_empty() {
                    return Err(ParseErr::new(
                        "E0021",
                        "positional arguments must not follow named arguments",
                        arg_start,
                    ));
                }
                if let FtlInlineExpression::TermReference {
                    attribute: Some(_), ..
                } = &expr
                {
                    return Err(ParseErr::new(
                        "E0019",
                        "attributes of terms cannot be used as placeables/arguments",
                        arg_start,
                    ));
                }
                positional.push(expr);
            }

            self.skip_blank();
            if self.peek() == Some(b',') {
                self.pos += 1;
                continue;
            }
            if self.peek() == Some(b')') {
                self.pos += 1;
                break;
            }
            return Err(ParseErr::new(
                "E0003",
                "expected ',' or ')' in call arguments",
                self.pos,
            ));
        }

        Ok(FtlCallArguments { positional, named })
    }

    fn parse_variant_list(&mut self) -> PResult<Vec<FtlVariant>> {
        self.enter_nested(Self::parse_variant_list_inner)
    }

    fn parse_variant_list_inner(&mut self) -> PResult<Vec<FtlVariant>> {
        let mut variants = Vec::new();
        let mut has_default = false;

        loop {
            self.skip_blank();
            let is_default = if self.peek() == Some(b'*') {
                if has_default {
                    return Err(ParseErr::new(
                        "E0015",
                        "only one variant can be marked as default",
                        self.pos,
                    ));
                }
                has_default = true;
                self.pos += 1;
                true
            } else {
                false
            };

            if self.peek() != Some(b'[') {
                if is_default {
                    return Err(ParseErr::new(
                        "E0003",
                        "expected '[' after '*' in default variant",
                        self.pos,
                    ));
                }
                break;
            }

            let variant = self.parse_variant(is_default)?;
            variants.push(variant);
        }

        if variants.is_empty() {
            return Err(ParseErr::new(
                "E0011",
                "expected at least one variant after '->'",
                self.pos,
            ));
        }
        if !has_default {
            return Err(ParseErr::new(
                "E0010",
                "expected one variant to be marked as default '*'",
                self.pos,
            ));
        }
        Ok(variants)
    }

    fn parse_variant(&mut self, default: bool) -> PResult<FtlVariant> {
        if self.peek() != Some(b'[') {
            return Err(ParseErr::new("E0003", "expected '['", self.pos));
        }
        self.pos += 1;
        self.skip_blank();

        let key = match self.peek() {
            Some(b'-' | b'0'..=b'9') => FtlVariantKey::NumberLiteral(self.parse_number_literal()?),
            _ => FtlVariantKey::Identifier(self.parse_identifier()?),
        };

        self.skip_blank();
        if self.peek() != Some(b']') {
            return Err(ParseErr::new("E0003", "expected ']'", self.pos));
        }
        self.pos += 1;

        let value = self.parse_pattern()?.ok_or_else(|| {
            ParseErr::new("E0012", "expected pattern value for variant", self.pos)
        })?;

        Ok(FtlVariant {
            key,
            value,
            default,
        })
    }

    fn parse_identifier(&mut self) -> PResult<String> {
        let start = self.pos;
        match self.peek() {
            Some(b'a'..=b'z' | b'A'..=b'Z') => {
                self.pos += 1;
            }
            _ => {
                return Err(ParseErr::new(
                    "E0004",
                    "expected ASCII letter starting identifier",
                    start,
                ));
            }
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                self.pos += 1;
            } else {
                break;
            }
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn parse_number_literal(&mut self) -> PResult<String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        self.consume_digits()?;
        if self.peek() == Some(b'.') {
            self.pos += 1;
            self.consume_digits()?;
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn consume_digits(&mut self) -> PResult<()> {
        let start = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(ParseErr::new("E0004", "expected digit '0'..'9'", start));
        }
        Ok(())
    }

    fn parse_string_literal(&mut self) -> PResult<String> {
        if self.peek() != Some(b'"') {
            return Err(ParseErr::new("E0003", "expected '\"'", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();

        while !self.is_eof() {
            match self.bytes[self.pos] {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\n' => {
                    return Err(ParseErr::new(
                        "E0020",
                        "unterminated string literal",
                        self.pos,
                    ));
                }
                b'\r' if self.peek_at(1) == Some(b'\n') => {
                    return Err(ParseErr::new(
                        "E0020",
                        "unterminated string literal",
                        self.pos,
                    ));
                }
                b'\\' => {
                    let esc_pos = self.pos;
                    self.pos += 1;
                    match self.peek() {
                        Some(b'\\') => {
                            self.pos += 1;
                            out.push('\\');
                        }
                        Some(b'"') => {
                            self.pos += 1;
                            out.push('"');
                        }
                        Some(b'u') => {
                            self.pos += 1;
                            let ch = self.parse_unicode_escape(4, esc_pos)?;
                            out.push(ch);
                        }
                        Some(b'U') => {
                            self.pos += 1;
                            let ch = self.parse_unicode_escape(6, esc_pos)?;
                            out.push(ch);
                        }
                        _ => {
                            return Err(ParseErr::new(
                                "E0025",
                                "unknown escape sequence in string literal",
                                esc_pos,
                            ));
                        }
                    }
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    self.pos += ch.len_utf8();
                    out.push(ch);
                }
            }
        }

        Err(ParseErr::new(
            "E0020",
            "unterminated string literal at EOF",
            self.pos,
        ))
    }

    fn parse_unicode_escape(&mut self, len: usize, esc_pos: usize) -> PResult<char> {
        let Some(hex_bytes) = self.bytes.get(self.pos..self.pos + len) else {
            return Err(ParseErr::new(
                "E0026",
                "incomplete unicode escape sequence",
                esc_pos,
            ));
        };
        if !hex_bytes.iter().all(u8::is_ascii_hexdigit) {
            return Err(ParseErr::new(
                "E0026",
                "invalid unicode escape sequence",
                esc_pos,
            ));
        }
        let hex = std::str::from_utf8(hex_bytes)
            .map_err(|_| ParseErr::new("E0026", "invalid unicode escape sequence", esc_pos))?;
        self.pos += len;
        let code = u32::from_str_radix(hex, 16)
            .map_err(|_| ParseErr::new("E0026", "invalid hex value", esc_pos))?;
        // Per Fluent spec, surrogate or out-of-range codepoints map to U+FFFD (replacement char)
        // rather than failing parse (or wait: check if > 0x10FFFF is valid hex -> U+FFFD).
        Ok(char::from_u32(code).unwrap_or('\u{FFFD}'))
    }

    /// Recover from a syntax error by advancing to the start of the next entry (matching `@fluent/syntax`).
    fn skip_to_next_entry_start(&mut self, junk_start: usize) {
        let mut idx = junk_start;
        while idx < self.bytes.len() {
            if idx > junk_start && self.bytes[idx - 1] == b'\n' {
                let b = self.bytes[idx];
                if b.is_ascii_alphabetic() || b == b'-' || b == b'#' {
                    self.pos = idx;
                    return;
                }
            }
            idx += 1;
        }
        self.pos = self.bytes.len();
    }
}

fn push_ftl_text(elements: &mut Vec<FtlPatternElement>, text: String) {
    if text.is_empty() {
        return;
    }
    if let Some(FtlPatternElement::Text(existing)) = elements.last_mut() {
        existing.push_str(&text);
    } else {
        elements.push(FtlPatternElement::Text(text));
    }
}

fn is_function_identifier(id: &str) -> bool {
    let mut chars = id.bytes();
    matches!(chars.next(), Some(b'A'..=b'Z'))
        && chars.all(|b| matches!(b, b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-'))
}

fn trim_trailing_blank_lines(s: &str) -> usize {
    let bytes = s.as_bytes();
    let mut end = bytes.len();
    loop {
        let mut cursor = end;
        // Look backwards for `\n` (or `\r\n`) preceded only by spaces back to previous `\n`
        if cursor > 0 && bytes[cursor - 1] == b'\n' {
            cursor -= 1;
            if cursor > 0 && bytes[cursor - 1] == b'\r' {
                cursor -= 1;
            }
        } else {
            break;
        }
        while cursor > 0 && bytes[cursor - 1] == b' ' {
            cursor -= 1;
        }
        if cursor == 0 || bytes[cursor - 1] == b'\n' {
            end = cursor;
        } else {
            break;
        }
    }
    end
}
