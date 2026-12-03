//! Production-grade Apple `.strings` and Xcode String Catalog `.xcstrings` codecs.

use std::collections::BTreeMap;

use bifolio_core::{
    BifolioError, Document, FileUnit, LocaleId, Note, NoteTarget, PluralCategory, PluralForms,
    Result, RichText, Segment, SegmentState, Skeleton, SkeletonSlot, SourceFormat, TranslationUnit,
};

use crate::util::{detect_line_ending, unit_preferred_text};

fn apple_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn apple_unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('U') | Some('u') => {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        if let Some(&hc) = chars.peek()
                            && hc.is_ascii_hexdigit()
                        {
                            hex.push(hc);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    if let Ok(code) = u32::from_str_radix(&hex, 16)
                        && let Some(ch) = char::from_u32(code)
                    {
                        out.push(ch);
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

/// Parse an Apple `.strings` file with comment extraction and lossless skeleton preservation.
pub fn parse_apple_strings(text: &str) -> Result<Document> {
    let bom = text.starts_with('\u{feff}');
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let line_ending = detect_line_ending(body);

    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut units: Vec<TranslationUnit> = Vec::new();
    let mut raw_skel = String::with_capacity(body.len());
    let mut slots: Vec<SkeletonSlot> = Vec::new();
    let mut pending_comments: Vec<String> = Vec::new();

    while i < len {
        // Whitespace
        if bytes[i].is_ascii_whitespace() {
            let start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            raw_skel.push_str(&body[start..i]);
            continue;
        }

        // Line comment `// ...`
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            let comment = body[start + 2..i].trim();
            if !comment.is_empty() {
                pending_comments.push(comment.to_string());
            }
            raw_skel.push_str(&body[start..i]);
            continue;
        }

        // Block comment `/* ... */`
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            let inner_end = i;
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
            }
            let comment = body[start + 2..inner_end].trim();
            if !comment.is_empty() {
                pending_comments.push(comment.to_string());
            }
            raw_skel.push_str(&body[start..i]);
            continue;
        }

        // Quoted entry `"key" = "value";`
        if bytes[i] == b'"' {
            let key_start = i;
            let (key_raw, next_i) = read_apple_quoted(body, i)?;
            i = next_i;
            raw_skel.push_str(&body[key_start..i]);

            // Copy whitespace & `=` & whitespace up to value quote
            let mid_start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < len && bytes[i] == b'=' {
                i += 1;
                while i < len && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                raw_skel.push_str(&body[mid_start..i]);

                if i < len && bytes[i] == b'"' {
                    let (val_raw, after_val) = read_apple_quoted(body, i)?;
                    i = after_val;

                    let uid = format!("u{}", units.len() + 1);
                    let marker = format!("__BIFOLIO_STRINGS_SLOT_{uid}__");
                    raw_skel.push('"');
                    raw_skel.push_str(&marker);
                    raw_skel.push('"');
                    slots.push(SkeletonSlot {
                        marker,
                        unit_id: uid.clone(),
                        plural_category: None,
                    });

                    let notes: Vec<Note> = pending_comments
                        .drain(..)
                        .map(|t| Note {
                            id: None,
                            applies_to: Some(NoteTarget::Unit),
                            category: Some("developer".to_string()),
                            priority: None,
                            author: None,
                            text: t,
                        })
                        .collect();

                    units.push(TranslationUnit {
                        id: uid.clone(),
                        key: Some(apple_unescape(&key_raw)),
                        context: None,
                        segments: vec![Segment {
                            id: "s1".to_string(),
                            unit_id: Some(uid),
                            source: RichText::plain(apple_unescape(&val_raw)),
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
                        notes,
                        plurals: None,
                        max_length: None,
                        max_width_px: None,
                        translate: true,
                        metadata: BTreeMap::new(),
                    });

                    // Copy trailing whitespace and `;`
                    let tail_start = i;
                    while i < len && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if i < len && bytes[i] == b';' {
                        i += 1;
                    }
                    raw_skel.push_str(&body[tail_start..i]);
                    continue;
                }
            } else {
                raw_skel.push_str(&body[mid_start..i]);
            }
            continue;
        }

        // Unrecognized character: pass through to skeleton
        let ch = body[i..].chars().next().unwrap();
        raw_skel.push(ch);
        i += ch.len_utf8();
    }

    Ok(Document {
        id: "apple-strings-doc".to_string(),
        source_format: SourceFormat::AppleStrings,
        source_locale: LocaleId::parse("en")?,
        target_locale: None,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "Localizable.strings".to_string(),
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: Some(Skeleton {
            format: SourceFormat::AppleStrings,
            raw: raw_skel,
            encoding: "UTF-8".to_string(),
            line_ending,
            bom,
            slots,
        }),
        metadata: BTreeMap::new(),
    })
}

fn read_apple_quoted(body: &str, start: usize) -> Result<(String, usize)> {
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    let content_start = i;
    while i < len {
        if bytes[i] == b'\\' && i + 1 < len {
            i += 2;
        } else if bytes[i] == b'"' {
            return Ok((body[content_start..i].to_string(), i + 1));
        } else {
            i += 1;
        }
    }
    Err(BifolioError::FormatParse {
        format: "apple_strings".to_string(),
        message: "unterminated quoted string".to_string(),
        line: None,
        column: None,
    })
}

/// Emit an Apple `.strings` file, using its lossless skeleton when present.
pub fn emit_apple_strings(doc: &Document) -> String {
    if let Some(ref skel) = doc.skeleton
        && skel.format == SourceFormat::AppleStrings
    {
        let mut rendered = skel.raw.clone();
        let unit_map: BTreeMap<&str, String> = doc
            .files
            .iter()
            .flat_map(|f| f.units.iter())
            .map(|u| (u.id.as_str(), apple_escape(&unit_preferred_text(u))))
            .collect();
        for slot in &skel.slots {
            if let Some(val) = unit_map.get(slot.unit_id.as_str()) {
                rendered = rendered.replace(&slot.marker, val);
            }
        }
        return if skel.bom {
            format!("\u{feff}{rendered}")
        } else {
            rendered
        };
    }

    let mut out = String::new();
    for file in &doc.files {
        for unit in &file.units {
            for note in &unit.notes {
                out.push_str(&format!("/* {} */\n", note.text));
            }
            let key = unit.key.as_deref().unwrap_or(&unit.id);
            let val = unit_preferred_text(unit);
            out.push_str(&format!(
                "\"{}\" = \"{}\";\n",
                apple_escape(key),
                apple_escape(&val)
            ));
        }
    }
    out
}

fn parse_plural_cat(s: &str) -> PluralCategory {
    match s.to_ascii_lowercase().as_str() {
        "zero" => PluralCategory::Zero,
        "one" => PluralCategory::One,
        "two" => PluralCategory::Two,
        "few" => PluralCategory::Few,
        "many" => PluralCategory::Many,
        _ => PluralCategory::Other,
    }
}

fn format_plural_cat(c: PluralCategory) -> &'static str {
    match c {
        PluralCategory::Zero => "zero",
        PluralCategory::One => "one",
        PluralCategory::Two => "two",
        PluralCategory::Few => "few",
        PluralCategory::Many => "many",
        PluralCategory::Other => "other",
    }
}

/// Parse an Xcode String Catalog (`.xcstrings`) JSON file into a unified `Document`.
pub fn parse_apple_xcstrings(text: &str) -> Result<Document> {
    let root: serde_json::Value = serde_json::from_str(text)?;
    let src_lang_str = root
        .get("sourceLanguage")
        .and_then(|v| v.as_str())
        .unwrap_or("en");
    let source_locale = LocaleId::parse(src_lang_str)?;
    let mut target_locale: Option<LocaleId> = None;

    let mut units = Vec::new();
    if let Some(strings_obj) = root.get("strings").and_then(|v| v.as_object()) {
        for (key, entry) in strings_obj {
            let uid = format!("u{}", units.len() + 1);
            let mut notes = Vec::new();
            if let Some(comment) = entry.get("comment").and_then(|v| v.as_str()) {
                notes.push(Note {
                    id: None,
                    applies_to: Some(NoteTarget::Unit),
                    category: Some("developer".to_string()),
                    priority: None,
                    author: None,
                    text: comment.to_string(),
                });
            }
            let translate = entry
                .get("shouldTranslate")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            let mut src_val = key.clone();
            let mut trg_val: Option<String> = None;
            let mut trg_state = SegmentState::Initial;
            let mut src_plurals: BTreeMap<PluralCategory, RichText> = BTreeMap::new();
            let mut trg_plurals: BTreeMap<PluralCategory, RichText> = BTreeMap::new();

            if let Some(locs) = entry.get("localizations").and_then(|v| v.as_object()) {
                for (lang, loc_obj) in locs {
                    let is_src = lang.eq_ignore_ascii_case(src_lang_str);
                    if !is_src && target_locale.is_none() {
                        target_locale = LocaleId::parse(lang).ok();
                    }
                    if let Some(su) = loc_obj.get("stringUnit") {
                        let val = su.get("value").and_then(|v| v.as_str()).unwrap_or("");
                        let st = su.get("state").and_then(|v| v.as_str()).unwrap_or("");
                        if is_src {
                            src_val = val.to_string();
                        } else if trg_val.is_none() {
                            trg_val = Some(val.to_string());
                            trg_state = match st {
                                "translated" => SegmentState::Translated,
                                "needs_review" => SegmentState::NeedsReview,
                                "new" => SegmentState::NeedsTranslation,
                                _ => SegmentState::Translated,
                            };
                        }
                    }
                    if let Some(pl) = loc_obj
                        .get("variations")
                        .and_then(|v| v.get("plural"))
                        .and_then(|v| v.as_object())
                    {
                        for (cat_name, branch) in pl {
                            if let Some(val) = branch
                                .get("stringUnit")
                                .and_then(|u| u.get("value"))
                                .and_then(|v| v.as_str())
                            {
                                let cat = parse_plural_cat(cat_name);
                                if is_src {
                                    src_plurals.insert(cat, RichText::plain(val));
                                } else {
                                    trg_plurals.insert(cat, RichText::plain(val));
                                }
                            }
                        }
                    }
                }
            }

            let plurals = if !src_plurals.is_empty() || !trg_plurals.is_empty() {
                Some(PluralForms {
                    variable: None,
                    source_forms: src_plurals,
                    target_forms: trg_plurals,
                })
            } else {
                None
            };

            units.push(TranslationUnit {
                id: uid.clone(),
                key: Some(key.clone()),
                context: None,
                segments: vec![Segment {
                    id: "s1".to_string(),
                    unit_id: Some(uid),
                    source: RichText::plain(src_val),
                    target: trg_val.map(RichText::plain),
                    state: trg_state,
                    sub_state: None,
                    locked: !translate,
                    approved: false,
                    match_origin: None,
                    match_score: None,
                    notes: Vec::new(),
                    metadata: BTreeMap::new(),
                }],
                notes,
                plurals,
                max_length: None,
                max_width_px: None,
                translate,
                metadata: BTreeMap::new(),
            });
        }
    }

    let mut metadata = BTreeMap::new();
    if let Some(ver) = root.get("version").and_then(|v| v.as_str()) {
        metadata.insert("xcstrings_version".to_string(), ver.to_string());
    }

    Ok(Document {
        id: "xcstrings-doc".to_string(),
        source_format: SourceFormat::AppleXcstrings,
        source_locale,
        target_locale,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "Localizable.xcstrings".to_string(),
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

/// Emit an Xcode String Catalog (`.xcstrings`) JSON file.
pub fn emit_apple_xcstrings(doc: &Document) -> Result<String> {
    let src_lang = doc.source_locale.canonical();
    let trg_lang = doc.target_locale.as_ref().map(LocaleId::canonical);
    let version = doc
        .metadata
        .get("xcstrings_version")
        .map(String::as_str)
        .unwrap_or("1.0");

    let mut strings_map = serde_json::Map::new();
    for file in &doc.files {
        for unit in &file.units {
            let key = unit.key.clone().unwrap_or_else(|| unit.id.clone());
            let mut entry = serde_json::Map::new();
            if let Some(note) = unit.notes.first() {
                entry.insert(
                    "comment".to_string(),
                    serde_json::Value::String(note.text.clone()),
                );
            }
            if !unit.translate {
                entry.insert(
                    "shouldTranslate".to_string(),
                    serde_json::Value::Bool(false),
                );
            }
            let mut locs = serde_json::Map::new();

            if let Some(seg) = unit.segments.first() {
                let mut src_loc = serde_json::Map::new();
                src_loc.insert(
                    "stringUnit".to_string(),
                    serde_json::json!({
                        "state": "translated",
                        "value": seg.source.plain_text()
                    }),
                );
                if let Some(ref p) = unit.plurals
                    && !p.source_forms.is_empty()
                {
                    let mut pmap = serde_json::Map::new();
                    for (&cat, rt) in &p.source_forms {
                        pmap.insert(
                            format_plural_cat(cat).to_string(),
                            serde_json::json!({
                                "stringUnit": { "state": "translated", "value": rt.plain_text() }
                            }),
                        );
                    }
                    src_loc.insert(
                        "variations".to_string(),
                        serde_json::json!({ "plural": pmap }),
                    );
                }
                locs.insert(src_lang.clone(), serde_json::Value::Object(src_loc));

                if let Some(ref tl) = trg_lang
                    && (seg.target.is_some()
                        || unit
                            .plurals
                            .as_ref()
                            .is_some_and(|p| !p.target_forms.is_empty()))
                {
                    let mut trg_loc = serde_json::Map::new();
                    let st = match seg.state {
                        SegmentState::NeedsReview => "needs_review",
                        SegmentState::Initial | SegmentState::NeedsTranslation => "new",
                        _ => "translated",
                    };
                    if let Some(ref t) = seg.target {
                        trg_loc.insert(
                            "stringUnit".to_string(),
                            serde_json::json!({
                                "state": st,
                                "value": t.plain_text()
                            }),
                        );
                    }
                    if let Some(ref p) = unit.plurals
                        && !p.target_forms.is_empty()
                    {
                        let mut pmap = serde_json::Map::new();
                        for (&cat, rt) in &p.target_forms {
                            pmap.insert(
                                format_plural_cat(cat).to_string(),
                                serde_json::json!({
                                    "stringUnit": { "state": st, "value": rt.plain_text() }
                                }),
                            );
                        }
                        trg_loc.insert(
                            "variations".to_string(),
                            serde_json::json!({ "plural": pmap }),
                        );
                    }
                    locs.insert(tl.clone(), serde_json::Value::Object(trg_loc));
                }
            }

            if !locs.is_empty() {
                entry.insert("localizations".to_string(), serde_json::Value::Object(locs));
            }
            strings_map.insert(key, serde_json::Value::Object(entry));
        }
    }

    let root = serde_json::json!({
        "sourceLanguage": src_lang,
        "strings": strings_map,
        "version": version
    });
    Ok(serde_json::to_string_pretty(&root)? + "\n")
}
