# Bifolio — Launch & Distribution Kit

Ready-to-post drafts and distribution checklist for Adam to review and publish manually. Every metric below comes directly from `docs/SCOREBOARD.md` (release `0.3.0`) and every incumbent price comes from `docs/PICK.md`. Live site: `https://bifolio.io` · Browser Studio: `https://bifolio.io/studio` · Team TMS: `https://bifolio.io/tms` · Releases: `https://github.com/Huckcity/bifolio/releases/latest`.

---

## 1. Show HN

**Title:** Show HN: Bifolio – Free local WASM XLIFF 2.1, CLDR 49 & 44-rule LQA workbench in Rust

**URL:** `https://bifolio.io/studio`

**First Comment / Body:**

Hi HN,

I built Bifolio, a local-first localization workbench, Translation Memory engine, ICU/Fluent validator, and 44-rule Localization QA tool written in Rust (`unsafe_code = "forbid"`, 56k lines across 11 crates). The same Rust engines compile to signed native binaries for macOS, Windows, and Linux and to a 1 MiB gzipped WebAssembly studio that runs completely inside your browser so NDA files stay on your disk.

Most localization teams get squeezed from two sides: desktop CAT tools locked to Windows (RWS Trados Studio ~$408/yr Freelance / ~$3,435+ Pro; memoQ €396/$436/yr) or cloud TMS subscriptions metered by hosted or processed words (Crowdin $75–$450/mo, Lokalise $144–$1,049/mo, Phrase TMS $1,245/mo Team). Bifolio runs natively on macOS, Linux, Windows, and in the browser with flat annual seat pricing and offline Ed25519 keys.

You can try it right now in the browser with seeded XLIFF 2.1, Trados `.sdlxliff`, Gettext `.po`, Mozilla Fluent `.ftl`, and Android `strings.xml` samples, edit segments side by side, watch live LQA findings update, apply 1-click fixes, and export the reconstructed native file without creating an account.

Every engine is checked headlessly by 7 independent external judges against public standards and real open-source corpora (reproducible via `bench/fetch_corpus.sh` and `python3 bench/scoreboard --full`):

- **OASIS XLIFF 2.1 & round-trip codecs (`bifolio-format`):** 51/51 valid accepted (`100.0%`), 157/157 invalid rejected (`100.0%`); 226/226 GNOME/GIMP/Git `.po` files clean under `msgfmt --check --strict` + `msgcmp`; 400/400 Mozilla Firefox `.ftl` files valid under `@fluent/syntax`; 127/127 Thunderbird/AntennaPod Android `strings.xml` valid; 1,500 TMX 1.4b TUs DTD-valid. Supports 19 formats including `.sdlxliff` and `.mqxliff`.
- **Unicode CLDR 49 & ICU/Fluent (`bifolio-icu`):** `100.0%` across `12,280/12,280` CLDR 49 cardinal and ordinal plural tests (all 334 locale groups), `545/545` agreement with `@formatjs/icu-messageformat-parser`, and `98/98` official Mozilla Fluent fixtures.
- **Fuzzy Translation Memory (`bifolio-tm`):** SQLite WAL + CSR trigram/bigram index + bit-parallel Myers edit distance. `4,935` TM lookups/sec on `105,000` OPUS TUs (`99.54%` Recall@5, Pearson `r = 0.9991` against an exact brute-force Levenshtein oracle).
- **LISA SRX 2.0 segmentation (`bifolio-srx`):** `srx20.xsd` valid, `99.903%` boundary F1 against Okapi Framework 1.48.0 across `2,574` EN/DE/FR/ES/JA/AR OPUS paragraphs at `26.23×` Okapi speed.
- **44-rule LQA & SARIF 2.1.0 (`bifolio-lqa`):** `100.0%` precision, `100.0%` recall, `100.0%` critical recall (`315/315`) on `1,322` labeled cases emitting OASIS SARIF 2.1.0 for GitHub Code Scanning.
- **Directory batch run (`bifolio-e2e`):** `5.61×` faster than Okapi `tikal.sh -x` on 16 Git `.po` files (`11.5 MiB`) with `26/26` externally validated outputs (`12,992` segments).
- **Parser fuzzing (`fuzz/`):** 8 libFuzzer + ASan targets completed a full **8-CPU-hour campaign (`59.49M` clean post-fix executions; `81.15M` total Wave 4 execs, 0 crashes/OOMs/timeouts)** after catching and fixing 5 real parser/DoS bugs (double-BOM Android slice panic, multibyte UTF-8 Fluent escape panic, unbounded CLDR exponent OOM, unbounded Fluent/ICU recursion stack overflow, and exponential glob brace-expansion DoS).

Licensing and downloads:

- Signed macOS (Apple Developer ID + notarised `.dmg` & CLI), Windows (Azure Trusted Signing `.msi`/`.exe` & CLI), and static Linux (`.deb`/`.AppImage` & musl CLI) installers are live on release `0.3.0`: https://github.com/Huckcity/bifolio/releases/latest
- Core engines, native Tauri v2 desktop app, CLI, WASM studio, and single-binary Axum + SQLite Team TMS server (`--static-dir`) are BSL 1.1 (free for open-source projects, non-commercial use, evaluation, single-file CLI checks, and browser studio up to 500 segments/file; converts to Apache 2.0 on 2030-12-03). Commercial tiers are Pro £290/yr (1 seat), Team £990/yr (5-seat packs, scaling up to 45 seats at checkout), and Site £3,900/yr (50 seats) with unlimited words and locales. GitHub Action and VS Code extension are MIT.
- Honest current status: VS Code Marketplace and GitHub Marketplace store listings are pending publisher verification (the `.vsix` ships directly on GitHub Releases today).

Browser Studio: https://bifolio.io/studio
Overview & Pricing: https://bifolio.io
Source & Benchmarks: https://github.com/Huckcity/bifolio

Happy to answer technical questions on XLIFF 2.1 round-trip skeletons, Myers bit-parallel TM scoring, or CLDR 49 plural edge cases.

---

## 2. r/translationTechnology

**Title:** Opening and QAing Trados `.sdlxliff` and memoQ `.mqxliff` natively on macOS and Linux (zero Windows VM, flat £290/yr seat pricing)

**Body:**

Sharing **Bifolio**, a cross-platform localization engineering, Translation Memory, and 44-rule LQA tool written in Rust that runs natively on macOS, Linux, Windows, and directly inside a local browser tab via WebAssembly.

Two recurring headaches pushed me to build it: spinning up a Windows VM on a Mac just to inspect, segment, or QA `.sdlxliff` and `.mqxliff` files, and paying cloud per-word tiers every time a software product adds more target locales.

What works today on release `0.3.0`:

- **Native Trados & memoQ package handling:** Opens and round-trips `.sdlxliff` (preserving `<sdl:seg-defs>` confirmation states, match percentages, locks, and `<sdl:cmt-defs>` comments) and `.mqxliff` (preserving `mq:status`, `mq:percent`, `mq:locked`, `mq:maxlengthchars`, and `<mq:comments>`), plus XLIFF 2.1/2.0/1.2, Gettext `.po`/`.pot`, Mozilla Fluent `.ftl`, Android `strings.xml`, Apple `.strings`/`.xcstrings`, JSON/i18next/ARB/YAML, `.properties`, TMX 1.4b, and TBX v3.
- **Zero-upload browser workbench:** You can test a seeded Trados `.sdlxliff` file or drop your own file into https://bifolio.io/studio — WebAssembly runs locally in your tab so NDA files stay on your machine.
- **LISA SRX 2.0 segmentation:** Valid `srx20.xsd` export matching Okapi Framework 1.48.0 default rules at `99.903%` boundary F1 across `2,574` EN/DE/FR/ES/JA/AR OPUS paragraphs at `26.23×` Okapi speed.
- **Local SQLite TMX 1.4b memory:** Imports `105,000` OPUS TUs in `392.5 ms`, exports DTD-valid TMX 1.4b, hits `4,935` lookups/sec (`99.54%` Recall@5 vs exact Levenshtein), and calculates standard CAT leverage bands (`101%` ICE, `100%`, `95–99%`, `85–94%`, `75–84%`, `50–74%`, new words).
- **44 deterministic LQA checks + MQM + SARIF 2.1.0:** Flags missing tags, broken ICU MessageFormat / CLDR 49 plurals (`100.0%` across `12,280` CLDR 49 tests), printf/named placeholders, numbers, URLs, TBX required/forbidden/DNT glossary terms, UI length limits, bidi balance, and consistency.
- **Batch extraction speed:** `5.61×` faster than Okapi `tikal.sh -x` on 16 Git `.po` files (`11.5 MiB`) with `100.0%` external validation pass.

Pricing and caveats:

- **Free (£0):** Browser studio up to 500 segments/file, single-file CLI inspect/extract/check, plus free open-source and non-commercial use under BSL 1.1 (converts to Apache 2.0 on 2030-12-03).
- **Commercial:** Flat annual seat pricing with offline Ed25519 keys and unlimited words/locales — Pro £290/yr (1 seat), Team £990/yr (5-seat packs, scaling up to 45 seats at checkout, includes single-binary Web CAT server), Site £3,900/yr (50 seats).
- **Honest limitations:** Binary `.sdltm`/`.sdltb` databases need to be exported from Trados to TMX/TBX before import. Native desktop installers (`.dmg`, `.msi`, `.deb`, `.AppImage`), signed CLI binaries, private Team TMS, and Browser Studio are all live today.

Try the browser studio (with a seeded `.sdlxliff` sample): https://bifolio.io/studio
Signed `0.3.0` desktop installers & CLI: https://github.com/Huckcity/bifolio/releases/latest
Trados comparison & migration guide: https://bifolio.io/vs-trados

Would appreciate feedback from anyone working with complex `.sdlxliff` or `.mqxliff` packages on macOS or Linux.

---

## 3. r/i18n & r/localization

**Title:** Catching broken CLDR 49 plurals, tags, and TBX glossary errors in GitHub PRs with SARIF 2.1.0 (free WASM checker + signed Rust CLI)

**Body:**

I built **Bifolio** to catch localization regressions before merge — missing CLDR plural forms, malformed ICU MessageFormat strings, broken printf/named placeholders, unbalanced HTML/XLIFF tags, and forbidden glossary terms — directly inside GitHub Pull Requests via OASIS SARIF 2.1.0 and in a free local browser workbench.

What it checks across 19 formats (XLIFF 2.1/2.0/1.2, SDLXLIFF, MQXLIFF, Gettext `.po`/`.pot`, Mozilla Fluent `.ftl`, Android `strings.xml`, Apple `.strings`/`.xcstrings`, JSON/i18next/ARB/YAML, `.properties`, TMX 1.4b, TBX v3):

- **Unicode CLDR 49 plural completeness:** Verified `100.0%` across `12,280/12,280` cardinal and ordinal test cases covering all 334 locale groups, plus `545/545` agreement with `@formatjs/icu-messageformat-parser` and `98/98` Mozilla Fluent syntax fixtures.
- **44 deterministic LQA rules:** Inline tag parity, ICU syntax and variable type matching, printf/named/positional placeholders, numbers/URLs/emails, TBX v3 required/forbidden/DNT terminology, character/pixel UI length limits, RTL bidi control balance, and cross-segment consistency. Scored `100.0%` precision, `100.0%` recall, and `100.0%` critical recall (`315/315`) on `1,322` labeled cases.
- **Inline PR annotations via SARIF 2.1.0:** Run `bifolio lqa locales/de.xlf --glossary brand.tbx --sarif reports/lqa.sarif` or wire the MIT-licensed GitHub Action (`plugins/github-action/`) to upload findings straight to GitHub Code Scanning.
- **Zero-upload browser studio:** Open https://bifolio.io/studio to test ICU plurals and LQA rules locally in WebAssembly with one-click fix suggestions and native file export (files stay on your device).
- **VS Code extension (MIT):** Live diagnostics and placeholder-preserving pseudo-localization on open and save (`.vsix` attached to GitHub Releases).

Free for open-source projects, evaluation, single-file CLI checks, and browser usage up to 500 segments/file (BSL 1.1 converting to Apache 2.0 on 2030-12-03; GitHub Action and VS Code plugin are MIT). Commercial team seats start at £290/yr flat with unlimited words and locales.

Browser Studio: https://bifolio.io/studio
ICU Plural Checker overview: https://bifolio.io/icu-plural-checker
Signed `0.3.0` desktop app, CLI & GitHub Action: https://github.com/Huckcity/bifolio

---

## 4. r/rust

**Title:** Bifolio: 56k-line Rust 2024 localization engine — Myers bit-parallel fuzzy TM at 4,935 lookups/sec on 105k OPUS TUs, 8 libFuzzer targets, native CLI + 1 MiB WASM

**Body:**

Sharing **Bifolio** (release `0.3.0`), an 11-crate Rust 2024 workspace + native Tauri v2 desktop app (`unsafe_code = "forbid"`, zero clippy warnings, `164/164` Rust tests passing across workspace and desktop) that implements a complete local-first localization stack: 19 lossless format codecs, LISA SRX 2.0 segmentation, ICU MessageFormat 1 & 2 + Unicode CLDR 49 plural evaluation, a fuzzy Translation Memory engine, a 44-rule LQA analyzer emitting SARIF 2.1.0, offline Ed25519 licensing, a `wasm-bindgen` browser studio, and a single-binary multi-tenant Axum + SQLite Team TMS server.

A few Rust architecture choices that paid off:

1. **Single frozen IR crate (`bifolio-core`) shared across CLI, WASM, and Axum:** All 7 engine crates depend strictly on `bifolio-core` with zero sibling coupling. The same Rust parser, ICU, TM, and LQA crates compile to signed native binaries (macOS Developer ID + notarised, Windows Azure Trusted Signing, static Linux musl) and a `1.03 MB` (`0.99 MiB`) gzipped WASM bundle (`3.52 MB` raw) powering https://bifolio.io/studio.
2. **CSR trigram/bigram candidate index + bit-parallel Myers edit distance (`bifolio-tm`):** Loading `105,000` unique `en -> fr` OPUS-GNOME/KDE4/Ubuntu TUs into SQLite WAL takes `392.5 ms`. Candidate pruning plus bit-parallel Myers scoring reaches **`4,935.1` lookups/sec** with **`99.54%` Recall@5** (`216/217`, Pearson `r = 0.9991`) measured against an exact brute-force Levenshtein oracle.
3. **8-target, 8-CPU-hour libFuzzer + ASan campaign (`fuzz/`):** Fuzzing `xliff2`, `po`, `android_xml`, `tmx_tbx`, `icu_mf1_mf2`, `fluent`, `srx`, and `sdl_mqxliff` for 1 full hour per target surfaced 5 genuine parser/DoS bugs before release:
   - `android.rs`: slice panic on double UTF-8 BOM input (fixed in `68f1da9`)
   - `fluent.rs`: multibyte UTF-8 boundary panic inside unicode escape parsing (fixed in `4ddb416`)
   - `cldr/mod.rs`: unbounded scientific-notation exponent causing OOM during plural operand parsing (fixed in `4ddb416`)
   - `fluent.rs` / `icu_mf1.rs`: unbounded recursion stack overflow on deeply nested `{` / tags (fixed in `03b402d`)
   - `project.rs`: exponential glob brace-expansion DoS on `"{a,b}".repeat(26)` (fixed in `5869c62`)
   All 5 have permanent regression unit tests, followed by **`59,494,307` (`59.49M`) clean post-fix executions** (8.00 CPU-hours, 0 crashes, 0 OOMs, 0 timeouts).
4. **7 black-box external judges (`bench/`):** Every engine runs through independent Python judges invoking `xmllint` (OASIS XLIFF 2.1 XSD, SRX 2.0 XSD, TMX 1.4b DTD, TBX v3 RNG), GNU `msgfmt --check --strict`, Okapi Framework 1.48.0, `cldr-core@49.0.0`, `@formatjs/icu-messageformat-parser`, and `@fluent/syntax`:
   - OASIS XLIFF 2.1: `51/51` valid (`100.0%`), `157/157` invalid rejected (`100.0%`)
   - SRX 2.0 vs Okapi: `99.903%` F1 (`2,574` paragraphs), **`26.23×`** faster
   - CLDR 49: `12,280/12,280` (`100.0%`), FormatJS: `545/545`, Fluent: `98/98`
   - LQA: `100.0%` P / `100.0%` R / `100.0%` critical recall (`315/315`) across `1,322` cases
   - Full directory batch run vs Okapi `tikal`: **`5.61×`** faster with `26/26` externally validated files (`12,992` segments)

Core crates are BSL 1.1 (free for OSS, non-commercial, evaluation, and Free-tier use; Apache 2.0 on 2030-12-03); GitHub Action, VS Code plugin, and benchmark generators are MIT.

Live WASM Studio: https://bifolio.io/studio
Source & Release `0.3.0`: https://github.com/Huckcity/bifolio

---

## 5. Awesome-List PRs & Directory Checklist

Actionable submission queue for Adam (zero automated posting performed):

| Target | Category / Placement | Proposed One-Line Entry / Positioning | Prerequisite |
|---|---|---|---|
| **awesome-i18n** (GitHub PR) | CLI Tools / Validators / CAT | `[Bifolio](https://bifolio.io) - Local-first Rust localization CLI, 44-rule LQA/SARIF checker, ICU/CLDR 49 plural validator, and browser WebAssembly XLIFF 2.1 studio.` | Open clean PR citing OASIS XLIFF 2.1 & CLDR 49 test coverage |
| **awesome-rust** (GitHub PR) | Applications -> Text / Localization | `[Bifolio](https://github.com/Huckcity/bifolio) - Cross-platform Rust localization workbench, fuzzy SQLite TM, SRX 2.0 segmenter, ICU/CLDR 49 engine, and WASM studio.` | Confirm awesome-rust contribution guidelines & license tag (BSL 1.1) |
| **AlternativeTo** | Alternatives to **RWS Trados Studio**, **memoQ**, **Lokalise**, **Crowdin**, **Phrase TMS** | Tag platforms: macOS, Linux, Windows, Web (local WASM). Highlight: native `.sdlxliff`/`.mqxliff` support without Windows VM, flat £290/yr seat pricing, unlimited words. | Upload `web/public/og-image.png` + Studio screenshot; link `https://bifolio.io/vs-trados` |
| **Visual Studio Marketplace** | Extension: `Bifolio LQA & ICU Diagnostics` (`plugins/vscode/`) | Live 44-rule LQA, CLDR 49 plural checks, and placeholder-preserving pseudo-localization for XLIFF, PO, Fluent, and Android XML. | Needs Adam (`#5`): publisher registration + `VSCE_PAT` |
| **GitHub Marketplace** | Action: `Bifolio Localization LQA (SARIF)` (`plugins/github-action/`) | Automated 44-rule LQA and CLDR 49 plural gate emitting OASIS SARIF 2.1.0 annotations on GitHub PRs. | Needs Adam (`#5`): click publish checkbox on GitHub release |
| **GitHub Topics** (`Huckcity/bifolio`) | Project discovery tags | Add: `xliff`, `xliff-editor`, `cat-tool`, `translation-memory`, `localization`, `i18n`, `icu-messageformat`, `cldr`, `sarif`, `rust`, `webassembly`, `lqa` | Set once in GitHub project settings |

---

## 6. 45-Second Browser & Terminal Demo Script

Use this exact sequence to capture a crisp 1080p MP4/GIF (1440×900 browser window, 2x scale, 30 fps) for Show HN, Reddit, and AlternativeTo listings:

- **0:00 – 0:06 (Landing -> Studio):** Open `https://bifolio.io/studio` in a clean browser window. Hover briefly over the `100% local WebAssembly — files never leave your browser` badge beside `Upload File`.
- **0:06 – 0:13 (Open Trados `.sdlxliff` natively):** Pick `trados-release.sdlxliff` from the sample selector. Pause 2 seconds so viewers see the facing-page folio segments (`§01`, `§02`, `§03`) with inline placeholder chips and live LQA defects on the right rail.
- **0:13 – 0:23 (Catch defect -> 1-click Apply fix):** Point to a critical ICU/tag/terminology issue card in the LQA rail (e.g. missing `{count}` placeholder or broken plural branch). Click **`Apply`** on the suggestion card and pause 2 seconds as the target segment updates inline, the issue clears, and the MQM score rises live.
- **0:23 – 0:30 (Native file export):** Click the vermilion **`Export Native File`** button to download the repaired `.sdlxliff` locally.
- **0:30 – 0:45 (Terminal CLI proof — optional split/cut):** Switch to a clean terminal (24pt JetBrains Mono, light paper theme) and run two fast commands:
  ```bash
  bifolio lqa locales/de.xlf --glossary terminology/brand.tbx --sarif reports/de.sarif --json
  bifolio tm-analyze locales/de.xlf --db tm/project.sqlite --json
  ```
  Hold 3 seconds on the structured JSON summary showing MQM score, SARIF output path, and CAT leverage bands (`101%` ICE through new words).
