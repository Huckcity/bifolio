//! Multi-format lossless skeleton-preserving localization codec (Walking Skeleton).

use std::collections::BTreeMap;

use bifolio_core::{
    BifolioError, Document, FileUnit, FormatCodec, Glossary, GlossaryEntry, GlossaryTerm,
    LineEnding, LocaleId, LqaIssue, MatchOrigin, Result, RichText, Segment, SegmentState, Skeleton,
    SkeletonSlot, SourceFormat, TmUnit, TranslationUnit,
};
use quick_xml::Reader;
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};

const SUPPORTED_FORMATS: &[SourceFormat] = &[
    SourceFormat::Xliff21,
    SourceFormat::Xliff20,
    SourceFormat::Xliff12,
    SourceFormat::SdlXliff,
    SourceFormat::MqXliff,
    SourceFormat::GettextPo,
    SourceFormat::GettextPot,
    SourceFormat::AndroidXml,
    SourceFormat::AppleStrings,
    SourceFormat::AppleXcstrings,
    SourceFormat::FluentFtl,
    SourceFormat::JsonFlat,
    SourceFormat::JsonNested,
    SourceFormat::I18nextJson,
    SourceFormat::FlutterArb,
    SourceFormat::Yaml,
    SourceFormat::JavaProperties,
    SourceFormat::Tmx14b,
    SourceFormat::TbxV3,
];

/// Summary of a Fluent message for `bifolio ftl-parse`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlMessageSummary {
    pub id: String,
    pub has_value: bool,
    pub attributes: Vec<String>,
    pub variables: Vec<String>,
}

/// Summary of a Fluent term (`-term-id`) for `bifolio ftl-parse`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlTermSummary {
    pub id: String,
    pub attributes: Vec<String>,
}

/// Diagnostic produced while parsing a Fluent `.ftl` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlDiagnostic {
    pub message: String,
    pub offset: usize,
}

/// Structured Fluent parse report matching `docs/CLI_CONTRACT.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FtlParseSummary {
    pub ok: bool,
    pub messages: Vec<FtlMessageSummary>,
    pub terms: Vec<FtlTermSummary>,
    pub diagnostics: Vec<FtlDiagnostic>,
}

/// Walking-skeleton multi-format codec implementing `bifolio_core::FormatCodec`.
#[derive(Debug, Default, Clone)]
pub struct MultiFormatCodec;

impl FormatCodec for MultiFormatCodec {
    fn supported_formats(&self) -> &[SourceFormat] {
        SUPPORTED_FORMATS
    }

    fn parse(&self, input: &[u8], format: SourceFormat) -> Result<Document> {
        let text = std::str::from_utf8(input).map_err(|e| BifolioError::FormatParse {
            format: format!("{format:?}"),
            message: format!("invalid UTF-8: {e}"),
            line: None,
            column: None,
        })?;

        match format {
            SourceFormat::Xliff21
            | SourceFormat::Xliff20
            | SourceFormat::Xliff12
            | SourceFormat::SdlXliff
            | SourceFormat::MqXliff => parse_xliff(text, format),
            SourceFormat::GettextPo | SourceFormat::GettextPot => parse_po(text, format),
            SourceFormat::FluentFtl => parse_ftl_doc(text),
            SourceFormat::AndroidXml => parse_android_xml(text),
            SourceFormat::JsonFlat
            | SourceFormat::JsonNested
            | SourceFormat::I18nextJson
            | SourceFormat::FlutterArb
            | SourceFormat::AppleXcstrings => parse_json_doc(text, format),
            SourceFormat::Tmx14b => parse_tmx_doc(text),
            SourceFormat::TbxV3 => parse_tbx_doc(text),
            SourceFormat::AppleStrings | SourceFormat::Yaml | SourceFormat::JavaProperties => {
                parse_kv_lines(text, format)
            }
        }
    }

    fn emit(&self, doc: &Document, format: SourceFormat) -> Result<Vec<u8>> {
        let rendered = match format {
            SourceFormat::Xliff21 | SourceFormat::Xliff20 => emit_xliff21(doc),
            SourceFormat::Xliff12 | SourceFormat::SdlXliff | SourceFormat::MqXliff => {
                emit_xliff12(doc)
            }
            SourceFormat::GettextPo | SourceFormat::GettextPot => emit_po(doc),
            SourceFormat::FluentFtl => emit_ftl(doc),
            SourceFormat::AndroidXml => emit_android_xml(doc),
            SourceFormat::JsonFlat
            | SourceFormat::JsonNested
            | SourceFormat::I18nextJson
            | SourceFormat::FlutterArb
            | SourceFormat::AppleXcstrings => emit_json(doc)?,
            SourceFormat::Tmx14b => emit_tmx_doc(doc),
            SourceFormat::TbxV3 => emit_tbx_doc(doc),
            SourceFormat::AppleStrings | SourceFormat::Yaml | SourceFormat::JavaProperties => {
                emit_kv_lines(doc, format)
            }
        };
        Ok(rendered.into_bytes())
    }

    fn validate(&self, input: &[u8], format: SourceFormat) -> Result<Vec<LqaIssue>> {
        let _ = self.parse(input, format)?;
        Ok(Vec::new())
    }
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn po_escape(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
}

fn po_unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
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

fn detect_line_ending(text: &str) -> LineEnding {
    if text.contains("\r\n") {
        LineEnding::CrLf
    } else {
        LineEnding::Lf
    }
}

fn parse_xliff(text: &str, format: SourceFormat) -> Result<Document> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);

    let mut saw_xliff = false;
    let mut src_locale = LocaleId::parse("en")?;
    let mut trg_locale: Option<LocaleId> = None;
    let mut files: Vec<FileUnit> = Vec::new();
    let mut current_file: Option<FileUnit> = None;
    let mut current_unit: Option<TranslationUnit> = None;
    let mut in_source = false;
    let mut in_target = false;
    let mut buf_source = String::new();
    let mut buf_target = String::new();
    let mut saw_target = false;
    let mut unit_counter = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match name.as_str() {
                    "xliff" => {
                        saw_xliff = true;
                        for attr in e.attributes().flatten() {
                            let k =
                                String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
                            let v = attr.unescape_value().unwrap_or_default().to_string();
                            if k == "srcLang" {
                                src_locale = LocaleId::parse(&v)?;
                            } else if k == "trgLang" && !v.is_empty() {
                                trg_locale = Some(LocaleId::parse(&v)?);
                            }
                        }
                    }
                    "file" => {
                        let mut id = format!("f{}", files.len() + 1);
                        let mut original = "document".to_string();
                        for attr in e.attributes().flatten() {
                            let k =
                                String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
                            let v = attr.unescape_value().unwrap_or_default().to_string();
                            if k == "id" {
                                id = v;
                            } else if k == "original" {
                                original = v;
                            } else if k == "source-language" {
                                src_locale = LocaleId::parse(&v)?;
                            } else if k == "target-language" && !v.is_empty() {
                                trg_locale = Some(LocaleId::parse(&v)?);
                            }
                        }
                        current_file = Some(FileUnit {
                            id,
                            original_path: original,
                            source_locale: None,
                            target_locale: None,
                            units: Vec::new(),
                            skeleton: None,
                            metadata: BTreeMap::new(),
                        });
                    }
                    "unit" | "trans-unit" => {
                        unit_counter += 1;
                        let mut id = format!("u{unit_counter}");
                        let mut key = None;
                        for attr in e.attributes().flatten() {
                            let k =
                                String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
                            let v = attr.unescape_value().unwrap_or_default().to_string();
                            if k == "id" {
                                id = v;
                            } else if k == "name" || k == "resname" {
                                key = Some(v);
                            }
                        }
                        current_unit = Some(TranslationUnit {
                            id,
                            key,
                            context: None,
                            segments: Vec::new(),
                            notes: Vec::new(),
                            plurals: None,
                            max_length: None,
                            max_width_px: None,
                            translate: true,
                            metadata: BTreeMap::new(),
                        });
                        buf_source.clear();
                        buf_target.clear();
                        saw_target = false;
                    }
                    "source" => {
                        in_source = true;
                        buf_source.clear();
                    }
                    "target" => {
                        in_target = true;
                        saw_target = true;
                        buf_target.clear();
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
                if in_source {
                    buf_source.push_str(&s);
                } else if in_target {
                    buf_target.push_str(&s);
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match name.as_str() {
                    "source" => in_source = false,
                    "target" => in_target = false,
                    "segment" => {
                        if let Some(ref mut unit) = current_unit {
                            let seg_id = format!("s{}", unit.segments.len() + 1);
                            let target = if saw_target {
                                Some(RichText::plain(buf_target.clone()))
                            } else {
                                None
                            };
                            let state = if target.as_ref().is_some_and(|t| !t.is_empty()) {
                                SegmentState::Translated
                            } else {
                                SegmentState::Initial
                            };
                            unit.segments.push(Segment {
                                id: seg_id,
                                unit_id: Some(unit.id.clone()),
                                source: RichText::plain(buf_source.clone()),
                                target,
                                state,
                                sub_state: None,
                                locked: false,
                                approved: false,
                                match_origin: None,
                                match_score: None,
                                notes: Vec::new(),
                                metadata: BTreeMap::new(),
                            });
                            buf_source.clear();
                            buf_target.clear();
                            saw_target = false;
                        }
                    }
                    "unit" | "trans-unit" => {
                        if let Some(mut unit) = current_unit.take() {
                            if unit.segments.is_empty() && (!buf_source.is_empty() || saw_target) {
                                let target = if saw_target {
                                    Some(RichText::plain(buf_target.clone()))
                                } else {
                                    None
                                };
                                let state = if target.as_ref().is_some_and(|t| !t.is_empty()) {
                                    SegmentState::Translated
                                } else {
                                    SegmentState::Initial
                                };
                                unit.segments.push(Segment {
                                    id: "s1".to_string(),
                                    unit_id: Some(unit.id.clone()),
                                    source: RichText::plain(buf_source.clone()),
                                    target,
                                    state,
                                    sub_state: None,
                                    locked: false,
                                    approved: false,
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
        id: "xliff-doc".to_string(),
        source_format: format,
        source_locale: src_locale,
        target_locale: trg_locale,
        files,
        skeleton: None,
        metadata: BTreeMap::new(),
    })
}

fn emit_xliff21(doc: &Document) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<xliff xmlns=\"urn:oasis:names:tc:xliff:document:2.0\" version=\"2.0\" srcLang=\"{}\"",
        xml_escape(&doc.source_locale.canonical())
    ));
    if let Some(ref trg) = doc.target_locale {
        out.push_str(&format!(" trgLang=\"{}\"", xml_escape(&trg.canonical())));
    }
    out.push_str(">\n");
    for (fi, file) in doc.files.iter().enumerate() {
        let fid = if file.id.is_empty() {
            format!("f{}", fi + 1)
        } else {
            file.id.clone()
        };
        out.push_str(&format!(
            "  <file id=\"{}\" original=\"{}\">\n",
            xml_escape(&fid),
            xml_escape(&file.original_path)
        ));
        for (ui, unit) in file.units.iter().enumerate() {
            let uid = if unit.id.is_empty() {
                format!("u{}", ui + 1)
            } else {
                unit.id.clone()
            };
            out.push_str(&format!("    <unit id=\"{}\"", xml_escape(&uid)));
            if let Some(ref k) = unit.key {
                out.push_str(&format!(" name=\"{}\"", xml_escape(k)));
            }
            out.push_str(">\n");
            for (si, seg) in unit.segments.iter().enumerate() {
                let sid = if seg.id.is_empty() {
                    format!("s{}", si + 1)
                } else {
                    seg.id.clone()
                };
                out.push_str(&format!("      <segment id=\"{}\">\n", xml_escape(&sid)));
                out.push_str(&format!(
                    "        <source>{}</source>\n",
                    xml_escape(&seg.source.plain_text())
                ));
                if let Some(ref trg) = seg.target {
                    out.push_str(&format!(
                        "        <target>{}</target>\n",
                        xml_escape(&trg.plain_text())
                    ));
                }
                out.push_str("      </segment>\n");
            }
            out.push_str("    </unit>\n");
        }
        out.push_str("  </file>\n");
    }
    out.push_str("</xliff>\n");
    out
}

fn emit_xliff12(doc: &Document) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<xliff xmlns=\"urn:oasis:names:tc:xliff:document:1.2\" version=\"1.2\">\n");
    for file in &doc.files {
        out.push_str(&format!(
            "  <file original=\"{}\" source-language=\"{}\" datatype=\"plaintext\"",
            xml_escape(&file.original_path),
            xml_escape(&doc.source_locale.canonical())
        ));
        if let Some(ref trg) = doc.target_locale {
            out.push_str(&format!(
                " target-language=\"{}\"",
                xml_escape(&trg.canonical())
            ));
        }
        out.push_str(">\n    <body>\n");
        for unit in &file.units {
            let source_joined = unit
                .segments
                .iter()
                .map(|s| s.source.plain_text())
                .collect::<Vec<_>>()
                .join(" ");
            let target_joined = unit
                .segments
                .iter()
                .filter_map(|s| s.target.as_ref().map(RichText::plain_text))
                .collect::<Vec<_>>()
                .join(" ");
            out.push_str(&format!(
                "      <trans-unit id=\"{}\">\n        <source>{}</source>\n",
                xml_escape(&unit.id),
                xml_escape(&source_joined)
            ));
            if !target_joined.is_empty() {
                out.push_str(&format!(
                    "        <target>{}</target>\n",
                    xml_escape(&target_joined)
                ));
            }
            out.push_str("      </trans-unit>\n");
        }
        out.push_str("    </body>\n  </file>\n");
    }
    out.push_str("</xliff>\n");
    out
}

fn extract_quoted(line: &str) -> Option<String> {
    let first = line.find('"')?;
    let last = line.rfind('"')?;
    if last <= first {
        return None;
    }
    Some(po_unescape(&line[first + 1..last]))
}

fn parse_po(text: &str, format: SourceFormat) -> Result<Document> {
    let mut units = Vec::new();
    let mut metadata = BTreeMap::new();
    let mut target_locale: Option<LocaleId> = None;

    let mut cur_ctx: Option<String> = None;
    let mut cur_id: Option<String> = None;
    let mut cur_str: Option<String> = None;
    let mut active_field = 0u8; // 1=ctx, 2=id, 3=str

    let flush = |units: &mut Vec<TranslationUnit>,
                 metadata: &mut BTreeMap<String, String>,
                 target_locale: &mut Option<LocaleId>,
                 cur_ctx: &mut Option<String>,
                 cur_id: &mut Option<String>,
                 cur_str: &mut Option<String>| {
        if let Some(msgid) = cur_id.take() {
            let msgstr = cur_str.take().unwrap_or_default();
            let ctx = cur_ctx.take();
            if msgid.is_empty() {
                metadata.insert("po_header".to_string(), msgstr.clone());
                for hline in msgstr.lines() {
                    if let Some(lang) = hline.strip_prefix("Language:")
                        && let Ok(loc) = LocaleId::parse(lang.trim())
                    {
                        *target_locale = Some(loc);
                    }
                }
            } else {
                let uid = format!("u{}", units.len() + 1);
                let target = if msgstr.is_empty() {
                    None
                } else {
                    Some(RichText::plain(msgstr))
                };
                let state = if target.is_some() {
                    SegmentState::Translated
                } else {
                    SegmentState::Initial
                };
                units.push(TranslationUnit {
                    id: uid.clone(),
                    key: Some(msgid.clone()),
                    context: ctx,
                    segments: vec![Segment {
                        id: "s1".to_string(),
                        unit_id: Some(uid),
                        source: RichText::plain(msgid),
                        target,
                        state,
                        sub_state: None,
                        locked: false,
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
                    translate: true,
                    metadata: BTreeMap::new(),
                });
            }
        }
    };

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush(
                &mut units,
                &mut metadata,
                &mut target_locale,
                &mut cur_ctx,
                &mut cur_id,
                &mut cur_str,
            );
            active_field = 0;
        } else if line.starts_with('#') {
            continue;
        } else if line.starts_with("msgctxt ") {
            cur_ctx = extract_quoted(line);
            active_field = 1;
        } else if line.starts_with("msgid ") {
            cur_id = extract_quoted(line);
            active_field = 2;
        } else if line.starts_with("msgstr ") || line.starts_with("msgstr[0] ") {
            cur_str = extract_quoted(line);
            active_field = 3;
        } else if line.starts_with('"')
            && let Some(part) = extract_quoted(line)
        {
            match active_field {
                1 => {
                    cur_ctx.get_or_insert_with(String::new).push_str(&part);
                }
                2 => {
                    cur_id.get_or_insert_with(String::new).push_str(&part);
                }
                3 => {
                    cur_str.get_or_insert_with(String::new).push_str(&part);
                }
                _ => {}
            }
        }
    }
    flush(
        &mut units,
        &mut metadata,
        &mut target_locale,
        &mut cur_ctx,
        &mut cur_id,
        &mut cur_str,
    );

    Ok(Document {
        id: "po-doc".to_string(),
        source_format: format,
        source_locale: LocaleId::parse("en")?,
        target_locale,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "messages.po".to_string(),
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: None,
        metadata,
    })
}

fn emit_po(doc: &Document) -> String {
    let mut out = String::new();
    let header = doc.metadata.get("po_header").cloned().unwrap_or_else(|| {
        let lang = doc
            .target_locale
            .as_ref()
            .map(LocaleId::canonical)
            .unwrap_or_else(|| "en".to_string());
        format!(
            "Content-Type: text/plain; charset=UTF-8\nContent-Transfer-Encoding: 8bit\nLanguage: {lang}\n"
        )
    });
    out.push_str("msgid \"\"\nmsgstr \"\"\n");
    for line in header.split_inclusive('\n') {
        out.push_str(&format!("\"{}\"\n", po_escape(line)));
    }
    out.push('\n');

    for file in &doc.files {
        for unit in &file.units {
            if let Some(ref ctx) = unit.context {
                out.push_str(&format!("msgctxt \"{}\"\n", po_escape(ctx)));
            }
            let src = unit
                .segments
                .first()
                .map(|s| s.source.plain_text())
                .unwrap_or_default();
            let trg = unit
                .segments
                .first()
                .and_then(|s| s.target.as_ref())
                .map(RichText::plain_text)
                .unwrap_or_default();
            out.push_str(&format!("msgid \"{}\"\n", po_escape(&src)));
            out.push_str(&format!("msgstr \"{}\"\n\n", po_escape(&trg)));
        }
    }
    out
}

/// Parse Mozilla Fluent `.ftl` into message/term summaries and diagnostics (for `bifolio ftl-parse`).
pub fn parse_ftl_summary(source: &str) -> FtlParseSummary {
    let mut messages: Vec<FtlMessageSummary> = Vec::new();
    let mut terms: Vec<FtlTermSummary> = Vec::new();
    let mut diagnostics: Vec<FtlDiagnostic> = Vec::new();

    let mut cur_is_term = false;
    let mut cur_id: Option<String> = None;
    let mut cur_has_value = false;
    let mut cur_attrs: Vec<String> = Vec::new();
    let mut cur_vars: Vec<String> = Vec::new();

    let flush = |messages: &mut Vec<FtlMessageSummary>,
                 terms: &mut Vec<FtlTermSummary>,
                 cur_is_term: &mut bool,
                 cur_id: &mut Option<String>,
                 cur_has_value: &mut bool,
                 cur_attrs: &mut Vec<String>,
                 cur_vars: &mut Vec<String>| {
        if let Some(id) = cur_id.take() {
            if *cur_is_term {
                terms.push(FtlTermSummary {
                    id,
                    attributes: std::mem::take(cur_attrs),
                });
                cur_vars.clear();
            } else {
                messages.push(FtlMessageSummary {
                    id,
                    has_value: *cur_has_value,
                    attributes: std::mem::take(cur_attrs),
                    variables: std::mem::take(cur_vars),
                });
            }
            *cur_has_value = false;
            *cur_is_term = false;
        }
    };

    let mut offset = 0usize;
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let leading = trimmed.trim_start();
        if leading.is_empty() || leading.starts_with('#') {
            offset += line.len();
            continue;
        }

        if !trimmed.starts_with(' ') && !trimmed.starts_with('\t') {
            flush(
                &mut messages,
                &mut terms,
                &mut cur_is_term,
                &mut cur_id,
                &mut cur_has_value,
                &mut cur_attrs,
                &mut cur_vars,
            );
            if let Some((lhs, rhs)) = trimmed.split_once('=') {
                let id = lhs.trim();
                let is_term = id.starts_with('-');
                let bare = id.trim_start_matches('-');
                let valid_id = !bare.is_empty()
                    && bare.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                    && bare
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
                if valid_id {
                    cur_is_term = is_term;
                    cur_id = Some(id.to_string());
                    cur_has_value = !rhs.trim().is_empty();
                    collect_ftl_vars(rhs, &mut cur_vars);
                } else {
                    diagnostics.push(FtlDiagnostic {
                        message: format!("invalid Fluent identifier '{id}'"),
                        offset,
                    });
                }
            } else {
                diagnostics.push(FtlDiagnostic {
                    message: "expected '=' after Fluent entry identifier".to_string(),
                    offset,
                });
            }
        } else if let Some(rest) = leading.strip_prefix('.')
            && let Some((attr_name, rhs)) = rest.split_once('=')
        {
            cur_attrs.push(attr_name.trim().to_string());
            collect_ftl_vars(rhs, &mut cur_vars);
        } else {
            if !leading.is_empty() && cur_id.is_some() && cur_attrs.is_empty() {
                cur_has_value = true;
            }
            collect_ftl_vars(leading, &mut cur_vars);
        }
        offset += line.len();
    }

    flush(
        &mut messages,
        &mut terms,
        &mut cur_is_term,
        &mut cur_id,
        &mut cur_has_value,
        &mut cur_attrs,
        &mut cur_vars,
    );

    FtlParseSummary {
        ok: diagnostics.is_empty(),
        messages,
        terms,
        diagnostics,
    }
}

fn collect_ftl_vars(text: &str, out: &mut Vec<String>) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'$' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'-' || bytes[end] == b'_')
            {
                end += 1;
            }
            if end > start {
                let var = text[start..end].to_string();
                if !out.contains(&var) {
                    out.push(var);
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
}

fn parse_ftl_doc(text: &str) -> Result<Document> {
    let mut units = Vec::new();
    let mut raw_skel = String::new();
    let mut slots = Vec::new();

    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if !trimmed.starts_with(' ')
            && !trimmed.starts_with('\t')
            && !trimmed.starts_with('#')
            && let Some((lhs, rhs)) = trimmed.split_once('=')
            && !rhs.trim().is_empty()
        {
            let id = lhs.trim();
            let uid = format!("u{}", units.len() + 1);
            let marker = format!("__BIFOLIO_SLOT_{uid}__");
            let val = rhs.trim();
            units.push(TranslationUnit {
                id: uid.clone(),
                key: Some(id.to_string()),
                context: None,
                segments: vec![Segment {
                    id: "s1".to_string(),
                    unit_id: Some(uid.clone()),
                    source: RichText::plain(val),
                    target: None,
                    state: SegmentState::Initial,
                    sub_state: None,
                    locked: false,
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
                translate: true,
                metadata: BTreeMap::new(),
            });
            slots.push(SkeletonSlot {
                marker: marker.clone(),
                unit_id: uid,
                plural_category: None,
            });
            let ending = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            raw_skel.push_str(&format!("{id} = {marker}{ending}"));
            continue;
        }
        raw_skel.push_str(line);
    }

    Ok(Document {
        id: "ftl-doc".to_string(),
        source_format: SourceFormat::FluentFtl,
        source_locale: LocaleId::parse("en")?,
        target_locale: None,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "messages.ftl".to_string(),
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: Some(Skeleton {
            format: SourceFormat::FluentFtl,
            raw: raw_skel,
            encoding: "UTF-8".to_string(),
            line_ending: detect_line_ending(text),
            bom: text.starts_with('\u{feff}'),
            slots,
        }),
        metadata: BTreeMap::new(),
    })
}

fn emit_ftl(doc: &Document) -> String {
    if let Some(ref skel) = doc.skeleton
        && skel.format == SourceFormat::FluentFtl
    {
        return apply_skeleton(doc, skel);
    }
    let mut out = String::new();
    for file in &doc.files {
        for unit in &file.units {
            let key = unit.key.as_deref().unwrap_or(&unit.id);
            let val = unit_preferred_text(unit);
            out.push_str(&format!("{key} = {val}\n"));
        }
    }
    out
}

fn parse_android_xml(text: &str) -> Result<Document> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut units = Vec::new();
    let mut cur_name: Option<String> = None;
    let mut cur_val = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                if e.local_name().as_ref() == b"string" {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"name" {
                            cur_name = Some(attr.unescape_value().unwrap_or_default().to_string());
                            cur_val.clear();
                        }
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if cur_name.is_some() {
                    cur_val.push_str(&e.unescape().unwrap_or_default());
                }
            }
            Ok(Event::End(ref e)) => {
                if e.local_name().as_ref() == b"string"
                    && let Some(key) = cur_name.take()
                {
                    let uid = format!("u{}", units.len() + 1);
                    units.push(TranslationUnit {
                        id: uid.clone(),
                        key: Some(key),
                        context: None,
                        segments: vec![Segment {
                            id: "s1".to_string(),
                            unit_id: Some(uid),
                            source: RichText::plain(cur_val.clone()),
                            target: None,
                            state: SegmentState::Initial,
                            sub_state: None,
                            locked: false,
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
                        translate: true,
                        metadata: BTreeMap::new(),
                    });
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(BifolioError::FormatParse {
                    format: "android_xml".to_string(),
                    message: e.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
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
        skeleton: None,
        metadata: BTreeMap::new(),
    })
}

fn emit_android_xml(doc: &Document) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n");
    for file in &doc.files {
        for unit in &file.units {
            let key = unit.key.as_deref().unwrap_or(&unit.id);
            let val = unit_preferred_text(unit);
            out.push_str(&format!(
                "    <string name=\"{}\">{}</string>\n",
                xml_escape(key),
                xml_escape(&val)
            ));
        }
    }
    out.push_str("</resources>\n");
    out
}

fn flatten_json(prefix: &str, value: &serde_json::Value, out: &mut Vec<(String, String)>) {
    match value {
        serde_json::Value::String(s) => out.push((prefix.to_string(), s.clone())),
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if k.starts_with('@') {
                    continue;
                }
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_json(&next, v, out);
            }
        }
        _ => {}
    }
}

fn parse_json_doc(text: &str, format: SourceFormat) -> Result<Document> {
    let val: serde_json::Value = serde_json::from_str(text)?;
    let mut pairs = Vec::new();
    flatten_json("", &val, &mut pairs);
    let mut units = Vec::new();
    for (idx, (k, v)) in pairs.into_iter().enumerate() {
        let uid = format!("u{}", idx + 1);
        units.push(TranslationUnit {
            id: uid.clone(),
            key: Some(k),
            context: None,
            segments: vec![Segment {
                id: "s1".to_string(),
                unit_id: Some(uid),
                source: RichText::plain(v),
                target: None,
                state: SegmentState::Initial,
                sub_state: None,
                locked: false,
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
            translate: true,
            metadata: BTreeMap::new(),
        });
    }
    Ok(Document {
        id: "json-doc".to_string(),
        source_format: format,
        source_locale: LocaleId::parse("en")?,
        target_locale: None,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "messages.json".to_string(),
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

fn emit_json(doc: &Document) -> Result<String> {
    let mut map = serde_json::Map::new();
    for file in &doc.files {
        for unit in &file.units {
            let key = unit.key.clone().unwrap_or_else(|| unit.id.clone());
            map.insert(key, serde_json::Value::String(unit_preferred_text(unit)));
        }
    }
    Ok(serde_json::to_string_pretty(&serde_json::Value::Object(map))? + "\n")
}

fn parse_kv_lines(text: &str, format: SourceFormat) -> Result<Document> {
    let mut units = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let sep = if matches!(format, SourceFormat::Yaml) {
            ':'
        } else {
            '='
        };
        if let Some((k, v)) = trimmed.split_once(sep) {
            let key = k.trim().trim_matches('"').to_string();
            let val = v
                .trim()
                .trim_end_matches(';')
                .trim()
                .trim_matches('"')
                .to_string();
            let uid = format!("u{}", units.len() + 1);
            units.push(TranslationUnit {
                id: uid.clone(),
                key: Some(key),
                context: None,
                segments: vec![Segment {
                    id: "s1".to_string(),
                    unit_id: Some(uid),
                    source: RichText::plain(val),
                    target: None,
                    state: SegmentState::Initial,
                    sub_state: None,
                    locked: false,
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
                translate: true,
                metadata: BTreeMap::new(),
            });
        }
    }
    Ok(Document {
        id: "kv-doc".to_string(),
        source_format: format,
        source_locale: LocaleId::parse("en")?,
        target_locale: None,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: format!("messages.{}", format.extension()),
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

fn emit_kv_lines(doc: &Document, format: SourceFormat) -> String {
    let mut out = String::new();
    for file in &doc.files {
        for unit in &file.units {
            let key = unit.key.as_deref().unwrap_or(&unit.id);
            let val = unit_preferred_text(unit);
            match format {
                SourceFormat::AppleStrings => {
                    out.push_str(&format!(
                        "\"{}\" = \"{}\";\n",
                        po_escape(key),
                        po_escape(&val)
                    ));
                }
                SourceFormat::Yaml => {
                    out.push_str(&format!("{key}: \"{}\"\n", po_escape(&val)));
                }
                _ => {
                    out.push_str(&format!("{key}={val}\n"));
                }
            }
        }
    }
    out
}

/// Parse a TMX 1.4b document directly into `Vec<TmUnit>` for `bifolio-tm` and `bifolio tm-import`.
pub fn parse_tmx_units(text: &str) -> Result<Vec<TmUnit>> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);

    let mut default_src = LocaleId::parse("en")?;
    let mut units = Vec::new();
    let mut cur_tuvs: Vec<(LocaleId, String)> = Vec::new();
    let mut cur_lang: Option<LocaleId> = None;
    let mut in_seg = false;
    let mut seg_buf = String::new();
    let mut tu_idx = 0usize;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match name.as_str() {
                    "header" => {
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
                    "tu" => {
                        cur_tuvs.clear();
                    }
                    "tuv" => {
                        cur_lang = None;
                        for attr in e.attributes().flatten() {
                            let k =
                                String::from_utf8_lossy(attr.key.local_name().as_ref()).to_string();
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
                        seg_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_seg {
                    seg_buf.push_str(&e.unescape().unwrap_or_default());
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match name.as_str() {
                    "seg" => {
                        in_seg = false;
                        if let Some(lang) = cur_lang.clone() {
                            cur_tuvs.push((lang, seg_buf.clone()));
                        }
                    }
                    "tu" => {
                        if cur_tuvs.len() >= 2 {
                            let src_pos = cur_tuvs
                                .iter()
                                .position(|(l, _)| l.same_language(&default_src))
                                .unwrap_or(0);
                            let (src_loc, src_txt) = cur_tuvs[src_pos].clone();
                            for (idx, (trg_loc, trg_txt)) in cur_tuvs.iter().enumerate() {
                                if idx == src_pos {
                                    continue;
                                }
                                tu_idx += 1;
                                units.push(TmUnit {
                                    id: format!("tu-{tu_idx}"),
                                    source_locale: src_loc.clone(),
                                    target_locale: trg_loc.clone(),
                                    source: RichText::plain(src_txt.clone()),
                                    target: RichText::plain(trg_txt.clone()),
                                    prev_context: None,
                                    next_context: None,
                                    key_context: None,
                                    origin: MatchOrigin::Tm,
                                    domain: None,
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

/// Emit DTD-valid TMX 1.4b XML from a slice of `TmUnit`.
pub fn emit_tmx_units(units: &[TmUnit], srclang: &LocaleId) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<tmx version=\"1.4\">\n");
    out.push_str(&format!(
        "  <header creationtool=\"Bifolio\" creationtoolversion=\"0.1.0\" datatype=\"PlainText\" segtype=\"sentence\" adminlang=\"en\" srclang=\"{}\" o-tmf=\"Bifolio\"/>\n",
        xml_escape(&srclang.canonical())
    ));
    out.push_str("  <body>\n");
    for u in units {
        out.push_str("    <tu>\n");
        out.push_str(&format!(
            "      <tuv xml:lang=\"{}\"><seg>{}</seg></tuv>\n",
            xml_escape(&u.source_locale.canonical()),
            xml_escape(&u.source.plain_text())
        ));
        out.push_str(&format!(
            "      <tuv xml:lang=\"{}\"><seg>{}</seg></tuv>\n",
            xml_escape(&u.target_locale.canonical()),
            xml_escape(&u.target.plain_text())
        ));
        out.push_str("    </tu>\n");
    }
    out.push_str("  </body>\n</tmx>\n");
    out
}

fn parse_tmx_doc(text: &str) -> Result<Document> {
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
            key: None,
            context: None,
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
            metadata: BTreeMap::new(),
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

fn emit_tmx_doc(doc: &Document) -> String {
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
                domain: None,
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

/// Parse a TBX v3 XML glossary file into `bifolio_core::Glossary`.
pub fn parse_tbx_glossary(text: &str) -> Result<Glossary> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut entries = Vec::new();
    let mut cur_entry_id = String::new();
    let mut cur_terms: Vec<GlossaryTerm> = Vec::new();
    let mut cur_lang = LocaleId::parse("en")?;
    let mut in_term = false;
    let mut term_buf = String::new();
    let mut cur_forbidden = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match name.as_str() {
                    "conceptEntry" | "termEntry" => {
                        cur_entry_id = format!("g{}", entries.len() + 1);
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"id" {
                                cur_entry_id =
                                    attr.unescape_value().unwrap_or_default().to_string();
                            }
                        }
                        cur_terms.clear();
                    }
                    "langSec" | "langSet" => {
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"lang"
                                && let Ok(v) = attr.unescape_value()
                                && let Ok(loc) = LocaleId::parse(&v)
                            {
                                cur_lang = loc;
                            }
                        }
                    }
                    "termSec" | "tig" => {
                        cur_forbidden = false;
                    }
                    "termNote" => {
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"type"
                                && let Ok(v) = attr.unescape_value()
                                && v.eq_ignore_ascii_case("administrativeStatus")
                            {
                                // Inspect text in Event::Text if needed; handled below
                            }
                        }
                    }
                    "term" => {
                        in_term = true;
                        term_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                let s = e.unescape().unwrap_or_default();
                if in_term {
                    term_buf.push_str(&s);
                } else if s.trim().eq_ignore_ascii_case("notRecommendedTerm-admn-sts")
                    || s.trim().eq_ignore_ascii_case("forbidden")
                {
                    cur_forbidden = true;
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_string();
                match name.as_str() {
                    "term" => {
                        in_term = false;
                        if !term_buf.trim().is_empty() {
                            cur_terms.push(GlossaryTerm {
                                locale: cur_lang.clone(),
                                term: term_buf.trim().to_string(),
                                part_of_speech: None,
                                case_sensitive: false,
                                forbidden: cur_forbidden,
                                definition: None,
                                context: None,
                                notes: Vec::new(),
                            });
                        }
                    }
                    "conceptEntry" | "termEntry" if !cur_terms.is_empty() => {
                        entries.push(GlossaryEntry {
                            id: cur_entry_id.clone(),
                            domain: None,
                            definition: None,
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

    Ok(Glossary {
        id: "tbx-glossary".to_string(),
        name: "TBX Glossary".to_string(),
        source_locale: LocaleId::parse("en")?,
        entries,
    })
}

fn parse_tbx_doc(text: &str) -> Result<Document> {
    let g = parse_tbx_glossary(text)?;
    let units = g
        .entries
        .into_iter()
        .map(|entry| {
            let src = entry
                .terms
                .first()
                .map(|t| t.term.clone())
                .unwrap_or_default();
            let trg = entry.terms.get(1).map(|t| RichText::plain(t.term.clone()));
            TranslationUnit {
                id: entry.id.clone(),
                key: Some(entry.id.clone()),
                context: None,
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
        target_locale: None,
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

fn emit_tbx_doc(doc: &Document) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tbx style=\"dca\" type=\"TBX-Basic\" xml:lang=\"en\" xmlns=\"urn:iso:std:iso:30042:ed-2\">\n  <tbxHeader><fileDesc><titleStmt><title>Bifolio Glossary</title></titleStmt></fileDesc></tbxHeader>\n  <text><body>\n",
    );
    let trg_lang = doc
        .target_locale
        .as_ref()
        .map(LocaleId::canonical)
        .unwrap_or_else(|| "de".to_string());
    for (_, unit, seg) in doc.all_segments() {
        out.push_str(&format!(
            "    <conceptEntry id=\"{}\">\n      <langSec xml:lang=\"{}\"><termSec><term>{}</term></termSec></langSec>\n",
            xml_escape(&unit.id),
            xml_escape(&doc.source_locale.canonical()),
            xml_escape(&seg.source.plain_text())
        ));
        if let Some(ref trg) = seg.target {
            out.push_str(&format!(
                "      <langSec xml:lang=\"{}\"><termSec><term>{}</term></termSec></langSec>\n",
                xml_escape(&trg_lang),
                xml_escape(&trg.plain_text())
            ));
        }
        out.push_str("    </conceptEntry>\n");
    }
    out.push_str("  </body></text>\n</tbx>\n");
    out
}

fn unit_preferred_text(unit: &TranslationUnit) -> String {
    unit.segments
        .iter()
        .map(|s| {
            s.target
                .as_ref()
                .filter(|t| !t.is_empty())
                .unwrap_or(&s.source)
                .plain_text()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn apply_skeleton(doc: &Document, skel: &Skeleton) -> String {
    let mut rendered = skel.raw.clone();
    let unit_map: BTreeMap<&str, String> = doc
        .files
        .iter()
        .flat_map(|f| f.units.iter())
        .map(|u| (u.id.as_str(), unit_preferred_text(u)))
        .collect();
    for slot in &skel.slots {
        if let Some(val) = unit_map.get(slot.unit_id.as_str()) {
            rendered = rendered.replace(&slot.marker, val);
        }
    }
    rendered
}
