# Bifolio Migration Guide

This guide documents step-by-step migration from RWS Trados Studio, memoQ, Phrase TMS, Lokalise, and Crowdin into Bifolio. Each section specifies exact CLI commands or `bifolio-sync` API entry points, what metadata is preserved, and known caveats.

> **CLI vs. Library Note:** `.sdlxliff`, `.mqxliff`, XLIFF 1.2/2.0/2.1, TMX 1.4b, TBX v3, PO, Fluent, Android XML, Apple `.strings`/`.xcstrings`, JSON/i18next/ARB, YAML, and `.properties` files are handled directly by the `bifolio` CLI today (`inspect`, `extract`, `reconstruct`, `roundtrip`, `tm-import`, `lqa`, `pipeline`). Multi-file project bundle importers (`import_lokalise_json`, `import_crowdin_bundle`, `parse_crowdin_yml`) and rich SDL/memoQ metadata round-trip emitters (`parse_sdlxliff`/`emit_sdlxliff`, `parse_mqxliff`/`emit_mqxliff`) are implemented and verified in `crates/bifolio-sync` (38/38 tests passing) and are scheduled to be exposed as a dedicated `bifolio migrate` CLI subcommand.

---

## 1. RWS Trados Studio (`.sdlxliff` + `.tmx` + `.tbx`)

### Step 1: Export Assets from Trados Studio

1. Locate the target-language `.sdlxliff` files inside your Trados project folder (typically `<Project>/<locale>/*.sdlxliff`), or unpack a `.sdlppx` project package (standard ZIP archive).
2. In Trados Studio **Translation Memories** view, export each `.sdltm` database to **TMX 1.4b** (`.tmx`).
3. If using MultiTerm glossaries, export termbases to **TBX** (`.tbx`).

### Step 2: Import Translation Memory into Bifolio SQLite TM

```bash
bifolio tm-import exports/trados-en-de.tmx --db tm/project.sqlite --json
```

Verify the exported TMX remains DTD-valid at any time:

```bash
bifolio tm-export --db tm/project.sqlite -o exports/verified.tmx --source en --target de --json
```

### Step 3: Inspect, Validate, and Convert `.sdlxliff`

```bash
# Inspect SDLXLIFF structure and segment counts
bifolio inspect package/de-DE/manual.docx.sdlxliff --format sdlxliff --json

# Run all 44 LQA checks against your TBX glossary and emit SARIF 2.1.0
bifolio lqa package/de-DE/manual.docx.sdlxliff --format sdlxliff --glossary exports/brand.tbx --sarif reports/manual.sarif --json

# Extract to standard OASIS XLIFF 2.1 for Bifolio TMS or downstream pipelines
bifolio extract package/de-DE/manual.docx.sdlxliff --format sdlxliff -o work/manual.xlf --json

# Lossless SDLXLIFF round-trip check (for returning translated packages to a Trados agency)
bifolio roundtrip package/de-DE/manual.docx.sdlxliff --format sdlxliff -o delivery/manual.docx.sdlxliff --json
```

For full SDL segment-definition and comment fidelity in Rust automation, `bifolio_sync::migrate::{parse_sdlxliff, emit_sdlxliff}` reads and writes `<sdl:seg-defs>` and `<sdl:cmt-defs>`.

### Preserved Metadata and Caveats (Trados Studio)

- **Preserved:**
  - `<seg-source>` and `<target>` segmented `<mrk mtype="seg" mid="...">` alignment
  - `<sdl:seg-defs>` confirmation status (`Draft`, `Translated`, `RejectedTranslation`, `ApprovedTranslation`, `RejectedSignOff`, `ApprovedSignOff`) mapped to `SegmentState` and `sub_state` (`sdl:<conf>`)
  - Match percentage (`percent`), match origin (`tm`, `mt`, `auto-propagated`, `interactive`), `origin-system`, `text-match`, and `locked` flags
  - `<sdl:cmt-defs>` segment comments (author `user`, `date`, `severity`, and comment body) linked via `sdl:cid`
  - Inline markup tags (`<g>`, `<x>`, `<ph>`, `<bpt>`, `<ept>`)
- **Caveats:**
  - Binary `.sdltm` SQLite schemas and `.sdltb` MultiTerm databases must be exported to TMX 1.4b and TBX first; Bifolio does not read proprietary binary `.sdltm`/`.sdltb` files directly.
  - Proprietary Trados binary embedded dependency files (`<internal-file form="base64">` inside `<reference>`) are not unpacked by Bifolio; return `.sdlxliff` files into the original Trados project if final `.docx`/`.idml` layout generation must be run by Trados filters.
  - Trados QA Checker custom regex profiles are not automatically converted; configure equivalent LQA rules and thresholds in `bifolio.toml`.

---

## 2. memoQ (`.mqxliff` + `.tmx` + `.tbx`)

### Step 1: Export Bilingual Files and Assets from memoQ

1. In memoQ, export documents as **memoQ XLIFF** (`.mqxliff`) or extract `.mqxliff` files from a `.mqxlz` archive (ZIP container).
2. Export memoQ translation memories to **TMX 1.4b** (`.tmx`) and term bases to **TBX** (`.tbx`).

### Step 2: Import TM and Process `.mqxliff`

```bash
# Import TMX 1.4b into SQLite TM
bifolio tm-import exports/memoq-en-fr.tmx --db tm/project.sqlite --json

# Inspect and run LQA on .mqxliff
bifolio inspect exports/guide.mqxliff --format mqxliff --json
bifolio lqa exports/guide.mqxliff --format mqxliff --glossary exports/terms.tbx --sarif reports/guide.sarif --json

# Extract to OASIS XLIFF 2.1 or round-trip back to .mqxliff
bifolio extract exports/guide.mqxliff --format mqxliff -o work/guide.xlf --json
bifolio roundtrip exports/guide.mqxliff --format mqxliff -o delivery/guide.mqxliff --json
```

In Rust tooling, `bifolio_sync::migrate::{parse_mqxliff, emit_mqxliff}` performs full memoQ namespace attribute preservation.

### Preserved Metadata and Caveats (memoQ)

- **Preserved:**
  - `mq:status` (e.g., `NotStarted`, `PartiallyEdited`, `ManuallyConfirmed`, `Reviewer1Confirmed`, `Reviewer2Confirmed`, `Locked`) mapped to `SegmentState` and `sub_state` (`mq:<status>`)
  - `mq:percent` match scores and `mq:locked` segment locks
  - `mq:maxlengthchars` mapped directly to `TranslationUnit.max_length` so LQA rule `LQA-LEN-001` enforces memoQ character limits automatically
  - `<mq:comments>` comment bodies, creation timestamps (`mq:comment_created`), and severities (`mq:comment_severity`)
  - Inline tags and unit-level `mq:*` attributes
- **Caveats:**
  - Unpack `.mqxlz` archives (`unzip file.mqxlz`) before passing the inner `.mqxliff` file to the CLI.
  - memoQ LiveDocs corpora must be exported as TMX or paired source/target text files (which can be re-aligned with `bifolio_sync::align::align_parallel_texts`).
  - memoQ-specific skeleton binary attachments inside `.mqxlz` are not reconstructed into proprietary DTP formats outside memoQ.

---

## 3. Phrase TMS (formerly Memsource)

Phrase TMS exports standard **MXLIFF** (XLIFF 1.2 with `m:*` extensions), **XLIFF 2.0/2.1**, **TMX 1.4b**, **TBX**, and native software formats (`.po`, `.ftl`, Android `strings.xml`, Apple `.strings`/`.xcstrings`, JSON/i18next/YAML).

### Step 1: Export from Phrase TMS

1. Export translation memories as **TMX 1.4b** and term bases as **TBX**.
2. Download project files either as **XLIFF 1.2 / 2.0** (for bilingual review state) or as **completed target native files** alongside your repository's source files.

### Step 2: Import into Bifolio

```bash
# Import TMX into SQLite TM
bifolio tm-import exports/phrase-tm.tmx --db tm/project.sqlite --json

# Validate and convert exported XLIFF 1.2 or XLIFF 2.0 files
bifolio inspect exports/app.xlf --format xliff12 --json
bifolio extract exports/app.xlf --format xliff12 -o work/app.xlf --json

# Run LQA and CAT leverage analysis against the imported TM and TBX glossary
bifolio tm-analyze work/app.xlf --db tm/project.sqlite --json
bifolio lqa work/app.xlf --glossary exports/phrase-tb.tbx --sarif reports/phrase-lqa.sarif --json
```

If migrating a Phrase Strings software repository (JSON, YAML, Android XML, Apple `.strings`, PO, Fluent), point `bifolio pipeline` or `bifolio.toml` directly at your Git repository's locale directories so Git remains the source of truth.

### Preserved Metadata and Caveats (Phrase TMS)

- **Preserved:**
  - Standard XLIFF 1.2 / 2.0 source, target, segment IDs, `<note>` elements, inline `<g>`/`<ph>`/`<x>`/`<pc>`/`<ec>`/`<sc>` tags, TMX 1.4b units, and TBX v3 terminology
  - Native software file formatting, comments, keys, and plurals when working directly from repository files
- **Caveats:**
  - Phrase-proprietary `.mxliff` attributes (`m:confirmed`, `m:locked`, `m:score`, `m:tunit-metadata`) are parsed as generic XLIFF 1.2 metadata; verify locked-segment rules if strict lock carry-over is required.
  - Phrase workflow step assignments and vendor pricing tables are not imported; configure roles (`admin`, `manager`, `reviewer`, `translator`) directly in `bifolio-server`.

---

## 4. Lokalise (JSON Key Export)

### Step 1: Export Project from Lokalise

1. In Lokalise, open **Download** -> select **Lokalise JSON** (key-value or structured key export including translations, plural forms, descriptions, character limits, screenshots/context notes, and platform tags) or download native per-locale bundles (JSON, i18next, ARB, Android XML, Apple `.strings`/`.xcstrings`, YAML).
2. Export any project translation memories as **TMX 1.4b** and glossaries as **TBX** (or CSV converted to TBX).

### Step 2: Migrate via `bifolio-sync` and Verify with CLI

`bifolio_sync::migrate::import_lokalise_json` parses a Lokalise JSON key export and produces a `MigrationBundle` containing:
- A generated `ProjectManifest` (`bifolio.toml` via `emit_bifolio_toml`) with `[migration]` provenance (`origin_tool = "lokalise"`), detected `target_locales`, and `[[files]]` mappings
- One `bifolio_core::Document` per target locale
- A `MigrationReport` summarizing units, segments, translated/reviewed/locked counts, plural units, comments, and warnings

Once files and `bifolio.toml` are emitted to your repository, run the CLI checks:

```bash
# Inspect and validate every migrated JSON / i18next / ARB / XLIFF file
bifolio inspect locales/de/messages.json --format json --json
bifolio lqa locales/de/messages.json --format json --glossary terminology/brand.tbx --sarif reports/de.sarif --json

# Or run the full directory pipeline with your exported TMX
bifolio pipeline locales/ --tm exports/lokalise.tmx --glossary terminology/brand.tbx --out dist/ --sarif reports/pipeline.sarif --json
```

### Preserved Metadata and Caveats (Lokalise)

- **Preserved:**
  - Key names, per-locale translations, and review/verified states
  - CLDR plural forms (`zero`, `one`, `two`, `few`, `many`, `other`) mapped to `PluralForms`
  - Character limits (`char_limit`) mapped to `TranslationUnit.max_length` (enforced by `LQA-LEN-001`)
  - Descriptions, context notes, screenshot labels, and platform tags preserved as `Note` entries and unit metadata
  - `[migration]` provenance block recorded in `bifolio.toml`
- **Caveats:**
  - Lokalise screenshot binary images are not downloaded automatically; screenshot names/URLs are stored as text notes.
  - Lokalise custom placeholder conversion presets (e.g., Universal Placeholders `[%s]`) should be disabled during Lokalise export so native format placeholders (`%s`, `%1$s`, `{name}`, ICU) remain intact for Bifolio's `LQA-PH-*` and `LQA-ICU-*` checks.

---

## 5. Crowdin (`crowdin.yml` + Export Bundles)

### Step 1: Export from Crowdin

1. Copy your existing `crowdin.yml` (or `crowdin.yaml`) from the repository root.
2. Export your Crowdin translations bundle (JSON, XLIFF 1.2/2.0, PO, Fluent, Android XML, Apple `.strings`) plus any project TM (`.tmx`) and glossary (`.tbx`).

### Step 2: Convert `crowdin.yml` and Import Bundle

`bifolio_sync::migrate::parse_crowdin_yml` and `import_crowdin_bundle` translate Crowdin's configuration and bundle into a Bifolio `MigrationBundle`:

- Crowdin path placeholders in `translation:` are converted automatically by `crowdin_pattern_to_bifolio`:
  - `%two_letters_code%` / `%language%` -> `{language}`
  - `%locale%` / `%locale_with_underscore%` / `%android_code%` / `%osx_locale%` -> `{locale}`
  - `%original_file_name%` -> `{filename}`
  - `%file_name%` -> `{stem}`
  - `%file_extension%` -> `{ext}`
- `ignore:` globs and `export_only_approved` / `skip_untranslated_strings` flags map into `[[files]]` entries in `bifolio.toml`.

After writing the generated `bifolio.toml` and locale files to disk, verify with the CLI:

```bash
# Import Crowdin TMX export into SQLite TM
bifolio tm-import exports/crowdin-tm.tmx --db tm/project.sqlite --json

# Run LQA and SARIF generation across your locale directory
bifolio pipeline locales/ --tm tm/project.sqlite --glossary exports/crowdin-glossary.tbx --out dist/ --sarif reports/crowdin-migration.sarif --json
```

### Preserved Metadata and Caveats (Crowdin)

- **Preserved:**
  - `project_id`, `base_path`, `files` source/translation mappings, `ignore` patterns, and `export_only_approved` settings
  - JSON and embedded XLIFF 1.2 / 2.0 translation units, states, notes, and inline tags
  - Crowdin TMX 1.4b and TBX exports via `bifolio tm-import` and `--glossary`
- **Caveats:**
  - Crowdin-specific custom language mapping tables (`languages_mapping` in `crowdin.yml`) should be reviewed against canonical BCP-47 tags in `bifolio.toml` (`project.target_locales`).
  - Crowdin QA check settings and workflow voting counts are not imported; configure deterministic thresholds under `[lqa]` and `[ci]` in `bifolio.toml`.
  - If you previously ran the Crowdin GitHub Action, replace it with `Huckcity/bifolio/plugins/github-action@v0.1.0` (see [docs/MANUAL.md](./MANUAL.md#7-github-action-and-vs-code-extension)).
