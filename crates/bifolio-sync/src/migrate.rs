//! Incumbent CAT/TMS migration importers and round-trip exporters:
//! - **RWS Trados Studio `.sdlxliff`** (`parse_sdlxliff` / `emit_sdlxliff`)
//! - **memoQ `.mqxliff`** (`parse_mqxliff` / `emit_mqxliff`)
//! - **Lokalise JSON exports** (`import_lokalise_json`)
//! - **Crowdin `crowdin.yml` + JSON/XLIFF bundles** (`parse_crowdin_yml` / `import_crowdin_bundle`)

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::{
    BifolioError, Document, FileUnit, InlineTag, LocaleId, MatchOrigin, Note, NoteTarget,
    PluralCategory, PluralForms, Result, RichText, Segment, SegmentState, SourceFormat, TagKind,
    TextPart, TranslationUnit,
};
use quick_xml::Reader;
use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;

use crate::project::{
    CiGatePolicy, FileMapping, GlossarySection, LqaProfileSection, MigrationMetadata,
    ProjectManifest, ProjectSection, TmSection, matches_glob,
};

/// Summary metrics for an incumbent TMS migration operation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MigrationReport {
    pub origin_tool: String,
    pub documents_created: usize,
    pub units_imported: usize,
    pub segments_imported: usize,
    pub translated_segments: usize,
    pub reviewed_segments: usize,
    pub locked_segments: usize,
    pub plural_units: usize,
    pub comments_imported: usize,
    pub locales: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Unified output from a multi-locale TMS project migration (Lokalise, Crowdin).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigrationBundle {
    pub manifest: ProjectManifest,
    pub documents: Vec<Document>,
    pub report: MigrationReport,
}

// ===========================================================================
// 1. RWS Trados Studio `.sdlxliff` Parser & Round-Trip Exporter
// ===========================================================================

#[derive(Debug, Clone, Default)]
struct SdlSegDef {
    conf: Option<String>,
    origin: Option<String>,
    percent: Option<u8>,
    locked: bool,
    origin_system: Option<String>,
    text_match: Option<String>,
    extra: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct SdlCommentDef {
    id: String,
    user: Option<String>,
    date: Option<String>,
    severity: Option<String>,
    text: String,
}

/// Parse an RWS Trados `.sdlxliff` document into [`Document`] IR, faithfully extracting
/// `sdl:seg-defs` confirmation levels, match percentages, origins, lock flags, inline tags,
/// and `sdl:cmt-defs` comments.
pub fn parse_sdlxliff(input: &[u8]) -> Result<Document> {
    let mut reader = Reader::from_reader(input);
    reader.config_mut().trim_text(false);

    // First pass: collect document-level `cmt-defs` (can live in `<doc-info>` or `<header>`).
    let cmt_defs = collect_sdl_comments(input)?;

    let mut files: Vec<FileUnit> = Vec::new();
    let mut doc_source_locale: Option<LocaleId> = None;
    let mut doc_target_locale: Option<LocaleId> = None;
    let mut doc_meta = BTreeMap::new();
    doc_meta.insert("xliff_variant".to_string(), "sdlxliff".to_string());

    let mut cur_file: Option<FileUnit> = None;
    let mut file_counter = 0usize;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = local_name_str(e.name().as_ref());
                match name.as_str() {
                    "xliff" => {
                        for attr in e.attributes().flatten() {
                            let k = attr_key_str(attr.key.as_ref());
                            let v = decode_attr(&attr)?;
                            if k == "version" || k == "sdl:version" {
                                doc_meta.insert(k, v);
                            }
                        }
                    }
                    "file" => {
                        file_counter += 1;
                        let mut original = format!("file-{file_counter}.sdlxliff");
                        let mut src_loc = None;
                        let mut trg_loc = None;
                        let mut fmeta = BTreeMap::new();
                        for attr in e.attributes().flatten() {
                            let k = attr_key_str(attr.key.as_ref());
                            let v = decode_attr(&attr)?;
                            match k.as_str() {
                                "original" => original = v,
                                "source-language" => {
                                    if let Ok(loc) = LocaleId::parse(&v) {
                                        if doc_source_locale.is_none() {
                                            doc_source_locale = Some(loc.clone());
                                        }
                                        src_loc = Some(loc);
                                    }
                                }
                                "target-language" => {
                                    if let Ok(loc) = LocaleId::parse(&v) {
                                        if doc_target_locale.is_none() {
                                            doc_target_locale = Some(loc.clone());
                                        }
                                        trg_loc = Some(loc);
                                    }
                                }
                                "datatype" => {
                                    fmeta.insert("datatype".to_string(), v);
                                }
                                _ => {
                                    fmeta.insert(k, v);
                                }
                            }
                        }
                        cur_file = Some(FileUnit {
                            id: format!("f{file_counter}"),
                            original_path: original,
                            source_locale: src_loc,
                            target_locale: trg_loc,
                            units: Vec::new(),
                            skeleton: None,
                            metadata: fmeta,
                        });
                    }
                    "trans-unit" => {
                        let mut unit = parse_sdl_trans_unit(&mut reader, e, &cmt_defs)?;
                        if let Some(ref mut f) = cur_file {
                            if unit.id.is_empty() {
                                unit.id = format!("u{}", f.units.len() + 1);
                                for seg in &mut unit.segments {
                                    seg.unit_id = Some(unit.id.clone());
                                }
                            }
                            f.units.push(unit);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                if local_name_str(e.name().as_ref()) == "file"
                    && let Some(f) = cur_file.take()
                {
                    files.push(f);
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(BifolioError::FormatParse {
                    format: "sdlxliff".to_string(),
                    message: err.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
        buf.clear();
    }

    if files.is_empty() {
        return Err(BifolioError::FormatParse {
            format: "sdlxliff".to_string(),
            message: "no <file> element found in SDLXLIFF".to_string(),
            line: None,
            column: None,
        });
    }

    let source_locale = doc_source_locale.unwrap_or_else(|| LocaleId::parse("en").unwrap());
    let doc_id = files
        .first()
        .map(|f| f.original_path.clone())
        .unwrap_or_else(|| "sdlxliff-doc".to_string());

    Ok(Document {
        id: doc_id,
        source_format: SourceFormat::SdlXliff,
        source_locale,
        target_locale: doc_target_locale,
        files,
        skeleton: None,
        metadata: doc_meta,
    })
}

fn collect_sdl_comments(input: &[u8]) -> Result<BTreeMap<String, Vec<SdlCommentDef>>> {
    let mut reader = Reader::from_reader(input);
    reader.config_mut().trim_text(false);
    let mut out: BTreeMap<String, Vec<SdlCommentDef>> = BTreeMap::new();
    let mut cur_cmt_id: Option<String> = None;
    let mut cur_comment: Option<SdlCommentDef> = None;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                // Trados writes `<cmt-def>`; Bifolio 0.3.0 and earlier wrote `<cmt>`.
                if lname == "cmt-def" || lname == "cmt" {
                    for attr in e.attributes().flatten() {
                        if local_name_str(attr.key.as_ref()) == "id" {
                            cur_cmt_id = Some(decode_attr(&attr)?);
                        }
                    }
                } else if lname == "Comment" && cur_cmt_id.is_some() {
                    let mut user = None;
                    let mut date = None;
                    let mut severity = None;
                    for attr in e.attributes().flatten() {
                        let k = local_name_str(attr.key.as_ref());
                        let v = decode_attr(&attr)?;
                        match k.as_str() {
                            "user" => user = Some(v),
                            "date" => date = Some(v),
                            "severity" => severity = Some(v),
                            _ => {}
                        }
                    }
                    cur_comment = Some(SdlCommentDef {
                        id: cur_cmt_id.clone().unwrap_or_default(),
                        user,
                        date,
                        severity,
                        text: String::new(),
                    });
                }
            }
            Ok(Event::Text(ref t)) => {
                if let Some(ref mut c) = cur_comment {
                    let s = t.unescape().map_err(|e| BifolioError::FormatParse {
                        format: "sdlxliff".to_string(),
                        message: e.to_string(),
                        line: None,
                        column: None,
                    })?;
                    c.text.push_str(&s);
                }
            }
            Ok(Event::End(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                if lname == "Comment" {
                    if let (Some(cid), Some(c)) = (cur_cmt_id.as_ref(), cur_comment.take()) {
                        out.entry(cid.clone()).or_default().push(c);
                    }
                } else if lname == "cmt-def" || lname == "cmt" {
                    cur_cmt_id = None;
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(BifolioError::FormatParse {
                    format: "sdlxliff".to_string(),
                    message: err.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
        buf.clear();
    }

    Ok(out)
}

fn parse_sdl_trans_unit(
    reader: &mut Reader<&[u8]>,
    start_elem: &BytesStart<'_>,
    cmt_defs: &BTreeMap<String, Vec<SdlCommentDef>>,
) -> Result<TranslationUnit> {
    let mut unit_id = String::new();
    let mut key = None;
    let mut translate = true;
    let mut unit_meta = BTreeMap::new();

    for attr in start_elem.attributes().flatten() {
        let k = attr_key_str(attr.key.as_ref());
        let v = decode_attr(&attr)?;
        match k.as_str() {
            "id" => unit_id = v,
            "resname" => key = Some(v),
            "translate" => translate = !v.eq_ignore_ascii_case("no"),
            _ => {
                unit_meta.insert(k, v);
            }
        }
    }

    let mut plain_source: Option<(RichText, Vec<String>)> = None;
    let mut plain_target: Option<(RichText, Vec<String>)> = None;
    let mut unit_comment_ids: Vec<String> = Vec::new();
    let mut xliff_state = Xliff12State::from_unit_attrs(start_elem)?;
    let mut seg_sources: Vec<(String, RichText, Vec<String>)> = Vec::new();
    let mut seg_targets: BTreeMap<String, (RichText, Vec<String>)> = BTreeMap::new();
    let mut seg_defs: BTreeMap<String, SdlSegDef> = BTreeMap::new();
    let mut unit_notes: Vec<Note> = Vec::new();
    let mut in_seg_defs = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                match lname.as_str() {
                    "source" => {
                        plain_source = Some(parse_xliff_richtext(reader, "source")?);
                    }
                    "seg-source" => {
                        seg_sources = parse_sdl_segmented_container(reader, "seg-source")?;
                    }
                    "target" => {
                        xliff_state.read_target_attrs(e)?;
                        if seg_sources.is_empty() {
                            plain_target = Some(parse_xliff_richtext(reader, "target")?);
                        } else {
                            for (mid, rt, cids) in parse_sdl_segmented_container(reader, "target")?
                            {
                                seg_targets.insert(mid, (rt, cids));
                            }
                        }
                    }
                    "seg-defs" => {
                        in_seg_defs = true;
                    }
                    "seg" if in_seg_defs => {
                        if let Some((mid, def)) = parse_sdl_seg_def(e)? {
                            seg_defs.insert(mid, def);
                        }
                    }
                    "note" => {
                        let note = parse_xliff_note(reader, e)?;
                        unit_notes.push(note);
                    }
                    _ if in_seg_defs => {}
                    // Anything else may hold a `<source>` or `<target>` of its own, as
                    // `<alt-trans>` does.
                    _ => skip_element(reader, e)?,
                }
            }
            Ok(Event::Empty(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                match lname.as_str() {
                    "source" => plain_source = Some((RichText::empty(), Vec::new())),
                    "seg" if in_seg_defs => {
                        if let Some((mid, def)) = parse_sdl_seg_def(e)? {
                            seg_defs.insert(mid, def);
                        }
                    }
                    // A comment on the whole unit rather than on part of its text.
                    "cmt" => {
                        for attr in e.attributes().flatten() {
                            if local_name_str(attr.key.as_ref()) == "id" {
                                unit_comment_ids.push(decode_attr(&attr)?);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                if lname == "seg-defs" {
                    in_seg_defs = false;
                } else if lname == "trans-unit" {
                    break;
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(BifolioError::FormatParse {
                    format: "sdlxliff".to_string(),
                    message: err.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
        buf.clear();
    }

    let mut segments = Vec::new();
    if !seg_sources.is_empty() {
        for (mid, src_rt, src_cids) in seg_sources {
            let (trg_rt, trg_cids) = match seg_targets.remove(&mid) {
                Some((rt, cids)) => (if rt.is_empty() { None } else { Some(rt) }, cids),
                None => (None, Vec::new()),
            };
            let def = seg_defs.get(&mid);
            let mut seg = build_sdl_segment(&unit_id, &mid, src_rt, trg_rt, def);
            if def.is_none() {
                xliff_state.apply(&mut seg);
            }
            attach_sdl_comments(&mut seg, &src_cids, NoteTarget::Source, cmt_defs);
            attach_sdl_comments(&mut seg, &trg_cids, NoteTarget::Target, cmt_defs);
            segments.push(seg);
        }
    } else if let Some((src_rt, src_cids)) = plain_source {
        let def = seg_defs.values().next();
        let seg_id = seg_defs
            .keys()
            .next()
            .cloned()
            .unwrap_or_else(|| "1".to_string());
        let (trg_rt, trg_cids) = plain_target.unwrap_or_default();
        let trg_rt = Some(trg_rt).filter(|t| !t.is_empty());
        if def.is_none() {
            unit_meta.insert(SDL_UNSEGMENTED.to_string(), "true".to_string());
        }
        let mut seg = build_sdl_segment(&unit_id, &seg_id, src_rt, trg_rt, def);
        if def.is_none() {
            xliff_state.apply(&mut seg);
        }
        attach_sdl_comments(&mut seg, &src_cids, NoteTarget::Source, cmt_defs);
        attach_sdl_comments(&mut seg, &trg_cids, NoteTarget::Target, cmt_defs);
        segments.push(seg);
    }
    if let Some(first) = segments.first_mut() {
        attach_sdl_comments(first, &unit_comment_ids, NoteTarget::Unit, cmt_defs);
    }

    Ok(TranslationUnit {
        id: unit_id,
        key,
        context: None,
        segments,
        notes: unit_notes,
        plurals: None,
        max_length: None,
        max_width_px: None,
        translate,
        metadata: unit_meta,
    })
}

/// Unit metadata flag for a Trados unit with no `<seg-source>`, such as untranslatable structure.
const SDL_UNSEGMENTED: &str = "sdl:unsegmented";

/// Plain XLIFF 1.2 status, for units without Trados or memoQ status of their own.
#[derive(Default)]
struct Xliff12State {
    approved: bool,
    target_state: Option<String>,
}

impl Xliff12State {
    fn from_unit_attrs(e: &BytesStart<'_>) -> Result<Self> {
        let mut out = Self::default();
        for attr in e.attributes().flatten() {
            if attr.key.as_ref() == b"approved" {
                out.approved = decode_attr(&attr)? == "yes";
            }
        }
        Ok(out)
    }

    fn read_target_attrs(&mut self, e: &BytesStart<'_>) -> Result<()> {
        for attr in e.attributes().flatten() {
            if attr.key.as_ref() == b"state" {
                self.target_state = Some(decode_attr(&attr)?);
            }
        }
        Ok(())
    }

    fn apply(&self, seg: &mut Segment) {
        let from_target = self.target_state.as_deref().and_then(|state| match state {
            "new" | "needs-translation" | "needs-l10n" => Some(SegmentState::NeedsTranslation),
            "translated" => Some(SegmentState::Translated),
            "needs-review-translation" | "needs-review-l10n" | "needs-review-adaptation" => {
                Some(SegmentState::NeedsReview)
            }
            "final" => Some(SegmentState::Final),
            "signed-off" => Some(SegmentState::SignedOff),
            _ => None,
        });
        if let Some(state) = from_target {
            seg.state = state;
        } else if self.approved {
            seg.state = SegmentState::Reviewed;
        }
        seg.approved = self.approved;
    }
}

/// Read past an element and everything inside it.
fn skip_element(reader: &mut Reader<&[u8]>, start: &BytesStart<'_>) -> Result<()> {
    let end = start.to_end().into_owned();
    reader
        .read_to_end_into(end.name(), &mut Vec::new())
        .map(|_| ())
        .map_err(|e| xliff_parse_err(e.to_string()))
}

fn parse_sdl_seg_def(e: &BytesStart<'_>) -> Result<Option<(String, SdlSegDef)>> {
    let mut id = None;
    let mut def = SdlSegDef::default();
    for attr in e.attributes().flatten() {
        let k = local_name_str(attr.key.as_ref());
        let v = decode_attr(&attr)?;
        match k.as_str() {
            "id" => id = Some(v),
            "conf" => def.conf = Some(v),
            "origin" => def.origin = Some(v),
            "percent" => def.percent = v.parse::<u8>().ok(),
            "locked" => def.locked = v.eq_ignore_ascii_case("true") || v == "1",
            "origin-system" => def.origin_system = Some(v),
            "text-match" => def.text_match = Some(v),
            _ => {
                def.extra.insert(k, v);
            }
        }
    }
    Ok(id.map(|mid| (mid, def)))
}

fn build_sdl_segment(
    unit_id: &str,
    seg_id: &str,
    source: RichText,
    target: Option<RichText>,
    def: Option<&SdlSegDef>,
) -> Segment {
    let mut state = if target.is_some() {
        SegmentState::Translated
    } else {
        SegmentState::Initial
    };
    let mut sub_state = None;
    let mut approved = false;
    let mut locked = false;
    let mut match_origin = None;
    let mut match_score = None;
    let mut metadata = BTreeMap::new();

    if let Some(d) = def {
        locked = d.locked;
        match_score = d.percent;
        if let Some(ref conf) = d.conf {
            sub_state = Some(format!("sdl:{conf}"));
            if let Some(mapped) = sdl_conf_to_state(conf, target.is_some()) {
                state = mapped;
            }
            approved = matches!(conf.as_str(), "ApprovedTranslation" | "ApprovedSignOff");
        }
        if let Some(ref orig) = d.origin {
            metadata.insert("sdl:origin".to_string(), orig.clone());
            match_origin = Some(sdl_origin_to_match_origin(orig));
        }
        if let Some(ref sys) = d.origin_system {
            metadata.insert("sdl:origin-system".to_string(), sys.clone());
        }
        if let Some(ref tm) = d.text_match {
            metadata.insert("sdl:text-match".to_string(), tm.clone());
        }
        for (k, v) in &d.extra {
            metadata.insert(format!("sdl:{k}"), v.clone());
        }
    }

    Segment {
        id: seg_id.to_string(),
        unit_id: Some(unit_id.to_string()),
        source,
        target,
        state,
        sub_state,
        locked,
        approved,
        match_origin,
        match_score,
        notes: Vec::new(),
        metadata,
    }
}

fn sdl_conf_to_state(conf: &str, has_target: bool) -> Option<SegmentState> {
    Some(match conf {
        "Draft" => SegmentState::NeedsTranslation,
        "Translated" => SegmentState::Translated,
        "RejectedTranslation" | "RejectedSignOff" => SegmentState::NeedsReview,
        "ApprovedTranslation" => SegmentState::Reviewed,
        "ApprovedSignOff" => SegmentState::SignedOff,
        "Unspecified" if has_target => SegmentState::NeedsTranslation,
        "Unspecified" => SegmentState::Initial,
        _ => return None,
    })
}

fn sdl_origin_to_match_origin(origin: &str) -> MatchOrigin {
    match origin.to_ascii_lowercase().as_str() {
        "tm" => MatchOrigin::Tm,
        "mt" | "nmt" | "amt" => MatchOrigin::MachineTranslation,
        "interactive" => MatchOrigin::Human,
        "document-match" | "auto-propagated" | "exact-match" => MatchOrigin::ContextTm,
        _ => MatchOrigin::Migrated,
    }
}

/// Metadata key for a detail of the `nth` comment (from 0) in a Trados comment thread.
fn sdl_comment_key(detail: &str, cid: &str, nth: usize) -> String {
    if nth == 0 {
        format!("sdl:cmt_{detail}:{cid}")
    } else {
        format!("sdl:cmt_{detail}:{cid}#{}", nth + 1)
    }
}

fn attach_sdl_comments(
    seg: &mut Segment,
    cids: &[String],
    applies_to: NoteTarget,
    cmt_defs: &BTreeMap<String, Vec<SdlCommentDef>>,
) {
    for cid in cids {
        // One comment can mark both the source and the target of a segment.
        if seg.notes.iter().any(|n| n.id.as_ref() == Some(cid)) {
            continue;
        }
        if let Some(comments) = cmt_defs.get(cid) {
            for (nth, c) in comments.iter().enumerate() {
                let priority =
                    c.severity
                        .as_deref()
                        .map(|s| match s.to_ascii_lowercase().as_str() {
                            "high" => 1,
                            "medium" => 5,
                            "low" => 8,
                            _ => 5,
                        });
                seg.notes.push(Note {
                    id: Some(c.id.clone()),
                    applies_to: Some(applies_to),
                    category: Some("sdl-comment".to_string()),
                    priority,
                    author: c.user.clone(),
                    text: c.text.clone(),
                });
                if let Some(ref date) = c.date {
                    seg.metadata
                        .insert(sdl_comment_key("date", &c.id, nth), date.clone());
                }
                if let Some(ref sev) = c.severity {
                    seg.metadata
                        .insert(sdl_comment_key("severity", &c.id, nth), sev.clone());
                }
            }
        }
    }
}

type SdlSegmentChunk = (String, RichText, Vec<String>);

/// Parse a segmented `<seg-source>` or `<target>`, extracting its `<mrk mtype="seg">`
/// segments. They may sit inside `<g>` tags or inside a comment that spans several segments.
fn parse_sdl_segmented_container(
    reader: &mut Reader<&[u8]>,
    end_tag: &str,
) -> Result<Vec<SdlSegmentChunk>> {
    let mut segs: Vec<SdlSegmentChunk> = Vec::new();
    // Comment ID, if any, of each `<mrk>` open around the current position.
    let mut open_mrks: Vec<Option<String>> = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) if local_name_str(e.name().as_ref()) == "mrk" => {
                let mut mtype = String::new();
                let mut mid = String::new();
                for attr in e.attributes().flatten() {
                    match local_name_str(attr.key.as_ref()).as_str() {
                        "mtype" => mtype = decode_attr(&attr)?,
                        "mid" => mid = decode_attr(&attr)?,
                        _ => {}
                    }
                }
                if mtype == "seg" && !mid.is_empty() {
                    let mut inline = InlineContent::default();
                    for cid in open_mrks.iter().flatten() {
                        inline.push_comment_id(cid.clone());
                    }
                    parse_inline_until(reader, "mrk", &mut inline, 0)?;
                    let (rt, cids) = inline.finish();
                    segs.push((mid, rt, cids));
                } else {
                    open_mrks.push(sdl_comment_id(e)?);
                }
            }
            Ok(Event::End(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                if lname == "mrk" {
                    open_mrks.pop();
                } else if lname == end_tag {
                    break;
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(xliff_parse_err(err.to_string())),
            _ => {}
        }
        buf.clear();
    }

    Ok(segs)
}

/// Emit a [`Document`] as well-formed, round-trip-safe RWS Trados `.sdlxliff` XML.
pub fn emit_sdlxliff(doc: &Document) -> Result<Vec<u8>> {
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)))
        .map_err(xml_emit_err("sdlxliff"))?;

    let mut xliff = BytesStart::new("xliff");
    xliff.push_attribute(("xmlns", "urn:oasis:names:tc:xliff:document:1.2"));
    xliff.push_attribute(("xmlns:sdl", "http://sdl.com/FileTypes/SdlXliff/1.0"));
    xliff.push_attribute(("version", "1.2"));
    xliff.push_attribute(("sdl:version", "1.0"));
    writer
        .write_event(Event::Start(xliff))
        .map_err(xml_emit_err("sdlxliff"))?;

    // Comment definitions live in the header, one per ID. A definition can hold a thread of
    // comments and be referenced from several segments.
    let mut comments = SdlComments::default();
    for (_, _, seg) in doc.all_segments() {
        comments.add_segment(seg);
    }
    if !comments.defs.is_empty() {
        let mut doc_info = BytesStart::new("doc-info");
        doc_info.push_attribute(("xmlns", "http://sdl.com/FileTypes/SdlXliff/1.0"));
        writer
            .write_event(Event::Start(doc_info))
            .map_err(xml_emit_err("sdlxliff"))?;
        writer
            .write_event(Event::Start(BytesStart::new("cmt-defs")))
            .map_err(xml_emit_err("sdlxliff"))?;
        for (cid, thread) in &comments.defs {
            let mut def = BytesStart::new("cmt-def");
            def.push_attribute(("id", cid.as_str()));
            writer
                .write_event(Event::Start(def))
                .map_err(xml_emit_err("sdlxliff"))?;
            writer
                .write_event(Event::Start(BytesStart::new("Comments")))
                .map_err(xml_emit_err("sdlxliff"))?;
            for entry in thread {
                let mut comment = BytesStart::new("Comment");
                comment.push_attribute(("severity", entry.severity.as_str()));
                comment.push_attribute(("user", entry.note.author.as_deref().unwrap_or_default()));
                if let Some(date) = entry.date {
                    comment.push_attribute(("date", date));
                }
                comment.push_attribute(("version", "1.0"));
                write_inline_element(&mut writer, comment, "sdlxliff", |w| {
                    w.write_event(Event::Text(BytesText::new(&entry.note.text)))
                        .map_err(xml_emit_err("sdlxliff"))
                })?;
            }
            for name in ["Comments", "cmt-def"] {
                writer
                    .write_event(Event::End(BytesEnd::new(name)))
                    .map_err(xml_emit_err("sdlxliff"))?;
            }
        }
        for name in ["cmt-defs", "doc-info"] {
            writer
                .write_event(Event::End(BytesEnd::new(name)))
                .map_err(xml_emit_err("sdlxliff"))?;
        }
    }

    for file in &doc.files {
        let mut f_el = BytesStart::new("file");
        f_el.push_attribute(("original", file.original_path.as_str()));
        let src_lang = file
            .source_locale
            .as_ref()
            .unwrap_or(&doc.source_locale)
            .canonical();
        f_el.push_attribute(("source-language", src_lang.as_str()));
        if let Some(trg) = file.target_locale.as_ref().or(doc.target_locale.as_ref()) {
            let trg_lang = trg.canonical();
            f_el.push_attribute(("target-language", trg_lang.as_str()));
        }
        let datatype = file
            .metadata
            .get("datatype")
            .map(String::as_str)
            .unwrap_or("x-sdlfilterframework2");
        f_el.push_attribute(("datatype", datatype));
        writer
            .write_event(Event::Start(f_el))
            .map_err(xml_emit_err("sdlxliff"))?;
        writer
            .write_event(Event::Start(BytesStart::new("body")))
            .map_err(xml_emit_err("sdlxliff"))?;

        for unit in &file.units {
            let mut tu = BytesStart::new("trans-unit");
            tu.push_attribute(("id", unit.id.as_str()));
            if let Some(ref key) = unit.key {
                tu.push_attribute(("resname", key.as_str()));
            }
            if !unit.translate {
                tu.push_attribute(("translate", "no"));
            }
            writer
                .write_event(Event::Start(tu))
                .map_err(xml_emit_err("sdlxliff"))?;

            write_inline_element(&mut writer, BytesStart::new("source"), "sdlxliff", |w| {
                for (idx, seg) in unit.segments.iter().enumerate() {
                    if idx > 0 {
                        w.write_event(Event::Text(BytesText::new(" ")))
                            .map_err(xml_emit_err("sdlxliff"))?;
                    }
                    write_xliff_richtext(w, &seg.source, "sdlxliff")?;
                }
                Ok(())
            })?;

            // Trados leaves untranslatable structure unsegmented. Keep it that way.
            let untouched = unit.segments.iter().all(|seg| {
                seg.notes.is_empty() && seg.target.as_ref().is_none_or(RichText::is_empty)
            });
            if untouched && unit.metadata.contains_key(SDL_UNSEGMENTED) {
                for note in &unit.notes {
                    write_xliff_note(&mut writer, note, "sdlxliff")?;
                }
                writer
                    .write_event(Event::End(BytesEnd::new("trans-unit")))
                    .map_err(xml_emit_err("sdlxliff"))?;
                continue;
            }

            for (element, side) in [
                ("seg-source", NoteTarget::Source),
                ("target", NoteTarget::Target),
            ] {
                write_inline_element(&mut writer, BytesStart::new(element), "sdlxliff", |w| {
                    for (idx, seg) in unit.segments.iter().enumerate() {
                        if idx > 0 {
                            w.write_event(Event::Text(BytesText::new(" ")))
                                .map_err(xml_emit_err("sdlxliff"))?;
                        }
                        let mut mrk = BytesStart::new("mrk");
                        mrk.push_attribute(("mtype", "seg"));
                        mrk.push_attribute(("mid", seg.id.as_str()));
                        let text = match side {
                            NoteTarget::Source => Some(&seg.source),
                            _ => seg.target.as_ref(),
                        };
                        let cids = &comments.ids_on(seg, side);
                        write_inline_element(w, mrk, "sdlxliff", |w| {
                            for cid in cids {
                                let mut cmrk = BytesStart::new("mrk");
                                cmrk.push_attribute(("mtype", "x-sdl-comment"));
                                cmrk.push_attribute(("sdl:cid", cid.as_str()));
                                w.write_event(Event::Start(cmrk))
                                    .map_err(xml_emit_err("sdlxliff"))?;
                            }
                            if let Some(text) = text {
                                write_xliff_richtext(w, text, "sdlxliff")?;
                            }
                            for _ in cids {
                                w.write_event(Event::End(BytesEnd::new("mrk")))
                                    .map_err(xml_emit_err("sdlxliff"))?;
                            }
                            Ok(())
                        })?;
                    }
                    Ok(())
                })?;
            }

            // <sdl:seg-defs>
            writer
                .write_event(Event::Start(BytesStart::new("sdl:seg-defs")))
                .map_err(xml_emit_err("sdlxliff"))?;
            for seg in &unit.segments {
                let mut s_el = BytesStart::new("sdl:seg");
                s_el.push_attribute(("id", seg.id.as_str()));
                let conf = sdl_conf_from_segment(seg);
                s_el.push_attribute(("conf", conf));
                let origin = sdl_origin_from_segment(seg);
                if let Some(origin) = origin {
                    s_el.push_attribute(("origin", origin));
                }
                // These describe the original match, so they lapse once that is replaced.
                let same_origin = seg.metadata.get("sdl:origin").map(String::as_str) == origin;
                if let Some(pct) = seg.match_score {
                    let pct_s = pct.to_string();
                    s_el.push_attribute(("percent", pct_s.as_str()));
                }
                if seg.locked {
                    s_el.push_attribute(("locked", "true"));
                }
                if same_origin && let Some(sys) = seg.metadata.get("sdl:origin-system") {
                    s_el.push_attribute(("origin-system", sys.as_str()));
                }
                if same_origin && let Some(tm) = seg.metadata.get("sdl:text-match") {
                    s_el.push_attribute(("text-match", tm.as_str()));
                }
                writer
                    .write_event(Event::Empty(s_el))
                    .map_err(xml_emit_err("sdlxliff"))?;
            }
            writer
                .write_event(Event::End(BytesEnd::new("sdl:seg-defs")))
                .map_err(xml_emit_err("sdlxliff"))?;
            for seg in &unit.segments {
                for cid in comments.ids_on(seg, NoteTarget::Unit) {
                    let mut cmt = BytesStart::new("sdl:cmt");
                    cmt.push_attribute(("id", cid.as_str()));
                    writer
                        .write_event(Event::Empty(cmt))
                        .map_err(xml_emit_err("sdlxliff"))?;
                }
            }

            for note in &unit.notes {
                write_xliff_note(&mut writer, note, "sdlxliff")?;
            }

            writer
                .write_event(Event::End(BytesEnd::new("trans-unit")))
                .map_err(xml_emit_err("sdlxliff"))?;
        }

        writer
            .write_event(Event::End(BytesEnd::new("body")))
            .map_err(xml_emit_err("sdlxliff"))?;
        writer
            .write_event(Event::End(BytesEnd::new("file")))
            .map_err(xml_emit_err("sdlxliff"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("xliff")))
        .map_err(xml_emit_err("sdlxliff"))?;

    finish_xml(writer, "sdlxliff")
}

struct SdlCommentEntry<'a> {
    note: &'a Note,
    date: Option<&'a str>,
    severity: String,
}

/// Comment definitions for the header, and which part of each segment refers to them.
#[derive(Default)]
struct SdlComments<'a> {
    defs: BTreeMap<String, Vec<SdlCommentEntry<'a>>>,
    /// Keyed by segment address: IDs are only unique within a unit, if that.
    refs: BTreeMap<*const Segment, Vec<(String, NoteTarget)>>,
    generated: usize,
}

impl<'a> SdlComments<'a> {
    fn add_segment(&mut self, seg: &'a Segment) {
        let mut threads: BTreeMap<String, Vec<SdlCommentEntry<'a>>> = BTreeMap::new();
        let refs = self.refs.entry(std::ptr::from_ref(seg)).or_default();
        for note in &seg.notes {
            let cid = note.id.clone().unwrap_or_else(|| {
                self.generated += 1;
                format!("cmt-{}", self.generated)
            });
            let side = note.applies_to.unwrap_or(NoteTarget::Target);
            if !refs.iter().any(|(id, _)| *id == cid) {
                refs.push((cid.clone(), side));
            }
            let thread = threads.entry(cid.clone()).or_default();
            let detail = |name| {
                seg.metadata
                    .get(&sdl_comment_key(name, &cid, thread.len()))
                    .map(String::as_str)
            };
            let entry = SdlCommentEntry {
                note,
                date: detail("date"),
                severity: detail("severity").map_or_else(
                    || {
                        match note.priority {
                            Some(p) if p <= 2 => "High",
                            Some(p) if p <= 6 => "Medium",
                            _ => "Low",
                        }
                        .to_string()
                    },
                    str::to_string,
                ),
            };
            thread.push(entry);
        }
        for (cid, thread) in threads {
            // The same comment on a later segment repeats a definition already collected.
            let known = self.defs.entry(cid).or_default();
            for entry in thread {
                if !known.iter().any(|k| {
                    k.note.text == entry.note.text
                        && k.note.author == entry.note.author
                        && k.date == entry.date
                }) {
                    known.push(entry);
                }
            }
        }
    }

    fn ids_on(&self, seg: &Segment, side: NoteTarget) -> Vec<&String> {
        self.refs
            .get(&std::ptr::from_ref(seg))
            .into_iter()
            .flatten()
            .filter(|(_, s)| *s == side)
            .map(|(id, _)| id)
            .collect()
    }
}

fn sdl_conf_from_segment(seg: &Segment) -> &'static str {
    // The original level only stands while the segment is still in the state it stood for.
    if let Some(ref sub) = seg.sub_state
        && let Some(raw) = sub.strip_prefix("sdl:")
        && sdl_conf_to_state(raw, seg.target.is_some()) == Some(seg.state)
    {
        match raw {
            "Draft" => return "Draft",
            "Translated" => return "Translated",
            "RejectedTranslation" => return "RejectedTranslation",
            "ApprovedTranslation" => return "ApprovedTranslation",
            "RejectedSignOff" => return "RejectedSignOff",
            "ApprovedSignOff" => return "ApprovedSignOff",
            "Unspecified" => return "Unspecified",
            _ => {}
        }
    }
    match seg.state {
        SegmentState::Initial => "Unspecified",
        SegmentState::NeedsTranslation => "Draft",
        SegmentState::Translated => "Translated",
        SegmentState::NeedsReview => "RejectedTranslation",
        SegmentState::Reviewed => "ApprovedTranslation",
        SegmentState::Final | SegmentState::SignedOff => "ApprovedSignOff",
        SegmentState::Locked => "ApprovedTranslation",
    }
}

fn sdl_origin_from_segment(seg: &Segment) -> Option<&str> {
    if let Some(orig) = seg.metadata.get("sdl:origin")
        && seg.match_origin == Some(sdl_origin_to_match_origin(orig))
    {
        return Some(orig.as_str());
    }
    seg.match_origin.map(|o| match o {
        MatchOrigin::Tm => "tm",
        MatchOrigin::ContextTm => "document-match",
        MatchOrigin::MachineTranslation => "mt",
        MatchOrigin::Human => "interactive",
        MatchOrigin::Glossary | MatchOrigin::Seeded | MatchOrigin::Migrated => "source",
    })
}

// ===========================================================================
// 2. memoQ `.mqxliff` Parser & Round-Trip Exporter
// ===========================================================================

/// Parse a memoQ `.mqxliff` document into [`Document`] IR, faithfully extracting `mq:status`,
/// `mq:percent`, `mq:locked`, `mq:maxlengthchars`, `<mq:comments>`, and inline tags.
pub fn parse_mqxliff(input: &[u8]) -> Result<Document> {
    let mut reader = Reader::from_reader(input);
    reader.config_mut().trim_text(false);

    let mut files: Vec<FileUnit> = Vec::new();
    let mut doc_source_locale: Option<LocaleId> = None;
    let mut doc_target_locale: Option<LocaleId> = None;
    let mut doc_meta = BTreeMap::new();
    doc_meta.insert("xliff_variant".to_string(), "mqxliff".to_string());

    let mut cur_file: Option<FileUnit> = None;
    let mut file_counter = 0usize;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                match lname.as_str() {
                    "xliff" => {
                        for attr in e.attributes().flatten() {
                            let k = attr_key_str(attr.key.as_ref());
                            let v = decode_attr(&attr)?;
                            if k == "version" {
                                doc_meta.insert(k, v);
                            }
                        }
                    }
                    "file" => {
                        file_counter += 1;
                        let mut original = format!("file-{file_counter}.mqxliff");
                        let mut src_loc = None;
                        let mut trg_loc = None;
                        let mut fmeta = BTreeMap::new();
                        for attr in e.attributes().flatten() {
                            let k = attr_key_str(attr.key.as_ref());
                            let v = decode_attr(&attr)?;
                            match k.as_str() {
                                "original" => original = v,
                                "source-language" => {
                                    if let Ok(loc) = LocaleId::parse(&v) {
                                        if doc_source_locale.is_none() {
                                            doc_source_locale = Some(loc.clone());
                                        }
                                        src_loc = Some(loc);
                                    }
                                }
                                "target-language" => {
                                    if let Ok(loc) = LocaleId::parse(&v) {
                                        if doc_target_locale.is_none() {
                                            doc_target_locale = Some(loc.clone());
                                        }
                                        trg_loc = Some(loc);
                                    }
                                }
                                _ => {
                                    fmeta.insert(k, v);
                                }
                            }
                        }
                        cur_file = Some(FileUnit {
                            id: format!("f{file_counter}"),
                            original_path: original,
                            source_locale: src_loc,
                            target_locale: trg_loc,
                            units: Vec::new(),
                            skeleton: None,
                            metadata: fmeta,
                        });
                    }
                    "trans-unit" => {
                        let mut unit = parse_mq_trans_unit(&mut reader, e)?;
                        if let Some(ref mut f) = cur_file {
                            if unit.id.is_empty() {
                                unit.id = format!("u{}", f.units.len() + 1);
                                for seg in &mut unit.segments {
                                    seg.unit_id = Some(unit.id.clone());
                                }
                            }
                            f.units.push(unit);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                if local_name_str(e.name().as_ref()) == "file"
                    && let Some(f) = cur_file.take()
                {
                    files.push(f);
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(BifolioError::FormatParse {
                    format: "mqxliff".to_string(),
                    message: err.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
        buf.clear();
    }

    if files.is_empty() {
        return Err(BifolioError::FormatParse {
            format: "mqxliff".to_string(),
            message: "no <file> element found in MQXLIFF".to_string(),
            line: None,
            column: None,
        });
    }

    let source_locale = doc_source_locale.unwrap_or_else(|| LocaleId::parse("en").unwrap());
    let doc_id = files
        .first()
        .map(|f| f.original_path.clone())
        .unwrap_or_else(|| "mqxliff-doc".to_string());

    Ok(Document {
        id: doc_id,
        source_format: SourceFormat::MqXliff,
        source_locale,
        target_locale: doc_target_locale,
        files,
        skeleton: None,
        metadata: doc_meta,
    })
}

fn parse_mq_trans_unit(
    reader: &mut Reader<&[u8]>,
    start_elem: &BytesStart<'_>,
) -> Result<TranslationUnit> {
    let mut unit_id = String::new();
    let mut key = None;
    let mut translate = true;
    let mut max_length = None;
    let mut mq_status: Option<String> = None;
    let mut mq_percent: Option<u8> = None;
    let mut mq_locked = false;
    let mut seg_meta = BTreeMap::new();
    let mut unit_meta = BTreeMap::new();

    for attr in start_elem.attributes().flatten() {
        let full_k = attr_key_str(attr.key.as_ref());
        let v = decode_attr(&attr)?;
        match full_k.as_str() {
            "id" => unit_id = v,
            "resname" => key = Some(v),
            "translate" => translate = !v.eq_ignore_ascii_case("no"),
            "mq:status" => mq_status = Some(v),
            "mq:percent" => mq_percent = v.parse::<u8>().ok(),
            "mq:locked" => {
                mq_locked =
                    v.eq_ignore_ascii_case("locked") || v.eq_ignore_ascii_case("true") || v == "1";
            }
            "mq:maxlengthchars" => {
                max_length = v.parse::<usize>().ok().filter(|&n| n > 0);
            }
            other if other.starts_with("mq:") => {
                seg_meta.insert(other.to_string(), v);
            }
            other => {
                unit_meta.insert(other.to_string(), v);
            }
        }
    }

    let mut source = RichText::empty();
    let mut target: Option<RichText> = None;
    let mut seg_notes: Vec<Note> = Vec::new();
    let mut unit_notes: Vec<Note> = Vec::new();
    let mut in_mq_comments = false;
    let mut xliff_state = Xliff12State::from_unit_attrs(start_elem)?;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                match lname.as_str() {
                    "source" => {
                        let (rt, _) = parse_xliff_richtext(reader, "source")?;
                        source = rt;
                    }
                    "target" => {
                        xliff_state.read_target_attrs(e)?;
                        let (rt, _) = parse_xliff_richtext(reader, "target")?;
                        if !rt.is_empty() {
                            target = Some(rt);
                        }
                    }
                    "comments" => {
                        in_mq_comments = true;
                    }
                    "comment" if in_mq_comments => {
                        let seq = seg_notes.len() + 1;
                        seg_notes.extend(parse_mq_comment(reader, e, seq, &mut seg_meta)?);
                    }
                    "note" => {
                        let note = parse_xliff_note(reader, e)?;
                        unit_notes.push(note);
                    }
                    // memoQ keeps earlier versions and the inserted match here, each with a
                    // `<source>`, `<target>` and comments of its own.
                    _ => skip_element(reader, e)?,
                }
            }
            Ok(Event::End(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                if lname == "comments" {
                    in_mq_comments = false;
                } else if lname == "trans-unit" {
                    break;
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(BifolioError::FormatParse {
                    format: "mqxliff".to_string(),
                    message: err.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
        buf.clear();
    }

    let (state, approved, match_origin, sub_state) =
        map_mq_status(mq_status.as_deref(), target.is_some());

    let mut seg = Segment {
        id: "1".to_string(),
        unit_id: Some(unit_id.clone()),
        source,
        target,
        state,
        sub_state,
        locked: mq_locked,
        approved,
        match_origin,
        match_score: mq_percent,
        notes: seg_notes,
        metadata: seg_meta,
    };
    if mq_status.is_none() {
        xliff_state.apply(&mut seg);
    }

    Ok(TranslationUnit {
        id: unit_id,
        key,
        context: None,
        segments: vec![seg],
        notes: unit_notes,
        plurals: None,
        max_length,
        max_width_px: None,
        translate,
        metadata: unit_meta,
    })
}

fn map_mq_status(
    status: Option<&str>,
    has_target: bool,
) -> (SegmentState, bool, Option<MatchOrigin>, Option<String>) {
    let Some(st) = status else {
        return if has_target {
            (SegmentState::Translated, false, None, None)
        } else {
            (SegmentState::Initial, false, None, None)
        };
    };
    let sub = Some(format!("mq:{st}"));
    match st {
        "NotStarted" => (SegmentState::Initial, false, None, sub),
        "Edited" | "PartiallyEdited" => (
            SegmentState::NeedsTranslation,
            false,
            Some(MatchOrigin::Human),
            sub,
        ),
        "PreTranslated" | "AssembledFromFragments" => {
            (SegmentState::NeedsReview, false, Some(MatchOrigin::Tm), sub)
        }
        "MachineTranslated" => (
            SegmentState::NeedsReview,
            false,
            Some(MatchOrigin::MachineTranslation),
            sub,
        ),
        "ManuallyConfirmed" => (
            SegmentState::Translated,
            false,
            Some(MatchOrigin::Human),
            sub,
        ),
        "Reviewer1Confirmed" => (SegmentState::Reviewed, true, Some(MatchOrigin::Human), sub),
        "Proofread" => (SegmentState::Final, true, Some(MatchOrigin::Human), sub),
        "Reviewer2Confirmed" => (SegmentState::SignedOff, true, Some(MatchOrigin::Human), sub),
        "Rejected" => (SegmentState::NeedsReview, false, None, sub),
        _ => (
            if has_target {
                SegmentState::Translated
            } else {
                SegmentState::Initial
            },
            false,
            None,
            sub,
        ),
    }
}

/// Metadata key for an attribute of the memoQ comment with this ID.
fn mq_comment_key(id: &str, attribute: &str) -> String {
    format!("mq:comment:{id}:{attribute}")
}

/// Parse a memoQ comment, or return `None` for one the user has deleted.
fn parse_mq_comment(
    reader: &mut Reader<&[u8]>,
    start_elem: &BytesStart<'_>,
    seq: usize,
    seg_meta: &mut BTreeMap<String, String>,
) -> Result<Option<Note>> {
    let mut id = None;
    let mut author = None;
    let mut applies_to = Some(NoteTarget::Target);
    let mut priority = None;
    let mut deleted = false;
    // Attributes with no place in `Note`, kept so that export can restore them.
    let mut details: Vec<(&str, String)> = Vec::new();

    for attr in start_elem.attributes().flatten() {
        let k = local_name_str(attr.key.as_ref());
        let v = decode_attr(&attr)?;
        match k.as_str() {
            "id" => id = Some(v),
            // memoQ writes `creatoruser`, `time` and `appliesto`. Bifolio 0.3.0 and earlier
            // wrote the other spellings.
            "creatoruser" | "creator" | "author" => author = Some(v),
            "time" | "created" => details.push(("time", v)),
            "deleted" => deleted = v.eq_ignore_ascii_case("true"),
            "category" => details.push(("category", v)),
            "origin" => details.push(("origin", v)),
            "severity" => {
                priority = Some(match v.to_ascii_lowercase().as_str() {
                    "error" | "high" | "critical" => 1,
                    "warning" | "medium" => 4,
                    "information" | "info" | "low" => 8,
                    _ => 5,
                });
                details.push(("severity", v));
            }
            "appliesto" | "appliesTo" | "applies-to" => {
                applies_to = Some(match v.to_ascii_lowercase().as_str() {
                    "source" => NoteTarget::Source,
                    "target" => NoteTarget::Target,
                    _ => NoteTarget::Unit,
                });
                details.push(("appliesto", v));
            }
            _ => {}
        }
    }

    let text = read_plain_element_text(reader, "comment", "mqxliff")?;
    if deleted {
        return Ok(None);
    }
    let id = id
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| format!("mq-{seq}"));
    for (attribute, value) in details {
        // The documented keys describe the first comment.
        if let Some(legacy) = match attribute {
            "time" => Some("mq:comment_created"),
            "severity" => Some("mq:comment_severity"),
            _ => None,
        } {
            seg_meta
                .entry(legacy.to_string())
                .or_insert_with(|| value.clone());
        }
        seg_meta.insert(mq_comment_key(&id, attribute), value);
    }

    Ok(Some(Note {
        id: Some(id),
        applies_to,
        category: Some("mq-comment".to_string()),
        priority,
        author,
        text,
    }))
}

/// Emit a [`Document`] as well-formed, round-trip-safe memoQ `.mqxliff` XML.
pub fn emit_mqxliff(doc: &Document) -> Result<Vec<u8>> {
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)))
        .map_err(xml_emit_err("mqxliff"))?;

    let mut xliff = BytesStart::new("xliff");
    xliff.push_attribute(("xmlns", "urn:oasis:names:tc:xliff:document:1.2"));
    xliff.push_attribute(("xmlns:mq", "MQXliff"));
    xliff.push_attribute(("version", "1.2"));
    writer
        .write_event(Event::Start(xliff))
        .map_err(xml_emit_err("mqxliff"))?;

    for file in &doc.files {
        let mut f_el = BytesStart::new("file");
        f_el.push_attribute(("original", file.original_path.as_str()));
        let src_lang = file
            .source_locale
            .as_ref()
            .unwrap_or(&doc.source_locale)
            .canonical();
        f_el.push_attribute(("source-language", src_lang.as_str()));
        if let Some(trg) = file.target_locale.as_ref().or(doc.target_locale.as_ref()) {
            let trg_lang = trg.canonical();
            f_el.push_attribute(("target-language", trg_lang.as_str()));
        }
        let datatype = file
            .metadata
            .get("datatype")
            .map(String::as_str)
            .unwrap_or("x-memoq");
        f_el.push_attribute(("datatype", datatype));
        writer
            .write_event(Event::Start(f_el))
            .map_err(xml_emit_err("mqxliff"))?;
        writer
            .write_event(Event::Start(BytesStart::new("body")))
            .map_err(xml_emit_err("mqxliff"))?;

        for unit in &file.units {
            for (s_idx, seg) in unit.segments.iter().enumerate() {
                let mut tu = BytesStart::new("trans-unit");
                let tu_id = if unit.segments.len() == 1 {
                    unit.id.clone()
                } else {
                    format!("{}-{}", unit.id, s_idx + 1)
                };
                tu.push_attribute(("id", tu_id.as_str()));
                if let Some(ref key) = unit.key {
                    tu.push_attribute(("resname", key.as_str()));
                }
                if !unit.translate {
                    tu.push_attribute(("translate", "no"));
                }
                let mq_status = mq_status_from_segment(seg);
                tu.push_attribute(("mq:status", mq_status));
                if let Some(pct) = seg.match_score {
                    let pct_s = pct.to_string();
                    tu.push_attribute(("mq:percent", pct_s.as_str()));
                }
                if seg.locked {
                    tu.push_attribute(("mq:locked", "locked"));
                }
                if let Some(max_len) = unit.max_length {
                    let ml = max_len.to_string();
                    tu.push_attribute(("mq:maxlengthchars", ml.as_str()));
                }
                for (mk, mv) in &seg.metadata {
                    if mk.starts_with("mq:")
                        && !mk.starts_with("mq:comment:")
                        && !matches!(
                            mk.as_str(),
                            "mq:status"
                                | "mq:percent"
                                | "mq:locked"
                                | "mq:maxlengthchars"
                                | "mq:comment_created"
                                | "mq:comment_severity"
                        )
                    {
                        tu.push_attribute((mk.as_str(), mv.as_str()));
                    }
                }
                writer
                    .write_event(Event::Start(tu))
                    .map_err(xml_emit_err("mqxliff"))?;

                write_inline_element(&mut writer, BytesStart::new("source"), "mqxliff", |w| {
                    write_xliff_richtext(w, &seg.source, "mqxliff")
                })?;
                write_inline_element(&mut writer, BytesStart::new("target"), "mqxliff", |w| {
                    match seg.target {
                        Some(ref trg) => write_xliff_richtext(w, trg, "mqxliff"),
                        None => Ok(()),
                    }
                })?;

                if !seg.notes.is_empty() {
                    writer
                        .write_event(Event::Start(BytesStart::new("mq:comments")))
                        .map_err(xml_emit_err("mqxliff"))?;
                    for (idx, note) in seg.notes.iter().enumerate() {
                        let id = note.id.clone().unwrap_or_else(|| format!("mq-{}", idx + 1));
                        let detail = |attribute| {
                            seg.metadata
                                .get(&mq_comment_key(&id, attribute))
                                .map(String::as_str)
                        };
                        // Documents imported by earlier versions hold one shared value.
                        let shared = |key| {
                            (note.id.is_none())
                                .then(|| seg.metadata.get(key).map(String::as_str))
                                .flatten()
                        };
                        let mut c_el = BytesStart::new("mq:comment");
                        c_el.push_attribute(("id", id.as_str()));
                        c_el.push_attribute((
                            "creatoruser",
                            note.author.as_deref().unwrap_or_default(),
                        ));
                        if let Some(time) = detail("time").or_else(|| shared("mq:comment_created"))
                        {
                            c_el.push_attribute(("time", time));
                        }
                        c_el.push_attribute(("deleted", "false"));
                        c_el.push_attribute(("category", detail("category").unwrap_or("0")));
                        c_el.push_attribute((
                            "appliesto",
                            detail("appliesto").unwrap_or(match note.applies_to {
                                Some(NoteTarget::Source) => "Source",
                                Some(NoteTarget::Unit) => "Row",
                                _ => "Target",
                            }),
                        ));
                        c_el.push_attribute(("origin", detail("origin").unwrap_or("User")));
                        let severity = detail("severity")
                            .or_else(|| shared("mq:comment_severity"))
                            .or(note.priority.map(|p| match p {
                                0..=2 => "Error",
                                3..=5 => "Warning",
                                _ => "Information",
                            }));
                        if let Some(severity) = severity {
                            c_el.push_attribute(("severity", severity));
                        }
                        write_inline_element(&mut writer, c_el, "mqxliff", |w| {
                            w.write_event(Event::Text(BytesText::new(&note.text)))
                                .map_err(xml_emit_err("mqxliff"))
                        })?;
                    }
                    writer
                        .write_event(Event::End(BytesEnd::new("mq:comments")))
                        .map_err(xml_emit_err("mqxliff"))?;
                }

                for note in &unit.notes {
                    write_xliff_note(&mut writer, note, "mqxliff")?;
                }

                writer
                    .write_event(Event::End(BytesEnd::new("trans-unit")))
                    .map_err(xml_emit_err("mqxliff"))?;
            }
        }

        writer
            .write_event(Event::End(BytesEnd::new("body")))
            .map_err(xml_emit_err("mqxliff"))?;
        writer
            .write_event(Event::End(BytesEnd::new("file")))
            .map_err(xml_emit_err("mqxliff"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new("xliff")))
        .map_err(xml_emit_err("mqxliff"))?;

    finish_xml(writer, "mqxliff")
}

fn mq_status_from_segment(seg: &Segment) -> &'static str {
    // The original status only stands while the segment is still in the state it stood for.
    if let Some(ref sub) = seg.sub_state
        && let Some(raw) = sub.strip_prefix("mq:")
        && map_mq_status(Some(raw), seg.target.is_some()).0 == seg.state
    {
        match raw {
            "NotStarted" => return "NotStarted",
            "Edited" => return "Edited",
            "PartiallyEdited" => return "PartiallyEdited",
            "PreTranslated" => return "PreTranslated",
            "AssembledFromFragments" => return "AssembledFromFragments",
            "MachineTranslated" => return "MachineTranslated",
            "ManuallyConfirmed" => return "ManuallyConfirmed",
            "Reviewer1Confirmed" => return "Reviewer1Confirmed",
            "Reviewer2Confirmed" => return "Reviewer2Confirmed",
            "Proofread" => return "Proofread",
            "Rejected" => return "Rejected",
            _ => {}
        }
    }
    match seg.state {
        SegmentState::Initial => "NotStarted",
        SegmentState::NeedsTranslation => "Edited",
        SegmentState::Translated => "ManuallyConfirmed",
        SegmentState::NeedsReview => "Rejected",
        SegmentState::Reviewed => "Reviewer1Confirmed",
        SegmentState::Final => "Proofread",
        SegmentState::SignedOff => "Reviewer2Confirmed",
        SegmentState::Locked => "Reviewer1Confirmed",
    }
}

// ---------------------------------------------------------------------------
// Shared XLIFF 1.2 Inline-Tag XML Helpers (SDLXLIFF / MQXLIFF / Crowdin XLIFF)
// ---------------------------------------------------------------------------

/// Deepest inline-element nesting accepted. The parser recurses once per level, so an
/// unbounded depth would let one file overflow the stack and abort the process.
const MAX_INLINE_DEPTH: usize = 128;

/// Parse inline content up to `</end_tag>`, returning it with the IDs of every Trados
/// comment that marks part of it.
fn parse_xliff_richtext(
    reader: &mut Reader<&[u8]>,
    end_tag: &str,
) -> Result<(RichText, Vec<String>)> {
    let mut inline = InlineContent::default();
    parse_inline_until(reader, end_tag, &mut inline, 0)?;
    Ok(inline.finish())
}

#[derive(Default)]
struct InlineContent {
    parts: Vec<TextPart>,
    comment_ids: Vec<String>,
}

impl InlineContent {
    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(TextPart::Text(last)) = self.parts.last_mut() {
            last.push_str(text);
        } else {
            self.parts.push(TextPart::Text(text.to_string()));
        }
    }

    fn push_comment_id(&mut self, id: String) {
        if !self.comment_ids.contains(&id) {
            self.comment_ids.push(id);
        }
    }

    fn finish(self) -> (RichText, Vec<String>) {
        (RichText { parts: self.parts }, self.comment_ids)
    }
}

fn parse_inline_until(
    reader: &mut Reader<&[u8]>,
    end_tag: &str,
    out: &mut InlineContent,
    depth: usize,
) -> Result<()> {
    if depth > MAX_INLINE_DEPTH {
        return Err(xliff_parse_err(format!(
            "inline elements are nested too deeply (limit {MAX_INLINE_DEPTH})"
        )));
    }
    let mut open_mrks = 0usize;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                if lname == "mrk" {
                    if let Some(cid) = sdl_comment_id(e)? {
                        out.push_comment_id(cid);
                    }
                    open_mrks += 1;
                } else {
                    parse_inline_element(reader, e, &lname, out, depth)?;
                }
            }
            Ok(Event::Empty(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                parse_empty_inline_element(e, &lname, out)?;
            }
            Ok(Event::Text(ref t)) => {
                out.push_text(&t.unescape().map_err(|e| xliff_parse_err(e.to_string()))?);
            }
            Ok(Event::CData(ref c)) => out.push_text(&String::from_utf8_lossy(c.as_ref())),
            Ok(Event::End(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                if lname == "mrk" && open_mrks > 0 {
                    open_mrks -= 1;
                } else if lname == end_tag {
                    break;
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(xliff_parse_err(err.to_string())),
            _ => {}
        }
        buf.clear();
    }
    Ok(())
}

fn xliff_parse_err(message: String) -> BifolioError {
    BifolioError::FormatParse {
        format: "xliff".to_string(),
        message,
        line: None,
        column: None,
    }
}

/// The comment ID of a Trados `<mrk mtype="x-sdl-comment" sdl:cid="...">`.
fn sdl_comment_id(e: &BytesStart<'_>) -> Result<Option<String>> {
    for attr in e.attributes().flatten() {
        if local_name_str(attr.key.as_ref()) == "cid" {
            return decode_attr(&attr).map(Some);
        }
    }
    Ok(None)
}

/// Build a tag from an inline element's attributes. `rid` pairs `<bpt>` with `<ept>` where
/// their own IDs differ, as memoQ writes them.
fn inline_tag(e: &BytesStart<'_>, lname: &str, kind: TagKind, seq: usize) -> Result<InlineTag> {
    let mut id = String::new();
    let mut rid = None;
    let mut name = Some(lname.to_string());
    let mut equiv_text = None;
    let mut disp = None;
    let mut original_data = None;
    for attr in e.attributes().flatten() {
        let k = local_name_str(attr.key.as_ref());
        let v = decode_attr(&attr)?;
        match k.as_str() {
            "id" => id = v,
            "rid" => rid = Some(v),
            "ctype" => name = Some(v),
            "equiv-text" | "equiv" => equiv_text = Some(v),
            "disp" | "displaytext" => disp = Some(v),
            "val" => original_data = Some(v),
            _ => {}
        }
    }
    if id.is_empty() {
        id = rid.clone().unwrap_or_else(|| format!("t{seq}"));
    }
    let paired_id =
        matches!(kind, TagKind::Open | TagKind::Close).then(|| rid.unwrap_or_else(|| id.clone()));
    Ok(InlineTag {
        id,
        kind,
        name,
        original_data,
        equiv_text,
        disp,
        can_copy: true,
        can_delete: true,
        can_reorder: true,
        paired_id,
        position: None,
    })
}

fn parse_inline_element(
    reader: &mut Reader<&[u8]>,
    e: &BytesStart<'_>,
    lname: &str,
    out: &mut InlineContent,
    depth: usize,
) -> Result<()> {
    let seq = out.parts.len() + 1;
    match lname {
        "g" | "pc" => {
            let open = inline_tag(e, lname, TagKind::Open, seq)?;
            let close = InlineTag {
                kind: TagKind::Close,
                ..open.clone()
            };
            out.parts.push(TextPart::Tag(open));
            parse_inline_until(reader, lname, out, depth + 1)?;
            out.parts.push(TextPart::Tag(close));
        }
        "bpt" | "ept" | "ph" | "it" => {
            let kind = match lname {
                "bpt" => TagKind::Open,
                "ept" => TagKind::Close,
                _ => TagKind::Placeholder,
            };
            let mut tag = inline_tag(e, lname, kind, seq)?;
            let raw_code = read_plain_element_text(reader, lname, "xliff")?;
            tag.original_data = (!raw_code.is_empty()).then_some(raw_code);
            out.parts.push(TextPart::Tag(tag));
        }
        // Look through unknown wrapper elements (e.g. `<mq:rxt>`).
        _ => parse_inline_until(reader, lname, out, depth + 1)?,
    }
    Ok(())
}

fn parse_empty_inline_element(
    e: &BytesStart<'_>,
    lname: &str,
    out: &mut InlineContent,
) -> Result<()> {
    let seq = out.parts.len() + 1;
    match lname {
        "mrk" => {
            if let Some(cid) = sdl_comment_id(e)? {
                out.push_comment_id(cid);
            }
        }
        "g" | "pc" => {
            let open = inline_tag(e, lname, TagKind::Open, seq)?;
            let close = InlineTag {
                kind: TagKind::Close,
                ..open.clone()
            };
            out.parts.push(TextPart::Tag(open));
            out.parts.push(TextPart::Tag(close));
        }
        _ => {
            let kind = match lname {
                "bpt" | "bx" => TagKind::Open,
                "ept" | "ex" => TagKind::Close,
                _ => TagKind::Placeholder,
            };
            out.parts
                .push(TextPart::Tag(inline_tag(e, lname, kind, seq)?));
        }
    }
    Ok(())
}

/// Write one element whose content must not pick up indentation from `writer`, because
/// whitespace between inline tags is part of the text.
fn write_inline_element(
    writer: &mut Writer<Vec<u8>>,
    start: BytesStart<'_>,
    fmt: &'static str,
    content: impl FnOnce(&mut Writer<Vec<u8>>) -> Result<()>,
) -> Result<()> {
    let mut inner = Writer::new(Vec::new());
    content(&mut inner)?;
    let inner = String::from_utf8(inner.into_inner()).map_err(|e| BifolioError::FormatEmit {
        format: fmt.to_string(),
        message: e.to_string(),
    })?;
    let end = start.to_end().into_owned();
    writer
        .write_event(Event::Start(start))
        .map_err(xml_emit_err(fmt))?;
    writer
        .write_event(Event::Text(BytesText::from_escaped(inner)))
        .map_err(xml_emit_err(fmt))?;
    writer
        .write_event(Event::End(end))
        .map_err(xml_emit_err(fmt))
}

/// Drop characters XML 1.0 cannot represent, such as a control character pasted into a target.
fn finish_xml(writer: Writer<Vec<u8>>, fmt: &'static str) -> Result<Vec<u8>> {
    let xml = String::from_utf8(writer.into_inner()).map_err(|e| BifolioError::FormatEmit {
        format: fmt.to_string(),
        message: e.to_string(),
    })?;
    let legal = |c: char| !matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}');
    if xml.chars().all(legal) {
        return Ok(xml.into_bytes());
    }
    Ok(xml.chars().filter(|c| legal(*c)).collect::<String>().into())
}

/// Whether a tag came from, or belongs in, a code-bearing `<bpt>` or `<ept>`.
fn is_native_code_tag(tag: &InlineTag) -> bool {
    tag.original_data.is_some() || matches!(tag.name.as_deref(), Some("bpt" | "ept"))
}

/// Indexes of open and close tags that nest properly, and so can be written as `<g>...</g>`.
fn paired_g_tags(rt: &RichText) -> BTreeSet<usize> {
    let mut open: Vec<(usize, &InlineTag)> = Vec::new();
    let mut paired = BTreeSet::new();
    for (idx, part) in rt.parts.iter().enumerate() {
        let TextPart::Tag(tag) = part else { continue };
        if is_native_code_tag(tag) || matches!(tag.name.as_deref(), Some("bx" | "ex")) {
            continue;
        }
        match tag.kind {
            TagKind::Open => open.push((idx, tag)),
            TagKind::Close => {
                // Closing tags stored by earlier versions had generated IDs and no pair ID.
                let anonymous = tag.paired_id.is_none() && tag.id.starts_with("g_end_");
                let found = open.iter().rposition(|(_, o)| anonymous || o.id == tag.id);
                if let Some(at) = found {
                    paired.extend([open[at].0, idx]);
                    open.truncate(at);
                }
            }
            TagKind::Placeholder | TagKind::Paired => {}
        }
    }
    paired
}

fn write_xliff_richtext(
    writer: &mut Writer<Vec<u8>>,
    rt: &RichText,
    fmt: &'static str,
) -> Result<()> {
    let g_tags = paired_g_tags(rt);
    for (idx, part) in rt.parts.iter().enumerate() {
        let tag = match part {
            TextPart::Text(t) => {
                writer
                    .write_event(Event::Text(BytesText::new(t)))
                    .map_err(xml_emit_err(fmt))?;
                continue;
            }
            TextPart::Tag(tag) => tag,
        };
        let is_g = g_tags.contains(&idx);
        if is_g && tag.kind == TagKind::Close {
            writer
                .write_event(Event::End(BytesEnd::new("g")))
                .map_err(xml_emit_err(fmt))?;
            continue;
        }
        let element = match tag.kind {
            TagKind::Open if is_g => "g",
            TagKind::Open if is_native_code_tag(tag) => "bpt",
            TagKind::Open => "bx",
            TagKind::Close if is_native_code_tag(tag) => "ept",
            TagKind::Close => "ex",
            TagKind::Placeholder | TagKind::Paired if tag.original_data.is_some() => "ph",
            TagKind::Placeholder | TagKind::Paired => "x",
        };
        let mut el = BytesStart::new(element);
        el.push_attribute(("id", tag.id.as_str()));
        if let Some(ref rid) = tag.paired_id
            && *rid != tag.id
        {
            el.push_attribute(("rid", rid.as_str()));
        }
        // A tag without a `ctype` is named after its element; that name is not a `ctype`.
        if let Some(ref name) = tag.name
            && !matches!(
                name.as_str(),
                "g" | "pc" | "bpt" | "ept" | "bx" | "ex" | "ph" | "it" | "x"
            )
            && element != "ept"
            && element != "ex"
        {
            el.push_attribute(("ctype", name.as_str()));
        }
        if let Some(ref eq) = tag.equiv_text {
            el.push_attribute(("equiv-text", eq.as_str()));
        }
        match element {
            "g" => writer.write_event(Event::Start(el)),
            "bpt" | "ept" | "ph" => {
                let end = el.to_end().into_owned();
                let data = tag.original_data.as_deref().unwrap_or_default();
                writer
                    .write_event(Event::Start(el))
                    .and_then(|()| writer.write_event(Event::Text(BytesText::new(data))))
                    .and_then(|()| writer.write_event(Event::End(end)))
            }
            _ => writer.write_event(Event::Empty(el)),
        }
        .map_err(xml_emit_err(fmt))?;
    }
    Ok(())
}

fn parse_xliff_note(reader: &mut Reader<&[u8]>, start: &BytesStart<'_>) -> Result<Note> {
    let mut author = None;
    let mut priority = None;
    let mut applies_to = None;
    for attr in start.attributes().flatten() {
        let k = local_name_str(attr.key.as_ref());
        let v = decode_attr(&attr)?;
        match k.as_str() {
            "from" => author = Some(v),
            "priority" => priority = v.parse::<u8>().ok(),
            "annotates" => {
                applies_to = Some(match v.as_str() {
                    "source" => NoteTarget::Source,
                    "target" => NoteTarget::Target,
                    _ => NoteTarget::Unit,
                });
            }
            _ => {}
        }
    }
    let text = read_plain_element_text(reader, "note", "xliff")?;
    Ok(Note {
        id: None,
        applies_to,
        category: None,
        priority,
        author,
        text,
    })
}

fn write_xliff_note(writer: &mut Writer<Vec<u8>>, note: &Note, fmt: &'static str) -> Result<()> {
    let mut el = BytesStart::new("note");
    if let Some(ref a) = note.author {
        el.push_attribute(("from", a.as_str()));
    }
    if let Some(p) = note.priority {
        let ps = p.to_string();
        el.push_attribute(("priority", ps.as_str()));
    }
    if let Some(ap) = note.applies_to {
        let s = match ap {
            NoteTarget::Source => "source",
            NoteTarget::Target => "target",
            NoteTarget::Unit => "general",
        };
        el.push_attribute(("annotates", s));
    }
    writer
        .write_event(Event::Start(el))
        .map_err(xml_emit_err(fmt))?;
    writer
        .write_event(Event::Text(BytesText::new(&note.text)))
        .map_err(xml_emit_err(fmt))?;
    writer
        .write_event(Event::End(BytesEnd::new("note")))
        .map_err(xml_emit_err(fmt))?;
    Ok(())
}

fn read_plain_element_text(reader: &mut Reader<&[u8]>, end_tag: &str, fmt: &str) -> Result<String> {
    let mut text = String::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Text(ref t)) => {
                let s = t.unescape().map_err(|e| BifolioError::FormatParse {
                    format: fmt.to_string(),
                    message: e.to_string(),
                    line: None,
                    column: None,
                })?;
                text.push_str(&s);
            }
            Ok(Event::CData(ref c)) => {
                text.push_str(&String::from_utf8_lossy(c.as_ref()));
            }
            Ok(Event::End(ref e)) if local_name_str(e.name().as_ref()) == end_tag => break,
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(BifolioError::FormatParse {
                    format: fmt.to_string(),
                    message: err.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(text)
}

fn local_name_str(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    match s.rsplit_once(':') {
        Some((_, local)) => local.to_string(),
        None => s.into_owned(),
    }
}

fn attr_key_str(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).into_owned()
}

fn decode_attr(attr: &quick_xml::events::attributes::Attribute<'_>) -> Result<String> {
    attr.unescape_value()
        .map(|cow| cow.into_owned())
        .map_err(|e| BifolioError::FormatParse {
            format: "xml".to_string(),
            message: e.to_string(),
            line: None,
            column: None,
        })
}

fn xml_emit_err(fmt: &'static str) -> impl Fn(std::io::Error) -> BifolioError {
    move |e| BifolioError::FormatEmit {
        format: fmt.to_string(),
        message: e.to_string(),
    }
}

// ===========================================================================
// 3. Lokalise Key-Export JSON Project Migration
// ===========================================================================

/// Import a Lokalise key-export JSON payload (with plural forms, screenshots/context notes,
/// platform tags, char limits, and multi-locale translations) into a unified [`MigrationBundle`]
/// containing a [`ProjectManifest`] and per-target-locale [`Document`] IRs.
pub fn import_lokalise_json(
    json_input: &str,
    default_source_locale: Option<&LocaleId>,
) -> Result<MigrationBundle> {
    let root: JsonValue = serde_json::from_str(json_input)?;

    let (project_name, project_id, base_lang_raw, keys_arr) = match &root {
        JsonValue::Object(map) => {
            let proj = map.get("project").and_then(JsonValue::as_object);
            let name = proj
                .and_then(|p| p.get("name"))
                .and_then(JsonValue::as_str)
                .unwrap_or("lokalise-project")
                .to_string();
            let pid = proj
                .and_then(|p| p.get("project_id"))
                .and_then(JsonValue::as_str)
                .map(ToString::to_string);
            let base_lang = proj
                .and_then(|p| p.get("base_language_iso"))
                .and_then(JsonValue::as_str)
                .map(ToString::to_string);
            let keys = map
                .get("keys")
                .and_then(JsonValue::as_array)
                .ok_or_else(|| BifolioError::FormatParse {
                    format: "lokalise_json".to_string(),
                    message: "expected top-level 'keys' array in Lokalise JSON".to_string(),
                    line: None,
                    column: None,
                })?;
            (name, pid, base_lang, keys)
        }
        JsonValue::Array(arr) => ("lokalise-project".to_string(), None, None, arr),
        _ => {
            return Err(BifolioError::FormatParse {
                format: "lokalise_json".to_string(),
                message: "Lokalise JSON must be an object with 'keys' or a JSON array".to_string(),
                line: None,
                column: None,
            });
        }
    };

    let source_locale = if let Some(raw) = base_lang_raw {
        LocaleId::parse(&raw)?
    } else if let Some(def) = default_source_locale {
        def.clone()
    } else {
        LocaleId::parse("en")?
    };

    // Discover all target locales present across key translations.
    let mut target_locales_set: BTreeSet<LocaleId> = BTreeSet::new();
    let mut platform_set: BTreeSet<String> = BTreeSet::new();
    let mut report = MigrationReport {
        origin_tool: "lokalise".to_string(),
        ..Default::default()
    };

    for key_val in keys_arr {
        if let Some(plats) = key_val.get("platforms").and_then(JsonValue::as_array) {
            for p in plats.iter().filter_map(JsonValue::as_str) {
                platform_set.insert(p.to_string());
            }
        }
        if let Some(trans) = key_val.get("translations").and_then(JsonValue::as_array) {
            for tr in trans {
                if let Some(lang) = tr.get("language_iso").and_then(JsonValue::as_str)
                    && let Ok(loc) = LocaleId::parse(lang)
                    && loc != source_locale
                {
                    target_locales_set.insert(loc);
                }
            }
        }
    }

    let target_locales: Vec<LocaleId> = target_locales_set.into_iter().collect();
    let mut documents = Vec::with_capacity(target_locales.len());

    // Build one bilingual Document per target locale (or a source-only document if no targets exist).
    let build_locales: Vec<Option<LocaleId>> = if target_locales.is_empty() {
        vec![None]
    } else {
        target_locales.iter().cloned().map(Some).collect()
    };

    for trg_loc_opt in &build_locales {
        let mut units = Vec::with_capacity(keys_arr.len());

        for (idx, key_val) in keys_arr.iter().enumerate() {
            let key_id = key_val
                .get("key_id")
                .map(|v| match v {
                    JsonValue::Number(n) => n.to_string(),
                    JsonValue::String(s) => s.clone(),
                    _ => format!("k{}", idx + 1),
                })
                .unwrap_or_else(|| format!("k{}", idx + 1));

            let key_name = extract_lokalise_key_name(key_val.get("key_name"))
                .unwrap_or_else(|| key_id.clone());
            let description = key_val
                .get("description")
                .and_then(JsonValue::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string);
            let context = key_val
                .get("context")
                .and_then(JsonValue::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string);
            let char_limit = key_val
                .get("char_limit")
                .and_then(JsonValue::as_u64)
                .filter(|&n| n > 0)
                .map(|n| n as usize);
            let is_plural = key_val
                .get("is_plural")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);
            let plural_name = key_val
                .get("plural_name")
                .and_then(JsonValue::as_str)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);

            let mut notes = Vec::new();
            if let Some(desc) = description {
                notes.push(Note {
                    id: None,
                    applies_to: Some(NoteTarget::Unit),
                    category: Some("description".to_string()),
                    priority: None,
                    author: Some("lokalise".to_string()),
                    text: desc,
                });
                report.comments_imported += 1;
            }
            if let Some(shots) = key_val.get("screenshots").and_then(JsonValue::as_array) {
                for shot in shots {
                    let title = shot
                        .get("title")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("screenshot");
                    let url = shot.get("url").and_then(JsonValue::as_str).unwrap_or("");
                    let sdesc = shot
                        .get("description")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("");
                    let text = if sdesc.is_empty() {
                        format!("Screenshot [{title}]: {url}")
                    } else {
                        format!("Screenshot [{title}]: {url} — {sdesc}")
                    };
                    notes.push(Note {
                        id: None,
                        applies_to: Some(NoteTarget::Unit),
                        category: Some("screenshot".to_string()),
                        priority: None,
                        author: Some("lokalise".to_string()),
                        text,
                    });
                    report.comments_imported += 1;
                }
            }

            let mut unit_meta = BTreeMap::new();
            if let Some(plats) = key_val.get("platforms").and_then(JsonValue::as_array) {
                let list: Vec<&str> = plats.iter().filter_map(JsonValue::as_str).collect();
                if !list.is_empty() {
                    unit_meta.insert("lokalise:platforms".to_string(), list.join(","));
                }
            }
            if let Some(tags) = key_val.get("tags").and_then(JsonValue::as_array) {
                let list: Vec<&str> = tags.iter().filter_map(JsonValue::as_str).collect();
                if !list.is_empty() {
                    unit_meta.insert("lokalise:tags".to_string(), list.join(","));
                }
            }
            if let Some(fnames) = key_val.get("filenames").and_then(JsonValue::as_object) {
                for (plat, fname) in fnames {
                    if let Some(s) = fname.as_str()
                        && !s.is_empty()
                    {
                        unit_meta.insert(format!("lokalise:file:{plat}"), s.to_string());
                    }
                }
            }

            // Extract source and target translations.
            let trans_arr = key_val
                .get("translations")
                .and_then(JsonValue::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);

            let src_tr = find_lokalise_translation(trans_arr, &source_locale);
            let trg_tr = trg_loc_opt
                .as_ref()
                .and_then(|loc| find_lokalise_translation(trans_arr, loc));

            let (source_rt, source_plurals) = extract_lokalise_text_and_plurals(src_tr, is_plural);
            let (target_rt, target_plurals) = match trg_tr {
                Some(t) => {
                    let (rt, pl) = extract_lokalise_text_and_plurals(Some(t), is_plural);
                    (if rt.is_empty() { None } else { Some(rt) }, pl)
                }
                None => (None, BTreeMap::new()),
            };

            let plurals = if is_plural || !source_plurals.is_empty() || !target_plurals.is_empty() {
                report.plural_units += 1;
                Some(PluralForms {
                    variable: plural_name.or_else(|| Some("count".to_string())),
                    source_forms: source_plurals,
                    target_forms: target_plurals,
                })
            } else {
                None
            };

            let (state, approved, mut seg_meta) =
                extract_lokalise_state(trg_tr, target_rt.is_some());
            if let Some(tr) = trg_tr {
                if let Some(email) = tr.get("modified_by_email").and_then(JsonValue::as_str) {
                    seg_meta.insert("lokalise:modified_by".to_string(), email.to_string());
                }
                if let Some(at) = tr.get("modified_at").and_then(JsonValue::as_str) {
                    seg_meta.insert("lokalise:modified_at".to_string(), at.to_string());
                }
            }

            if target_rt.is_some() {
                report.translated_segments += 1;
            }
            if matches!(
                state,
                SegmentState::Reviewed | SegmentState::Final | SegmentState::SignedOff
            ) {
                report.reviewed_segments += 1;
            }

            let seg = Segment {
                id: "1".to_string(),
                unit_id: Some(key_id.clone()),
                source: source_rt,
                target: target_rt,
                state,
                sub_state: None,
                locked: false,
                approved,
                match_origin: Some(MatchOrigin::Migrated),
                match_score: None,
                notes: Vec::new(),
                metadata: seg_meta,
            };

            report.units_imported += 1;
            report.segments_imported += 1;

            units.push(TranslationUnit {
                id: key_id,
                key: Some(key_name),
                context,
                segments: vec![seg],
                notes,
                plurals,
                max_length: char_limit,
                max_width_px: None,
                translate: true,
                metadata: unit_meta,
            });
        }

        let doc_suffix = trg_loc_opt
            .as_ref()
            .map(|l| l.canonical())
            .unwrap_or_else(|| source_locale.canonical());
        let file = FileUnit {
            id: "f1".to_string(),
            original_path: format!("lokalise/{doc_suffix}.json"),
            source_locale: Some(source_locale.clone()),
            target_locale: trg_loc_opt.clone(),
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        };

        let mut doc_meta = BTreeMap::new();
        doc_meta.insert("migration_origin".to_string(), "lokalise".to_string());
        if let Some(ref pid) = project_id {
            doc_meta.insert("lokalise:project_id".to_string(), pid.clone());
        }

        documents.push(Document {
            id: format!("{project_name}-{doc_suffix}"),
            source_format: SourceFormat::JsonNested,
            source_locale: source_locale.clone(),
            target_locale: trg_loc_opt.clone(),
            files: vec![file],
            skeleton: None,
            metadata: doc_meta,
        });
    }

    report.documents_created = documents.len();
    report.locales = target_locales.iter().map(LocaleId::canonical).collect();

    let mut mig_extra = BTreeMap::new();
    if !platform_set.is_empty() {
        mig_extra.insert(
            "platforms".to_string(),
            platform_set.into_iter().collect::<Vec<_>>().join(","),
        );
    }

    let manifest = ProjectManifest {
        project: ProjectSection {
            name: project_name,
            source_locale: source_locale.clone(),
            target_locales,
            root_dir: None,
            version: Some("1".to_string()),
        },
        files: vec![FileMapping {
            source: format!("locales/{}/*.json", source_locale.canonical()),
            target: "locales/{locale}/{filename}".to_string(),
            format: Some(SourceFormat::JsonNested),
            ignore: Vec::new(),
            export_only_approved: false,
        }],
        tm: TmSection::default(),
        glossary: GlossarySection::default(),
        lqa: LqaProfileSection::default(),
        ci: CiGatePolicy::default(),
        migration: Some(MigrationMetadata {
            origin_tool: "lokalise".to_string(),
            origin_project_id: project_id,
            migrated_at: None,
            extra: mig_extra,
        }),
    };

    Ok(MigrationBundle {
        manifest,
        documents,
        report,
    })
}

fn extract_lokalise_key_name(val: Option<&JsonValue>) -> Option<String> {
    match val? {
        JsonValue::String(s) => Some(s.clone()),
        JsonValue::Object(map) => {
            for pref in ["web", "ios", "android", "other"] {
                if let Some(s) = map.get(pref).and_then(JsonValue::as_str)
                    && !s.is_empty()
                {
                    return Some(s.to_string());
                }
            }
            map.values().find_map(|v| {
                v.as_str()
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
            })
        }
        _ => None,
    }
}

fn find_lokalise_translation<'a>(
    trans: &'a [JsonValue],
    locale: &LocaleId,
) -> Option<&'a JsonValue> {
    // Prefer exact canonical match, fall back to language-only match.
    for tr in trans {
        if let Some(lang) = tr.get("language_iso").and_then(JsonValue::as_str)
            && let Ok(parsed) = LocaleId::parse(lang)
            && parsed == *locale
        {
            return Some(tr);
        }
    }
    for tr in trans {
        if let Some(lang) = tr.get("language_iso").and_then(JsonValue::as_str)
            && let Ok(parsed) = LocaleId::parse(lang)
            && parsed.same_language(locale)
        {
            return Some(tr);
        }
    }
    None
}

fn extract_lokalise_text_and_plurals(
    tr_opt: Option<&JsonValue>,
    is_plural: bool,
) -> (RichText, BTreeMap<PluralCategory, RichText>) {
    let mut plurals = BTreeMap::new();
    let Some(tr) = tr_opt else {
        return (RichText::empty(), plurals);
    };
    let Some(raw) = tr.get("translation") else {
        return (RichText::empty(), plurals);
    };

    match raw {
        JsonValue::Object(map) => {
            for (k, v) in map {
                if let (Some(cat), Some(text)) = (PluralCategory::parse(k), v.as_str()) {
                    plurals.insert(cat, RichText::plain(text));
                }
            }
            let primary = plurals
                .get(&PluralCategory::Other)
                .or_else(|| plurals.values().next())
                .cloned()
                .unwrap_or_else(RichText::empty);
            (primary, plurals)
        }
        JsonValue::String(s) => {
            if is_plural
                && s.trim_start().starts_with('{')
                && let Ok(JsonValue::Object(map)) = serde_json::from_str::<JsonValue>(s)
            {
                for (k, v) in &map {
                    if let (Some(cat), Some(text)) = (PluralCategory::parse(k), v.as_str()) {
                        plurals.insert(cat, RichText::plain(text));
                    }
                }
                if !plurals.is_empty() {
                    let primary = plurals
                        .get(&PluralCategory::Other)
                        .or_else(|| plurals.values().next())
                        .cloned()
                        .unwrap_or_else(RichText::empty);
                    return (primary, plurals);
                }
            }
            (RichText::plain(s.clone()), plurals)
        }
        _ => (RichText::empty(), plurals),
    }
}

fn extract_lokalise_state(
    tr_opt: Option<&JsonValue>,
    has_target: bool,
) -> (SegmentState, bool, BTreeMap<String, String>) {
    let mut meta = BTreeMap::new();
    let Some(tr) = tr_opt else {
        return (SegmentState::Initial, false, meta);
    };
    let is_reviewed = tr
        .get("is_reviewed")
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);
    let is_unverified = tr
        .get("is_unverified")
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);
    let is_fuzzy = tr
        .get("is_fuzzy")
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);

    if is_fuzzy {
        meta.insert("lokalise:fuzzy".to_string(), "true".to_string());
    }
    if is_unverified {
        meta.insert("lokalise:unverified".to_string(), "true".to_string());
    }

    if !has_target {
        (SegmentState::NeedsTranslation, false, meta)
    } else if is_reviewed && !is_fuzzy && !is_unverified {
        (SegmentState::Reviewed, true, meta)
    } else if is_fuzzy || is_unverified {
        (SegmentState::NeedsReview, false, meta)
    } else {
        (SegmentState::Translated, false, meta)
    }
}

// ===========================================================================
// 4. Crowdin `crowdin.yml` + JSON/XLIFF Bundle Migration
// ===========================================================================

/// Single `files:` entry parsed from `crowdin.yml`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CrowdinFileEntry {
    pub source: String,
    pub translation: String,
    #[serde(default)]
    pub ignore: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_option: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_type: Option<String>,
    #[serde(default)]
    pub export_only_approved: bool,
    /// Crowdin `languages_mapping` e.g. `two_letters_code -> { "zh-CN": "zh_Hans" }`.
    #[serde(default)]
    pub languages_mapping: BTreeMap<String, BTreeMap<String, String>>,
}

/// Parsed Crowdin `crowdin.yml` configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CrowdinConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id_env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_token_env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default)]
    pub preserve_hierarchy: bool,
    #[serde(default)]
    pub files: Vec<CrowdinFileEntry>,
}

/// Parse a Crowdin `crowdin.yml` / `crowdin.yaml` configuration file.
pub fn parse_crowdin_yml(input: &str) -> Result<CrowdinConfig> {
    let mut cfg = CrowdinConfig::default();
    let mut in_files = false;
    let mut in_ignore = false;
    let mut in_lang_mapping = false;
    let mut cur_lang_map_key: Option<String> = None;
    let mut lang_map_indent: usize = 0;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let clean = strip_yaml_comment(raw_line);
        let trimmed = clean.trim();
        if trimmed.is_empty() || trimmed == "---" || trimmed == "..." {
            continue;
        }
        let indent = clean.len() - clean.trim_start().len();

        // Top-level keys (indent == 0)
        if indent == 0 {
            in_ignore = false;
            in_lang_mapping = false;
            cur_lang_map_key = None;

            if let Some((k, v)) = split_yaml_kv(trimmed) {
                match k {
                    "files" => {
                        in_files = true;
                    }
                    "project_id" => {
                        in_files = false;
                        cfg.project_id = Some(unquote_yaml(v));
                    }
                    "project_id_env" => {
                        in_files = false;
                        cfg.project_id_env = Some(unquote_yaml(v));
                    }
                    "api_token_env" => {
                        in_files = false;
                        cfg.api_token_env = Some(unquote_yaml(v));
                    }
                    "base_path" => {
                        in_files = false;
                        cfg.base_path = Some(unquote_yaml(v));
                    }
                    "base_url" => {
                        in_files = false;
                        cfg.base_url = Some(unquote_yaml(v));
                    }
                    "preserve_hierarchy" => {
                        in_files = false;
                        cfg.preserve_hierarchy = unquote_yaml(v).eq_ignore_ascii_case("true");
                    }
                    _ => {
                        in_files = false;
                    }
                }
            }
            continue;
        }

        if !in_files {
            continue;
        }

        // Inside `files:` list
        if let Some(after_dash) = trimmed.strip_prefix('-') {
            let after_dash = after_dash.trim();
            if in_ignore && indent > 2 && !after_dash.contains(':') {
                if let Some(entry) = cfg.files.last_mut() {
                    entry.ignore.push(unquote_yaml(after_dash));
                }
                continue;
            }
            // Start of a new file entry
            in_ignore = false;
            in_lang_mapping = false;
            cur_lang_map_key = None;
            cfg.files.push(CrowdinFileEntry::default());
            if !after_dash.is_empty()
                && let Some((k, v)) = split_yaml_kv(after_dash)
                && let Some(entry) = cfg.files.last_mut()
            {
                apply_crowdin_file_kv(entry, k, v);
            }
            continue;
        }

        // Nested `languages_mapping:` sub-keys
        if in_lang_mapping && indent > lang_map_indent {
            if let Some((k, v)) = split_yaml_kv(trimmed) {
                let key = unquote_yaml(k);
                let val = unquote_yaml(v);
                if val.is_empty() {
                    cur_lang_map_key = Some(key);
                } else if let (Some(map_key), Some(entry)) =
                    (cur_lang_map_key.as_ref(), cfg.files.last_mut())
                {
                    entry
                        .languages_mapping
                        .entry(map_key.clone())
                        .or_default()
                        .insert(key, val);
                }
            }
            continue;
        } else {
            in_lang_mapping = false;
            cur_lang_map_key = None;
        }

        if let Some((k, v)) = split_yaml_kv(trimmed) {
            if k == "ignore" {
                in_ignore = true;
                let v_trim = v.trim();
                if v_trim.starts_with('[')
                    && v_trim.ends_with(']')
                    && let Some(entry) = cfg.files.last_mut()
                {
                    for item in v_trim[1..v_trim.len() - 1].split(',') {
                        let s = unquote_yaml(item);
                        if !s.is_empty() {
                            entry.ignore.push(s);
                        }
                    }
                    in_ignore = false;
                }
            } else if k == "languages_mapping" {
                in_ignore = false;
                in_lang_mapping = true;
                lang_map_indent = indent;
            } else {
                in_ignore = false;
                if let Some(entry) = cfg.files.last_mut() {
                    apply_crowdin_file_kv(entry, k, v);
                } else {
                    return Err(BifolioError::FormatParse {
                        format: "crowdin_yml".to_string(),
                        message: format!("unexpected key '{k}' before file list entry"),
                        line: Some(line_no),
                        column: None,
                    });
                }
            }
        }
    }

    if cfg.files.is_empty() {
        return Err(BifolioError::FormatParse {
            format: "crowdin_yml".to_string(),
            message: "crowdin.yml contains no 'files' mappings".to_string(),
            line: None,
            column: None,
        });
    }

    Ok(cfg)
}

fn apply_crowdin_file_kv(entry: &mut CrowdinFileEntry, key: &str, raw_val: &str) {
    let val = unquote_yaml(raw_val);
    match key {
        "source" => entry.source = val,
        "translation" => entry.translation = val,
        "update_option" => entry.update_option = Some(val),
        "dest" => entry.dest = Some(val),
        "type" => entry.file_type = Some(val),
        "export_only_approved" => {
            entry.export_only_approved = val.eq_ignore_ascii_case("true") || val == "1";
        }
        _ => {}
    }
}

/// Convert a Crowdin translation path template into a Bifolio `[[files]].target` template.
pub fn crowdin_pattern_to_bifolio(pattern: &str) -> String {
    pattern
        .trim_start_matches('/')
        .replace("%locale%", "{locale}")
        .replace("%locale_with_underscore%", "{locale_underscore}")
        .replace("%two_letters_code%", "{language}")
        .replace("%three_letters_code%", "{language}")
        .replace("%original_file_name%", "{filename}")
        .replace("%file_name%", "{stem}")
        .replace("%file_extension%", "{ext}")
        .replace("%original_path%", "{dir}")
}

/// Import a Crowdin project bundle (`crowdin.yml` + map of `relative_path -> file_contents`
/// containing JSON and/or XLIFF files) into a unified [`MigrationBundle`].
pub fn import_crowdin_bundle(
    crowdin_yml: &str,
    bundle_files: &BTreeMap<String, String>,
    source_locale: &LocaleId,
    target_locales: &[LocaleId],
    project_name: &str,
) -> Result<MigrationBundle> {
    let cfg = parse_crowdin_yml(crowdin_yml)?;

    // Normalize bundle paths (strip leading `/`).
    let norm_files: BTreeMap<String, &str> = bundle_files
        .iter()
        .map(|(k, v)| (k.trim_start_matches('/').to_string(), v.as_str()))
        .collect();

    let mut report = MigrationReport {
        origin_tool: "crowdin".to_string(),
        ..Default::default()
    };

    let mut documents: Vec<Document> = Vec::new();
    let mut bifolio_mappings: Vec<FileMapping> = Vec::new();
    let mut discovered_locales: BTreeSet<LocaleId> = target_locales.iter().cloned().collect();

    for entry in &cfg.files {
        let src_glob = entry.source.trim_start_matches('/').to_string();
        let trg_template = crowdin_pattern_to_bifolio(&entry.translation);
        let fmt_hint = entry
            .file_type
            .as_deref()
            .and_then(crate::project::parse_source_format)
            .or_else(|| {
                norm_files
                    .iter()
                    .find(|(path, _)| matches_glob(&src_glob, path))
                    .and_then(|(path, content)| SourceFormat::detect(path, content.as_bytes()))
                    .or_else(|| SourceFormat::from_path_hint(&src_glob))
            });

        bifolio_mappings.push(FileMapping {
            source: src_glob.clone(),
            target: trg_template.clone(),
            format: fmt_hint,
            ignore: entry.ignore.clone(),
            export_only_approved: entry.export_only_approved,
        });

        // Find all matching source files in the bundle.
        let matching_sources: Vec<&String> = norm_files
            .keys()
            .filter(|path| {
                matches_glob(&src_glob, path)
                    && !entry.ignore.iter().any(|ig| matches_glob(ig, path))
            })
            .collect();

        for src_path in matching_sources {
            let src_content = norm_files[src_path];
            let lower = src_path.to_ascii_lowercase();

            if lower.ends_with(".xlf") || lower.ends_with(".xliff") {
                // Bilingual XLIFF file inside Crowdin bundle.
                let doc = parse_generic_xliff(src_content.as_bytes(), src_path)?;
                if let Some(ref tl) = doc.target_locale {
                    discovered_locales.insert(tl.clone());
                }
                for (_, _, seg) in doc.all_segments() {
                    report.segments_imported += 1;
                    if seg.target.is_some() {
                        report.translated_segments += 1;
                    }
                    if matches!(
                        seg.state,
                        SegmentState::Reviewed | SegmentState::Final | SegmentState::SignedOff
                    ) {
                        report.reviewed_segments += 1;
                    }
                    if seg.locked {
                        report.locked_segments += 1;
                    }
                }
                report.units_imported += doc.files.iter().map(|f| f.units.len()).sum::<usize>();
                documents.push(doc);
                continue;
            }

            if lower.ends_with(".json") {
                let src_kv = flatten_json_strings(src_content)?;

                for locale in target_locales {
                    let trg_path = resolve_crowdin_target_path(
                        &entry.translation,
                        src_path,
                        locale,
                        &entry.languages_mapping,
                    );
                    let trg_kv = match norm_files.get(&trg_path) {
                        Some(content) => flatten_json_strings(content)?,
                        None => {
                            report.warnings.push(format!(
                                "target file '{trg_path}' not found in Crowdin bundle for locale '{}'",
                                locale.canonical()
                            ));
                            BTreeMap::new()
                        }
                    };

                    let mut units = Vec::with_capacity(src_kv.len());
                    for (idx, (k, src_val)) in src_kv.iter().enumerate() {
                        let trg_val = trg_kv.get(k);
                        let has_trg = trg_val.is_some_and(|s| !s.is_empty());
                        let state = if has_trg {
                            if entry.export_only_approved {
                                SegmentState::Reviewed
                            } else {
                                SegmentState::Translated
                            }
                        } else {
                            SegmentState::Initial
                        };

                        report.units_imported += 1;
                        report.segments_imported += 1;
                        if has_trg {
                            report.translated_segments += 1;
                        }
                        if state == SegmentState::Reviewed {
                            report.reviewed_segments += 1;
                        }

                        let seg = Segment {
                            id: "1".to_string(),
                            unit_id: Some(format!("u{}", idx + 1)),
                            source: RichText::plain(src_val.clone()),
                            target: trg_val
                                .filter(|s| !s.is_empty())
                                .map(|s| RichText::plain(s.clone())),
                            state,
                            sub_state: None,
                            locked: false,
                            approved: state == SegmentState::Reviewed,
                            match_origin: Some(MatchOrigin::Migrated),
                            match_score: None,
                            notes: Vec::new(),
                            metadata: BTreeMap::new(),
                        };

                        units.push(TranslationUnit {
                            id: format!("u{}", idx + 1),
                            key: Some(k.clone()),
                            context: None,
                            segments: vec![seg],
                            notes: Vec::new(),
                            plurals: None,
                            max_length: None,
                            max_width_px: None,
                            translate: true,
                            metadata: BTreeMap::new(),
                        });
                    }

                    let file_unit = FileUnit {
                        id: "f1".to_string(),
                        original_path: src_path.clone(),
                        source_locale: Some(source_locale.clone()),
                        target_locale: Some(locale.clone()),
                        units,
                        skeleton: None,
                        metadata: BTreeMap::new(),
                    };

                    let mut doc_meta = BTreeMap::new();
                    doc_meta.insert("migration_origin".to_string(), "crowdin".to_string());
                    doc_meta.insert("crowdin:target_path".to_string(), trg_path);

                    documents.push(Document {
                        id: format!("{project_name}-{}-{}", src_path, locale.canonical()),
                        source_format: SourceFormat::JsonNested,
                        source_locale: source_locale.clone(),
                        target_locale: Some(locale.clone()),
                        files: vec![file_unit],
                        skeleton: None,
                        metadata: doc_meta,
                    });
                }
            }
        }
    }

    let final_targets: Vec<LocaleId> = discovered_locales.into_iter().collect();
    report.documents_created = documents.len();
    report.locales = final_targets.iter().map(LocaleId::canonical).collect();

    let mut extra = BTreeMap::new();
    if let Some(ref bp) = cfg.base_path {
        extra.insert("base_path".to_string(), bp.clone());
    }
    if cfg.preserve_hierarchy {
        extra.insert("preserve_hierarchy".to_string(), "true".to_string());
    }

    let manifest = ProjectManifest {
        project: ProjectSection {
            name: project_name.to_string(),
            source_locale: source_locale.clone(),
            target_locales: final_targets,
            root_dir: cfg.base_path.clone(),
            version: Some("1".to_string()),
        },
        files: bifolio_mappings,
        tm: TmSection::default(),
        glossary: GlossarySection::default(),
        lqa: LqaProfileSection::default(),
        ci: CiGatePolicy::default(),
        migration: Some(MigrationMetadata {
            origin_tool: "crowdin".to_string(),
            origin_project_id: cfg.project_id.clone(),
            migrated_at: None,
            extra,
        }),
    };

    Ok(MigrationBundle {
        manifest,
        documents,
        report,
    })
}

fn resolve_crowdin_target_path(
    template: &str,
    source_path: &str,
    locale: &LocaleId,
    lang_map: &BTreeMap<String, BTreeMap<String, String>>,
) -> String {
    let canonical = locale.canonical();
    let underscore = canonical.replace('-', "_");
    let two_letter = lang_map
        .get("two_letters_code")
        .and_then(|m| m.get(&canonical).or_else(|| m.get(&locale.language)))
        .cloned()
        .unwrap_or_else(|| locale.language.clone());
    let mapped_locale = lang_map
        .get("locale")
        .and_then(|m| m.get(&canonical).or_else(|| m.get(&locale.language)))
        .cloned()
        .unwrap_or_else(|| canonical.clone());
    let mapped_underscore = lang_map
        .get("locale_with_underscore")
        .and_then(|m| m.get(&canonical).or_else(|| m.get(&locale.language)))
        .cloned()
        .unwrap_or(underscore);

    let filename = source_path.rsplit('/').next().unwrap_or(source_path);
    let (stem, ext) = match filename.rsplit_once('.') {
        Some((s, e)) => (s, e),
        None => (filename, ""),
    };
    let dir = match source_path.rsplit_once('/') {
        Some((d, _)) => d,
        None => "",
    };

    template
        .trim_start_matches('/')
        .replace("%locale%", &mapped_locale)
        .replace("%locale_with_underscore%", &mapped_underscore)
        .replace("%two_letters_code%", &two_letter)
        .replace("%three_letters_code%", &two_letter)
        .replace("%original_file_name%", filename)
        .replace("%file_name%", stem)
        .replace("%file_extension%", ext)
        .replace("%original_path%", dir)
}

fn flatten_json_strings(json_str: &str) -> Result<BTreeMap<String, String>> {
    let val: JsonValue = serde_json::from_str(json_str)?;
    let mut out = BTreeMap::new();
    flatten_json_rec("", &val, &mut out);
    Ok(out)
}

fn flatten_json_rec(prefix: &str, val: &JsonValue, out: &mut BTreeMap<String, String>) {
    match val {
        JsonValue::String(s) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string(), s.clone());
            }
        }
        JsonValue::Object(map) => {
            for (k, v) in map {
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_json_rec(&next, v, out);
            }
        }
        JsonValue::Array(arr) => {
            for (idx, v) in arr.iter().enumerate() {
                let next = format!("{prefix}[{idx}]");
                flatten_json_rec(&next, v, out);
            }
        }
        _ => {}
    }
}

/// Lightweight parser for XLIFF 1.2 or XLIFF 2.0 files embedded inside Crowdin export bundles.
fn parse_generic_xliff(input: &[u8], path_hint: &str) -> Result<Document> {
    let text = String::from_utf8_lossy(input);
    if text.contains("urn:oasis:names:tc:xliff:document:2.") || text.contains("version=\"2.") {
        parse_crowdin_xliff2(input, path_hint)
    } else {
        let mut doc = parse_sdlxliff(input)?;
        doc.source_format = SourceFormat::Xliff12;
        doc.metadata
            .insert("migration_origin".to_string(), "crowdin".to_string());
        Ok(doc)
    }
}

fn parse_crowdin_xliff2(input: &[u8], path_hint: &str) -> Result<Document> {
    let mut reader = Reader::from_reader(input);
    reader.config_mut().trim_text(false);

    let mut src_locale = LocaleId::parse("en")?;
    let mut trg_locale: Option<LocaleId> = None;
    let mut files: Vec<FileUnit> = Vec::new();
    let mut cur_file: Option<FileUnit> = None;
    let mut cur_unit: Option<TranslationUnit> = None;
    let mut cur_seg_id = String::new();
    let mut cur_seg_state = SegmentState::Initial;
    let mut cur_source: Option<RichText> = None;
    let mut cur_target: Option<RichText> = None;
    let mut in_segment = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                match lname.as_str() {
                    "xliff" => {
                        for attr in e.attributes().flatten() {
                            let k = local_name_str(attr.key.as_ref());
                            let v = decode_attr(&attr)?;
                            if k == "srcLang"
                                && let Ok(loc) = LocaleId::parse(&v)
                            {
                                src_locale = loc;
                            } else if k == "trgLang"
                                && let Ok(loc) = LocaleId::parse(&v)
                            {
                                trg_locale = Some(loc);
                            }
                        }
                    }
                    "file" => {
                        let mut fid = format!("f{}", files.len() + 1);
                        let mut orig = path_hint.to_string();
                        for attr in e.attributes().flatten() {
                            let k = local_name_str(attr.key.as_ref());
                            let v = decode_attr(&attr)?;
                            if k == "id" {
                                fid = v;
                            } else if k == "original" {
                                orig = v;
                            }
                        }
                        cur_file = Some(FileUnit {
                            id: fid,
                            original_path: orig,
                            source_locale: Some(src_locale.clone()),
                            target_locale: trg_locale.clone(),
                            units: Vec::new(),
                            skeleton: None,
                            metadata: BTreeMap::new(),
                        });
                    }
                    "unit" => {
                        let mut uid = String::new();
                        let mut key = None;
                        for attr in e.attributes().flatten() {
                            let k = local_name_str(attr.key.as_ref());
                            let v = decode_attr(&attr)?;
                            if k == "id" {
                                uid = v;
                            } else if k == "name" {
                                key = Some(v);
                            }
                        }
                        cur_unit = Some(TranslationUnit {
                            id: uid,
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
                    }
                    "segment" => {
                        in_segment = true;
                        cur_seg_id = "1".to_string();
                        cur_seg_state = SegmentState::Initial;
                        cur_source = None;
                        cur_target = None;
                        for attr in e.attributes().flatten() {
                            let k = local_name_str(attr.key.as_ref());
                            let v = decode_attr(&attr)?;
                            if k == "id" {
                                cur_seg_id = v;
                            } else if k == "state" {
                                cur_seg_state = match v.as_str() {
                                    "translated" => SegmentState::Translated,
                                    "reviewed" => SegmentState::Reviewed,
                                    "final" => SegmentState::Final,
                                    _ => SegmentState::Initial,
                                };
                            }
                        }
                    }
                    "source" if in_segment => {
                        let (rt, _) = parse_xliff_richtext(&mut reader, "source")?;
                        cur_source = Some(rt);
                    }
                    "target" if in_segment => {
                        let (rt, _) = parse_xliff_richtext(&mut reader, "target")?;
                        if !rt.is_empty() {
                            cur_target = Some(rt);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(ref e)) => {
                let lname = local_name_str(e.name().as_ref());
                match lname.as_str() {
                    "segment" => {
                        in_segment = false;
                        if let Some(ref mut u) = cur_unit {
                            let approved = matches!(
                                cur_seg_state,
                                SegmentState::Reviewed | SegmentState::Final
                            );
                            u.segments.push(Segment {
                                id: cur_seg_id.clone(),
                                unit_id: Some(u.id.clone()),
                                source: cur_source.take().unwrap_or_else(RichText::empty),
                                target: cur_target.take(),
                                state: cur_seg_state,
                                sub_state: None,
                                locked: false,
                                approved,
                                match_origin: Some(MatchOrigin::Migrated),
                                match_score: None,
                                notes: Vec::new(),
                                metadata: BTreeMap::new(),
                            });
                        }
                    }
                    "unit" => {
                        if let (Some(f), Some(u)) = (cur_file.as_mut(), cur_unit.take()) {
                            f.units.push(u);
                        }
                    }
                    "file" => {
                        if let Some(f) = cur_file.take() {
                            files.push(f);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(BifolioError::FormatParse {
                    format: "xliff20".to_string(),
                    message: err.to_string(),
                    line: None,
                    column: None,
                });
            }
            _ => {}
        }
        buf.clear();
    }

    let mut meta = BTreeMap::new();
    meta.insert("migration_origin".to_string(), "crowdin".to_string());

    Ok(Document {
        id: path_hint.to_string(),
        source_format: SourceFormat::Xliff20,
        source_locale: src_locale,
        target_locale: trg_locale,
        files,
        skeleton: None,
        metadata: meta,
    })
}

fn strip_yaml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut prev_ws = true;
    for (idx, ch) in line.char_indices() {
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else if in_double {
            if ch == '"' {
                in_double = false;
            }
        } else {
            match ch {
                '\'' => in_single = true,
                '"' => in_double = true,
                '#' if prev_ws => return &line[..idx],
                _ => {}
            }
        }
        prev_ws = ch.is_whitespace();
    }
    line
}

fn split_yaml_kv(line: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    for (idx, ch) in line.char_indices() {
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else if in_double {
            if ch == '"' {
                in_double = false;
            }
        } else {
            match ch {
                '\'' => in_single = true,
                '"' => in_double = true,
                ':' => {
                    let rest = &line[idx + 1..];
                    if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
                        return Some((line[..idx].trim(), rest.trim()));
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn unquote_yaml(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}
