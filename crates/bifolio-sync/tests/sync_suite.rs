//! Comprehensive unit & integration test suite for `bifolio-sync`:
//! - Git-native bilingual diff & 3-way merge
//! - Bilingual review pack (HTML, TSV, CSV) & edited re-importer
//! - Gale-Church + anchor/cognate bilingual corpus sentence aligner
//! - Incumbent migration (SDLXLIFF, MQXLIFF, Lokalise JSON, Crowdin YAML/JSON/XLIFF) + xmllint
//! - Project manifest (`bifolio.toml`) & multi-locale sync planner

use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

use bifolio_core::{
    DiffChangeKind, Document, FileUnit, InlineTag, LocaleId, LqaSeverity, MatchOrigin, Note,
    NoteTarget, PluralCategory, PluralForms, RichText, Segment, SegmentState, SourceFormat,
    SyncDiffer, TagKind, TextPart, TranslationUnit,
};
use bifolio_sync::{
    AlignConfig, AlignmentBead, DefaultSyncDiffer, DiffSide, LqaProfile, MergeConflictKind,
    MergeOptions, MergeStrategy, NoteDiffKind, ReimportOptions, ReviewPackOptions, SyncActionKind,
    TagDiffKind, WordDiffOp, align_parallel_texts, align_sentences, crowdin_pattern_to_bifolio,
    decode_richtext_inline, diff_inline_tags, diff_notes, diff_words, emit_bifolio_toml,
    emit_mqxliff, emit_sdlxliff, encode_richtext_inline, export_csv, export_html_review_pack,
    export_tsv, has_conflict_markers, import_crowdin_bundle, import_lokalise_json, matches_glob,
    merge_three_way, parse_bifolio_toml, parse_crowdin_yml, parse_mqxliff, parse_sdlxliff,
    plan_sync, reimport_csv, reimport_tsv, resolve_target_path, semantic_diff, validate_manifest,
};

// ---------------------------------------------------------------------------
// Test Helpers
// ---------------------------------------------------------------------------

fn loc(tag: &str) -> LocaleId {
    LocaleId::parse(tag).expect("valid locale")
}

fn seg(id: &str, src: &str, trg: Option<&str>, state: SegmentState) -> Segment {
    Segment {
        id: id.to_string(),
        unit_id: None,
        source: RichText::plain(src),
        target: trg.map(RichText::plain),
        state,
        sub_state: None,
        locked: false,
        approved: matches!(
            state,
            SegmentState::Reviewed | SegmentState::Final | SegmentState::SignedOff
        ),
        match_origin: Some(MatchOrigin::Human),
        match_score: None,
        notes: Vec::new(),
        metadata: BTreeMap::new(),
    }
}

fn unit(id: &str, key: Option<&str>, segments: Vec<Segment>) -> TranslationUnit {
    TranslationUnit {
        id: id.to_string(),
        key: key.map(ToString::to_string),
        context: None,
        segments,
        notes: Vec::new(),
        plurals: None,
        max_length: None,
        max_width_px: None,
        translate: true,
        metadata: BTreeMap::new(),
    }
}

fn doc(id: &str, src_loc: &str, trg_loc: Option<&str>, units: Vec<TranslationUnit>) -> Document {
    Document {
        id: id.to_string(),
        source_format: SourceFormat::Xliff21,
        source_locale: loc(src_loc),
        target_locale: trg_loc.map(loc),
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: format!("{id}.xlf"),
            source_locale: Some(loc(src_loc)),
            target_locale: trg_loc.map(loc),
            units,
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: None,
        metadata: BTreeMap::new(),
    }
}

fn rich_with_tag() -> RichText {
    RichText {
        parts: vec![
            TextPart::Text("Click ".to_string()),
            TextPart::Tag(InlineTag {
                id: "1".to_string(),
                kind: TagKind::Open,
                name: Some("b".to_string()),
                original_data: Some("<b>".to_string()),
                equiv_text: Some("[b]".to_string()),
                disp: Some("<b>".to_string()),
                can_copy: true,
                can_delete: false,
                can_reorder: true,
                paired_id: Some("1".to_string()),
                position: Some(0),
            }),
            TextPart::Text("Save".to_string()),
            TextPart::Tag(InlineTag {
                id: "1".to_string(),
                kind: TagKind::Close,
                name: Some("b".to_string()),
                original_data: Some("</b>".to_string()),
                equiv_text: Some("[/b]".to_string()),
                disp: Some("</b>".to_string()),
                can_copy: true,
                can_delete: false,
                can_reorder: true,
                paired_id: Some("1".to_string()),
                position: Some(1),
            }),
            TextPart::Text(" to continue ".to_string()),
            TextPart::Tag(InlineTag {
                id: "2".to_string(),
                kind: TagKind::Placeholder,
                name: Some("ph".to_string()),
                original_data: Some("{user}".to_string()),
                equiv_text: Some("USER".to_string()),
                disp: Some("{user}".to_string()),
                can_copy: true,
                can_delete: false,
                can_reorder: true,
                paired_id: None,
                position: Some(2),
            }),
        ],
    }
}

fn assert_xmllint_valid(xml_bytes: &[u8]) {
    let mut child = Command::new("xmllint")
        .arg("--noout")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn xmllint");
    {
        let stdin = child.stdin.as_mut().expect("xmllint stdin");
        stdin.write_all(xml_bytes).expect("write xml to xmllint");
    }
    let out = child.wait_with_output().expect("wait xmllint");
    assert!(
        out.status.success(),
        "xmllint failed:\nstderr: {}\nxml:\n{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(xml_bytes)
    );
}

// ===========================================================================
// 1. Git-Native Bilingual Diff & 3-Way Merge Tests
// ===========================================================================

#[test]
fn test_default_sync_differ_trait_conformance() {
    let base = doc(
        "app",
        "en-US",
        Some("de-DE"),
        vec![
            unit(
                "u1",
                Some("btn.save"),
                vec![seg(
                    "s1",
                    "Save",
                    Some("Speichern"),
                    SegmentState::Translated,
                )],
            ),
            unit(
                "u2",
                Some("btn.old"),
                vec![seg(
                    "s1",
                    "Old button",
                    Some("Alt"),
                    SegmentState::Translated,
                )],
            ),
        ],
    );
    let head = doc(
        "app",
        "en-US",
        Some("de-DE"),
        vec![
            unit(
                "u1",
                Some("btn.save"),
                vec![seg(
                    "s1",
                    "Save changes",
                    Some("Änderungen speichern"),
                    SegmentState::Reviewed,
                )],
            ),
            unit(
                "u3",
                Some("btn.cancel"),
                vec![seg(
                    "s1",
                    "Cancel",
                    Some("Abbrechen"),
                    SegmentState::Translated,
                )],
            ),
        ],
    );

    let differ = DefaultSyncDiffer;
    let diff = differ.diff(&base, &head, "main", "feat/ui").unwrap();
    assert_eq!(diff.base_ref, "main");
    assert_eq!(diff.head_ref, "feat/ui");
    assert_eq!(diff.added_count, 1);
    assert_eq!(diff.removed_count, 1);
    assert_eq!(diff.modified_source_count, 1);
    assert_eq!(diff.modified_target_count, 1);
    assert!(diff.words_changed >= 4);
    assert_eq!(diff.entries.len(), 3);
}

#[test]
fn test_semantic_diff_word_delta_and_lcs_spans() {
    let spans = diff_words(
        "Open project settings now",
        "Open workspace settings immediately",
    );
    assert!(
        spans
            .iter()
            .any(|s| s.op == WordDiffOp::Delete && s.text.contains("project"))
    );
    assert!(
        spans
            .iter()
            .any(|s| s.op == WordDiffOp::Insert && s.text.contains("workspace"))
    );
    assert!(
        spans
            .iter()
            .any(|s| s.op == WordDiffOp::Equal && s.text.contains("settings"))
    );

    let base = doc(
        "guide",
        "en-US",
        Some("fr-FR"),
        vec![unit(
            "u1",
            Some("intro"),
            vec![seg(
                "s1",
                "Open project settings",
                Some("Ouvrir les paramètres"),
                SegmentState::Translated,
            )],
        )],
    );
    let head = doc(
        "guide",
        "en-US",
        Some("fr-FR"),
        vec![unit(
            "u1",
            Some("intro"),
            vec![seg(
                "s1",
                "Open workspace project settings quickly",
                Some("Ouvrir rapidement les paramètres du projet"),
                SegmentState::Reviewed,
            )],
        )],
    );

    let sd = semantic_diff(&base, &head, "v1", "v2").unwrap();
    assert_eq!(sd.entries.len(), 1);
    assert_eq!(sd.entries[0].change, DiffChangeKind::ModifiedBoth);
    assert_eq!(sd.word_delta.source_words_added, 2);
    assert_eq!(sd.word_delta.source_words_removed, 0);
    assert_eq!(sd.word_delta.source_words_net, 2);
    assert_eq!(sd.modified_state_count, 1);

    let md = sd.render_pr_markdown();
    assert!(md.contains("Bilingual Diff (`v1` → `v2`)"));
    assert!(md.contains("ModifiedBoth"));
    assert!(md.contains("workspace"));
}

#[test]
fn test_semantic_diff_inline_tags_and_notes() {
    let old_rt = rich_with_tag();
    let mut new_rt = rich_with_tag();
    // Modify equiv_text of tag "2" and add a new placeholder tag "3".
    if let TextPart::Tag(ref mut t) = new_rt.parts[5] {
        t.equiv_text = Some("ACCOUNT_NAME".to_string());
    }
    new_rt.parts.push(TextPart::Tag(InlineTag {
        id: "3".to_string(),
        kind: TagKind::Placeholder,
        name: Some("br".to_string()),
        original_data: Some("<br/>".to_string()),
        equiv_text: None,
        disp: None,
        can_copy: true,
        can_delete: true,
        can_reorder: true,
        paired_id: None,
        position: Some(3),
    }));

    let tdiffs = diff_inline_tags(DiffSide::Source, &old_rt, &new_rt);
    assert!(tdiffs.iter().any(|d| d.tag_id == "2"
        && d.kind == TagDiffKind::ModifiedAttributes
        && d.changed_fields.contains(&"equiv_text".to_string())));
    assert!(
        tdiffs
            .iter()
            .any(|d| d.tag_id == "3" && d.kind == TagDiffKind::Added)
    );

    let old_notes = vec![
        Note {
            id: Some("n1".to_string()),
            applies_to: Some(NoteTarget::Target),
            category: Some("review".to_string()),
            priority: Some(2),
            author: Some("alice".to_string()),
            text: "Original note".to_string(),
        },
        Note {
            id: Some("n2".to_string()),
            applies_to: None,
            category: None,
            priority: None,
            author: Some("bob".to_string()),
            text: "Removed note".to_string(),
        },
    ];
    let new_notes = vec![
        Note {
            id: Some("n1".to_string()),
            applies_to: Some(NoteTarget::Target),
            category: Some("review".to_string()),
            priority: Some(1),
            author: Some("alice".to_string()),
            text: "Updated note".to_string(),
        },
        Note {
            id: Some("n3".to_string()),
            applies_to: Some(NoteTarget::Source),
            category: Some("context".to_string()),
            priority: None,
            author: Some("carol".to_string()),
            text: "Added note".to_string(),
        },
    ];
    let ndiffs = diff_notes(&old_notes, &new_notes);
    assert!(ndiffs.iter().any(|d| d.kind == NoteDiffKind::Modified));
    assert!(ndiffs.iter().any(|d| d.kind == NoteDiffKind::Added));
    assert!(ndiffs.iter().any(|d| d.kind == NoteDiffKind::Removed));
}

#[test]
fn test_three_way_merge_clean_disjoint_changes() {
    let base = doc(
        "app",
        "en",
        Some("de"),
        vec![
            unit(
                "u1",
                Some("k1"),
                vec![seg("s1", "Home", Some("Start"), SegmentState::Translated)],
            ),
            unit(
                "u2",
                Some("k2"),
                vec![seg(
                    "s1",
                    "Settings",
                    Some("Einstellungen"),
                    SegmentState::Translated,
                )],
            ),
        ],
    );
    let mut ours = base.clone();
    ours.files[0].units[0].segments[0].target = Some(RichText::plain("Startseite"));
    ours.files[0].units[0].segments[0].state = SegmentState::Reviewed;

    let mut theirs = base.clone();
    theirs.files[0].units[1].segments[0].target = Some(RichText::plain("Optionen"));
    theirs.files[0].units.push(unit(
        "u3",
        Some("k3"),
        vec![seg(
            "s1",
            "Logout",
            Some("Abmelden"),
            SegmentState::Translated,
        )],
    ));

    let res = merge_three_way(&base, &ours, &theirs, &MergeOptions::default()).unwrap();
    assert!(res.is_clean());
    assert_eq!(res.stats.fast_forward_ours, 1);
    assert_eq!(res.stats.fast_forward_theirs, 1);
    assert_eq!(res.stats.added_theirs, 1);
    assert_eq!(res.merged.total_segments(), 3);
    assert_eq!(
        res.merged.files[0].units[0].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "Startseite"
    );
    assert_eq!(
        res.merged.files[0].units[1].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "Optionen"
    );
}

#[test]
fn test_three_way_merge_source_vs_target_divergence_strategies() {
    let base = doc(
        "app",
        "en",
        Some("fr"),
        vec![unit(
            "u1",
            Some("welcome"),
            vec![seg(
                "s1",
                "Welcome",
                Some("Bienvenue"),
                SegmentState::Translated,
            )],
        )],
    );
    // Ours updates source string; Theirs improves target translation.
    let mut ours = base.clone();
    ours.files[0].units[0].segments[0].source = RichText::plain("Welcome back!");

    let mut theirs = base.clone();
    theirs.files[0].units[0].segments[0].target = Some(RichText::plain("Bienvenue chez vous"));
    theirs.files[0].units[0].segments[0].state = SegmentState::Reviewed;

    // 1. PreferTarget: keeps updated source AND preserves updated target.
    let r_trg = merge_three_way(
        &base,
        &ours,
        &theirs,
        &MergeOptions {
            strategy: MergeStrategy::PreferTarget,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(r_trg.conflicts.len(), 1);
    assert_eq!(
        r_trg.conflicts[0].kind,
        MergeConflictKind::SourceVsTargetDivergence
    );
    let s = &r_trg.merged.files[0].units[0].segments[0];
    assert_eq!(s.source.plain_text(), "Welcome back!");
    assert_eq!(
        s.target.as_ref().unwrap().plain_text(),
        "Bienvenue chez vous"
    );

    // 2. PreferSourceUpdate: adopts new source and clears stale target to NeedsTranslation.
    let r_src = merge_three_way(
        &base,
        &ours,
        &theirs,
        &MergeOptions {
            strategy: MergeStrategy::PreferSourceUpdate,
            ..Default::default()
        },
    )
    .unwrap();
    let s2 = &r_src.merged.files[0].units[0].segments[0];
    assert_eq!(s2.source.plain_text(), "Welcome back!");
    assert!(s2.target.is_none());
    assert_eq!(s2.state, SegmentState::NeedsTranslation);
    assert!(!s2.notes.is_empty());

    // 3. MarkNeedsReview: keeps both and flags NeedsReview + approved=false.
    let r_rev = merge_three_way(
        &base,
        &ours,
        &theirs,
        &MergeOptions {
            strategy: MergeStrategy::MarkNeedsReview,
            ..Default::default()
        },
    )
    .unwrap();
    let s3 = &r_rev.merged.files[0].units[0].segments[0];
    assert_eq!(s3.source.plain_text(), "Welcome back!");
    assert_eq!(
        s3.target.as_ref().unwrap().plain_text(),
        "Bienvenue chez vous"
    );
    assert_eq!(s3.state, SegmentState::NeedsReview);
    assert!(!s3.approved);
    assert_eq!(r_rev.stats.needs_review_count, 1);
}

#[test]
fn test_three_way_merge_both_modified_target_conflict_markers() {
    let base = doc(
        "app",
        "en",
        Some("es"),
        vec![unit(
            "u1",
            Some("submit"),
            vec![seg(
                "s1",
                "Submit",
                Some("Enviar"),
                SegmentState::Translated,
            )],
        )],
    );
    let mut ours = base.clone();
    ours.files[0].units[0].segments[0].target = Some(RichText::plain("Confirmar"));

    let mut theirs = base.clone();
    theirs.files[0].units[0].segments[0].target = Some(RichText::plain("Mandar"));
    theirs.files[0].units[0].segments[0].state = SegmentState::Reviewed;

    // MarkNeedsReview with conflict markers
    let res = merge_three_way(
        &base,
        &ours,
        &theirs,
        &MergeOptions {
            strategy: MergeStrategy::MarkNeedsReview,
            ours_label: "HEAD".to_string(),
            theirs_label: "translator-branch".to_string(),
            embed_conflict_markers: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(res.conflicts.len(), 1);
    assert_eq!(res.conflicts[0].kind, MergeConflictKind::BothModifiedTarget);
    let trg_text = res.merged.files[0].units[0].segments[0]
        .target
        .as_ref()
        .unwrap()
        .plain_text();
    assert!(has_conflict_markers(&trg_text));
    assert!(
        trg_text.contains("<<<<<<< HEAD\nConfirmar\n=======\nMandar\n>>>>>>> translator-branch")
    );

    // PreferTarget selects higher workflow state (`theirs` Reviewed > `ours` Translated)
    let res_pt = merge_three_way(
        &base,
        &ours,
        &theirs,
        &MergeOptions {
            strategy: MergeStrategy::PreferTarget,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        res_pt.merged.files[0].units[0].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "Mandar"
    );
}

#[test]
fn test_three_way_merge_locked_segment_and_modify_delete() {
    let mut locked_seg = seg("s1", "Brand Name", Some("Bifolio"), SegmentState::SignedOff);
    locked_seg.locked = true;
    let base = doc(
        "app",
        "en",
        Some("de"),
        vec![
            unit("u1", Some("brand"), vec![locked_seg]),
            unit(
                "u2",
                Some("legacy"),
                vec![seg("s1", "Legacy", Some("Alt"), SegmentState::Translated)],
            ),
        ],
    );

    let mut ours = base.clone();
    // Delete u2 in ours
    ours.files[0].units.remove(1);

    let mut theirs = base.clone();
    // Attempt to modify locked u1 and modify u2 in theirs
    theirs.files[0].units[0].segments[0].target = Some(RichText::plain("Bifolio GmbH"));
    theirs.files[0].units[1].segments[0].target = Some(RichText::plain("Veraltet"));

    let res = merge_three_way(&base, &ours, &theirs, &MergeOptions::default()).unwrap();
    assert_eq!(res.conflicts.len(), 2);
    assert!(
        res.conflicts
            .iter()
            .any(|c| c.kind == MergeConflictKind::LockedSegmentConflict)
    );
    assert!(
        res.conflicts
            .iter()
            .any(|c| c.kind == MergeConflictKind::ModifyDeleteConflict)
    );
    // Locked segment stays protected as "Bifolio".
    assert_eq!(
        res.merged.files[0].units[0].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "Bifolio"
    );
    // Modified unit survives under MarkNeedsReview with NeedsReview state.
    assert_eq!(res.merged.files[0].units.len(), 2);
    assert_eq!(
        res.merged.files[0].units[1].segments[0].state,
        SegmentState::NeedsReview
    );
}

// ===========================================================================
// 2. Bilingual Review Pack Generator & Re-Importer Tests
// ===========================================================================

#[test]
fn test_html_review_pack_diff_highlighted_rtl_and_xss_safe() {
    let base = doc(
        "web",
        "en-US",
        Some("ar-SA"),
        vec![unit(
            "u1",
            Some("hero.title"),
            vec![seg(
                "s1",
                "Welcome <script>alert(1)</script>",
                Some("مرحبا"),
                SegmentState::Translated,
            )],
        )],
    );
    let mut head = base.clone();
    head.files[0].units[0].segments[0].source =
        RichText::plain("Welcome <script>alert(1)</script> back");
    head.files[0].units[0].segments[0].target = Some(RichText::plain("مرحبا بعودتك"));
    head.files[0].units[0].segments[0].match_score = Some(95);

    let sd = semantic_diff(&base, &head, "HEAD~1", "HEAD").unwrap();
    let html = export_html_review_pack(
        &head,
        Some(&sd),
        &ReviewPackOptions {
            title: "Arabic Release Review".to_string(),
            reviewer_name: Some("Layla".to_string()),
            ..Default::default()
        },
    );

    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("@media print"));
    assert!(html.contains("dir=\"rtl\""));
    assert!(html.contains("class=\"diff-ins\""));
    assert!(html.contains("MODIFIED BOTH"));
    assert!(html.contains("95%"));
    // XSS payload must be escaped, never raw `<script>alert(1)</script>`
    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
}

#[test]
fn test_tsv_review_pack_export_and_reimport_updates_target_and_reviewed_state() {
    let mut s1 = Segment {
        id: "s1".to_string(),
        unit_id: Some("u1".to_string()),
        source: rich_with_tag(),
        target: Some(RichText {
            parts: vec![
                TextPart::Text("Klicken Sie auf ".to_string()),
                rich_with_tag().parts[1].clone(),
                TextPart::Text("Speichern".to_string()),
                rich_with_tag().parts[3].clone(),
                TextPart::Text(" ".to_string()),
                rich_with_tag().parts[5].clone(),
            ],
        }),
        state: SegmentState::Translated,
        sub_state: None,
        locked: false,
        approved: false,
        match_origin: Some(MatchOrigin::Tm),
        match_score: Some(88),
        notes: Vec::new(),
        metadata: BTreeMap::new(),
    };
    let mut s2 = seg(
        "s2",
        "Locked legal text",
        Some("Rechtstext"),
        SegmentState::SignedOff,
    );
    s2.locked = true;
    let d = doc(
        "ui",
        "en-US",
        Some("de-DE"),
        vec![unit("u1", Some("cta.save"), vec![s1.clone(), s2])],
    );

    let tsv = export_tsv(&d, &ReviewPackOptions::default());
    assert!(tsv.contains("[[bfl:open:1:b]]"));
    assert!(tsv.contains("[[bfl:close:1:b]]"));
    assert!(tsv.contains("[[bfl:ph:2:ph]]"));

    // Simulate reviewer editing row 1 (`reviewer_target` + `reviewer_comment`) and attempting to edit locked row 2.
    let mut lines: Vec<String> = tsv.lines().map(ToString::to_string).collect();
    let mut cols1: Vec<String> = lines[1].split('\t').map(ToString::to_string).collect();
    cols1[12] = "Auf [[bfl:open:1:b]]Sichern[[bfl:close:1:b]] klicken [[bfl:ph:2:ph]]".to_string();
    cols1[13] = "Improved idiomatic phrasing".to_string();
    lines[1] = cols1.join("\t");

    let mut cols2: Vec<String> = lines[2].split('\t').map(ToString::to_string).collect();
    cols2[12] = "Attempted overwrite".to_string();
    lines[2] = cols2.join("\t");

    let edited_tsv = lines.join("\n");
    let report = reimport_tsv(&d, &edited_tsv, &ReimportOptions::default()).unwrap();

    assert_eq!(report.updated_segments, 1);
    assert_eq!(report.reviewed_segments, 1);
    assert_eq!(report.comments_added, 1);
    assert_eq!(report.skipped_locked, 1);

    let updated = &report.document.files[0].units[0].segments[0];
    assert_eq!(updated.state, SegmentState::Reviewed);
    assert!(updated.approved);
    let trg = updated.target.as_ref().unwrap();
    assert_eq!(trg.plain_text(), "Auf Sichern klicken ");
    // Verify inline tags were reconstructed losslessly with original_data & can_delete intact!
    let tags = trg.tags();
    assert_eq!(tags.len(), 3);
    assert_eq!(tags[0].original_data.as_deref(), Some("<b>"));
    assert!(!tags[0].can_delete);
    assert_eq!(tags[2].original_data.as_deref(), Some("{user}"));
    assert_eq!(updated.notes.len(), 1);
    assert_eq!(updated.notes[0].text, "Improved idiomatic phrasing");

    // Verify locked segment remained unchanged.
    s1.locked = false; // silence unused mut check
    let locked_after = &report.document.files[0].units[0].segments[1];
    assert_eq!(
        locked_after.target.as_ref().unwrap().plain_text(),
        "Rechtstext"
    );
}

#[test]
fn test_csv_review_pack_rfc4180_multiline_quotes_and_status_overrides() {
    let d = doc(
        "faq",
        "en",
        Some("fr"),
        vec![
            unit(
                "u1",
                Some("faq.q1"),
                vec![seg(
                    "s1",
                    "Line 1, \"quoted\"\nLine 2",
                    Some("Ligne 1, \"citée\"\nLigne 2"),
                    SegmentState::Translated,
                )],
            ),
            unit(
                "u2",
                Some("faq.q2"),
                vec![seg(
                    "s1",
                    "Check literal [[bfl:marker]]",
                    Some("Vérifier [[bfl:marker]]"),
                    SegmentState::Translated,
                )],
            ),
        ],
    );

    let csv = export_csv(&d, &ReviewPackOptions::default());
    // Round-trip literal `[[bfl:` escaping via encode/decode directly too
    let lit_rt = RichText::plain("Keep [[bfl:literal]] intact");
    let enc = encode_richtext_inline(&lit_rt);
    let dec = decode_richtext_inline(&enc, &[]);
    assert_eq!(dec.plain_text(), "Keep [[bfl:literal]] intact");

    // Append reviewer edit on both rows (`rejected` -> NeedsReview)
    let edited_csv = csv.replace(
        ",translated,false,false,,human,,,,",
        ",translated,false,false,,human,,Needs legal check,rejected,",
    );
    let rep = reimport_csv(&d, &edited_csv, &ReimportOptions::default()).unwrap();
    assert_eq!(rep.updated_segments, 2);
    assert_eq!(
        rep.document.files[0].units[0].segments[0].state,
        SegmentState::NeedsReview
    );
    assert!(!rep.document.files[0].units[0].segments[0].approved);
    assert_eq!(
        rep.document.files[0].units[0].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "Ligne 1, \"citée\"\nLigne 2"
    );
}

// ===========================================================================
// 3. Gale-Church + Anchor/Cognate Bilingual Corpus Sentence Aligner Tests
// ===========================================================================

#[test]
fn test_gale_church_en_fr_parallel_corpus_accuracy() {
    let en = [
        "Bifolio 2026 is a high-performance localization engine for modern software teams.",
        "It parses XLIFF 2.1, Gettext PO, Android XML, and Apple Strings losslessly.",
        "Translation memory lookups complete in under 2 milliseconds on SQLite.",
        "Every project supports 45 locales including French, German, and Japanese.",
        "Automated LQA checks verify ICU placeholders such as {count} and %s.",
        "Reviewers can export bilingual review packs in HTML, TSV, and CSV formats.",
        "Git-native bilingual diffs highlight exact source and target word changes.",
        "Do you want to migrate existing projects from Trados or memoQ?",
        "Our migration toolkit preserves confirmation levels, comments, and locked segments.",
        "Contact support@bifolio.io for enterprise site licensing details.",
    ];
    let fr = [
        "Bifolio 2026 est un moteur de localisation haute performance pour les équipes logicielles modernes.",
        "Il analyse XLIFF 2.1, Gettext PO, Android XML et Apple Strings sans perte.",
        "Les recherches dans la mémoire de traduction se terminent en moins de 2 millisecondes sur SQLite.",
        "Chaque projet prend en charge 45 langues, dont le français, l'allemand et le japonais.",
        "Les contrôles LQA automatisés vérifient les espaces réservés ICU tels que {count} et %s.",
        "Les réviseurs peuvent exporter des packs de révision bilingues aux formats HTML, TSV et CSV.",
        "Les diffs bilingues natifs Git mettent en évidence les modifications exactes des mots source et cible.",
        "Voulez-vous migrer des projets existants depuis Trados ou memoQ ?",
        "Notre boîte à outils de migration préserve les niveaux de confirmation, les commentaires et les segments verrouillés.",
        "Contactez support@bifolio.io pour obtenir des informations sur les licences d'entreprise.",
    ];

    let res = align_sentences(&en, &fr, &loc("en"), &loc("fr"), &AlignConfig::default()).unwrap();
    assert_eq!(res.pairs.len(), 10);
    assert_eq!(res.bead_counts.one_to_one, 10);
    for (idx, pair) in res.pairs.iter().enumerate() {
        assert_eq!(pair.source_indices, vec![idx]);
        assert_eq!(pair.target_indices, vec![idx]);
        assert!(
            pair.confidence > 0.65,
            "low confidence on pair {idx}: {}",
            pair.confidence
        );
    }
    assert_eq!(res.tm_units.len(), 10);
    // Verify ICE context chaining on emitted TM units.
    assert!(res.tm_units[0].prev_context.is_none());
    assert_eq!(res.tm_units[1].prev_context.as_deref(), Some(en[0]));
    assert_eq!(res.tm_units[1].next_context.as_deref(), Some(en[2]));
    assert!(res.tm_units[9].next_context.is_none());
}

#[test]
fn test_gale_church_en_de_with_one_to_two_and_two_to_one_beads() {
    // Source sentence 1 splits into 2 German sentences (1:2); source sentences 3+4 merge into 1 German sentence (2:1).
    let en = [
        "Configure the SQLite database connection before starting the server.",
        "The server loads the translation memory into RAM, and it automatically builds an inverted index for fast fuzzy matching across 50000 segments.",
        "Check the LQA report for critical errors.",
        "Fix all missing placeholders.",
        "Export the final XLIFF 2.1 package for release 4.2.",
    ];
    let de = [
        "Konfigurieren Sie die SQLite-Datenbankverbindung vor dem Starten des Servers.",
        "Der Server lädt das Translation Memory in den Arbeitsspeicher.",
        "Anschließend erstellt er automatisch einen invertierten Index für schnelles Fuzzy-Matching über 50000 Segmente.",
        "Überprüfen Sie den LQA-Bericht auf kritische Fehler und korrigieren Sie alle fehlenden Platzhalter.",
        "Exportieren Sie das endgültige XLIFF 2.1-Paket für Version 4.2.",
    ];

    let res = align_sentences(&en, &de, &loc("en"), &loc("de"), &AlignConfig::default()).unwrap();

    // Expect exact bead sequence: 1:1, 1:2, 2:1, 1:1
    let beads: Vec<AlignmentBead> = res.pairs.iter().map(|p| p.bead).collect();
    assert_eq!(
        beads,
        vec![
            AlignmentBead::OneToOne,
            AlignmentBead::OneToTwo,
            AlignmentBead::TwoToOne,
            AlignmentBead::OneToOne,
        ],
        "unexpected alignment beads: {:#?}",
        res.pairs
    );
    assert_eq!(res.tm_units.len(), 4);
    assert!(
        res.pairs[1]
            .matched_anchors
            .iter()
            .any(|a| a == "num:50000")
    );
    assert!(res.pairs[3].matched_anchors.iter().any(|a| a == "num:4.2"));
}

#[test]
fn test_gale_church_parallel_text_splitting_and_anchors() {
    let en_text = "Dr. Smith opened version 3.14 of Bifolio. He verified 100% of segments! Did the API respond?";
    let fr_text = "Dr. Smith a ouvert la version 3.14 de Bifolio. Il a vérifié 100% des segments ! L'API a-t-elle répondu ?";

    let mut cfg = AlignConfig::default();
    cfg.anchor_pairs
        .push(("segments".to_string(), "segments".to_string()));
    cfg.domain = Some("docs".to_string());
    cfg.project = Some("handbook".to_string());

    let res = align_parallel_texts(en_text, fr_text, &loc("en"), &loc("fr"), &cfg).unwrap();
    assert_eq!(res.pairs.len(), 3);
    assert_eq!(res.tm_units.len(), 3);
    assert_eq!(res.tm_units[0].domain.as_deref(), Some("docs"));
    assert_eq!(res.tm_units[0].project.as_deref(), Some("handbook"));
    assert!(res.pairs[0].matched_anchors.iter().any(|a| a == "num:3.14"));
    assert!(res.pairs[1].matched_anchors.iter().any(|a| a == "num:100"));
    assert!(res.pairs[2].matched_anchors.iter().any(|a| a == "acr:API"));
}

#[test]
fn test_gale_church_insertion_omission_and_confidence_filter() {
    let en = [
        "First sentence about project 101.",
        "Second sentence about project 202.",
        "Third sentence about project 303.",
    ];
    let fr = [
        "Première phrase sur le projet 101.",
        "Note éditoriale ajoutée uniquement en français sans équivalent source.",
        "Deuxième phrase sur le projet 202.",
        "Troisième phrase sur le projet 303.",
    ];

    let res = align_sentences(&en, &fr, &loc("en"), &loc("fr"), &AlignConfig::default()).unwrap();
    assert!(res.bead_counts.zero_to_one >= 1 || res.bead_counts.one_to_two >= 1);
    // 0:1 insertions must never pollute `tm_units`.
    for tu in &res.tm_units {
        assert!(!tu.source.is_empty());
        assert!(!tu.target.is_empty());
    }
    assert!(
        res.pairs
            .iter()
            .any(|p| p.source_text.contains("101") && p.target_text.contains("101"))
    );
    assert!(
        res.pairs
            .iter()
            .any(|p| p.source_text.contains("303") && p.target_text.contains("303"))
    );
}

// ===========================================================================
// 4. Incumbent Migration Importers & Round-Trip Exporters Tests
// ===========================================================================

const FULL_SDLXLIFF_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2"
       xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0"
       version="1.2" sdl:version="1.0">
  <doc-info xmlns="http://sdl.com/FileTypes/SdlXliff/1.0">
    <cmt-defs>
      <cmt id="c-1">
        <Comments>
          <Comment user="alice" date="2026-03-10T14:22:00Z" severity="High" version="1.0">Verify legal terminology</Comment>
        </Comments>
      </cmt>
    </cmt-defs>
  </doc-info>
  <file original="manual.docx" source-language="en-US" target-language="de-DE" datatype="x-sdlfilterframework2">
    <body>
      <trans-unit id="tu-1" resname="heading.settings">
        <source><g id="1">Open</g> project settings <x id="2" equiv-text="{count}"/></source>
        <seg-source>
          <mrk mtype="seg" mid="1"><g id="1">Open</g> project settings <x id="2" equiv-text="{count}"/></mrk>
          <mrk mtype="seg" mid="2">Confirm before closing.</mrk>
        </seg-source>
        <target>
          <mrk mtype="seg" mid="1"><mrk mtype="x-sdl-comment" sdl:cid="c-1"><g id="1">Öffnen</g> Sie die Projekteinstellungen <x id="2" equiv-text="{count}"/></mrk></mrk>
          <mrk mtype="seg" mid="2">Vor dem Schließen bestätigen.</mrk>
        </target>
        <sdl:seg-defs>
          <sdl:seg id="1" conf="ApprovedTranslation" origin="tm" percent="98" locked="true" origin-system="CorpTM"/>
          <sdl:seg id="2" conf="RejectedTranslation" origin="mt" percent="72"/>
        </sdl:seg-defs>
      </trans-unit>
      <trans-unit id="tu-2">
        <source>Draft disclaimer</source>
        <seg-source><mrk mtype="seg" mid="3">Draft disclaimer</mrk></seg-source>
        <target><mrk mtype="seg" mid="3">Entwurf Haftungsausschluss</mrk></target>
        <sdl:seg-defs>
          <sdl:seg id="3" conf="Draft" origin="interactive"/>
        </sdl:seg-defs>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;

#[test]
fn test_sdlxliff_full_parse_and_roundtrip_xmllint() {
    let doc = parse_sdlxliff(FULL_SDLXLIFF_FIXTURE.as_bytes()).unwrap();
    assert_eq!(doc.source_format, SourceFormat::SdlXliff);
    assert_eq!(doc.source_locale.canonical(), "en-US");
    assert_eq!(doc.target_locale.as_ref().unwrap().canonical(), "de-DE");
    assert_eq!(doc.total_segments(), 3);

    let s1 = &doc.files[0].units[0].segments[0];
    assert_eq!(s1.id, "1");
    assert_eq!(s1.state, SegmentState::Reviewed);
    assert!(s1.approved);
    assert!(s1.locked);
    assert_eq!(s1.match_score, Some(98));
    assert_eq!(s1.match_origin, Some(MatchOrigin::Tm));
    assert_eq!(
        s1.metadata.get("sdl:origin-system").map(String::as_str),
        Some("CorpTM")
    );
    assert_eq!(s1.source.plain_text(), "Open project settings ");
    assert_eq!(s1.source.tags().len(), 3); // Open g, Close g, Placeholder x
    assert_eq!(s1.notes.len(), 1);
    assert_eq!(s1.notes[0].author.as_deref(), Some("alice"));
    assert_eq!(s1.notes[0].text, "Verify legal terminology");
    assert_eq!(s1.notes[0].priority, Some(1));

    let s2 = &doc.files[0].units[0].segments[1];
    assert_eq!(s2.state, SegmentState::NeedsReview);
    assert!(!s2.approved);
    assert_eq!(s2.match_origin, Some(MatchOrigin::MachineTranslation));
    assert_eq!(s2.match_score, Some(72));

    let s3 = &doc.files[0].units[1].segments[0];
    assert_eq!(s3.state, SegmentState::NeedsTranslation);
    assert_eq!(s3.match_origin, Some(MatchOrigin::Human));

    // Round-trip emit + xmllint + re-parse!
    let emitted = emit_sdlxliff(&doc).unwrap();
    assert_xmllint_valid(&emitted);

    let reparsed = parse_sdlxliff(&emitted).unwrap();
    assert_eq!(reparsed.total_segments(), 3);
    let rs1 = &reparsed.files[0].units[0].segments[0];
    assert_eq!(rs1.state, SegmentState::Reviewed);
    assert!(rs1.locked);
    assert_eq!(rs1.match_score, Some(98));
    assert_eq!(rs1.notes.len(), 1);
    assert_eq!(rs1.notes[0].text, "Verify legal terminology");
}

#[test]
fn test_judge_sync_licence_sample_sdlxliff_and_mqxliff_roundtrip() {
    // Exact fixtures from `bench/judge_sync_licence.py`!
    let sample_sdl = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2">
  <file original="guide.docx" source-language="en-US" target-language="de-DE" datatype="plaintext">
    <body>
      <trans-unit id="tu-1">
        <source>Open project settings</source>
        <target>Projekteinstellungen öffnen</target>
      </trans-unit>
      <trans-unit id="tu-2">
        <source>Export translation memory</source>
        <target>Translation Memory exportieren</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    let sdl_doc = parse_sdlxliff(sample_sdl.as_bytes()).unwrap();
    assert_eq!(sdl_doc.total_segments(), 2);
    let sdl_out = emit_sdlxliff(&sdl_doc).unwrap();
    assert_xmllint_valid(&sdl_out);
    let sdl_re = parse_sdlxliff(&sdl_out).unwrap();
    assert_eq!(sdl_re.total_segments(), 2);
    assert_eq!(
        sdl_re.files[0].units[0].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "Projekteinstellungen öffnen"
    );

    let sample_mq = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2">
  <file original="manual.html" source-language="en-GB" target-language="fr-FR" datatype="plaintext">
    <body>
      <trans-unit id="mq-1">
        <source>Confirm segment</source>
        <target>Confirmer le segment</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;

    let mq_doc = parse_mqxliff(sample_mq.as_bytes()).unwrap();
    assert_eq!(mq_doc.total_segments(), 1);
    let mq_out = emit_mqxliff(&mq_doc).unwrap();
    assert_xmllint_valid(&mq_out);
    let mq_re = parse_mqxliff(&mq_out).unwrap();
    assert_eq!(mq_re.total_segments(), 1);
    assert_eq!(
        mq_re.files[0].units[0].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "Confirmer le segment"
    );
}

const FULL_MQXLIFF_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2"
       xmlns:mq="MQXliff"
       version="1.2">
  <file original="webapp.html" source-language="en-GB" target-language="fr-FR" datatype="x-memoq">
    <body>
      <trans-unit id="mq-1" resname="nav.confirm" mq:status="Reviewer1Confirmed" mq:percent="100"
                  mq:locked="locked" mq:maxlengthchars="64" mq:translatorcommitusername="marie">
        <source>Confirm <bpt id="1">&lt;strong&gt;</bpt>segment<ept id="1">&lt;/strong&gt;</ept> <ph id="2">%s</ph></source>
        <target>Confirmer le <bpt id="1">&lt;strong&gt;</bpt>segment<ept id="1">&lt;/strong&gt;</ept> <ph id="2">%s</ph></target>
        <mq:comments>
          <mq:comment creator="jean" created="2026-04-01T08:00:00Z" severity="Warning" appliesTo="target">Keep imperative mood</mq:comment>
        </mq:comments>
      </trans-unit>
      <trans-unit id="mq-2" mq:status="MachineTranslated" mq:percent="85">
        <source>Delete workspace</source>
        <target>Supprimer l'espace de travail</target>
      </trans-unit>
      <trans-unit id="mq-3" mq:status="Reviewer2Confirmed" mq:percent="101">
        <source>Save</source>
        <target>Enregistrer</target>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;

#[test]
fn test_mqxliff_full_parse_and_roundtrip_xmllint() {
    let doc = parse_mqxliff(FULL_MQXLIFF_FIXTURE.as_bytes()).unwrap();
    assert_eq!(doc.source_format, SourceFormat::MqXliff);
    assert_eq!(doc.total_segments(), 3);

    let u1 = &doc.files[0].units[0];
    assert_eq!(u1.key.as_deref(), Some("nav.confirm"));
    assert_eq!(u1.max_length, Some(64));
    let s1 = &u1.segments[0];
    assert_eq!(s1.state, SegmentState::Reviewed);
    assert!(s1.approved);
    assert!(s1.locked);
    assert_eq!(s1.match_score, Some(100));
    assert_eq!(s1.source.tags().len(), 3);
    assert_eq!(
        s1.source.tags()[0].original_data.as_deref(),
        Some("<strong>")
    );
    assert_eq!(s1.notes.len(), 1);
    assert_eq!(s1.notes[0].author.as_deref(), Some("jean"));
    assert_eq!(s1.notes[0].text, "Keep imperative mood");

    let s2 = &doc.files[0].units[1].segments[0];
    assert_eq!(s2.state, SegmentState::NeedsReview);
    assert_eq!(s2.match_origin, Some(MatchOrigin::MachineTranslation));
    assert_eq!(s2.match_score, Some(85));

    let s3 = &doc.files[0].units[2].segments[0];
    assert_eq!(s3.state, SegmentState::SignedOff);
    assert!(s3.approved);

    let emitted = emit_mqxliff(&doc).unwrap();
    assert_xmllint_valid(&emitted);

    let reparsed = parse_mqxliff(&emitted).unwrap();
    assert_eq!(reparsed.total_segments(), 3);
    let ru1 = &reparsed.files[0].units[0];
    assert_eq!(ru1.max_length, Some(64));
    assert!(ru1.segments[0].locked);
    assert_eq!(ru1.segments[0].state, SegmentState::Reviewed);
    assert_eq!(ru1.segments[0].notes.len(), 1);
    assert_eq!(ru1.segments[0].notes[0].text, "Keep imperative mood");
}

#[test]
fn test_lokalise_json_migration_plurals_screenshots_platforms() {
    let lokalise = r#"{
      "project": {
        "project_id": "99887766.a1b2c3",
        "name": "billing-app",
        "base_language_iso": "en"
      },
      "keys": [
        {
          "key_id": 1001,
          "key_name": { "web": "cart.items_count", "ios": "cart_items_count" },
          "description": "Badge count shown in top navbar",
          "context": "shopping_cart",
          "char_limit": 40,
          "is_plural": true,
          "plural_name": "count",
          "platforms": ["web", "ios"],
          "tags": ["checkout", "v2"],
          "screenshots": [
            { "title": "Cart Header", "url": "https://cdn.example.com/cart.png", "description": "Top right badge" }
          ],
          "translations": [
            { "language_iso": "en", "translation": "{\"one\":\"1 item\",\"other\":\"{count} items\"}", "is_reviewed": true },
            { "language_iso": "de", "translation": "{\"one\":\"1 Artikel\",\"other\":\"{count} Artikel\"}", "is_reviewed": true },
            { "language_iso": "pl", "translation": { "one": "1 element", "few": "{count} elementy", "many": "{count} elementów", "other": "{count} elementu" }, "is_fuzzy": true }
          ]
        },
        {
          "key_id": 1002,
          "key_name": "cta.pay_now",
          "platforms": ["web"],
          "translations": [
            { "language_iso": "en", "translation": "Pay now" },
            { "language_iso": "de", "translation": "Jetzt bezahlen", "is_reviewed": true },
            { "language_iso": "pl", "translation": "Zapłać teraz", "is_reviewed": false }
          ]
        }
      ]
    }"#;

    let bundle = import_lokalise_json(lokalise, None).unwrap();
    assert_eq!(bundle.manifest.project.name, "billing-app");
    assert_eq!(bundle.manifest.project.source_locale.canonical(), "en");
    assert_eq!(bundle.manifest.project.target_locales.len(), 2);
    assert_eq!(bundle.documents.len(), 2);
    assert!(validate_manifest(&bundle.manifest).is_empty());

    let de_doc = bundle
        .documents
        .iter()
        .find(|d| d.target_locale.as_ref().unwrap().canonical() == "de")
        .unwrap();
    let u1 = &de_doc.files[0].units[0];
    assert_eq!(u1.key.as_deref(), Some("cart.items_count"));
    assert_eq!(u1.context.as_deref(), Some("shopping_cart"));
    assert_eq!(u1.max_length, Some(40));
    assert_eq!(u1.notes.len(), 2); // description + screenshot
    assert!(
        u1.notes[1]
            .text
            .contains("https://cdn.example.com/cart.png")
    );
    assert_eq!(
        u1.metadata.get("lokalise:platforms").map(String::as_str),
        Some("web,ios")
    );
    let plurals = u1.plurals.as_ref().unwrap();
    assert_eq!(plurals.variable.as_deref(), Some("count"));
    assert_eq!(
        plurals
            .source_forms
            .get(&PluralCategory::One)
            .unwrap()
            .plain_text(),
        "1 item"
    );
    assert_eq!(
        plurals
            .target_forms
            .get(&PluralCategory::Other)
            .unwrap()
            .plain_text(),
        "{count} Artikel"
    );
    assert_eq!(u1.segments[0].state, SegmentState::Reviewed);

    let pl_doc = bundle
        .documents
        .iter()
        .find(|d| d.target_locale.as_ref().unwrap().canonical() == "pl")
        .unwrap();
    let pl_u1 = &pl_doc.files[0].units[0];
    assert_eq!(pl_u1.plurals.as_ref().unwrap().target_forms.len(), 4);
    assert_eq!(pl_u1.segments[0].state, SegmentState::NeedsReview); // is_fuzzy
}

#[test]
fn test_crowdin_yml_and_bundle_migration() {
    let crowdin_yml = r#"
project_id: "445566"
api_token_env: CROWDIN_PERSONAL_TOKEN
base_path: "."
preserve_hierarchy: true

files:
  - source: /locales/en/*.json
    translation: /locales/%two_letters_code%/%original_file_name%
    ignore:
      - /locales/en/internal.json
    export_only_approved: true
    languages_mapping:
      two_letters_code:
        zh-CN: zh_Hans
  - source: /xliff/app_fr.xlf
    translation: /xliff/app_%two_letters_code%.xlf
"#;

    let cfg = parse_crowdin_yml(crowdin_yml).unwrap();
    assert_eq!(cfg.project_id.as_deref(), Some("445566"));
    assert!(cfg.preserve_hierarchy);
    assert_eq!(cfg.files.len(), 2);
    assert_eq!(cfg.files[0].ignore, vec!["/locales/en/internal.json"]);
    assert_eq!(
        crowdin_pattern_to_bifolio(&cfg.files[0].translation),
        "locales/{language}/{filename}"
    );

    let mut bundle_files = BTreeMap::new();
    bundle_files.insert(
        "locales/en/common.json".to_string(),
        r#"{"nav": {"home": "Home", "pricing": "Pricing"}}"#.to_string(),
    );
    bundle_files.insert(
        "locales/en/internal.json".to_string(),
        r#"{"secret": "Ignored"}"#.to_string(),
    );
    bundle_files.insert(
        "locales/de/common.json".to_string(),
        r#"{"nav": {"home": "Startseite", "pricing": "Preise"}}"#.to_string(),
    );
    bundle_files.insert(
        "locales/zh_Hans/common.json".to_string(),
        r#"{"nav": {"home": "首页", "pricing": "定价"}}"#.to_string(),
    );
    bundle_files.insert(
        "xliff/app_fr.xlf".to_string(),
        r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en" trgLang="fr">
  <file id="f1" original="app.html">
    <unit id="u1" name="title">
      <segment id="s1" state="reviewed">
        <source>Dashboard</source>
        <target>Tableau de bord</target>
      </segment>
    </unit>
  </file>
</xliff>"#
            .to_string(),
    );

    let targets = vec![loc("de"), loc("zh-CN")];
    let bundle =
        import_crowdin_bundle(crowdin_yml, &bundle_files, &loc("en"), &targets, "acme-web")
            .unwrap();

    assert_eq!(bundle.manifest.project.name, "acme-web");
    assert_eq!(bundle.manifest.files.len(), 2);
    // 2 JSON target docs (de, zh-CN) + 1 XLIFF 2.0 doc (fr) = 3 documents; internal.json ignored!
    assert_eq!(bundle.documents.len(), 3);
    assert!(bundle.report.locales.contains(&"de".to_string()));
    assert!(bundle.report.locales.contains(&"zh-CN".to_string()));
    assert!(bundle.report.locales.contains(&"fr".to_string()));

    let zh_doc = bundle
        .documents
        .iter()
        .find(|d| d.target_locale.as_ref().unwrap().canonical() == "zh-CN")
        .unwrap();
    assert_eq!(zh_doc.total_segments(), 2);
    assert_eq!(
        zh_doc.files[0].units[0].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "首页"
    );
    // export_only_approved: true -> Reviewed
    assert_eq!(
        zh_doc.files[0].units[0].segments[0].state,
        SegmentState::Reviewed
    );
}

// ===========================================================================
// 5. Project Manifest (`bifolio.toml`) & Sync Planner Tests
// ===========================================================================

const SAMPLE_BIFOLIO_TOML: &str = r#"
# Bifolio project configuration
[project]
name = "bifolio-web"
source_locale = "en-US"
target_locales = [
  "de-DE",
  "fr-FR",
  "ja-JP",
]
root_dir = "."
version = "2"

[[files]]
source = "locales/en-US/**/*.json"
target = "locales/{locale}/{filename}"
format = "json_nested"
ignore = ["**/draft_*.json"]
export_only_approved = true

[[files]]
source = "docs/en/*.xlf"
target = "docs/{language}/{stem}.{ext}"
format = "xliff21"

[tm]
paths = ["tm/corporate.tmx", "tm/product.sqlite"]
min_match_score = 75
auto_pretranslate = true
leverage_threshold = 95

[glossary]
paths = ["glossary/terms.tbx"]
enforce_terminology = true
case_sensitive = false

[lqa]
profile = "strict"
mqm_pass_threshold = 98.5
fail_on_severity = "error"
max_expansion_ratio = 1.75
disabled_rules = ["LQA-LEN-002"]
check_glossary = true
check_consistency = true

[ci]
min_coverage_pct = 90.0
max_unreviewed_pct = 20.0
fail_on_stale_targets = true
fail_on_lqa_errors = true
fail_on_missing_plurals = true
required_locales = ["de-DE", "fr-FR"]
block_on_conflicts = true
"#;

#[test]
fn test_bifolio_toml_parse_validate_emit_roundtrip() {
    let manifest = parse_bifolio_toml(SAMPLE_BIFOLIO_TOML).unwrap();
    assert_eq!(manifest.project.name, "bifolio-web");
    assert_eq!(manifest.project.source_locale.canonical(), "en-US");
    assert_eq!(manifest.project.target_locales.len(), 3);
    assert_eq!(manifest.files.len(), 2);
    assert!(manifest.files[0].export_only_approved);
    assert_eq!(manifest.tm.paths.len(), 2);
    assert_eq!(manifest.lqa.profile, LqaProfile::Strict);
    assert!((manifest.lqa.mqm_pass_threshold - 98.5).abs() < 1e-4);
    assert_eq!(manifest.lqa.fail_on_severity, LqaSeverity::Error);
    assert_eq!(manifest.ci.required_locales.len(), 2);
    assert!(validate_manifest(&manifest).is_empty());

    let emitted = emit_bifolio_toml(&manifest);
    let reparsed = parse_bifolio_toml(&emitted).unwrap();
    assert_eq!(reparsed, manifest);

    // Check conversion to core LqaConfig
    let lqa_cfg = manifest.lqa.to_lqa_config();
    assert_eq!(lqa_cfg.disabled_rules.len(), 1);
    assert_eq!(lqa_cfg.disabled_rules[0].as_str(), "LQA-LEN-002");
}

#[test]
fn test_manifest_validation_catches_bad_config() {
    let bad = r#"
[project]
name = ""
source_locale = "en"
target_locales = ["en", "de", "de"]

[tm]
min_match_score = 150

[lqa]
mqm_pass_threshold = 120.0
max_expansion_ratio = -1.0

[ci]
min_coverage_pct = 105.0
required_locales = ["ja"]
"#;
    let manifest = parse_bifolio_toml(bad).unwrap();
    let issues = validate_manifest(&manifest);
    assert!(issues.iter().any(|i| i.field == "project.name"));
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("duplicates source_locale"))
    );
    assert!(
        issues
            .iter()
            .any(|i| i.message.contains("duplicate target locale"))
    );
    assert!(issues.iter().any(|i| i.field == "tm.min_match_score"));
    assert!(issues.iter().any(|i| i.field == "lqa.mqm_pass_threshold"));
    assert!(issues.iter().any(|i| i.field == "lqa.max_expansion_ratio"));
    assert!(issues.iter().any(|i| i.field == "ci.min_coverage_pct"));
    assert!(issues.iter().any(|i| i.field == "ci.required_locales"));
}

#[test]
fn test_glob_matching_and_target_path_resolution() {
    assert!(matches_glob(
        "locales/en/**/*.json",
        "locales/en/common.json"
    ));
    assert!(matches_glob(
        "locales/en/**/*.json",
        "locales/en/a/b/checkout.json"
    ));
    assert!(!matches_glob(
        "locales/en/**/*.json",
        "locales/de/common.json"
    ));
    assert!(matches_glob("src/*.{json,yaml}", "src/messages.yaml"));
    assert!(!matches_glob("src/*.{json,yaml}", "src/messages.xml"));
    assert!(matches_glob("file_?.po", "file_a.po"));

    let resolved = resolve_target_path(
        "locales/{locale}/{stem}_{language}.{ext}",
        "locales/en-US/common.json",
        &loc("zh-Hans-CN"),
    );
    assert_eq!(resolved, "locales/zh-Hans-CN/common_zh.json");
}

#[test]
fn test_sync_planner_coverage_staleness_orphans_and_ci_gates() {
    let manifest = parse_bifolio_toml(
        r#"
[project]
name = "planner-test"
source_locale = "en"
target_locales = ["de", "fr"]

[[files]]
source = "locales/en/*.json"
target = "locales/{locale}/{filename}"

[ci]
min_coverage_pct = 100.0
fail_on_stale_targets = true
fail_on_missing_plurals = true
block_on_conflicts = true
required_locales = ["de", "fr"]
"#,
    )
    .unwrap();

    // Source has 3 units (u1 unchanged, u2 updated since previous snapshot, u3 new + pluralized)
    let mut u3 = unit(
        "u3",
        Some("items"),
        vec![seg("s1", "{n} items", None, SegmentState::Initial)],
    );
    let mut src_plurals = BTreeMap::new();
    src_plurals.insert(PluralCategory::One, RichText::plain("1 item"));
    src_plurals.insert(PluralCategory::Other, RichText::plain("{n} items"));
    u3.plurals = Some(PluralForms {
        variable: Some("n".to_string()),
        source_forms: src_plurals,
        target_forms: BTreeMap::new(),
    });

    let current_src = doc(
        "src",
        "en",
        None,
        vec![
            unit(
                "u1",
                Some("ok"),
                vec![seg("s1", "OK", None, SegmentState::Initial)],
            ),
            unit(
                "u2",
                Some("save"),
                vec![seg("s1", "Save all changes", None, SegmentState::Initial)],
            ),
            u3,
        ],
    );
    let prev_src = doc(
        "src",
        "en",
        None,
        vec![
            unit(
                "u1",
                Some("ok"),
                vec![seg("s1", "OK", None, SegmentState::Initial)],
            ),
            unit(
                "u2",
                Some("save"),
                vec![seg("s1", "Save", None, SegmentState::Initial)],
            ),
        ],
    );

    // German (`de`): 100% translated, up-to-date, reviewed, plurals complete -> PASS!
    let mut de_u3 = unit(
        "u3",
        Some("items"),
        vec![seg(
            "s1",
            "{n} items",
            Some("{n} Artikel"),
            SegmentState::Reviewed,
        )],
    );
    let mut de_trg_pl = BTreeMap::new();
    de_trg_pl.insert(PluralCategory::One, RichText::plain("1 Artikel"));
    de_trg_pl.insert(PluralCategory::Other, RichText::plain("{n} Artikel"));
    de_u3.plurals = Some(PluralForms {
        variable: Some("n".to_string()),
        source_forms: BTreeMap::new(),
        target_forms: de_trg_pl,
    });
    let de_doc = doc(
        "de",
        "en",
        Some("de"),
        vec![
            unit(
                "u1",
                Some("ok"),
                vec![seg("s1", "OK", Some("OK"), SegmentState::Reviewed)],
            ),
            unit(
                "u2",
                Some("save"),
                vec![seg(
                    "s1",
                    "Save all changes",
                    Some("Alle Änderungen speichern"),
                    SegmentState::Reviewed,
                )],
            ),
            de_u3,
        ],
    );

    // French (`fr`): u1 translated, u2 stale (still has old source "Save"), u3 missing, plus orphan u99 -> FAIL!
    let fr_doc = doc(
        "fr",
        "en",
        Some("fr"),
        vec![
            unit(
                "u1",
                Some("ok"),
                vec![seg("s1", "OK", Some("OK"), SegmentState::Translated)],
            ),
            unit(
                "u2",
                Some("save"),
                vec![seg(
                    "s1",
                    "Save",
                    Some("Enregistrer"),
                    SegmentState::Translated,
                )],
            ),
            unit(
                "u99",
                Some("removed"),
                vec![seg(
                    "s1",
                    "Gone",
                    Some("Supprimé"),
                    SegmentState::Translated,
                )],
            ),
        ],
    );

    let mut targets = BTreeMap::new();
    targets.insert(loc("de"), vec![de_doc]);
    targets.insert(loc("fr"), vec![fr_doc]);

    let plan = plan_sync(&manifest, &[current_src], &targets, Some(&[prev_src])).unwrap();
    assert!(!plan.ci_passed);

    let de_plan = plan.locales.iter().find(|l| l.locale == loc("de")).unwrap();
    assert!(de_plan.ci_passed);
    assert!((de_plan.coverage_pct - 100.0).abs() < 1e-6);
    assert!((de_plan.reviewed_pct - 100.0).abs() < 1e-6);
    assert_eq!(de_plan.missing_segments, 0);
    assert_eq!(de_plan.stale_segments, 0);

    let fr_plan = plan.locales.iter().find(|l| l.locale == loc("fr")).unwrap();
    assert!(!fr_plan.ci_passed);
    assert_eq!(fr_plan.translated_segments, 1);
    assert_eq!(fr_plan.stale_segments, 1);
    assert_eq!(fr_plan.missing_segments, 1);
    assert_eq!(fr_plan.orphan_segments, 1);
    assert!(
        fr_plan
            .actions
            .iter()
            .any(|a| a.kind == SyncActionKind::UpdateStale)
    );
    assert!(
        fr_plan
            .actions
            .iter()
            .any(|a| a.kind == SyncActionKind::AddMissing)
    );
    assert!(
        fr_plan
            .actions
            .iter()
            .any(|a| a.kind == SyncActionKind::RemoveOrphan)
    );
    assert!(
        fr_plan
            .gate_violations
            .iter()
            .any(|v| v.rule == "ci.min_coverage_pct")
    );
    assert!(
        fr_plan
            .gate_violations
            .iter()
            .any(|v| v.rule == "ci.fail_on_stale_targets")
    );

    let summary = plan.render_summary_markdown();
    assert!(summary.contains("Sync Plan: `planner-test`"));
    assert!(summary.contains("CI Gate Violations"));
}
