//! Category 6: UI length constraints, rendered width, expansion ratio & Unicode UAX #9
//! bidirectional control QA checks (`LQA-LEN-001` .. `LQA-BIDI-002`).

use bifolio_core::LqaConfig;

use crate::context::{IssueSink, SegmentCtx, strip_markup_and_bidi};
use crate::rules;

/// Run all UI length, expansion, and RTL/Bidi checks on a segment.
pub fn check_ui_and_bidi(ctx: &SegmentCtx<'_>, config: &LqaConfig, sink: &mut IssueSink<'_>) {
    check_max_length(ctx, sink);
    check_max_width_px(ctx, sink);
    check_expansion_ratio(ctx, config, sink);
    check_bidi_controls(ctx, sink);
}

fn check_max_length(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let Some(limit) = ctx.unit.max_length else {
        return;
    };
    let trg_len = ctx.target_text.chars().count();
    if trg_len > limit {
        sink.emit_seg(
            ctx,
            rules::LEN_MAX_CHARS,
            format!("Target exceeds max length ({trg_len} > {limit} chars)"),
            None,
            None,
        );
    }
}

fn check_max_width_px(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    let Some(max_px) = ctx.unit.max_width_px else {
        return;
    };
    let visible = strip_markup_and_bidi(ctx.target_text);
    let est_px = estimate_width_px(&visible);
    if est_px > max_px {
        sink.emit_seg(
            ctx,
            rules::LEN_MAX_WIDTH_PX,
            format!(
                "Estimated rendered width exceeds max pixel limit ({est_px:.1}px > {max_px:.1}px)"
            ),
            None,
            None,
        );
    }
}

/// Proportional character-width estimator (14px sans-serif UI baseline).
pub fn estimate_width_px(text: &str) -> f32 {
    let mut px = 0.0f32;
    for c in text.chars() {
        px += match c {
            ' ' => 4.0,
            'i' | 'l' | 'I' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' | '`' | 'j' | 't' | 'f'
            | 'r' => 4.5,
            'm' | 'w' | 'M' | 'W' | '@' | '%' | '#' => 11.5,
            c if is_wide_east_asian(c) => 14.0,
            c if c.is_uppercase() => 9.5,
            _ => 7.8,
        };
    }
    px
}

fn is_wide_east_asian(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xFF00..=0xFF60
    )
}

fn check_expansion_ratio(ctx: &SegmentCtx<'_>, config: &LqaConfig, sink: &mut IssueSink<'_>) {
    // ICU plural messages naturally expand in Slavic/Arabic locales with 4-6 branches.
    if ctx.is_icu_plural {
        return;
    }

    let src_visible = strip_markup_and_bidi(ctx.source_text);
    let trg_visible = strip_markup_and_bidi(ctx.target_text);
    let src_len = src_visible.trim().chars().count();
    let trg_len = trg_visible.trim().chars().count();

    if src_len == 0 || trg_len == 0 {
        return;
    }

    // If an explicit UI max_length constraint is configured and satisfied, trust that budget.
    if let Some(limit) = ctx.unit.max_length
        && ctx.target_text.chars().count() <= limit
    {
        return;
    }

    // W3C / IBM Globalization expansion guidelines: short UI labels expand much more than sentences.
    let effective_limit = if src_len < 6 {
        config.max_expansion_ratio.max(3.0)
    } else if src_len < 12 {
        config.max_expansion_ratio.max(2.5)
    } else {
        config.max_expansion_ratio
    };

    let ratio = trg_len as f32 / src_len as f32;
    if ratio > effective_limit {
        sink.emit_seg(
            ctx,
            rules::LEN_EXPANSION_RATIO,
            format!(
                "Target expansion ratio {ratio:.2}x ({trg_len} vs {src_len} chars) exceeds limit {effective_limit:.2}x"
            ),
            None,
            None,
        );
    }
}

/// Unicode UAX #9 bidi formatting stack & override leak validation.
fn check_bidi_controls(ctx: &SegmentCtx<'_>, sink: &mut IssueSink<'_>) {
    // Explicit embedding/override stack (closed by PDF U+202C)
    let mut embed_stack: Vec<(char, usize)> = Vec::new();
    // Isolate stack (closed by PDI U+2069)
    let mut isolate_stack: Vec<(char, usize)> = Vec::new();
    let mut has_override_in_target = false;
    let mut first_override_span: Option<(usize, usize)> = None;
    let mut unbalanced = false;

    for (idx, c) in ctx.target_text.char_indices() {
        match c {
            '\u{202A}' | '\u{202B}' => {
                // LRE / RLE
                embed_stack.push((c, idx));
            }
            '\u{202D}' | '\u{202E}' => {
                // LRO / RLO
                embed_stack.push((c, idx));
                has_override_in_target = true;
                if first_override_span.is_none() {
                    first_override_span = Some((idx, idx + c.len_utf8()));
                }
            }
            '\u{202C}' => {
                // PDF
                if embed_stack.pop().is_none() {
                    unbalanced = true;
                    sink.emit_seg(
                        ctx,
                        rules::BIDI_UNBALANCED,
                        "Stray Unicode PDF (U+202C) without matching LRE/RLE/LRO/RLO",
                        Some((idx, idx + c.len_utf8())),
                        None,
                    );
                }
            }
            '\u{2066}' | '\u{2067}' | '\u{2068}' => {
                // LRI / RLI / FSI
                isolate_stack.push((c, idx));
            }
            '\u{2069}' => {
                // PDI
                if isolate_stack.pop().is_none() {
                    unbalanced = true;
                    sink.emit_seg(
                        ctx,
                        rules::BIDI_UNBALANCED,
                        "Stray Unicode PDI (U+2069) without matching LRI/RLI/FSI",
                        Some((idx, idx + c.len_utf8())),
                        None,
                    );
                }
            }
            _ => {}
        }
    }

    for (ch, idx) in embed_stack {
        unbalanced = true;
        sink.emit_seg(
            ctx,
            rules::BIDI_UNBALANCED,
            format!(
                "Unclosed Unicode bidi control U+{:04X} missing matching PDF (U+202C)",
                ch as u32
            ),
            Some((idx, idx + ch.len_utf8())),
            None,
        );
    }

    for (ch, idx) in isolate_stack {
        unbalanced = true;
        sink.emit_seg(
            ctx,
            rules::BIDI_UNBALANCED,
            format!(
                "Unclosed Unicode bidi isolate U+{:04X} missing matching PDI (U+2069)",
                ch as u32
            ),
            Some((idx, idx + ch.len_utf8())),
            None,
        );
    }

    // Warn on balanced LRO/RLO overrides injected into an LTR target locale when absent from source
    if !unbalanced
        && has_override_in_target
        && !ctx
            .source_text
            .chars()
            .any(|c| matches!(c, '\u{202D}' | '\u{202E}'))
        && ctx.target_locale.is_some_and(|l| !l.is_rtl())
    {
        sink.emit_seg(
            ctx,
            rules::BIDI_OVERRIDE_LEAK,
            "Unicode bidi override (LRO/RLO) present in LTR target locale without source counterpart",
            first_override_span,
            None,
        );
    }
}
