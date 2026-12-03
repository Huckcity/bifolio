//! Edge-case, error-handling, and stress tests for `bifolio-sync`.

use std::collections::BTreeMap;

use bifolio_core::{
    DiffChangeKind, Document, FileUnit, InlineTag, LocaleId, MatchOrigin, Note, NoteTarget,
    RichText, Segment, SegmentState, SourceFormat, TagKind, TextPart, TranslationUnit,
};
use bifolio_sync::{
    AlignConfig, AlignmentBead, MergeConflictKind, MergeOptions, MergeStrategy, ReimportOptions,
    ReviewPackOptions, SyncActionKind, TagDiffKind, align_sentences, diff_inline_tags,
    emit_mqxliff, emit_sdlxliff, export_html_review_pack, export_tsv, format_conflict_marker,
    gale_church_distance, has_conflict_markers, import_crowdin_bundle, import_lokalise_json,
    matches_glob, merge_three_way, parse_bifolio_toml, parse_crowdin_yml, parse_mqxliff,
    parse_sdlxliff, plan_sync, reimport_csv, reimport_tsv, semantic_diff, split_sentences,
    validate_manifest_strict,
};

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

#[test]
fn test_diff_identical_documents_is_empty() {
    let d = doc(
        "same",
        "en",
        Some("de"),
        vec![unit(
            "u1",
            Some("k1"),
            vec![seg(
                "s1",
                "Hello world",
                Some("Hallo Welt"),
                SegmentState::Reviewed,
            )],
        )],
    );
    let sd = semantic_diff(&d, &d, "a", "b").unwrap();
    assert!(sd.is_empty());
    assert_eq!(sd.unchanged_count, 1);
    assert_eq!(sd.word_delta.total_words_changed, 0);
    assert!(
        sd.render_pr_markdown()
            .contains("No bilingual changes detected")
    );
}

#[test]
fn test_diff_reordered_and_removed_inline_tags() {
    let mk_tag = |id: &str| InlineTag {
        id: id.to_string(),
        kind: TagKind::Placeholder,
        name: Some("ph".to_string()),
        original_data: Some(format!("{{{id}}}")),
        equiv_text: None,
        disp: None,
        can_copy: true,
        can_delete: true,
        can_reorder: true,
        paired_id: None,
        position: None,
    };

    let old_rt = RichText {
        parts: vec![
            TextPart::Tag(mk_tag("a")),
            TextPart::Text(" and ".to_string()),
            TextPart::Tag(mk_tag("b")),
        ],
    };
    let swapped_rt = RichText {
        parts: vec![
            TextPart::Tag(mk_tag("b")),
            TextPart::Text(" and ".to_string()),
            TextPart::Tag(mk_tag("a")),
        ],
    };
    let reordered = diff_inline_tags(bifolio_sync::DiffSide::Target, &old_rt, &swapped_rt);
    assert!(
        reordered
            .iter()
            .any(|d| d.tag_id == "a" && d.kind == TagDiffKind::Reordered)
    );
    assert!(
        reordered
            .iter()
            .any(|d| d.tag_id == "b" && d.kind == TagDiffKind::Reordered)
    );

    let removed_rt = RichText {
        parts: vec![TextPart::Tag(mk_tag("a"))],
    };
    let removed = diff_inline_tags(bifolio_sync::DiffSide::Target, &old_rt, &removed_rt);
    assert!(
        removed
            .iter()
            .any(|d| d.tag_id == "b" && d.kind == TagDiffKind::Removed)
    );
}

#[test]
fn test_diff_state_only_and_lock_transition() {
    let base = doc(
        "app",
        "en",
        Some("de"),
        vec![unit(
            "u1",
            None,
            vec![seg("s1", "OK", Some("OK"), SegmentState::Translated)],
        )],
    );
    let mut head = base.clone();
    head.files[0].units[0].segments[0].state = SegmentState::SignedOff;
    head.files[0].units[0].segments[0].locked = true;
    head.files[0].units[0].segments[0].approved = true;

    let sd = semantic_diff(&base, &head, "r1", "r2").unwrap();
    assert_eq!(sd.entries.len(), 1);
    assert_eq!(sd.entries[0].change, DiffChangeKind::ModifiedState);
    assert_eq!(sd.entries[0].locked_changed, Some((false, true)));
    assert_eq!(sd.entries[0].approved_changed, Some((false, true)));
}

#[test]
fn test_three_way_merge_prefer_ours_prefer_theirs_and_both_modified_source() {
    let base = doc(
        "m",
        "en",
        Some("fr"),
        vec![unit(
            "u1",
            Some("title"),
            vec![seg(
                "s1",
                "Base Title",
                Some("Titre base"),
                SegmentState::Translated,
            )],
        )],
    );
    let mut ours = base.clone();
    ours.files[0].units[0].segments[0].source = RichText::plain("Ours Title");
    ours.files[0].units[0].segments[0].notes.push(Note {
        id: None,
        applies_to: Some(NoteTarget::Unit),
        category: None,
        priority: None,
        author: Some("ours-dev".to_string()),
        text: "Ours note".to_string(),
    });

    let mut theirs = base.clone();
    theirs.files[0].units[0].segments[0].source = RichText::plain("Theirs Title");
    theirs.files[0].units[0].segments[0].notes.push(Note {
        id: None,
        applies_to: Some(NoteTarget::Unit),
        category: None,
        priority: None,
        author: Some("theirs-dev".to_string()),
        text: "Theirs note".to_string(),
    });

    let r_theirs = merge_three_way(
        &base,
        &ours,
        &theirs,
        &MergeOptions {
            strategy: MergeStrategy::PreferTheirs,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        r_theirs.conflicts[0].kind,
        MergeConflictKind::BothModifiedSource
    );
    let seg_t = &r_theirs.merged.files[0].units[0].segments[0];
    assert_eq!(seg_t.source.plain_text(), "Theirs Title");
    // Union-merged notes keep both notes!
    assert_eq!(seg_t.notes.len(), 2);

    let r_ours = merge_three_way(
        &base,
        &ours,
        &theirs,
        &MergeOptions {
            strategy: MergeStrategy::PreferOurs,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        r_ours.merged.files[0].units[0].segments[0]
            .source
            .plain_text(),
        "Ours Title"
    );

    let r_markers = merge_three_way(
        &base,
        &ours,
        &theirs,
        &MergeOptions {
            strategy: MergeStrategy::MarkNeedsReview,
            embed_conflict_markers: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(has_conflict_markers(
        &r_markers.merged.files[0].units[0].segments[0]
            .source
            .plain_text()
    ));
}

#[test]
fn test_review_pack_html_only_changed_and_exclude_locked() {
    let mut s_locked = seg("s1", "Locked", Some("Gesperrt"), SegmentState::SignedOff);
    s_locked.locked = true;
    let base = doc(
        "p",
        "en",
        Some("de"),
        vec![
            unit("u1", Some("k1"), vec![s_locked]),
            unit(
                "u2",
                Some("k2"),
                vec![seg(
                    "s1",
                    "Unchanged",
                    Some("Unverändert"),
                    SegmentState::Translated,
                )],
            ),
            unit(
                "u3",
                Some("k3"),
                vec![seg("s1", "Old", Some("Alt"), SegmentState::Translated)],
            ),
        ],
    );
    let mut head = base.clone();
    head.files[0].units[2].segments[0].target = Some(RichText::plain("Neu"));
    let sd = semantic_diff(&base, &head, "v1", "v2").unwrap();

    let html = export_html_review_pack(
        &head,
        Some(&sd),
        &ReviewPackOptions {
            include_locked: false,
            only_changed: true,
            ..Default::default()
        },
    );
    assert!(!html.contains("Gesperrt"));
    assert!(!html.contains("Unverändert"));
    assert!(html.contains("Neu"));
}

#[test]
fn test_review_pack_reimport_force_locked_and_unmatched_and_errors() {
    let mut s = seg("s1", "Terms", Some("Bedingungen"), SegmentState::SignedOff);
    s.locked = true;
    let d = doc(
        "legal",
        "en",
        Some("de"),
        vec![unit("u1", Some("terms"), vec![s])],
    );

    let tsv = export_tsv(&d, &ReviewPackOptions::default());
    let mut lines: Vec<String> = tsv.lines().map(ToString::to_string).collect();
    let mut cols: Vec<String> = lines[1].split('\t').map(ToString::to_string).collect();
    cols[12] = "AGB".to_string();
    cols[14] = "final".to_string();
    lines[1] = cols.join("\t");
    // Add an unmatched row
    lines.push(
        "f1\tmissing_unit\ts1\t\t\tSrc\tTrg\ttranslated\tfalse\tfalse\t\t\tEdit\t\t\t".to_string(),
    );
    let edited = lines.join("\n");

    let rep = reimport_tsv(
        &d,
        &edited,
        &ReimportOptions {
            force_locked: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(rep.updated_segments, 1);
    assert_eq!(rep.skipped_locked, 0);
    assert_eq!(rep.unmatched_rows.len(), 1);
    assert_eq!(
        rep.document.files[0].units[0].segments[0]
            .target
            .as_ref()
            .unwrap()
            .plain_text(),
        "AGB"
    );
    assert_eq!(
        rep.document.files[0].units[0].segments[0].state,
        SegmentState::Final
    );

    // Malformed CSV (unterminated quote) returns error.
    let bad_csv = "file_id,unit_id,segment_id\nf1,\"unterminated,s1";
    assert!(reimport_csv(&d, bad_csv, &ReimportOptions::default()).is_err());

    // Empty TSV returns error.
    assert!(reimport_tsv(&d, "", &ReimportOptions::default()).is_err());
}

#[test]
fn test_align_empty_inputs_and_gale_church_distance_monotonic() {
    let res = align_sentences(&[], &[], &loc("en"), &loc("fr"), &AlignConfig::default()).unwrap();
    assert!(res.pairs.is_empty());
    assert!(res.tm_units.is_empty());

    let d_exact = gale_church_distance(100.0, 110.0, 1.1, 6.8);
    let d_far = gale_church_distance(100.0, 220.0, 1.1, 6.8);
    assert!(d_exact < 0.05);
    assert!(d_far > d_exact + 5.0);
}

#[test]
fn test_align_two_to_two_bead_and_cjk_sentence_splitting() {
    // Classic 2:2 crossing boundary where neither 1:1 split matches lengths, but 2:2 sum matches tightly.
    let en = [
        "Short.",
        "This is a significantly longer second English clause explaining the complete system architecture in detail.",
    ];
    let de = [
        "Dies ist eine deutlich längere erste deutsche Satzhälfte, die die gesamte Systemarchitektur ausführlich erklärt.",
        "Kurz.",
    ];
    let cfg = AlignConfig {
        use_anchors: false,
        length_ratio: Some(1.0),
        ..Default::default()
    };
    let res = align_sentences(&en, &de, &loc("en"), &loc("de"), &cfg).unwrap();
    assert_eq!(res.pairs.len(), 1);
    assert_eq!(res.pairs[0].bead, AlignmentBead::TwoToTwo);

    let ja = "これは最初の文です。二番目の文ですか？三番目の文！";
    let sents = split_sentences(ja);
    assert_eq!(sents.len(), 3);
    assert_eq!(sents[0], "これは最初の文です。");
    assert_eq!(sents[1], "二番目の文ですか？");
    assert_eq!(sents[2], "三番目の文！");
}

#[test]
fn test_sdlxliff_signoff_document_match_and_error_on_empty_xml() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
  <file original="contract.docx" source-language="en-US" target-language="es-ES" datatype="x-sdlfilterframework2">
    <body>
      <trans-unit id="u1">
        <source>Signed clause</source>
        <seg-source><mrk mtype="seg" mid="1">Signed clause</mrk></seg-source>
        <target><mrk mtype="seg" mid="1">Cláusula firmada</mrk></target>
        <sdl:seg-defs>
          <sdl:seg id="1" conf="ApprovedSignOff" origin="document-match" percent="101"/>
        </sdl:seg-defs>
      </trans-unit>
    </body>
  </file>
</xliff>"#;
    let d = parse_sdlxliff(xml.as_bytes()).unwrap();
    let s = &d.files[0].units[0].segments[0];
    assert_eq!(s.state, SegmentState::SignedOff);
    assert!(s.approved);
    assert_eq!(s.match_origin, Some(MatchOrigin::ContextTm));
    assert_eq!(s.match_score, Some(101));

    let out = emit_sdlxliff(&d).unwrap();
    let re = parse_sdlxliff(&out).unwrap();
    assert_eq!(
        re.files[0].units[0].segments[0].state,
        SegmentState::SignedOff
    );

    // Invalid empty XLIFF without `<file>` must fail cleanly.
    assert!(parse_sdlxliff(b"<xliff version=\"1.2\"></xliff>").is_err());
}

#[test]
fn test_mqxliff_not_started_proofread_and_rxt_inline() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:mq="MQXliff" version="1.2">
  <file original="help.xml" source-language="en" target-language="it" datatype="x-memoq">
    <body>
      <trans-unit id="1" mq:status="NotStarted">
        <source>Untranslated <mq:rxt displaytext="[br]" val="&lt;br/&gt;"/>line</source>
        <target/>
      </trans-unit>
      <trans-unit id="2" mq:status="Proofread" mq:percent="100">
        <source>Ready</source>
        <target>Pronto</target>
      </trans-unit>
    </body>
  </file>
</xliff>"#;
    let d = parse_mqxliff(xml.as_bytes()).unwrap();
    assert_eq!(d.files[0].units[0].segments[0].state, SegmentState::Initial);
    assert!(d.files[0].units[0].segments[0].target.is_none());
    assert_eq!(d.files[0].units[0].segments[0].source.tags().len(), 1);
    assert_eq!(d.files[0].units[1].segments[0].state, SegmentState::Final);
    assert!(d.files[0].units[1].segments[0].approved);

    let out = emit_mqxliff(&d).unwrap();
    let re = parse_mqxliff(&out).unwrap();
    assert_eq!(re.files[0].units[1].segments[0].state, SegmentState::Final);
}

#[test]
fn test_lokalise_bare_array_json_and_error_cases() {
    let bare = r#"[
      {
        "key_id": "k-1",
        "key_name": "greeting",
        "translations": [
          { "language_iso": "en", "translation": "Hello" },
          { "language_iso": "es", "translation": "Hola", "is_unverified": true }
        ]
      }
    ]"#;
    let bundle = import_lokalise_json(bare, Some(&loc("en"))).unwrap();
    assert_eq!(bundle.documents.len(), 1);
    assert_eq!(
        bundle.documents[0].files[0].units[0].segments[0].state,
        SegmentState::NeedsReview
    );

    assert!(import_lokalise_json(r#"{"not_keys": true}"#, None).is_err());
}

#[test]
fn test_crowdin_missing_target_warning_and_invalid_yml() {
    let yml = r#"
project_id: 123
files:
  - source: /en/*.json
    translation: /%locale%/%original_file_name%
"#;
    let mut files = BTreeMap::new();
    files.insert("en/app.json".to_string(), r#"{"ok": "OK"}"#.to_string());
    let bundle = import_crowdin_bundle(yml, &files, &loc("en"), &[loc("de-DE")], "demo").unwrap();
    assert_eq!(bundle.report.warnings.len(), 1);
    assert!(bundle.report.warnings[0].contains("de-DE/app.json"));

    assert!(parse_crowdin_yml("project_id: 123\n").is_err());
}

#[test]
fn test_sync_planner_conflict_markers_and_max_unreviewed_gate() {
    let manifest = parse_bifolio_toml(
        r#"
[project]
name = "gate-check"
source_locale = "en"
target_locales = ["de"]

[[files]]
source = "en.xlf"
target = "{locale}.xlf"

[ci]
min_coverage_pct = 80.0
max_unreviewed_pct = 10.0
block_on_conflicts = true
fail_on_stale_targets = false
"#,
    )
    .unwrap();
    validate_manifest_strict(&manifest).unwrap();

    let src = doc(
        "s",
        "en",
        None,
        vec![
            unit(
                "u1",
                Some("k1"),
                vec![seg("s1", "One", None, SegmentState::Initial)],
            ),
            unit(
                "u2",
                Some("k2"),
                vec![seg("s1", "Two", None, SegmentState::Initial)],
            ),
        ],
    );
    let conflict_str = format_conflict_marker("ours", "Eins", "theirs", "Ein");
    let trg = doc(
        "de",
        "en",
        Some("de"),
        vec![
            unit(
                "u1",
                Some("k1"),
                vec![seg(
                    "s1",
                    "One",
                    Some(&conflict_str),
                    SegmentState::NeedsReview,
                )],
            ),
            unit(
                "u2",
                Some("k2"),
                vec![seg("s1", "Two", Some("Zwei"), SegmentState::Translated)],
            ),
        ],
    );

    let mut map = BTreeMap::new();
    map.insert(loc("de"), vec![trg]);
    let plan = plan_sync(&manifest, &[src], &map, None).unwrap();
    assert!(!plan.ci_passed);
    let de = &plan.locales[0];
    assert_eq!(de.conflict_segments, 1);
    assert!(
        de.actions
            .iter()
            .any(|a| a.kind == SyncActionKind::ResolveConflictMarker)
    );
    assert!(
        de.gate_violations
            .iter()
            .any(|v| v.rule == "ci.block_on_conflicts")
    );
    assert!(
        de.gate_violations
            .iter()
            .any(|v| v.rule == "ci.max_unreviewed_pct")
    );
}

#[test]
fn test_bifolio_toml_syntax_error_reports_line() {
    let broken = "[project]\nname = \"ok\"\nsource_locale = \"en\"\ntarget_locales = [\"de\"\n";
    let err = parse_bifolio_toml(broken).unwrap_err();
    assert!(err.to_string().contains("unterminated array"));
}

#[test]
fn test_align_anchor_disambiguates_equal_length_sentences() {
    // Two pairs of nearly identical length where number + placeholder anchors uniquely identify alignment.
    let en = [
        "Set timeout to 30 seconds for {service}.",
        "Set retries to 5 attempts for {worker}.",
    ];
    let fr = [
        "Définir le délai à 30 secondes pour {service}.",
        "Définir les essais à 5 tentatives pour {worker}.",
    ];
    let res = align_sentences(&en, &fr, &loc("en"), &loc("fr"), &AlignConfig::default()).unwrap();
    assert_eq!(res.pairs.len(), 2);
    assert!(res.pairs[0].matched_anchors.iter().any(|a| a == "num:30"));
    assert!(
        res.pairs[0]
            .matched_anchors
            .iter()
            .any(|a| a == "ph:{service}")
    );
    assert!(res.pairs[1].matched_anchors.iter().any(|a| a == "num:5"));
    assert!(
        res.pairs[1]
            .matched_anchors
            .iter()
            .any(|a| a == "ph:{worker}")
    );
}

#[test]
fn test_fuzz_regression_glob_brace_dos_and_deep_globstar() {
    use std::time::Instant;

    // Exact minimal libFuzzer timeout reproducer from fuzz_sdl_mqxliff:
    // 26 consecutive `{a,b}` groups previously triggered 2^26 (~67M) allocations.
    let hostile_braces = "{a,b}".repeat(26);
    let t0 = Instant::now();
    let matched = matches_glob(&hostile_braces, "zzzzzzzzzzzzzzzzzzzzzzzzzz");
    let elapsed_braces = t0.elapsed();
    assert!(!matched);
    assert!(
        elapsed_braces.as_millis() < 10,
        "hostile brace glob took {elapsed_braces:?} (expected < 10 ms)"
    );

    // Same reproducer through Crowdin YAML migration entry point.
    let crowdin_yml = format!(
        "files:\n  - source: {hostile_braces}\n    translation: /%two_letters_code%/a.json\n"
    );
    let mut bundle = BTreeMap::new();
    bundle.insert("a/b/c.json".to_string(), r#"{"k":"v"}"#.to_string());
    let t1 = Instant::now();
    let _ = import_crowdin_bundle(&crowdin_yml, &bundle, &loc("en"), &[loc("de")], "fuzz");
    let elapsed_crowdin = t1.elapsed();
    assert!(
        elapsed_crowdin.as_millis() < 10,
        "Crowdin bundle with hostile brace glob took {elapsed_crowdin:?}"
    );

    // Repeated `**/` backtracking must run in polynomial time and O(1) stack.
    let deep_globstar = format!("{}x", "**/".repeat(40));
    let deep_path = format!("{}y", "a/".repeat(40));
    let t2 = Instant::now();
    assert!(!matches_glob(&deep_globstar, &deep_path));
    let elapsed_globstar = t2.elapsed();
    assert!(
        elapsed_globstar.as_millis() < 10,
        "deep globstar took {elapsed_globstar:?} (expected < 10 ms)"
    );

    // Leading `}` before `{a,b}` still expands the brace group properly.
    assert!(matches_glob("}dir/{a,b}.json", "}dir/b.json"));
    assert!(matches_glob(
        "locales/**/{en,de}/*.json",
        "locales/a/b/de/app.json"
    ));
    assert!(matches_glob("locales/**/**/app.json", "locales/app.json"));
}
