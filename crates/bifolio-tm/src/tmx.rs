//! Streaming TMX 1.4b parser and DTD-valid writer built on `quick-xml`.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use bifolio_core::{
    BifolioError, InlineTag, LocaleId, MatchOrigin, Result, RichText, TagKind, TextPart, TmUnit,
};
use quick_xml::Reader;
use quick_xml::events::Event;

/// Parse a TMX 1.4b XML string into `Vec<TmUnit>`.
pub fn parse_tmx_str(xml: &str) -> Result<Vec<TmUnit>> {
    parse_tmx_stream(xml.as_bytes())
}

/// Stream-parse a TMX 1.4b XML source into `Vec<TmUnit>`, preserving `tuid`, provenance,
/// context properties (`x-context-pre`, `x-context-post`, `x-context-key`, `x-domain`),
/// custom `<prop>` metadata, and inline tags (`<bpt>`, `<ept>`, `<ph>`, `<it>`, `<hi>`).
pub fn parse_tmx_stream<R: BufRead>(reader: R) -> Result<Vec<TmUnit>> {
    let mut xml = Reader::from_reader(reader);
    xml.config_mut().trim_text(false);

    let mut buf = Vec::with_capacity(8192);
    let mut default_src = LocaleId::parse("en")?;
    let mut units: Vec<TmUnit> = Vec::new();
    let mut tu_idx = 0usize;

    // Current `<tu>` state
    let mut cur_tuid: Option<String> = None;
    let mut cur_created_by: Option<String> = None;
    let mut cur_created_at: Option<String> = None;
    let mut cur_updated_by: Option<String> = None;
    let mut cur_updated_at: Option<String> = None;
    let mut cur_usage: u64 = 1;
    let mut cur_props: BTreeMap<String, String> = BTreeMap::new();
    let mut cur_tuvs: Vec<(LocaleId, RichText)> = Vec::new();

    // Current `<prop>` / `<tuv>` / `<seg>` state
    let mut in_prop: Option<String> = None;
    let mut prop_buf = String::new();
    let mut cur_lang: Option<LocaleId> = None;
    let mut in_seg = false;
    let mut seg_parts: Vec<TextPart> = Vec::new();
    let mut seg_text = String::new();
    let mut in_inline_tag: Option<InlineTag> = None;
    let mut inline_data = String::new();
    let mut inline_seq = 0usize;

    loop {
        buf.clear();
        match xml.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                match name {
                    b"header" => {
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"srclang"
                                && let Ok(v) = attr.unescape_value()
                                && v != "*all*"
                                && let Ok(loc) = LocaleId::parse(&v)
                            {
                                default_src = loc;
                            }
                        }
                    }
                    b"tu" => {
                        cur_tuid = None;
                        cur_created_by = None;
                        cur_created_at = None;
                        cur_updated_by = None;
                        cur_updated_at = None;
                        cur_usage = 1;
                        cur_props.clear();
                        cur_tuvs.clear();
                        for attr in e.attributes().flatten() {
                            let k = attr.key.local_name();
                            if let Ok(v) = attr.unescape_value() {
                                match k.as_ref() {
                                    b"tuid" => cur_tuid = Some(v.into_owned()),
                                    b"creationid" => cur_created_by = Some(v.into_owned()),
                                    b"creationdate" => cur_created_at = Some(v.into_owned()),
                                    b"changeid" => cur_updated_by = Some(v.into_owned()),
                                    b"changedate" => cur_updated_at = Some(v.into_owned()),
                                    b"usagecount" => {
                                        if let Ok(n) = v.parse::<u64>() {
                                            cur_usage = n;
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    b"prop" => {
                        let mut ptype = None;
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"type"
                                && let Ok(v) = attr.unescape_value()
                            {
                                ptype = Some(v.into_owned());
                            }
                        }
                        in_prop = ptype;
                        prop_buf.clear();
                    }
                    b"tuv" => {
                        cur_lang = None;
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"lang"
                                && let Ok(v) = attr.unescape_value()
                                && let Ok(loc) = LocaleId::parse(&v)
                            {
                                cur_lang = Some(loc);
                            }
                        }
                    }
                    b"seg" => {
                        in_seg = true;
                        seg_parts.clear();
                        seg_text.clear();
                        in_inline_tag = None;
                        inline_seq = 0;
                    }
                    b"bpt" | b"ept" | b"ph" | b"it" | b"hi" if in_seg => {
                        flush_text(&mut seg_text, &mut seg_parts);
                        inline_seq += 1;
                        let kind = match name {
                            b"bpt" => TagKind::Open,
                            b"ept" => TagKind::Close,
                            b"hi" => TagKind::Paired,
                            _ => TagKind::Placeholder,
                        };
                        let mut tag_id = format!("t{inline_seq}");
                        let mut tag_name = Some(String::from_utf8_lossy(name).into_owned());
                        for attr in e.attributes().flatten() {
                            let k = attr.key.local_name();
                            if let Ok(v) = attr.unescape_value() {
                                match k.as_ref() {
                                    b"i" | b"x" => tag_id = v.into_owned(),
                                    b"type" => tag_name = Some(v.into_owned()),
                                    _ => {}
                                }
                            }
                        }
                        inline_data.clear();
                        in_inline_tag = Some(InlineTag {
                            id: tag_id,
                            kind,
                            name: tag_name,
                            original_data: None,
                            equiv_text: None,
                            disp: None,
                            can_copy: true,
                            can_delete: true,
                            can_reorder: true,
                            paired_id: None,
                            position: Some(inline_seq),
                        });
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                match name {
                    b"header" => {
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"srclang"
                                && let Ok(v) = attr.unescape_value()
                                && v != "*all*"
                                && let Ok(loc) = LocaleId::parse(&v)
                            {
                                default_src = loc;
                            }
                        }
                    }
                    b"ph" | b"it" | b"bpt" | b"ept" if in_seg => {
                        flush_text(&mut seg_text, &mut seg_parts);
                        inline_seq += 1;
                        let kind = match name {
                            b"bpt" => TagKind::Open,
                            b"ept" => TagKind::Close,
                            _ => TagKind::Placeholder,
                        };
                        let mut tag_id = format!("t{inline_seq}");
                        let mut tag_name = Some(String::from_utf8_lossy(name).into_owned());
                        for attr in e.attributes().flatten() {
                            let k = attr.key.local_name();
                            if let Ok(v) = attr.unescape_value() {
                                match k.as_ref() {
                                    b"i" | b"x" => tag_id = v.into_owned(),
                                    b"type" => tag_name = Some(v.into_owned()),
                                    _ => {}
                                }
                            }
                        }
                        seg_parts.push(TextPart::Tag(InlineTag {
                            id: tag_id,
                            kind,
                            name: tag_name,
                            original_data: None,
                            equiv_text: None,
                            disp: None,
                            can_copy: true,
                            can_delete: true,
                            can_reorder: true,
                            paired_id: None,
                            position: Some(inline_seq),
                        }));
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if let Some(ref _pt) = in_prop {
                    if let Ok(t) = e.unescape() {
                        prop_buf.push_str(&t);
                    }
                } else if in_seg && let Ok(t) = e.unescape() {
                    if in_inline_tag.is_some() {
                        inline_data.push_str(&t);
                    } else {
                        seg_text.push_str(&t);
                    }
                }
            }
            Ok(Event::CData(e)) => {
                if let Ok(t) = std::str::from_utf8(e.as_ref()) {
                    if in_prop.is_some() {
                        prop_buf.push_str(t);
                    } else if in_seg {
                        if in_inline_tag.is_some() {
                            inline_data.push_str(t);
                        } else {
                            seg_text.push_str(t);
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                match name {
                    b"prop" => {
                        if let Some(ptype) = in_prop.take() {
                            cur_props.insert(ptype, std::mem::take(&mut prop_buf));
                        }
                    }
                    b"bpt" | b"ept" | b"ph" | b"it" | b"hi" if in_seg => {
                        if let Some(mut tag) = in_inline_tag.take() {
                            if !inline_data.is_empty() {
                                tag.original_data = Some(std::mem::take(&mut inline_data));
                            }
                            seg_parts.push(TextPart::Tag(tag));
                        }
                    }
                    b"seg" => {
                        in_seg = false;
                        flush_text(&mut seg_text, &mut seg_parts);
                        if let Some(lang) = cur_lang.clone() {
                            let rt = RichText {
                                parts: std::mem::take(&mut seg_parts),
                            };
                            cur_tuvs.push((lang, rt));
                        }
                    }
                    b"tu" => {
                        if cur_tuvs.len() >= 2 {
                            let src_pos = cur_tuvs
                                .iter()
                                .position(|(l, _)| l.same_language(&default_src))
                                .unwrap_or(0);
                            let (src_loc, src_rt) = cur_tuvs[src_pos].clone();
                            let prev_ctx = cur_props.remove("x-context-pre");
                            let next_ctx = cur_props.remove("x-context-post");
                            let key_ctx = cur_props.remove("x-context-key");
                            let domain = cur_props.remove("x-domain");
                            let project = cur_props.remove("x-project");

                            let multi_targets = cur_tuvs.len() > 2;
                            for (idx, (trg_loc, trg_rt)) in cur_tuvs.iter().enumerate() {
                                if idx == src_pos {
                                    continue;
                                }
                                tu_idx += 1;
                                let id = match (&cur_tuid, multi_targets) {
                                    (Some(tid), false) => tid.clone(),
                                    (Some(tid), true) => format!("{tid}-{}", trg_loc.canonical()),
                                    (None, _) => format!("tu-{tu_idx}"),
                                };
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
                                    project: project.clone(),
                                    created_by: cur_created_by.clone(),
                                    created_at: cur_created_at.clone(),
                                    updated_by: cur_updated_by.clone(),
                                    updated_at: cur_updated_at.clone(),
                                    usage_count: cur_usage,
                                    metadata: cur_props.clone(),
                                });
                            }
                        }
                        cur_tuvs.clear();
                    }
                    _ => {}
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

    Ok(units)
}

fn flush_text(buf: &mut String, parts: &mut Vec<TextPart>) {
    if !buf.is_empty() {
        parts.push(TextPart::Text(std::mem::take(buf)));
    }
}

/// Emit DTD-valid TMX 1.4b XML into a `String`.
pub fn emit_tmx(units: &[TmUnit], srclang: &LocaleId) -> String {
    let mut buf = Vec::with_capacity(units.len() * 160 + 256);
    let _ = write_tmx_stream(&mut buf, units, srclang);
    String::from_utf8(buf).unwrap_or_default()
}

/// Stream-write DTD-valid TMX 1.4b XML (`tmx14.dtd` compliant) to any `Write` sink.
pub fn write_tmx_stream<W: Write>(mut w: W, units: &[TmUnit], srclang: &LocaleId) -> Result<usize> {
    writeln!(w, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>")?;
    writeln!(w, "<!DOCTYPE tmx SYSTEM \"tmx14.dtd\">")?;
    writeln!(w, "<tmx version=\"1.4\">")?;
    writeln!(
        w,
        "  <header creationtool=\"Bifolio\" creationtoolversion=\"0.1.0\" datatype=\"PlainText\" segtype=\"sentence\" adminlang=\"en\" srclang=\"{}\" o-tmf=\"Bifolio\"/>",
        xml_escape(&srclang.canonical())
    )?;
    writeln!(w, "  <body>")?;

    for u in units {
        write!(w, "    <tu tuid=\"{}\"", xml_escape(&u.id))?;
        if let Some(ref cb) = u.created_by {
            write!(w, " creationid=\"{}\"", xml_escape(cb))?;
        }
        if let Some(ref ca) = u.created_at {
            write!(w, " creationdate=\"{}\"", xml_escape(ca))?;
        }
        if let Some(ref ub) = u.updated_by {
            write!(w, " changeid=\"{}\"", xml_escape(ub))?;
        }
        if let Some(ref ua) = u.updated_at {
            write!(w, " changedate=\"{}\"", xml_escape(ua))?;
        }
        if u.usage_count > 0 {
            write!(w, " usagecount=\"{}\"", u.usage_count)?;
        }
        writeln!(w, ">")?;

        if let Some(ref prev) = u.prev_context {
            writeln!(
                w,
                "      <prop type=\"x-context-pre\">{}</prop>",
                xml_escape(prev)
            )?;
        }
        if let Some(ref next) = u.next_context {
            writeln!(
                w,
                "      <prop type=\"x-context-post\">{}</prop>",
                xml_escape(next)
            )?;
        }
        if let Some(ref key) = u.key_context {
            writeln!(
                w,
                "      <prop type=\"x-context-key\">{}</prop>",
                xml_escape(key)
            )?;
        }
        if let Some(ref dom) = u.domain {
            writeln!(
                w,
                "      <prop type=\"x-domain\">{}</prop>",
                xml_escape(dom)
            )?;
        }
        if let Some(ref proj) = u.project {
            writeln!(
                w,
                "      <prop type=\"x-project\">{}</prop>",
                xml_escape(proj)
            )?;
        }
        for (k, v) in &u.metadata {
            writeln!(
                w,
                "      <prop type=\"{}\">{}</prop>",
                xml_escape(k),
                xml_escape(v)
            )?;
        }

        write!(
            w,
            "      <tuv xml:lang=\"{}\"><seg>",
            xml_escape(&u.source_locale.canonical())
        )?;
        write_rich_text_seg(&mut w, &u.source)?;
        writeln!(w, "</seg></tuv>")?;

        write!(
            w,
            "      <tuv xml:lang=\"{}\"><seg>",
            xml_escape(&u.target_locale.canonical())
        )?;
        write_rich_text_seg(&mut w, &u.target)?;
        writeln!(w, "</seg></tuv>")?;

        writeln!(w, "    </tu>")?;
    }

    writeln!(w, "  </body>")?;
    writeln!(w, "</tmx>")?;
    Ok(units.len())
}

fn write_rich_text_seg<W: Write>(w: &mut W, rt: &RichText) -> Result<()> {
    let mut pair_idx = 0usize;
    for part in &rt.parts {
        match part {
            TextPart::Text(t) => write!(w, "{}", xml_escape(t))?,
            TextPart::Tag(tag) => {
                pair_idx += 1;
                let data = tag
                    .original_data
                    .as_deref()
                    .or(tag.disp.as_deref())
                    .unwrap_or("");
                match tag.kind {
                    TagKind::Open => write!(w, "<bpt i=\"{pair_idx}\">{}</bpt>", xml_escape(data))?,
                    TagKind::Close => {
                        write!(w, "<ept i=\"{pair_idx}\">{}</ept>", xml_escape(data))?
                    }
                    TagKind::Placeholder | TagKind::Paired => {
                        write!(w, "<ph x=\"{pair_idx}\">{}</ph>", xml_escape(data))?
                    }
                }
            }
        }
    }
    Ok(())
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c == '\t' || c == '\n' || c == '\r' || c >= '\u{20}' => out.push(c),
            _ => {} // Strip illegal XML 1.0 control characters
        }
    }
    out
}
