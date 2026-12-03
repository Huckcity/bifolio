//! XLIFF 1.2, SDLXLIFF (Trados), and MQXLIFF (memoQ) parser and transitional-XSD-valid emitter.

use std::collections::BTreeMap;

use bifolio_core::{
    BifolioError, Document, FileUnit, InlineTag, LocaleId, MatchOrigin, Note, NoteTarget, Result,
    RichText, Segment, SegmentState, SourceFormat, TagKind, TextPart, TranslationUnit,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::util::{xml_escape_attr_safe, xml_escape_text_safe};

type SdlSegMetaMap = BTreeMap<String, (SegmentState, Option<String>, bool, Option<u8>)>;

/// Parse XLIFF 1.2, SDLXLIFF, or MQXLIFF into a unified `Document`.
pub fn parse_xliff12(text: &str, format: SourceFormat) -> Result<Document> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut saw_xliff = false;
    let mut doc_src_locale = LocaleId::parse("en")?;
    let mut doc_trg_locale: Option<LocaleId> = None;
    let mut files: Vec<FileUnit> = Vec::new();
    let mut current_file: Option<FileUnit> = None;
    let mut current_unit: Option<TranslationUnit> = None;

    let mut in_source = false;
    let mut in_seg_source = false;
    let mut in_target = false;
    let mut in_note = false;
    let mut note_buf = String::new();
    let mut note_author: Option<String> = None;

    let mut src_parts: Vec<TextPart> = Vec::new();
    let mut trg_parts: Vec<TextPart> = Vec::new();
    let mut saw_target = false;
    let mut cur_target_state: Option<String> = None;
    let mut cur_unit_approved = false;
    let mut cur_unit_locked = false;

    // For segmented SDLXLIFF / MQXLIFF (<mrk mtype="seg" mid="..."> inside seg-source / target)
    let mut seg_sources: BTreeMap<String, Vec<TextPart>> = BTreeMap::new();
    let mut seg_targets: BTreeMap<String, Vec<TextPart>> = BTreeMap::new();
    let mut active_mrk_seg_id: Option<String> = None;
    let mut sdl_seg_meta: SdlSegMetaMap = BTreeMap::new();

    let mut unit_counter = 0usize;
    let mut tag_counter = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match local.as_str() {
                    "xliff" => saw_xliff = true,
                    "file" => {
                        let mut original = "document".to_string();
                        let mut file_src = None;
                        let mut file_trg = None;
                        let mut file_meta = BTreeMap::new();
                        for attr in e.attributes().flatten() {
                            let k =
                                String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
                            let v = attr.unescape_value().unwrap_or_default().to_string();
                            match k.as_str() {
                                "original" => original = v,
                                "source-language" => {
                                    let loc = LocaleId::parse(&v)?;
                                    doc_src_locale = loc.clone();
                                    file_src = Some(loc);
                                }
                                "target-language" if !v.is_empty() => {
                                    let loc = LocaleId::parse(&v)?;
                                    doc_trg_locale = Some(loc.clone());
                                    file_trg = Some(loc);
                                }
                                "datatype" => {
                                    file_meta.insert("datatype".to_string(), v);
                                }
                                _ => {}
                            }
                        }
                        current_file = Some(FileUnit {
                            id: format!("f{}", files.len() + 1),
                            original_path: original,
                            source_locale: file_src,
                            target_locale: file_trg,
                            units: Vec::new(),
                            skeleton: None,
                            metadata: file_meta,
                        });
                    }
                    "trans-unit" => {
                        unit_counter += 1;
                        let mut id = format!("u{unit_counter}");
                        let mut key = None;
                        let mut translate = true;
                        let mut max_len = None;
                        cur_unit_approved = false;
                        cur_unit_locked = false;
                        let mut umeta = BTreeMap::new();

                        for attr in e.attributes().flatten() {
                            let k =
                                String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
                            let v = attr.unescape_value().unwrap_or_default().to_string();
                            match k.as_str() {
                                "id" => id = v,
                                "resname" => key = Some(v),
                                "translate" => translate = v != "no",
                                "approved" => cur_unit_approved = v == "yes",
                                "locked" => cur_unit_locked = v == "true" || v == "yes",
                                "maxwidth" => max_len = v.parse::<usize>().ok(),
                                "status" => {
                                    umeta.insert("mq_status".to_string(), v);
                                }
                                _ => {}
                            }
                        }
                        current_unit = Some(TranslationUnit {
                            id,
                            key,
                            context: None,
                            segments: Vec::new(),
                            notes: Vec::new(),
                            plurals: None,
                            max_length: max_len,
                            max_width_px: None,
                            translate,
                            metadata: umeta,
                        });
                        src_parts.clear();
                        trg_parts.clear();
                        seg_sources.clear();
                        seg_targets.clear();
                        sdl_seg_meta.clear();
                        saw_target = false;
                        cur_target_state = None;
                        active_mrk_seg_id = None;
                    }
                    "source" => {
                        in_source = true;
                        src_parts.clear();
                    }
                    "seg-source" => {
                        in_seg_source = true;
                    }
                    "target" => {
                        in_target = true;
                        saw_target = true;
                        trg_parts.clear();
                        cur_target_state = None;
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"state" {
                                cur_target_state =
                                    Some(attr.unescape_value().unwrap_or_default().to_string());
                            }
                        }
                    }
                    "note" => {
                        in_note = true;
                        note_buf.clear();
                        note_author = None;
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"from" {
                                note_author =
                                    Some(attr.unescape_value().unwrap_or_default().to_string());
                            }
                        }
                    }
                    "seg" => {
                        // SDLXLIFF `<sdl:seg id="1" conf="Translated" locked="true" percent="100"/>`
                        parse_sdl_seg_attrs(e, &mut sdl_seg_meta);
                    }
                    "mrk" if in_seg_source || in_target => {
                        let mut mtype = String::new();
                        let mut mid = String::new();
                        for attr in e.attributes().flatten() {
                            let k =
                                String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
                            let v = attr.unescape_value().unwrap_or_default().to_string();
                            if k == "mtype" {
                                mtype = v;
                            } else if k == "mid" {
                                mid = v;
                            }
                        }
                        if mtype == "seg" && !mid.is_empty() {
                            active_mrk_seg_id = Some(mid);
                        }
                    }
                    "g" | "bpt" | "ept" | "ph" | "it" | "bx" | "ex" | "x"
                        if in_source || in_seg_source || in_target =>
                    {
                        let tag = build_xliff12_inline_tag(e, &local, true, &mut tag_counter);
                        push_xliff12_part(
                            in_source,
                            in_seg_source,
                            in_target,
                            &active_mrk_seg_id,
                            &mut src_parts,
                            &mut trg_parts,
                            &mut seg_sources,
                            &mut seg_targets,
                            TextPart::Tag(tag),
                        );
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match local.as_str() {
                    "seg" => parse_sdl_seg_attrs(e, &mut sdl_seg_meta),
                    "target" => {
                        saw_target = true;
                        trg_parts.clear();
                    }
                    "x" | "bx" | "ex" | "ph" | "g" | "bpt" | "ept" | "it"
                        if in_source || in_seg_source || in_target =>
                    {
                        let tag = build_xliff12_inline_tag(e, &local, false, &mut tag_counter);
                        push_xliff12_part(
                            in_source,
                            in_seg_source,
                            in_target,
                            &active_mrk_seg_id,
                            &mut src_parts,
                            &mut trg_parts,
                            &mut seg_sources,
                            &mut seg_targets,
                            TextPart::Tag(tag),
                        );
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                let s = e.unescape().map_err(|err| BifolioError::FormatParse {
                    format: format!("{format:?}"),
                    message: err.to_string(),
                    line: None,
                    column: None,
                })?;
                if in_note {
                    note_buf.push_str(&s);
                } else if (in_source || in_seg_source || in_target) && !s.is_empty() {
                    push_xliff12_part(
                        in_source,
                        in_seg_source,
                        in_target,
                        &active_mrk_seg_id,
                        &mut src_parts,
                        &mut trg_parts,
                        &mut seg_sources,
                        &mut seg_targets,
                        TextPart::Text(s.to_string()),
                    );
                }
            }
            Ok(Event::CData(e)) => {
                let s = String::from_utf8_lossy(e.as_ref()).to_string();
                if in_note {
                    note_buf.push_str(&s);
                } else if (in_source || in_seg_source || in_target) && !s.is_empty() {
                    push_xliff12_part(
                        in_source,
                        in_seg_source,
                        in_target,
                        &active_mrk_seg_id,
                        &mut src_parts,
                        &mut trg_parts,
                        &mut seg_sources,
                        &mut seg_targets,
                        TextPart::Text(s),
                    );
                }
            }
            Ok(Event::End(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match local.as_str() {
                    "source" => in_source = false,
                    "seg-source" => {
                        in_seg_source = false;
                        active_mrk_seg_id = None;
                    }
                    "target" => {
                        in_target = false;
                        active_mrk_seg_id = None;
                    }
                    "mrk" if in_seg_source || in_target => {
                        active_mrk_seg_id = None;
                    }
                    "g" if in_source || in_seg_source || in_target => {
                        tag_counter += 1;
                        let close_tag = InlineTag {
                            id: format!("g_end_{tag_counter}"),
                            kind: TagKind::Close,
                            name: Some("g".to_string()),
                            original_data: None,
                            equiv_text: None,
                            disp: None,
                            can_copy: true,
                            can_delete: true,
                            can_reorder: true,
                            paired_id: None,
                            position: None,
                        };
                        push_xliff12_part(
                            in_source,
                            in_seg_source,
                            in_target,
                            &active_mrk_seg_id,
                            &mut src_parts,
                            &mut trg_parts,
                            &mut seg_sources,
                            &mut seg_targets,
                            TextPart::Tag(close_tag),
                        );
                    }
                    "note" => {
                        in_note = false;
                        if let Some(ref mut u) = current_unit {
                            u.notes.push(Note {
                                id: None,
                                applies_to: Some(NoteTarget::Unit),
                                category: None,
                                priority: None,
                                author: note_author.take(),
                                text: std::mem::take(&mut note_buf),
                            });
                        }
                    }
                    "trans-unit" => {
                        if let Some(mut unit) = current_unit.take() {
                            if !seg_sources.is_empty() {
                                // Segmented SDLXLIFF / XLIFF 1.2 with <seg-source><mrk mtype="seg">
                                for (mid, sp) in std::mem::take(&mut seg_sources) {
                                    let tp =
                                        seg_targets.remove(&mid).map(|parts| RichText { parts });
                                    let (state, sub_state, locked, score) =
                                        sdl_seg_meta.get(&mid).cloned().unwrap_or_else(|| {
                                            let st = if tp.as_ref().is_some_and(|t| !t.is_empty()) {
                                                SegmentState::Translated
                                            } else {
                                                SegmentState::Initial
                                            };
                                            (st, None, cur_unit_locked, None)
                                        });
                                    unit.segments.push(Segment {
                                        id: mid,
                                        unit_id: Some(unit.id.clone()),
                                        source: RichText { parts: sp },
                                        target: tp,
                                        state,
                                        sub_state,
                                        locked,
                                        approved: cur_unit_approved
                                            || matches!(
                                                state,
                                                SegmentState::Reviewed
                                                    | SegmentState::Final
                                                    | SegmentState::SignedOff
                                            ),
                                        match_origin: score.map(|_| MatchOrigin::Tm),
                                        match_score: score,
                                        notes: Vec::new(),
                                        metadata: BTreeMap::new(),
                                    });
                                }
                            } else {
                                let target = if saw_target {
                                    Some(RichText {
                                        parts: std::mem::take(&mut trg_parts),
                                    })
                                } else {
                                    None
                                };
                                let state = map_xliff12_state(
                                    cur_target_state.as_deref(),
                                    unit.metadata.get("mq_status").map(String::as_str),
                                    cur_unit_approved,
                                    target.as_ref().is_some_and(|t| !t.is_empty()),
                                );
                                unit.segments.push(Segment {
                                    id: "s1".to_string(),
                                    unit_id: Some(unit.id.clone()),
                                    source: RichText {
                                        parts: std::mem::take(&mut src_parts),
                                    },
                                    target,
                                    state,
                                    sub_state: cur_target_state.take(),
                                    locked: cur_unit_locked,
                                    approved: cur_unit_approved,
                                    match_origin: None,
                                    match_score: None,
                                    notes: Vec::new(),
                                    metadata: BTreeMap::new(),
                                });
                            }
                            if let Some(ref mut file) = current_file {
                                file.units.push(unit);
                            }
                        }
                    }
                    "file" => {
                        if let Some(file) = current_file.take() {
                            files.push(file);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(BifolioError::FormatParse {
                    format: format!("{format:?}"),
                    message: format!("XML parse error: {e}"),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
    }

    if !saw_xliff {
        return Err(BifolioError::FormatParse {
            format: format!("{format:?}"),
            message: "missing <xliff> root element".to_string(),
            line: Some(1),
            column: Some(1),
        });
    }

    Ok(Document {
        id: "xliff12-doc".to_string(),
        source_format: format,
        source_locale: doc_src_locale,
        target_locale: doc_trg_locale,
        files,
        skeleton: None,
        metadata: BTreeMap::new(),
    })
}

fn parse_sdl_seg_attrs(e: &BytesStart<'_>, out: &mut SdlSegMetaMap) {
    let mut id = None;
    let mut conf = None;
    let mut locked = false;
    let mut percent = None;
    for attr in e.attributes().flatten() {
        let k = String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
        let v = attr.unescape_value().unwrap_or_default().to_string();
        match k.as_str() {
            "id" => id = Some(v),
            "conf" => conf = Some(v),
            "locked" => locked = v == "true",
            "percent" => percent = v.parse::<u8>().ok(),
            _ => {}
        }
    }
    if let Some(seg_id) = id {
        let state = match conf.as_deref() {
            Some("Translated") => SegmentState::Translated,
            Some("ApprovedTranslation") => SegmentState::Reviewed,
            Some("ApprovedSignOff") => SegmentState::SignedOff,
            Some("RejectedTranslation" | "RejectedSignOff") => SegmentState::NeedsReview,
            Some("Draft") => SegmentState::NeedsTranslation,
            _ => SegmentState::Initial,
        };
        let sub_state = conf.map(|c| format!("sdl:{c}"));
        out.insert(seg_id, (state, sub_state, locked, percent));
    }
}

fn map_xliff12_state(
    xlf_state: Option<&str>,
    mq_status: Option<&str>,
    approved: bool,
    has_target: bool,
) -> SegmentState {
    if let Some(st) = xlf_state {
        return match st {
            "new" | "needs-translation" | "needs-l10n" => SegmentState::NeedsTranslation,
            "translated" => SegmentState::Translated,
            "needs-review-translation" | "needs-review-l10n" | "needs-review-adaptation" => {
                SegmentState::NeedsReview
            }
            "final" => SegmentState::Final,
            "signed-off" => SegmentState::SignedOff,
            _ if has_target => SegmentState::Translated,
            _ => SegmentState::Initial,
        };
    }
    if let Some(mq) = mq_status {
        return match mq {
            "ManuallyConfirmed" | "Confirmed" => SegmentState::Reviewed,
            "Proofread" => SegmentState::SignedOff,
            "Edited" | "PreTranslated" => SegmentState::Translated,
            _ => SegmentState::Initial,
        };
    }
    if approved {
        SegmentState::Reviewed
    } else if has_target {
        SegmentState::Translated
    } else {
        SegmentState::Initial
    }
}

fn build_xliff12_inline_tag(
    e: &BytesStart<'_>,
    local: &str,
    is_start: bool,
    tag_counter: &mut usize,
) -> InlineTag {
    let mut id = None;
    let mut ctype = None;
    let mut equiv = None;
    for attr in e.attributes().flatten() {
        let k = String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
        let v = attr.unescape_value().unwrap_or_default().to_string();
        match k.as_str() {
            "id" => id = Some(v),
            "ctype" => ctype = Some(v),
            "equiv-text" => equiv = Some(v),
            _ => {}
        }
    }
    *tag_counter += 1;
    let id_str = id.unwrap_or_else(|| format!("{tag_counter}"));
    let kind = match local {
        "g" if is_start => TagKind::Open,
        "bpt" | "bx" => TagKind::Open,
        "ept" | "ex" => TagKind::Close,
        _ => TagKind::Placeholder,
    };
    InlineTag {
        id: id_str.clone(),
        kind,
        name: ctype.or_else(|| Some(local.to_string())),
        original_data: None,
        equiv_text: equiv,
        disp: None,
        can_copy: true,
        can_delete: true,
        can_reorder: true,
        paired_id: if matches!(local, "g" | "bpt" | "ept" | "bx" | "ex") {
            Some(id_str)
        } else {
            None
        },
        position: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_xliff12_part(
    in_source: bool,
    in_seg_source: bool,
    in_target: bool,
    active_mrk: &Option<String>,
    src_parts: &mut Vec<TextPart>,
    trg_parts: &mut Vec<TextPart>,
    seg_sources: &mut BTreeMap<String, Vec<TextPart>>,
    seg_targets: &mut BTreeMap<String, Vec<TextPart>>,
    part: TextPart,
) {
    let dest = if in_seg_source {
        if let Some(mid) = active_mrk {
            seg_sources.entry(mid.clone()).or_default()
        } else {
            return;
        }
    } else if in_target {
        if let Some(mid) = active_mrk {
            seg_targets.entry(mid.clone()).or_default()
        } else {
            trg_parts
        }
    } else if in_source {
        src_parts
    } else {
        return;
    };

    if let TextPart::Text(ref s) = part
        && let Some(TextPart::Text(last)) = dest.last_mut()
    {
        last.push_str(s);
        return;
    }
    dest.push(part);
}

fn render_xliff12_rich_text(rt: &RichText) -> String {
    let mut out = String::new();
    let mut open_g_depth = 0usize;
    let mut idx = 0usize;
    for part in &rt.parts {
        match part {
            TextPart::Text(t) => out.push_str(&xml_escape_text_safe(t)),
            TextPart::Tag(tag) => {
                idx += 1;
                let id = if tag.id.is_empty() {
                    format!("{idx}")
                } else {
                    tag.id.clone()
                };
                match tag.kind {
                    TagKind::Open => {
                        if tag.name.as_deref() == Some("g") {
                            open_g_depth += 1;
                            out.push_str(&format!("<g id=\"{}\">", xml_escape_attr_safe(&id)));
                        } else {
                            out.push_str(&format!("<bx id=\"{}\"/>", xml_escape_attr_safe(&id)));
                        }
                    }
                    TagKind::Close => {
                        if tag.name.as_deref() == Some("g") && open_g_depth > 0 {
                            open_g_depth -= 1;
                            out.push_str("</g>");
                        } else {
                            out.push_str(&format!("<ex id=\"{}\"/>", xml_escape_attr_safe(&id)));
                        }
                    }
                    TagKind::Placeholder | TagKind::Paired => {
                        out.push_str(&format!("<x id=\"{}\"/>", xml_escape_attr_safe(&id)));
                    }
                }
            }
        }
    }
    while open_g_depth > 0 {
        out.push_str("</g>");
        open_g_depth -= 1;
    }
    out
}

/// Emit a transitional-XSD-valid OASIS XLIFF 1.2 document.
pub fn emit_xliff12(doc: &Document) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<xliff xmlns=\"urn:oasis:names:tc:xliff:document:1.2\" version=\"1.2\">\n");
    for file in &doc.files {
        let src_lang = file
            .source_locale
            .as_ref()
            .unwrap_or(&doc.source_locale)
            .canonical();
        let trg_lang = file
            .target_locale
            .as_ref()
            .or(doc.target_locale.as_ref())
            .map(LocaleId::canonical);
        let datatype = file
            .metadata
            .get("datatype")
            .map(String::as_str)
            .unwrap_or("plaintext");

        out.push_str(&format!(
            "  <file original=\"{}\" source-language=\"{}\" datatype=\"{}\"",
            xml_escape_attr_safe(&file.original_path),
            xml_escape_attr_safe(&src_lang),
            xml_escape_attr_safe(datatype)
        ));
        if let Some(ref tl) = trg_lang {
            out.push_str(&format!(
                " target-language=\"{}\"",
                xml_escape_attr_safe(tl)
            ));
        }
        out.push_str(">\n    <body>\n");

        for unit in &file.units {
            out.push_str(&format!(
                "      <trans-unit id=\"{}\"",
                xml_escape_attr_safe(&unit.id)
            ));
            if let Some(ref key) = unit.key {
                out.push_str(&format!(" resname=\"{}\"", xml_escape_attr_safe(key)));
            }
            if !unit.translate {
                out.push_str(" translate=\"no\"");
            }
            out.push_str(">\n");

            if unit.segments.len() <= 1 {
                let src_xml = unit
                    .segments
                    .first()
                    .map(|s| render_xliff12_rich_text(&s.source))
                    .unwrap_or_default();
                out.push_str(&format!("        <source>{src_xml}</source>\n"));
                if let Some(seg) = unit.segments.first()
                    && let Some(ref trg) = seg.target
                {
                    out.push_str(&format!(
                        "        <target>{}</target>\n",
                        render_xliff12_rich_text(trg)
                    ));
                }
            } else {
                // Multi-segment unit: emit <source>, <seg-source>, and <target> with <mrk mtype="seg">
                let joined_src: String = unit
                    .segments
                    .iter()
                    .map(|s| render_xliff12_rich_text(&s.source))
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push_str(&format!("        <source>{joined_src}</source>\n"));
                out.push_str("        <seg-source>");
                for (i, seg) in unit.segments.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    out.push_str(&format!(
                        "<mrk mtype=\"seg\" mid=\"{}\">{}</mrk>",
                        xml_escape_attr_safe(&seg.id),
                        render_xliff12_rich_text(&seg.source)
                    ));
                }
                out.push_str("</seg-source>\n");

                if unit.segments.iter().any(|s| s.target.is_some()) {
                    out.push_str("        <target>");
                    for (i, seg) in unit.segments.iter().enumerate() {
                        if i > 0 {
                            out.push(' ');
                        }
                        let t_xml = seg
                            .target
                            .as_ref()
                            .map(render_xliff12_rich_text)
                            .unwrap_or_default();
                        out.push_str(&format!(
                            "<mrk mtype=\"seg\" mid=\"{}\">{t_xml}</mrk>",
                            xml_escape_attr_safe(&seg.id)
                        ));
                    }
                    out.push_str("</target>\n");
                }
            }

            for note in &unit.notes {
                out.push_str("        <note");
                if let Some(ref author) = note.author {
                    out.push_str(&format!(" from=\"{}\"", xml_escape_attr_safe(author)));
                }
                out.push_str(&format!(">{}</note>\n", xml_escape_text_safe(&note.text)));
            }
            out.push_str("      </trans-unit>\n");
        }
        out.push_str("    </body>\n  </file>\n");
    }
    out.push_str("</xliff>\n");
    out
}
