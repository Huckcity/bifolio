//! Production-grade codecs for JSON (Flat, Nested, i18next), Flutter ARB, YAML, and Java `.properties`.

use std::collections::BTreeMap;

use bifolio_core::{
    Document, FileUnit, LocaleId, Note, NoteTarget, Result, RichText, Segment, SegmentState,
    Skeleton, SkeletonSlot, SourceFormat, TranslationUnit,
};

use crate::util::{detect_line_ending, unit_preferred_text};

// ============================================================================
// JSON Flat / Nested / i18next / Flutter ARB
// ============================================================================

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

/// Parse JSON (Flat, Nested, i18next) or Flutter ARB into a unified `Document`.
pub fn parse_json_family(text: &str, format: SourceFormat) -> Result<Document> {
    let val: serde_json::Value = serde_json::from_str(text)?;
    let mut source_locale = LocaleId::parse("en")?;
    let mut doc_meta = BTreeMap::new();

    if format == SourceFormat::FlutterArb
        && let Some(obj) = val.as_object()
    {
        if let Some(loc_str) = obj.get("@@locale").and_then(|v| v.as_str())
            && let Ok(loc) = LocaleId::parse(loc_str)
        {
            source_locale = loc;
        }
        for (k, v) in obj {
            if k.starts_with("@@") {
                doc_meta.insert(k.clone(), v.to_string());
            }
        }
    }

    let mut pairs = Vec::new();
    flatten_json("", &val, &mut pairs);

    let mut units = Vec::new();
    for (idx, (k, v)) in pairs.into_iter().enumerate() {
        let uid = format!("u{}", idx + 1);
        let mut notes = Vec::new();
        let mut umeta = BTreeMap::new();

        if format == SourceFormat::FlutterArb
            && let Some(meta_obj) = val.get(format!("@{k}"))
        {
            umeta.insert("arb_meta".to_string(), meta_obj.to_string());
            if let Some(desc) = meta_obj.get("description").and_then(|d| d.as_str()) {
                notes.push(Note {
                    id: None,
                    applies_to: Some(NoteTarget::Unit),
                    category: Some("description".to_string()),
                    priority: None,
                    author: None,
                    text: desc.to_string(),
                });
            }
        }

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
            notes,
            plurals: None,
            max_length: None,
            max_width_px: None,
            translate: true,
            metadata: umeta,
        });
    }

    Ok(Document {
        id: "json-doc".to_string(),
        source_format: format,
        source_locale,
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
        metadata: doc_meta,
    })
}

fn insert_nested(map: &mut serde_json::Map<String, serde_json::Value>, path: &[&str], val: String) {
    if path.is_empty() {
        return;
    }
    if path.len() == 1 {
        map.insert(path[0].to_string(), serde_json::Value::String(val));
        return;
    }
    let entry = map
        .entry(path[0].to_string())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    if !entry.is_object() {
        *entry = serde_json::Value::Object(serde_json::Map::new());
    }
    if let Some(sub) = entry.as_object_mut() {
        insert_nested(sub, &path[1..], val);
    }
}

/// Longest dotted key expanded into nested objects. JSON readers commonly refuse anything
/// nested deeper than about 128, so a longer key is written flat.
const MAX_KEY_PARTS: usize = 64;

/// Emit JSON Flat, JSON Nested, i18next JSON, or Flutter ARB.
pub fn emit_json_family(doc: &Document, format: SourceFormat) -> Result<String> {
    let mut root = serde_json::Map::new();

    if format == SourceFormat::FlutterArb {
        let loc = doc
            .target_locale
            .as_ref()
            .unwrap_or(&doc.source_locale)
            .canonical();
        root.insert("@@locale".to_string(), serde_json::Value::String(loc));
        for (k, v) in &doc.metadata {
            if k.starts_with("@@") && k != "@@locale" {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(v) {
                    root.insert(k.clone(), parsed);
                } else {
                    root.insert(k.clone(), serde_json::Value::String(v.clone()));
                }
            }
        }
    }

    let nest = matches!(format, SourceFormat::JsonNested | SourceFormat::I18nextJson);
    for file in &doc.files {
        for unit in &file.units {
            let key = unit.key.clone().unwrap_or_else(|| unit.id.clone());
            let val = unit_preferred_text(unit);
            if nest && (2..=MAX_KEY_PARTS).contains(&key.split('.').count()) {
                let parts: Vec<&str> = key.split('.').collect();
                insert_nested(&mut root, &parts, val);
            } else {
                root.insert(key.clone(), serde_json::Value::String(val));
            }
            if format == SourceFormat::FlutterArb {
                if let Some(raw_meta) = unit.metadata.get("arb_meta")
                    && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(raw_meta)
                {
                    root.insert(format!("@{key}"), parsed);
                } else if let Some(note) = unit.notes.first() {
                    root.insert(
                        format!("@{key}"),
                        serde_json::json!({ "description": note.text }),
                    );
                }
            }
        }
    }

    Ok(serde_json::to_string_pretty(&serde_json::Value::Object(root))? + "\n")
}

// ============================================================================
// YAML (skeleton-preserving nested key-value codec)
// ============================================================================

fn yaml_escape_double(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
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

fn yaml_unquote(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(o) => {
                        out.push('\\');
                        out.push(o);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        out
    } else if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        trimmed[1..trimmed.len() - 1].replace("''", "'")
    } else {
        trimmed.to_string()
    }
}

/// Parse a YAML localization file (nested maps, quoted/unquoted values, comments) with a lossless skeleton.
pub fn parse_yaml(text: &str) -> Result<Document> {
    let bom = text.starts_with('\u{feff}');
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let line_ending = detect_line_ending(body);

    let mut units = Vec::new();
    let mut raw_skel = String::with_capacity(body.len());
    let mut slots = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();

    for line in body.split_inclusive('\n') {
        let content = line.trim_end_matches(['\r', '\n']);
        let eol = &line[content.len()..];
        let indent = content.len() - content.trim_start_matches(' ').len();
        let trimmed = content.trim();

        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == "---" || trimmed == "..." {
            raw_skel.push_str(line);
            continue;
        }

        if let Some((k_raw, v_raw)) = trimmed.split_once(':') {
            let key_part = yaml_unquote(k_raw.trim());
            while stack.last().is_some_and(|(ind, _)| *ind >= indent) {
                stack.pop();
            }
            let val_trimmed = v_raw.trim();
            if val_trimmed.is_empty() {
                // Parent mapping key
                stack.push((indent, key_part));
                raw_skel.push_str(line);
            } else if matches!(val_trimmed, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
                // Block scalar header: preserve verbatim in skeleton for safety
                raw_skel.push_str(line);
            } else {
                let full_key = if stack.is_empty() {
                    key_part
                } else {
                    let prefix: Vec<&str> = stack.iter().map(|(_, s)| s.as_str()).collect();
                    format!("{}.{}", prefix.join("."), key_part)
                };
                let unquoted = yaml_unquote(val_trimmed);
                let uid = format!("u{}", units.len() + 1);
                let marker = format!("__BIFOLIO_YAML_SLOT_{uid}__");
                slots.push(SkeletonSlot {
                    marker: marker.clone(),
                    unit_id: uid.clone(),
                    plural_category: None,
                });
                units.push(TranslationUnit {
                    id: uid.clone(),
                    key: Some(full_key),
                    context: None,
                    segments: vec![Segment {
                        id: "s1".to_string(),
                        unit_id: Some(uid),
                        source: RichText::plain(unquoted),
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
                let colon_pos = content.find(':').unwrap_or(0);
                raw_skel.push_str(&content[..=colon_pos]);
                raw_skel.push(' ');
                raw_skel.push_str(&marker);
                raw_skel.push_str(eol);
            }
        } else {
            raw_skel.push_str(line);
        }
    }

    Ok(Document {
        id: "yaml-doc".to_string(),
        source_format: SourceFormat::Yaml,
        source_locale: LocaleId::parse("en")?,
        target_locale: None,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "messages.yaml".to_string(),
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: Some(Skeleton {
            format: SourceFormat::Yaml,
            raw: raw_skel,
            encoding: "UTF-8".to_string(),
            line_ending,
            bom,
            slots,
        }),
        metadata: BTreeMap::new(),
    })
}

/// Emit a `Document` as YAML, using its lossless skeleton when present.
pub fn emit_yaml(doc: &Document) -> String {
    if let Some(ref skel) = doc.skeleton
        && skel.format == SourceFormat::Yaml
    {
        let mut rendered = skel.raw.clone();
        let unit_map: BTreeMap<&str, String> = doc
            .files
            .iter()
            .flat_map(|f| f.units.iter())
            .map(|u| {
                (
                    u.id.as_str(),
                    format!("\"{}\"", yaml_escape_double(&unit_preferred_text(u))),
                )
            })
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
            let key = unit.key.as_deref().unwrap_or(&unit.id);
            let val = unit_preferred_text(unit);
            out.push_str(&format!("{key}: \"{}\"\n", yaml_escape_double(&val)));
        }
    }
    out
}

// ============================================================================
// Java `.properties` (skeleton-preserving with `\uXXXX` and continuations)
// ============================================================================

fn props_unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('f') => out.push('\x0c'),
                Some('\\') => out.push('\\'),
                Some('=') => out.push('='),
                Some(':') => out.push(':'),
                Some('u') => {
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
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn props_escape_val(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for (idx, ch) in input.chars().enumerate() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x0c' => out.push_str("\\f"),
            ' ' if idx == 0 => out.push_str("\\ "),
            other => out.push(other),
        }
    }
    out
}

/// Parse a Java `.properties` file with comments, escapes, and line continuations.
pub fn parse_java_properties(text: &str) -> Result<Document> {
    let bom = text.starts_with('\u{feff}');
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let line_ending = detect_line_ending(body);

    let mut units = Vec::new();
    let mut raw_skel = String::with_capacity(body.len());
    let mut slots = Vec::new();
    let mut pending_notes: Vec<String> = Vec::new();

    let lines: Vec<&str> = body.split_inclusive('\n').collect();
    let mut idx = 0usize;
    while idx < lines.len() {
        let line = lines[idx];
        let content = line.trim_end_matches(['\r', '\n']);
        let eol = &line[content.len()..];
        let trimmed = content.trim_start();

        if trimmed.is_empty() {
            pending_notes.clear();
            raw_skel.push_str(line);
            idx += 1;
            continue;
        }
        if trimmed.starts_with('#') || trimmed.starts_with('!') {
            let note_txt = trimmed[1..].trim();
            if !note_txt.is_empty() {
                pending_notes.push(note_txt.to_string());
            }
            raw_skel.push_str(line);
            idx += 1;
            continue;
        }

        // Find unescaped key/value separator (`=`, `:`, or whitespace)
        let mut sep_pos = None;
        let mut escaped = false;
        for (bi, ch) in content.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if matches!(ch, '=' | ':') {
                sep_pos = Some(bi);
                break;
            }
        }
        if let Some(sp) = sep_pos {
            let key_raw = content[..sp].trim();
            let mut val_raw = content[sp + 1..].trim_start().to_string();
            let mut last_eol = eol;

            // Handle trailing backslash line continuations
            while has_odd_trailing_backslashes(&val_raw) && idx + 1 < lines.len() {
                val_raw.pop(); // remove continuation '\'
                idx += 1;
                let next_line = lines[idx];
                let next_content = next_line.trim_end_matches(['\r', '\n']);
                last_eol = &next_line[next_content.len()..];
                val_raw.push_str(next_content.trim_start());
            }

            let uid = format!("u{}", units.len() + 1);
            let marker = format!("__BIFOLIO_PROPS_SLOT_{uid}__");
            slots.push(SkeletonSlot {
                marker: marker.clone(),
                unit_id: uid.clone(),
                plural_category: None,
            });
            let notes: Vec<Note> = pending_notes
                .drain(..)
                .map(|t| Note {
                    id: None,
                    applies_to: Some(NoteTarget::Unit),
                    category: Some("comment".to_string()),
                    priority: None,
                    author: None,
                    text: t,
                })
                .collect();
            units.push(TranslationUnit {
                id: uid.clone(),
                key: Some(props_unescape(key_raw)),
                context: None,
                segments: vec![Segment {
                    id: "s1".to_string(),
                    unit_id: Some(uid),
                    source: RichText::plain(props_unescape(&val_raw)),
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

            // Preserve key + separator + spaces before value in skeleton
            let after_sep = &content[sp + 1..];
            let lead_ws_len = after_sep.len() - after_sep.trim_start().len();
            raw_skel.push_str(&content[..=sp + lead_ws_len]);
            raw_skel.push_str(&marker);
            raw_skel.push_str(last_eol);
        } else {
            raw_skel.push_str(line);
        }
        idx += 1;
    }

    Ok(Document {
        id: "properties-doc".to_string(),
        source_format: SourceFormat::JavaProperties,
        source_locale: LocaleId::parse("en")?,
        target_locale: None,
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "messages.properties".to_string(),
            source_locale: None,
            target_locale: None,
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: Some(Skeleton {
            format: SourceFormat::JavaProperties,
            raw: raw_skel,
            encoding: "UTF-8".to_string(),
            line_ending,
            bom,
            slots,
        }),
        metadata: BTreeMap::new(),
    })
}

fn has_odd_trailing_backslashes(s: &str) -> bool {
    let count = s.chars().rev().take_while(|&c| c == '\\').count();
    count % 2 == 1
}

/// Emit a Java `.properties` file, using its lossless skeleton when present.
pub fn emit_java_properties(doc: &Document) -> String {
    if let Some(ref skel) = doc.skeleton
        && skel.format == SourceFormat::JavaProperties
    {
        let mut rendered = skel.raw.clone();
        let unit_map: BTreeMap<&str, String> = doc
            .files
            .iter()
            .flat_map(|f| f.units.iter())
            .map(|u| (u.id.as_str(), props_escape_val(&unit_preferred_text(u))))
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
                out.push_str(&format!("# {}\n", note.text));
            }
            let key = unit.key.as_deref().unwrap_or(&unit.id);
            let val = unit_preferred_text(unit);
            out.push_str(&format!("{key}={}\n", props_escape_val(&val)));
        }
    }
    out
}
