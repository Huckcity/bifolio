# Bifolio — Product Charter & Engineering Plan

**Product:** Bifolio — Localization, Translation Memory (CAT), ICU/Fluent & Automated LQA Engineering Platform  
**Repository:** `Huckcity/bifolio`  
**Workspace:** Rust core workspace + TypeScript/React web workbench, WASM browser studio, VS Code extension, GitHub Action, and Cloudflare billing worker.  
**Demand & Pricing Reference:** See [docs/PICK.md](./PICK.md) for the complete 8-cluster keyword study, incumbent pricing URLs, free-tool comparison, verified external judge URLs, and claims policy.

---

## 1. Product Summary, Target Buyers & Pricing

Bifolio is a unified, local-first localization engineering, translation memory (CAT), ICU/Fluent analysis, and automated LQA platform. It solves three documented buyer pain points across software localization teams and language service professionals:

1. **Cross-platform native execution:** Replaces Windows-only legacy CAT tools (Trados Studio ~$408/yr Freelance / ~$3,435+ Pro; memoQ €396/$436/yr) with native macOS/Linux/Windows binaries, a zero-install WASM browser studio, and a single-binary Axum+SQLite Web CAT/TMS server.
2. **Predictable seat pricing with zero per-word rent:** Eliminates hosted-word and processed-word metering (Crowdin $75–$450/mo; Lokalise $144–$1,049/mo; Phrase TMS $1,245/mo) using Ed25519 offline cryptographic licence keys.
3. **Unified developer CI + linguist CAT pipeline:** Combines lossless multi-format extraction/reconstruction, LISA SRX 2.0 segmentation, CLDR 49 ICU/Fluent parsing, high-speed fuzzy TM/TBX retrieval, and 35+ deterministic LQA rules emitting MQM and SARIF 2.1.0 directly in Git PRs and editor diagnostics.

### Self-Serve Commercial Tiers (from `docs/PICK.md`)

- **Free (£0):** Browser WASM XLIFF/PO/ICU/Fluent studio & checker (up to 500 segments/file) + CLI single-file check, inspect, and extract.
- **Pro Seat (£290/yr, Ed25519 offline licence):** Unlimited offline CLI/CAT, SQLite TMX/TBX fuzzy & leverage engine, SDLXLIFF/MQXLIFF migration, batch CI LQA gate + SARIF 2.1.0 & MQM reports.
- **Team (£990/yr, 5 seats, unlimited words):** Self-hosted or hosted Web CAT & TMS workbench, shared TM & glossaries, bilingual review packs, GitHub Action PR checks.
- **Site / Enterprise (£3,900/yr self-serve, 50 seats, unlimited words/locales):** SSO/audit logs, SDK/API engine licence.

### Claims Policy

Bifolio makes zero regulatory compliance claims. Every accuracy, conformance, and performance statement is backed exclusively by local headless judge scripts run against public schemas, reference implementations, and real open-source localization corpora.

---

## 2. Component Architecture & Independent Judges

All engines share the frozen contract types and traits in `crates/bifolio-core`. No engine depends on another engine's private internals.

| # | Component | Crate / Path | Scope | Independent Local Headless Judge | Quantitative Target | Milestone |
|---|---|---|---|---|---|---|
| 1 | **bifolio-format** | `crates/bifolio-format` | Multi-format lossless skeleton-preserving codec: XLIFF 2.1/2.0/1.2, SDLXLIFF/MQXLIFF, PO/POT, Android XML, Apple `.strings`/`.xcstrings`, Fluent `.ftl`, JSON/i18next/ARB/YAML, `.properties`, TMX 1.4b, TBX v3 | `bench/judge_format.py` (OASIS XLIFF 2.1 XSD + Schematron + conformance test suite, GNU `msgfmt --check --strict`, `@fluent/syntax`, XML well-formedness & byte/structural round-trip) | `>= 99%` valid conformance, `100%` invalid rejection on OASIS suite, `100%` `msgfmt` clean on GNOME/Git PO corpus, `100%` lossless round-trip | M1 (core formats) → M2 (all formats + migration) |
| 2 | **bifolio-srx** | `crates/bifolio-srx` | LISA SRX 2.0 segmentation & merge/split engine | `bench/judge_srx.py` (SRX 2.0 XSD + Okapi Framework SRX segmenter agreement on real multilingual paragraphs) | `>= 99%` boundary F1 vs Okapi default SRX across EN/DE/FR/ES/JA/AR + `>= 5x` Okapi speed | M1 |
| 3 | **bifolio-icu** | `crates/bifolio-icu` | ICU MessageFormat 1 & 2 parser/AST, CLDR 49 plural/ordinal evaluator, printf/named/Fluent placeholder extractor, deterministic pseudo-l10n & RTL/bidi simulator | `bench/judge_icu.py` (CLDR 49 official plural/ordinal vectors + `@formatjs/icu-messageformat-parser` AST/accept/reject oracle + `@fluent/syntax` 198 official fixtures) | `100%` CLDR 49 plural/ordinal pass across all locales, `>= 99.5%` FormatJS accept/reject agreement, `>= 99%` Fluent fixture match | M1 |
| 4 | **bifolio-tm** | `crates/bifolio-tm` | High-speed Translation Memory & Terminology engine: SQLite + trigram/token candidate index, ICE 101%/100% exact, Trados/Okapi-grade Levenshtein+token+tag-penalty fuzzy scoring, concordance, TMX 1.4b I/O, word-count/leverage matrix | `bench/judge_tm.py` (TMX 1.4b DTD validation + brute-force exact-edit-distance ground-truth recall@5 on OPUS GNOME/KDE4/Ubuntu corpora + throughput on 100k+ TU TM) | `100%` TMX DTD valid, `>= 99%` Recall@5 vs exact oracle, `>= 2,000` queries/sec on 100k+ TU TM | M1 |
| 5 | **bifolio-lqa** | `crates/bifolio-lqa` | Automated Localization QA engine: 35+ deterministic rules across 7 categories (tags, ICU/plurals, placeholders, numbers/dates/punctuation, TBX glossary adherence, UI length/pixel-width & RTL bidi, consistency/untranslated); MQM & SARIF 2.1.0 output | `bench/judge_lqa.py` (1,000+ labeled clean & defect-injected corpus F1 cross-checked against `msgfmt`, FormatJS, XLIFF XSD) | `>= 98%` precision, `>= 98%` recall, `100%` recall on critical broken ICU/tags/placeholders | M1 |
| 6 | **bifolio-sync & bifolio-licence** | `crates/bifolio-sync`, `crates/bifolio-licence`, `worker/` | Git/PR bilingual diff, bilingual review pack, SDLXLIFF/MQXLIFF/Crowdin/Lokalise migration, Ed25519 offline licence signing/verification & Stripe sandbox billing worker | `bench/judge_sync_licence.py` (Ed25519 signature/tamper/expiry suite + SDLXLIFF/MQXLIFF migration round-trip + Stripe sandbox 4242 E2E test) | `100%` crypto & tamper test pass, `100%` sandbox checkout-to-CLI activation pass | M1 (licence + CLI) → M2 (migration + Git diff) |
| 7 | **End-to-End Platform & Surfaces** | `crates/bifolio-cli`, `crates/bifolio-wasm`, `crates/bifolio-server`, `web/`, `plugins/` | Unified CLI, browser WASM studio, Axum+React Web CAT/TMS Workbench, GitHub Action, VS Code extension | `bench/judge_e2e.py` (full multi-format Mozilla FTL + GNOME PO + Android XML + OASIS XLIFF + OPUS TMX pipeline validated by external tools + speed vs Okapi `tikal` + Playwright UI & copy-lint checks) | `100%` external validator pass on reconstructed corpus, `>= 5x` faster than Okapi `tikal`, zero console/layout errors at desktop & 380px | M1 (CLI + WASM + Product Page + Sandbox Billing) → M2 (Full TMS Workbench + Plugins + Docs) |

---

## 3. Milestone Plan, Numeric Gates & Cut / Re-Plan Rules

### Milestone 1 (M1) — Core Engine Spine, CLI, WASM Studio & Verified Sandbox Billing
- **Deliverables:**
  - All 6 external judge harnesses installed and green (`bench/judge_format.py`, `judge_srx.py`, `judge_icu.py`, `judge_tm.py`, `judge_lqa.py`, `judge_sync_licence.py`).
  - Core formats (`XLIFF 2.1/2.0/1.2`, `PO/POT`, `Fluent .ftl`, `Android XML`, `JSON/i18next/ARB`, `TMX 1.4b`, `TBX v3`), full SRX 2.0, full CLDR 49 ICU 1 & 2, full SQLite trigram/fuzzy TM, full 35+ rule LQA with MQM & SARIF 2.1.0, and Ed25519 offline licensing.
  - Working `bifolio` CLI (`inspect`, `check`, `extract`, `merge`, `segment`, `tm`, `leverage`, `pseudo`, `licence`), `bifolio-wasm` browser bundle, product landing/pricing page + interactive WASM checker (`web/`), and Stripe sandbox billing worker (`worker/`).
- **M1 Exit Gates:**
  - OASIS XLIFF 2.1 valid `>= 99%`, invalid rejection `100%`; `msgfmt --check --strict` `100%` pass on GNOME/Git PO corpus.
  - SRX boundary F1 `>= 99%` across EN/DE/FR/ES/JA/AR and `>= 5x` Okapi speed.
  - CLDR 49 plural/ordinal `100%` pass; FormatJS agreement `>= 99.5%`; Fluent 198 fixtures `>= 99%`.
  - TM Recall@5 `>= 99%` vs brute-force exact oracle; throughput `>= 2,000 qps` on `>= 100,000` OPUS TUs; `100%` TMX 1.4b DTD valid.
  - LQA precision `>= 98%`, recall `>= 98%`, critical broken ICU/tags/placeholders recall `100%`.
  - `100%` Ed25519 crypto/tamper pass + `100%` Stripe sandbox 4242 checkout-to-CLI activation pass.
  - Playwright verification of `web/` at desktop and 380px with zero console errors and zero horizontal overflow.

### Milestone 2 (M2) — Full Format Matrix, Legacy Migration, Web CAT/TMS Workbench & Plugins
- **Deliverables:**
  - Remaining formats (`SDLXLIFF`, `MQXLIFF`, Apple `.strings`/`.xcstrings`, `YAML`, `.properties`), Crowdin/Lokalise JSON/ZIP project migration, Git/PR bilingual diff & bilingual review pack (`bifolio-sync`).
  - Single-binary `bifolio-server` (Axum + SQLite) powering the full React Web CAT & TMS Workbench (segment editor with inline tag pills, live TM fuzzy & concordance pane, TBX glossary hits, real-time LQA badges, leverage reports, project/locale dashboard).
  - `plugins/github-action/` (PR LQA gate uploading SARIF 2.1.0 + PR summary comment) and `plugins/vscode/` (inline ICU/placeholder/glossary diagnostics).
- **M2 Exit Gates:**
  - `100%` lossless round-trip across all 19 `SourceFormat` variants including SDLXLIFF and MQXLIFF migration packs.
  - `bench/judge_e2e.py` passes `100%` external validator checks across Mozilla FTL + GNOME PO + Android XML + OASIS XLIFF + OPUS TMX at `>= 5x` Okapi `tikal` speed.
  - Full Web CAT/TMS Playwright E2E flow (create project → upload XLIFF/PO/TMX → edit segment with fuzzy match & glossary → run LQA → export & externally validate) with zero console/layout errors at desktop and 380px.

### Milestone 3 (M3 / Final) — Fuzz Hardening, Release Artifacts & Public Launch Readiness
- **Deliverables:**
  - `cargo-fuzz` harness runs across XLIFF/PO/Fluent/ICU/TMX/SRX parsers with zero crashes/panics.
  - Reproducible release binaries (`x86_64-unknown-linux-gnu`, `wasm32-unknown-unknown`, cross-compile checks), complete user & CLI documentation, and verified scoreboard in `docs/SCOREBOARD.md`.
  - Batched operator approval packet for live Stripe objects, domain purchase (`bifolio.io` / `getbifolio.com`), and public deployment.
- **M3 Exit Gates:**
  - `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` pass cleanly.
  - All 7 judges green in a single clean run with recorded timestamps, commit hash, and exact numbers.
  - Zero fabricated metrics, zero copy-lint violations, zero unapproved live billing mutations.

### Cut & Re-Plan Rules

1. **Contract Freeze Rule:** `crates/bifolio-core` is frozen at Commit 2. Any additive change requires Lead Architect review and zero breaking edits to existing public fields or trait signatures; breaking changes are forbidden after workstreams start unless an entire milestone gate is formally re-planned.
2. **Judge-First Gate Rule:** No engine may claim milestone completion without a passing headless judge run on unedited external fixtures/corpora. If a target metric misses by `> 1%`, fix the engine before starting M2 surfaces—never weaken the judge or hand-pick subsets.
3. **Scope Cut Order (if schedule pressure hits):**
   - Never cut: Core engines (Format, SRX, ICU, TM, LQA, Licence), independent judges, CLI, WASM studio, or Stripe sandbox billing proof.
   - Defer first if necessary: VS Code extension polish (keep working diagnostics MVP), hosted SSO provider adapters beyond OIDC config stubs, and non-core YAML anchor edge cases.
4. **Build Concurrency Rule:** Always run Cargo builds with `CARGO_BUILD_JOBS=4` and per-workstream `CARGO_TARGET_DIR` when parallel agents compile simultaneously to prevent RAM/swap exhaustion on the 16-core / 62 GiB host.
