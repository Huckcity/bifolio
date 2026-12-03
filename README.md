# Bifolio

Bifolio is a local-first localization engineering, Translation Memory (CAT), ICU/Fluent analysis, and automated Localization QA (LQA) platform written in Rust and TypeScript. It ships as a single native CLI binary for Linux, macOS, and Windows, a zero-install WebAssembly browser studio compiled from the same Rust engines, a single-binary multi-tenant Axum + SQLite TMS server, a GitHub Action, and a VS Code extension.

All core engines are verified locally and headlessly against public specifications, external validators, reference parsers, and real open-source localization corpora. Bifolio makes zero regulatory compliance claims (no GxP, 21 CFR Part 11, HIPAA, PCI-DSS, SOC 2, or ISO 17100 certification assertions).

---

## Verified Full-Corpus Scoreboard (`a4840a0`)

Measured on commit `a4840a0` (`bifolio 0.1.0`, `2026-12-03T13:44:08Z`, `--full` mode, total runtime `202.77s`, **7/7 PASS**). Workspace gates on the same revision: `cargo fmt --all -- --check` PASS, `cargo clippy --workspace --all-targets -- -D warnings` PASS (0 warnings), `cargo test --workspace` **139/139 PASS**, `node --test worker/test/worker.test.ts` **5/5 PASS**, rebuilt `bifolio-wasm` + `web` TypeScript/Vite build PASS.

| Component | Independent Judge | Charter Target | Verified `--full` Score (`a4840a0`) | Elapsed | Status |
|---|---|---|---|---:|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 valid >=99%, invalid 100%, XSD/PO/FTL/XML/TMX 100% | XLIFF2 100.0% (51/51) / 100.0% (157/157), XSD 100.0% (8/8), PO 100.0% (226/226), FTL 100.0% (400/400), XML 100.0% (127/127), TMX 100.0% (1,500 TUs) | 157.7s | **PASS** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, F1 >=99% vs Okapi, >=5.0x speed | XSD=OK, F1 99.903% (P 100.0%, R 99.806% across 2,574 paragraphs), 26.23x Okapi | 3.3s | **PASS** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent >=99% | CLDR49 100.0% (12,280/12,280 vectors), FormatJS 100.0% (545/545), Fluent 100.0% (98/98) | 0.4s | **PASS** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps (100k+ TUs) | DTD=OK, R@5 99.54% (216/217), Pearson r=0.9991, 4,935.1 qps (105,000 OPUS TUs) | 36.6s | **PASS** |
| **bifolio-lqa** | `bench/judge_lqa.py` | P >=98%, R >=98%, CritR 100%, SARIF 2.1.0 valid | P 100.0%, R 100.0%, CritR 100.0% (315/315), SARIF=OK (1,322 cases) | 0.2s | **PASS** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 100%, SDL/MQXLIFF 100%, Stripe sandbox E2E | Crypto 100.0% (8/8), Mig 100.0% (2/2), Stripe=OK (ALGD Tests sandbox) | 0.2s | **PASS** |
| **bifolio-e2e** | `bench/judge_e2e.py` | ExtVal 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 100.0% (26/26 files, 12,992 segments), SARIF=OK, 5.61x tikal | 4.1s | **PASS** |

**Parser Fuzzing (`fuzz/`):** 8 libFuzzer targets (`fuzz_xliff2`, `fuzz_po`, `fuzz_android_xml`, `fuzz_tmx_tbx`, `fuzz_icu_mf1_mf2`, `fuzz_fluent`, `fuzz_srx`, `fuzz_sdl_mqxliff`) completed **3,636,679 clean post-fix executions** (90s per target, 0 crashes, 0 OOMs, 0 timeouts). Three real parser defects caught during the initial campaign (`android.rs` double-BOM slice panic fixed in `68f1da9`, `fluent.rs` multibyte UTF-8 unicode escape slice panic and `cldr/mod.rs` unbounded exponent OOM DoS fixed in `4ddb416`) have permanent unit regression tests. See [fuzz/README.md](./fuzz/README.md).

See [docs/BENCHMARKS.md](./docs/BENCHMARKS.md) for oracle versions, corpus licenses, and full reproduction commands, and [docs/SCOREBOARD.md](./docs/SCOREBOARD.md) for the automated run history.

---

## Comparison with Incumbent CAT and TMS Tools

Incumbent prices and URLs are sourced directly from [docs/PICK.md](./docs/PICK.md) (recorded 2026-12-03).

| Platform | Official URL | Published Pricing | Pricing Metric | Native OS / Runtime | Git & CI LQA (SARIF) |
|---|---|---|---|---|---|
| **Bifolio** | https://bifolio.io | Free £0; Pro **£290/yr**; Team **£990/yr** (5 seats); Site **£3,900/yr** (50 seats) | Flat annual seat tier; unlimited words and locales; offline Ed25519 keys | Native Linux, macOS (Developer ID signed & notarised), Windows (Azure Trusted Signing) CLI + Browser WASM + single-binary Axum/SQLite server | Built-in CLI (`bifolio lqa --sarif`) + MIT GitHub Action + VS Code extension (`.vsix`) |
| **RWS Trados Studio** | https://www.trados.com | Freelance **~$408/yr** (£34–£38/mo annual); Professional **~$3,435+** commercial; Team/Enterprise: contact sales | Per-seat desktop/cloud subscription + major upgrade fees | Windows desktop (VM required on macOS/Linux) | Requires external scripts or paid add-ons |
| **memoQ** | https://www.memoq.com | translator pro **€396 / $436/yr**; memoQ TMS/Server: contact sales | Per-seat annual subscription; server/team quote | Windows desktop (VM required on macOS/Linux) | Server API / custom scripts |
| **Phrase TMS** | https://phrase.com/pricing | Freelancer ~$27/mo; **Team $1,245/mo** (annual, ~2.5M processed words/yr); Business/Enterprise: contact sales | Processed words + Strings seats + tier gates | Cloud web SaaS | API / CLI sync |
| **Lokalise** | https://lokalise.com/pricing | Free (small eval); Explorer **~$144–$149/mo**; Growth **~$379–$499/mo**; Advanced **~$999–$1,049/mo**; Enterprise: contact sales | Processed words + manager seats + AI units | Cloud web SaaS | CLI / GitHub sync |
| **Crowdin** | https://crowdin.com/pricing | Free (OSS / 1 private project ~40k–60k words); Pro **~$75–$89/mo** (80k hosted words); Team **~$450/mo** (500k hosted words, 5 managers); Enterprise: contact sales | Hosted words (`source words × target locales`) + manager seats | Cloud web SaaS | CLI / GitHub Action |

---

## Architecture

Every engine shares frozen IR types and traits in `crates/bifolio-core` (`unsafe_code = "forbid"` across the entire Rust workspace). The CLI, WebAssembly browser studio, and Axum TMS server invoke the same engine crates.

```mermaid
flowchart TB
    CORE["bifolio-core (Frozen IR: Document, Segment, RichText, TmMatch, LqaReport, SarifReport, LicenceStatus)"]

    subgraph ENGINES["Core Rust Engines"]
        FMT["bifolio-format (19 formats, skeleton round-trip)"]
        SRX["bifolio-srx (LISA SRX 2.0 + UAX #29)"]
        ICU["bifolio-icu (ICU MF1/MF2, CLDR 49, Fluent 1.0)"]
        TM["bifolio-tm (SQLite WAL + CSR trigram + Myers)"]
        LQA["bifolio-lqa (44 rules, MQM, SARIF 2.1.0)"]
        SYNC["bifolio-sync (Diff/Merge, Review Packs, Aligner, Migration)"]
        LIC["bifolio-licence (Ed25519 offline tokens, KeyRing, Tiers)"]
    end

    subgraph SURFACES["Delivery Surfaces"]
        CLI["bifolio-cli (Native Linux / macOS / Windows CLI)"]
        WASM["bifolio-wasm + web/ (React 19 + Vite WASM Studio)"]
        SRV["bifolio-server (Multi-tenant Axum + SQLite + WebSocket TMS)"]
        PLG["plugins/ (GitHub Action + VS Code Extension)"]
        WRK["worker/ (Cloudflare Stripe Checkout -> Ed25519 Key Issuer)"]
    end

    CORE --> FMT & SRX & ICU & TM & LQA & SYNC & LIC
    FMT & SRX & ICU & TM & LQA & LIC --> CLI
    FMT & SRX & ICU & LQA --> WASM
    FMT & SRX & ICU & TM & LQA & LIC --> SRV
    CLI --> PLG
    LIC --> WRK
```

---

## Quickstart

### 1. Native CLI (`bifolio`)

Build the release binary from source (Rust 1.85+ required):

```bash
cargo build --release --bin bifolio
./target/release/bifolio --version
```

Inspect, extract, run LQA with SARIF 2.1.0 output, and query a SQLite translation memory:

```bash
# Inspect any supported format (XLIFF 1.2/2.0/2.1, SDLXLIFF, MQXLIFF, PO, FTL, Android XML, Apple, JSON, YAML, Properties, TMX, TBX)
bifolio inspect locales/de.xlf --json

# Extract Gettext .po to schema-valid OASIS XLIFF 2.1 and reconstruct losslessly
bifolio extract locales/de.po -o build/de.xlf --source-locale en --target-locale de
bifolio reconstruct build/de.xlf -o dist/de.po

# Run all 44 LQA rules with a TBX v3 glossary and emit OASIS SARIF 2.1.0
bifolio lqa locales/de.xlf --glossary terminology/brand.tbx --sarif reports/de.sarif --json

# Import a TMX 1.4b memory into SQLite and compute CAT leverage bands
bifolio tm-import memory/en-de.tmx --db tm/project.sqlite --json
bifolio tm-analyze locales/de.xlf --db tm/project.sqlite --json

# Run the full directory pipeline (ingest -> SRX -> TM pretranslate -> LQA -> reconstruct)
bifolio pipeline locales/ --tm tm/project.sqlite --glossary terminology/brand.tbx --out dist/ --sarif reports/pipeline.sarif --json

# Verify an offline Ed25519 licence key
export BIFOLIO_LICENCE_KEY="BFL1.<payload>.<signature>"
bifolio licence status --json
```

### 2. Browser WASM Studio (`web/`)

Run the React + Vite Browser Studio locally against the compiled `bifolio-wasm` bundle (3.52 MB raw / 1.03 MB gzipped):

```bash
cd web
npm ci
npm run dev
```

To rebuild the WebAssembly bindings after changing Rust engine code:

```bash
cargo build -p bifolio-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir web/src/wasm-pkg target/wasm32-unknown-unknown/release/bifolio_wasm.wasm
cd web && npm run build
```

### 3. Single-Binary TMS Server (`bifolio-server`)

Start the multi-tenant Axum + SQLite WAL server with RBAC (`admin`, `manager`, `reviewer`, `translator`) and tenant-scoped WebSocket collaboration:

```bash
cargo build --release --bin bifolio-server
BIFOLIO_BIND_ADDR=127.0.0.1:8080 \
BIFOLIO_DB_PATH=./data/bifolio-tms.sqlite \
BIFOLIO_TOKEN_SECRET="$(openssl rand -hex 32)" \
./target/release/bifolio-server
```

Verify liveness:

```bash
curl -s http://127.0.0.1:8080/health
```

See [docs/MANUAL.md](./docs/MANUAL.md) for the complete CLI, `bifolio.toml`, 44-rule LQA catalog, TMS REST/WebSocket API, GitHub Action, and VS Code extension documentation.

---

## Free and Commercial Tiers

Bifolio uses predictable annual seat tiers with offline Ed25519 licence verification (`BFL1.<payload>.<sig>`) and zero per-word or per-locale metering.

| Tier | Annual Price | Seats & Delivery | Included Capabilities |
|---|---:|---|---|
| **Free** | **£0** | No account required | Browser WASM XLIFF/PO/ICU/Fluent studio and checker (up to 500 segments/file), CLI single-file inspect/extract/check, open-source and non-commercial use |
| **Pro Seat** | **£290/yr** | 1 seat; Ed25519 offline licence key ([Buy Pro](https://buy.stripe.com/bJedR96kA12ccYmcxI3Ru05)) | Unlimited segments per file, offline SQLite TMX/TBX fuzzy and leverage engine, SDLXLIFF/MQXLIFF migration, batch CI LQA gate with MQM and SARIF 2.1.0 output |
| **Team** | **£990/yr** | 5 seats; unlimited words and locales ([Buy Team](https://buy.stripe.com/aFa3cv7oE7qA2jI0P03Ru06)) | Self-hosted or hosted Web CAT & TMS workbench (`bifolio-server`), shared TM and glossaries, bilingual review packs, GitHub Action PR checks |
| **Site / Enterprise** | **£3,900/yr** | 50 seats; self-serve; unlimited words and locales ([Buy Site](https://buy.stripe.com/cNi5kDaAQeT25vU1T43Ru07)) | SSO configuration hooks and tenant audit logs, organization-wide shared TM/TBX deployment, commercial SDK and API engine licence |

Manage existing subscriptions and invoices via the [Stripe Customer Portal](https://billing.stripe.com/p/login/5kQdR9eR6fX66zY2X83Ru00). Live Web Studio and licence retrieval run at [https://bifolio.io](https://bifolio.io) and `https://licence.bifolio.io`.

---

## Licensing

Bifolio is published by **ALGD LTD** (Company No. `NI744090`, 121 Glencam Road, Omagh, Tyrone, BT79 7HB, United Kingdom) under a dual-scope license structure:

- **Core engines, CLI, WASM studio, TMS server, web studio, and billing worker:** Business Source License 1.1 ([LICENSE](./LICENSE)). Free for evaluation, open-source projects, non-commercial use, and Free-tier single-file / 500-segment browser usage. Automatically converts to **Apache License 2.0** on **2030-12-03**. Commercial production licences are available self-serve at [https://bifolio.io](https://bifolio.io).
- **GitHub Action (`plugins/github-action/`), VS Code extension (`plugins/vscode/`), and synthetic benchmark generators (`bench/gen_lqa_corpus.py`):** MIT License ([LICENSE-MIT-PLUGINS](./LICENSE-MIT-PLUGINS)).

---

## Documentation Index

- [docs/MANUAL.md](./docs/MANUAL.md) — Reference manual (installation, Ed25519 licensing, CLI subcommands, `bifolio.toml`, all 44 LQA rules, TMS server deployment and API, GitHub Action, VS Code extension)
- [docs/MIGRATION.md](./docs/MIGRATION.md) — Step-by-step migration guides from RWS Trados Studio, memoQ, Phrase TMS, Lokalise, and Crowdin
- [docs/BENCHMARKS.md](./docs/BENCHMARKS.md) — Independent headless judge architecture, external oracles, corpus licenses, and full `41e7db2` benchmark results
- [docs/SCOREBOARD.md](./docs/SCOREBOARD.md) — Automated judge run history
- [docs/CLI_CONTRACT.md](./docs/CLI_CONTRACT.md) — Frozen CLI exit codes and JSON schemas
- [docs/LAUNCH_DRAFTS.md](./docs/LAUNCH_DRAFTS.md) — Operator launch drafts for public channels

---

## Current Limitations

The following items remain scheduled ahead of general availability (GA):

1. **M3 Tauri desktop shell (`#1`):** Bifolio currently ships as signed native CLI binaries (macOS Developer ID + Apple notarisation, Windows Azure Trusted Signing, static Linux musl), a zero-install browser WASM studio at [https://bifolio.io](https://bifolio.io), and a self-hosted Web CAT/TMS server (`bifolio-server`). A packaged Tauri desktop shell is queued for M3.
2. **Continuous pre-GA parser fuzzing (`#2`):** An 8-target libFuzzer campaign (90s/target, 3,636,679 clean post-fix executions, 0 crashes/OOMs) is complete; extended 1-hour continuous runs per parser are scheduled before GA sign-off.
3. **Marketplace listings (`#5`):** The MIT VS Code extension ships as a packaged `.vsix` on GitHub Releases (`bifolio-vscode-v*.vsix`) and the MIT GitHub Action is usable via `Huckcity/bifolio/plugins/github-action@v0.1.1`; public Visual Studio Marketplace and GitHub Marketplace store listings are pending publisher verification.
