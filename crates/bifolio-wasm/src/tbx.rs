//! ISO 30042 TBX v3 glossary parser for WebAssembly studio LQA checks.
//!
//! Properly defers term emission until `</termSec>` or `</tig>` so trailing
//! `<termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>`
//! flags are attached to the term as `forbidden = true`.

use std::collections::BTreeMap;

use bifolio_core::{Glossary, GlossaryEntry, GlossaryTerm, LocaleId};
use quick_xml::Reader;
use quick_xml::events::Event;

fn attr_value(e: &quick_xml::events::BytesStart<'_>, name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref());
        if key == name || key.ends_with(&format!(":{name}")) {
            return Some(attr.unescape_value().unwrap_or_default().into_owned());
        }
    }
    None
}

fn is_forbidden_status(val: &str) -> bool {
    let lower = val.trim().to_ascii_lowercase();
    lower.contains("notrecommended")
        || lower.contains("forbidden")
        || lower.contains("superseded")
        || lower.contains("do not use")
        || lower.contains("dnu")
}

/// Parse a TBX v3 / TBX-Basic XML document into a `bifolio_core::Glossary`.
pub fn parse_tbx_for_wasm(xml: &str) -> Result<Glossary, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut entries = Vec::new();
    let mut source_locale = LocaleId::parse("en").map_err(|e| e.to_string())?;
    let mut glossary_name = "Browser TBX Glossary".to_string();

    let mut cur_entry_id: Option<String> = None;
    let mut cur_domain: Option<String> = None;
    let mut cur_definition: Option<String> = None;
    let mut cur_terms: Vec<GlossaryTerm> = Vec::new();

    let mut cur_lang = source_locale.clone();
    let mut cur_term_text: Option<String> = None;
    let mut cur_pos: Option<String> = None;
    let mut cur_forbidden = false;
    let mut cur_notes: Vec<String> = Vec::new();

    let mut in_title = false;
    let mut in_term = false;
    let mut in_term_note = false;
    let mut cur_note_type = String::new();
    let mut in_descrip = false;
    let mut cur_descrip_type = String::new();
    let mut text_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                match name.as_str() {
                    "tbx" => {
                        if let Some(lang) = attr_value(e, "lang")
                            && let Ok(parsed) = LocaleId::parse(&lang)
                        {
                            source_locale = parsed;
                        }
                    }
                    "title" => {
                        in_title = true;
                        text_buf.clear();
                    }
                    "conceptEntry" | "termEntry" => {
                        cur_entry_id = Some(
                            attr_value(e, "id")
                                .unwrap_or_else(|| format!("concept-{}", entries.len() + 1)),
                        );
                        cur_domain = None;
                        cur_definition = None;
                        cur_terms.clear();
                    }
                    "langSec" | "langSet" => {
                        if let Some(lang) = attr_value(e, "lang")
                            && let Ok(parsed) = LocaleId::parse(&lang)
                        {
                            cur_lang = parsed;
                        }
                    }
                    "termSec" | "tig" | "ntig" => {
                        cur_term_text = None;
                        cur_pos = None;
                        cur_forbidden = false;
                        cur_notes.clear();
                    }
                    "term" => {
                        in_term = true;
                        text_buf.clear();
                    }
                    "termNote" => {
                        in_term_note = true;
                        cur_note_type = attr_value(e, "type").unwrap_or_default();
                        text_buf.clear();
                    }
                    "descrip" => {
                        in_descrip = true;
                        cur_descrip_type = attr_value(e, "type").unwrap_or_default();
                        text_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) => {
                if in_title || in_term || in_term_note || in_descrip {
                    text_buf.push_str(&e.unescape().unwrap_or_default());
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                match name.as_str() {
                    "title" => {
                        let t = text_buf.trim();
                        if !t.is_empty() {
                            glossary_name = t.to_string();
                        }
                        in_title = false;
                        text_buf.clear();
                    }
                    "term" => {
                        let t = text_buf.trim();
                        if !t.is_empty() {
                            cur_term_text = Some(t.to_string());
                        }
                        in_term = false;
                        text_buf.clear();
                    }
                    "termNote" => {
                        let v = text_buf.trim().to_string();
                        match cur_note_type.as_str() {
                            "administrativeStatus" | "normativeAuthorization" => {
                                if is_forbidden_status(&v) {
                                    cur_forbidden = true;
                                }
                            }
                            "partOfSpeech" => {
                                if !v.is_empty() {
                                    cur_pos = Some(v);
                                }
                            }
                            _ => {
                                if !v.is_empty() {
                                    cur_notes.push(v);
                                }
                            }
                        }
                        in_term_note = false;
                        cur_note_type.clear();
                        text_buf.clear();
                    }
                    "descrip" => {
                        let v = text_buf.trim().to_string();
                        if !v.is_empty() {
                            match cur_descrip_type.as_str() {
                                "subjectField" | "domain" => cur_domain = Some(v),
                                "definition" => cur_definition = Some(v),
                                _ => {}
                            }
                        }
                        in_descrip = false;
                        cur_descrip_type.clear();
                        text_buf.clear();
                    }
                    "termSec" | "tig" | "ntig" => {
                        if let Some(term) = cur_term_text.take() {
                            cur_terms.push(GlossaryTerm {
                                locale: cur_lang.clone(),
                                term,
                                part_of_speech: cur_pos.take(),
                                case_sensitive: false,
                                forbidden: cur_forbidden,
                                definition: None,
                                context: None,
                                notes: std::mem::take(&mut cur_notes),
                            });
                        }
                        cur_forbidden = false;
                    }
                    "conceptEntry" | "termEntry" => {
                        if let Some(id) = cur_entry_id.take()
                            && !cur_terms.is_empty()
                        {
                            entries.push(GlossaryEntry {
                                id,
                                domain: cur_domain.take(),
                                definition: cur_definition.take(),
                                terms: std::mem::take(&mut cur_terms),
                                metadata: BTreeMap::new(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(format!("invalid TBX XML: {err}")),
            _ => {}
        }
    }

    Ok(Glossary {
        id: "wasm-tbx".to_string(),
        name: glossary_name,
        source_locale,
        entries,
    })
}
