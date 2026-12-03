use std::collections::BTreeMap;

use bifolio_core::{
    Document, FileUnit, InlineTag, LocaleId, MatchBand, MatchOrigin, RichText, Segment,
    SegmentState, SourceFormat, TagKind, TextPart, TmQuery, TmStore, TmUnit, TranslationUnit,
};
use bifolio_tm::SqliteTmStore;
use bifolio_tm::distance::{
    DpScratch, QueryPattern, char_presence_mask, compute_diff_hints, levenshtein_chars,
    normalize_text, normalized_similarity,
};
use bifolio_tm::glossary::{GlossaryIndex, parse_tbx};
use bifolio_tm::tmx::{emit_tmx, parse_tmx_str};

fn make_unit(id: &str, src: &str, trg: &str) -> TmUnit {
    TmUnit {
        id: id.to_string(),
        source_locale: LocaleId::parse("en").unwrap(),
        target_locale: LocaleId::parse("fr").unwrap(),
        source: RichText::plain(src),
        target: RichText::plain(trg),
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
    }
}

fn lcg(seed: &mut u64) -> u64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *seed
}

fn gen_string(seed: &mut u64, len: usize, alphabet: &[char]) -> String {
    let mut s = String::with_capacity(len);
    for _ in 0..len {
        let idx = (lcg(seed) >> 33) as usize % alphabet.len();
        s.push(alphabet[idx]);
    }
    s
}

#[test]
fn myers_matches_exact_levenshtein_across_all_lengths_and_unicode() {
    let ascii_alpha: Vec<char> = "abcdefghij klmnop0123.,".chars().collect();
    let uni_alpha: Vec<char> = "abcéèêüößжйд日本語العربية🚀 ".chars().collect();
    let lengths = [
        1, 2, 7, 16, 63, 64, 65, 96, 127, 128, 129, 192, 255, 256, 257, 290,
    ];

    let mut seed = 0xDEAD_BEEF_1234_5678u64;
    let mut dp = DpScratch::default();

    for &alphabet in &[&ascii_alpha, &uni_alpha] {
        for &n in &lengths {
            let q = gen_string(&mut seed, n, alphabet);
            let pattern = QueryPattern::new(&q);
            let q_chars: Vec<char> = q.chars().collect();
            let q_mask = char_presence_mask(&q, q.is_ascii());

            for delta in [-5isize, -1, 0, 1, 5] {
                let m = (n as isize + delta).max(1) as usize;
                // Generate a perturbed copy + a random string of length m.
                let mut mutated = q_chars.clone();
                if mutated.len() > m {
                    mutated.truncate(m);
                } else {
                    while mutated.len() < m {
                        let idx = (lcg(&mut seed) >> 33) as usize % alphabet.len();
                        mutated.push(alphabet[idx]);
                    }
                }
                for _ in 0..3 {
                    let pos = (lcg(&mut seed) >> 33) as usize % mutated.len();
                    let ch_idx = (lcg(&mut seed) >> 33) as usize % alphabet.len();
                    mutated[pos] = alphabet[ch_idx];
                }
                let cand_mut: String = mutated.iter().collect();
                let cand_rand = gen_string(&mut seed, m, alphabet);

                for cand in [&cand_mut, &cand_rand] {
                    let c_chars: Vec<char> = cand.chars().collect();
                    let expected = levenshtein_chars(&q_chars, &c_chars);

                    // Unbounded exact check
                    let got = pattern.distance_bounded(
                        cand,
                        cand.is_ascii(),
                        c_chars.len(),
                        n.max(m),
                        &mut dp,
                    );
                    assert_eq!(got, expected, "mismatch for len ({n}, {m})");

                    // Bounded threshold check
                    let thresh = expected;
                    let got_at_thresh = pattern.distance_bounded(
                        cand,
                        cand.is_ascii(),
                        c_chars.len(),
                        thresh,
                        &mut dp,
                    );
                    assert_eq!(got_at_thresh, expected);
                    if expected > 0 {
                        let got_below = pattern.distance_bounded(
                            cand,
                            cand.is_ascii(),
                            c_chars.len(),
                            expected - 1,
                            &mut dp,
                        );
                        assert!(got_below >= expected);
                    }

                    // Character-presence bitmask must be a valid lower bound.
                    let c_mask = char_presence_mask(cand, cand.is_ascii());
                    let lb = ((q_mask & !c_mask).count_ones()).max((c_mask & !q_mask).count_ones())
                        as usize;
                    assert!(
                        lb <= expected,
                        "char mask lower bound {lb} > exact {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn exact_100_ice_101_and_casing_penalty() {
    let mut store = SqliteTmStore::open_in_memory().unwrap();
    let mut u1 = make_unit("u-ice", "Save changes", "Enregistrer les modifications");
    u1.prev_context = Some("File settings".to_string());
    u1.key_context = Some("settings.save".to_string());

    let u2 = make_unit("u-plain", "Save changes", "Sauvegarder");
    store.insert_batch(&[u1, u2]).unwrap();

    // 101% ICE via prev_context
    let q_ice = TmQuery {
        source: RichText::plain("Save changes"),
        source_locale: LocaleId::parse("en").unwrap(),
        target_locale: LocaleId::parse("fr").unwrap(),
        prev_context: Some("File settings".to_string()),
        next_context: None,
        key_context: None,
        min_score: 50,
        max_results: 5,
        domain: None,
    };
    let hits = store.query(&q_ice).unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].unit_id, "u-ice");
    assert_eq!(hits[0].score, 101);
    assert_eq!(hits[0].band, MatchBand::Context101);
    assert!(hits[0].context_matched);
    assert_eq!(hits[0].origin, MatchOrigin::ContextTm);

    assert_eq!(hits[1].unit_id, "u-plain");
    assert_eq!(hits[1].score, 100);
    assert_eq!(hits[1].band, MatchBand::Exact100);

    // Casing/whitespace-only difference -> 99% with penalty
    let q_case = TmQuery {
        source: RichText::plain("  save   CHANGES  "),
        source_locale: LocaleId::parse("en").unwrap(),
        target_locale: LocaleId::parse("fr").unwrap(),
        prev_context: Some("File settings".to_string()),
        next_context: None,
        key_context: None,
        min_score: 50,
        max_results: 2,
        domain: None,
    };
    let case_hits = store.query(&q_case).unwrap();
    assert_eq!(case_hits[0].score, 99);
    assert_eq!(case_hits[0].band, MatchBand::Fuzzy95_99);
    assert!(!case_hits[0].context_matched);
    assert!(
        case_hits[0]
            .penalties
            .iter()
            .any(|p| p.reason == "casing_or_whitespace" && p.points == 1)
    );
}

#[test]
fn inline_tag_penalty_and_rich_text_sqlite_roundtrip() {
    let dir = std::env::temp_dir().join(format!("bifolio_tm_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let db_path = dir.join("rich_tags.sqlite");
    let _ = std::fs::remove_file(&db_path);

    let tagged_src = RichText {
        parts: vec![
            TextPart::Text("Click ".to_string()),
            TextPart::Tag(InlineTag {
                id: "1".to_string(),
                kind: TagKind::Open,
                name: Some("b".to_string()),
                original_data: Some("<b>".to_string()),
                equiv_text: None,
                disp: None,
                can_copy: true,
                can_delete: true,
                can_reorder: true,
                paired_id: Some("2".to_string()),
                position: Some(1),
            }),
            TextPart::Text("here".to_string()),
            TextPart::Tag(InlineTag {
                id: "2".to_string(),
                kind: TagKind::Close,
                name: Some("b".to_string()),
                original_data: Some("</b>".to_string()),
                equiv_text: None,
                disp: None,
                can_copy: true,
                can_delete: true,
                can_reorder: true,
                paired_id: Some("1".to_string()),
                position: Some(2),
            }),
        ],
    };

    {
        let mut store = SqliteTmStore::open(&db_path).unwrap();
        let mut unit = make_unit("tag-1", "", "Cliquez ici");
        unit.source = tagged_src.clone();
        unit.target = tagged_src.clone();
        store.upsert(unit).unwrap();
    }

    // Reopen from disk and verify RichText tags persisted losslessly.
    let store = SqliteTmStore::open(&db_path).unwrap();
    let exported = store.export_units(None, None).unwrap();
    assert_eq!(exported.len(), 1);
    assert_eq!(exported[0].source.tags().len(), 2);

    // Query with identical tags -> 100%
    let q_same = TmQuery {
        source: tagged_src,
        source_locale: LocaleId::parse("en").unwrap(),
        target_locale: LocaleId::parse("fr").unwrap(),
        prev_context: None,
        next_context: None,
        key_context: None,
        min_score: 50,
        max_results: 5,
        domain: None,
    };
    let m_same = store.query(&q_same).unwrap();
    assert_eq!(m_same[0].score, 100);
    assert!(m_same[0].penalties.is_empty());

    // Query without tags -> inline_tag_mismatch penalty (2 tags * 2 = 4 points -> 96%)
    let q_plain = TmQuery {
        source: RichText::plain("Click here"),
        source_locale: LocaleId::parse("en").unwrap(),
        target_locale: LocaleId::parse("fr").unwrap(),
        prev_context: None,
        next_context: None,
        key_context: None,
        min_score: 50,
        max_results: 5,
        domain: None,
    };
    let m_plain = store.query(&q_plain).unwrap();
    assert_eq!(m_plain[0].score, 96);
    assert!(
        m_plain[0]
            .penalties
            .iter()
            .any(|p| p.reason == "inline_tag_mismatch" && p.points == 4)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn short_words_unicode_and_domain_filtering() {
    let mut store = SqliteTmStore::open_in_memory().unwrap();
    let mut u_legal = make_unit("u-legal", "Terminate the agreement", "Résilier le contrat");
    u_legal.domain = Some("legal".to_string());
    let mut u_ui = make_unit("u-ui", "Terminate the process", "Arrêter le processus");
    u_ui.domain = Some("ui".to_string());
    let u_short = make_unit("u-short", "Translate", "Traduire");

    let mut u_ja = TmUnit {
        id: "u-ja".to_string(),
        source_locale: LocaleId::parse("ja").unwrap(),
        target_locale: LocaleId::parse("en").unwrap(),
        source: RichText::plain("ファイルを保存する"),
        target: RichText::plain("Save the file"),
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
    };
    u_ja.usage_count = 3;

    store.insert_batch(&[u_legal, u_ui, u_short, u_ja]).unwrap();

    // Short-word bigram match ("Truncate" -> "Translate", 66.7%)
    let q_short = TmQuery {
        source: RichText::plain("Truncate"),
        source_locale: LocaleId::parse("en").unwrap(),
        target_locale: LocaleId::parse("fr").unwrap(),
        prev_context: None,
        next_context: None,
        key_context: None,
        min_score: 50,
        max_results: 5,
        domain: None,
    };
    let hits = store.query(&q_short).unwrap();
    assert_eq!(hits[0].unit_id, "u-short");
    assert_eq!(hits[0].score, 67);

    // Domain filter restricts results strictly to "legal"
    let q_dom = TmQuery {
        source: RichText::plain("Terminate the process"),
        source_locale: LocaleId::parse("en").unwrap(),
        target_locale: LocaleId::parse("fr").unwrap(),
        prev_context: None,
        next_context: None,
        key_context: None,
        min_score: 50,
        max_results: 5,
        domain: Some("legal".to_string()),
    };
    let dom_hits = store.query(&q_dom).unwrap();
    assert_eq!(dom_hits.len(), 1);
    assert_eq!(dom_hits[0].unit_id, "u-legal");

    // CJK fuzzy match
    let q_ja = TmQuery {
        source: RichText::plain("ファイルを開く"),
        source_locale: LocaleId::parse("ja").unwrap(),
        target_locale: LocaleId::parse("en").unwrap(),
        prev_context: None,
        next_context: None,
        key_context: None,
        min_score: 50,
        max_results: 5,
        domain: None,
    };
    let ja_hits = store.query(&q_ja).unwrap();
    assert_eq!(ja_hits.len(), 1);
    assert_eq!(ja_hits[0].unit_id, "u-ja");
    assert!(ja_hits[0].score >= 55);
}

#[test]
fn fuzzy_recall_matches_exact_brute_force_and_parallel_batch_is_deterministic() {
    let mut store = SqliteTmStore::open_in_memory().unwrap();
    let templates = [
        "Open the selected document in a new window",
        "Save all modified project settings to disk",
        "Unable to connect to the remote database server",
        "Export translation memory to TMX 1.4b format",
        "Check spelling and grammar in the active segment",
        "Download the latest updates from the repository",
        "Configure keyboard shortcuts for the CAT editor",
        "Verify placeholder consistency across target locales",
    ];
    let modifiers = [
        "automatically",
        "immediately",
        "securely",
        "now",
        "before closing",
        "in background",
        "for current user",
        "with validation",
    ];

    let mut units = Vec::new();
    let mut idx = 0usize;
    for (ti, t) in templates.iter().enumerate() {
        for (mi, m) in modifiers.iter().enumerate() {
            for k in 0..30 {
                idx += 1;
                let src = format!("{t} {m} #{k}");
                let trg = format!("Traduction {ti}-{mi}-{k}");
                units.push(make_unit(&format!("tu-{idx}"), &src, &trg));
            }
        }
    }
    store.insert_batch(&units).unwrap();
    assert_eq!(store.count().unwrap(), units.len());

    let queries: Vec<TmQuery> = (0..40)
        .map(|i| {
            let base = &units[(i * 47) % units.len()].source.plain_text();
            let perturbed = base.replace("the ", "this ").replace("settings", "options");
            TmQuery {
                source: RichText::plain(perturbed),
                source_locale: LocaleId::parse("en").unwrap(),
                target_locale: LocaleId::parse("fr").unwrap(),
                prev_context: None,
                next_context: None,
                key_context: None,
                min_score: 50,
                max_results: 5,
                domain: None,
            }
        })
        .collect();

    let batch_res = store.query_batch(&queries).unwrap();
    assert_eq!(batch_res.len(), queries.len());

    for (q, batch_hits) in queries.iter().zip(&batch_res) {
        let seq_hits = store.query(q).unwrap();
        assert_eq!(
            batch_hits, &seq_hits,
            "parallel batch must match sequential"
        );

        // Compare against exact brute-force best similarity.
        let q_text = q.source.plain_text();
        let best_exact = units
            .iter()
            .map(|u| normalized_similarity(&q_text, &u.source.plain_text()))
            .fold(0.0f64, f64::max);
        let top_got = batch_hits
            .iter()
            .map(|m| normalized_similarity(&q_text, &m.source.plain_text()))
            .fold(0.0f64, f64::max);
        assert!(
            top_got >= best_exact - 0.005,
            "missed oracle best: got {top_got:.4} vs exact {best_exact:.4}"
        );
    }
}

#[test]
fn concordance_and_leverage_report_with_repetitions_and_ice() {
    let mut store = SqliteTmStore::open_in_memory().unwrap();
    let mut u1 = make_unit("t1", "Header title", "Titre de l'en-tête");
    u1.next_context = Some("Save changes".to_string());
    let mut u2 = make_unit("t2", "Save changes", "Enregistrer les modifications");
    u2.prev_context = Some("Header title".to_string());
    let u3 = make_unit(
        "t3",
        "Export project settings to disk",
        "Exporter les paramètres",
    );
    let u4 = make_unit("t4", "Password settings", "Paramètres du mot de passe");
    let u5 = make_unit(
        "t5",
        "Reset all passwords",
        "Réinitialiser les mots de passe",
    );
    store.insert_batch(&[u1, u2, u3, u4, u5]).unwrap();

    // Concordance prioritizes whole-word match ("password") over substring ("passwords")
    let conc = store
        .concordance("password", &LocaleId::parse("en").unwrap(), 5)
        .unwrap();
    assert_eq!(conc.len(), 2);
    assert_eq!(conc[0].id, "t4");
    assert_eq!(conc[1].id, "t5");

    // Leverage analysis across ICE, Exact, Fuzzy, Repetition, and NoMatch segments
    let segs = vec![
        ("s1", "Header title"), // 101% ICE (next_context matches)
        ("s2", "Save changes"), // 101% ICE (prev_context matches)
        ("s3", "Save changes"), // Repetition
        ("s4", "Export project settings to local disk"), // Fuzzy ~85-94%
        ("s5", "Completely unrelated brand new copy"), // NoMatch
    ];
    let doc = Document {
        id: "doc-1".to_string(),
        source_format: SourceFormat::Xliff21,
        source_locale: LocaleId::parse("en").unwrap(),
        target_locale: Some(LocaleId::parse("fr").unwrap()),
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "app.xlf".to_string(),
            source_locale: None,
            target_locale: None,
            units: segs
                .into_iter()
                .map(|(id, text)| TranslationUnit {
                    id: id.to_string(),
                    key: None,
                    context: None,
                    segments: vec![Segment {
                        id: id.to_string(),
                        unit_id: Some(id.to_string()),
                        source: RichText::plain(text),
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
                })
                .collect(),
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: None,
        metadata: BTreeMap::new(),
    };

    let report = store.leverage(&doc, 50).unwrap();
    assert_eq!(report.total.segments, 5);
    assert_eq!(report.repetitions.segments, 1);
    assert_eq!(report.repetitions.source_words, 2);
    assert!(
        report
            .buckets
            .iter()
            .any(|b| b.band == MatchBand::Context101 && b.segments == 2)
    );
    assert!(
        report
            .buckets
            .iter()
            .any(|b| b.band == MatchBand::Repetition && b.segments == 1)
    );
    assert!(
        report
            .buckets
            .iter()
            .any(|b| b.band == MatchBand::NoMatch && b.segments == 1)
    );
    assert!(report.estimated_savings_pct > 25.0);
}

#[test]
fn tmx_14b_streaming_roundtrip_and_diff_hints() {
    let mut u = make_unit("tu-42", "Save & exit", "Enregistrer & quitter");
    u.prev_context = Some("Prev seg".to_string());
    u.next_context = Some("Next seg".to_string());
    u.key_context = Some("menu.save_exit".to_string());
    u.domain = Some("ui".to_string());
    u.project = Some("bifolio".to_string());
    u.usage_count = 7;
    u.metadata.insert("x-custom".to_string(), "val".to_string());

    let xml = emit_tmx(&[u.clone()], &LocaleId::parse("en").unwrap());
    assert!(xml.contains("<!DOCTYPE tmx SYSTEM \"tmx14.dtd\">"));
    let parsed = parse_tmx_str(&xml).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].id, "tu-42");
    assert_eq!(parsed[0].source.plain_text(), "Save & exit");
    assert_eq!(parsed[0].target.plain_text(), "Enregistrer & quitter");
    assert_eq!(parsed[0].prev_context.as_deref(), Some("Prev seg"));
    assert_eq!(parsed[0].next_context.as_deref(), Some("Next seg"));
    assert_eq!(parsed[0].key_context.as_deref(), Some("menu.save_exit"));
    assert_eq!(parsed[0].domain.as_deref(), Some("ui"));
    assert_eq!(parsed[0].usage_count, 7);
    assert_eq!(
        parsed[0].metadata.get("x-custom").map(String::as_str),
        Some("val")
    );

    assert_eq!(normalize_text("  Hello\t\nWORLD  "), "hello world");
    let hints = compute_diff_hints("Save all files now", "Save file now");
    assert!(hints.iter().any(|h| h == "+all"));
}

#[test]
fn tbx_v3_glossary_parsing_and_forbidden_terms() {
    let tbx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tbx type="TBX-Core" style="dca" xml:lang="en">
  <tbxHeader><fileDesc><titleStmt><title>Bifolio Core</title></titleStmt></fileDesc></tbxHeader>
  <text><body>
    <conceptEntry id="c1">
      <descrip type="subjectField">ui</descrip>
      <langSec xml:lang="en">
        <termSec><term>Workspace</term></termSec>
      </langSec>
      <langSec xml:lang="de">
        <termSec><term>Arbeitsbereich</term></termSec>
        <termSec>
          <term>Workspatz</term>
          <termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>
        </termSec>
      </langSec>
    </conceptEntry>
  </body></text>
</tbx>"#;

    let gloss = parse_tbx(tbx).unwrap();
    assert_eq!(gloss.name, "Bifolio Core");
    assert_eq!(gloss.entries.len(), 1);

    let index = GlossaryIndex::build(&gloss);
    let hits = index.find_matches(
        "Open the workspace settings",
        &LocaleId::parse("de").unwrap(),
        Some("ui"),
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].target_terms, vec!["Arbeitsbereich".to_string()]);
    assert_eq!(
        hits[0].forbidden_target_terms,
        vec!["Workspatz".to_string()]
    );
}
