//! Unicode LDML ICU MessageFormat 2.0 (MF2) parser and AST.
//!
//! Supports:
//! - Simple MF2 messages with `{$var}`, `{|quoted|}`, `{42}`, `{:func opt=val}`, and markup `{#b}`/`{/b}`
//! - Complex MF2 messages with `.input` and `.local` declarations
//! - `.match $s1 $s2 ...` multi-selector pattern matching with `*` catch-all validation
//! - Quoted patterns `{{ ... }}` with `\\`, `\{`, `\}`, `\|` escape sequences
//! - Lowering to `bifolio_core::IcuNode::Mf2Message`

use std::collections::BTreeMap;

use bifolio_core::{BifolioError, IcuNode, Mf2Declaration, Result};
use serde::{Deserialize, Serialize};

/// Full typed MessageFormat 2.0 message AST.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mf2Ast {
    /// `.input` and `.local` declarations in source order.
    pub declarations: Vec<Mf2Declaration>,
    /// Selector variables when the message uses `.match`.
    pub selectors: Vec<String>,
    /// Pattern body: either a single pattern or `.match` variants.
    pub body: Mf2Body,
}

/// Body of a MessageFormat 2.0 message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Mf2Body {
    /// Single quoted or simple pattern.
    Pattern(Vec<Mf2Part>),
    /// Multi-selector `.match` variants.
    Matcher(Vec<Mf2Variant>),
}

/// Single variant row inside a `.match` block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mf2Variant {
    /// Selector keys (each is a literal/keyword or `"*"` for catch-all).
    pub keys: Vec<String>,
    /// Quoted pattern body for this variant.
    pub pattern: Vec<Mf2Part>,
}

/// Element inside an MF2 pattern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Mf2Part {
    /// Unescaped literal text.
    Text(String),
    /// Expression placeholder `{operand :function opt=val}`.
    Expression(Mf2Expression),
    /// Inline markup open/close/standalone (`{#b}`, `{/b}`, `{#img /}`).
    Markup(Mf2Markup),
}

/// MF2 expression (`{$var :number style=percent}`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mf2Expression {
    /// Optional operand (`$var` or literal).
    pub operand: Option<Mf2Operand>,
    /// Optional function annotation (`:number`, `:datetime`, etc.).
    pub function: Option<String>,
    /// Named function options (`key=value`).
    pub options: BTreeMap<String, Mf2Operand>,
}

/// MF2 expression operand or option value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Mf2Operand {
    Variable(String),
    Literal(String),
}

/// MF2 inline markup (`{#tag}`, `{/tag}`, `{#tag /}`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mf2Markup {
    pub kind: Mf2MarkupKind,
    pub name: String,
    pub options: BTreeMap<String, Mf2Operand>,
}

/// Kind of MF2 markup tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mf2MarkupKind {
    Open,
    Close,
    Standalone,
}

/// Returns true if `input` unambiguously begins with an MF2 complex-message keyword
/// (`.input`, `.local`, or `.match`).
pub fn looks_like_mf2_complex(input: &str) -> bool {
    let t = input.trim_start();
    t.starts_with(".input ")
        || t.starts_with(".input\t")
        || t.starts_with(".input\n")
        || t.starts_with(".input{")
        || t.starts_with(".local ")
        || t.starts_with(".local\t")
        || t.starts_with(".local\n")
        || t.starts_with(".match ")
        || t.starts_with(".match\t")
        || t.starts_with(".match\n")
}

/// Parse an ICU MessageFormat 2.0 message into a rich `Mf2Ast`.
pub fn parse_mf2_ast(input: &str) -> Result<Mf2Ast> {
    let mut p = Mf2Parser::new(input);
    p.parse_message()
}

/// Parse an ICU MessageFormat 2.0 message and lower it into `Vec<IcuNode>` (`IcuNode::Mf2Message`).
pub fn parse_mf2(input: &str) -> Result<Vec<IcuNode>> {
    let ast = parse_mf2_ast(input)?;
    let body = lower_body(&ast);
    Ok(vec![IcuNode::Mf2Message {
        declarations: ast.declarations,
        body,
    }])
}

fn lower_body(ast: &Mf2Ast) -> Vec<IcuNode> {
    match &ast.body {
        Mf2Body::Pattern(parts) => lower_parts(parts),
        Mf2Body::Matcher(variants) => {
            let selector_name = ast.selectors.join(",");
            let mut options = BTreeMap::new();
            for v in variants {
                let key = if v.keys.iter().all(|k| k == "*") {
                    "other".to_string()
                } else {
                    v.keys.join(" ")
                };
                options.insert(key, lower_parts(&v.pattern));
            }
            vec![IcuNode::Select {
                name: selector_name,
                options,
            }]
        }
    }
}

fn lower_parts(parts: &[Mf2Part]) -> Vec<IcuNode> {
    let mut out = Vec::new();
    for part in parts {
        match part {
            Mf2Part::Text(s) => out.push(IcuNode::Literal { value: s.clone() }),
            Mf2Part::Expression(expr) => {
                let name = match &expr.operand {
                    Some(Mf2Operand::Variable(v)) => v.clone(),
                    Some(Mf2Operand::Literal(l)) => l.clone(),
                    None => expr.function.clone().unwrap_or_default(),
                };
                let style = if expr.options.is_empty() {
                    None
                } else {
                    Some(
                        expr.options
                            .iter()
                            .map(|(k, v)| match v {
                                Mf2Operand::Variable(vn) => format!("{k}=${vn}"),
                                Mf2Operand::Literal(lv) => format!("{k}={lv}"),
                            })
                            .collect::<Vec<_>>()
                            .join(" "),
                    )
                };
                match expr.function.as_deref() {
                    Some("number" | "integer") => out.push(IcuNode::Number { name, style }),
                    Some("date" | "datetime") => out.push(IcuNode::Date { name, style }),
                    Some("time") => out.push(IcuNode::Time { name, style }),
                    _ => out.push(IcuNode::Argument { name }),
                }
            }
            Mf2Part::Markup(m) => {
                let repr = match m.kind {
                    Mf2MarkupKind::Open => format!("{{#{}}}", m.name),
                    Mf2MarkupKind::Close => format!("{{/{}}}", m.name),
                    Mf2MarkupKind::Standalone => format!("{{#{} /}}", m.name),
                };
                out.push(IcuNode::Literal { value: repr });
            }
        }
    }
    out
}

struct Mf2Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Mf2Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn starts_with(&self, s: &str) -> bool {
        self.src[self.pos..].starts_with(s)
    }

    fn err(&self, msg: impl Into<String>) -> BifolioError {
        BifolioError::Icu {
            message: format!("MF2: {}", msg.into()),
            offset: Some(self.pos),
        }
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_message(&mut self) -> Result<Mf2Ast> {
        let saved = self.pos;
        self.skip_ws();

        let is_complex = self.starts_with(".input")
            || self.starts_with(".local")
            || self.starts_with(".match")
            || self.starts_with("{{");

        if !is_complex {
            self.pos = saved;
            let parts = self.parse_pattern(false)?;
            if !self.is_eof() {
                return Err(self.err("unexpected trailing content in simple message"));
            }
            return Ok(Mf2Ast {
                declarations: Vec::new(),
                selectors: Vec::new(),
                body: Mf2Body::Pattern(parts),
            });
        }

        let mut declarations = Vec::new();
        loop {
            self.skip_ws();
            if self.starts_with(".input") {
                self.pos += ".input".len();
                self.skip_ws();
                let expr_start = self.pos;
                let expr = self.parse_expression()?;
                let raw_expr = self.src[expr_start..self.pos].to_string();
                let name = match expr.operand {
                    Some(Mf2Operand::Variable(v)) => v,
                    _ => return Err(self.err(".input declaration must have a $variable operand")),
                };
                declarations.push(Mf2Declaration {
                    name,
                    expression: raw_expr,
                    is_input: true,
                });
            } else if self.starts_with(".local") {
                self.pos += ".local".len();
                self.skip_ws();
                let name = self.parse_variable()?;
                self.skip_ws();
                if self.peek() != Some(b'=') {
                    return Err(self.err("expected '=' after .local variable"));
                }
                self.pos += 1;
                self.skip_ws();
                let expr_start = self.pos;
                let _expr = self.parse_expression()?;
                let raw_expr = self.src[expr_start..self.pos].to_string();
                declarations.push(Mf2Declaration {
                    name,
                    expression: raw_expr,
                    is_input: false,
                });
            } else {
                break;
            }
        }

        self.skip_ws();
        if self.starts_with(".match") {
            self.pos += ".match".len();
            let mut selectors = Vec::new();
            loop {
                self.skip_ws();
                if self.peek() == Some(b'$') {
                    selectors.push(self.parse_variable()?);
                } else {
                    break;
                }
            }
            if selectors.is_empty() {
                return Err(self.err(".match requires at least one $selector"));
            }

            let mut variants = Vec::new();
            let mut has_catchall = false;
            loop {
                self.skip_ws();
                if self.is_eof() {
                    break;
                }
                let mut keys = Vec::with_capacity(selectors.len());
                for _ in 0..selectors.len() {
                    self.skip_ws();
                    if self.peek() == Some(b'*') {
                        self.pos += 1;
                        keys.push("*".to_string());
                    } else if self.peek() == Some(b'|') {
                        keys.push(self.parse_quoted_literal()?);
                    } else {
                        let k = self.parse_nmtoken()?;
                        if k.is_empty() {
                            return Err(self.err("expected variant key in .match"));
                        }
                        keys.push(k);
                    }
                }
                if keys.iter().all(|k| k == "*") {
                    has_catchall = true;
                }
                self.skip_ws();
                let pattern = self.parse_quoted_pattern()?;
                variants.push(Mf2Variant { keys, pattern });
            }

            if variants.is_empty() {
                return Err(self.err(".match requires at least one variant"));
            }
            if !has_catchall {
                return Err(self.err(".match requires a catch-all '*' variant"));
            }

            Ok(Mf2Ast {
                declarations,
                selectors,
                body: Mf2Body::Matcher(variants),
            })
        } else {
            let pattern = self.parse_quoted_pattern()?;
            self.skip_ws();
            if !self.is_eof() {
                return Err(self.err("unexpected trailing content after quoted pattern"));
            }
            Ok(Mf2Ast {
                declarations,
                selectors: Vec::new(),
                body: Mf2Body::Pattern(pattern),
            })
        }
    }

    fn parse_quoted_pattern(&mut self) -> Result<Vec<Mf2Part>> {
        if !self.starts_with("{{") {
            return Err(self.err("expected '{{' to start quoted pattern"));
        }
        self.pos += 2;
        let parts = self.parse_pattern(true)?;
        if !self.starts_with("}}") {
            return Err(self.err("expected '}}' to close quoted pattern"));
        }
        self.pos += 2;
        Ok(parts)
    }

    fn parse_pattern(&mut self, quoted: bool) -> Result<Vec<Mf2Part>> {
        let mut parts = Vec::new();
        let mut text = String::new();

        while !self.is_eof() {
            if quoted && self.starts_with("}}") {
                break;
            }
            let b = self.bytes[self.pos];
            match b {
                b'{' => {
                    if !text.is_empty() {
                        parts.push(Mf2Part::Text(std::mem::take(&mut text)));
                    }
                    let placeholder = self.parse_placeholder()?;
                    parts.push(placeholder);
                }
                b'}' => {
                    return Err(self.err("unescaped '}' in pattern"));
                }
                b'\\' => {
                    self.pos += 1;
                    match self.peek() {
                        Some(esc @ (b'\\' | b'{' | b'}' | b'|')) => {
                            self.pos += 1;
                            text.push(esc as char);
                        }
                        _ => return Err(self.err("invalid escape sequence in pattern")),
                    }
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    self.pos += ch.len_utf8();
                    text.push(ch);
                }
            }
        }

        if !text.is_empty() {
            parts.push(Mf2Part::Text(text));
        }
        Ok(parts)
    }

    fn parse_placeholder(&mut self) -> Result<Mf2Part> {
        let saved = self.pos;
        if self.peek() != Some(b'{') {
            return Err(self.err("expected '{'"));
        }
        self.pos += 1;
        self.skip_ws();
        if matches!(self.peek(), Some(b'#' | b'/')) {
            self.pos = saved;
            Ok(Mf2Part::Markup(self.parse_markup()?))
        } else {
            self.pos = saved;
            Ok(Mf2Part::Expression(self.parse_expression()?))
        }
    }

    fn parse_markup(&mut self) -> Result<Mf2Markup> {
        self.pos += 1; // '{'
        self.skip_ws();
        let is_close = match self.peek() {
            Some(b'#') => {
                self.pos += 1;
                false
            }
            Some(b'/') => {
                self.pos += 1;
                true
            }
            _ => return Err(self.err("expected '#' or '/' in markup")),
        };
        let name = self.parse_identifier()?;
        if name.is_empty() {
            return Err(self.err("expected markup tag identifier"));
        }
        let options = self.parse_options()?;
        self.skip_ws();
        let standalone = if !is_close && self.peek() == Some(b'/') {
            self.pos += 1;
            self.skip_ws();
            true
        } else {
            false
        };
        if self.peek() != Some(b'}') {
            return Err(self.err("expected '}' closing markup"));
        }
        self.pos += 1;
        let kind = if is_close {
            Mf2MarkupKind::Close
        } else if standalone {
            Mf2MarkupKind::Standalone
        } else {
            Mf2MarkupKind::Open
        };
        Ok(Mf2Markup {
            kind,
            name,
            options,
        })
    }

    fn parse_expression(&mut self) -> Result<Mf2Expression> {
        if self.peek() != Some(b'{') {
            return Err(self.err("expected '{' to start expression"));
        }
        self.pos += 1;
        self.skip_ws();

        let operand = match self.peek() {
            Some(b'$') => Some(Mf2Operand::Variable(self.parse_variable()?)),
            Some(b'|') => Some(Mf2Operand::Literal(self.parse_quoted_literal()?)),
            Some(b':') => None,
            Some(b'}') => return Err(self.err("empty MF2 expression '{}'")),
            Some(_) => {
                let lit = self.parse_nmtoken()?;
                if lit.is_empty() {
                    return Err(self.err("expected operand or function annotation in expression"));
                }
                Some(Mf2Operand::Literal(lit))
            }
            None => return Err(self.err("unclosed '{' in expression")),
        };

        self.skip_ws();
        let (function, options) = if self.peek() == Some(b':') {
            self.pos += 1;
            let func = self.parse_identifier()?;
            if func.is_empty() {
                return Err(self.err("expected function name after ':'"));
            }
            let opts = self.parse_options()?;
            (Some(func), opts)
        } else {
            (None, BTreeMap::new())
        };

        self.skip_ws();
        if self.peek() != Some(b'}') {
            return Err(self.err("expected '}' closing expression"));
        }
        self.pos += 1;

        Ok(Mf2Expression {
            operand,
            function,
            options,
        })
    }

    fn parse_options(&mut self) -> Result<BTreeMap<String, Mf2Operand>> {
        let mut opts = BTreeMap::new();
        loop {
            self.skip_ws();
            if matches!(self.peek(), None | Some(b'}' | b'/')) {
                break;
            }
            let key = self.parse_identifier()?;
            if key.is_empty() {
                break;
            }
            self.skip_ws();
            if self.peek() != Some(b'=') {
                return Err(self.err(format!("expected '=' after option '{key}'")));
            }
            self.pos += 1;
            self.skip_ws();
            let val = match self.peek() {
                Some(b'$') => Mf2Operand::Variable(self.parse_variable()?),
                Some(b'|') => Mf2Operand::Literal(self.parse_quoted_literal()?),
                _ => {
                    let lit = self.parse_nmtoken()?;
                    if lit.is_empty() {
                        return Err(self.err(format!("expected value for option '{key}'")));
                    }
                    Mf2Operand::Literal(lit)
                }
            };
            if opts.insert(key.clone(), val).is_some() {
                return Err(self.err(format!("duplicate option '{key}'")));
            }
        }
        Ok(opts)
    }

    fn parse_variable(&mut self) -> Result<String> {
        if self.peek() != Some(b'$') {
            return Err(self.err("expected '$' for variable"));
        }
        self.pos += 1;
        let name = self.parse_identifier()?;
        if name.is_empty() {
            return Err(self.err("expected variable name after '$'"));
        }
        Ok(name)
    }

    fn parse_quoted_literal(&mut self) -> Result<String> {
        if self.peek() != Some(b'|') {
            return Err(self.err("expected '|' to start quoted literal"));
        }
        self.pos += 1;
        let mut out = String::new();
        while !self.is_eof() {
            match self.bytes[self.pos] {
                b'|' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    match self.peek() {
                        Some(esc @ (b'\\' | b'|' | b'{' | b'}')) => {
                            self.pos += 1;
                            out.push(esc as char);
                        }
                        _ => return Err(self.err("invalid escape in quoted literal")),
                    }
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    self.pos += ch.len_utf8();
                    out.push(ch);
                }
            }
        }
        Err(self.err("unclosed '|' quoted literal"))
    }

    fn parse_identifier(&mut self) -> Result<String> {
        let start = self.pos;
        if let Some(ch) = self.src[self.pos..].chars().next()
            && is_name_start(ch)
        {
            self.pos += ch.len_utf8();
            while let Some(c) = self.src[self.pos..].chars().next() {
                if is_name_char(c) || c == ':' {
                    self.pos += c.len_utf8();
                } else {
                    break;
                }
            }
        }
        Ok(self.src[start..self.pos].to_string())
    }

    fn parse_nmtoken(&mut self) -> Result<String> {
        let start = self.pos;
        while let Some(ch) = self.src[self.pos..].chars().next() {
            if is_name_char(ch) {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        Ok(self.src[start..self.pos].to_string())
    }
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || (!c.is_ascii() && c.is_alphabetic())
}

fn is_name_char(c: char) -> bool {
    is_name_start(c) || c.is_ascii_digit() || matches!(c, '-' | '.')
}
