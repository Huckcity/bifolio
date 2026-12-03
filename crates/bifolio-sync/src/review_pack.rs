//! Bilingual Review Pack generator (printable HTML, lossless TSV & CSV) and edited-sheet re-importer.
//!
//! Enables translators, LQA reviewers, and external stakeholders to review bilingual documents
//! in a browser, spreadsheet, or printed pack and re-import edits back into [`Document`] IR
//! with inline tags preserved and segments promoted to [`SegmentState::Reviewed`].

use std::collections::BTreeMap;

use bifolio_core::{
    BifolioError, DiffChangeKind, Document, InlineTag, MatchOrigin, Note, NoteTarget, Result,
    RichText, Segment, SegmentState, TagKind, TextPart,
};
use serde::{Deserialize, Serialize};

use crate::diff::{SemanticDiff, SemanticDiffEntry, WordDiffOp, WordDiffSpan, count_words};

/// Canonical ordered column headers for lossless TSV and CSV bilingual review packs.
pub const REVIEW_PACK_HEADERS: &[&str] = &[
    "file_id",
    "unit_id",
    "segment_id",
    "key",
    "context",
    "source",
    "target",
    "state",
    "locked",
    "approved",
    "match_score",
    "match_origin",
    "reviewer_target",
    "reviewer_comment",
    "reviewer_status",
    "notes",
];

/// Configuration for generating HTML, TSV, or CSV bilingual review packs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewPackOptions {
    /// Document title shown in the HTML header.
    pub title: String,
    /// Optional reviewer display name shown in the review pack header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_name: Option<String>,
    /// Include locked segments in the exported review pack.
    pub include_locked: bool,
    /// Include translator/developer notes column content.
    pub include_notes: bool,
    /// Include match percentage and match origin metadata.
    pub show_match_info: bool,
    /// When a `SemanticDiff` is supplied, highlight only changed segments if true.
    pub only_changed: bool,
    /// Optional extra CSS appended inside the HTML `<style>` tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_css: Option<String>,
}

impl Default for ReviewPackOptions {
    fn default() -> Self {
        Self {
            title: "Bifolio Bilingual Review Pack".to_string(),
            reviewer_name: None,
            include_locked: true,
            include_notes: true,
            show_match_info: true,
            only_changed: false,
            custom_css: None,
        }
    }
}

/// Configuration for re-importing an edited TSV or CSV review sheet into a base [`Document`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReimportOptions {
    /// Reviewer name recorded as `Note::author` for imported reviewer comments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_name: Option<String>,
    /// If true, allow edits to overwrite locked segments; otherwise locked rows are skipped.
    pub force_locked: bool,
    /// If true, automatically set `approved = true` when transitioning to `Reviewed`.
    pub approve_on_review: bool,
    /// If true, mark segments as `Reviewed` even if `reviewer_status` is empty when `reviewer_target`
    /// or `target` was modified.
    pub mark_edited_as_reviewed: bool,
}

impl Default for ReimportOptions {
    fn default() -> Self {
        Self {
            reviewer_name: Some("reviewer".to_string()),
            force_locked: false,
            approve_on_review: true,
            mark_edited_as_reviewed: true,
        }
    }
}

/// Result of re-importing a TSV or CSV review sheet back into a [`Document`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReimportReport {
    pub document: Document,
    pub total_rows: usize,
    pub updated_segments: usize,
    pub reviewed_segments: usize,
    pub comments_added: usize,
    pub skipped_locked: usize,
    pub unchanged_rows: usize,
    pub unmatched_rows: Vec<String>,
    pub warnings: Vec<String>,
}

/// Export a self-contained, printable, diff-highlighted HTML bilingual review pack.
pub fn export_html_review_pack(
    doc: &Document,
    diff: Option<&SemanticDiff>,
    options: &ReviewPackOptions,
) -> String {
    let mut diff_map: BTreeMap<(&str, &str, &str), &SemanticDiffEntry> = BTreeMap::new();
    if let Some(d) = diff {
        for entry in &d.entries {
            diff_map.insert(
                (
                    entry.file_id.as_str(),
                    entry.unit_id.as_str(),
                    entry.segment_id.as_str(),
                ),
                entry,
            );
        }
    }

    let mut total_segments = 0usize;
    let mut translated_segments = 0usize;
    let mut reviewed_segments = 0usize;
    let mut total_source_words = 0usize;
    let mut changed_segments = 0usize;

    for (_, _, seg) in doc.all_segments() {
        total_segments += 1;
        total_source_words += count_words(&seg.source.plain_text());
        if seg.target.as_ref().is_some_and(|t| !t.is_empty()) {
            translated_segments += 1;
        }
        if matches!(
            seg.state,
            SegmentState::Reviewed | SegmentState::Final | SegmentState::SignedOff
        ) {
            reviewed_segments += 1;
        }
    }
    if let Some(d) = diff {
        changed_segments = d.entries.len();
    }

    let completion_pct = if total_segments == 0 {
        100.0
    } else {
        (translated_segments as f64 / total_segments as f64) * 100.0
    };
    let reviewed_pct = if total_segments == 0 {
        100.0
    } else {
        (reviewed_segments as f64 / total_segments as f64) * 100.0
    };

    let src_dir = if doc.source_locale.is_rtl() {
        "rtl"
    } else {
        "ltr"
    };
    let trg_dir = if doc.target_locale.as_ref().is_some_and(|l| l.is_rtl()) {
        "rtl"
    } else {
        "ltr"
    };
    let target_locale_label = doc
        .target_locale
        .as_ref()
        .map(|l| l.canonical())
        .unwrap_or_else(|| "unassigned".to_string());

    let mut html = String::with_capacity(16 * 1024);
    html.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n");
    html.push_str("<meta charset=\"utf-8\">\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str(&format!("<title>{}</title>\n", escape_html(&options.title)));
    html.push_str("<style>\n");
    html.push_str(REVIEW_PACK_CSS);
    if let Some(ref extra) = options.custom_css {
        html.push('\n');
        html.push_str(extra);
        html.push('\n');
    }
    html.push_str("</style>\n</head>\n<body>\n");

    // Header summary
    html.push_str("<header class=\"pack-header\">\n");
    html.push_str(&format!("  <h1>{}</h1>\n", escape_html(&options.title)));
    html.push_str("  <div class=\"meta-grid\">\n");
    html.push_str(&format!(
        "    <div><span class=\"label\">Document:</span> <code>{}</code></div>\n",
        escape_html(&doc.id)
    ));
    html.push_str(&format!(
        "    <div><span class=\"label\">Locales:</span> <strong>{}</strong> &rarr; <strong>{}</strong></div>\n",
        escape_html(&doc.source_locale.canonical()),
        escape_html(&target_locale_label)
    ));
    if let Some(ref reviewer) = options.reviewer_name {
        html.push_str(&format!(
            "    <div><span class=\"label\">Reviewer:</span> {}</div>\n",
            escape_html(reviewer)
        ));
    }
    if let Some(d) = diff {
        html.push_str(&format!(
            "    <div><span class=\"label\">Diff Refs:</span> <code>{}</code> &rarr; <code>{}</code> ({} changed)</div>\n",
            escape_html(&d.base_ref),
            escape_html(&d.head_ref),
            changed_segments
        ));
    }
    html.push_str("  </div>\n");

    html.push_str("  <div class=\"stats-bar\">\n");
    html.push_str(&format!(
        "    <div class=\"stat\"><span class=\"stat-val\">{total_segments}</span><span class=\"stat-lbl\">Segments</span></div>\n"
    ));
    html.push_str(&format!(
        "    <div class=\"stat\"><span class=\"stat-val\">{total_source_words}</span><span class=\"stat-lbl\">Source Words</span></div>\n"
    ));
    html.push_str(&format!(
        "    <div class=\"stat\"><span class=\"stat-val\">{completion_pct:.1}%</span><span class=\"stat-lbl\">Translated</span></div>\n"
    ));
    html.push_str(&format!(
        "    <div class=\"stat\"><span class=\"stat-val\">{reviewed_pct:.1}%</span><span class=\"stat-lbl\">Reviewed</span></div>\n"
    ));
    html.push_str("  </div>\n");

    html.push_str("  <div class=\"filter-bar no-print\">\n");
    html.push_str(
        "    <button type=\"button\" data-filter=\"all\" class=\"active\">All</button>\n",
    );
    html.push_str("    <button type=\"button\" data-filter=\"changed\">Changed</button>\n");
    html.push_str(
        "    <button type=\"button\" data-filter=\"untranslated\">Untranslated</button>\n",
    );
    html.push_str(
        "    <button type=\"button\" data-filter=\"needs_review\">Needs Review</button>\n",
    );
    html.push_str("    <button type=\"button\" onclick=\"window.print()\">Print / PDF</button>\n");
    html.push_str("  </div>\n");
    html.push_str("</header>\n\n<main>\n");
    html.push_str("<table class=\"review-table\">\n");
    html.push_str("  <thead>\n    <tr>\n");
    html.push_str("      <th class=\"col-id\">ID / Key</th>\n");
    html.push_str(&format!(
        "      <th class=\"col-src\">Source ({})</th>\n",
        escape_html(&doc.source_locale.canonical())
    ));
    html.push_str(&format!(
        "      <th class=\"col-trg\">Target ({})</th>\n",
        escape_html(&target_locale_label)
    ));
    html.push_str("      <th class=\"col-state\">State / Match</th>\n");
    html.push_str("      <th class=\"col-notes\">Translator Notes</th>\n");
    html.push_str("      <th class=\"col-review\">Reviewer Edit / Sign-off</th>\n");
    html.push_str("    </tr>\n  </thead>\n  <tbody>\n");

    for (file, unit, seg) in doc.all_segments() {
        if !options.include_locked && seg.locked {
            continue;
        }
        let diff_entry = diff_map
            .get(&(file.id.as_str(), unit.id.as_str(), seg.id.as_str()))
            .copied();
        if options.only_changed && diff.is_some() && diff_entry.is_none() {
            continue;
        }

        let is_untranslated = seg.target.as_ref().is_none_or(RichText::is_empty);
        let is_changed = diff_entry.is_some();
        let is_needs_review = seg.state == SegmentState::NeedsReview;

        let mut row_classes = vec!["seg-row"];
        if is_changed {
            row_classes.push("row-changed");
        }
        if is_untranslated {
            row_classes.push("row-untranslated");
        }
        if is_needs_review {
            row_classes.push("row-needs-review");
        }
        if seg.locked {
            row_classes.push("row-locked");
        }

        html.push_str(&format!(
            "    <tr class=\"{}\" data-changed=\"{}\" data-untranslated=\"{}\" data-needs-review=\"{}\">\n",
            row_classes.join(" "),
            is_changed,
            is_untranslated,
            is_needs_review
        ));

        // Column 1: ID / Key / Diff badge
        html.push_str("      <td class=\"col-id\">\n");
        html.push_str(&format!(
            "        <div class=\"seg-id\"><code>{}:{}</code></div>\n",
            escape_html(&unit.id),
            escape_html(&seg.id)
        ));
        if let Some(ref key) = unit.key {
            html.push_str(&format!(
                "        <div class=\"seg-key\">{}</div>\n",
                escape_html(key)
            ));
        }
        if let Some(ref ctx) = unit.context {
            html.push_str(&format!(
                "        <div class=\"seg-ctx\">{}</div>\n",
                escape_html(ctx)
            ));
        }
        if let Some(de) = diff_entry {
            let (badge_cls, badge_lbl) = diff_badge(de.change);
            html.push_str(&format!(
                "        <span class=\"badge {badge_cls}\">{badge_lbl}</span>\n"
            ));
        }
        html.push_str("      </td>\n");

        // Column 2: Source
        html.push_str(&format!("      <td class=\"col-src\" dir=\"{src_dir}\">"));
        if let Some(de) = diff_entry
            && !de.source_word_diff.is_empty()
        {
            html.push_str(&render_word_diff_html(&de.source_word_diff));
        } else {
            html.push_str(&render_richtext_html(&seg.source));
        }
        html.push_str("</td>\n");

        // Column 3: Target
        html.push_str(&format!("      <td class=\"col-trg\" dir=\"{trg_dir}\">"));
        if let Some(de) = diff_entry
            && !de.target_word_diff.is_empty()
        {
            html.push_str(&render_word_diff_html(&de.target_word_diff));
        } else if let Some(ref trg) = seg.target {
            if trg.is_empty() {
                html.push_str("<span class=\"empty-target\">(untranslated)</span>");
            } else {
                html.push_str(&render_richtext_html(trg));
            }
        } else {
            html.push_str("<span class=\"empty-target\">(untranslated)</span>");
        }
        html.push_str("</td>\n");

        // Column 4: State / Match
        let (state_cls, state_lbl) = state_badge(seg.state);
        html.push_str("      <td class=\"col-state\">\n");
        html.push_str(&format!(
            "        <span class=\"badge {state_cls}\">{state_lbl}</span>\n"
        ));
        if seg.locked {
            html.push_str("        <span class=\"badge badge-locked\">LOCKED</span>\n");
        }
        if options.show_match_info && (seg.match_score.is_some() || seg.match_origin.is_some()) {
            let score_s = seg.match_score.map(|s| format!("{s}%")).unwrap_or_default();
            let orig_s = seg
                .match_origin
                .map(format_match_origin)
                .unwrap_or_default();
            html.push_str(&format!(
                "        <div class=\"match-info\">{} {}</div>\n",
                escape_html(&score_s),
                escape_html(orig_s)
            ));
        }
        html.push_str("      </td>\n");

        // Column 5: Translator notes
        html.push_str("      <td class=\"col-notes\">");
        if options.include_notes {
            let all_notes: Vec<&Note> = unit.notes.iter().chain(seg.notes.iter()).collect();
            if !all_notes.is_empty() {
                html.push_str("<ul class=\"notes-list\">");
                for note in all_notes {
                    let author = note.author.as_deref().unwrap_or("note");
                    html.push_str(&format!(
                        "<li><strong>{}:</strong> {}</li>",
                        escape_html(author),
                        escape_html(&note.text)
                    ));
                }
                html.push_str("</ul>");
            }
        }
        html.push_str("</td>\n");

        // Column 6: Reviewer Edit / Sign-off box
        html.push_str("      <td class=\"col-review\">\n");
        html.push_str("        <div class=\"review-box\"></div>\n");
        html.push_str(
            "        <label class=\"signoff\"><input type=\"checkbox\"> Approved</label>\n",
        );
        html.push_str("      </td>\n");

        html.push_str("    </tr>\n");
    }

    // Also render removed segments from diff if present.
    if let Some(d) = diff {
        for de in &d.entries {
            if de.change != DiffChangeKind::Removed {
                continue;
            }
            html.push_str("    <tr class=\"seg-row row-changed row-removed\" data-changed=\"true\" data-untranslated=\"false\" data-needs-review=\"false\">\n");
            html.push_str("      <td class=\"col-id\">\n");
            html.push_str(&format!(
                "        <div class=\"seg-id\"><code>{}:{}</code></div>\n",
                escape_html(&de.unit_id),
                escape_html(&de.segment_id)
            ));
            html.push_str("        <span class=\"badge badge-removed\">REMOVED</span>\n");
            html.push_str("      </td>\n");
            html.push_str(&format!(
                "      <td class=\"col-src\" dir=\"{src_dir}\"><del class=\"diff-del\">{}</del></td>\n",
                escape_html(
                    &de.old_source
                        .as_ref()
                        .map(RichText::plain_text)
                        .unwrap_or_default()
                )
            ));
            html.push_str(&format!(
                "      <td class=\"col-trg\" dir=\"{trg_dir}\"><del class=\"diff-del\">{}</del></td>\n",
                escape_html(
                    &de.old_target
                        .as_ref()
                        .map(RichText::plain_text)
                        .unwrap_or_default()
                )
            ));
            html.push_str("      <td class=\"col-state\"><span class=\"badge badge-removed\">Removed</span></td>\n");
            html.push_str("      <td class=\"col-notes\"></td>\n");
            html.push_str("      <td class=\"col-review\"></td>\n");
            html.push_str("    </tr>\n");
        }
    }

    html.push_str("  </tbody>\n</table>\n</main>\n");
    html.push_str("<script>\n");
    html.push_str(REVIEW_PACK_JS);
    html.push_str("</script>\n</body>\n</html>\n");
    html
}

fn diff_badge(change: DiffChangeKind) -> (&'static str, &'static str) {
    match change {
        DiffChangeKind::Added => ("badge-added", "ADDED"),
        DiffChangeKind::Removed => ("badge-removed", "REMOVED"),
        DiffChangeKind::ModifiedSource => ("badge-mod-src", "MODIFIED SOURCE"),
        DiffChangeKind::ModifiedTarget => ("badge-mod-trg", "MODIFIED TARGET"),
        DiffChangeKind::ModifiedBoth => ("badge-mod-both", "MODIFIED BOTH"),
        DiffChangeKind::ModifiedState => ("badge-mod-state", "STATE"),
        DiffChangeKind::Unchanged => ("badge-neutral", "UNCHANGED"),
    }
}

fn state_badge(state: SegmentState) -> (&'static str, &'static str) {
    match state {
        SegmentState::Initial => ("badge-initial", "Initial"),
        SegmentState::NeedsTranslation => ("badge-needs-tr", "Needs Translation"),
        SegmentState::Translated => ("badge-translated", "Translated"),
        SegmentState::NeedsReview => ("badge-needs-rev", "Needs Review"),
        SegmentState::Reviewed => ("badge-reviewed", "Reviewed"),
        SegmentState::Final => ("badge-final", "Final"),
        SegmentState::SignedOff => ("badge-signedoff", "Signed Off"),
        SegmentState::Locked => ("badge-locked", "Locked"),
    }
}

fn render_word_diff_html(spans: &[WordDiffSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        let escaped = escape_html(&span.text);
        match span.op {
            WordDiffOp::Equal => out.push_str(&escaped),
            WordDiffOp::Insert => {
                out.push_str("<ins class=\"diff-ins\">");
                out.push_str(&escaped);
                out.push_str("</ins>");
            }
            WordDiffOp::Delete => {
                out.push_str("<del class=\"diff-del\">");
                out.push_str(&escaped);
                out.push_str("</del>");
            }
        }
    }
    out
}

fn render_richtext_html(rt: &RichText) -> String {
    let mut out = String::new();
    for part in &rt.parts {
        match part {
            TextPart::Text(t) => out.push_str(&escape_html(t)),
            TextPart::Tag(tag) => {
                let label = tag
                    .disp
                    .as_deref()
                    .or(tag.name.as_deref())
                    .unwrap_or(&tag.id);
                let title = tag
                    .original_data
                    .as_deref()
                    .or(tag.equiv_text.as_deref())
                    .unwrap_or(&tag.id);
                let marker = match tag.kind {
                    TagKind::Open => format!("&lt;{}&gt;", escape_html(label)),
                    TagKind::Close => format!("&lt;/{}&gt;", escape_html(label)),
                    TagKind::Placeholder => format!("&lt;{} /&gt;", escape_html(label)),
                    TagKind::Paired => format!("&lt;{}&gt;", escape_html(label)),
                };
                out.push_str(&format!(
                    "<span class=\"tag-pill\" title=\"{}\">{}</span>",
                    escape_html(title),
                    marker
                ));
            }
        }
    }
    out
}

/// Escape special HTML characters (`&`, `<`, `>`, `"`, `'`) to prevent XSS.
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Lossless Inline-Tag Encoding for TSV/CSV Bilingual Review Sheets
// ---------------------------------------------------------------------------

/// Encode a [`RichText`] into a lossless, reviewer-friendly text representation that preserves
/// every inline tag token (`[[bfl:kind:id]]` or `[[bfl:kind:id:name]]`).
pub fn encode_richtext_inline(rt: &RichText) -> String {
    let mut out = String::new();
    for part in &rt.parts {
        match part {
            TextPart::Text(t) => {
                out.push_str(&t.replace("[[bfl:", "[[bfl\\:"));
            }
            TextPart::Tag(tag) => {
                let kind_str = match tag.kind {
                    TagKind::Open => "open",
                    TagKind::Close => "close",
                    TagKind::Placeholder => "ph",
                    TagKind::Paired => "paired",
                };
                out.push_str("[[bfl:");
                out.push_str(kind_str);
                out.push(':');
                out.push_str(&tag.id);
                if let Some(ref name) = tag.name {
                    out.push(':');
                    out.push_str(name);
                }
                out.push_str("]]");
            }
        }
    }
    out
}

/// Decode a reviewer-edited text string back into [`RichText`], resolving inline tag markers
/// against `known_tags` so original tag metadata (`original_data`, `equiv_text`, `paired_id`, etc.)
/// is preserved losslessly.
pub fn decode_richtext_inline(encoded: &str, known_tags: &[&InlineTag]) -> RichText {
    if encoded.is_empty() {
        return RichText::empty();
    }

    let mut tag_lookup: BTreeMap<(u8, String), &InlineTag> = BTreeMap::new();
    let mut tag_by_id: BTreeMap<String, &InlineTag> = BTreeMap::new();
    for t in known_tags {
        tag_lookup.insert((tag_kind_code(t.kind), t.id.clone()), *t);
        tag_by_id.entry(t.id.clone()).or_insert(*t);
    }

    let mut parts: Vec<TextPart> = Vec::new();
    let mut buf = String::new();
    let mut rest = encoded;

    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix("[[bfl\\:") {
            buf.push_str("[[bfl:");
            rest = stripped;
            continue;
        }
        if let Some(after_prefix) = rest.strip_prefix("[[bfl:")
            && let Some(end_idx) = after_prefix.find("]]")
        {
            let body = &after_prefix[..end_idx];
            if let Some(tag) = parse_tag_marker(body, &tag_lookup, &tag_by_id) {
                if !buf.is_empty() {
                    parts.push(TextPart::Text(std::mem::take(&mut buf)));
                }
                parts.push(TextPart::Tag(tag));
                rest = &after_prefix[end_idx + 2..];
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        buf.push(ch);
        rest = &rest[ch.len_utf8()..];
    }

    if !buf.is_empty() {
        parts.push(TextPart::Text(buf));
    }

    RichText { parts }
}

fn tag_kind_code(kind: TagKind) -> u8 {
    match kind {
        TagKind::Open => 0,
        TagKind::Close => 1,
        TagKind::Placeholder => 2,
        TagKind::Paired => 3,
    }
}

fn parse_tag_marker(
    body: &str,
    tag_lookup: &BTreeMap<(u8, String), &InlineTag>,
    tag_by_id: &BTreeMap<String, &InlineTag>,
) -> Option<InlineTag> {
    let mut split = body.splitn(3, ':');
    let kind_str = split.next()?;
    let id = split.next()?;
    let name = split.next().map(ToString::to_string);

    let kind = match kind_str {
        "open" => TagKind::Open,
        "close" => TagKind::Close,
        "ph" => TagKind::Placeholder,
        "paired" => TagKind::Paired,
        _ => return None,
    };

    if let Some(existing) = tag_lookup.get(&(tag_kind_code(kind), id.to_string())) {
        return Some((*existing).clone());
    }
    if let Some(existing) = tag_by_id.get(id) {
        let mut cloned = (*existing).clone();
        cloned.kind = kind;
        return Some(cloned);
    }

    Some(InlineTag {
        id: id.to_string(),
        kind,
        name,
        original_data: None,
        equiv_text: None,
        disp: None,
        can_copy: true,
        can_delete: true,
        can_reorder: true,
        paired_id: None,
        position: None,
    })
}

// ---------------------------------------------------------------------------
// Lossless TSV & CSV Export + Re-Import
// ---------------------------------------------------------------------------

fn build_row(
    file_id: &str,
    unit: &bifolio_core::TranslationUnit,
    seg: &Segment,
    include_notes: bool,
) -> Vec<String> {
    let src_encoded = encode_richtext_inline(&seg.source);
    let trg_encoded = seg
        .target
        .as_ref()
        .map(encode_richtext_inline)
        .unwrap_or_default();
    let notes_str = if include_notes {
        unit.notes
            .iter()
            .chain(seg.notes.iter())
            .map(|n| match &n.author {
                Some(a) => format!("[{a}] {}", n.text),
                None => n.text.clone(),
            })
            .collect::<Vec<_>>()
            .join(" | ")
    } else {
        String::new()
    };

    vec![
        file_id.to_string(),
        unit.id.clone(),
        seg.id.clone(),
        unit.key.clone().unwrap_or_default(),
        unit.context.clone().unwrap_or_default(),
        src_encoded,
        trg_encoded,
        format_segment_state(seg.state).to_string(),
        seg.locked.to_string(),
        seg.approved.to_string(),
        seg.match_score.map(|s| s.to_string()).unwrap_or_default(),
        seg.match_origin
            .map(format_match_origin)
            .unwrap_or_default()
            .to_string(),
        String::new(), // reviewer_target
        String::new(), // reviewer_comment
        String::new(), // reviewer_status
        notes_str,
    ]
}

/// Export a [`Document`] as a lossless tab-separated bilingual review sheet (TSV).
pub fn export_tsv(doc: &Document, options: &ReviewPackOptions) -> String {
    let mut out = String::new();
    out.push_str(&REVIEW_PACK_HEADERS.join("\t"));
    out.push('\n');

    for (file, unit, seg) in doc.all_segments() {
        if !options.include_locked && seg.locked {
            continue;
        }
        let row = build_row(&file.id, unit, seg, options.include_notes);
        let escaped: Vec<String> = row.iter().map(|c| escape_tsv_field(c)).collect();
        out.push_str(&escaped.join("\t"));
        out.push('\n');
    }
    out
}

/// Export a [`Document`] as an RFC 4180 lossless CSV bilingual review sheet.
pub fn export_csv(doc: &Document, options: &ReviewPackOptions) -> String {
    let mut out = String::new();
    out.push_str(
        &REVIEW_PACK_HEADERS
            .iter()
            .map(|h| escape_csv_field(h))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');

    for (file, unit, seg) in doc.all_segments() {
        if !options.include_locked && seg.locked {
            continue;
        }
        let row = build_row(&file.id, unit, seg, options.include_notes);
        let escaped: Vec<String> = row.iter().map(|c| escape_csv_field(c)).collect();
        out.push_str(&escaped.join(","));
        out.push('\n');
    }
    out
}

/// Re-import an edited TSV bilingual review sheet back into `base`, updating target translations,
/// advancing modified/approved segments to [`SegmentState::Reviewed`], and attaching reviewer comments.
pub fn reimport_tsv(
    base: &Document,
    tsv_input: &str,
    options: &ReimportOptions,
) -> Result<ReimportReport> {
    let rows = parse_tsv_rows(tsv_input)?;
    reimport_tabular_rows(base, rows, options)
}

/// Re-import an edited CSV bilingual review sheet back into `base`, updating target translations,
/// advancing modified/approved segments to [`SegmentState::Reviewed`], and attaching reviewer comments.
pub fn reimport_csv(
    base: &Document,
    csv_input: &str,
    options: &ReimportOptions,
) -> Result<ReimportReport> {
    let rows = parse_csv_rows(csv_input)?;
    reimport_tabular_rows(base, rows, options)
}

fn reimport_tabular_rows(
    base: &Document,
    rows: Vec<Vec<String>>,
    options: &ReimportOptions,
) -> Result<ReimportReport> {
    if rows.is_empty() {
        return Err(BifolioError::Sync(
            "review pack is empty (missing header row)".to_string(),
        ));
    }

    let header = &rows[0];
    let col_idx: BTreeMap<String, usize> = header
        .iter()
        .enumerate()
        .map(|(i, h)| (h.trim().to_ascii_lowercase(), i))
        .collect();

    let unit_col = *col_idx.get("unit_id").ok_or_else(|| {
        BifolioError::Sync("review pack missing required 'unit_id' column".to_string())
    })?;
    let seg_col = *col_idx.get("segment_id").ok_or_else(|| {
        BifolioError::Sync("review pack missing required 'segment_id' column".to_string())
    })?;

    let file_col = col_idx.get("file_id").copied();
    let target_col = col_idx.get("target").copied();
    let rev_target_col = col_idx.get("reviewer_target").copied();
    let rev_comment_col = col_idx.get("reviewer_comment").copied();
    let rev_status_col = col_idx.get("reviewer_status").copied();

    let mut doc = base.clone();

    // Index mutable coordinates in doc by (file_id, unit_id, segment_id) and (unit_id, segment_id).
    let mut full_index: BTreeMap<(String, String, String), (usize, usize, usize)> = BTreeMap::new();
    let mut short_index: BTreeMap<(String, String), (usize, usize, usize)> = BTreeMap::new();
    for (fi, f) in doc.files.iter().enumerate() {
        for (ui, u) in f.units.iter().enumerate() {
            for (si, s) in u.segments.iter().enumerate() {
                full_index.insert((f.id.clone(), u.id.clone(), s.id.clone()), (fi, ui, si));
                short_index
                    .entry((u.id.clone(), s.id.clone()))
                    .or_insert((fi, ui, si));
            }
        }
    }

    let mut total_rows = 0usize;
    let mut updated_segments = 0usize;
    let mut reviewed_segments = 0usize;
    let mut comments_added = 0usize;
    let mut skipped_locked = 0usize;
    let mut unchanged_rows = 0usize;
    let mut unmatched_rows = Vec::new();
    let mut warnings = Vec::new();

    for (row_num, row) in rows.iter().skip(1).enumerate() {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        total_rows += 1;

        let unit_id = row.get(unit_col).map(|s| s.trim()).unwrap_or("");
        let seg_id = row.get(seg_col).map(|s| s.trim()).unwrap_or("");
        let file_id = file_col
            .and_then(|c| row.get(c))
            .map(|s| s.trim())
            .unwrap_or("");

        let coords = if !file_id.is_empty() {
            full_index
                .get(&(file_id.to_string(), unit_id.to_string(), seg_id.to_string()))
                .copied()
                .or_else(|| {
                    short_index
                        .get(&(unit_id.to_string(), seg_id.to_string()))
                        .copied()
                })
        } else {
            short_index
                .get(&(unit_id.to_string(), seg_id.to_string()))
                .copied()
        };

        let Some((fi, ui, si)) = coords else {
            unmatched_rows.push(format!("row {}: {file_id}:{unit_id}:{seg_id}", row_num + 2));
            continue;
        };

        let seg = &mut doc.files[fi].units[ui].segments[si];
        let base_target_encoded = seg
            .target
            .as_ref()
            .map(encode_richtext_inline)
            .unwrap_or_default();

        let sheet_target = target_col
            .and_then(|c| row.get(c))
            .map(|s| s.as_str())
            .unwrap_or("");
        let rev_target = rev_target_col
            .and_then(|c| row.get(c))
            .map(|s| s.as_str())
            .unwrap_or("");
        let rev_comment = rev_comment_col
            .and_then(|c| row.get(c))
            .map(|s| s.trim())
            .unwrap_or("");
        let rev_status = rev_status_col
            .and_then(|c| row.get(c))
            .map(|s| s.trim())
            .unwrap_or("");

        let has_target_edit =
            !rev_target.is_empty() || (target_col.is_some() && sheet_target != base_target_encoded);
        let has_status_edit = !rev_status.is_empty();
        let has_comment = !rev_comment.is_empty();

        if !has_target_edit && !has_status_edit && !has_comment {
            unchanged_rows += 1;
            continue;
        }

        if seg.locked && !options.force_locked {
            skipped_locked += 1;
            warnings.push(format!(
                "skipped locked segment '{unit_id}:{seg_id}' on row {}",
                row_num + 2
            ));
            continue;
        }

        let mut modified_this_seg = false;

        if has_target_edit {
            let new_encoded = if !rev_target.is_empty() {
                rev_target
            } else {
                sheet_target
            };
            let mut known_tags: Vec<InlineTag> = seg.source.tags().into_iter().cloned().collect();
            if let Some(ref existing_trg) = seg.target {
                for t in existing_trg.tags() {
                    if !known_tags.iter().any(|k| k.id == t.id && k.kind == t.kind) {
                        known_tags.push(t.clone());
                    }
                }
            }
            let tag_refs: Vec<&InlineTag> = known_tags.iter().collect();
            let decoded = decode_richtext_inline(new_encoded, &tag_refs);
            if decoded.is_empty() {
                seg.target = None;
            } else {
                seg.target = Some(decoded);
            }
            seg.match_origin = Some(MatchOrigin::Human);
            modified_this_seg = true;
        }

        if has_status_edit {
            match parse_reviewer_status(rev_status) {
                Some((new_state, approved)) => {
                    seg.state = new_state;
                    seg.approved = approved;
                    if matches!(
                        new_state,
                        SegmentState::Reviewed | SegmentState::Final | SegmentState::SignedOff
                    ) {
                        reviewed_segments += 1;
                    }
                    modified_this_seg = true;
                }
                None => {
                    warnings.push(format!(
                        "unrecognized reviewer_status '{}' on row {}",
                        rev_status,
                        row_num + 2
                    ));
                }
            }
        } else if has_target_edit && options.mark_edited_as_reviewed {
            seg.state = SegmentState::Reviewed;
            if options.approve_on_review {
                seg.approved = true;
            }
            reviewed_segments += 1;
        }

        if has_comment {
            seg.notes.push(Note {
                id: None,
                applies_to: Some(NoteTarget::Target),
                category: Some("review".to_string()),
                priority: None,
                author: options.reviewer_name.clone(),
                text: rev_comment.to_string(),
            });
            comments_added += 1;
            modified_this_seg = true;
        }

        if modified_this_seg {
            updated_segments += 1;
        }
    }

    Ok(ReimportReport {
        document: doc,
        total_rows,
        updated_segments,
        reviewed_segments,
        comments_added,
        skipped_locked,
        unchanged_rows,
        unmatched_rows,
        warnings,
    })
}

fn parse_reviewer_status(raw: &str) -> Option<(SegmentState, bool)> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "reviewed" | "approved" | "ok" | "accept" | "accepted" => {
            Some((SegmentState::Reviewed, true))
        }
        "final" => Some((SegmentState::Final, true)),
        "signed_off" | "signedoff" | "signoff" => Some((SegmentState::SignedOff, true)),
        "needs_review" | "rejected" | "reject" | "rework" => {
            Some((SegmentState::NeedsReview, false))
        }
        "translated" => Some((SegmentState::Translated, false)),
        "needs_translation" | "draft" => Some((SegmentState::NeedsTranslation, false)),
        "initial" => Some((SegmentState::Initial, false)),
        "locked" => Some((SegmentState::Locked, true)),
        _ => None,
    }
}

pub(crate) fn format_segment_state(state: SegmentState) -> &'static str {
    match state {
        SegmentState::Initial => "initial",
        SegmentState::NeedsTranslation => "needs_translation",
        SegmentState::Translated => "translated",
        SegmentState::NeedsReview => "needs_review",
        SegmentState::Reviewed => "reviewed",
        SegmentState::Final => "final",
        SegmentState::SignedOff => "signed_off",
        SegmentState::Locked => "locked",
    }
}

pub(crate) fn format_match_origin(origin: MatchOrigin) -> &'static str {
    match origin {
        MatchOrigin::Tm => "tm",
        MatchOrigin::ContextTm => "context_tm",
        MatchOrigin::Glossary => "glossary",
        MatchOrigin::MachineTranslation => "machine_translation",
        MatchOrigin::Human => "human",
        MatchOrigin::Seeded => "seeded",
        MatchOrigin::Migrated => "migrated",
    }
}

fn escape_tsv_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_tsv_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_tsv_rows(input: &str) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    for line in input.lines() {
        let clean = line.strip_suffix('\r').unwrap_or(line);
        if clean.is_empty() && rows.is_empty() {
            continue;
        }
        let cols: Vec<String> = clean.split('\t').map(unescape_tsv_field).collect();
        rows.push(cols);
    }
    Ok(rows)
}

fn escape_csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('"');
        for ch in s.chars() {
            if ch == '"' {
                out.push_str("\"\"");
            } else {
                out.push(ch);
            }
        }
        out.push('"');
        out
    } else {
        s.to_string()
    }
}

fn parse_csv_rows(input: &str) -> Result<Vec<Vec<String>>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if field.is_empty() => {
                    in_quotes = true;
                }
                ',' => {
                    current_row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    current_row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut current_row));
                }
                '\n' => {
                    current_row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut current_row));
                }
                c => field.push(c),
            }
        }
    }

    if in_quotes {
        return Err(BifolioError::FormatParse {
            format: "csv".to_string(),
            message: "unterminated quoted CSV field".to_string(),
            line: Some(rows.len() + 1),
            column: None,
        });
    }

    if !field.is_empty() || !current_row.is_empty() {
        current_row.push(field);
        rows.push(current_row);
    }

    Ok(rows)
}

const REVIEW_PACK_CSS: &str = r#"
:root {
  --bg: #ffffff;
  --fg: #1a1f2b;
  --muted: #5a6477;
  --border: #d8dee9;
  --header-bg: #f4f6fa;
  --accent: #2563eb;
  --ins-bg: #dcfce7;
  --ins-fg: #14532d;
  --del-bg: #fee2e2;
  --del-fg: #7f1d1d;
}
* { box-sizing: border-box; }
body {
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  color: var(--fg);
  background: var(--bg);
  margin: 0;
  padding: 20px;
  font-size: 13px;
  line-height: 1.45;
}
.pack-header {
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--header-bg);
  padding: 16px 20px;
  margin-bottom: 18px;
}
.pack-header h1 { margin: 0 0 10px 0; font-size: 19px; }
.meta-grid {
  display: flex;
  flex-wrap: wrap;
  gap: 12px 24px;
  margin-bottom: 12px;
}
.meta-grid .label { color: var(--muted); font-weight: 600; }
.stats-bar { display: flex; gap: 16px; flex-wrap: wrap; margin-bottom: 12px; }
.stat {
  background: #fff;
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 6px 12px;
  min-width: 110px;
}
.stat-val { display: block; font-size: 16px; font-weight: 700; color: var(--accent); }
.stat-lbl { font-size: 11px; color: var(--muted); text-transform: uppercase; }
.filter-bar { display: flex; gap: 8px; flex-wrap: wrap; }
.filter-bar button {
  padding: 5px 12px;
  border: 1px solid var(--border);
  border-radius: 5px;
  background: #fff;
  cursor: pointer;
  font-size: 12px;
}
.filter-bar button.active { background: var(--accent); color: #fff; border-color: var(--accent); }
.review-table {
  width: 100%;
  border-collapse: collapse;
  table-layout: fixed;
}
.review-table th, .review-table td {
  border: 1px solid var(--border);
  padding: 8px 10px;
  vertical-align: top;
  word-wrap: break-word;
}
.review-table thead th {
  background: var(--header-bg);
  text-align: left;
  font-weight: 600;
  font-size: 12px;
}
.col-id { width: 13%; }
.col-src { width: 25%; }
.col-trg { width: 25%; }
.col-state { width: 10%; }
.col-notes { width: 13%; }
.col-review { width: 14%; }
.seg-key { font-size: 11px; color: var(--muted); margin-top: 2px; }
.seg-ctx { font-size: 11px; color: #7c3aed; margin-top: 2px; }
.badge {
  display: inline-block;
  padding: 2px 6px;
  border-radius: 4px;
  font-size: 10px;
  font-weight: 700;
  margin-top: 3px;
}
.badge-added { background: #dcfce7; color: #166534; }
.badge-removed { background: #fee2e2; color: #991b1b; }
.badge-mod-src, .badge-mod-both { background: #fef3c7; color: #92400e; }
.badge-mod-trg { background: #dbeafe; color: #1e40af; }
.badge-mod-state, .badge-neutral { background: #e2e8f0; color: #334155; }
.badge-initial, .badge-needs-tr { background: #f1f5f9; color: #475569; }
.badge-translated { background: #e0f2fe; color: #075985; }
.badge-needs-rev { background: #ffedd5; color: #9a3412; }
.badge-reviewed, .badge-final, .badge-signedoff { background: #dcfce7; color: #166534; }
.badge-locked { background: #e5e7eb; color: #1f2937; }
.tag-pill {
  display: inline-block;
  background: #ede9fe;
  color: #5b21b6;
  border: 1px solid #c4b5fd;
  border-radius: 3px;
  padding: 0 4px;
  font-family: monospace;
  font-size: 11px;
}
.diff-ins { background: var(--ins-bg); color: var(--ins-fg); text-decoration: none; padding: 0 2px; }
.diff-del { background: var(--del-bg); color: var(--del-fg); text-decoration: line-through; padding: 0 2px; }
.empty-target { color: #b91c1c; font-style: italic; }
.match-info { font-size: 11px; color: var(--muted); margin-top: 4px; }
.notes-list { margin: 0; padding-left: 16px; font-size: 12px; }
.review-box { min-height: 28px; border-bottom: 1px dashed var(--border); margin-bottom: 4px; }
.signoff { font-size: 11px; color: var(--muted); }
.row-changed { background: #fffbeb; }
.row-removed { background: #fef2f2; }
@media print {
  body { padding: 0; font-size: 10pt; }
  .no-print { display: none !important; }
  .review-table tr { page-break-inside: avoid; }
  .pack-header { border: 1px solid #999; background: #fff; }
}
"#;

const REVIEW_PACK_JS: &str = r#"
(function() {
  var buttons = document.querySelectorAll('.filter-bar button[data-filter]');
  var rows = document.querySelectorAll('.review-table tbody tr');
  buttons.forEach(function(btn) {
    btn.addEventListener('click', function() {
      buttons.forEach(function(b) { b.classList.remove('active'); });
      btn.classList.add('active');
      var mode = btn.getAttribute('data-filter');
      rows.forEach(function(r) {
        var show = mode === 'all'
          || (mode === 'changed' && r.getAttribute('data-changed') === 'true')
          || (mode === 'untranslated' && r.getAttribute('data-untranslated') === 'true')
          || (mode === 'needs_review' && r.getAttribute('data-needs-review') === 'true');
        r.style.display = show ? '' : 'none';
      });
    });
  });
})();
"#;
