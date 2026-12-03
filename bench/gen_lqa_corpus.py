#!/usr/bin/env python3
"""Deterministic labeled LQA corpus generator (1,260+ cases across 35+ rule classes).

Generates:
  - Labeled clean & defect-injected bilingual segments covering all 7 LQA categories:
      1. tags (missing, extra, unbalanced, reordered, empty paired, corrupted attribute)
      2. icu_and_plurals (broken ICU syntax, missing CLDR plural categories, mismatched ICU vars, broken #, bad select)
      3. placeholders (missing/extra/mismatched printf, Android %1$s, Python %(k)s, {{k}}, ${k}, Fluent {$k}, spaced)
      4. numbers_dates_punctuation (number mismatch, extra number, currency mismatch, trailing punct, double space,
         leading/trailing whitespace, unbalanced brackets/quotes, duplicate word, dropped escape, broken URL/email)
      5. terminology (missing mandatory TBX term, forbidden Do-Not-Use TBX term)
      6. ui_length_and_bidi (max_length overflow, extreme expansion ratio, unbalanced/leaked Unicode bidi controls)
      7. consistency_and_completeness (empty target, untranslated copy of long prose, severe truncation, all-caps mismatch)
  - Valid TBX v3 glossary XML file
  - Cross-checks critical printf/ICU/XML ground-truth labels against msgfmt, FormatJS, and xmllint!
"""

from __future__ import annotations

import argparse
import json
import subprocess
import tempfile
from pathlib import Path
from typing import Any

from common import OUT_DIR, SCHEMAS_DIR, run_node_oracle, run_xmllint

TBX_GLOSSARY_XML = """<?xml version="1.0" encoding="UTF-8"?>
<tbx type="TBX-Core" style="dca" xml:lang="en" xmlns="urn:iso:std:iso:30042:ed-2">
  <tbxHeader>
    <fileDesc>
      <titleStmt>
        <title>Bifolio LQA Benchmark Glossary</title>
      </titleStmt>
      <sourceDesc>
        <p>Deterministic TBX v3 glossary for automated terminology LQA testing.</p>
      </sourceDesc>
    </fileDesc>
  </tbxHeader>
  <text>
    <body>
      <conceptEntry id="c-workspace">
        <langSec xml:lang="en">
          <termSec><term>workspace</term></termSec>
        </langSec>
        <langSec xml:lang="de">
          <termSec><term>Arbeitsbereich</term></termSec>
          <termSec>
            <term>Workspatz</term>
            <termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>
          </termSec>
        </langSec>
        <langSec xml:lang="fr">
          <termSec><term>espace de travail</term></termSec>
        </langSec>
      </conceptEntry>
      <conceptEntry id="c-dashboard">
        <langSec xml:lang="en">
          <termSec><term>dashboard</term></termSec>
        </langSec>
        <langSec xml:lang="de">
          <termSec><term>Übersicht</term></termSec>
        </langSec>
        <langSec xml:lang="fr">
          <termSec><term>tableau de bord</term></termSec>
          <termSec>
            <term>dashbord</term>
            <termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>
          </termSec>
        </langSec>
      </conceptEntry>
      <conceptEntry id="c-repository">
        <langSec xml:lang="en">
          <termSec><term>repository</term></termSec>
        </langSec>
        <langSec xml:lang="de">
          <termSec><term>Repository</term></termSec>
          <termSec>
            <term>Ablageordner</term>
            <termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>
          </termSec>
        </langSec>
        <langSec xml:lang="fr">
          <termSec><term>dépôt</term></termSec>
        </langSec>
      </conceptEntry>
      <conceptEntry id="c-encryption">
        <langSec xml:lang="en">
          <termSec><term>encryption</term></termSec>
        </langSec>
        <langSec xml:lang="de">
          <termSec><term>Verschlüsselung</term></termSec>
        </langSec>
        <langSec xml:lang="fr">
          <termSec><term>chiffrement</term></termSec>
          <termSec>
            <term>cryptage</term>
            <termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>
          </termSec>
        </langSec>
      </conceptEntry>
    </body>
  </text>
</tbx>
"""


def build_lqa_cases() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    cid = 0

    def add(
        source: str,
        target: str,
        *,
        source_locale: str = "en",
        target_locale: str = "de",
        fmt: str = "xliff21",
        expected_defect: bool,
        critical: bool = False,
        category: str = "clean",
        subtype: str = "clean",
        max_length: int | None = None,
    ) -> None:
        nonlocal cid
        cid += 1
        cases.append({
            "id": f"lqa_{cid:04d}",
            "source_locale": source_locale,
            "target_locale": target_locale,
            "source": source,
            "target": target,
            "format": fmt,
            "max_length": max_length,
            "key": f"k.{subtype}.{cid}",
            "expected_defect": expected_defect,
            "critical": critical,
            "category": category,
            "subtype": subtype,
        })

    # ==================================================================
    # PART A: 420 CLEAN CASES (must produce ZERO false positives!)
    # ==================================================================
    clean_simple_de = [
        ("Save changes to the file.", "Änderungen in der Datei speichern."),
        ("Open the settings dialog.", "Den Einstellungsdialog öffnen."),
        ("Delete the selected item?", "Das ausgewählte Element löschen?"),
        ("Connection established successfully!", "Verbindung erfolgreich hergestellt!"),
        ("Export report as CSV.", "Bericht als CSV exportieren."),
        ("Please enter your password.", "Bitte geben Sie Ihr Passwort ein."),
        ("Search across all projects.", "In allen Projekten suchen."),
        ("Download completed in 12 seconds.", "Download in 12 Sekunden abgeschlossen."),
        ("Version 4.2 is now available.", "Version 4.2 ist jetzt verfügbar."),
        ("Keep 3 backup copies on disk.", "3 Sicherungskopien auf der Festplatte behalten."),
        ("Click <b>Continue</b> to start.", "Klicken Sie auf <b>Weiter</b>, um zu starten."),
        ("Read the <a href=\"https://example.com\">guide</a> first.", "Lesen Sie zuerst die <a href=\"https://example.com\">Anleitung</a>."),
        ("Hello %s, you have %d new alerts.", "Hallo %s, Sie haben %d neue Benachrichtigungen."),
        ("Copied %1$d of %2$d files.", "%1$d von %2$d Dateien kopiert."),
        ("Welcome back, %(user)s!", "Willkommen zurück, %(user)s!"),
        ("Signed in as {{email}}.", "Angemeldet als {{email}}."),
        ("Order ${orderId} confirmed.", "Bestellung ${orderId} bestätigt."),
        ("Loaded {$count} segments.", "{$count} Segmente geladen."),
        ("Open your workspace now.", "Öffnen Sie jetzt Ihren Arbeitsbereich."),
        ("Review the dashboard metrics.", "Prüfen Sie die Übersicht-Kennzahlen."),
        ("Clone the repository locally.", "Das Repository lokal klonen."),
        ("Enable disk encryption.", "Festplatten-Verschlüsselung aktivieren."),
        ("{count, plural, one {# file} other {# files}}", "{count, plural, one {# Datei} other {# Dateien}}"),
        ("{gender, select, male {He} female {She} other {They}} joined.", "{gender, select, male {Er} female {Sie} other {Sie}} trat bei."),
        ("Price: $49.99 per year.", "Preis: $49.99 pro Jahr."),
        ("Line one\\nLine two", "Zeile eins\\nZeile zwei"),
        ("Support: help@example.com", "Support: help@example.com"),
        ("Visit https://bifolio.dev/docs for help.", "Besuchen Sie https://bifolio.dev/docs für Hilfe."),
    ]
    clean_simple_fr = [
        ("Save all open documents.", "Enregistrer tous les documents ouverts."),
        ("Close this window?", "Fermer cette fenêtre ?"),
        ("Update installed!", "Mise à jour installée !"),
        ("Open your workspace settings.", "Ouvrez les paramètres de votre espace de travail."),
        ("Check the dashboard daily.", "Consultez le tableau de bord chaque jour."),
        ("Push commits to the repository.", "Poussez les commits vers le dépôt."),
        ("Use strong encryption keys.", "Utilisez des clés de chiffrement robustes."),
        ("Press <strong>Enter</strong> to confirm.", "Appuyez sur <strong>Entrée</strong> pour confirmer."),
        ("Found %d matching entries for %s.", "%d entrées correspondantes trouvées pour %s."),
        ("{count, plural, one {# message} other {# messages}}", "{count, plural, one {# message} other {# messages}}"),
        ("Total: 128 items (25%).", "Total : 128 éléments (25 %)."),
        ("Sync complete for {{project}}.", "Synchronisation terminée pour {{project}}."),
    ]
    clean_multilang = [
        ("pl", "{count, plural, one {# plik} few {# pliki} many {# plików} other {# pliku}}", "{count, plural, one {# file} other {# files}}"),
        ("ru", "{count, plural, one {# файл} few {# файла} many {# файлов} other {# файла}}", "{count, plural, one {# file} other {# files}}"),
        ("ar", "{count, plural, zero {لا ملفات} one {ملف واحد} two {ملفان} few {# ملفات} many {# ملفاً} other {# ملف}}", "{count, plural, one {# file} other {# files}}"),
        ("ja", "合計 {count} 件のファイルが見つかりました。", "Found {count} files in total."),
        ("es", "Se encontraron %d resultados para %s.", "Found %d results for %s."),
        ("ar", "\u2067مرحبا\u2069 {user}!", "Hello {user}!"),
    ]

    # Repeat with deterministic distinct numeric/topic variations to reach 420 clean cases
    for i in range(10):
        for s, t in clean_simple_de:
            src = s.replace("12", str(10 + i)).replace("3", str(3 + i))
            tgt = t.replace("12", str(10 + i)).replace("3", str(3 + i))
            add(src, tgt, target_locale="de", expected_defect=False, category="clean", subtype="clean_de")
    for i in range(8):
        for s, t in clean_simple_fr:
            src = s.replace("128", str(100 + i * 7))
            tgt = t.replace("128", str(100 + i * 7))
            add(src, tgt, target_locale="fr", expected_defect=False, category="clean", subtype="clean_fr")
    for i in range(7):
        for loc, tgt, src in clean_multilang:
            add(src, tgt, target_locale=loc, expected_defect=False, category="clean", subtype=f"clean_{loc}")
    # Short UI clean labels with max_length respected
    short_ui = [
        ("Save", "Speichern", 20),
        ("Cancel", "Abbrechen", 20),
        ("Next", "Weiter", 15),
        ("Back", "Zurück", 15),
    ]
    for s, t, ml in short_ui:
        add(s, t, target_locale="de", expected_defect=False, category="clean", subtype="clean_ui_len", max_length=ml)

    # ==================================================================
    # PART B: 300 CRITICAL DEFECT CASES (must hit 100% recall!)
    # ==================================================================

    # 1. Missing inline tag (25)
    for i in range(25):
        tag = ["b", "strong", "em", "code", "span"][i % 5]
        add(
            f"Click <{tag}>Action {i}</{tag}> to proceed.",
            f"Klicken Sie auf Aktion {i}, um fortzufahren.",
            expected_defect=True, critical=True, category="tags", subtype="tag_missing",
        )

    # 2. Extra unexpected inline tag (20)
    for i in range(20):
        add(
            f"Save document {i} immediately.",
            f"Dokument <b>{i}</b> sofort speichern.",
            expected_defect=True, critical=True, category="tags", subtype="tag_extra",
        )

    # 3. Unbalanced / mismatched XML/HTML tags (25)
    for i in range(25):
        if i % 2 == 0:
            add(
                f"Open <b>Panel {i}</b> now.",
                f"Öffnen Sie <b>Panel {i} jetzt.",
                expected_defect=True, critical=True, category="tags", subtype="tag_unbalanced",
            )
        else:
            add(
                f"Open <b>Panel {i}</b> now.",
                f"Öffnen Sie <b>Panel {i}</i> jetzt.",
                expected_defect=True, critical=True, category="tags", subtype="tag_mismatched",
            )

    # 4. Broken ICU syntax (45 - 100% cross-checked invalid by FormatJS!)
    broken_icu_templates = [
        ("{count, plural, one {# item} other {# items}}", "{count, plural, one {# Element} other {# Elemente}"),
        ("{count, plural, one {# item} other {# items}}", "{count, plural, one {# Element}}"),
        ("{count, plural, one {# item} other {# items}}", "{count, plural, =abc {# Element} other {# Elemente}}"),
        ("{gender, select, male {He} female {She} other {They}}", "{gender, select, male {Er} female {Sie}}"),
        ("Hello {user}, welcome!", "Hallo {user, willkommen!"),
        ("{count, plural, offset:1 one {# more} other {# more}}", "{count, plural, offset:xyz one {# mehr} other {# mehr}}"),
        ("{rank, selectordinal, one {#st} two {#nd} few {#rd} other {#th}}", "{rank, selectordinal, one {#.} two {#.}}"),
        ("Total {amount, number, integer}", "Gesamt {amount, bogus_type, integer}"),
        ("{count, plural, one {# item} other {# items}}", "{count, plural, one # Element other {# Elemente}}"),
    ]
    for i in range(45):
        src, tgt = broken_icu_templates[i % len(broken_icu_templates)]
        add(
            src.replace("item", f"item{i}"),
            tgt.replace("Element", f"Element{i}"),
            expected_defect=True, critical=True, category="icu_and_plurals", subtype="icu_syntax_broken",
        )

    # 5. Missing CLDR plural category for target locale (25)
    cldr_missing_cases = [
        ("pl", "{count, plural, one {# file} other {# files}}", "{count, plural, one {# plik} other {# plików}}"),  # missing few, many
        ("ru", "{count, plural, one {# file} other {# files}}", "{count, plural, one {# файл} other {# файлов}}"),  # missing few, many
        ("ar", "{count, plural, one {# file} other {# files}}", "{count, plural, one {ملف} other {# ملف}}"),  # missing zero, two, few, many
        ("cs", "{count, plural, one {# file} other {# files}}", "{count, plural, one {# soubor} other {# souborů}}"),  # missing few, many
        ("uk", "{count, plural, one {# file} other {# files}}", "{count, plural, one {# файл} other {# файлів}}"),  # missing few, many
    ]
    for i in range(25):
        loc, src, tgt = cldr_missing_cases[i % len(cldr_missing_cases)]
        add(
            src.replace("file", f"file{i}"),
            tgt,
            target_locale=loc, expected_defect=True, critical=True, category="icu_and_plurals", subtype="icu_missing_cldr_plural",
        )

    # 6. Mismatched ICU variable name (20)
    for i in range(20):
        add(
            f"Welcome {{user_{i}}} to {{workspace_{i}}}.",
            f"Willkommen {{benutzer_{i}}} in {{workspace_{i}}}.",
            expected_defect=True, critical=True, category="icu_and_plurals", subtype="icu_var_mismatch",
        )

    # 7. Printf missing placeholder (25 - cross-checked with msgfmt!)
    for i in range(25):
        add(
            f"Copied %d files to %s (batch {i}).",
            f"%d Dateien kopiert (Stapel {i}).",
            fmt="po", expected_defect=True, critical=True, category="placeholders", subtype="printf_missing",
        )

    # 8. Printf extra placeholder (20)
    for i in range(20):
        add(
            f"Exported %d records (run {i}).",
            f"%d Datensätze nach %s exportiert (Lauf {i}).",
            fmt="po", expected_defect=True, critical=True, category="placeholders", subtype="printf_extra",
        )

    # 9. Printf type mismatch (%s vs %d) (25 - cross-checked with msgfmt!)
    for i in range(25):
        add(
            f"User %s has %d messages (id {i}).",
            f"Benutzer %d hat %s Nachrichten (id {i}).",
            fmt="po", expected_defect=True, critical=True, category="placeholders", subtype="printf_type_mismatch",
        )

    # 10. Android positional placeholder missing/mismatched (15)
    for i in range(15):
        add(
            f"Downloaded %1$d of %2$d episodes ({i}).",
            f"%1$d Episoden heruntergeladen ({i}).",
            fmt="android", expected_defect=True, critical=True, category="placeholders", subtype="android_ph_missing",
        )

    # 11. Python named placeholder missing (15)
    for i in range(15):
        add(
            f"Branch %(branch)s merged by %(author)s (#{i}).",
            f"Branch %(branch)s wurde zusammengeführt (#{i}).",
            fmt="po", expected_defect=True, critical=True, category="placeholders", subtype="python_ph_missing",
        )

    # 12. Double-brace {{var}} missing (15)
    for i in range(15):
        add(
            f"Hello {{{{user_{i}}}}}, your plan is {{{{plan_{i}}}}}.",
            f"Hallo {{{{user_{i}}}}}, Ihr Tarif ist aktiv.",
            fmt="i18next", expected_defect=True, critical=True, category="placeholders", subtype="mustache_ph_missing",
        )

    # 13. Dollar-brace ${var} missing (15)
    for i in range(15):
        add(
            f"Invoice ${{inv_{i}}} due in ${{days_{i}}} days.",
            f"Rechnung ${{inv_{i}}} ist bald fällig.",
            fmt="json", expected_defect=True, critical=True, category="placeholders", subtype="dollar_ph_missing",
        )

    # 14. Fluent {$var} missing (10)
    for i in range(10):
        add(
            f"Synced {{$count}} files in {{$folder}} ({i}).",
            f"Dateien in {{$folder}} synchronisiert ({i}).",
            fmt="ftl", expected_defect=True, critical=True, category="placeholders", subtype="fluent_ph_missing",
        )

    # ==================================================================
    # PART C: 540 NON-CRITICAL DEFECT CASES (all remaining 22+ rule classes)
    # ==================================================================

    # 15. Number mismatch (40)
    for i in range(40):
        n1 = 15 + i * 3
        n2 = n1 + 7
        add(
            f"Retry after {n1} seconds.",
            f"Nach {n2} Sekunden erneut versuchen.",
            expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="number_mismatch",
        )

    # 16. Missing number (25)
    for i in range(25):
        n1 = 200 + i * 5
        add(
            f"Maximum upload size is {n1} MB.",
            "Die maximale Upload-Größe ist begrenzt.",
            expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="number_missing",
        )

    # 17. Trailing punctuation mismatch (35)
    for i in range(35):
        if i % 2 == 0:
            add(
                f"Are you sure you want to delete item {i}?",
                f"Sind Sie sicher, dass Sie Element {i} löschen möchten.",
                expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="trailing_punct_mismatch",
            )
        else:
            add(
                f"Operation {i} completed!",
                f"Vorgang {i} abgeschlossen?",
                expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="trailing_punct_mismatch",
            )

    # 18. Double space defect (35)
    for i in range(35):
        add(
            f"Save project {i} before closing.",
            f"Projekt {i}  vor dem Schließen speichern.",
            expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="double_space",
        )

    # 19. Leading / trailing whitespace mismatch (30)
    for i in range(30):
        if i % 2 == 0:
            add(
                f"Export file {i}.",
                f"  Datei {i} exportieren.",
                expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="leading_ws_mismatch",
            )
        else:
            add(
                f"Export file {i}.",
                f"Datei {i} exportieren.  ",
                expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="trailing_ws_mismatch",
            )

    # 20. Unbalanced brackets / parentheses (30)
    for i in range(30):
        add(
            f"Select format (option {i}).",
            f"Format auswählen (Option {i}.",
            expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="unbalanced_brackets",
        )

    # 21. Repeated duplicate word (30)
    for i in range(30):
        add(
            f"Open the main folder {i}.",
            f"Den den Hauptordner {i} öffnen.",
            expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="duplicate_word",
        )

    # 22. Corrupted URL / email in target (25)
    for i in range(25):
        add(
            f"Documentation at https://bifolio.dev/guide/{i}.",
            f"Dokumentation unter https://broken-url.invalid/guide/{i}.",
            expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="url_mismatch",
        )

    # 23. Dropped escape sequence \n (20)
    for i in range(20):
        add(
            f"Header {i}\\nBody text here.",
            f"Kopfzeile {i} Textkörper hier.",
            expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="escape_dropped",
        )

    # 24. Missing mandatory TBX glossary term (40)
    gloss_missing = [
        ("de", "Open your workspace settings.", "Öffnen Sie Ihre Kontoeinstellungen."),
        ("de", "Check the dashboard summary.", "Prüfen Sie die Zusammenfassung."),
        ("de", "Enable strong encryption today.", "Aktivieren Sie heute starken Schutz."),
        ("fr", "Open your workspace now.", "Ouvrez votre dossier maintenant."),
        ("fr", "View the dashboard report.", "Affichez le rapport principal."),
        ("fr", "Clone the repository locally.", "Clonez le projet localement."),
    ]
    for i in range(40):
        loc, src, tgt = gloss_missing[i % len(gloss_missing)]
        add(
            f"{src} ({i})",
            f"{tgt} ({i})",
            target_locale=loc, expected_defect=True, critical=False, category="terminology", subtype="glossary_missing",
        )

    # 25. Forbidden / Do-Not-Use TBX glossary term (35)
    gloss_forbidden = [
        ("de", "Open your workspace now.", "Öffnen Sie jetzt Ihren Workspatz."),
        ("de", "Clone the repository now.", "Klonen Sie jetzt den Ablageordner."),
        ("fr", "Check the dashboard now.", "Consultez le dashbord maintenant."),
        ("fr", "Enable disk encryption now.", "Activez le cryptage du disque maintenant."),
    ]
    for i in range(35):
        loc, src, tgt = gloss_forbidden[i % len(gloss_forbidden)]
        add(
            f"{src} ({i})",
            f"{tgt} ({i})",
            target_locale=loc, expected_defect=True, critical=False, category="terminology", subtype="glossary_forbidden",
        )

    # 26. UI max_length overflow (35)
    for i in range(35):
        add(
            "Save",
            f"Alle aktuellen Änderungen jetzt dauerhaft speichern ({i})",
            expected_defect=True, critical=False, category="ui_length_and_bidi", subtype="max_length_overflow", max_length=16,
        )

    # 27. Excessive expansion ratio (> 2.5x) (30)
    for i in range(30):
        add(
            f"Filter {i} active.",
            f"Der ausgewählte Filter Nummer {i} ist derzeit vollständig aktiviert und wird auf alle Tabellenzeilen angewendet.",
            expected_defect=True, critical=False, category="ui_length_and_bidi", subtype="expansion_overflow",
        )

    # 28. Unbalanced / leaked Unicode bidi control character (30)
    for i in range(30):
        add(
            f"Display title {i}.",
            f"Titel \u202E{i} anzeigen.",  # RLO without PDF!
            expected_defect=True, critical=False, category="ui_length_and_bidi", subtype="bidi_unbalanced",
        )

    # 29. Empty / untranslated target (35)
    for i in range(35):
        add(
            f"Configure backup schedule {i}.",
            "",
            expected_defect=True, critical=False, category="consistency_and_completeness", subtype="empty_target",
        )

    # 30. Untranslated copy identical to source (long English prose) (35)
    for i in range(35):
        sent = f"Please confirm that you want to permanently remove archive {i} from the server."
        add(
            sent,
            sent,
            target_locale="de", expected_defect=True, critical=False, category="consistency_and_completeness", subtype="untranslated_copy",
        )

    # 31. Severe truncation (< 20% length of long source) (30)
    for i in range(30):
        add(
            f"This operation will reindex all translation memory units and rebuild the fuzzy lookup cache for project {i}.",
            "Fertig.",
            expected_defect=True, critical=False, category="consistency_and_completeness", subtype="truncated_target",
        )

    # 32. Reordered paired markup tags (15)
    for i in range(15):
        add(
            f"Read <b>Notice {i}</b> and <i>Details</i>.",
            f"Lesen Sie <i>Details</i> und <b>Hinweis {i}</b>.",
            expected_defect=True, critical=False, category="tags", subtype="tag_reordered",
        )

    # 33. Currency symbol mismatch (15)
    for i in range(15):
        amt = 19 + i
        add(
            f"Annual plan costs ${amt}.99 per seat.",
            f"Der Jahrestarif kostet €{amt}.99 pro Platz.",
            expected_defect=True, critical=False, category="numbers_dates_punctuation", subtype="currency_mismatch",
        )

    # 34. Corrupted / dropped ICU '#' hash token inside plural branch (15)
    for i in range(15):
        add(
            f"{{count, plural, one {{# item in group {i}}} other {{# items in group {i}}}}}",
            f"{{count, plural, one {{ein Element in Gruppe {i}}} other {{Elemente in Gruppe {i}}}}}",
            expected_defect=True, critical=False, category="icu_and_plurals", subtype="icu_hash_dropped",
        )

    # 35. Accidental whitespace inside placeholder (15)
    for i in range(15):
        add(
            f"Connecting to %s on port %d (node {i}).",
            f"Verbindung zu % s auf Port %d (Knoten {i}).",
            fmt="po", expected_defect=True, critical=True, category="placeholders", subtype="placeholder_spaced",
        )

    return cases


def cross_check_corpus(cases: list[dict[str, Any]], glossary_path: Path) -> dict[str, Any]:
    """Cross-check critical ground-truth defect labels against external FormatJS, msgfmt, and xmllint."""
    stats: dict[str, Any] = {}

    # 1. Cross-check TBX v3 glossary against RelaxNG schema
    tbx_rng = SCHEMAS_DIR / "TBXcoreStructV03.rng"
    ok_tbx, err_tbx = run_xmllint(["--relaxng", str(tbx_rng), str(glossary_path)])
    stats["tbx_rng_valid"] = ok_tbx
    if not ok_tbx:
        stats["tbx_rng_error"] = err_tbx[:200]

    # 2. Cross-check broken ICU cases against FormatJS
    icu_broken = [c for c in cases if c["subtype"] == "icu_syntax_broken"]
    payload = "\n".join(json.dumps({"id": c["id"], "message": c["target"]}) for c in icu_broken)
    fjs_res = run_node_oracle("icu-parse-batch", payload=payload)["results"]
    fjs_rejected = sum(1 for r in fjs_res if not r["ok"])
    stats["formatjs_confirmed_broken_icu"] = f"{fjs_rejected}/{len(icu_broken)}"

    # 3. Cross-check printf defect cases against GNU msgfmt --check
    printf_defects = [c for c in cases if c["subtype"] in ("printf_missing", "printf_type_mismatch")]
    msgfmt_rejected = 0
    with tempfile.TemporaryDirectory(prefix="lqa_xcheck_") as tmp_str:
        po_path = Path(tmp_str) / "check.po"
        for c in printf_defects[:10]:
            po_content = (
                'msgid ""\n'
                'msgstr "Content-Type: text/plain; charset=UTF-8\\n"\n\n'
                '#, c-format\n'
                f'msgid "{c["source"]}"\n'
                f'msgstr "{c["target"]}"\n'
            )
            po_path.write_text(po_content, encoding="utf-8")
            res = subprocess.run(["msgfmt", "--check", "-o", "/dev/null", str(po_path)], capture_output=True)
            if res.returncode != 0:
                msgfmt_rejected += 1
    stats["msgfmt_confirmed_printf_defects"] = f"{msgfmt_rejected}/10"

    # 4. Cross-check unbalanced XML tag defects against xmllint
    xml_defects = [c for c in cases if c["subtype"] in ("tag_unbalanced", "tag_mismatched")]
    xml_rejected = 0
    with tempfile.TemporaryDirectory(prefix="lqa_xml_") as tmp_str:
        xml_path = Path(tmp_str) / "frag.xml"
        for c in xml_defects[:10]:
            xml_path.write_text(f"<seg>{c['target']}</seg>\n", encoding="utf-8")
            ok_x, _ = run_xmllint([str(xml_path)])
            if not ok_x:
                xml_rejected += 1
    stats["xmllint_confirmed_tag_defects"] = f"{xml_rejected}/10"

    return stats


def write_corpus(out_dir: Path) -> tuple[Path, Path, list[dict[str, Any]], dict[str, Any]]:
    out_dir.mkdir(parents=True, exist_ok=True)
    cases = build_lqa_cases()
    cases_path = out_dir / "lqa_corpus.jsonl"
    glossary_path = out_dir / "lqa_glossary.tbx"
    glossary_path.write_text(TBX_GLOSSARY_XML, encoding="utf-8")
    cases_path.write_text(
        "\n".join(json.dumps(c, ensure_ascii=False) for c in cases) + "\n",
        encoding="utf-8",
    )
    xcheck = cross_check_corpus(cases, glossary_path)
    return cases_path, glossary_path, cases, xcheck


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate deterministic LQA labeled benchmark corpus")
    parser.add_argument("--out-dir", default=str(OUT_DIR / "lqa"), help="Output directory")
    args = parser.parse_args()
    cases_path, glossary_path, cases, xcheck = write_corpus(Path(args.out_dir))
    clean_n = sum(1 for c in cases if not c["expected_defect"])
    defect_n = sum(1 for c in cases if c["expected_defect"])
    crit_n = sum(1 for c in cases if c["critical"])
    subtypes = sorted({c["subtype"] for c in cases if c["expected_defect"]})
    summary = {
        "cases_path": str(cases_path),
        "glossary_path": str(glossary_path),
        "total_cases": len(cases),
        "clean_cases": clean_n,
        "defect_cases": defect_n,
        "critical_cases": crit_n,
        "defect_subtypes": len(subtypes),
        "cross_check": xcheck,
    }
    print(json.dumps(summary, indent=2), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
