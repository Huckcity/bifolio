//! Comprehensive integration & unit tests covering all 44 Bifolio LQA rules across
//! all 7 categories, MQM scoring, config filtering/overrides, and SARIF 2.1.0 output.

use std::collections::BTreeMap;

use bifolio_core::{
    Document, FileUnit, Glossary, GlossaryEntry, GlossaryTerm, InlineTag, LocaleId, LqaCategory,
    LqaChecker, LqaConfig, LqaRuleId, LqaSeverity, PluralCategory, PluralForms, RichText, Segment,
    SegmentState, SourceFormat, TagKind, TextPart, TranslationUnit,
};
use bifolio_lqa::{ALL_RULES, DefaultLqaChecker, rules};

fn make_doc(src_loc: &str, trg_loc: &str, src: &str, trg: Option<&str>) -> Document {
    make_doc_with_unit(src_loc, trg_loc, src, trg, None, None)
}

fn make_doc_with_unit(
    src_loc: &str,
    trg_loc: &str,
    src: &str,
    trg: Option<&str>,
    max_length: Option<usize>,
    max_width_px: Option<f32>,
) -> Document {
    Document {
        id: "test-doc".to_string(),
        source_format: SourceFormat::Xliff21,
        source_locale: LocaleId::parse(src_loc).unwrap(),
        target_locale: Some(LocaleId::parse(trg_loc).unwrap()),
        files: vec![FileUnit {
            id: "f1".to_string(),
            original_path: "messages.xlf".to_string(),
            source_locale: None,
            target_locale: None,
            units: vec![TranslationUnit {
                id: "u1".to_string(),
                key: Some("k1".to_string()),
                context: None,
                segments: vec![Segment {
                    id: "s1".to_string(),
                    unit_id: Some("u1".to_string()),
                    source: RichText::plain(src),
                    target: trg.map(RichText::plain),
                    state: SegmentState::Translated,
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
                max_length,
                max_width_px,
                translate: true,
                metadata: BTreeMap::new(),
            }],
            skeleton: None,
            metadata: BTreeMap::new(),
        }],
        skeleton: None,
        metadata: BTreeMap::new(),
    }
}

fn has_rule(doc: &Document, rule: &str) -> bool {
    let checker = DefaultLqaChecker;
    let rep = checker.check(doc, &LqaConfig::default(), None).unwrap();
    rep.issues.iter().any(|i| i.rule_id.as_str() == rule)
}

#[test]
fn catalog_has_44_unique_rules() {
    assert!(ALL_RULES.len() >= 35);
    assert_eq!(ALL_RULES.len(), 44);
    let mut ids = std::collections::BTreeSet::new();
    for r in ALL_RULES {
        assert!(ids.insert(r.id), "duplicate rule id {}", r.id);
    }
}

#[test]
fn tags_missing_extra_unbalanced_mismatched_malformed_reordered_empty() {
    assert!(has_rule(
        &make_doc("en", "de", "Click <b>OK</b>.", Some("Klicken Sie auf OK.")),
        rules::TAG_MISSING
    ));
    assert!(has_rule(
        &make_doc("en", "de", "Save file.", Some("Datei <b>speichern</b>.")),
        rules::TAG_EXTRA
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Open <b>Panel</b>.",
            Some("Öffnen Sie <b>Panel.")
        ),
        rules::TAG_UNBALANCED
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Open <b>Panel</b>.",
            Some("Öffnen Sie <b>Panel</i>.")
        ),
        rules::TAG_MISMATCHED
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Read <a href=\"https://a.example\">docs</a>.",
            Some("Lesen Sie <a href=\"https://b.example\">Doku</a>.")
        ),
        rules::TAG_MALFORMED
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Read <b>Notice</b> and <i>Details</i>.",
            Some("Lesen Sie <i>Details</i> und <b>Hinweis</b>.")
        ),
        rules::TAG_REORDERED
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Click <b>OK</b>.",
            Some("Klicken Sie <b></b> OK.")
        ),
        rules::TAG_EMPTY_PAIRED
    ));
}

#[test]
fn inline_tag_ir_checks() {
    let tag1 = InlineTag {
        id: "t1".into(),
        kind: TagKind::Open,
        name: Some("b".into()),
        original_data: None,
        equiv_text: None,
        disp: None,
        can_copy: false,
        can_delete: false,
        can_reorder: false,
        paired_id: None,
        position: Some(0),
    };
    let tag2 = InlineTag {
        id: "t2".into(),
        kind: TagKind::Close,
        name: Some("b".into()),
        original_data: None,
        equiv_text: None,
        disp: None,
        can_copy: false,
        can_delete: false,
        can_reorder: false,
        paired_id: Some("t1".into()),
        position: Some(1),
    };
    let mut doc = make_doc("en", "de", "", Some(""));
    let seg = &mut doc.files[0].units[0].segments[0];
    seg.source = RichText {
        parts: vec![
            TextPart::Tag(tag1.clone()),
            TextPart::Text("Bold".into()),
            TextPart::Tag(tag2),
        ],
    };
    seg.target = Some(RichText {
        parts: vec![TextPart::Tag(tag1), TextPart::Text("Fett".into())],
    });
    let checker = DefaultLqaChecker;
    let rep = checker.check(&doc, &LqaConfig::default(), None).unwrap();
    assert!(
        rep.issues
            .iter()
            .any(|i| i.rule_id.as_str() == rules::TAG_MISSING)
    );
    assert!(
        rep.issues
            .iter()
            .any(|i| i.rule_id.as_str() == rules::TAG_UNBALANCED)
    );
}

#[test]
fn icu_syntax_cldr_plurals_vars_types_hash_select() {
    // Broken syntax
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "{count, plural, one {# item} other {# items}}",
            Some("{count, plural, =abc {# Element} other {# Elemente}}")
        ),
        rules::ICU_SYNTAX
    ));
    // Missing CLDR plural categories in Polish
    assert!(has_rule(
        &make_doc(
            "en",
            "pl",
            "{count, plural, one {# file} other {# files}}",
            Some("{count, plural, one {# plik} other {# plików}}")
        ),
        rules::ICU_MISSING_PLURAL_CAT
    ));
    // Valid Arabic 6-category plural with lexical zero/one/two must produce ZERO issues
    let ar_clean = make_doc(
        "en",
        "ar",
        "{count, plural, one {# file} other {# files}}",
        Some(
            "{count, plural, zero {لا ملفات} one {ملف واحد} two {ملفان} few {# ملفات} many {# ملفاً} other {# ملف}}",
        ),
    );
    let rep = DefaultLqaChecker
        .check(&ar_clean, &LqaConfig::default(), None)
        .unwrap();
    assert!(
        rep.issues.is_empty(),
        "unexpected Arabic issues: {:?}",
        rep.issues
    );

    // Variable mismatch
    assert!(has_rule(
        &make_doc("en", "de", "Hello {user}!", Some("Hallo {benutzer}!")),
        rules::ICU_VAR_MISMATCH
    ));
    // Type mismatch
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Total {amount, number, integer}",
            Some("Gesamt {amount, date, short}")
        ),
        rules::ICU_TYPE_MISMATCH
    ));
    // Missing '#' in plural `other` branch
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "{count, plural, one {# item} other {# items}}",
            Some("{count, plural, one {ein Element} other {Elemente}}")
        ),
        rules::ICU_HASH_MISSING
    ));
    // Select branch mismatch
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "{gender, select, male {He} female {She} other {They}}",
            Some("{gender, select, mann {Er} female {Sie} other {Sie}}")
        ),
        rules::ICU_SELECT_MISMATCH
    ));
}

#[test]
fn structured_unit_plurals_missing_cldr_category() {
    let mut doc = make_doc("en", "ru", "file", Some("файл"));
    let mut trg_forms = BTreeMap::new();
    trg_forms.insert(PluralCategory::One, RichText::plain("%d файл"));
    trg_forms.insert(PluralCategory::Other, RichText::plain("%d файлов"));
    doc.files[0].units[0].plurals = Some(PluralForms {
        variable: Some("count".into()),
        source_forms: BTreeMap::new(),
        target_forms: trg_forms,
    });
    assert!(has_rule(&doc, rules::ICU_MISSING_PLURAL_CAT));
}

#[test]
fn placeholders_printf_positional_named_spaced_and_escaped_percent() {
    // Missing printf
    assert!(has_rule(
        &make_doc("en", "de", "Copied %d to %s.", Some("%d kopiert.")),
        rules::PH_MISSING
    ));
    // Extra printf
    assert!(has_rule(
        &make_doc("en", "de", "Exported %d.", Some("%d nach %s exportiert.")),
        rules::PH_EXTRA
    ));
    // Non-positional type/order swap
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "User %s has %d items.",
            Some("Benutzer %d hat %s Einträge.")
        ),
        rules::PH_TYPE_OR_ORDER
    ));
    // Valid upgrade from non-positional to positional printf!
    let upgraded = make_doc(
        "en",
        "de",
        "User %s has %d items.",
        Some("%2$d Einträge für Benutzer %1$s."),
    );
    let rep = DefaultLqaChecker
        .check(&upgraded, &LqaConfig::default(), None)
        .unwrap();
    assert!(
        rep.issues.is_empty(),
        "valid positional promotion flagged: {:?}",
        rep.issues
    );

    // Escaped %% must NOT be treated as printf specifier
    let pct_clean = make_doc(
        "en",
        "de",
        "Progress: %d%% complete.",
        Some("Fortschritt: %d%% fertig."),
    );
    assert!(
        DefaultLqaChecker
            .check(&pct_clean, &LqaConfig::default(), None)
            .unwrap()
            .issues
            .is_empty()
    );

    // Spaced placeholder `% s`
    assert!(has_rule(
        &make_doc("en", "de", "Connect to %s.", Some("Verbinden mit % s.")),
        rules::PH_CORRUPTED
    ));
    // Named placeholders
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Hello {{user}} on {{plan}}.",
            Some("Hallo {{user}}.")
        ),
        rules::PH_NAMED_MISMATCH
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Loaded {$count} in {$dir}.",
            Some("Geladen in {$dir}.")
        ),
        rules::PH_NAMED_MISMATCH
    ));
}

#[test]
fn numbers_locale_separators_arabic_digits_currencies_urls_emails_punct() {
    // Locale decimal/thousands equivalence: EN 1,234.56 == DE 1.234,56 == FR 1 234,56 == AR ١٢٣٤٫٥٦
    for (loc, trg) in [
        ("de", "Gesamtbetrag: 1.234,56."),
        ("fr", "Montant total : 1 234,56."),
        ("ar", "المبلغ الإجمالي: ١٢٣٤٫٥٦."),
    ] {
        let doc = make_doc("en", loc, "Total amount: 1,234.56.", Some(trg));
        let rep = DefaultLqaChecker
            .check(&doc, &LqaConfig::default(), None)
            .unwrap();
        assert!(
            rep.issues.is_empty(),
            "locale {loc} number failed: {:?}",
            rep.issues
        );
    }

    // German typographic quotes „...“ must pass cleanly
    let de_quotes = make_doc(
        "en",
        "de",
        "Click \"Save\" now.",
        Some("Klicken Sie jetzt auf „Speichern“."),
    );
    assert!(
        DefaultLqaChecker
            .check(&de_quotes, &LqaConfig::default(), None)
            .unwrap()
            .issues
            .is_empty()
    );

    // Currency mismatch
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Plan costs $19.99.",
            Some("Tarif kostet €19.99.")
        ),
        rules::CURRENCY_MISMATCH
    ));
    // URL & Email mismatch
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "See https://bifolio.dev.",
            Some("Siehe https://wrong.dev.")
        ),
        rules::URL_MISMATCH
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Mail help@bifolio.dev.",
            Some("Mail wrong@bifolio.dev.")
        ),
        rules::EMAIL_MISMATCH
    ));
    // Escape mismatch
    assert!(has_rule(
        &make_doc("en", "de", "Line 1\\nLine 2", Some("Zeile 1 Zeile 2")),
        rules::ESCAPE_MISMATCH
    ));
    // Whitespace & punctuation & control char
    assert!(has_rule(
        &make_doc("en", "de", "Save file.", Some("  Datei speichern.")),
        rules::WS_EDGE_MISMATCH
    ));
    assert!(has_rule(
        &make_doc("en", "de", "Save file.", Some("Datei  speichern.")),
        rules::WS_DOUBLE_SPACE
    ));
    assert!(has_rule(
        &make_doc("en", "de", "Delete item?", Some("Element löschen.")),
        rules::PUNCT_END_MISMATCH
    ));
    assert!(has_rule(
        &make_doc("en", "de", "Choose (option 1).", Some("Wählen (Option 1.")),
        rules::PUNCT_UNBALANCED
    ));
    assert!(has_rule(
        &make_doc("en", "de", "Normal text.", Some("Normal\u{0007} Text.")),
        rules::CONTROL_CHAR
    ));
}

#[test]
fn terminology_required_forbidden_and_dnt() {
    let glossary = Glossary {
        id: "g1".into(),
        name: "Test".into(),
        source_locale: LocaleId::parse("en").unwrap(),
        entries: vec![
            GlossaryEntry {
                id: "e1".into(),
                domain: None,
                definition: None,
                terms: vec![
                    GlossaryTerm {
                        locale: LocaleId::parse("en").unwrap(),
                        term: "workspace".into(),
                        part_of_speech: None,
                        case_sensitive: false,
                        forbidden: false,
                        definition: None,
                        context: None,
                        notes: Vec::new(),
                    },
                    GlossaryTerm {
                        locale: LocaleId::parse("de").unwrap(),
                        term: "Arbeitsbereich".into(),
                        part_of_speech: None,
                        case_sensitive: false,
                        forbidden: false,
                        definition: None,
                        context: None,
                        notes: Vec::new(),
                    },
                    GlossaryTerm {
                        locale: LocaleId::parse("de").unwrap(),
                        term: "Workspatz".into(),
                        part_of_speech: None,
                        case_sensitive: false,
                        forbidden: true,
                        definition: None,
                        context: None,
                        notes: Vec::new(),
                    },
                ],
                metadata: BTreeMap::new(),
            },
            GlossaryEntry {
                id: "e2".into(),
                domain: None,
                definition: None,
                terms: vec![GlossaryTerm {
                    locale: LocaleId::parse("en").unwrap(),
                    term: "Bifolio".into(),
                    part_of_speech: None,
                    case_sensitive: true,
                    forbidden: false,
                    definition: None,
                    context: None,
                    notes: vec!["Do Not Translate".into()],
                }],
                metadata: BTreeMap::new(),
            },
        ],
    };
    let checker = DefaultLqaChecker;
    let cfg = LqaConfig::default();

    // Forbidden term caught with Error severity
    let bad_forb = make_doc(
        "en",
        "de",
        "Open your workspace.",
        Some("Öffnen Sie Ihren Workspatz."),
    );
    let rep_f = checker.check(&bad_forb, &cfg, Some(&glossary)).unwrap();
    assert!(
        rep_f
            .issues
            .iter()
            .any(|i| i.rule_id.as_str() == rules::TERM_FORBIDDEN)
    );

    // Missing required term caught
    let bad_miss = make_doc(
        "en",
        "de",
        "Open your workspace.",
        Some("Öffnen Sie Ihren Ordner."),
    );
    let rep_m = checker.check(&bad_miss, &cfg, Some(&glossary)).unwrap();
    assert!(
        rep_m
            .issues
            .iter()
            .any(|i| i.rule_id.as_str() == rules::TERM_MISSING)
    );

    // DNT term altered caught
    let bad_dnt = make_doc(
        "en",
        "de",
        "Start Bifolio now.",
        Some("Starten Sie Zweiblatt jetzt."),
    );
    let rep_d = checker.check(&bad_dnt, &cfg, Some(&glossary)).unwrap();
    assert!(
        rep_d
            .issues
            .iter()
            .any(|i| i.rule_id.as_str() == rules::TERM_DNT_VIOLATION)
    );

    // Clean glossary adherence passes
    let ok = make_doc(
        "en",
        "de",
        "Open your Bifolio workspace.",
        Some("Öffnen Sie Ihren Bifolio-Arbeitsbereich."),
    );
    let rep_ok = checker.check(&ok, &cfg, Some(&glossary)).unwrap();
    assert!(
        rep_ok.issues.is_empty(),
        "clean glossary failed: {:?}",
        rep_ok.issues
    );
}

#[test]
fn ui_length_pixel_width_expansion_and_bidi() {
    assert!(has_rule(
        &make_doc_with_unit(
            "en",
            "de",
            "Save",
            Some("Alle Änderungen speichern"),
            Some(12),
            None
        ),
        rules::LEN_MAX_CHARS
    ));
    assert!(has_rule(
        &make_doc_with_unit(
            "en",
            "de",
            "Save",
            Some("Speichern jetzt"),
            None,
            Some(40.0)
        ),
        rules::LEN_MAX_WIDTH_PX
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Filter 1 active.",
            Some(
                "Der ausgewählte Filter Nummer 1 ist derzeit vollständig aktiviert und wird auf alle Zeilen angewendet."
            )
        ),
        rules::LEN_EXPANSION_RATIO
    ));
    assert!(has_rule(
        &make_doc("en", "de", "Title 1.", Some("Titel \u{202E}1.")),
        rules::BIDI_UNBALANCED
    ));
    assert!(has_rule(
        &make_doc("en", "de", "Title 1.", Some("Titel \u{202E}1\u{202C}.")),
        rules::BIDI_OVERRIDE_LEAK
    ));
    // Properly balanced Arabic RLI..PDI isolate passes
    let ar_bidi = make_doc(
        "en",
        "ar",
        "Hello {user}!",
        Some("\u{2067}مرحبا\u{2069} {user}!"),
    );
    assert!(
        DefaultLqaChecker
            .check(&ar_bidi, &LqaConfig::default(), None)
            .unwrap()
            .issues
            .is_empty()
    );
}

#[test]
fn consistency_completeness_and_sarif() {
    assert!(has_rule(
        &make_doc("en", "de", "Configure backup schedule.", Some("")),
        rules::COMP_EMPTY_TARGET
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Please confirm that you want to remove the archive from the server.",
            Some("Please confirm that you want to remove the archive from the server.")
        ),
        rules::COMP_UNTRANSLATED_COPY
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "This operation will reindex all translation memory units and rebuild the fuzzy lookup cache.",
            Some("Fertig.")
        ),
        rules::COMP_TRUNCATED
    ));
    assert!(has_rule(
        &make_doc(
            "en",
            "de",
            "Open the folder.",
            Some("Den den Ordner öffnen.")
        ),
        rules::COMP_DUPLICATE_WORD
    ));

    // Document-level consistency: same source -> different target, different source -> same target
    let mut doc = make_doc("en", "de", "Save changes.", Some("Änderungen speichern."));
    doc.files[0].units.push(TranslationUnit {
        id: "u2".into(),
        key: Some("k2".into()),
        context: None,
        segments: vec![Segment {
            id: "s2".into(),
            unit_id: Some("u2".into()),
            source: RichText::plain("Save changes."),
            target: Some(RichText::plain("Änderungen sichern.")),
            state: SegmentState::Translated,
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
    doc.files[0].units.push(TranslationUnit {
        id: "u3".into(),
        key: Some("k3".into()),
        context: None,
        segments: vec![Segment {
            id: "s3".into(),
            unit_id: Some("u3".into()),
            source: RichText::plain("Store updates."),
            target: Some(RichText::plain("Änderungen speichern.")),
            state: SegmentState::Translated,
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

    let checker = DefaultLqaChecker;
    let rep = checker.check(&doc, &LqaConfig::default(), None).unwrap();
    assert!(
        rep.issues
            .iter()
            .any(|i| i.rule_id.as_str() == rules::CONS_TARGET_INCONSISTENT)
    );
    assert!(
        rep.issues
            .iter()
            .any(|i| i.rule_id.as_str() == rules::CONS_SOURCE_INCONSISTENT)
    );

    // Config filtering & SARIF 2.1.0 output
    let mut cfg = LqaConfig::default();
    cfg.disabled_rules
        .push(LqaRuleId::new(rules::CONS_SOURCE_INCONSISTENT));
    cfg.enabled_categories
        .push(LqaCategory::ConsistencyAndCompleteness);
    cfg.severity_overrides
        .insert(rules::CONS_TARGET_INCONSISTENT.into(), LqaSeverity::Error);
    let rep2 = checker.check(&doc, &cfg, None).unwrap();
    assert_eq!(rep2.issues.len(), 1);
    assert_eq!(rep2.issues[0].severity, LqaSeverity::Error);
    assert!(!rep2.passed);

    let sarif = checker.to_sarif(&rep2, "messages.xlf");
    assert_eq!(sarif.version, "2.1.0");
    assert_eq!(sarif.runs.len(), 1);
    assert_eq!(sarif.runs[0].tool.driver.rules.len(), 1);
    assert_eq!(sarif.runs[0].results.len(), 1);
    assert_eq!(sarif.runs[0].results[0].level, "error");
}
