//! TBX v3 terminology parser, writer, and fast in-memory glossary matcher.

use std::collections::{BTreeMap, HashMap};

use bifolio_core::{BifolioError, Glossary, GlossaryEntry, GlossaryTerm, LocaleId, Result};
use quick_xml::Reader;
use quick_xml::events::Event;

/// Matched glossary hit within a source segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlossaryMatch {
    /// Matched `GlossaryEntry::id`.
    pub entry_id: String,
    /// Matched source term string.
    pub source_term: String,
    /// Byte offset range `(start, end)` inside the inspected source text.
    pub span: (usize, usize),
    /// Approved target-locale translations for this concept.
    pub target_terms: Vec<String>,
    /// Forbidden / Do-Not-Use target terms for this concept.
    pub forbidden_target_terms: Vec<String>,
    /// Optional concept domain.
    pub domain: Option<String>,
}

/// Indexed glossary for fast terminology lookup over source segments.
#[derive(Debug, Default)]
pub struct GlossaryIndex {
    entries: Vec<GlossaryEntry>,
    /// Map from lowercased first token -> indices into `entries` and term index.
    by_first_word: HashMap<String, Vec<(usize, usize)>>,
}

impl GlossaryIndex {
    /// Compile a `Glossary` into a fast lookup index for `source_locale`.
    pub fn build(glossary: &Glossary) -> Self {
        let mut by_first_word: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
        for (ei, entry) in glossary.entries.iter().enumerate() {
            for (ti, term) in entry.terms.iter().enumerate() {
                if !term.locale.same_language(&glossary.source_locale) || term.forbidden {
                    continue;
                }
                if let Some(first) = first_token_lower(&term.term) {
                    by_first_word.entry(first).or_default().push((ei, ti));
                }
            }
        }
        Self {
            entries: glossary.entries.clone(),
            by_first_word,
        }
    }

    /// Find all glossary terms present in `source_text` for `target_locale` (optional `domain`).
    pub fn find_matches(
        &self,
        source_text: &str,
        target_locale: &LocaleId,
        domain: Option<&str>,
    ) -> Vec<GlossaryMatch> {
        let mut matches = Vec::new();
        let mut seen: BTreeMap<(usize, usize, usize), ()> = BTreeMap::new();
        let lower_source = source_text.to_lowercase();

        for (byte_pos, tok_lower) in token_spans_lower(&lower_source) {
            let Some(candidates) = self.by_first_word.get(tok_lower) else {
                continue;
            };
            for &(ei, ti) in candidates {
                let entry = &self.entries[ei];
                if let Some(d) = domain
                    && let Some(ref ed) = entry.domain
                    && ed != d
                {
                    continue;
                }
                let src_term = &entry.terms[ti];
                let matched_end = if src_term.case_sensitive {
                    if source_text.is_char_boundary(byte_pos)
                        && source_text[byte_pos..].starts_with(&src_term.term)
                    {
                        let end = byte_pos + src_term.term.len();
                        if is_boundary(source_text, byte_pos, end) {
                            Some(end)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    let needle_lower = src_term.term.to_lowercase();
                    if lower_source[byte_pos..].starts_with(&needle_lower) {
                        let end = byte_pos + needle_lower.len();
                        if is_boundary(&lower_source, byte_pos, end) {
                            Some(end)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };

                if let Some(end) = matched_end
                    && seen.insert((ei, byte_pos, end), ()).is_none()
                {
                    let mut target_terms = Vec::new();
                    let mut forbidden_target_terms = Vec::new();
                    for t in &entry.terms {
                        if t.locale.same_language(target_locale) {
                            if t.forbidden {
                                forbidden_target_terms.push(t.term.clone());
                            } else {
                                target_terms.push(t.term.clone());
                            }
                        }
                    }
                    matches.push(GlossaryMatch {
                        entry_id: entry.id.clone(),
                        source_term: src_term.term.clone(),
                        span: (byte_pos, end),
                        target_terms,
                        forbidden_target_terms,
                        domain: entry.domain.clone(),
                    });
                }
            }
        }

        matches.sort_by_key(|m| (m.span.0, std::cmp::Reverse(m.span.1)));
        matches
    }
}

/// Parse a TBX v3 (or TBX v2 `termEntry`) XML document into `bifolio_core::Glossary`.
pub fn parse_tbx(xml: &str) -> Result<Glossary> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut source_locale = LocaleId::parse("en")?;
    let mut glossary_name = "Bifolio Glossary".to_string();
    let mut entries = Vec::new();

    let mut cur_entry: Option<GlossaryEntry> = None;
    let mut cur_lang: Option<LocaleId> = None;
    let mut cur_term: Option<GlossaryTerm> = None;
    let mut cur_tag = String::new();
    let mut cur_attr_type: Option<String> = None;
    let mut entry_seq = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                cur_tag = name.clone();
                cur_attr_type = None;
                for attr in e.attributes().flatten() {
                    let k = attr.key.local_name();
                    if let Ok(v) = attr.unescape_value() {
                        match (name.as_str(), k.as_ref()) {
                            ("tbx" | "martif", b"lang") => {
                                if let Ok(loc) = LocaleId::parse(&v) {
                                    source_locale = loc;
                                }
                            }
                            ("conceptEntry" | "termEntry", b"id") => {
                                entry_seq += 1;
                                cur_entry = Some(GlossaryEntry {
                                    id: v.into_owned(),
                                    domain: None,
                                    definition: None,
                                    terms: Vec::new(),
                                    metadata: BTreeMap::new(),
                                });
                            }
                            ("langSec" | "langSet", b"lang") => {
                                cur_lang = LocaleId::parse(&v).ok();
                            }
                            ("termSec" | "tig" | "ntig", _) => {}
                            (_, b"type") => {
                                cur_attr_type = Some(v.into_owned());
                            }
                            _ => {}
                        }
                    }
                }
                if matches!(name.as_str(), "conceptEntry" | "termEntry") && cur_entry.is_none() {
                    entry_seq += 1;
                    cur_entry = Some(GlossaryEntry {
                        id: format!("c{entry_seq}"),
                        domain: None,
                        definition: None,
                        terms: Vec::new(),
                        metadata: BTreeMap::new(),
                    });
                }
                if matches!(name.as_str(), "termSec" | "tig" | "ntig")
                    && let Some(ref lang) = cur_lang
                {
                    cur_term = Some(GlossaryTerm {
                        locale: lang.clone(),
                        term: String::new(),
                        part_of_speech: None,
                        case_sensitive: false,
                        forbidden: false,
                        definition: None,
                        context: None,
                        notes: Vec::new(),
                    });
                }
            }
            Ok(Event::Text(e)) => {
                let text = e.unescape().unwrap_or_default().into_owned();
                if text.is_empty() {
                    continue;
                }
                match cur_tag.as_str() {
                    "title" => glossary_name = text,
                    "term" => {
                        if let Some(ref mut t) = cur_term {
                            t.term = text;
                        }
                    }
                    "termNote" => {
                        if let Some(ref mut t) = cur_term {
                            match cur_attr_type.as_deref() {
                                Some("partOfSpeech") => t.part_of_speech = Some(text),
                                Some("administrativeStatus" | "normativeAuthorization") => {
                                    let low = text.to_ascii_lowercase();
                                    if low.starts_with("deprecated")
                                        || low.starts_with("notrecommended")
                                        || low.starts_with("forbidden")
                                        || low.starts_with("superseded")
                                    {
                                        t.forbidden = true;
                                    }
                                }
                                Some("caseSensitive") => {
                                    t.case_sensitive = text.eq_ignore_ascii_case("true")
                                        || text.eq_ignore_ascii_case("yes");
                                }
                                _ => t.notes.push(text),
                            }
                        }
                    }
                    "descrip" => match cur_attr_type.as_deref() {
                        Some("subjectField" | "domain") => {
                            if let Some(ref mut entry) = cur_entry {
                                entry.domain = Some(text);
                            }
                        }
                        Some("definition") => {
                            if let Some(ref mut t) = cur_term {
                                t.definition = Some(text);
                            } else if let Some(ref mut entry) = cur_entry {
                                entry.definition = Some(text);
                            }
                        }
                        Some("context") => {
                            if let Some(ref mut t) = cur_term {
                                t.context = Some(text);
                            }
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                match name.as_str() {
                    "termSec" | "tig" | "ntig" => {
                        if let (Some(entry), Some(term)) = (cur_entry.as_mut(), cur_term.take())
                            && !term.term.is_empty()
                        {
                            entry.terms.push(term);
                        }
                    }
                    "langSec" | "langSet" => {
                        cur_lang = None;
                    }
                    "conceptEntry" | "termEntry" => {
                        if let Some(entry) = cur_entry.take() {
                            entries.push(entry);
                        }
                    }
                    _ => {}
                }
                cur_tag.clear();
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

    Ok(Glossary {
        id: "tbx-glossary".to_string(),
        name: glossary_name,
        source_locale,
        entries,
    })
}

fn first_token_lower(s: &str) -> Option<String> {
    let lower = s.to_lowercase();
    token_spans_lower(&lower)
        .into_iter()
        .next()
        .map(|(_, tok)| tok.to_string())
}

fn token_spans_lower(s: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in s.char_indices() {
        if ch.is_alphanumeric() {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(st) = start.take() {
            out.push((st, &s[st..idx]));
        }
    }
    if let Some(st) = start {
        out.push((st, &s[st..]));
    }
    out
}

fn is_boundary(haystack: &str, start: usize, end: usize) -> bool {
    let before_ok = haystack[..start]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric());
    let after_ok = haystack[end..]
        .chars()
        .next()
        .is_none_or(|c| !c.is_alphanumeric());
    before_ok && after_ok
}
