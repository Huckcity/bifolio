import type { MemoryCandidate } from "./wasm";

export interface DemoFileSpec {
  id: string;
  filename: string;
  label: string;
  formatLabel: string;
  sourceLocale: string;
  targetLocale: string;
  summary: string;
  content: string;
}

export const DEMO_TBX_GLOSSARY = `<?xml version="1.0" encoding="UTF-8"?>
<tbx type="TBX-Basic" style="dca" xml:lang="en" xmlns="urn:iso:std:iso:30042:ed-2">
  <tbxHeader>
    <fileDesc>
      <titleStmt>
        <title>Bifolio Core UI Termbase (EN-DE)</title>
      </titleStmt>
    </fileDesc>
  </tbxHeader>
  <text>
    <body>
      <conceptEntry id="c-workspace">
        <descrip type="subjectField">UI</descrip>
        <langSec xml:lang="en">
          <termSec><term>workspace</term></termSec>
        </langSec>
        <langSec xml:lang="de">
          <termSec>
            <term>Arbeitsbereich</term>
            <termNote type="administrativeStatus">preferredTerm-admn-sts</termNote>
          </termSec>
          <termSec>
            <term>Workspatz</term>
            <termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>
          </termSec>
        </langSec>
      </conceptEntry>
      <conceptEntry id="c-glossary">
        <descrip type="subjectField">CAT</descrip>
        <langSec xml:lang="en">
          <termSec><term>glossary</term></termSec>
        </langSec>
        <langSec xml:lang="de">
          <termSec>
            <term>Terminologie</term>
            <termNote type="administrativeStatus">preferredTerm-admn-sts</termNote>
          </termSec>
          <termSec>
            <term>Wortliste</term>
            <termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>
          </termSec>
        </langSec>
      </conceptEntry>
      <conceptEntry id="c-archive">
        <descrip type="subjectField">Storage</descrip>
        <langSec xml:lang="en">
          <termSec><term>backup archive</term></termSec>
        </langSec>
        <langSec xml:lang="de">
          <termSec>
            <term>Sicherungsarchiv</term>
            <termNote type="administrativeStatus">preferredTerm-admn-sts</termNote>
          </termSec>
        </langSec>
      </conceptEntry>
    </body>
  </text>
</tbx>`;

export const DEMO_TM_CANDIDATES: MemoryCandidate[] = [
  {
    id: "tm-101",
    source: "Open workspace and verify {count} translation files before release.",
    target: "Arbeitsbereich öffnen und {count} Übersetzungsdateien vor der Freigabe prüfen.",
    domain: "UI",
    origin: "tm",
  },
  {
    id: "tm-102",
    source: "Save changes to your workspace glossary.",
    target: "Änderungen in Ihrer Arbeitsbereich-Terminologie speichern.",
    domain: "CAT",
    origin: "tm",
  },
  {
    id: "tm-103",
    source: "{count, plural, one {# file queued for export} other {# files queued for export}}",
    target: "{count, plural, one {# Datei für den Export vorgemerkt} other {# Dateien für den Export vorgemerkt}}",
    domain: "UI",
    origin: "tm",
  },
  {
    id: "tm-104",
    source: "Export bilingual review sheet as HTML or TSV.",
    target: "Zweisprachiges Prüfblatt als HTML oder TSV exportieren.",
    domain: "CAT",
    origin: "tm",
  },
  {
    id: "tm-105",
    source: "Backup archive %s completed with %d warnings.",
    target: "Sicherungsarchiv %s mit %d Warnungen abgeschlossen.",
    domain: "Storage",
    origin: "tm",
  },
  {
    id: "tm-106",
    source: "Synchronize %1$s bookmarks across %2$d devices.",
    target: "%1$s Lesezeichen auf %2$d Geräten synchronisieren.",
    domain: "Sync",
    origin: "tm",
  },
  {
    id: "tm-107",
    source: "Your offline licence key is valid until {expiry}.",
    target: "Ihr Offline-Lizenzschlüssel ist gültig bis {expiry}.",
    domain: "Billing",
    origin: "tm",
  },
  {
    id: "tm-108",
    source: "Delete temporary snapshot from local disk.",
    target: "Temporären Schnappschuss von der lokalen Festplatte löschen.",
    domain: "Storage",
    origin: "tm",
  },
  {
    id: "tm-109",
    source: "Open project settings to configure SRX segmentation rules.",
    target: "Projekteinstellungen öffnen, um SRX-Segmentierungsregeln festzulegen.",
    domain: "CAT",
    origin: "tm",
  },
  {
    id: "tm-110",
    source: "Connected to sync account as { $email }.",
    target: "Mit dem Sync-Konto als { $email } verbunden.",
    domain: "Sync",
    origin: "tm",
  },
  {
    id: "tm-111",
    source: "Save all {count} glossary updates in your workspace before delivery.",
    target: "Alle {count} Terminologie-Änderungen vor der Übergabe im Arbeitsbereich speichern.",
    domain: "Trados",
    origin: "tm",
  },
];

export const DEMO_FILES: DemoFileSpec[] = [
  {
    id: "xliff",
    filename: "checkout-flow.xlf",
    label: "checkout-flow.xlf",
    formatLabel: "OASIS XLIFF 2.1",
    sourceLocale: "en-US",
    targetLocale: "de-DE",
    summary: "Bilingual XLIFF 2.1 file with inline tags, ICU plural, missing variable, and forbidden glossary term.",
    content: `<?xml version="1.0" encoding="UTF-8"?>
<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="de-DE">
  <file id="f1" original="ui/checkout-flow.ftl">
    <unit id="u1" name="workspace.verify">
      <segment id="s1" state="translated">
        <source>Open workspace and verify {count} files before release.</source>
        <target>Workspatz öffnen und Dateien vor der Freigabe prüfen.</target>
      </segment>
    </unit>
    <unit id="u2" name="export.queue">
      <segment id="s2" state="translated">
        <source>{count, plural, one {# file queued for export} other {# files queued for export}}</source>
        <target>{count, plural, one {# Datei für den Export vorgemerkt} other {# Dateien für den Export vorgemerkt}}</target>
      </segment>
    </unit>
    <unit id="u3" name="glossary.save">
      <segment id="s3" state="translated">
        <source>Save changes to your workspace glossary.</source>
        <target>Änderungen in Ihrer Wortliste im Arbeitsbereich speichern.</target>
      </segment>
    </unit>
    <unit id="u4" name="review.export">
      <segment id="s4" state="translated">
        <source>Export bilingual review sheet as <pc id="1">HTML</pc> or <pc id="2">TSV</pc>.</source>
        <target>Zweisprachiges Prüfblatt als HTML oder TSV exportieren.</target>
      </segment>
    </unit>
    <unit id="u5" name="licence.expiry">
      <segment id="s5" state="translated">
        <source>Your offline licence key is valid until {expiry}.</source>
        <target>Ihr Offline-Lizenzschlüssel ist gültig bis {expiry}.</target>
      </segment>
    </unit>
    <unit id="u6" name="backup.status">
      <segment id="s6" state="initial">
        <source>Backup archive ready for local verification.</source>
        <target></target>
      </segment>
    </unit>
  </file>
</xliff>`,
  },
  {
    id: "sdlxliff",
    filename: "trados-release.sdlxliff",
    label: "trados-release.sdlxliff",
    formatLabel: "Trados SDLXLIFF",
    sourceLocale: "en-US",
    targetLocale: "de-DE",
    summary: "RWS Trados Studio SDLXLIFF package with SDL segment states, match percentages, inline tags, and LQA defects.",
    content: `<?xml version="1.0" encoding="UTF-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
  <file original="release-guide.docx" source-language="en-US" target-language="de-DE" datatype="plaintext">
    <body>
      <trans-unit id="tu-1">
        <source>Save all {count} glossary updates in your workspace before delivery.</source>
        <seg-source><mrk mtype="seg" mid="1">Save all {count} glossary updates in your workspace before delivery.</mrk></seg-source>
        <target><mrk mtype="seg" mid="1">Alle Wortliste-Änderungen vor der Übergabe im Arbeitsbereich speichern.</mrk></target>
        <sdl:seg-defs><sdl:seg id="1" conf="Translated" percent="87"/></sdl:seg-defs>
      </trans-unit>
      <trans-unit id="tu-2">
        <source>Verify all package checksums before final sign-off.</source>
        <seg-source><mrk mtype="seg" mid="2">Verify all package checksums before final sign-off.</mrk></seg-source>
        <target><mrk mtype="seg" mid="2">Alle Paket-Prüfsummen vor der Endabnahme prüfen.</mrk></target>
        <sdl:seg-defs><sdl:seg id="2" conf="ApprovedTranslation" percent="100"/></sdl:seg-defs>
      </trans-unit>
      <trans-unit id="tu-3">
        <source>Open workspace settings to export a bilingual review sheet.</source>
        <seg-source><mrk mtype="seg" mid="3">Open workspace settings to export a bilingual review sheet.</mrk></seg-source>
        <target><mrk mtype="seg" mid="3">Workspatz-Einstellungen öffnen, um ein zweisprachiges Prüfblatt zu exportieren.</mrk></target>
        <sdl:seg-defs><sdl:seg id="3" conf="Draft" percent="74"/></sdl:seg-defs>
      </trans-unit>
      <trans-unit id="tu-4">
        <source>Keep your offline backup archive on local storage.</source>
        <seg-source><mrk mtype="seg" mid="4">Keep your offline backup archive on local storage.</mrk></seg-source>
        <target><mrk mtype="seg" mid="4">Bewahren Sie Ihr Offline-Sicherungsarchiv auf lokalem Speicher auf.</mrk></target>
        <sdl:seg-defs><sdl:seg id="4" conf="ApprovedTranslation" percent="100"/></sdl:seg-defs>
      </trans-unit>
    </body>
  </file>
</xliff>`,
  },
  {
    id: "fluent",
    filename: "firefox-sync.ftl",
    label: "firefox-sync.ftl",
    formatLabel: "Mozilla Fluent .ftl",
    sourceLocale: "en-US",
    targetLocale: "de-DE",
    summary: "Mozilla Fluent 1.0 resource with brand terms, variable references, and plural selectors.",
    content: `# Browser Sync account strings
-brand-name = Bifolio Studio

sync-connected = Connected to { -brand-name } as { $email }.
sync-devices-count =
    { $count ->
        [one] Synchronizing { $count } connected device.
       *[other] Synchronizing { $count } connected devices.
    }
sync-save-glossary = Save local glossary changes before signing out.
sync-backup-note = Keep your recovery key in a local backup archive.
`,
  },
  {
    id: "po",
    filename: "gnome-backup.po",
    label: "gnome-backup.po",
    formatLabel: "GNU Gettext .po",
    sourceLocale: "en",
    targetLocale: "de",
    summary: "GNU Gettext catalog with printf specifiers (%s, %d) and intentional placeholder mismatch.",
    content: `msgid ""
msgstr ""
"Project-Id-Version: gnome-backup 4.2\\n"
"Language: de\\n"
"MIME-Version: 1.0\\n"
"Content-Type: text/plain; charset=UTF-8\\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\\n"

#: src/archive.c:114
#, c-format
msgid "Backup archive %s completed with %d warnings."
msgstr "Sicherungsarchiv %s mit Warnungen abgeschlossen."

#: src/archive.c:142
msgid "Delete temporary snapshot from local disk."
msgstr "Temporären Schnappschuss von der lokalen Festplatte löschen."

#: src/workspace.c:88
msgid "Open project settings to configure SRX segmentation rules."
msgstr "Projekteinstellungen öffnen, um SRX-Segmentierungsregeln festzulegen."
`,
  },
  {
    id: "android",
    filename: "strings.xml",
    label: "strings.xml",
    formatLabel: "Android XML",
    sourceLocale: "en",
    targetLocale: "de",
    summary: "Android resource XML with positional format placeholders (%1$s, %2$d).",
    content: `<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="app_name">Bifolio Mobile</string>
    <string name="sync_bookmarks">Synchronize %1$s bookmarks across %2$d devices.</string>
    <string name="workspace_title">Local workspace</string>
    <string name="export_done">Exported %1$d segments to XLIFF 2.1.</string>
</resources>`,
  },
];

export const DEFAULT_ICU_SAMPLE = `{count, plural,
  =0 {No segments pending review in {project}.}
  one {# segment pending review in {project}.}
  other {# segments pending review in {project}.}
}`;

export const DEFAULT_FLUENT_SAMPLE = `# Mozilla Fluent 1.0 sample resource
-product-name = Bifolio

welcome-banner =
    Welcome to { -product-name }, { $translator }.
    .tooltip = Local-first translation workbench

pending-files =
    { $count ->
        [0] All localization files are verified.
        [one] { $count } file requires review.
       *[other] { $count } files require review.
    }
`;

export const DEFAULT_SRX_SAMPLES: Record<string, string> = {
  "en-US":
    "Dr. Smith exported 3.5 MB from v2.1 on Monday. The XLIFF archive validated cleanly! Did Prof. Patel review Fig. 4 before release?",
  "de-DE":
    "Dr. Müller prüfte am 12. Mai ca. 450 Segmente. Danach exportierte er das Sicherungsarchiv! Wurde z. B. das Glossar geprüft?",
  "fr-FR":
    "M. Dupont a vérifié env. 300 segments à 14 h 30. Le fichier XLIFF est valide ! Avez-vous relu l'annexe n° 2 ?",
  "ja-JP":
    "佐藤博士はXLIFFファイルを検証しました。すべてのセグメントが正しく分割されています！次の手順へ進みますか？",
  "ar-SA":
    "قام الفريق بمراجعة ملفات الترجمة بنجاح. هل تم التحقق من صيغ الجمع؟ النتائج جاهزة للتصدير.",
};
