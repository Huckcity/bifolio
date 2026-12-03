//! Lossless skeleton-preserving GNU Gettext `.po` / `.pot` codec.
//!
//! Preserves headers, translator/extracted/reference/flag/previous comments, `msgctxt`,
//! `msgid`, `msgid_plural`, `msgstr`, `msgstr[N]`, multiline C escapes, `#~` obsolete entries,
//! line endings, and UTF-8 BOM — passing `msgfmt --check --strict` and `msgcmp`.

use std::collections::BTreeMap;

use bifolio_core::{
    Document, FileUnit, LocaleId, Note, NoteTarget, PluralCategory, PluralForms, Result, RichText,
    Segment, SegmentState, Skeleton, SkeletonSlot, SourceFormat, TranslationUnit,
};

use crate::util::{detect_line_ending, line_ending_str};

/// Escape a Rust string into a GNU Gettext C-style quoted string interior.
pub fn po_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\x0b' => out.push_str("\\v"),
            other => out.push(other),
        }
    }
    out
}

/// Unescape a GNU Gettext C-style quoted string interior.
pub fn po_unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('a') => out.push('\x07'),
                Some('b') => out.push('\x08'),
                Some('f') => out.push('\x0c'),
                Some('v') => out.push('\x0b'),
                Some('\'') => out.push('\''),
                Some(d @ '0'..='7') => {
                    let mut val = (d as u32) - ('0' as u32);
                    for _ in 0..2 {
                        if let Some(&nd @ '0'..='7') = chars.peek() {
                            chars.next();
                            val = (val << 3) | ((nd as u32) - ('0' as u32));
                        } else {
                            break;
                        }
                    }
                    if let Some(ch) = char::from_u32(val) {
                        out.push(ch);
                    }
                }
                Some('x') => {
                    let mut val: u32 = 0;
                    let mut count = 0;
                    while count < 2 {
                        if let Some(&hc) = chars.peek()
                            && let Some(digit) = hc.to_digit(16)
                        {
                            chars.next();
                            val = (val << 4) | digit;
                            count += 1;
                        } else {
                            break;
                        }
                    }
                    if count > 0 {
                        if let Some(ch) = char::from_u32(val) {
                            out.push(ch);
                        }
                    } else {
                        out.push_str("\\x");
                    }
                }
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Format a string value as one or more quoted PO lines (starting immediately after `msgstr `).
fn format_po_value(val: &str, nl: &str) -> String {
    if val.is_empty() {
        return "\"\"".to_string();
    }
    // Check if multiline (contains an internal newline, i.e., newline not solely at the very end)
    let has_internal_nl = val.find('\n').is_some_and(|pos| pos + 1 < val.len());
    if !has_internal_nl {
        return format!("\"{}\"", po_escape(val));
    }
    let mut out = format!("\"\"{nl}");
    let mut parts = val.split_inclusive('\n').peekable();
    while let Some(part) = parts.next() {
        out.push('"');
        out.push_str(&po_escape(part));
        out.push('"');
        if parts.peek().is_some() {
            out.push_str(nl);
        }
    }
    out
}

/// Extract the unescaped string inside the outermost quotes on a PO line.
fn extract_quoted(line: &str) -> Option<String> {
    let first = line.find('"')?;
    let last = line.rfind('"')?;
    if last <= first {
        return None;
    }
    Some(po_unescape(&line[first + 1..last]))
}

fn plural_index_to_category(idx: usize) -> PluralCategory {
    match idx {
        0 => PluralCategory::Zero,
        1 => PluralCategory::One,
        2 => PluralCategory::Two,
        3 => PluralCategory::Few,
        4 => PluralCategory::Many,
        _ => PluralCategory::Other,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveField {
    None,
    MsgCtxt,
    MsgId,
    MsgIdPlural,
    MsgStr,
    MsgStrPlural(usize),
}

struct PendingEntry {
    msgctxt: Option<String>,
    msgid: Option<String>,
    msgid_plural: Option<String>,
    msgstr: Option<String>,
    msgstr_plurals: BTreeMap<usize, String>,
    notes: Vec<Note>,
    flags: Vec<String>,
    /// Raw lines collected for this entry's skeleton (prefix before msgstr / msgid).
    skel_lines: Vec<String>,
    /// Index of the slot lines inside `skel_lines` or raw skeleton tracking.
    saw_msgstr: bool,
    /// Deferred raw `msgstr` lines for header entry (where msgid == "").
    msgstr_raw_lines: Vec<(Option<usize>, String)>,
}

impl PendingEntry {
    fn new() -> Self {
        Self {
            msgctxt: None,
            msgid: None,
            msgid_plural: None,
            msgstr: None,
            msgstr_plurals: BTreeMap::new(),
            notes: Vec::new(),
            flags: Vec::new(),
            skel_lines: Vec::new(),
            saw_msgstr: false,
            msgstr_raw_lines: Vec::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.msgid.is_none() && self.skel_lines.is_empty() && self.msgstr_raw_lines.is_empty()
    }
}

/// Parse a GNU Gettext `.po` or `.pot` file into a lossless skeleton-backed `Document`.
pub fn parse_po(text: &str, format: SourceFormat) -> Result<Document> {
    let bom = text.starts_with('\u{feff}');
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let line_ending = detect_line_ending(body);
    let nl = line_ending_str(line_ending);

    let mut units: Vec<TranslationUnit> = Vec::new();
    let mut metadata: BTreeMap<String, String> = BTreeMap::new();
    let mut target_locale: Option<LocaleId> = None;
    let mut raw_skel = String::with_capacity(body.len());
    let mut slots: Vec<SkeletonSlot> = Vec::new();

    let mut entry = PendingEntry::new();
    let mut active = ActiveField::None;

    let flush = |entry: &mut PendingEntry,
                 units: &mut Vec<TranslationUnit>,
                 metadata: &mut BTreeMap<String, String>,
                 target_locale: &mut Option<LocaleId>,
                 raw_skel: &mut String,
                 slots: &mut Vec<SkeletonSlot>| {
        if entry.is_empty() {
            return;
        }
        let Some(msgid) = entry.msgid.take() else {
            // Comment-only or obsolete `#~` block: emit verbatim into skeleton
            for l in entry.skel_lines.drain(..) {
                raw_skel.push_str(&l);
            }
            for (_, l) in entry.msgstr_raw_lines.drain(..) {
                raw_skel.push_str(&l);
            }
            *entry = PendingEntry::new();
            return;
        };

        // Header entry: `msgid ""` with no `msgctxt` (and not a plural)
        if msgid.is_empty() && entry.msgctxt.is_none() && entry.msgid_plural.is_none() {
            let header_str = entry.msgstr.take().unwrap_or_default();
            metadata.insert("po_header".to_string(), header_str.clone());
            for hline in header_str.lines() {
                if let Some(lang) = hline.strip_prefix("Language:") {
                    let trimmed_lang = lang.trim();
                    if !trimmed_lang.is_empty()
                        && let Ok(loc) = LocaleId::parse(trimmed_lang)
                    {
                        *target_locale = Some(loc);
                    }
                } else if let Some(pf) = hline.strip_prefix("Plural-Forms:") {
                    metadata.insert("po_plural_forms".to_string(), pf.trim().to_string());
                }
            }
            // Emit header verbatim into skeleton!
            for l in entry.skel_lines.drain(..) {
                raw_skel.push_str(&l);
            }
            for (_, l) in entry.msgstr_raw_lines.drain(..) {
                raw_skel.push_str(&l);
            }
            *entry = PendingEntry::new();
            return;
        }

        // Active translation entry
        let uid = format!("u{}", units.len() + 1);
        let is_fuzzy = entry.flags.iter().any(|f| f == "fuzzy");
        let mut unit_meta = BTreeMap::new();
        if !entry.flags.is_empty() {
            unit_meta.insert("po_flags".to_string(), entry.flags.join(", "));
        }
        if let Some(ref plural_id) = entry.msgid_plural {
            unit_meta.insert("po_msgid_plural".to_string(), plural_id.clone());
        }

        // Emit prefix lines (comments, msgctxt, msgid, msgid_plural) into skeleton
        for l in entry.skel_lines.drain(..) {
            raw_skel.push_str(&l);
        }

        let mut segments = Vec::new();
        let mut plurals_opt = None;

        if let Some(ref plural_src) = entry.msgid_plural {
            // Plural entry: one segment per `msgstr[k]`
            let mut source_forms = BTreeMap::new();
            source_forms.insert(PluralCategory::One, RichText::plain(msgid.clone()));
            source_forms.insert(PluralCategory::Other, RichText::plain(plural_src.clone()));
            let mut target_forms = BTreeMap::new();

            let indices: Vec<usize> = if entry.msgstr_plurals.is_empty() {
                vec![0, 1]
            } else {
                entry.msgstr_plurals.keys().copied().collect()
            };

            for (seg_idx, &k) in indices.iter().enumerate() {
                let trg_str = entry.msgstr_plurals.get(&k).cloned().unwrap_or_default();
                let seg_id = format!("s{}", seg_idx + 1);
                let src_for_seg = if k == 0 {
                    msgid.clone()
                } else {
                    plural_src.clone()
                };
                let target = if trg_str.is_empty() {
                    None
                } else {
                    Some(RichText::plain(trg_str.clone()))
                };
                if let Some(ref rt) = target {
                    target_forms.insert(plural_index_to_category(k), rt.clone());
                }
                let state = if is_fuzzy {
                    SegmentState::NeedsReview
                } else if target.is_some() {
                    SegmentState::Translated
                } else {
                    SegmentState::Initial
                };
                let mut seg_meta = BTreeMap::new();
                seg_meta.insert("po_plural_index".to_string(), k.to_string());
                segments.push(Segment {
                    id: seg_id.clone(),
                    unit_id: Some(uid.clone()),
                    source: RichText::plain(src_for_seg),
                    target,
                    state,
                    sub_state: if is_fuzzy {
                        Some("po:fuzzy".to_string())
                    } else {
                        None
                    },
                    locked: false,
                    approved: !is_fuzzy && !trg_str.is_empty(),
                    match_origin: None,
                    match_score: None,
                    notes: Vec::new(),
                    metadata: seg_meta,
                });

                let marker = format!("__BIFOLIO_PO_SLOT_{uid}_{seg_id}__");
                slots.push(SkeletonSlot {
                    marker: marker.clone(),
                    unit_id: format!("{uid}:{seg_id}"),
                    plural_category: Some(plural_index_to_category(k)),
                });
                raw_skel.push_str(&format!("msgstr[{k}] {marker}{nl}"));
            }

            plurals_opt = Some(PluralForms {
                variable: None,
                source_forms,
                target_forms,
            });
        } else {
            // Singular entry
            let trg_str = entry.msgstr.take().unwrap_or_default();
            let target = if trg_str.is_empty() {
                None
            } else {
                Some(RichText::plain(trg_str.clone()))
            };
            let state = if is_fuzzy {
                SegmentState::NeedsReview
            } else if target.is_some() {
                SegmentState::Translated
            } else {
                SegmentState::Initial
            };
            let seg_id = "s1".to_string();
            segments.push(Segment {
                id: seg_id.clone(),
                unit_id: Some(uid.clone()),
                source: RichText::plain(msgid.clone()),
                target,
                state,
                sub_state: if is_fuzzy {
                    Some("po:fuzzy".to_string())
                } else {
                    None
                },
                locked: false,
                approved: !is_fuzzy && !trg_str.is_empty(),
                match_origin: None,
                match_score: None,
                notes: Vec::new(),
                metadata: BTreeMap::new(),
            });

            let marker = format!("__BIFOLIO_PO_SLOT_{uid}_{seg_id}__");
            slots.push(SkeletonSlot {
                marker: marker.clone(),
                unit_id: format!("{uid}:{seg_id}"),
                plural_category: None,
            });
            raw_skel.push_str(&format!("msgstr {marker}{nl}"));
        }

        units.push(TranslationUnit {
            id: uid,
            key: Some(msgid),
            context: entry.msgctxt.take(),
            segments,
            notes: std::mem::take(&mut entry.notes),
            plurals: plurals_opt,
            max_length: None,
            max_width_px: None,
            translate: true,
            metadata: unit_meta,
        });

        *entry = PendingEntry::new();
    };

    for raw_line in body.split_inclusive('\n') {
        let trimmed_eol = raw_line.trim_end_matches(['\r', '\n']);
        let line = trimmed_eol.trim();

        if line.is_empty() {
            flush(
                &mut entry,
                &mut units,
                &mut metadata,
                &mut target_locale,
                &mut raw_skel,
                &mut slots,
            );
            active = ActiveField::None;
            raw_skel.push_str(raw_line);
            continue;
        }

        if line.starts_with('#') {
            // If we already finished reading msgstr for the previous entry, start a new entry
            if entry.saw_msgstr {
                flush(
                    &mut entry,
                    &mut units,
                    &mut metadata,
                    &mut target_locale,
                    &mut raw_skel,
                    &mut slots,
                );
                active = ActiveField::None;
            }
            // Extract notes & flags (ignore obsolete `#~` and previous `#|` for active metadata)
            if let Some(rest) = line.strip_prefix("#,") {
                for flag in rest.split(',') {
                    let f = flag.trim();
                    if !f.is_empty() && !entry.flags.iter().any(|x| x == f) {
                        entry.flags.push(f.to_string());
                    }
                }
            } else if let Some(rest) = line.strip_prefix("#.") {
                entry.notes.push(Note {
                    id: None,
                    applies_to: Some(NoteTarget::Unit),
                    category: Some("extracted".to_string()),
                    priority: None,
                    author: None,
                    text: rest.trim().to_string(),
                });
            } else if let Some(rest) = line.strip_prefix("#:") {
                entry.notes.push(Note {
                    id: None,
                    applies_to: Some(NoteTarget::Unit),
                    category: Some("reference".to_string()),
                    priority: None,
                    author: None,
                    text: rest.trim().to_string(),
                });
            } else if !line.starts_with("#~") && !line.starts_with("#|") {
                let text_note = line.trim_start_matches('#').trim();
                if !text_note.is_empty() {
                    entry.notes.push(Note {
                        id: None,
                        applies_to: Some(NoteTarget::Unit),
                        category: Some("translator".to_string()),
                        priority: None,
                        author: None,
                        text: text_note.to_string(),
                    });
                }
            }
            entry.skel_lines.push(raw_line.to_string());
            continue;
        }

        if line.starts_with("msgctxt") && is_keyword_boundary(line, "msgctxt") {
            if entry.saw_msgstr || entry.msgid.is_some() {
                flush(
                    &mut entry,
                    &mut units,
                    &mut metadata,
                    &mut target_locale,
                    &mut raw_skel,
                    &mut slots,
                );
            }
            entry.msgctxt = Some(extract_quoted(line).unwrap_or_default());
            active = ActiveField::MsgCtxt;
            entry.skel_lines.push(raw_line.to_string());
        } else if line.starts_with("msgid_plural") && is_keyword_boundary(line, "msgid_plural") {
            entry.msgid_plural = Some(extract_quoted(line).unwrap_or_default());
            active = ActiveField::MsgIdPlural;
            entry.skel_lines.push(raw_line.to_string());
        } else if line.starts_with("msgid") && is_keyword_boundary(line, "msgid") {
            if entry.saw_msgstr || entry.msgid.is_some() {
                flush(
                    &mut entry,
                    &mut units,
                    &mut metadata,
                    &mut target_locale,
                    &mut raw_skel,
                    &mut slots,
                );
            }
            entry.msgid = Some(extract_quoted(line).unwrap_or_default());
            active = ActiveField::MsgId;
            entry.skel_lines.push(raw_line.to_string());
        } else if let Some(rest) = line.strip_prefix("msgstr[") {
            if let Some((idx_str, _after)) = rest.split_once(']')
                && let Ok(idx) = idx_str.trim().parse::<usize>()
            {
                let val = extract_quoted(line).unwrap_or_default();
                entry.msgstr_plurals.insert(idx, val);
                entry.saw_msgstr = true;
                active = ActiveField::MsgStrPlural(idx);
                entry
                    .msgstr_raw_lines
                    .push((Some(idx), raw_line.to_string()));
            } else {
                entry.skel_lines.push(raw_line.to_string());
            }
        } else if line.starts_with("msgstr") && is_keyword_boundary(line, "msgstr") {
            let val = extract_quoted(line).unwrap_or_default();
            entry.msgstr = Some(val);
            entry.saw_msgstr = true;
            active = ActiveField::MsgStr;
            entry.msgstr_raw_lines.push((None, raw_line.to_string()));
        } else if line.starts_with('"')
            && let Some(part) = extract_quoted(line)
        {
            match active {
                ActiveField::MsgCtxt => {
                    entry
                        .msgctxt
                        .get_or_insert_with(String::new)
                        .push_str(&part);
                    entry.skel_lines.push(raw_line.to_string());
                }
                ActiveField::MsgId => {
                    entry.msgid.get_or_insert_with(String::new).push_str(&part);
                    entry.skel_lines.push(raw_line.to_string());
                }
                ActiveField::MsgIdPlural => {
                    entry
                        .msgid_plural
                        .get_or_insert_with(String::new)
                        .push_str(&part);
                    entry.skel_lines.push(raw_line.to_string());
                }
                ActiveField::MsgStr => {
                    entry.msgstr.get_or_insert_with(String::new).push_str(&part);
                    entry.msgstr_raw_lines.push((None, raw_line.to_string()));
                }
                ActiveField::MsgStrPlural(idx) => {
                    entry.msgstr_plurals.entry(idx).or_default().push_str(&part);
                    entry
                        .msgstr_raw_lines
                        .push((Some(idx), raw_line.to_string()));
                }
                ActiveField::None => {
                    entry.skel_lines.push(raw_line.to_string());
                }
            }
        } else {
            entry.skel_lines.push(raw_line.to_string());
        }
    }

    flush(
        &mut entry,
        &mut units,
        &mut metadata,
        &mut target_locale,
        &mut raw_skel,
        &mut slots,
    );

    Ok(Document {
        id: "po-doc".to_string(),
        source_format: format,
        source_locale: LocaleId::parse("en")?,
        target_locale,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: if matches!(format, SourceFormat::GettextPot) {
                "messages.pot".to_string()
            } else {
                "messages.po".to_string()
            },
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: Some(Skeleton {
            format,
            raw: raw_skel,
            encoding: "UTF-8".to_string(),
            line_ending,
            bom,
            slots,
        }),
        metadata,
    })
}

fn is_keyword_boundary(line: &str, kw: &str) -> bool {
    matches!(
        line.as_bytes().get(kw.len()),
        Some(b' ' | b'\t' | b'"') | None
    )
}

/// Emit a `Document` into GNU Gettext `.po` / `.pot`, using its lossless skeleton when present.
pub fn emit_po(doc: &Document) -> String {
    if let Some(ref skel) = doc.skeleton
        && matches!(
            skel.format,
            SourceFormat::GettextPo | SourceFormat::GettextPot
        )
    {
        return emit_po_with_skeleton(doc, skel);
    }

    // Clean standalone PO emission (when converting from another format without a PO skeleton)
    let nl = "\n";
    let mut out = String::new();
    let header = doc.metadata.get("po_header").cloned().unwrap_or_else(|| {
        let lang = doc
            .target_locale
            .as_ref()
            .map(LocaleId::canonical)
            .unwrap_or_else(|| "en".to_string());
        format!(
            "MIME-Version: 1.0\nContent-Type: text/plain; charset=UTF-8\nContent-Transfer-Encoding: 8bit\nLanguage: {lang}\n"
        )
    });
    out.push_str("msgid \"\"\nmsgstr ");
    out.push_str(&format_po_value(&header, nl));
    out.push_str("\n\n");

    let mut seen_keys: BTreeMap<(Option<String>, String), ()> = BTreeMap::new();
    for file in &doc.files {
        for unit in &file.units {
            if unit.id == "u_empty" && !unit.translate {
                continue;
            }
            let src = unit
                .segments
                .first()
                .map(|s| s.source.plain_text())
                .unwrap_or_default();
            if src.is_empty() {
                continue;
            }
            let dedup_key = (unit.context.clone(), src.clone());
            if seen_keys.contains_key(&dedup_key) {
                continue;
            }
            seen_keys.insert(dedup_key, ());

            for note in &unit.notes {
                match note.category.as_deref() {
                    Some("extracted") => out.push_str(&format!("#. {}\n", note.text)),
                    Some("reference") => out.push_str(&format!("#: {}\n", note.text)),
                    _ => out.push_str(&format!("# {}\n", note.text)),
                }
            }
            if let Some(flags) = unit.metadata.get("po_flags") {
                out.push_str(&format!("#, {flags}\n"));
            } else if unit
                .segments
                .first()
                .is_some_and(|s| s.state == SegmentState::NeedsReview)
            {
                out.push_str("#, fuzzy\n");
            }
            if let Some(ref ctx) = unit.context {
                out.push_str(&format!("msgctxt {}\n", format_po_value(ctx, nl)));
            }
            out.push_str(&format!("msgid {}\n", format_po_value(&src, nl)));
            if let Some(plural_id) = unit.metadata.get("po_msgid_plural") {
                out.push_str(&format!(
                    "msgid_plural {}\n",
                    format_po_value(plural_id, nl)
                ));
                for (i, seg) in unit.segments.iter().enumerate() {
                    let trg = seg
                        .target
                        .as_ref()
                        .map(RichText::plain_text)
                        .unwrap_or_default();
                    out.push_str(&format!("msgstr[{i}] {}\n", format_po_value(&trg, nl)));
                }
            } else {
                let trg = unit
                    .segments
                    .first()
                    .and_then(|s| s.target.as_ref())
                    .map(RichText::plain_text)
                    .unwrap_or_default();
                out.push_str(&format!("msgstr {}\n", format_po_value(&trg, nl)));
            }
            out.push('\n');
        }
    }
    out
}

fn emit_po_with_skeleton(doc: &Document, skel: &Skeleton) -> String {
    let nl = line_ending_str(skel.line_ending);
    let mut seg_map: BTreeMap<String, String> = BTreeMap::new();
    for file in &doc.files {
        for unit in &file.units {
            for seg in &unit.segments {
                let val = seg
                    .target
                    .as_ref()
                    .map(RichText::plain_text)
                    .unwrap_or_default();
                seg_map.insert(format!("{}:{}", unit.id, seg.id), val);
            }
        }
    }

    let mut rendered = skel.raw.clone();
    for slot in &skel.slots {
        let val = seg_map.get(&slot.unit_id).map(String::as_str).unwrap_or("");
        let formatted = format_po_value(val, nl);
        rendered = rendered.replace(&slot.marker, &formatted);
    }

    if skel.bom {
        format!("\u{feff}{rendered}")
    } else {
        rendered
    }
}
