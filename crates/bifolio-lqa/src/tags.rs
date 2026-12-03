//! Category 1: Inline markup & XLIFF tag QA checks (`LQA-TAG-001` .. `LQA-TAG-007`).

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::{LqaSeverity, TagKind};

use crate::context::{IssueSink, SegmentCtx};
use crate::rules;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HtmlTagKind {
    Open,
    Close,
    SelfClosing,
}

#[derive(Debug, Clone)]
struct HtmlTag {
    name: String,
    kind: HtmlTagKind,
    span: (usize, usize),
    attrs: BTreeMap<String, String>,
    malformed: Option<String>,
}

/// HTML5 void elements that do not require a closing tag.
fn is_void_element(name_lower: &str) -> bool {
    matches!(
        name_lower,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
            | "ph"
            | "x"
    )
}

/// Run all tag & inline markup checks against a segment.
pub fn check_tags(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    check_ir_inline_tags(ctx, sink);
    check_literal_markup_tags(ctx, sink);
}

/// Validate structured `bifolio_core::InlineTag` IR on `RichText`.
fn check_ir_inline_tags(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src_tags = ctx.segment.source.tags();
    let trg_tags = ctx.target_rt.tags();
    if src_tags.is_empty() && trg_tags.is_empty() {
        return;
    }

    let mut src_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut src_by_id: BTreeMap<&str, &bifolio_core::InlineTag> = BTreeMap::new();
    for t in &src_tags {
        *src_counts.entry(t.id.as_str()).or_insert(0) += 1;
        src_by_id.insert(t.id.as_str(), t);
    }

    let mut trg_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for t in &trg_tags {
        *trg_counts.entry(t.id.as_str()).or_insert(0) += 1;
    }

    // Missing IR tags
    for (id, &s_cnt) in &src_counts {
        let t_cnt = trg_counts.get(id).copied().unwrap_or(0);
        if t_cnt == 0 || (!ctx.is_icu_plural && t_cnt < s_cnt) {
            sink.emit_seg(
                ctx,
                rules::TAG_MISSING,
                format!("Inline tag '{id}' present in source is missing from target"),
                None,
                None,
            );
        }
    }

    // Extra or forbidden-copy IR tags
    for (id, &t_cnt) in &trg_counts {
        let s_cnt = src_counts.get(id).copied().unwrap_or(0);
        if s_cnt == 0 {
            sink.emit_seg(
                ctx,
                rules::TAG_EXTRA,
                format!("Unexpected inline tag '{id}' in target not present in source"),
                None,
                None,
            );
        } else if !ctx.is_icu_plural && t_cnt > s_cnt {
            let can_copy = src_by_id.get(id).is_none_or(|t| t.can_copy);
            if !can_copy {
                sink.emit_seg(
                    ctx,
                    rules::TAG_EXTRA,
                    format!("Inline tag '{id}' duplicated in target despite can_copy=false"),
                    None,
                    None,
                );
            }
        }
    }

    // Open/Close balance in IR tags
    let mut open_stack: Vec<&str> = Vec::new();
    for t in &trg_tags {
        match t.kind {
            TagKind::Open => open_stack.push(t.id.as_str()),
            TagKind::Close => {
                let expected_open = t.paired_id.as_deref().unwrap_or(t.id.as_str());
                if let Some(pos) = open_stack.iter().rposition(|&id| id == expected_open) {
                    if pos + 1 != open_stack.len() {
                        sink.emit_seg(
                            ctx,
                            rules::TAG_MISMATCHED,
                            format!("Inline tag '{}' closes out of nesting order", t.id),
                            None,
                            None,
                        );
                    }
                    open_stack.remove(pos);
                } else {
                    sink.emit_seg(
                        ctx,
                        rules::TAG_UNBALANCED,
                        format!("Closing inline tag '{}' has no matching open tag", t.id),
                        None,
                        None,
                    );
                }
            }
            TagKind::Placeholder | TagKind::Paired => {}
        }
    }
    for unclosed in open_stack {
        sink.emit_seg(
            ctx,
            rules::TAG_UNBALANCED,
            format!("Opening inline tag '{unclosed}' is never closed in target"),
            None,
            None,
        );
    }

    // Reorder check on IR tags when sets match
    if !ctx.is_icu_plural && src_counts == trg_counts && src_tags.len() >= 2 {
        let src_order: Vec<&str> = src_tags.iter().map(|t| t.id.as_str()).collect();
        let trg_order: Vec<&str> = trg_tags.iter().map(|t| t.id.as_str()).collect();
        if src_order != trg_order {
            let any_locked_order = src_tags.iter().any(|t| !t.can_reorder);
            let sev = if any_locked_order {
                LqaSeverity::Error
            } else {
                LqaSeverity::Warning
            };
            sink.emit_seg_sev(
                ctx,
                rules::TAG_REORDERED,
                sev,
                format!("Inline tag order changed: source={src_order:?}, target={trg_order:?}"),
                None,
                None,
            );
        }
    }
}

/// Scan literal HTML/XML/XLIFF tags embedded inside plain text.
fn scan_html_tags(text: &str) -> Vec<HtmlTag> {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut tags = Vec::new();
    let mut i = 0usize;

    while i < len {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let start = i;
        let mut j = i + 1;
        if j >= len {
            break;
        }

        let is_close = if bytes[j] == b'/' {
            j += 1;
            true
        } else {
            false
        };

        // Tag name must start with an ASCII letter (rules out `<5`, `a < b`, `<!--`, `<?`)
        if j >= len || !bytes[j].is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        let name_start = j;
        while j < len
            && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'-' | b'_' | b':'))
        {
            j += 1;
        }
        let name = text[name_start..j].to_ascii_lowercase();

        // After tag name must be `>`, `/`, or ASCII whitespace; otherwise it's not markup
        // (e.g., `<user@example.com>` has `@` immediately after `user`).
        if j < len && !matches!(bytes[j], b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
            continue;
        }

        if is_close {
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && bytes[j] == b'>' {
                tags.push(HtmlTag {
                    name,
                    kind: HtmlTagKind::Close,
                    span: (start, j + 1),
                    attrs: BTreeMap::new(),
                    malformed: None,
                });
                i = j + 1;
            } else {
                tags.push(HtmlTag {
                    name,
                    kind: HtmlTagKind::Close,
                    span: (start, j.min(len)),
                    attrs: BTreeMap::new(),
                    malformed: Some("unclosed closing tag".to_string()),
                });
                i = j.max(start + 1);
            }
            continue;
        }

        // Parse optional attributes until `>` or unclosed quote / EOF
        let mut attrs = BTreeMap::new();
        let mut malformed = None;
        let mut self_closing = false;
        let mut closed = false;

        while j < len {
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= len {
                malformed = Some("unclosed opening tag".to_string());
                break;
            }
            if bytes[j] == b'>' {
                closed = true;
                j += 1;
                break;
            }
            if bytes[j] == b'/' {
                if j + 1 < len && bytes[j + 1] == b'>' {
                    self_closing = true;
                    closed = true;
                    j += 2;
                    break;
                } else {
                    malformed = Some("stray '/' inside tag".to_string());
                    j += 1;
                    continue;
                }
            }
            if bytes[j] == b'<' {
                malformed = Some("nested '<' inside unclosed tag".to_string());
                break;
            }

            // Attribute name
            if !(bytes[j].is_ascii_alphabetic() || bytes[j] == b'_' || bytes[j] == b':') {
                // Likely not an HTML tag at all if no attributes were parsed and no `>` follows
                if attrs.is_empty() && !text[j..].contains('>') {
                    break;
                }
                malformed = Some(format!(
                    "unexpected character '{}' in tag",
                    bytes[j] as char
                ));
                j += 1;
                continue;
            }
            let attr_start = j;
            while j < len
                && (bytes[j].is_ascii_alphanumeric()
                    || matches!(bytes[j], b'-' | b'_' | b':' | b'.'))
            {
                j += 1;
            }
            let attr_name = text[attr_start..j].to_ascii_lowercase();

            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && bytes[j] == b'=' {
                j += 1;
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    j += 1;
                    let val_start = j;
                    while j < len && bytes[j] != quote {
                        j += 1;
                    }
                    if j >= len {
                        malformed = Some(format!("unclosed quote for attribute '{attr_name}'"));
                        break;
                    }
                    let val = text[val_start..j].to_string();
                    attrs.insert(attr_name, val);
                    j += 1;
                } else {
                    let val_start = j;
                    while j < len
                        && !bytes[j].is_ascii_whitespace()
                        && !matches!(bytes[j], b'>' | b'/' | b'<')
                    {
                        j += 1;
                    }
                    let val = text[val_start..j].to_string();
                    if val.is_empty() {
                        malformed = Some(format!("missing value for attribute '{attr_name}'"));
                    } else {
                        attrs.insert(attr_name, val);
                    }
                }
            } else {
                attrs.insert(attr_name, String::new());
            }
        }

        if closed || malformed.is_some() {
            let kind = if self_closing || is_void_element(&name) {
                HtmlTagKind::SelfClosing
            } else {
                HtmlTagKind::Open
            };
            tags.push(HtmlTag {
                name,
                kind,
                span: (start, j),
                attrs,
                malformed,
            });
            i = j.max(start + 1);
        } else {
            i += 1;
        }
    }

    tags
}

/// Check literal HTML/XML tags in `source_text` vs `target_text`.
fn check_literal_markup_tags(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let src_tags = scan_html_tags(ctx.source_text);
    let trg_tags = scan_html_tags(ctx.target_text);

    if src_tags.is_empty() && trg_tags.is_empty() {
        return;
    }

    // 1. Malformed tags in target
    let mut had_malformed = false;
    for t in &trg_tags {
        if let Some(ref reason) = t.malformed {
            had_malformed = true;
            sink.emit_seg(
                ctx,
                rules::TAG_MALFORMED,
                format!("Malformed tag '<{}>': {reason}", t.name),
                Some(t.span),
                None,
            );
        }
    }

    // 2. Balance & nesting validation in target (and track non-empty paired contents in source)
    let src_non_empty_paired = collect_non_empty_paired_names(&src_tags, ctx.source_text);
    let mut balance_ok = true;
    let mut stack: Vec<&HtmlTag> = Vec::new();
    let mut empty_paired_hits: Vec<(String, (usize, usize))> = Vec::new();

    for t in &trg_tags {
        if t.malformed.is_some() {
            balance_ok = false;
            continue;
        }
        match t.kind {
            HtmlTagKind::Open => stack.push(t),
            HtmlTagKind::SelfClosing => {}
            HtmlTagKind::Close => {
                if let Some(top) = stack.last() {
                    if top.name == t.name {
                        let opener = stack.pop().expect("non-empty stack");
                        let inner = &ctx.target_text[opener.span.1..t.span.0];
                        if inner.trim().is_empty() && src_non_empty_paired.contains(&t.name) {
                            empty_paired_hits.push((t.name.clone(), (opener.span.0, t.span.1)));
                        }
                    } else if let Some(pos) = stack.iter().rposition(|o| o.name == t.name) {
                        balance_ok = false;
                        sink.emit_seg(
                            ctx,
                            rules::TAG_MISMATCHED,
                            format!(
                                "Closing tag '</{}>' crosses unclosed '<{}>'",
                                t.name,
                                stack.last().map(|x| x.name.as_str()).unwrap_or("")
                            ),
                            Some(t.span),
                            None,
                        );
                        stack.remove(pos);
                    } else {
                        balance_ok = false;
                        let expected = stack.pop().map(|x| x.name.as_str()).unwrap_or("");
                        sink.emit_seg(
                            ctx,
                            rules::TAG_MISMATCHED,
                            format!(
                                "Mismatched closing tag '</{}>' for opening tag '<{expected}>'",
                                t.name
                            ),
                            Some(t.span),
                            Some(format!("</{expected}>")),
                        );
                    }
                } else {
                    balance_ok = false;
                    sink.emit_seg(
                        ctx,
                        rules::TAG_UNBALANCED,
                        format!(
                            "Unexpected closing tag '</{}>' without matching opener",
                            t.name
                        ),
                        Some(t.span),
                        None,
                    );
                }
            }
        }
    }

    for unclosed in stack {
        balance_ok = false;
        sink.emit_seg(
            ctx,
            rules::TAG_UNBALANCED,
            format!("Unclosed opening tag '<{}>' in target", unclosed.name),
            Some(unclosed.span),
            Some(format!("</{}>", unclosed.name)),
        );
    }

    for (name, span) in empty_paired_hits {
        sink.emit_seg(
            ctx,
            rules::TAG_EMPTY_PAIRED,
            format!("Paired tag '<{name}></{name}>' is empty in target"),
            Some(span),
            None,
        );
    }

    // 3. Tag parity between source and target (by normalized tag name and open/self-closing occurrences)
    let mut src_open_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut trg_open_counts: BTreeMap<&str, usize> = BTreeMap::new();

    for t in &src_tags {
        if matches!(t.kind, HtmlTagKind::Open | HtmlTagKind::SelfClosing) {
            *src_open_counts.entry(t.name.as_str()).or_insert(0) += 1;
        }
    }
    for t in &trg_tags {
        if matches!(t.kind, HtmlTagKind::Open | HtmlTagKind::SelfClosing) {
            *trg_open_counts.entry(t.name.as_str()).or_insert(0) += 1;
        }
    }

    let mut parity_ok = true;
    for (name, &s_cnt) in &src_open_counts {
        let t_cnt = trg_open_counts.get(name).copied().unwrap_or(0);
        if t_cnt == 0 || (!ctx.is_icu_plural && t_cnt < s_cnt) {
            parity_ok = false;
            sink.emit_seg(
                ctx,
                rules::TAG_MISSING,
                format!("Markup tag '<{name}>' present in source is missing from target"),
                None,
                None,
            );
        }
    }
    for (name, &t_cnt) in &trg_open_counts {
        let s_cnt = src_open_counts.get(name).copied().unwrap_or(0);
        if s_cnt == 0 || (!ctx.is_icu_plural && t_cnt > s_cnt) {
            parity_ok = false;
            sink.emit_seg(
                ctx,
                rules::TAG_EXTRA,
                format!("Unexpected markup tag '<{name}>' in target not present in source"),
                None,
                None,
            );
        }
    }

    // 4. Critical attribute parity (href, src, id, name) on matching tags
    if parity_ok && balance_ok && !had_malformed && !ctx.is_icu_plural {
        for key in ["href", "src"] {
            let src_vals: BTreeSet<&str> = src_tags
                .iter()
                .filter_map(|t| t.attrs.get(key).map(String::as_str))
                .collect();
            let trg_vals: BTreeSet<&str> = trg_tags
                .iter()
                .filter_map(|t| t.attrs.get(key).map(String::as_str))
                .collect();
            if src_vals != trg_vals {
                sink.emit_seg(
                    ctx,
                    rules::TAG_MALFORMED,
                    format!(
                        "Tag attribute '{key}' differs between source ({src_vals:?}) and target ({trg_vals:?})"
                    ),
                    None,
                    None,
                );
            }
        }
    }

    // 5. Reordered tags check (only when tags are balanced, parity holds, and >= 2 distinct tag names)
    if parity_ok && balance_ok && !had_malformed && !ctx.is_icu_plural {
        let src_seq: Vec<&str> = src_tags
            .iter()
            .filter(|t| matches!(t.kind, HtmlTagKind::Open | HtmlTagKind::SelfClosing))
            .map(|t| t.name.as_str())
            .collect();
        let trg_seq: Vec<&str> = trg_tags
            .iter()
            .filter(|t| matches!(t.kind, HtmlTagKind::Open | HtmlTagKind::SelfClosing))
            .map(|t| t.name.as_str())
            .collect();
        let distinct: BTreeSet<&str> = src_seq.iter().copied().collect();
        if distinct.len() >= 2 && src_seq != trg_seq {
            sink.emit_seg(
                ctx,
                rules::TAG_REORDERED,
                format!("Inline markup tags reordered: source={src_seq:?}, target={trg_seq:?}"),
                None,
                None,
            );
        }
    }
}

fn collect_non_empty_paired_names(tags: &[HtmlTag], text: &str) -> BTreeSet<String> {
    let mut stack: Vec<&HtmlTag> = Vec::new();
    let mut non_empty = BTreeSet::new();
    for t in tags {
        match t.kind {
            HtmlTagKind::Open => stack.push(t),
            HtmlTagKind::Close => {
                if let Some(pos) = stack.iter().rposition(|o| o.name == t.name) {
                    let opener = stack.remove(pos);
                    if !text[opener.span.1..t.span.0].trim().is_empty() {
                        non_empty.insert(t.name.clone());
                    }
                }
            }
            HtmlTagKind::SelfClosing => {}
        }
    }
    non_empty
}
