# Bifolio Launch Drafts

Ready-to-post drafts for public launch channels (for operator review/posting — never auto-posted). Every benchmark figure below is sourced from `docs/SCOREBOARD.md` (`a4840a0`, `2026-12-03`) and every incumbent price is sourced from `docs/PICK.md`. Live site: `https://bifolio.io`, licence service: `https://licence.bifolio.io`.

---

## 1. Show HN

**Title:** Show HN: Bifolio – Local-first Rust localization, CAT/TM, ICU/Fluent, and LQA engine

**Body:**

Hi HN,

I built Bifolio, a local-first localization engineering, translation memory (CAT), ICU/Fluent analysis, and automated Localization QA (LQA) platform written in Rust (`unsafe_code = "forbid"`, 56k lines of Rust across 11 crates) plus a React/Vite WebAssembly browser studio compiled from the same engines.

Most software localization teams end up split between Windows-only desktop CAT tools (RWS Trados Studio ~$408/yr Freelance / ~$3,435+ Pro; memoQ €396/$436/yr) and cloud TMS subscriptions metered by hosted or processed words (Crowdin $75–$450/mo, Lokalise $144–$1,049/mo, Phrase TMS $1,245/mo Team). Bifolio runs natively on Linux, macOS, Windows, and in the browser via WASM, with flat annual seat licensing and offline Ed25519 keys.

What is included:

- `bifolio-format`: Lossless skeleton-preserving codecs for XLIFF 2.1/2.0/1.2, SDLXLIFF, MQXLIFF, GNU Gettext PO/POT, Mozilla Fluent `.ftl`, Android `strings.xml`, Apple `.strings`/`.xcstrings`, JSON/i18next/ARB/YAML, `.properties`, TMX 1.4b, and TBX v3.
- `bifolio-srx`: LISA SRX 2.0 XML parser/exporter and multilingual sentence segmenter.
- `bifolio-icu`: ICU MessageFormat 1 & 2 parser, full Unicode CLDR 49 cardinal and ordinal plural evaluator, Fluent `.ftl` parser, and placeholder-preserving pseudo-localization.
- `bifolio-tm`: SQLite WAL translation memory with a CSR trigram/bigram candidate index and bit-parallel Myers edit distance.
- `bifolio-lqa`: 44 deterministic LQA rules across 7 categories (inline tags, ICU/plurals, placeholders, numbers/URLs/punctuation, TBX glossary enforcement, UI length/bidi, consistency) emitting MQM scores and OASIS SARIF 2.1.0 for GitHub Code Scanning.
- `bifolio-server`: Single-binary multi-tenant Axum + SQLite WAL TMS server with RBAC (`admin`/`manager`/`reviewer`/`translator`) and project-scoped WebSocket collaboration.
- `plugins/`: MIT-licensed GitHub Action and VS Code diagnostics extension.

Every engine is verified locally against external validators, reference parsers, and real open-source corpora (reproducible via `bench/fetch_corpus.sh` and `python3 bench/scoreboard --full`):

- OASIS XLIFF 2.1 conformance suite: 51/51 valid accepted (100.0%), 157/157 invalid rejected (100.0%).
- Round-trip external validation: 226/226 GNOME/GIMP/Git `.po` files clean under `msgfmt --check --strict` + `msgcmp`, 400/400 Mozilla Firefox `.ftl` files clean under `@fluent/syntax`, 127/127 Thunderbird/AntennaPod Android `strings.xml` files valid, 1,500 TMX 1.4b TUs DTD-valid.
- SRX 2.0 segmentation vs Okapi Framework 1.48.0 across 2,574 EN/DE/FR/ES/JA/AR OPUS paragraphs: 99.903% boundary F1 at 27.26x Okapi speed (`srx20.xsd` valid).
- CLDR 49 plurals/ordinals: 12,280/12,280 vectors (100.0%); FormatJS ICU agreement: 545/545 (100.0%); Mozilla Fluent syntax fixtures: 98/98 (100.0%).
- Translation Memory on 105,000 OPUS-GNOME/KDE4/Ubuntu TUs: 99.54% Recall@5 against an exact brute-force Levenshtein oracle (Pearson r = 0.9991) at 4,975.2 queries/sec.
- LQA on 1,322 labeled cases cross-checked against FormatJS, `msgfmt`, and `xmllint`: 100.0% precision, 100.0% recall, 100.0% critical recall (315/315), valid SARIF 2.1.0.
- Full multi-format directory pipeline vs Okapi `tikal.sh -x` on 16 Git `.po` files (11.5 MiB): 5.29x faster with 26/26 externally validated outputs.

Licensing and current status:

- Core engines, CLI, WASM studio, and server are under BSL 1.1 (free for evaluation, open-source projects, non-commercial use, and Free-tier single-file / 500-segment browser use; converts to Apache 2.0 on 2030-12-03). Commercial tiers are Pro £290/yr (1 seat), Team £990/yr (5 seats), and Site £3,900/yr (50 seats), with unlimited words and locales. Plugins and benchmark generators are MIT.
- Honest caveats before GA: we are still completing 1-hour continuous `cargo-fuzz` campaigns per parser (`#2`), the packaged Tauri desktop shell is queued for M3 (`#1`), and the VS Code extension currently ships as a `.vsix` release asset ahead of Marketplace publisher verification (`#5`). Signed/notarised macOS binaries, Azure Trusted Signing Windows binaries, and static musl Linux binaries are live on `v0.1.1`.

Website & Browser WASM Studio: https://bifolio.io
Repository & Releases: https://github.com/Huckcity/bifolio

Happy to answer questions on XLIFF 2.1 edge cases, Myers bit-parallel fuzzy TM indexing, or CLDR 49 operand evaluation.

---

## 2. r/translationTechnology

**Title:** Bifolio: cross-platform Rust CAT/TM, XLIFF 2.1/SDLXLIFF/MQXLIFF, SRX 2.0, and 44-rule LQA engine (openly benchmarked against Okapi, OASIS, and OPUS)

**Body:**

I have been building **Bifolio**, a cross-platform localization engineering, Translation Memory, and automated LQA tool written in Rust with a browser WebAssembly studio and a single-binary Axum + SQLite TMS server.

The main motivation was eliminating two recurring frustrations for localization engineers and linguists on macOS and Linux: running Windows VMs to inspect or QA `.sdlxliff` and `.mqxliff` packages, and hitting word-count metering tiers when scaling a software product across 10+ locales.

Key capabilities relevant to CAT and localization engineering workflows:

- **Format support:** XLIFF 2.1 / 2.0 / 1.2, RWS Trados `.sdlxliff`, memoQ `.mqxliff`, GNU Gettext `.po`/`.pot`, Mozilla Fluent `.ftl`, Android `strings.xml`, Apple `.strings`/`.xcstrings`, JSON/i18next/ARB/YAML, `.properties`, TMX 1.4b, and TBX v3.
- **Trados & memoQ interoperability:** Preserves `<sdl:seg-defs>` confirmation states, match percentages, locks, and `<sdl:cmt-defs>` comments in `.sdlxliff`, plus `mq:status`, `mq:percent`, `mq:locked`, `mq:maxlengthchars`, and `<mq:comments>` in `.mqxliff` (verified in `bifolio-sync` and CLI inspect/roundtrip).
- **LISA SRX 2.0 segmentation:** Exports `srx20.xsd`-valid SRX XML and matches Okapi Framework 1.48.0 default SRX at **99.903% boundary F1** across 2,574 EN/DE/FR/ES/JA/AR OPUS paragraphs at **27.26x Okapi speed**.
- **SQLite TMX 1.4b Translation Memory:** Imports 105,000 OPUS TUs in 392.5 ms, exports DTD-valid TMX 1.4b, achieves **99.54% Recall@5** (Pearson r = 0.9991) against a brute-force exact Levenshtein oracle, and runs at **4,975.2 queries/sec**. Also computes CAT leverage bands (101% ICE, 100%, 95–99%, 85–94%, 75–84%, 50–74%, new words).
- **44 deterministic LQA rules + MQM + SARIF 2.1.0:** Covers inline tags, ICU MessageFormat 1 & 2, CLDR 49 plurals, printf/named/positional placeholders, numbers/URLs/emails/punctuation, TBX glossary required/forbidden/DNT terms, UI char/pixel-width limits, RTL bidi balance, and document consistency.
- **Okapi `tikal` extraction comparison:** 5.29x faster than Okapi `tikal.sh -x` on 16 Git `.po` files (11.5 MiB) with 100% external validation (`msgfmt --check --strict`, `@fluent/syntax`, `xmllint`, OASIS XLIFF 2.1 XSD).

Pricing and licensing:
- Free tier: Browser WASM studio up to 500 segments/file, single-file CLI inspect/extract, and free use for open-source / non-commercial projects under BSL 1.1 (converts to Apache 2.0 on 2030-12-03).
- Commercial tiers with offline Ed25519 keys and zero per-word limits: Pro £290/yr (1 seat), Team £990/yr (5 seats, includes self-hosted TMS server), Site £3,900/yr (50 seats).

Current limitations: native Tauri desktop packaging is queued for M3 (`#1`), and binary `.sdltm`/`.sdltb` files must be exported from Trados to TMX/TBX before import. Signed macOS/Windows and static Linux CLI binaries are live at https://github.com/Huckcity/bifolio/releases.

Browser WASM Studio & Pricing: https://bifolio.io
Repo and full benchmark reproduction scripts: https://github.com/Huckcity/bifolio

---

## 3. r/rust

**Title:** Bifolio: 56k-line Rust 2024 localization, fuzzy TM, SRX 2.0, ICU/CLDR 49, and LQA workspace (CLI + WASM + Axum server)

**Body:**

Sharing **Bifolio**, an 11-crate Rust 2024 workspace (`unsafe_code = "forbid"`, zero clippy warnings, 137 workspace tests passing) that implements a full localization engineering stack from scratch: multi-format codecs, LISA SRX 2.0 segmentation, ICU MessageFormat 1 & 2 + CLDR 49 plural rules, a SQLite WAL + CSR trigram/bigram fuzzy translation memory, a 44-rule LQA engine emitting SARIF 2.1.0, Ed25519 offline licensing, a `wasm-bindgen` browser module, and a multi-tenant Axum TMS server.

A few Rust implementation details that worked well:

1. **Frozen IR crate (`bifolio-core`) with zero cross-engine coupling:** All 7 engine crates depend only on `bifolio-core`, so the CLI, `bifolio-wasm` (`3.52 MB` raw / `1.03 MB` gzipped), and `bifolio-server` share exact serialization contracts.
2. **Bit-parallel Myers edit distance + CSR trigram/bigram index (`bifolio-tm`):** Loading 105,000 unique `en -> fr` OPUS-GNOME/KDE4/Ubuntu TUs into SQLite WAL takes 392.5 ms; candidate retrieval + exact bit-parallel Myers scoring hits **4,975.2 queries/sec** with **99.54% Recall@5** (Pearson r = 0.9991) against a brute-force exact Levenshtein oracle.
3. **Black-box external judge harness (`bench/`):** In addition to unit tests, 7 Python judges invoke the compiled `bifolio` release binary against external tools (`xmllint` with OASIS XLIFF 2.1 XSD / SRX 2.0 XSD / TMX 1.4b DTD / TBX v3 RNG, GNU `msgfmt --check --strict`, Okapi Framework 1.48.0, `cldr-core@49.0.0`, `@formatjs/icu-messageformat-parser`, and `@fluent/syntax`). Full run (`bench/scoreboard --full`) passes 7/7 in 204s:
   - OASIS XLIFF 2.1 suite: 51/51 valid, 157/157 invalid rejected
   - SRX 2.0 vs Okapi: 99.903% F1 across 2,574 paragraphs, 27.26x faster
   - CLDR 49: 12,280/12,280 vectors; FormatJS: 545/545; Fluent fixtures: 98/98
   - LQA: 100.0% P / 100.0% R / 100.0% critical recall on 1,322 cases
   - E2E pipeline: 26/26 externally validated files, 5.29x faster than Okapi `tikal`
4. **Zero-dependency crypto/auth hygiene in `bifolio-server`:** Constant-time PBKDF2-HMAC-SHA256 (`100,000` iterations), HMAC-SHA256 bearer tokens, SQLite tenant scoping verified by 37 integration tests, and a hard startup guard refusing live Stripe keys unless `ALLOW_LIVE_STRIPE=1`.

Core crates are BSL 1.1 (free for OSS, non-commercial, evaluation, and Free tier; Apache 2.0 on 2030-12-03); GitHub Action, VS Code extension, and synthetic benchmark generators are MIT. Next up before GA: 1-hour continuous `cargo-fuzz` runs per parser (`#2`) and the M3 Tauri desktop shell (`#1`).

Website & Browser Studio: https://bifolio.io
Repository: https://github.com/Huckcity/bifolio

---

## 4. r/i18n

**Title:** Built an offline CLI, GitHub Action, and browser WASM checker for ICU MessageFormat, CLDR 49 plurals, Fluent, XLIFF 2.1, and PO (44 LQA checks + SARIF)

**Body:**

I built **Bifolio** to catch broken ICU plurals, missing printf/named placeholders, unbalanced inline HTML/XLIFF tags, and glossary violations directly in CI pull requests and local editors without sending files to a per-word SaaS platform.

What you can run locally or in GitHub Actions:

- **Supported formats:** XLIFF 2.1/2.0/1.2, SDLXLIFF, MQXLIFF, GNU Gettext `.po`/`.pot`, Mozilla Fluent `.ftl`, Android `strings.xml`, Apple `.strings`/`.xcstrings`, JSON/i18next/ARB/YAML, `.properties`, TMX 1.4b, and TBX v3.
- **44 deterministic LQA checks:** Broken ICU syntax, missing CLDR 49 plural categories per target locale (verified on all 334 cardinal/ordinal locale groups, 12,280/12,280 vectors), mismatched ICU variables/types, missing/extra/reordered printf & named placeholders, unbalanced or malformed markup tags, numbers/URLs/emails, TBX required/forbidden/DNT terminology, character/pixel UI length limits, unbalanced RTL bidi controls, and document consistency.
- **GitHub Code Scanning integration:** `bifolio lqa --sarif` and the MIT-licensed GitHub Action (`plugins/github-action/`) emit OASIS SARIF 2.1.0 so findings annotate PR diffs inline.
- **VS Code diagnostics (`plugins/vscode/`, MIT):** Runs live LQA, ICU/Fluent checks, and placeholder-preserving pseudo-localization on open and save.
- **Zero-install browser WASM studio:** Runs the same Rust engines client-side (no file uploads, up to 500 segments/file on the Free tier).

External verification results (reproducible with `bench/fetch_corpus.sh` and `bench/scoreboard --full`):
- 100.0% agreement with `@formatjs/icu-messageformat-parser` (545/545 cases) and `@fluent/syntax` (98/98 official fixtures + 400/400 Firefox `.ftl` round-trips).
- 100.0% `msgfmt --check --strict` pass on 226 GNOME/GIMP/Git `.po` files and 100.0% OASIS XLIFF 2.1 conformance (51/51 valid, 157/157 invalid rejected).
- 100.0% precision and recall (315/315 critical ICU/tag/placeholder defects caught) across 1,322 labeled LQA test cases.

Free for open-source projects, evaluation, single-file CLI checks, and browser WASM usage up to 500 segments/file (BSL 1.1 -> Apache 2.0 on 2030-12-03; plugins MIT). Commercial plans for teams are flat annual pricing (Pro £290/yr, Team £990/yr for 5 seats, Site £3,900/yr for 50 seats) with zero per-word limits.

Website & Browser Studio: https://bifolio.io
Repo & Releases: https://github.com/Huckcity/bifolio
