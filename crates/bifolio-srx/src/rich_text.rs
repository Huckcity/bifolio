//! Inline-tag-aware SRX segmentation, segment merging, and segment splitting helpers.

use bifolio_core::{BifolioError, LocaleId, Result, RichText, Segment, TagKind, TextPart};

use crate::engine::SrxEngine;

/// Merge one or more adjacent `Segment`s into a single `Segment`, preserving inline tags,
/// target translations, notes, and metadata.
pub fn merge_segments(segments: &[Segment]) -> Result<Segment> {
    let first = segments
        .first()
        .ok_or_else(|| BifolioError::InvalidArgument("cannot merge empty segments".into()))?;
    if segments.len() == 1 {
        return Ok(first.clone());
    }

    let mut merged = first.clone();
    merged.source = merge_rich_texts(segments.iter().map(|s| &s.source));

    let targets: Vec<&RichText> = segments.iter().filter_map(|s| s.target.as_ref()).collect();
    merged.target = if targets.is_empty() {
        None
    } else {
        Some(merge_rich_texts(targets.into_iter()))
    };

    merged.locked = segments.iter().any(|s| s.locked);
    merged.approved = segments.iter().all(|s| s.approved);

    for seg in &segments[1..] {
        for note in &seg.notes {
            if !merged.notes.contains(note) {
                merged.notes.push(note.clone());
            }
        }
        for (k, v) in &seg.metadata {
            merged
                .metadata
                .entry(k.clone())
                .or_insert_with(|| v.clone());
        }
    }

    Ok(merged)
}

/// Split a `Segment` at UTF-8 `byte_offset` inside its plain source text using default SRX 2.0
/// `<formathandle>` rules (`start=no`, `end=yes`, `isolated=no`).
pub fn split_segment(segment: &Segment, byte_offset: usize) -> Result<(Segment, Segment)> {
    split_segment_with_handles(segment, byte_offset, false, true, false)
}

/// Split a `Segment` at UTF-8 `byte_offset` inside its plain source text, assigning inline tags
/// directly on the split boundary according to SRX 2.0 `<formathandle>` flags.
pub fn split_segment_with_handles(
    segment: &Segment,
    byte_offset: usize,
    include_start: bool,
    include_end: bool,
    include_isolated: bool,
) -> Result<(Segment, Segment)> {
    let plain = segment.source.plain_text();
    if byte_offset == 0 || byte_offset >= plain.len() || !plain.is_char_boundary(byte_offset) {
        return Err(BifolioError::InvalidArgument(format!(
            "invalid split byte offset {byte_offset} for segment of length {}",
            plain.len()
        )));
    }

    let (left_rt, right_rt) = split_rich_text_at(
        &segment.source,
        byte_offset,
        include_start,
        include_end,
        include_isolated,
    );

    let mut left = segment.clone();
    let mut right = segment.clone();
    left.id = format!("{}_a", segment.id);
    right.id = format!("{}_b", segment.id);
    left.source = left_rt;
    right.source = right_rt;
    right.target = None;
    right.approved = false;
    right.notes.clear();
    Ok((left, right))
}

/// Segment a `RichText` sequence using `engine` while preserving inline tags and applying
/// `<formathandle>` rules at every sentence boundary.
pub fn segment_rich_text(
    engine: &SrxEngine,
    rich: &RichText,
    locale: &LocaleId,
) -> Result<Vec<RichText>> {
    if rich.is_empty() {
        return Ok(Vec::new());
    }
    let plain = rich.plain_text();
    let breaks = engine.compute_break_offsets(&plain, locale)?;
    if breaks.is_empty() {
        return Ok(vec![rich.clone()]);
    }

    let doc = engine.document();
    let mut out = Vec::with_capacity(breaks.len() + 1);
    let mut remaining = rich.clone();
    let mut consumed_bytes = 0usize;

    for brk in breaks {
        if brk <= consumed_bytes || brk >= plain.len() {
            continue;
        }
        let rel = brk - consumed_bytes;
        let rem_plain = remaining.plain_text();
        if rel == 0 || rel >= rem_plain.len() || !rem_plain.is_char_boundary(rel) {
            continue;
        }
        let (left, right) = split_rich_text_at(
            &remaining,
            rel,
            doc.include_start_formatting,
            doc.include_end_formatting,
            doc.include_isolated_formatting,
        );
        if !left.is_empty() {
            out.push(left);
        }
        consumed_bytes = brk;
        remaining = right;
    }

    if !remaining.is_empty() {
        out.push(remaining);
    }
    Ok(out)
}

fn merge_rich_texts<'a>(items: impl Iterator<Item = &'a RichText>) -> RichText {
    let mut parts: Vec<TextPart> = Vec::new();
    let mut has_content = false;

    for rt in items {
        if rt.is_empty() {
            continue;
        }
        if has_content && needs_join_space(&parts, &rt.parts) {
            push_text_part(&mut parts, " ");
        }
        for part in &rt.parts {
            match part {
                TextPart::Text(t) if !t.is_empty() => push_text_part(&mut parts, t),
                TextPart::Text(_) => {}
                TextPart::Tag(tag) => parts.push(TextPart::Tag(tag.clone())),
            }
        }
        has_content = true;
    }

    RichText { parts }
}

fn push_text_part(parts: &mut Vec<TextPart>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(TextPart::Text(existing)) = parts.last_mut() {
        existing.push_str(text);
    } else {
        parts.push(TextPart::Text(text.to_string()));
    }
}

fn needs_join_space(left: &[TextPart], right: &[TextPart]) -> bool {
    let last_char = left.iter().rev().find_map(|p| match p {
        TextPart::Text(t) => t.chars().next_back(),
        TextPart::Tag(_) => None,
    });
    let first_char = right.iter().find_map(|p| match p {
        TextPart::Text(t) => t.chars().next(),
        TextPart::Tag(_) => None,
    });
    match (last_char, first_char) {
        (Some(a), Some(b)) => !a.is_whitespace() && !b.is_whitespace() && !is_cjk(a) && !is_cjk(b),
        _ => false,
    }
}

#[inline]
fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
    )
}

fn split_rich_text_at(
    rich: &RichText,
    byte_offset: usize,
    include_start: bool,
    include_end: bool,
    include_isolated: bool,
) -> (RichText, RichText) {
    let mut left_parts: Vec<TextPart> = Vec::new();
    let mut right_parts: Vec<TextPart> = Vec::new();
    let mut cursor = 0usize;

    for part in &rich.parts {
        match part {
            TextPart::Text(t) => {
                let end = cursor + t.len();
                if end <= byte_offset {
                    push_text_part(&mut left_parts, t);
                } else if cursor >= byte_offset {
                    push_text_part(&mut right_parts, t);
                } else {
                    let rel = byte_offset - cursor;
                    push_text_part(&mut left_parts, &t[..rel]);
                    push_text_part(&mut right_parts, &t[rel..]);
                }
                cursor = end;
            }
            TextPart::Tag(tag) => {
                let go_left = if cursor < byte_offset {
                    true
                } else if cursor > byte_offset {
                    false
                } else {
                    match tag.kind {
                        TagKind::Open => include_start,
                        TagKind::Close => include_end,
                        TagKind::Placeholder | TagKind::Paired => include_isolated,
                    }
                };
                if go_left {
                    left_parts.push(TextPart::Tag(tag.clone()));
                } else {
                    right_parts.push(TextPart::Tag(tag.clone()));
                }
            }
        }
    }

    trim_boundary_trailing_ws(&mut left_parts);
    trim_boundary_leading_ws(&mut right_parts);

    (
        RichText { parts: left_parts },
        RichText { parts: right_parts },
    )
}

fn trim_boundary_trailing_ws(parts: &mut Vec<TextPart>) {
    if let Some(TextPart::Text(last)) = parts.last_mut() {
        let trimmed = last.trim_end();
        if trimmed.len() != last.len() {
            last.truncate(trimmed.len());
        }
        if last.is_empty() {
            parts.pop();
        }
    }
}

fn trim_boundary_leading_ws(parts: &mut Vec<TextPart>) {
    if let Some(TextPart::Text(first)) = parts.first_mut() {
        let trimmed = first.trim_start();
        if trimmed.len() != first.len() {
            *first = trimmed.to_string();
        }
        if first.is_empty() {
            parts.remove(0);
        }
    }
}
