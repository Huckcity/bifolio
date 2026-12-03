//! Git-native structural bilingual diff, word-level diffing, and 3-way bilingual branch merge.
//!
//! Provides:
//! - [`DefaultSyncDiffer`] implementing [`bifolio_core::SyncDiffer`]
//! - [`semantic_diff`] producing rich [`SemanticDiff`] reports with inline-tag diffs,
//!   note/comment diffs, state transitions, and word-count deltas
//! - [`merge_three_way`] performing deterministic 3-way bilingual merges (`base`, `ours`, `theirs`)
//!   with configurable conflict resolution strategies (`PreferTarget`, `PreferSourceUpdate`,
//!   `MarkNeedsReview`, `PreferOurs`, `PreferTheirs`).

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::{
    BilingualDiff, DiffChangeKind, DiffEntry, Document, FileUnit, InlineTag, LocaleId, Note,
    NoteTarget, Result, RichText, Segment, SegmentState, SyncDiffer, TranslationUnit,
};
use serde::{Deserialize, Serialize};

/// Canonical bilingual diff engine implementing `bifolio_core::SyncDiffer`.
#[derive(Debug, Default, Clone)]
pub struct DefaultSyncDiffer;

impl SyncDiffer for DefaultSyncDiffer {
    fn diff(
        &self,
        base: &Document,
        head: &Document,
        base_ref: &str,
        head_ref: &str,
    ) -> Result<BilingualDiff> {
        let rich = semantic_diff(base, head, base_ref, head_ref)?;
        Ok(rich.to_bilingual_diff())
    }
}

/// Token-level word diff operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WordDiffOp {
    Equal,
    Insert,
    Delete,
}

/// Single contiguous span inside a word-level diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordDiffSpan {
    pub op: WordDiffOp,
    pub text: String,
}

/// Word-count delta metrics across source and target text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WordDelta {
    pub source_words_added: usize,
    pub source_words_removed: usize,
    pub source_words_net: isize,
    pub target_words_added: usize,
    pub target_words_removed: usize,
    pub target_words_net: isize,
    pub total_words_changed: usize,
}

impl WordDelta {
    /// Accumulate another delta into this aggregate.
    pub fn add_assign(&mut self, other: &Self) {
        self.source_words_added += other.source_words_added;
        self.source_words_removed += other.source_words_removed;
        self.source_words_net += other.source_words_net;
        self.target_words_added += other.target_words_added;
        self.target_words_removed += other.target_words_removed;
        self.target_words_net += other.target_words_net;
        self.total_words_changed += other.total_words_changed;
    }
}

/// Classification of an inline-tag structural change between two segment revisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagDiffKind {
    Added,
    Removed,
    Reordered,
    ModifiedAttributes,
}

/// Whether a tag change occurred in the source or target `RichText`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffSide {
    Source,
    Target,
}

/// Structural diff for a single inline tag within a segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagDiff {
    pub side: DiffSide,
    pub tag_id: String,
    pub kind: TagDiffKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_tag: Option<InlineTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_tag: Option<InlineTag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_fields: Vec<String>,
}

/// Classification of a translator/reviewer note change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteDiffKind {
    Added,
    Removed,
    Modified,
}

/// Structural diff for a note attached to a unit or segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteDiff {
    pub kind: NoteDiffKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_note: Option<Note>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_note: Option<Note>,
}

/// Rich segment-level semantic diff entry extending [`DiffEntry`] with inline tag diffs,
/// comment/note diffs, word-level spans, and lock/approval/score transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticDiffEntry {
    pub file_id: String,
    pub unit_id: String,
    pub segment_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    pub change: DiffChangeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_source: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_source: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_target: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_target: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_state: Option<SegmentState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_state: Option<SegmentState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_changed: Option<(bool, bool)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_changed: Option<(bool, bool)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_score_changed: Option<(Option<u8>, Option<u8>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_word_diff: Vec<WordDiffSpan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_word_diff: Vec<WordDiffSpan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tag_diffs: Vec<TagDiff>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub note_diffs: Vec<NoteDiff>,
    pub word_delta: WordDelta,
}

impl SemanticDiffEntry {
    /// Convert this rich entry into the frozen `bifolio_core::DiffEntry` representation.
    pub fn to_diff_entry(&self) -> DiffEntry {
        DiffEntry {
            unit_id: self.unit_id.clone(),
            segment_id: self.segment_id.clone(),
            key: self.key.clone(),
            change: self.change,
            old_source: self.old_source.clone(),
            new_source: self.new_source.clone(),
            old_target: self.old_target.clone(),
            new_target: self.new_target.clone(),
            old_state: self.old_state,
            new_state: self.new_state,
        }
    }
}

/// Complete structural semantic bilingual diff between two [`Document`] snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticDiff {
    pub base_ref: String,
    pub head_ref: String,
    pub file_path: String,
    pub source_locale: LocaleId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_locale: Option<LocaleId>,
    pub entries: Vec<SemanticDiffEntry>,
    pub added_count: usize,
    pub removed_count: usize,
    pub modified_source_count: usize,
    pub modified_target_count: usize,
    pub modified_state_count: usize,
    pub tag_diff_count: usize,
    pub note_diff_count: usize,
    pub unchanged_count: usize,
    pub word_delta: WordDelta,
}

impl SemanticDiff {
    /// True if no differences exist between `base` and `head`.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Project this rich semantic diff into the frozen `bifolio_core::BilingualDiff` IR.
    pub fn to_bilingual_diff(&self) -> BilingualDiff {
        BilingualDiff {
            base_ref: self.base_ref.clone(),
            head_ref: self.head_ref.clone(),
            file_path: self.file_path.clone(),
            source_locale: self.source_locale.clone(),
            target_locale: self.target_locale.clone(),
            entries: self.entries.iter().map(|e| e.to_diff_entry()).collect(),
            added_count: self.added_count,
            removed_count: self.removed_count,
            modified_source_count: self.modified_source_count,
            modified_target_count: self.modified_target_count,
            words_changed: self.word_delta.total_words_changed,
        }
    }

    /// Render a concise GitHub Pull Request Markdown summary table of all bilingual changes.
    pub fn render_pr_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "## Bilingual Diff (`{}` → `{}`)\n\n",
            self.base_ref, self.head_ref
        ));
        let target_disp = self
            .target_locale
            .as_ref()
            .map(|l| l.canonical())
            .unwrap_or_else(|| "none".to_string());
        out.push_str(&format!(
            "- **File:** `{}` (`{}` → `{}`)\n",
            self.file_path,
            self.source_locale.canonical(),
            target_disp
        ));
        out.push_str(&format!(
            "- **Summary:** +{} added, -{} removed, ~{} source modified, ~{} target modified, {} state transitions, {} tag diffs, {} note diffs\n",
            self.added_count,
            self.removed_count,
            self.modified_source_count,
            self.modified_target_count,
            self.modified_state_count,
            self.tag_diff_count,
            self.note_diff_count
        ));
        out.push_str(&format!(
            "- **Word Delta:** source {:+} (+{}/-{}), target {:+} (+{}/-{}), total changed: {}\n\n",
            self.word_delta.source_words_net,
            self.word_delta.source_words_added,
            self.word_delta.source_words_removed,
            self.word_delta.target_words_net,
            self.word_delta.target_words_added,
            self.word_delta.target_words_removed,
            self.word_delta.total_words_changed
        ));

        if self.entries.is_empty() {
            out.push_str("_No bilingual changes detected._\n");
            return out;
        }

        out.push_str("| Unit / Segment | Change | Source | Target | State | Notes/Tags |\n");
        out.push_str("| --- | --- | --- | --- | --- | --- |\n");

        for entry in &self.entries {
            let id_col = match &entry.key {
                Some(k) => format!(
                    "`{}` (`{}:{}`)",
                    escape_md(k),
                    entry.unit_id,
                    entry.segment_id
                ),
                None => format!("`{}:{}`", entry.unit_id, entry.segment_id),
            };
            let src_col = if !entry.source_word_diff.is_empty() {
                render_word_diff_markdown(&entry.source_word_diff)
            } else {
                entry
                    .new_source
                    .as_ref()
                    .or(entry.old_source.as_ref())
                    .map(|r| escape_md(&r.plain_text()))
                    .unwrap_or_default()
            };
            let trg_col = if !entry.target_word_diff.is_empty() {
                render_word_diff_markdown(&entry.target_word_diff)
            } else {
                entry
                    .new_target
                    .as_ref()
                    .or(entry.old_target.as_ref())
                    .map(|r| escape_md(&r.plain_text()))
                    .unwrap_or_default()
            };
            let state_col = match (entry.old_state, entry.new_state) {
                (Some(o), Some(n)) if o != n => format!("{:?} → {:?}", o, n),
                (None, Some(n)) => format!("{:?}", n),
                (Some(o), None) => format!("~~{:?}~~", o),
                (Some(o), Some(_)) => format!("{:?}", o),
                (None, None) => "-".to_string(),
            };
            let meta_col = format!(
                "{} tags, {} notes",
                entry.tag_diffs.len(),
                entry.note_diffs.len()
            );
            out.push_str(&format!(
                "| {} | `{:?}` | {} | {} | {} | {} |\n",
                id_col, entry.change, src_col, trg_col, state_col, meta_col
            ));
        }

        out
    }
}

fn escape_md(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', "<br>")
}

fn render_word_diff_markdown(spans: &[WordDiffSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        let escaped = escape_md(&span.text);
        match span.op {
            WordDiffOp::Equal => out.push_str(&escaped),
            WordDiffOp::Insert => {
                out.push_str("**+");
                out.push_str(&escaped);
                out.push_str("**");
            }
            WordDiffOp::Delete => {
                out.push_str("~~");
                out.push_str(&escaped);
                out.push_str("~~");
            }
        }
    }
    out
}

/// Composite lookup key uniquely identifying a segment within a document.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct SegmentKey {
    file_id: String,
    unit_id: String,
    segment_id: String,
}

struct IndexedSegment<'a> {
    file_id: String,
    unit: &'a TranslationUnit,
    segment: &'a Segment,
}

fn index_document(doc: &Document) -> BTreeMap<SegmentKey, IndexedSegment<'_>> {
    let mut map = BTreeMap::new();
    for (file, unit, seg) in doc.all_segments() {
        let key = SegmentKey {
            file_id: file.id.clone(),
            unit_id: unit.id.clone(),
            segment_id: seg.id.clone(),
        };
        map.insert(
            key,
            IndexedSegment {
                file_id: file.id.clone(),
                unit,
                segment: seg,
            },
        );
    }
    map
}

/// Compute a full structural semantic bilingual diff between `base` and `head`.
pub fn semantic_diff(
    base: &Document,
    head: &Document,
    base_ref: &str,
    head_ref: &str,
) -> Result<SemanticDiff> {
    let base_map = index_document(base);
    let head_map = index_document(head);

    let mut entries = Vec::new();
    let mut added_count = 0usize;
    let mut removed_count = 0usize;
    let mut modified_source_count = 0usize;
    let mut modified_target_count = 0usize;
    let mut modified_state_count = 0usize;
    let mut tag_diff_count = 0usize;
    let mut note_diff_count = 0usize;
    let mut unchanged_count = 0usize;
    let mut total_delta = WordDelta::default();

    // Process head segments (added or modified).
    for (sk, h) in &head_map {
        match base_map.get(sk) {
            None => {
                added_count += 1;
                let src_words = count_words(&h.segment.source.plain_text());
                let trg_words = h
                    .segment
                    .target
                    .as_ref()
                    .map(|t| count_words(&t.plain_text()))
                    .unwrap_or(0);
                let delta = WordDelta {
                    source_words_added: src_words,
                    source_words_removed: 0,
                    source_words_net: src_words as isize,
                    target_words_added: trg_words,
                    target_words_removed: 0,
                    target_words_net: trg_words as isize,
                    total_words_changed: src_words + trg_words,
                };
                total_delta.add_assign(&delta);

                let tag_diffs =
                    diff_inline_tags(DiffSide::Source, &RichText::empty(), &h.segment.source);
                let mut all_tag_diffs = tag_diffs;
                if let Some(ref t) = h.segment.target {
                    all_tag_diffs.extend(diff_inline_tags(DiffSide::Target, &RichText::empty(), t));
                }
                let combined_head_notes = combine_notes(h.unit, h.segment);
                let note_diffs = diff_notes(&[], &combined_head_notes);
                tag_diff_count += all_tag_diffs.len();
                note_diff_count += note_diffs.len();

                entries.push(SemanticDiffEntry {
                    file_id: h.file_id.clone(),
                    unit_id: sk.unit_id.clone(),
                    segment_id: sk.segment_id.clone(),
                    key: h.unit.key.clone(),
                    context: h.unit.context.clone(),
                    change: DiffChangeKind::Added,
                    old_source: None,
                    new_source: Some(h.segment.source.clone()),
                    old_target: None,
                    new_target: h.segment.target.clone(),
                    old_state: None,
                    new_state: Some(h.segment.state),
                    locked_changed: None,
                    approved_changed: None,
                    match_score_changed: None,
                    source_word_diff: if h.segment.source.plain_text().is_empty() {
                        Vec::new()
                    } else {
                        vec![WordDiffSpan {
                            op: WordDiffOp::Insert,
                            text: h.segment.source.plain_text(),
                        }]
                    },
                    target_word_diff: h
                        .segment
                        .target
                        .as_ref()
                        .filter(|t| !t.plain_text().is_empty())
                        .map(|t| {
                            vec![WordDiffSpan {
                                op: WordDiffOp::Insert,
                                text: t.plain_text(),
                            }]
                        })
                        .unwrap_or_default(),
                    tag_diffs: all_tag_diffs,
                    note_diffs,
                    word_delta: delta,
                });
            }
            Some(b) => {
                let src_changed = b.segment.source != h.segment.source;
                let trg_changed = b.segment.target != h.segment.target;
                let state_changed = b.segment.state != h.segment.state;
                let locked_changed = if b.segment.locked != h.segment.locked {
                    Some((b.segment.locked, h.segment.locked))
                } else {
                    None
                };
                let approved_changed = if b.segment.approved != h.segment.approved {
                    Some((b.segment.approved, h.segment.approved))
                } else {
                    None
                };
                let match_score_changed = if b.segment.match_score != h.segment.match_score {
                    Some((b.segment.match_score, h.segment.match_score))
                } else {
                    None
                };

                let mut tag_diffs =
                    diff_inline_tags(DiffSide::Source, &b.segment.source, &h.segment.source);
                let empty_rt = RichText::empty();
                let b_trg_rt = b.segment.target.as_ref().unwrap_or(&empty_rt);
                let h_trg_rt = h.segment.target.as_ref().unwrap_or(&empty_rt);
                tag_diffs.extend(diff_inline_tags(DiffSide::Target, b_trg_rt, h_trg_rt));

                let base_notes = combine_notes(b.unit, b.segment);
                let head_notes = combine_notes(h.unit, h.segment);
                let note_diffs = diff_notes(&base_notes, &head_notes);

                let has_meta_change = locked_changed.is_some()
                    || approved_changed.is_some()
                    || match_score_changed.is_some()
                    || !note_diffs.is_empty();

                let change = match (src_changed, trg_changed, state_changed || has_meta_change) {
                    (true, true, _) => {
                        modified_source_count += 1;
                        modified_target_count += 1;
                        if state_changed {
                            modified_state_count += 1;
                        }
                        DiffChangeKind::ModifiedBoth
                    }
                    (true, false, _) => {
                        modified_source_count += 1;
                        if state_changed {
                            modified_state_count += 1;
                        }
                        DiffChangeKind::ModifiedSource
                    }
                    (false, true, _) => {
                        modified_target_count += 1;
                        if state_changed {
                            modified_state_count += 1;
                        }
                        DiffChangeKind::ModifiedTarget
                    }
                    (false, false, true) => {
                        if state_changed {
                            modified_state_count += 1;
                        }
                        DiffChangeKind::ModifiedState
                    }
                    (false, false, false) => {
                        unchanged_count += 1;
                        continue;
                    }
                };

                let source_word_diff = if src_changed {
                    diff_words(
                        &b.segment.source.plain_text(),
                        &h.segment.source.plain_text(),
                    )
                } else {
                    Vec::new()
                };
                let target_word_diff = if trg_changed {
                    diff_words(&b_trg_rt.plain_text(), &h_trg_rt.plain_text())
                } else {
                    Vec::new()
                };

                let (src_add, src_rem) = count_word_diff_changes(&source_word_diff);
                let (trg_add, trg_rem) = count_word_diff_changes(&target_word_diff);
                let delta = WordDelta {
                    source_words_added: src_add,
                    source_words_removed: src_rem,
                    source_words_net: src_add as isize - src_rem as isize,
                    target_words_added: trg_add,
                    target_words_removed: trg_rem,
                    target_words_net: trg_add as isize - trg_rem as isize,
                    total_words_changed: src_add + src_rem + trg_add + trg_rem,
                };
                total_delta.add_assign(&delta);
                tag_diff_count += tag_diffs.len();
                note_diff_count += note_diffs.len();

                entries.push(SemanticDiffEntry {
                    file_id: h.file_id.clone(),
                    unit_id: sk.unit_id.clone(),
                    segment_id: sk.segment_id.clone(),
                    key: h.unit.key.clone().or_else(|| b.unit.key.clone()),
                    context: h.unit.context.clone().or_else(|| b.unit.context.clone()),
                    change,
                    old_source: Some(b.segment.source.clone()),
                    new_source: Some(h.segment.source.clone()),
                    old_target: b.segment.target.clone(),
                    new_target: h.segment.target.clone(),
                    old_state: Some(b.segment.state),
                    new_state: Some(h.segment.state),
                    locked_changed,
                    approved_changed,
                    match_score_changed,
                    source_word_diff,
                    target_word_diff,
                    tag_diffs,
                    note_diffs,
                    word_delta: delta,
                });
            }
        }
    }

    // Process removed segments (present in base, absent from head).
    for (sk, b) in &base_map {
        if !head_map.contains_key(sk) {
            removed_count += 1;
            let src_words = count_words(&b.segment.source.plain_text());
            let trg_words = b
                .segment
                .target
                .as_ref()
                .map(|t| count_words(&t.plain_text()))
                .unwrap_or(0);
            let delta = WordDelta {
                source_words_added: 0,
                source_words_removed: src_words,
                source_words_net: -(src_words as isize),
                target_words_added: 0,
                target_words_removed: trg_words,
                target_words_net: -(trg_words as isize),
                total_words_changed: src_words + trg_words,
            };
            total_delta.add_assign(&delta);

            let mut all_tag_diffs =
                diff_inline_tags(DiffSide::Source, &b.segment.source, &RichText::empty());
            if let Some(ref t) = b.segment.target {
                all_tag_diffs.extend(diff_inline_tags(DiffSide::Target, t, &RichText::empty()));
            }
            let base_notes = combine_notes(b.unit, b.segment);
            let note_diffs = diff_notes(&base_notes, &[]);
            tag_diff_count += all_tag_diffs.len();
            note_diff_count += note_diffs.len();

            entries.push(SemanticDiffEntry {
                file_id: b.file_id.clone(),
                unit_id: sk.unit_id.clone(),
                segment_id: sk.segment_id.clone(),
                key: b.unit.key.clone(),
                context: b.unit.context.clone(),
                change: DiffChangeKind::Removed,
                old_source: Some(b.segment.source.clone()),
                new_source: None,
                old_target: b.segment.target.clone(),
                new_target: None,
                old_state: Some(b.segment.state),
                new_state: None,
                locked_changed: None,
                approved_changed: None,
                match_score_changed: None,
                source_word_diff: if b.segment.source.plain_text().is_empty() {
                    Vec::new()
                } else {
                    vec![WordDiffSpan {
                        op: WordDiffOp::Delete,
                        text: b.segment.source.plain_text(),
                    }]
                },
                target_word_diff: b
                    .segment
                    .target
                    .as_ref()
                    .filter(|t| !t.plain_text().is_empty())
                    .map(|t| {
                        vec![WordDiffSpan {
                            op: WordDiffOp::Delete,
                            text: t.plain_text(),
                        }]
                    })
                    .unwrap_or_default(),
                tag_diffs: all_tag_diffs,
                note_diffs,
                word_delta: delta,
            });
        }
    }

    let file_path = head
        .files
        .first()
        .or_else(|| base.files.first())
        .map(|f| f.original_path.clone())
        .unwrap_or_default();

    Ok(SemanticDiff {
        base_ref: base_ref.to_string(),
        head_ref: head_ref.to_string(),
        file_path,
        source_locale: head.source_locale.clone(),
        target_locale: head.target_locale.clone(),
        entries,
        added_count,
        removed_count,
        modified_source_count,
        modified_target_count,
        modified_state_count,
        tag_diff_count,
        note_diff_count,
        unchanged_count,
        word_delta: total_delta,
    })
}

fn combine_notes(unit: &TranslationUnit, seg: &Segment) -> Vec<Note> {
    let mut out = Vec::with_capacity(unit.notes.len() + seg.notes.len());
    out.extend(unit.notes.iter().cloned());
    out.extend(seg.notes.iter().cloned());
    out
}

/// Count words in a string (Unicode whitespace separated, falling back to CJK character count).
pub(crate) fn count_words(text: &str) -> usize {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let mut total = 0usize;
    for token in trimmed.split_whitespace() {
        let cjk_count = token.chars().filter(|c| is_cjk(*c)).count();
        if cjk_count > 0 {
            total += cjk_count;
            let non_cjk = token
                .chars()
                .filter(|c| !is_cjk(*c) && c.is_alphanumeric())
                .count();
            if non_cjk > 0 {
                total += 1;
            }
        } else {
            total += 1;
        }
    }
    total
}

fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x4E00..=0x9FFF
            | 0x3400..=0x4DBF
            | 0x3040..=0x309F
            | 0x30A0..=0x30FF
            | 0xAC00..=0xD7AF
    )
}

/// Tokenize text preserving whitespace tokens so LCS diffs reconstruct exact original strings.
fn tokenize_for_diff(text: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some(&(start, first)) = chars.peek() {
        let is_ws = first.is_whitespace();
        let mut end = start + first.len_utf8();
        chars.next();
        while let Some(&(idx, c)) = chars.peek() {
            if c.is_whitespace() == is_ws {
                end = idx + c.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        tokens.push(&text[start..end]);
    }
    tokens
}

/// Compute a coalesced word-level LCS diff between `old_text` and `new_text`.
pub fn diff_words(old_text: &str, new_text: &str) -> Vec<WordDiffSpan> {
    if old_text == new_text {
        return if old_text.is_empty() {
            Vec::new()
        } else {
            vec![WordDiffSpan {
                op: WordDiffOp::Equal,
                text: old_text.to_string(),
            }]
        };
    }

    let a = tokenize_for_diff(old_text);
    let b = tokenize_for_diff(new_text);

    // Guard against quadratic blowup on huge segments by falling back to whole-string diff.
    if a.len() * b.len() > 250_000 {
        let mut out = Vec::new();
        if !old_text.is_empty() {
            out.push(WordDiffSpan {
                op: WordDiffOp::Delete,
                text: old_text.to_string(),
            });
        }
        if !new_text.is_empty() {
            out.push(WordDiffSpan {
                op: WordDiffOp::Insert,
                text: new_text.to_string(),
            });
        }
        return out;
    }

    let n = a.len();
    let m = b.len();
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if a[i] == b[j] {
                dp[i][j] = dp[i + 1][j + 1] + 1;
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    let mut raw: Vec<WordDiffSpan> = Vec::new();
    let mut i = 0;
    let mut j = 0;
    while i < n && j < m {
        if a[i] == b[j] {
            push_coalesced(&mut raw, WordDiffOp::Equal, a[i]);
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            push_coalesced(&mut raw, WordDiffOp::Delete, a[i]);
            i += 1;
        } else {
            push_coalesced(&mut raw, WordDiffOp::Insert, b[j]);
            j += 1;
        }
    }
    while i < n {
        push_coalesced(&mut raw, WordDiffOp::Delete, a[i]);
        i += 1;
    }
    while j < m {
        push_coalesced(&mut raw, WordDiffOp::Insert, b[j]);
        j += 1;
    }
    raw
}

fn push_coalesced(spans: &mut Vec<WordDiffSpan>, op: WordDiffOp, token: &str) {
    if let Some(last) = spans.last_mut()
        && last.op == op
    {
        last.text.push_str(token);
        return;
    }
    spans.push(WordDiffSpan {
        op,
        text: token.to_string(),
    });
}

fn count_word_diff_changes(spans: &[WordDiffSpan]) -> (usize, usize) {
    let mut added = 0usize;
    let mut removed = 0usize;
    for span in spans {
        match span.op {
            WordDiffOp::Insert => added += count_words(&span.text),
            WordDiffOp::Delete => removed += count_words(&span.text),
            WordDiffOp::Equal => {}
        }
    }
    (added, removed)
}

/// Compare inline tags between two `RichText` values, detecting additions, removals,
/// reorderings, and attribute edits.
pub fn diff_inline_tags(side: DiffSide, old_rt: &RichText, new_rt: &RichText) -> Vec<TagDiff> {
    let old_tags = old_rt.tags();
    let new_tags = new_rt.tags();

    if old_tags.is_empty() && new_tags.is_empty() {
        return Vec::new();
    }

    let mut old_by_id: BTreeMap<&str, (usize, &InlineTag)> = BTreeMap::new();
    for (idx, tag) in old_tags.iter().enumerate() {
        old_by_id.insert(tag.id.as_str(), (idx, *tag));
    }

    let mut new_by_id: BTreeMap<&str, (usize, &InlineTag)> = BTreeMap::new();
    for (idx, tag) in new_tags.iter().enumerate() {
        new_by_id.insert(tag.id.as_str(), (idx, *tag));
    }

    let mut diffs = Vec::new();

    // Check tags present in new (Added, Reordered, or ModifiedAttributes).
    for (new_idx, new_tag) in new_tags.iter().enumerate() {
        match old_by_id.get(new_tag.id.as_str()) {
            None => {
                diffs.push(TagDiff {
                    side,
                    tag_id: new_tag.id.clone(),
                    kind: TagDiffKind::Added,
                    old_index: None,
                    new_index: Some(new_idx),
                    old_tag: None,
                    new_tag: Some((*new_tag).clone()),
                    changed_fields: Vec::new(),
                });
            }
            Some(&(old_idx, old_tag)) => {
                let changed_fields = compare_tag_attributes(old_tag, new_tag);
                if !changed_fields.is_empty() {
                    diffs.push(TagDiff {
                        side,
                        tag_id: new_tag.id.clone(),
                        kind: TagDiffKind::ModifiedAttributes,
                        old_index: Some(old_idx),
                        new_index: Some(new_idx),
                        old_tag: Some(old_tag.clone()),
                        new_tag: Some((*new_tag).clone()),
                        changed_fields,
                    });
                }
                if old_idx != new_idx && old_tags.len() == new_tags.len() {
                    diffs.push(TagDiff {
                        side,
                        tag_id: new_tag.id.clone(),
                        kind: TagDiffKind::Reordered,
                        old_index: Some(old_idx),
                        new_index: Some(new_idx),
                        old_tag: Some(old_tag.clone()),
                        new_tag: Some((*new_tag).clone()),
                        changed_fields: Vec::new(),
                    });
                }
            }
        }
    }

    // Check tags removed from old.
    for (old_idx, old_tag) in old_tags.iter().enumerate() {
        if !new_by_id.contains_key(old_tag.id.as_str()) {
            diffs.push(TagDiff {
                side,
                tag_id: old_tag.id.clone(),
                kind: TagDiffKind::Removed,
                old_index: Some(old_idx),
                new_index: None,
                old_tag: Some((*old_tag).clone()),
                new_tag: None,
                changed_fields: Vec::new(),
            });
        }
    }

    diffs
}

fn compare_tag_attributes(a: &InlineTag, b: &InlineTag) -> Vec<String> {
    let mut changed = Vec::new();
    if a.kind != b.kind {
        changed.push("kind".to_string());
    }
    if a.name != b.name {
        changed.push("name".to_string());
    }
    if a.original_data != b.original_data {
        changed.push("original_data".to_string());
    }
    if a.equiv_text != b.equiv_text {
        changed.push("equiv_text".to_string());
    }
    if a.disp != b.disp {
        changed.push("disp".to_string());
    }
    if a.can_copy != b.can_copy {
        changed.push("can_copy".to_string());
    }
    if a.can_delete != b.can_delete {
        changed.push("can_delete".to_string());
    }
    if a.can_reorder != b.can_reorder {
        changed.push("can_reorder".to_string());
    }
    if a.paired_id != b.paired_id {
        changed.push("paired_id".to_string());
    }
    changed
}

/// Compute structural differences between two note lists.
pub fn diff_notes(old_notes: &[Note], new_notes: &[Note]) -> Vec<NoteDiff> {
    if old_notes == new_notes {
        return Vec::new();
    }

    let mut diffs = Vec::new();
    let mut matched_old: BTreeSet<usize> = BTreeSet::new();
    let mut matched_new: BTreeSet<usize> = BTreeSet::new();

    // First pass: match notes with explicit IDs.
    for (ni, nn) in new_notes.iter().enumerate() {
        if let Some(ref nid) = nn.id
            && let Some((oi, on)) = old_notes.iter().enumerate().find(|(idx, o)| {
                !matched_old.contains(idx) && o.id.as_deref() == Some(nid.as_str())
            })
        {
            matched_old.insert(oi);
            matched_new.insert(ni);
            if on != nn {
                diffs.push(NoteDiff {
                    kind: NoteDiffKind::Modified,
                    old_note: Some(on.clone()),
                    new_note: Some(nn.clone()),
                });
            }
        }
    }

    // Second pass: exact equality match for remaining notes without IDs.
    for (ni, nn) in new_notes.iter().enumerate() {
        if matched_new.contains(&ni) {
            continue;
        }
        if let Some((oi, _)) = old_notes
            .iter()
            .enumerate()
            .find(|(idx, o)| !matched_old.contains(idx) && *o == nn)
        {
            matched_old.insert(oi);
            matched_new.insert(ni);
        }
    }

    // Remaining unmatched new notes are Added.
    for (ni, nn) in new_notes.iter().enumerate() {
        if !matched_new.contains(&ni) {
            diffs.push(NoteDiff {
                kind: NoteDiffKind::Added,
                old_note: None,
                new_note: Some(nn.clone()),
            });
        }
    }

    // Remaining unmatched old notes are Removed.
    for (oi, on) in old_notes.iter().enumerate() {
        if !matched_old.contains(&oi) {
            diffs.push(NoteDiff {
                kind: NoteDiffKind::Removed,
                old_note: Some(on.clone()),
                new_note: None,
            });
        }
    }

    diffs
}

// ---------------------------------------------------------------------------
// 3-Way Bilingual Merge (`base`, `ours`, `theirs`)
// ---------------------------------------------------------------------------

/// Strategy governing how conflicts are resolved during a 3-way bilingual merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeStrategy {
    /// Preserve the most advanced/updated target translation (preferring `ours` on tie)
    /// while adopting source updates and recording conflict details.
    PreferTarget,
    /// When source changes diverge from target edits, adopt the updated source and reset
    /// the target to `NeedsTranslation` (saving the displaced target in a conflict note)
    /// so stale translations never ship silently.
    PreferSourceUpdate,
    /// Keep the updated source and target (inserting deterministic conflict markers when
    /// both branches edited the same field differently), mark segment `NeedsReview` with
    /// `approved = false`, and attach a merge conflict note.
    #[default]
    MarkNeedsReview,
    /// Always prefer `ours` on conflicting edits.
    PreferOurs,
    /// Always prefer `theirs` on conflicting edits.
    PreferTheirs,
}

/// Configuration options for [`merge_three_way`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeOptions {
    pub strategy: MergeStrategy,
    /// If true, segments locked in `base` or `ours` resist modification from `theirs` and emit a conflict.
    pub preserve_locked: bool,
    /// Label printed in conflict markers for `ours`.
    pub ours_label: String,
    /// Label printed in conflict markers for `theirs`.
    pub theirs_label: String,
    /// When true and both sides edit the same field differently under `MarkNeedsReview`,
    /// emit Git-style `<<<<<<<` / `=======` / `>>>>>>>` conflict markers in the merged text.
    pub embed_conflict_markers: bool,
    /// Union-merge translator/reviewer notes from both branches.
    pub merge_notes: bool,
    /// 3-way merge segment metadata maps.
    pub merge_metadata: bool,
}

impl Default for MergeOptions {
    fn default() -> Self {
        Self {
            strategy: MergeStrategy::MarkNeedsReview,
            preserve_locked: true,
            ours_label: "ours".to_string(),
            theirs_label: "theirs".to_string(),
            embed_conflict_markers: true,
            merge_notes: true,
            merge_metadata: true,
        }
    }
}

/// Classification of a bilingual 3-way merge conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeConflictKind {
    BothModifiedSource,
    BothModifiedTarget,
    SourceVsTargetDivergence,
    ModifyDeleteConflict,
    StateConflict,
    LockedSegmentConflict,
}

/// Deterministic record of a conflict encountered during [`merge_three_way`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeConflict {
    pub file_id: String,
    pub unit_id: String,
    pub segment_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub kind: MergeConflictKind,
    pub strategy_applied: MergeStrategy,
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_source: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ours_source: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theirs_source: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_target: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ours_target: Option<RichText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theirs_target: Option<RichText>,
    pub message: String,
}

/// Summary statistics from a 3-way bilingual merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MergeStats {
    pub total_segments: usize,
    pub unchanged: usize,
    pub fast_forward_ours: usize,
    pub fast_forward_theirs: usize,
    pub added_ours: usize,
    pub added_theirs: usize,
    pub removed_ours: usize,
    pub removed_theirs: usize,
    pub auto_merged: usize,
    pub conflicts_count: usize,
    pub needs_review_count: usize,
}

/// Complete outcome of a 3-way bilingual merge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MergeResult {
    pub merged: Document,
    pub conflicts: Vec<MergeConflict>,
    pub stats: MergeStats,
}

impl MergeResult {
    /// True if no conflicts occurred during the merge.
    pub fn is_clean(&self) -> bool {
        self.conflicts.is_empty()
    }
}

/// Format deterministic Git-style conflict markers around two competing text values.
pub fn format_conflict_marker(
    ours_label: &str,
    ours_text: &str,
    theirs_label: &str,
    theirs_text: &str,
) -> String {
    format!("<<<<<<< {ours_label}\n{ours_text}\n=======\n{theirs_text}\n>>>>>>> {theirs_label}")
}

/// Returns true if `text` contains unresolved bilingual conflict markers.
pub fn has_conflict_markers(text: &str) -> bool {
    text.contains("<<<<<<< ") && text.contains("\n=======\n") && text.contains("\n>>>>>>> ")
}

/// Workflow precedence ranking for `SegmentState` when choosing the more mature translation.
fn state_rank(state: SegmentState) -> u8 {
    match state {
        SegmentState::Initial => 0,
        SegmentState::NeedsTranslation => 1,
        SegmentState::NeedsReview => 2,
        SegmentState::Translated => 3,
        SegmentState::Reviewed => 4,
        SegmentState::Final => 5,
        SegmentState::SignedOff => 6,
        SegmentState::Locked => 7,
    }
}

/// Perform a deterministic 3-way bilingual merge across `base`, `ours`, and `theirs`.
pub fn merge_three_way(
    base: &Document,
    ours: &Document,
    theirs: &Document,
    options: &MergeOptions,
) -> Result<MergeResult> {
    let mut conflicts = Vec::new();
    let mut stats = MergeStats::default();

    // Collect ordered unique file IDs across ours, theirs, and base.
    let mut file_order: Vec<String> = Vec::new();
    let mut seen_files: BTreeSet<String> = BTreeSet::new();
    for doc in [ours, theirs, base] {
        for f in &doc.files {
            if seen_files.insert(f.id.clone()) {
                file_order.push(f.id.clone());
            }
        }
    }

    let base_files: BTreeMap<&str, &FileUnit> =
        base.files.iter().map(|f| (f.id.as_str(), f)).collect();
    let ours_files: BTreeMap<&str, &FileUnit> =
        ours.files.iter().map(|f| (f.id.as_str(), f)).collect();
    let theirs_files: BTreeMap<&str, &FileUnit> =
        theirs.files.iter().map(|f| (f.id.as_str(), f)).collect();

    let mut merged_files = Vec::new();

    for fid in &file_order {
        let bf = base_files.get(fid.as_str()).copied();
        let of = ours_files.get(fid.as_str()).copied();
        let tf = theirs_files.get(fid.as_str()).copied();

        match (bf, of, tf) {
            (None, Some(o), None) => {
                stats.added_ours += o.units.iter().map(|u| u.segments.len()).sum::<usize>();
                stats.total_segments += o.units.iter().map(|u| u.segments.len()).sum::<usize>();
                merged_files.push(o.clone());
            }
            (None, None, Some(t)) => {
                stats.added_theirs += t.units.iter().map(|u| u.segments.len()).sum::<usize>();
                stats.total_segments += t.units.iter().map(|u| u.segments.len()).sum::<usize>();
                merged_files.push(t.clone());
            }
            (Some(b), None, None) => {
                let n: usize = b.units.iter().map(|u| u.segments.len()).sum();
                stats.removed_ours += n;
            }
            (Some(b), None, Some(t)) => {
                if file_units_equal(b, t) {
                    stats.removed_ours += b.units.iter().map(|u| u.segments.len()).sum::<usize>();
                } else {
                    // Deleted in ours, modified in theirs -> conflict.
                    let merged_file = merge_file_unit(
                        Some(b),
                        None,
                        Some(t),
                        options,
                        &mut conflicts,
                        &mut stats,
                    );
                    if let Some(mf) = merged_file {
                        merged_files.push(mf);
                    }
                }
            }
            (Some(b), Some(o), None) => {
                if file_units_equal(b, o) {
                    stats.removed_theirs += b.units.iter().map(|u| u.segments.len()).sum::<usize>();
                } else {
                    let merged_file = merge_file_unit(
                        Some(b),
                        Some(o),
                        None,
                        options,
                        &mut conflicts,
                        &mut stats,
                    );
                    if let Some(mf) = merged_file {
                        merged_files.push(mf);
                    }
                }
            }
            (b_opt, o_opt, t_opt) => {
                if let Some(mf) =
                    merge_file_unit(b_opt, o_opt, t_opt, options, &mut conflicts, &mut stats)
                {
                    merged_files.push(mf);
                }
            }
        }
    }

    let merged_meta = if options.merge_metadata {
        merge_btree_maps(&base.metadata, &ours.metadata, &theirs.metadata)
    } else {
        ours.metadata.clone()
    };

    let merged = Document {
        id: ours.id.clone(),
        source_format: ours.source_format,
        source_locale: ours.source_locale.clone(),
        target_locale: ours
            .target_locale
            .clone()
            .or_else(|| theirs.target_locale.clone())
            .or_else(|| base.target_locale.clone()),
        files: merged_files,
        skeleton: ours.skeleton.clone().or_else(|| theirs.skeleton.clone()),
        metadata: merged_meta,
    };

    stats.conflicts_count = conflicts.len();

    Ok(MergeResult {
        merged,
        conflicts,
        stats,
    })
}

fn file_units_equal(a: &FileUnit, b: &FileUnit) -> bool {
    a.id == b.id && a.units == b.units
}

fn merge_file_unit(
    base: Option<&FileUnit>,
    ours: Option<&FileUnit>,
    theirs: Option<&FileUnit>,
    options: &MergeOptions,
    conflicts: &mut Vec<MergeConflict>,
    stats: &mut MergeStats,
) -> Option<FileUnit> {
    let template = ours.or(theirs).or(base)?;
    let fid = template.id.clone();

    let mut unit_order: Vec<String> = Vec::new();
    let mut seen_units: BTreeSet<String> = BTreeSet::new();
    for fu in [ours, theirs, base].into_iter().flatten() {
        for u in &fu.units {
            if seen_units.insert(u.id.clone()) {
                unit_order.push(u.id.clone());
            }
        }
    }

    let base_units: BTreeMap<&str, &TranslationUnit> = base
        .map(|f| f.units.iter().map(|u| (u.id.as_str(), u)).collect())
        .unwrap_or_default();
    let ours_units: BTreeMap<&str, &TranslationUnit> = ours
        .map(|f| f.units.iter().map(|u| (u.id.as_str(), u)).collect())
        .unwrap_or_default();
    let theirs_units: BTreeMap<&str, &TranslationUnit> = theirs
        .map(|f| f.units.iter().map(|u| (u.id.as_str(), u)).collect())
        .unwrap_or_default();

    let mut merged_units = Vec::new();

    for uid in &unit_order {
        let bu = base_units.get(uid.as_str()).copied();
        let ou = ours_units.get(uid.as_str()).copied();
        let tu = theirs_units.get(uid.as_str()).copied();

        match (bu, ou, tu) {
            (None, Some(o), None) => {
                stats.added_ours += o.segments.len();
                stats.total_segments += o.segments.len();
                merged_units.push(o.clone());
            }
            (None, None, Some(t)) => {
                stats.added_theirs += t.segments.len();
                stats.total_segments += t.segments.len();
                merged_units.push(t.clone());
            }
            (Some(b), None, None) => {
                stats.removed_ours += b.segments.len();
            }
            (Some(b), None, Some(t)) => {
                if b == t {
                    stats.removed_ours += b.segments.len();
                } else {
                    // Deleted in ours, modified in theirs -> ModifyDeleteConflict.
                    if let Some(u) =
                        resolve_modify_delete_unit(&fid, b, t, false, options, conflicts, stats)
                    {
                        merged_units.push(u);
                    }
                }
            }
            (Some(b), Some(o), None) => {
                if b == o {
                    stats.removed_theirs += b.segments.len();
                } else {
                    // Modified in ours, deleted in theirs -> ModifyDeleteConflict.
                    if let Some(u) =
                        resolve_modify_delete_unit(&fid, b, o, true, options, conflicts, stats)
                    {
                        merged_units.push(u);
                    }
                }
            }
            (b_opt, Some(o), Some(t)) => {
                let mu = merge_translation_unit(&fid, b_opt, o, t, options, conflicts, stats);
                merged_units.push(mu);
            }
            (None, None, None) => {}
        }
    }

    let empty_map = BTreeMap::new();
    let merged_meta = if options.merge_metadata {
        merge_btree_maps(
            base.map(|f| &f.metadata).unwrap_or(&empty_map),
            ours.map(|f| &f.metadata).unwrap_or(&empty_map),
            theirs.map(|f| &f.metadata).unwrap_or(&empty_map),
        )
    } else {
        template.metadata.clone()
    };

    Some(FileUnit {
        id: fid,
        original_path: template.original_path.clone(),
        source_locale: ours
            .and_then(|f| f.source_locale.clone())
            .or_else(|| theirs.and_then(|f| f.source_locale.clone()))
            .or_else(|| base.and_then(|f| f.source_locale.clone())),
        target_locale: ours
            .and_then(|f| f.target_locale.clone())
            .or_else(|| theirs.and_then(|f| f.target_locale.clone()))
            .or_else(|| base.and_then(|f| f.target_locale.clone())),
        units: merged_units,
        skeleton: ours
            .and_then(|f| f.skeleton.clone())
            .or_else(|| theirs.and_then(|f| f.skeleton.clone())),
        metadata: merged_meta,
    })
}

fn resolve_modify_delete_unit(
    file_id: &str,
    base_unit: &TranslationUnit,
    surviving: &TranslationUnit,
    surviving_is_ours: bool,
    options: &MergeOptions,
    conflicts: &mut Vec<MergeConflict>,
    stats: &mut MergeStats,
) -> Option<TranslationUnit> {
    let keep = match options.strategy {
        MergeStrategy::PreferOurs => surviving_is_ours,
        MergeStrategy::PreferTheirs => !surviving_is_ours,
        MergeStrategy::PreferTarget
        | MergeStrategy::PreferSourceUpdate
        | MergeStrategy::MarkNeedsReview => true,
    };

    let mut out = surviving.clone();
    for seg in &mut out.segments {
        let b_seg = base_unit.segments.iter().find(|s| s.id == seg.id);
        let msg = if surviving_is_ours {
            format!(
                "unit '{}' modified in '{}' but deleted in '{}'",
                surviving.id, options.ours_label, options.theirs_label
            )
        } else {
            format!(
                "unit '{}' deleted in '{}' but modified in '{}'",
                surviving.id, options.ours_label, options.theirs_label
            )
        };
        conflicts.push(MergeConflict {
            file_id: file_id.to_string(),
            unit_id: surviving.id.clone(),
            segment_id: seg.id.clone(),
            key: surviving.key.clone(),
            kind: MergeConflictKind::ModifyDeleteConflict,
            strategy_applied: options.strategy,
            resolved: matches!(
                options.strategy,
                MergeStrategy::PreferOurs | MergeStrategy::PreferTheirs
            ),
            base_source: b_seg.map(|s| s.source.clone()),
            ours_source: if surviving_is_ours {
                Some(seg.source.clone())
            } else {
                None
            },
            theirs_source: if !surviving_is_ours {
                Some(seg.source.clone())
            } else {
                None
            },
            base_target: b_seg.and_then(|s| s.target.clone()),
            ours_target: if surviving_is_ours {
                seg.target.clone()
            } else {
                None
            },
            theirs_target: if !surviving_is_ours {
                seg.target.clone()
            } else {
                None
            },
            message: msg.clone(),
        });

        if keep && options.strategy == MergeStrategy::MarkNeedsReview {
            seg.state = SegmentState::NeedsReview;
            seg.approved = false;
            stats.needs_review_count += 1;
            seg.notes.push(make_conflict_note(&msg));
        }
    }

    if keep {
        stats.total_segments += out.segments.len();
        Some(out)
    } else {
        if surviving_is_ours {
            stats.removed_theirs += base_unit.segments.len();
        } else {
            stats.removed_ours += base_unit.segments.len();
        }
        None
    }
}

fn merge_translation_unit(
    file_id: &str,
    base: Option<&TranslationUnit>,
    ours: &TranslationUnit,
    theirs: &TranslationUnit,
    options: &MergeOptions,
    conflicts: &mut Vec<MergeConflict>,
    stats: &mut MergeStats,
) -> TranslationUnit {
    let mut seg_order: Vec<String> = Vec::new();
    let mut seen_segs: BTreeSet<String> = BTreeSet::new();
    for u in [Some(ours), Some(theirs), base].into_iter().flatten() {
        for s in &u.segments {
            if seen_segs.insert(s.id.clone()) {
                seg_order.push(s.id.clone());
            }
        }
    }

    let base_segs: BTreeMap<&str, &Segment> = base
        .map(|u| u.segments.iter().map(|s| (s.id.as_str(), s)).collect())
        .unwrap_or_default();
    let ours_segs: BTreeMap<&str, &Segment> =
        ours.segments.iter().map(|s| (s.id.as_str(), s)).collect();
    let theirs_segs: BTreeMap<&str, &Segment> =
        theirs.segments.iter().map(|s| (s.id.as_str(), s)).collect();

    let mut merged_segments = Vec::new();
    let key = ours.key.clone().or_else(|| theirs.key.clone());

    for sid in &seg_order {
        let bs = base_segs.get(sid.as_str()).copied();
        let os = ours_segs.get(sid.as_str()).copied();
        let ts = theirs_segs.get(sid.as_str()).copied();

        match (bs, os, ts) {
            (None, Some(o), None) => {
                stats.added_ours += 1;
                stats.total_segments += 1;
                merged_segments.push(o.clone());
            }
            (None, None, Some(t)) => {
                stats.added_theirs += 1;
                stats.total_segments += 1;
                merged_segments.push(t.clone());
            }
            (Some(_), None, None) => {
                stats.removed_ours += 1;
            }
            (Some(b), None, Some(t)) => {
                if b == t {
                    stats.removed_ours += 1;
                } else {
                    let msg = format!(
                        "segment '{}' deleted in '{}' but modified in '{}'",
                        sid, options.ours_label, options.theirs_label
                    );
                    conflicts.push(MergeConflict {
                        file_id: file_id.to_string(),
                        unit_id: ours.id.clone(),
                        segment_id: sid.clone(),
                        key: key.clone(),
                        kind: MergeConflictKind::ModifyDeleteConflict,
                        strategy_applied: options.strategy,
                        resolved: matches!(
                            options.strategy,
                            MergeStrategy::PreferOurs | MergeStrategy::PreferTheirs
                        ),
                        base_source: Some(b.source.clone()),
                        ours_source: None,
                        theirs_source: Some(t.source.clone()),
                        base_target: b.target.clone(),
                        ours_target: None,
                        theirs_target: t.target.clone(),
                        message: msg.clone(),
                    });
                    if options.strategy != MergeStrategy::PreferOurs {
                        let mut seg = t.clone();
                        if options.strategy == MergeStrategy::MarkNeedsReview {
                            seg.state = SegmentState::NeedsReview;
                            seg.approved = false;
                            stats.needs_review_count += 1;
                            seg.notes.push(make_conflict_note(&msg));
                        }
                        stats.total_segments += 1;
                        merged_segments.push(seg);
                    } else {
                        stats.removed_ours += 1;
                    }
                }
            }
            (Some(b), Some(o), None) => {
                if b == o {
                    stats.removed_theirs += 1;
                } else {
                    let msg = format!(
                        "segment '{}' modified in '{}' but deleted in '{}'",
                        sid, options.ours_label, options.theirs_label
                    );
                    conflicts.push(MergeConflict {
                        file_id: file_id.to_string(),
                        unit_id: ours.id.clone(),
                        segment_id: sid.clone(),
                        key: key.clone(),
                        kind: MergeConflictKind::ModifyDeleteConflict,
                        strategy_applied: options.strategy,
                        resolved: matches!(
                            options.strategy,
                            MergeStrategy::PreferOurs | MergeStrategy::PreferTheirs
                        ),
                        base_source: Some(b.source.clone()),
                        ours_source: Some(o.source.clone()),
                        theirs_source: None,
                        base_target: b.target.clone(),
                        ours_target: o.target.clone(),
                        theirs_target: None,
                        message: msg.clone(),
                    });
                    if options.strategy != MergeStrategy::PreferTheirs {
                        let mut seg = o.clone();
                        if options.strategy == MergeStrategy::MarkNeedsReview {
                            seg.state = SegmentState::NeedsReview;
                            seg.approved = false;
                            stats.needs_review_count += 1;
                            seg.notes.push(make_conflict_note(&msg));
                        }
                        stats.total_segments += 1;
                        merged_segments.push(seg);
                    } else {
                        stats.removed_theirs += 1;
                    }
                }
            }
            (b_opt, Some(o), Some(t)) => {
                let seg = merge_segment(
                    file_id,
                    &ours.id,
                    key.as_deref(),
                    b_opt,
                    o,
                    t,
                    options,
                    conflicts,
                    stats,
                );
                stats.total_segments += 1;
                merged_segments.push(seg);
            }
            (None, None, None) => {}
        }
    }

    let empty_notes: Vec<Note> = Vec::new();
    let merged_notes = if options.merge_notes {
        merge_note_lists(
            base.map(|u| u.notes.as_slice()).unwrap_or(&empty_notes),
            &ours.notes,
            &theirs.notes,
        )
    } else {
        ours.notes.clone()
    };

    let empty_meta = BTreeMap::new();
    let merged_meta = if options.merge_metadata {
        merge_btree_maps(
            base.map(|u| &u.metadata).unwrap_or(&empty_meta),
            &ours.metadata,
            &theirs.metadata,
        )
    } else {
        ours.metadata.clone()
    };

    TranslationUnit {
        id: ours.id.clone(),
        key,
        context: ours.context.clone().or_else(|| theirs.context.clone()),
        segments: merged_segments,
        notes: merged_notes,
        plurals: ours.plurals.clone().or_else(|| theirs.plurals.clone()),
        max_length: ours.max_length.or(theirs.max_length),
        max_width_px: ours.max_width_px.or(theirs.max_width_px),
        translate: ours.translate && theirs.translate,
        metadata: merged_meta,
    }
}

#[allow(clippy::too_many_arguments)]
fn merge_segment(
    file_id: &str,
    unit_id: &str,
    key: Option<&str>,
    base: Option<&Segment>,
    ours: &Segment,
    theirs: &Segment,
    options: &MergeOptions,
    conflicts: &mut Vec<MergeConflict>,
    stats: &mut MergeStats,
) -> Segment {
    // Identical in both branches -> clean fast-path.
    if ours == theirs {
        if base == Some(ours) {
            stats.unchanged += 1;
        } else {
            stats.auto_merged += 1;
        }
        return ours.clone();
    }

    // Only theirs changed relative to base.
    if let Some(b) = base
        && b == ours
    {
        if options.preserve_locked && b.locked && theirs.target != b.target {
            let msg = format!(
                "segment '{}' is locked in '{}' but target was modified in '{}'",
                ours.id, options.ours_label, options.theirs_label
            );
            conflicts.push(MergeConflict {
                file_id: file_id.to_string(),
                unit_id: unit_id.to_string(),
                segment_id: ours.id.clone(),
                key: key.map(ToString::to_string),
                kind: MergeConflictKind::LockedSegmentConflict,
                strategy_applied: options.strategy,
                resolved: true,
                base_source: Some(b.source.clone()),
                ours_source: Some(ours.source.clone()),
                theirs_source: Some(theirs.source.clone()),
                base_target: b.target.clone(),
                ours_target: ours.target.clone(),
                theirs_target: theirs.target.clone(),
                message: msg,
            });
            return ours.clone();
        }
        stats.fast_forward_theirs += 1;
        return theirs.clone();
    }

    // Only ours changed relative to base.
    if let Some(b) = base
        && b == theirs
    {
        stats.fast_forward_ours += 1;
        return ours.clone();
    }

    // Both branches diverged from base (or both added the same segment ID differently).
    let base_src = base.map(|b| &b.source);
    let base_trg = base.and_then(|b| b.target.as_ref());

    let ours_src_changed = base_src != Some(&ours.source);
    let theirs_src_changed = base_src != Some(&theirs.source);
    let ours_trg_changed = base_trg != ours.target.as_ref();
    let theirs_trg_changed = base_trg != theirs.target.as_ref();

    // Locked protection check.
    if options.preserve_locked && ours.locked && theirs.target != ours.target {
        let msg = format!(
            "segment '{}' is locked in '{}' and modified in '{}'",
            ours.id, options.ours_label, options.theirs_label
        );
        conflicts.push(MergeConflict {
            file_id: file_id.to_string(),
            unit_id: unit_id.to_string(),
            segment_id: ours.id.clone(),
            key: key.map(ToString::to_string),
            kind: MergeConflictKind::LockedSegmentConflict,
            strategy_applied: options.strategy,
            resolved: true,
            base_source: base.map(|b| b.source.clone()),
            ours_source: Some(ours.source.clone()),
            theirs_source: Some(theirs.source.clone()),
            base_target: base.and_then(|b| b.target.clone()),
            ours_target: ours.target.clone(),
            theirs_target: theirs.target.clone(),
            message: msg,
        });
        return ours.clone();
    }

    let mut merged = ours.clone();
    let mut had_conflict = false;
    let mut extra_notes: Vec<Note> = Vec::new();

    // 1. Resolve source field.
    match (ours_src_changed, theirs_src_changed) {
        (false, true) => {
            merged.source = theirs.source.clone();
        }
        (true, false) | (false, false) => {
            merged.source = ours.source.clone();
        }
        (true, true) if ours.source == theirs.source => {
            merged.source = ours.source.clone();
        }
        (true, true) => {
            had_conflict = true;
            let msg = format!(
                "both '{}' and '{}' modified source of segment '{}'",
                options.ours_label, options.theirs_label, ours.id
            );
            conflicts.push(MergeConflict {
                file_id: file_id.to_string(),
                unit_id: unit_id.to_string(),
                segment_id: ours.id.clone(),
                key: key.map(ToString::to_string),
                kind: MergeConflictKind::BothModifiedSource,
                strategy_applied: options.strategy,
                resolved: matches!(
                    options.strategy,
                    MergeStrategy::PreferOurs | MergeStrategy::PreferTheirs
                ),
                base_source: base.map(|b| b.source.clone()),
                ours_source: Some(ours.source.clone()),
                theirs_source: Some(theirs.source.clone()),
                base_target: base.and_then(|b| b.target.clone()),
                ours_target: ours.target.clone(),
                theirs_target: theirs.target.clone(),
                message: msg.clone(),
            });
            match options.strategy {
                MergeStrategy::PreferTheirs => merged.source = theirs.source.clone(),
                MergeStrategy::PreferOurs
                | MergeStrategy::PreferTarget
                | MergeStrategy::PreferSourceUpdate => {
                    merged.source = ours.source.clone();
                }
                MergeStrategy::MarkNeedsReview => {
                    if options.embed_conflict_markers {
                        merged.source = RichText::plain(format_conflict_marker(
                            &options.ours_label,
                            &ours.source.plain_text(),
                            &options.theirs_label,
                            &theirs.source.plain_text(),
                        ));
                    } else {
                        merged.source = ours.source.clone();
                    }
                    extra_notes.push(make_conflict_note(&msg));
                }
            }
        }
    }

    // 2. Check cross-field divergence: one branch edited source while the other edited target!
    let cross_divergence =
        (ours_src_changed && !theirs_src_changed && theirs_trg_changed && !ours_trg_changed)
            || (!ours_src_changed && theirs_src_changed && ours_trg_changed && !theirs_trg_changed);

    if cross_divergence {
        had_conflict = true;
        let updated_target = if theirs_trg_changed {
            theirs.target.clone()
        } else {
            ours.target.clone()
        };
        let msg = format!(
            "source updated on one branch while target updated on the other for segment '{}'",
            ours.id
        );
        conflicts.push(MergeConflict {
            file_id: file_id.to_string(),
            unit_id: unit_id.to_string(),
            segment_id: ours.id.clone(),
            key: key.map(ToString::to_string),
            kind: MergeConflictKind::SourceVsTargetDivergence,
            strategy_applied: options.strategy,
            resolved: options.strategy != MergeStrategy::MarkNeedsReview,
            base_source: base.map(|b| b.source.clone()),
            ours_source: Some(ours.source.clone()),
            theirs_source: Some(theirs.source.clone()),
            base_target: base.and_then(|b| b.target.clone()),
            ours_target: ours.target.clone(),
            theirs_target: theirs.target.clone(),
            message: msg.clone(),
        });

        match options.strategy {
            MergeStrategy::PreferTarget => {
                merged.target = updated_target;
                merged.state = if theirs_trg_changed {
                    theirs.state
                } else {
                    ours.state
                };
                extra_notes.push(make_conflict_note(&format!(
                    "{msg}; preserved updated target per prefer_target"
                )));
            }
            MergeStrategy::PreferSourceUpdate => {
                if let Some(ref prev) = updated_target {
                    extra_notes.push(make_conflict_note(&format!(
                        "{msg}; cleared stale target '{}' per prefer_source_update",
                        prev.plain_text()
                    )));
                }
                merged.target = None;
                merged.state = SegmentState::NeedsTranslation;
                merged.approved = false;
            }
            MergeStrategy::MarkNeedsReview => {
                merged.target = updated_target;
                merged.state = SegmentState::NeedsReview;
                merged.approved = false;
                stats.needs_review_count += 1;
                extra_notes.push(make_conflict_note(&msg));
            }
            MergeStrategy::PreferOurs => {
                merged.source = ours.source.clone();
                merged.target = ours.target.clone();
                merged.state = ours.state;
            }
            MergeStrategy::PreferTheirs => {
                merged.source = theirs.source.clone();
                merged.target = theirs.target.clone();
                merged.state = theirs.state;
            }
        }
    } else {
        // 3. Resolve target field normally.
        match (ours_trg_changed, theirs_trg_changed) {
            (false, true) => {
                merged.target = theirs.target.clone();
                merged.state = theirs.state;
                merged.approved = theirs.approved;
                merged.match_origin = theirs.match_origin;
                merged.match_score = theirs.match_score;
            }
            (true, false) | (false, false) => {
                merged.target = ours.target.clone();
            }
            (true, true) if ours.target == theirs.target => {
                merged.target = ours.target.clone();
            }
            (true, true) => {
                had_conflict = true;
                let msg = format!(
                    "both '{}' and '{}' modified target of segment '{}'",
                    options.ours_label, options.theirs_label, ours.id
                );
                conflicts.push(MergeConflict {
                    file_id: file_id.to_string(),
                    unit_id: unit_id.to_string(),
                    segment_id: ours.id.clone(),
                    key: key.map(ToString::to_string),
                    kind: MergeConflictKind::BothModifiedTarget,
                    strategy_applied: options.strategy,
                    resolved: matches!(
                        options.strategy,
                        MergeStrategy::PreferOurs
                            | MergeStrategy::PreferTheirs
                            | MergeStrategy::PreferTarget
                    ),
                    base_source: base.map(|b| b.source.clone()),
                    ours_source: Some(ours.source.clone()),
                    theirs_source: Some(theirs.source.clone()),
                    base_target: base.and_then(|b| b.target.clone()),
                    ours_target: ours.target.clone(),
                    theirs_target: theirs.target.clone(),
                    message: msg.clone(),
                });

                match options.strategy {
                    MergeStrategy::PreferOurs => {
                        merged.target = ours.target.clone();
                        merged.state = ours.state;
                    }
                    MergeStrategy::PreferTheirs => {
                        merged.target = theirs.target.clone();
                        merged.state = theirs.state;
                    }
                    MergeStrategy::PreferTarget => {
                        // Prefer non-empty target with higher workflow rank (tie-break to ours).
                        let choose_theirs = match (&ours.target, &theirs.target) {
                            (None, Some(_)) => true,
                            (Some(_), None) => false,
                            _ => state_rank(theirs.state) > state_rank(ours.state),
                        };
                        if choose_theirs {
                            merged.target = theirs.target.clone();
                            merged.state = theirs.state;
                            merged.approved = theirs.approved;
                        } else {
                            merged.target = ours.target.clone();
                            merged.state = ours.state;
                            merged.approved = ours.approved;
                        }
                    }
                    MergeStrategy::PreferSourceUpdate => {
                        if ours_src_changed || theirs_src_changed {
                            merged.target = None;
                            merged.state = SegmentState::NeedsTranslation;
                            merged.approved = false;
                        } else {
                            merged.target = ours.target.clone();
                            merged.state = SegmentState::NeedsReview;
                            merged.approved = false;
                            stats.needs_review_count += 1;
                        }
                        extra_notes.push(make_conflict_note(&msg));
                    }
                    MergeStrategy::MarkNeedsReview => {
                        if options.embed_conflict_markers {
                            let ours_s = ours
                                .target
                                .as_ref()
                                .map(RichText::plain_text)
                                .unwrap_or_default();
                            let theirs_s = theirs
                                .target
                                .as_ref()
                                .map(RichText::plain_text)
                                .unwrap_or_default();
                            merged.target = Some(RichText::plain(format_conflict_marker(
                                &options.ours_label,
                                &ours_s,
                                &options.theirs_label,
                                &theirs_s,
                            )));
                        } else {
                            merged.target = ours.target.clone().or_else(|| theirs.target.clone());
                        }
                        merged.state = SegmentState::NeedsReview;
                        merged.approved = false;
                        stats.needs_review_count += 1;
                        extra_notes.push(make_conflict_note(&msg));
                    }
                }
            }
        }
    }

    // 4. If both branches edited state without target/source conflict, pick higher rank or flag.
    if !had_conflict && ours.state != theirs.state {
        let base_state = base.map(|b| b.state);
        if base_state == Some(ours.state) {
            merged.state = theirs.state;
            merged.approved = theirs.approved;
        } else if base_state == Some(theirs.state) {
            merged.state = ours.state;
            merged.approved = ours.approved;
        } else {
            // Both changed state differently.
            if state_rank(theirs.state) > state_rank(ours.state) {
                merged.state = theirs.state;
                merged.approved = theirs.approved;
            } else {
                merged.state = ours.state;
                merged.approved = ours.approved;
            }
        }
    }

    // 5. Merge notes and metadata.
    let empty_notes: Vec<Note> = Vec::new();
    if options.merge_notes {
        merged.notes = merge_note_lists(
            base.map(|b| b.notes.as_slice()).unwrap_or(&empty_notes),
            &ours.notes,
            &theirs.notes,
        );
    }
    merged.notes.extend(extra_notes);

    let empty_meta = BTreeMap::new();
    if options.merge_metadata {
        merged.metadata = merge_btree_maps(
            base.map(|b| &b.metadata).unwrap_or(&empty_meta),
            &ours.metadata,
            &theirs.metadata,
        );
    }

    if !had_conflict {
        stats.auto_merged += 1;
    }

    merged
}

fn make_conflict_note(message: &str) -> Note {
    Note {
        id: None,
        applies_to: Some(NoteTarget::Target),
        category: Some("merge-conflict".to_string()),
        priority: Some(1),
        author: Some("bifolio-sync".to_string()),
        text: message.to_string(),
    }
}

fn merge_note_lists(base: &[Note], ours: &[Note], theirs: &[Note]) -> Vec<Note> {
    let mut out = ours.to_vec();
    for tn in theirs {
        let in_base = base.contains(tn);
        let in_ours = out.contains(tn);
        // Keep notes added by theirs that weren't explicitly deleted by ours.
        if !in_ours && !in_base {
            out.push(tn.clone());
        }
    }
    out
}

fn merge_btree_maps(
    base: &BTreeMap<String, String>,
    ours: &BTreeMap<String, String>,
    theirs: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut keys: BTreeSet<&str> = BTreeSet::new();
    for k in base.keys().chain(ours.keys()).chain(theirs.keys()) {
        keys.insert(k.as_str());
    }
    let mut out = BTreeMap::new();
    for k in keys {
        let b = base.get(k);
        let o = ours.get(k);
        let t = theirs.get(k);
        match (b, o, t) {
            (_, Some(ov), Some(tv)) if ov == tv => {
                out.insert(k.to_string(), ov.clone());
            }
            (bv, Some(ov), tv) if bv == tv => {
                out.insert(k.to_string(), ov.clone());
            }
            (bv, ov, Some(tv)) if bv == ov => {
                out.insert(k.to_string(), tv.clone());
            }
            (_, Some(ov), _) => {
                out.insert(k.to_string(), ov.clone());
            }
            (None, None, Some(tv)) => {
                out.insert(k.to_string(), tv.clone());
            }
            _ => {}
        }
    }
    out
}
