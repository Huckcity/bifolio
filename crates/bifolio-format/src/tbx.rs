//! TBX v3 (ISO 30042:2019 DCA/DCT) & TBX v2 glossary parser and emitter.

use std::collections::BTreeMap;

use bifolio_core::{
    BifolioError, Document, FileUnit, Glossary, GlossaryEntry, GlossaryTerm, LocaleId, MatchOrigin,
    Result, RichText, Segment, SegmentState, SourceFormat, TranslationUnit,
};
use quick_xml::Reader;
use quick_xml::events::Event;

use crate::util::{xml_escape_attr_safe, xml_escape_text_safe};

/// Parse a TBX v3 (or TBX v2) XML glossary file into `bifolio_core::Glossary`.
pub fn parse_tbx_glossary(text: &str) -> Result<Glossary> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);

    let mut saw_tbx = false;
    let mut doc_lang = LocaleId::parse("en")?;
    let mut glossary_name = "TBX Glossary".to_string();
    let mut entries = Vec::new();

    let mut cur_entry_id = String::new();
    let mut cur_entry_domain: Option<String> = None;
    let mut cur_entry_def: Option<String> = None;
    let mut cur_terms: Vec<GlossaryTerm> = Vec::new();

    let mut cur_lang = LocaleId::parse("en")?;
    let mut in_term_sec = false;
    let mut cur_term_text: Option<String> = None;
    let mut cur_pos: Option<String> = None;
    let mut cur_forbidden = false;
    let mut cur_case_sensitive = false;
    let mut cur_term_def: Option<String> = None;
    let mut cur_term_ctx: Option<String> = None;
    let mut cur_term_notes: Vec<String> = Vec::new();

    let mut active_leaf: Option<String> = None;
    let mut active_attr_type: Option<String> = None;
    let mut leaf_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match local.as_str() {
                    "tbx" | "martif" => {
                        saw_tbx = true;
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"lang"
                                && let Ok(v) = attr.unescape_value()
                                && let Ok(loc) = LocaleId::parse(&v)
                            {
                                doc_lang = loc;
                            }
                        }
                    }
                    "title" => {
                        active_leaf = Some("title".to_string());
                        leaf_buf.clear();
                    }
                    "conceptEntry" | "termEntry" => {
                        cur_entry_id = format!("g{}", entries.len() + 1);
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"id" {
                                cur_entry_id =
                                    attr.unescape_value().unwrap_or_default().to_string();
                            }
                        }
                        cur_entry_domain = None;
                        cur_entry_def = None;
                        cur_terms.clear();
                    }
                    "langSec" | "langSet" => {
                        cur_lang = doc_lang.clone();
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"lang"
                                && let Ok(v) = attr.unescape_value()
                                && let Ok(loc) = LocaleId::parse(&v)
                            {
                                cur_lang = loc;
                            }
                        }
                    }
                    "termSec" | "tig" | "ntig" => {
                        in_term_sec = true;
                        cur_term_text = None;
                        cur_pos = None;
                        cur_forbidden = false;
                        cur_case_sensitive = false;
                        cur_term_def = None;
                        cur_term_ctx = None;
                        cur_term_notes.clear();
                    }
                    "term" => {
                        active_leaf = Some("term".to_string());
                        leaf_buf.clear();
                    }
                    "termNote" | "descrip" | "note" | "admin" => {
                        active_leaf = Some(local);
                        active_attr_type = None;
                        leaf_buf.clear();
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"type" {
                                active_attr_type =
                                    Some(attr.unescape_value().unwrap_or_default().to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if active_leaf.is_some() {
                    let s = e.unescape().unwrap_or_default();
                    leaf_buf.push_str(&s);
                }
            }
            Ok(Event::CData(e)) => {
                if active_leaf.is_some() {
                    leaf_buf.push_str(&String::from_utf8_lossy(e.as_ref()));
                }
            }
            Ok(Event::End(ref e)) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match local.as_str() {
                    "title" => {
                        if active_leaf.as_deref() == Some("title") {
                            let t = leaf_buf.trim();
                            if !t.is_empty() {
                                glossary_name = t.to_string();
                            }
                            active_leaf = None;
                        }
                    }
                    "term" => {
                        if active_leaf.as_deref() == Some("term") {
                            let t = leaf_buf.trim();
                            if !t.is_empty() {
                                cur_term_text = Some(t.to_string());
                            }
                            active_leaf = None;
                        }
                    }
                    "termNote" => {
                        if active_leaf.as_deref() == Some("termNote") {
                            let val = leaf_buf.trim().to_string();
                            let t = active_attr_type.as_deref().unwrap_or("");
                            if t.eq_ignore_ascii_case("administrativeStatus")
                                || t.eq_ignore_ascii_case("normativeAuthorization")
                            {
                                let vl = val.to_ascii_lowercase();
                                if vl.contains("notrecommended")
                                    || vl.contains("prohibited")
                                    || vl.contains("forbidden")
                                    || vl.contains("deprecated")
                                {
                                    cur_forbidden = true;
                                }
                            } else if t.eq_ignore_ascii_case("partOfSpeech") {
                                if !val.is_empty() {
                                    cur_pos = Some(val);
                                }
                            } else if t.eq_ignore_ascii_case("caseSensitive") {
                                cur_case_sensitive = val.eq_ignore_ascii_case("true")
                                    || val.eq_ignore_ascii_case("yes");
                            }
                            active_leaf = None;
                            active_attr_type = None;
                        }
                    }
                    "descrip" => {
                        if active_leaf.as_deref() == Some("descrip") {
                            let val = leaf_buf.trim().to_string();
                            let t = active_attr_type.as_deref().unwrap_or("");
                            if !val.is_empty() {
                                if t.eq_ignore_ascii_case("subjectField")
                                    || t.eq_ignore_ascii_case("domain")
                                {
                                    cur_entry_domain = Some(val);
                                } else if t.eq_ignore_ascii_case("definition") {
                                    if in_term_sec {
                                        cur_term_def = Some(val);
                                    } else {
                                        cur_entry_def = Some(val);
                                    }
                                } else if t.eq_ignore_ascii_case("context") {
                                    cur_term_ctx = Some(val);
                                }
                            }
                            active_leaf = None;
                            active_attr_type = None;
                        }
                    }
                    "note" => {
                        if active_leaf.as_deref() == Some("note") {
                            let val = leaf_buf.trim().to_string();
                            if !val.is_empty() && in_term_sec {
                                cur_term_notes.push(val);
                            }
                            active_leaf = None;
                            active_attr_type = None;
                        }
                    }
                    "admin" => {
                        if active_leaf.as_deref() == Some("admin") {
                            let val = leaf_buf.trim().to_string();
                            let t = active_attr_type.as_deref().unwrap_or("");
                            if t.eq_ignore_ascii_case("projectSubset") && cur_entry_domain.is_none()
                            {
                                cur_entry_domain = Some(val);
                            }
                            active_leaf = None;
                            active_attr_type = None;
                        }
                    }
                    "termSec" | "tig" | "ntig" => {
                        if let Some(term) = cur_term_text.take() {
                            cur_terms.push(GlossaryTerm {
                                locale: cur_lang.clone(),
                                term,
                                part_of_speech: cur_pos.take(),
                                case_sensitive: cur_case_sensitive,
                                forbidden: cur_forbidden,
                                definition: cur_term_def.take(),
                                context: cur_term_ctx.take(),
                                notes: std::mem::take(&mut cur_term_notes),
                            });
                        }
                        in_term_sec = false;
                    }
                    "conceptEntry" | "termEntry" if !cur_terms.is_empty() => {
                        entries.push(GlossaryEntry {
                            id: cur_entry_id.clone(),
                            domain: cur_entry_domain.take(),
                            definition: cur_entry_def.take(),
                            terms: std::mem::take(&mut cur_terms),
                            metadata: BTreeMap::new(),
                        });
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(BifolioError::FormatParse {
                    format: "tbx_v3".to_string(),
                    message: e.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
    }

    if !saw_tbx {
        return Err(BifolioError::FormatParse {
            format: "tbx_v3".to_string(),
            message: "missing <tbx> or <martif> root element".to_string(),
            line: Some(1),
            column: Some(1),
        });
    }

    Ok(Glossary {
        id: "tbx-glossary".to_string(),
        name: glossary_name,
        source_locale: doc_lang,
        entries,
    })
}

/// Emit a TBX v3 (DCA) XML document from a `Glossary`.
pub fn emit_tbx_glossary(glossary: &Glossary) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<tbx style=\"dca\" type=\"TBX-Basic\" xml:lang=\"{}\" xmlns=\"urn:iso:std:iso:30042:ed-2\">\n",
        xml_escape_attr_safe(&glossary.source_locale.canonical())
    ));
    out.push_str(&format!(
        "  <tbxHeader>\n    <fileDesc>\n      <titleStmt>\n        <title>{}</title>\n      </titleStmt>\n    </fileDesc>\n  </tbxHeader>\n",
        xml_escape_text_safe(&glossary.name)
    ));
    out.push_str("  <text>\n    <body>\n");
    for entry in &glossary.entries {
        out.push_str(&format!(
            "      <conceptEntry id=\"{}\">\n",
            xml_escape_attr_safe(&entry.id)
        ));
        if let Some(ref dom) = entry.domain {
            out.push_str(&format!(
                "        <descrip type=\"subjectField\">{}</descrip>\n",
                xml_escape_text_safe(dom)
            ));
        }
        if let Some(ref def) = entry.definition {
            out.push_str(&format!(
                "        <descrip type=\"definition\">{}</descrip>\n",
                xml_escape_text_safe(def)
            ));
        }
        // Group terms by locale
        let mut by_lang: BTreeMap<String, Vec<&GlossaryTerm>> = BTreeMap::new();
        for t in &entry.terms {
            by_lang.entry(t.locale.canonical()).or_default().push(t);
        }
        for (lang, terms) in by_lang {
            out.push_str(&format!(
                "        <langSec xml:lang=\"{}\">\n",
                xml_escape_attr_safe(&lang)
            ));
            for term in terms {
                out.push_str("          <termSec>\n");
                out.push_str(&format!(
                    "            <term>{}</term>\n",
                    xml_escape_text_safe(&term.term)
                ));
                if let Some(ref pos) = term.part_of_speech {
                    out.push_str(&format!(
                        "            <termNote type=\"partOfSpeech\">{}</termNote>\n",
                        xml_escape_text_safe(pos)
                    ));
                }
                if term.forbidden {
                    out.push_str(
                        "            <termNote type=\"administrativeStatus\">notRecommendedTerm-admn-sts</termNote>\n",
                    );
                }
                if let Some(ref def) = term.definition {
                    out.push_str(&format!(
                        "            <descrip type=\"definition\">{}</descrip>\n",
                        xml_escape_text_safe(def)
                    ));
                }
                if let Some(ref ctx) = term.context {
                    out.push_str(&format!(
                        "            <descrip type=\"context\">{}</descrip>\n",
                        xml_escape_text_safe(ctx)
                    ));
                }
                for note in &term.notes {
                    out.push_str(&format!(
                        "            <note>{}</note>\n",
                        xml_escape_text_safe(note)
                    ));
                }
                out.push_str("          </termSec>\n");
            }
            out.push_str("        </langSec>\n");
        }
        out.push_str("      </conceptEntry>\n");
    }
    out.push_str("    </body>\n  </text>\n</tbx>\n");
    out
}

/// Parse TBX v3 into a unified `Document`.
pub fn parse_tbx_doc(text: &str) -> Result<Document> {
    let g = parse_tbx_glossary(text)?;
    let mut target_locale: Option<LocaleId> = None;
    let units = g
        .entries
        .into_iter()
        .map(|entry| {
            let src_term = entry
                .terms
                .iter()
                .find(|t| t.locale.same_language(&g.source_locale))
                .or_else(|| entry.terms.first());
            let trg_term = entry
                .terms
                .iter()
                .find(|t| src_term.is_none_or(|s| !t.locale.same_language(&s.locale)));
            if target_locale.is_none()
                && let Some(t) = trg_term
            {
                target_locale = Some(t.locale.clone());
            }
            let src = src_term.map(|t| t.term.clone()).unwrap_or_default();
            let trg = trg_term.map(|t| RichText::plain(t.term.clone()));
            TranslationUnit {
                id: entry.id.clone(),
                key: Some(entry.id.clone()),
                context: entry.domain,
                segments: vec![Segment {
                    id: "s1".to_string(),
                    unit_id: Some(entry.id),
                    source: RichText::plain(src),
                    target: trg,
                    state: SegmentState::Translated,
                    sub_state: None,
                    locked: false,
                    approved: true,
                    match_origin: Some(MatchOrigin::Glossary),
                    match_score: Some(100),
                    notes: Vec::new(),
                    metadata: BTreeMap::new(),
                }],
                notes: Vec::new(),
                plurals: None,
                max_length: None,
                max_width_px: None,
                translate: true,
                metadata: BTreeMap::new(),
            }
        })
        .collect();

    Ok(Document {
        id: "tbx-doc".to_string(),
        source_format: SourceFormat::TbxV3,
        source_locale: g.source_locale,
        target_locale,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "glossary.tbx".to_string(),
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

/// Emit a unified `Document` as TBX v3 XML.
pub fn emit_tbx_doc(doc: &Document) -> String {
    let trg_lang = doc
        .target_locale
        .clone()
        .unwrap_or_else(|| LocaleId::parse("de").expect("valid fallback locale"));
    let entries = doc
        .all_segments()
        .map(|(_, unit, seg)| {
            let mut terms = vec![GlossaryTerm {
                locale: doc.source_locale.clone(),
                term: seg.source.plain_text(),
                part_of_speech: None,
                case_sensitive: false,
                forbidden: false,
                definition: None,
                context: None,
                notes: Vec::new(),
            }];
            if let Some(ref trg) = seg.target {
                terms.push(GlossaryTerm {
                    locale: trg_lang.clone(),
                    term: trg.plain_text(),
                    part_of_speech: None,
                    case_sensitive: false,
                    forbidden: false,
                    definition: None,
                    context: None,
                    notes: Vec::new(),
                });
            }
            GlossaryEntry {
                id: unit.id.clone(),
                domain: unit.context.clone(),
                definition: None,
                terms,
                metadata: BTreeMap::new(),
            }
        })
        .collect();
    let glossary = Glossary {
        id: doc.id.clone(),
        name: "Bifolio Glossary".to_string(),
        source_locale: doc.source_locale.clone(),
        entries,
    };
    emit_tbx_glossary(&glossary)
}
