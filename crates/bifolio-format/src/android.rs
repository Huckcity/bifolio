//! Lossless skeleton-preserving Android `strings.xml` codec.
//!
//! Supports `<resources>`, `<string>`, `<plurals>` (`<item quantity="...">`), `<string-array>`,
//! inline markup (`<b>`, `<i>`, `<a>`, `<br/>`, `<xliff:g>`, etc.), CDATA sections, XML comments,
//! namespaces, and Android attributes (`translatable`, `formatted`).

use std::collections::BTreeMap;

use bifolio_core::{
    BifolioError, Document, FileUnit, InlineTag, LocaleId, PluralCategory, PluralForms, Result,
    RichText, Segment, SegmentState, Skeleton, SkeletonSlot, SourceFormat, TagKind, TextPart,
    TranslationUnit,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::util::{detect_line_ending, xml_escape_attr_safe, xml_escape_text_safe};

fn parse_android_quantity(q: &str) -> PluralCategory {
    match q.trim().to_ascii_lowercase().as_str() {
        "zero" => PluralCategory::Zero,
        "one" => PluralCategory::One,
        "two" => PluralCategory::Two,
        "few" => PluralCategory::Few,
        "many" => PluralCategory::Many,
        _ => PluralCategory::Other,
    }
}

fn format_android_quantity(c: PluralCategory) -> &'static str {
    match c {
        PluralCategory::Zero => "zero",
        PluralCategory::One => "one",
        PluralCategory::Two => "two",
        PluralCategory::Few => "few",
        PluralCategory::Many => "many",
        PluralCategory::Other => "other",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ContainerKind {
    None,
    String {
        uid: String,
        key: String,
        translate: bool,
    },
    Plurals {
        uid: String,
        key: String,
        translate: bool,
        segments: Vec<Segment>,
        source_forms: BTreeMap<PluralCategory, RichText>,
    },
    StringArray {
        uid: String,
        key: String,
        translate: bool,
        segments: Vec<Segment>,
    },
}

/// Parse an Android `strings.xml` resource file into a lossless skeleton-backed `Document`.
pub fn parse_android_xml(text: &str) -> Result<Document> {
    let bom = text.starts_with('\u{feff}');
    let after_first = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Strip any additional leading BOMs before passing to `quick_xml::Reader::from_str`
    // (which strips a leading UTF-8 BOM internally without advancing `buffer_position()`),
    // preserving them verbatim in `raw_skel` for lossless round-trips.
    let body = after_first.trim_start_matches('\u{feff}');
    let extra_boms = &after_first[..after_first.len() - body.len()];
    let line_ending = detect_line_ending(body);

    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);

    let mut units: Vec<TranslationUnit> = Vec::new();
    let mut raw_skel = String::with_capacity(after_first.len());
    raw_skel.push_str(extra_boms);
    let mut slots: Vec<SkeletonSlot> = Vec::new();

    let mut container = ContainerKind::None;
    let mut in_item = false;
    let mut cur_item_qty: Option<String> = None;
    let mut cur_parts: Vec<TextPart> = Vec::new();
    let mut inner_depth: usize = 0;
    let mut tag_counter: usize = 0;
    let mut last_pos: usize = 0;
    let mut saw_resources = false;

    loop {
        let ev = reader.read_event();
        let cur_pos = (reader.buffer_position() as usize).min(body.len());
        let slice_span = |start: usize, end: usize| -> Result<&str> {
            body.get(start..end)
                .ok_or_else(|| BifolioError::FormatParse {
                    format: "android_xml".to_string(),
                    message: format!("invalid UTF-8 slice boundary {start}..{end}"),
                    line: None,
                    column: None,
                })
        };

        match ev {
            Ok(Event::Start(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                let raw_slice = slice_span(last_pos, cur_pos)?;

                if in_item || matches!(container, ContainerKind::String { .. }) {
                    // Inline child tag inside <string> or <item> (e.g., <xliff:g>, <b>, <i>, <a>)
                    inner_depth += 1;
                    tag_counter += 1;
                    let qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    cur_parts.push(TextPart::Tag(InlineTag {
                        id: format!("t{tag_counter}"),
                        kind: TagKind::Open,
                        name: Some(qname),
                        original_data: Some(raw_slice.to_string()),
                        equiv_text: None,
                        disp: None,
                        can_copy: true,
                        can_delete: true,
                        can_reorder: true,
                        paired_id: None,
                        position: None,
                    }));
                } else {
                    raw_skel.push_str(raw_slice);
                    match local.as_str() {
                        "resources" => saw_resources = true,
                        "string" => {
                            if let Some((name, translate)) = extract_android_attrs(e) {
                                let uid = format!("u{}", units.len() + 1);
                                cur_parts.clear();
                                inner_depth = 0;
                                container = ContainerKind::String {
                                    uid,
                                    key: name,
                                    translate,
                                };
                            }
                        }
                        "plurals" => {
                            if let Some((name, translate)) = extract_android_attrs(e) {
                                let uid = format!("u{}", units.len() + 1);
                                container = ContainerKind::Plurals {
                                    uid,
                                    key: name,
                                    translate,
                                    segments: Vec::new(),
                                    source_forms: BTreeMap::new(),
                                };
                            }
                        }
                        "string-array" => {
                            if let Some((name, translate)) = extract_android_attrs(e) {
                                let uid = format!("u{}", units.len() + 1);
                                container = ContainerKind::StringArray {
                                    uid,
                                    key: name,
                                    translate,
                                    segments: Vec::new(),
                                };
                            }
                        }
                        "item"
                            if matches!(
                                container,
                                ContainerKind::Plurals { .. } | ContainerKind::StringArray { .. }
                            ) =>
                        {
                            in_item = true;
                            cur_parts.clear();
                            inner_depth = 0;
                            cur_item_qty = None;
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"quantity" {
                                    cur_item_qty =
                                        Some(attr.unescape_value().unwrap_or_default().to_string());
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                let raw_slice = slice_span(last_pos, cur_pos)?;

                if in_item || matches!(container, ContainerKind::String { .. }) {
                    tag_counter += 1;
                    let qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    cur_parts.push(TextPart::Tag(InlineTag {
                        id: format!("t{tag_counter}"),
                        kind: TagKind::Placeholder,
                        name: Some(qname),
                        original_data: Some(raw_slice.to_string()),
                        equiv_text: None,
                        disp: None,
                        can_copy: true,
                        can_delete: true,
                        can_reorder: true,
                        paired_id: None,
                        position: None,
                    }));
                } else {
                    match local.as_str() {
                        "resources" => {
                            saw_resources = true;
                            raw_skel.push_str(raw_slice);
                        }
                        "string" => {
                            // Self-closing empty <string name="foo"/>
                            if let Some((name, translate)) = extract_android_attrs(e) {
                                let uid = format!("u{}", units.len() + 1);
                                let seg_id = "s1".to_string();
                                let marker = format!("__BIFOLIO_AND_SLOT_{uid}_{seg_id}__");
                                // Convert `<string .../>` into `<string ...>MARKER</string>` in skeleton
                                let open_prefix =
                                    raw_slice.trim_end().strip_suffix("/>").unwrap_or(raw_slice);
                                raw_skel.push_str(open_prefix);
                                raw_skel.push('>');
                                raw_skel.push_str(&marker);
                                raw_skel.push_str("</string>");
                                slots.push(SkeletonSlot {
                                    marker,
                                    unit_id: format!("{uid}:{seg_id}"),
                                    plural_category: None,
                                });
                                units.push(TranslationUnit {
                                    id: uid.clone(),
                                    key: Some(name),
                                    context: None,
                                    segments: vec![Segment {
                                        id: seg_id,
                                        unit_id: Some(uid),
                                        source: RichText::empty(),
                                        target: None,
                                        state: SegmentState::Initial,
                                        sub_state: None,
                                        locked: !translate,
                                        approved: false,
                                        match_origin: None,
                                        match_score: None,
                                        notes: Vec::new(),
                                        metadata: BTreeMap::new(),
                                    }],
                                    notes: Vec::new(),
                                    plurals: None,
                                    max_length: None,
                                    max_width_px: None,
                                    translate,
                                    metadata: BTreeMap::new(),
                                });
                            } else {
                                raw_skel.push_str(raw_slice);
                            }
                        }
                        "item"
                            if matches!(
                                container,
                                ContainerKind::Plurals { .. } | ContainerKind::StringArray { .. }
                            ) =>
                        {
                            // Self-closing empty <item .../>
                            let mut qty: Option<String> = None;
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"quantity" {
                                    qty =
                                        Some(attr.unescape_value().unwrap_or_default().to_string());
                                }
                            }
                            let open_prefix =
                                raw_slice.trim_end().strip_suffix("/>").unwrap_or(raw_slice);
                            let (uid, seg_id, pcat) =
                                push_item_segment(&mut container, qty, RichText::empty());
                            let marker = format!("__BIFOLIO_AND_SLOT_{uid}_{seg_id}__");
                            raw_skel.push_str(open_prefix);
                            raw_skel.push('>');
                            raw_skel.push_str(&marker);
                            raw_skel.push_str("</item>");
                            slots.push(SkeletonSlot {
                                marker,
                                unit_id: format!("{uid}:{seg_id}"),
                                plural_category: pcat,
                            });
                        }
                        _ => raw_skel.push_str(raw_slice),
                    }
                }
            }
            Ok(Event::Text(ref e)) => {
                let raw_slice = slice_span(last_pos, cur_pos)?;
                if in_item || matches!(container, ContainerKind::String { .. }) {
                    let s = e.unescape().map_err(|err| BifolioError::FormatParse {
                        format: "android_xml".to_string(),
                        message: err.to_string(),
                        line: None,
                        column: None,
                    })?;
                    push_text_part(&mut cur_parts, &s);
                } else {
                    raw_skel.push_str(raw_slice);
                }
            }
            Ok(Event::CData(ref e)) => {
                let raw_slice = slice_span(last_pos, cur_pos)?;
                if in_item || matches!(container, ContainerKind::String { .. }) {
                    let s = String::from_utf8_lossy(e.as_ref());
                    push_text_part(&mut cur_parts, &s);
                } else {
                    raw_skel.push_str(raw_slice);
                }
            }
            Ok(Event::Comment(_)) => {
                let raw_slice = slice_span(last_pos, cur_pos)?;
                if in_item || matches!(container, ContainerKind::String { .. }) {
                    tag_counter += 1;
                    cur_parts.push(TextPart::Tag(InlineTag {
                        id: format!("c{tag_counter}"),
                        kind: TagKind::Placeholder,
                        name: Some("#comment".to_string()),
                        original_data: Some(raw_slice.to_string()),
                        equiv_text: None,
                        disp: None,
                        can_copy: true,
                        can_delete: true,
                        can_reorder: true,
                        paired_id: None,
                        position: None,
                    }));
                } else {
                    raw_skel.push_str(raw_slice);
                }
            }
            Ok(Event::End(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                let raw_slice = slice_span(last_pos, cur_pos)?;

                if inner_depth > 0 {
                    inner_depth -= 1;
                    tag_counter += 1;
                    let qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
                    cur_parts.push(TextPart::Tag(InlineTag {
                        id: format!("t{tag_counter}"),
                        kind: TagKind::Close,
                        name: Some(qname),
                        original_data: Some(raw_slice.to_string()),
                        equiv_text: None,
                        disp: None,
                        can_copy: true,
                        can_delete: true,
                        can_reorder: true,
                        paired_id: None,
                        position: None,
                    }));
                } else if in_item && local == "item" {
                    in_item = false;
                    let rt = RichText {
                        parts: std::mem::take(&mut cur_parts),
                    };
                    let (uid, seg_id, pcat) =
                        push_item_segment(&mut container, cur_item_qty.take(), rt);
                    let marker = format!("__BIFOLIO_AND_SLOT_{uid}_{seg_id}__");
                    slots.push(SkeletonSlot {
                        marker: marker.clone(),
                        unit_id: format!("{uid}:{seg_id}"),
                        plural_category: pcat,
                    });
                    raw_skel.push_str(&marker);
                    raw_skel.push_str(raw_slice);
                } else if local == "string" && matches!(container, ContainerKind::String { .. }) {
                    if let ContainerKind::String {
                        uid,
                        key,
                        translate,
                    } = std::mem::replace(&mut container, ContainerKind::None)
                    {
                        let seg_id = "s1".to_string();
                        let marker = format!("__BIFOLIO_AND_SLOT_{uid}_{seg_id}__");
                        slots.push(SkeletonSlot {
                            marker: marker.clone(),
                            unit_id: format!("{uid}:{seg_id}"),
                            plural_category: None,
                        });
                        raw_skel.push_str(&marker);
                        raw_skel.push_str(raw_slice);
                        let rt = RichText {
                            parts: std::mem::take(&mut cur_parts),
                        };
                        units.push(TranslationUnit {
                            id: uid.clone(),
                            key: Some(key),
                            context: None,
                            segments: vec![Segment {
                                id: seg_id,
                                unit_id: Some(uid),
                                source: rt,
                                target: None,
                                state: SegmentState::Initial,
                                sub_state: None,
                                locked: !translate,
                                approved: false,
                                match_origin: None,
                                match_score: None,
                                notes: Vec::new(),
                                metadata: BTreeMap::new(),
                            }],
                            notes: Vec::new(),
                            plurals: None,
                            max_length: None,
                            max_width_px: None,
                            translate,
                            metadata: BTreeMap::new(),
                        });
                    }
                } else if local == "plurals" && matches!(container, ContainerKind::Plurals { .. }) {
                    raw_skel.push_str(raw_slice);
                    if let ContainerKind::Plurals {
                        uid,
                        key,
                        translate,
                        segments,
                        source_forms,
                    } = std::mem::replace(&mut container, ContainerKind::None)
                    {
                        let mut meta = BTreeMap::new();
                        meta.insert("android_kind".to_string(), "plurals".to_string());
                        units.push(TranslationUnit {
                            id: uid,
                            key: Some(key),
                            context: None,
                            segments,
                            notes: Vec::new(),
                            plurals: Some(PluralForms {
                                variable: None,
                                source_forms,
                                target_forms: BTreeMap::new(),
                            }),
                            max_length: None,
                            max_width_px: None,
                            translate,
                            metadata: meta,
                        });
                    }
                } else if local == "string-array"
                    && matches!(container, ContainerKind::StringArray { .. })
                {
                    raw_skel.push_str(raw_slice);
                    if let ContainerKind::StringArray {
                        uid,
                        key,
                        translate,
                        segments,
                    } = std::mem::replace(&mut container, ContainerKind::None)
                    {
                        let mut meta = BTreeMap::new();
                        meta.insert("android_kind".to_string(), "string-array".to_string());
                        units.push(TranslationUnit {
                            id: uid,
                            key: Some(key),
                            context: None,
                            segments,
                            notes: Vec::new(),
                            plurals: None,
                            max_length: None,
                            max_width_px: None,
                            translate,
                            metadata: meta,
                        });
                    }
                } else {
                    raw_skel.push_str(raw_slice);
                }
            }
            Ok(Event::Eof) => {
                if let Some(tail) = body.get(last_pos..) {
                    raw_skel.push_str(tail);
                }
                break;
            }
            Ok(_) => {
                raw_skel.push_str(slice_span(last_pos, cur_pos)?);
            }
            Err(e) => {
                return Err(BifolioError::FormatParse {
                    format: "android_xml".to_string(),
                    message: e.to_string(),
                    line: None,
                    column: None,
                });
            }
        }
        last_pos = cur_pos;
    }

    if !saw_resources {
        return Err(BifolioError::FormatParse {
            format: "android_xml".to_string(),
            message: "missing <resources> root element".to_string(),
            line: Some(1),
            column: Some(1),
        });
    }

    Ok(Document {
        id: "android-xml-doc".to_string(),
        source_format: SourceFormat::AndroidXml,
        source_locale: LocaleId::parse("en")?,
        target_locale: None,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "strings.xml".to_string(),
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: Some(Skeleton {
            format: SourceFormat::AndroidXml,
            raw: raw_skel,
            encoding: "UTF-8".to_string(),
            line_ending,
            bom,
            slots,
        }),
        metadata: BTreeMap::new(),
    })
}

fn extract_android_attrs(e: &BytesStart<'_>) -> Option<(String, bool)> {
    let mut name: Option<String> = None;
    let mut translate = true;
    for attr in e.attributes().flatten() {
        let k = String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
        let v = attr.unescape_value().unwrap_or_default().to_string();
        if k == "name" {
            name = Some(v);
        } else if k == "translatable" && v.eq_ignore_ascii_case("false") {
            translate = false;
        }
    }
    name.map(|n| (n, translate))
}

fn push_item_segment(
    container: &mut ContainerKind,
    qty: Option<String>,
    rt: RichText,
) -> (String, String, Option<PluralCategory>) {
    match container {
        ContainerKind::Plurals {
            uid,
            translate,
            segments,
            source_forms,
            ..
        } => {
            let seg_id = format!("s{}", segments.len() + 1);
            let q = qty.unwrap_or_else(|| "other".to_string());
            let pcat = parse_android_quantity(&q);
            source_forms.insert(pcat, rt.clone());
            let mut seg_meta = BTreeMap::new();
            seg_meta.insert("android_quantity".to_string(), q);
            segments.push(Segment {
                id: seg_id.clone(),
                unit_id: Some(uid.clone()),
                source: rt,
                target: None,
                state: SegmentState::Initial,
                sub_state: None,
                locked: !*translate,
                approved: false,
                match_origin: None,
                match_score: None,
                notes: Vec::new(),
                metadata: seg_meta,
            });
            (uid.clone(), seg_id, Some(pcat))
        }
        ContainerKind::StringArray {
            uid,
            translate,
            segments,
            ..
        } => {
            let seg_id = format!("s{}", segments.len() + 1);
            segments.push(Segment {
                id: seg_id.clone(),
                unit_id: Some(uid.clone()),
                source: rt,
                target: None,
                state: SegmentState::Initial,
                sub_state: None,
                locked: !*translate,
                approved: false,
                match_origin: None,
                match_score: None,
                notes: Vec::new(),
                metadata: BTreeMap::new(),
            });
            (uid.clone(), seg_id, None)
        }
        _ => (String::new(), String::new(), None),
    }
}

fn push_text_part(parts: &mut Vec<TextPart>, s: &str) {
    if let Some(TextPart::Text(last)) = parts.last_mut() {
        last.push_str(s);
    } else {
        parts.push(TextPart::Text(s.to_string()));
    }
}

fn render_android_rich_text(rt: &RichText) -> String {
    let mut out = String::new();
    for part in &rt.parts {
        match part {
            TextPart::Text(t) => out.push_str(&xml_escape_text_safe(t)),
            TextPart::Tag(tag) => {
                if let Some(ref raw) = tag.original_data {
                    out.push_str(raw);
                } else if let Some(ref eq) = tag.equiv_text {
                    out.push_str(&xml_escape_text_safe(eq));
                }
            }
        }
    }
    out
}

/// Emit a `Document` as Android `strings.xml`, using its lossless skeleton when available.
pub fn emit_android_xml(doc: &Document) -> String {
    if let Some(ref skel) = doc.skeleton
        && skel.format == SourceFormat::AndroidXml
    {
        return emit_android_with_skeleton(doc, skel);
    }

    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n");
    for file in &doc.files {
        for unit in &file.units {
            let key = unit.key.as_deref().unwrap_or(&unit.id);
            let kind = unit.metadata.get("android_kind").map(String::as_str);
            let translatable_attr = if unit.translate {
                ""
            } else {
                " translatable=\"false\""
            };

            if kind == Some("plurals") || unit.plurals.is_some() {
                out.push_str(&format!(
                    "    <plurals name=\"{}\"{}>\n",
                    xml_escape_attr_safe(key),
                    translatable_attr
                ));
                if !unit.segments.is_empty() {
                    for seg in &unit.segments {
                        let qty = seg
                            .metadata
                            .get("android_quantity")
                            .map(String::as_str)
                            .unwrap_or("other");
                        let rt = seg
                            .target
                            .as_ref()
                            .filter(|t| !t.is_empty())
                            .unwrap_or(&seg.source);
                        out.push_str(&format!(
                            "        <item quantity=\"{}\">{}</item>\n",
                            xml_escape_attr_safe(qty),
                            render_android_rich_text(rt)
                        ));
                    }
                } else if let Some(ref p) = unit.plurals {
                    let forms = if !p.target_forms.is_empty() {
                        &p.target_forms
                    } else {
                        &p.source_forms
                    };
                    for (&cat, rt) in forms {
                        out.push_str(&format!(
                            "        <item quantity=\"{}\">{}</item>\n",
                            format_android_quantity(cat),
                            render_android_rich_text(rt)
                        ));
                    }
                }
                out.push_str("    </plurals>\n");
            } else if kind == Some("string-array") {
                out.push_str(&format!(
                    "    <string-array name=\"{}\"{}>\n",
                    xml_escape_attr_safe(key),
                    translatable_attr
                ));
                for seg in &unit.segments {
                    let rt = seg
                        .target
                        .as_ref()
                        .filter(|t| !t.is_empty())
                        .unwrap_or(&seg.source);
                    out.push_str(&format!(
                        "        <item>{}</item>\n",
                        render_android_rich_text(rt)
                    ));
                }
                out.push_str("    </string-array>\n");
            } else {
                let rt = unit.segments.first().map(|s| {
                    s.target
                        .as_ref()
                        .filter(|t| !t.is_empty())
                        .unwrap_or(&s.source)
                });
                let rendered = rt.map(render_android_rich_text).unwrap_or_default();
                out.push_str(&format!(
                    "    <string name=\"{}\"{}>{}</string>\n",
                    xml_escape_attr_safe(key),
                    translatable_attr,
                    rendered
                ));
            }
        }
    }
    out.push_str("</resources>\n");
    out
}

fn emit_android_with_skeleton(doc: &Document, skel: &Skeleton) -> String {
    let mut seg_map: BTreeMap<String, String> = BTreeMap::new();
    for file in &doc.files {
        for unit in &file.units {
            for seg in &unit.segments {
                let rt = seg
                    .target
                    .as_ref()
                    .filter(|t| !t.is_empty())
                    .unwrap_or(&seg.source);
                seg_map.insert(
                    format!("{}:{}", unit.id, seg.id),
                    render_android_rich_text(rt),
                );
            }
        }
    }

    let mut rendered = skel.raw.clone();
    for slot in &skel.slots {
        if let Some(val) = seg_map.get(&slot.unit_id) {
            rendered = rendered.replace(&slot.marker, val);
        }
    }
    if skel.bom {
        format!("\u{feff}{rendered}")
    } else {
        rendered
    }
}
