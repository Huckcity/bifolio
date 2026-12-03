//! TMX 1.4b (Translation Memory eXchange) parser and DTD-valid emitter.

use std::collections::BTreeMap;

use bifolio_core::{
    BifolioError, Document, FileUnit, InlineTag, LocaleId, MatchOrigin, Result, RichText, Segment,
    SegmentState, SourceFormat, TagKind, TextPart, TmUnit, TranslationUnit,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::util::{xml_escape_attr_safe, xml_escape_text_safe};

/// Parse a TMX 1.4b document directly into `Vec<TmUnit>` for `bifolio-tm` and `bifolio tm-import`.
pub fn parse_tmx_units(text: &str) -> Result<Vec<TmUnit>> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);

    let mut saw_tmx = false;
    let mut default_src = LocaleId::parse("en")?;
    let mut units = Vec::new();
    let mut cur_tuvs: Vec<(LocaleId, RichText)> = Vec::new();
    let mut cur_lang: Option<LocaleId> = None;
    let mut in_seg = false;
    let mut in_prop = false;
    let mut cur_prop_type = String::new();
    let mut cur_prop_val = String::new();
    let mut cur_tu_id: Option<String> = None;
    let mut cur_tu_props: BTreeMap<String, String> = BTreeMap::new();
    let mut cur_tu_created_by: Option<String> = None;
    let mut cur_tu_created_at: Option<String> = None;
    let mut cur_tu_updated_by: Option<String> = None;
    let mut cur_tu_updated_at: Option<String> = None;
    let mut cur_tu_usage: u64 = 1;
    let mut seg_parts: Vec<TextPart> = Vec::new();
    let mut inline_depth: usize = 0;
    let mut inline_tag_buf = String::new();
    let mut inline_tag_info: Option<(String, TagKind, Option<String>, Option<String>)> = None;
    let mut tu_idx = 0usize;
    let mut tag_counter = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if in_seg {
                    if inline_depth == 0
                        && matches!(local.as_str(), "bpt" | "ept" | "ph" | "it" | "hi" | "ut")
                    {
                        let kind = match local.as_str() {
                            "bpt" => TagKind::Open,
                            "ept" => TagKind::Close,
                            "hi" => TagKind::Paired,
                            _ => TagKind::Placeholder,
                        };
                        let (id_attr, paired_attr) =
                            extract_tmx_inline_attrs(e, &local, &mut tag_counter);
                        inline_tag_buf.clear();
                        inline_tag_info = Some((local, kind, Some(id_attr), paired_attr));
                    }
                    inline_depth += 1;
                } else {
                    match local.as_str() {
                        "tmx" => saw_tmx = true,
                        "header" => {
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"srclang"
                                    && let Ok(v) = attr.unescape_value()
                                    && !v.eq_ignore_ascii_case("*all*")
                                    && let Ok(loc) = LocaleId::parse(&v)
                                {
                                    default_src = loc;
                                }
                            }
                        }
                        "tu" => {
                            cur_tuvs.clear();
                            cur_tu_props.clear();
                            cur_tu_id = None;
                            cur_tu_created_by = None;
                            cur_tu_created_at = None;
                            cur_tu_updated_by = None;
                            cur_tu_updated_at = None;
                            cur_tu_usage = 1;
                            for attr in e.attributes().flatten() {
                                let k = String::from_utf8_lossy(attr.key.local_name().as_ref())
                                    .to_string();
                                let v = attr.unescape_value().unwrap_or_default().to_string();
                                match k.as_str() {
                                    "tuid" => cur_tu_id = Some(v),
                                    "creationid" => cur_tu_created_by = Some(v),
                                    "creationdate" => cur_tu_created_at = Some(v),
                                    "changeid" => cur_tu_updated_by = Some(v),
                                    "changedate" => cur_tu_updated_at = Some(v),
                                    "usagecount" => {
                                        if let Ok(u) = v.parse::<u64>() {
                                            cur_tu_usage = u;
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        "prop" => {
                            in_prop = true;
                            cur_prop_type.clear();
                            cur_prop_val.clear();
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"type" {
                                    cur_prop_type =
                                        attr.unescape_value().unwrap_or_default().to_string();
                                }
                            }
                        }
                        "tuv" => {
                            cur_lang = None;
                            for attr in e.attributes().flatten() {
                                let k = String::from_utf8_lossy(attr.key.local_name().as_ref())
                                    .to_string();
                                if k == "lang"
                                    && let Ok(v) = attr.unescape_value()
                                    && let Ok(loc) = LocaleId::parse(&v)
                                {
                                    cur_lang = Some(loc);
                                }
                            }
                        }
                        "seg" => {
                            in_seg = true;
                            seg_parts.clear();
                            inline_depth = 0;
                            inline_tag_info = None;
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if in_seg {
                    if inline_depth == 0
                        && matches!(local.as_str(), "bpt" | "ept" | "ph" | "it" | "hi" | "ut")
                    {
                        let kind = match local.as_str() {
                            "bpt" => TagKind::Open,
                            "ept" => TagKind::Close,
                            "hi" => TagKind::Paired,
                            _ => TagKind::Placeholder,
                        };
                        let (id_attr, paired_attr) =
                            extract_tmx_inline_attrs(e, &local, &mut tag_counter);
                        seg_parts.push(TextPart::Tag(InlineTag {
                            id: id_attr,
                            kind,
                            name: Some(local),
                            original_data: None,
                            equiv_text: None,
                            disp: None,
                            can_copy: true,
                            can_delete: true,
                            can_reorder: true,
                            paired_id: paired_attr,
                            position: None,
                        }));
                    }
                } else {
                    match local.as_str() {
                        "tmx" => saw_tmx = true,
                        "header" => {
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"srclang"
                                    && let Ok(v) = attr.unescape_value()
                                    && !v.eq_ignore_ascii_case("*all*")
                                    && let Ok(loc) = LocaleId::parse(&v)
                                {
                                    default_src = loc;
                                }
                            }
                        }
                        "seg" => {
                            if let Some(lang) = cur_lang.clone() {
                                cur_tuvs.push((lang, RichText::empty()));
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Text(e)) => {
                let s = e.unescape().map_err(|err| BifolioError::FormatParse {
                    format: "tmx_14b".to_string(),
                    message: err.to_string(),
                    line: None,
                    column: None,
                })?;
                if in_seg {
                    if inline_depth > 0 {
                        inline_tag_buf.push_str(&s);
                    } else if !s.is_empty() {
                        push_text_part(&mut seg_parts, &s);
                    }
                } else if in_prop {
                    cur_prop_val.push_str(&s);
                }
            }
            Ok(Event::CData(e)) => {
                let s = String::from_utf8_lossy(e.as_ref());
                if in_seg {
                    if inline_depth > 0 {
                        inline_tag_buf.push_str(&s);
                    } else if !s.is_empty() {
                        push_text_part(&mut seg_parts, &s);
                    }
                } else if in_prop {
                    cur_prop_val.push_str(&s);
                }
            }
            Ok(Event::End(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                if in_seg {
                    if local == "seg" && inline_depth == 0 {
                        in_seg = false;
                        if let Some(lang) = cur_lang.clone() {
                            cur_tuvs.push((
                                lang,
                                RichText {
                                    parts: std::mem::take(&mut seg_parts),
                                },
                            ));
                        }
                    } else if inline_depth > 0 {
                        inline_depth -= 1;
                        if inline_depth == 0
                            && let Some((tag_name, kind, id_opt, paired_opt)) =
                                inline_tag_info.take()
                        {
                            let orig = if inline_tag_buf.is_empty() {
                                None
                            } else {
                                Some(std::mem::take(&mut inline_tag_buf))
                            };
                            seg_parts.push(TextPart::Tag(InlineTag {
                                id: id_opt.unwrap_or_else(|| "1".to_string()),
                                kind,
                                name: Some(tag_name),
                                original_data: orig,
                                equiv_text: None,
                                disp: None,
                                can_copy: true,
                                can_delete: true,
                                can_reorder: true,
                                paired_id: paired_opt,
                                position: None,
                            }));
                        }
                    }
                } else {
                    match local.as_str() {
                        "prop" => {
                            in_prop = false;
                            if !cur_prop_type.is_empty() {
                                cur_tu_props.insert(
                                    std::mem::take(&mut cur_prop_type),
                                    std::mem::take(&mut cur_prop_val),
                                );
                            }
                        }
                        "tu" => {
                            if cur_tuvs.len() >= 2 {
                                let src_pos = cur_tuvs
                                    .iter()
                                    .position(|(l, _)| l.same_language(&default_src))
                                    .unwrap_or(0);
                                let (src_loc, src_rt) = cur_tuvs[src_pos].clone();
                                let prev_ctx = cur_tu_props.get("x-context-pre").cloned();
                                let next_ctx = cur_tu_props.get("x-context-post").cloned();
                                let key_ctx = cur_tu_props
                                    .get("x-context-key")
                                    .or_else(|| cur_tu_props.get("context"))
                                    .cloned();
                                let domain = cur_tu_props.get("domain").cloned();
                                for (idx, (trg_loc, trg_rt)) in cur_tuvs.iter().enumerate() {
                                    if idx == src_pos {
                                        continue;
                                    }
                                    tu_idx += 1;
                                    let id =
                                        cur_tu_id.clone().unwrap_or_else(|| format!("tu-{tu_idx}"));
                                    units.push(TmUnit {
                                        id,
                                        source_locale: src_loc.clone(),
                                        target_locale: trg_loc.clone(),
                                        source: src_rt.clone(),
                                        target: trg_rt.clone(),
                                        prev_context: prev_ctx.clone(),
                                        next_context: next_ctx.clone(),
                                        key_context: key_ctx.clone(),
                                        origin: MatchOrigin::Tm,
                                        domain: domain.clone(),
                                        project: cur_tu_props.get("project").cloned(),
                                        created_by: cur_tu_created_by.clone(),
                                        created_at: cur_tu_created_at.clone(),
                                        updated_by: cur_tu_updated_by.clone(),
                                        updated_at: cur_tu_updated_at.clone(),
                                        usage_count: cur_tu_usage,
                                        metadata: cur_tu_props.clone(),
                                    });
                                }
                            }
                            cur_tuvs.clear();
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(BifolioError::FormatParse {
                    format: "tmx_14b".to_string(),
                    message: e.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
    }

    if !saw_tmx {
        return Err(BifolioError::FormatParse {
            format: "tmx_14b".to_string(),
            message: "missing <tmx> root element".to_string(),
            line: Some(1),
            column: Some(1),
        });
    }

    Ok(units)
}

fn extract_tmx_inline_attrs(
    e: &BytesStart<'_>,
    local: &str,
    tag_counter: &mut usize,
) -> (String, Option<String>) {
    let mut i_val: Option<String> = None;
    let mut x_val: Option<String> = None;
    for attr in e.attributes().flatten() {
        let k = String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
        let v = attr.unescape_value().unwrap_or_default().to_string();
        if k == "i" {
            i_val = Some(v);
        } else if k == "x" {
            x_val = Some(v);
        }
    }
    *tag_counter += 1;
    let id = x_val
        .clone()
        .or_else(|| i_val.clone())
        .unwrap_or_else(|| format!("{local}_{tag_counter}"));
    (id, i_val)
}

fn push_text_part(parts: &mut Vec<TextPart>, text: &str) {
    if let Some(TextPart::Text(last)) = parts.last_mut() {
        last.push_str(text);
    } else {
        parts.push(TextPart::Text(text.to_string()));
    }
}

fn render_tmx_rich_text(rt: &RichText) -> String {
    let mut out = String::new();
    let mut idx = 0usize;
    for part in &rt.parts {
        match part {
            TextPart::Text(t) => out.push_str(&xml_escape_text_safe(t)),
            TextPart::Tag(tag) => {
                idx += 1;
                let data = tag.original_data.as_deref().unwrap_or("");
                let i_attr = tag.paired_id.as_deref().unwrap_or(&tag.id);
                match tag.kind {
                    TagKind::Open => {
                        out.push_str(&format!(
                            "<bpt i=\"{}\" x=\"{}\">{}</bpt>",
                            xml_escape_attr_safe(i_attr),
                            idx,
                            xml_escape_text_safe(data)
                        ));
                    }
                    TagKind::Close => {
                        out.push_str(&format!(
                            "<ept i=\"{}\">{}</ept>",
                            xml_escape_attr_safe(i_attr),
                            xml_escape_text_safe(data)
                        ));
                    }
                    TagKind::Placeholder | TagKind::Paired => {
                        out.push_str(&format!(
                            "<ph x=\"{}\">{}</ph>",
                            idx,
                            xml_escape_text_safe(data)
                        ));
                    }
                }
            }
        }
    }
    out
}

/// Emit DTD-valid TMX 1.4b XML from a slice of `TmUnit`.
pub fn emit_tmx_units(units: &[TmUnit], srclang: &LocaleId) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<!DOCTYPE tmx SYSTEM \"tmx14.dtd\">\n");
    out.push_str("<tmx version=\"1.4\">\n");
    out.push_str(&format!(
        "  <header creationtool=\"Bifolio\" creationtoolversion=\"0.1.0\" datatype=\"PlainText\" segtype=\"sentence\" adminlang=\"en\" srclang=\"{}\" o-tmf=\"Bifolio\"/>\n",
        xml_escape_attr_safe(&srclang.canonical())
    ));
    out.push_str("  <body>\n");
    for u in units {
        out.push_str("    <tu");
        if !u.id.is_empty() {
            out.push_str(&format!(" tuid=\"{}\"", xml_escape_attr_safe(&u.id)));
        }
        if let Some(ref cb) = u.created_by {
            out.push_str(&format!(" creationid=\"{}\"", xml_escape_attr_safe(cb)));
        }
        if let Some(ref ca) = u.created_at {
            out.push_str(&format!(" creationdate=\"{}\"", xml_escape_attr_safe(ca)));
        }
        if let Some(ref ub) = u.updated_by {
            out.push_str(&format!(" changeid=\"{}\"", xml_escape_attr_safe(ub)));
        }
        if let Some(ref ua) = u.updated_at {
            out.push_str(&format!(" changedate=\"{}\"", xml_escape_attr_safe(ua)));
        }
        if u.usage_count > 1 {
            out.push_str(&format!(" usagecount=\"{}\"", u.usage_count));
        }
        out.push_str(">\n");
        if let Some(ref dom) = u.domain {
            out.push_str(&format!(
                "      <prop type=\"domain\">{}</prop>\n",
                xml_escape_text_safe(dom)
            ));
        }
        if let Some(ref kc) = u.key_context {
            out.push_str(&format!(
                "      <prop type=\"x-context-key\">{}</prop>\n",
                xml_escape_text_safe(kc)
            ));
        }
        out.push_str(&format!(
            "      <tuv xml:lang=\"{}\"><seg>{}</seg></tuv>\n",
            xml_escape_attr_safe(&u.source_locale.canonical()),
            render_tmx_rich_text(&u.source)
        ));
        out.push_str(&format!(
            "      <tuv xml:lang=\"{}\"><seg>{}</seg></tuv>\n",
            xml_escape_attr_safe(&u.target_locale.canonical()),
            render_tmx_rich_text(&u.target)
        ));
        out.push_str("    </tu>\n");
    }
    out.push_str("  </body>\n</tmx>\n");
    out
}

/// Parse TMX 1.4b into a unified `Document`.
pub fn parse_tmx_doc(text: &str) -> Result<Document> {
    let tms = parse_tmx_units(text)?;
    let source_locale = tms
        .first()
        .map(|u| u.source_locale.clone())
        .unwrap_or(LocaleId::parse("en")?);
    let target_locale = tms.first().map(|u| u.target_locale.clone());
    let units = tms
        .into_iter()
        .map(|tu| TranslationUnit {
            id: tu.id.clone(),
            key: tu.key_context.clone(),
            context: tu.domain.clone(),
            segments: vec![Segment {
                id: "s1".to_string(),
                unit_id: Some(tu.id),
                source: tu.source,
                target: Some(tu.target),
                state: SegmentState::Translated,
                sub_state: None,
                locked: false,
                approved: true,
                match_origin: Some(MatchOrigin::Tm),
                match_score: Some(100),
                notes: Vec::new(),
                metadata: BTreeMap::new(),
            }],
            notes: Vec::new(),
            plurals: None,
            max_length: None,
            max_width_px: None,
            translate: true,
            metadata: tu.metadata,
        })
        .collect();

    Ok(Document {
        id: "tmx-doc".to_string(),
        source_format: SourceFormat::Tmx14b,
        source_locale,
        target_locale,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "memory.tmx".to_string(),
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: None,
        metadata: BTreeMap::new(),
    })
}

/// Emit a unified `Document` as DTD-valid TMX 1.4b.
pub fn emit_tmx_doc(doc: &Document) -> String {
    let target_loc = doc
        .target_locale
        .clone()
        .unwrap_or_else(|| doc.source_locale.clone());
    let mut tms = Vec::new();
    for (_, unit, seg) in doc.all_segments() {
        if let Some(ref trg) = seg.target {
            tms.push(TmUnit {
                id: format!("{}:{}", unit.id, seg.id),
                source_locale: doc.source_locale.clone(),
                target_locale: target_loc.clone(),
                source: seg.source.clone(),
                target: trg.clone(),
                prev_context: None,
                next_context: None,
                key_context: unit.key.clone(),
                origin: MatchOrigin::Tm,
                domain: unit.context.clone(),
                project: None,
                created_by: None,
                created_at: None,
                updated_by: None,
                updated_at: None,
                usage_count: 1,
                metadata: BTreeMap::new(),
            });
        }
    }
    emit_tmx_units(&tms, &doc.source_locale)
}
