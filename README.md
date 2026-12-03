# Bifolio

**Ship clean translations on macOS, Linux, and Windows with flat annual pricing.**

Edit XLIFF 2.1, Trados `.sdlxliff`, memoQ `.mqxliff`, Gettext `.po`, Mozilla Fluent `.ftl`, and Android `strings.xml` locally, catch broken Unicode CLDR 49 plurals and tags with 44 deterministic LQA checks, and pay £290/yr per seat for unlimited words.

- **Try Free in Your Browser (zero install, files stay on your device):** [https://bifolio.io/studio](https://bifolio.io/studio) · **Private Team TMS:** [https://bifolio.io/tms](https://bifolio.io/tms)
- **Download Signed Release `0.3.0` Binaries & Native Desktop App (macOS notarised `.dmg`/CLI · Windows signed `.msi`/CLI · Linux `.deb`/`.AppImage`/musl · VS Code `.vsix`):** [https://github.com/Huckcity/bifolio/releases/latest](https://github.com/Huckcity/bifolio/releases/latest)
- **Pricing & Licensing (14-day full refund, offline Ed25519 keys):** [https://bifolio.io/#pricing](https://bifolio.io/#pricing)
- **Incumbent Comparison:** [https://bifolio.io/compare](https://bifolio.io/compare) · [Trados Alternative](https://bifolio.io/vs-trados) · [Lokalise & Crowdin Alternative](https://bifolio.io/vs-lokalise-crowdin)

Bifolio compiles the same Rust engines (`unsafe_code = "forbid"`, 11 workspace crates + standalone Tauri v2 desktop app) into a native desktop workbench (`desktop/`), a native CLI binary for macOS, Windows, and Linux, a `1.03 MB` gzipped WebAssembly browser studio, a single-binary multi-tenant Axum + SQLite Web CAT/TMS server (`--static-dir`), a GitHub Action, and a VS Code extension. Every engine is checked headlessly against external validators, reference parsers, and real open-source corpora. Bifolio makes zero regulatory certification assertions (no GxP, 21 CFR Part 11, HIPAA, PCI-DSS, SOC 2, or ISO 17100 claims).

---

## Verified Full-Corpus Scoreboard (Release `0.3.0`)

Measured on `bifolio 0.3.0` (`2026-12-03T23:32:08Z`, `--full` mode, total runtime `214.89s`, **7/7 PASS**). Workspace gates on the same snapshot: `cargo fmt --all -- --check` PASS, `cargo clippy --workspace --all-targets -- -D warnings` PASS (0 warnings), `cargo test --workspace` **148/148 PASS**, `desktop/src-tauri` `cargo test` **16/16 PASS** (164 total Rust tests), `node --test worker/test/worker.test.ts` **8/8 PASS**, rebuilt `bifolio-wasm` + `web` TypeScript/Vite build (13 prerendered routes incl. `/tms`) PASS.

| Component | Independent Judge | Charter Target | Verified `--full` Score (`0.3.0`) | Elapsed | Status |
|---|---|---|---|---:|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 valid >=99%, invalid 100%, XSD/PO/FTL/XML/TMX 100% | XLIFF2 100.0% (51/51) / 100.0% (157/157), XSD 100.0% (8/8), PO 100.0% (226/226), FTL 100.0% (400/400), XML 100.0% (127/127), TMX 100.0% (1,500 TUs) | 166.7s | **PASS** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, F1 >=99% vs Okapi, >=5.0× speed | XSD=OK, F1 99.903% (P 100.0%, R 99.806% across 2,574 paragraphs), **27.7× Okapi** | 3.7s | **PASS** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent >=99% | **CLDR 49 100.0% (12,280/12,280 tests)**, FormatJS 100.0% (545/545), Fluent 100.0% (98/98) | 0.5s | **PASS** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps (100k+ TUs) | DTD=OK, R@5 99.54% (216/217), Pearson r=0.9991, **4,482 lookups/sec** (`4,481.9` qps on 105,000 OPUS TUs) | 38.2s | **PASS** |
| **bifolio-lqa** | `bench/judge_lqa.py` | P >=98%, R >=98%, CritR 100%, SARIF 2.1.0 valid | P 100.0%, R 100.0%, CritR 100.0% (315/315), SARIF=OK (1,322 cases, **44 rules**) | 0.3s | **PASS** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 100%, CLI gating 100%, SDL/MQXLIFF 100%, Stripe sandbox E2E | Crypto 100.0% (8/8), Gate 100.0% (12/12), Mig 100.0% (2/2), Stripe=OK (ALGD Tests sandbox) | 0.3s | **PASS** |
| **bifolio-e2e** | `bench/judge_e2e.py` | ExtVal 100%, SARIF valid, >=5.0× Okapi tikal | ExtVal 100.0% (26/26 files, 12,992 segments), SARIF=OK, **5.75× tikal** | 4.8s | **PASS** |

**Extended Parser Fuzzing (`fuzz/`):** All 8 libFuzzer + ASan targets (`fuzz_xliff2`, `fuzz_po`, `fuzz_android_xml`, `fuzz_tmx_tbx`, `fuzz_icu_mf1_mf2`, `fuzz_fluent`, `fuzz_srx`, `fuzz_sdl_mqxliff`) completed a continuous **1-hour-per-parser campaign (8.00 CPU-hours = `59,494,307` clean post-fix executions; `81,145,174` total Wave 4 execs, 0 crashes, 0 OOMs, 0 timeouts)**. Five real parser/DoS defects caught across the initial and 8-hour campaigns (`android.rs` double-BOM slice panic fixed in `68f1da9`, `fluent.rs` multibyte UTF-8 unicode escape slice panic and `cldr/mod.rs` unbounded exponent OOM fixed in `4ddb416`, `fluent.rs`/`icu_mf1.rs` unbounded recursion stack overflow fixed in `03b402d`, and `project.rs` exponential glob brace-expansion DoS fixed in `5869c62`) all have permanent regression unit tests. See [fuzz/README.md](./fuzz/README.md).

See [docs/BENCHMARKS.md](./docs/BENCHMARKS.md) for oracle versions, corpus licenses, and reproduction commands, and [docs/SCOREBOARD.md](./docs/SCOREBOARD.md) for the automated run history.

---

## Comparison with Incumbent CAT and TMS Tools

Incumbent prices and URLs come directly from [docs/PICK.md](./docs/PICK.md) (recorded 2026-12-03).

| Platform | Official URL | Published Pricing | Pricing Metric | Native OS / Runtime | Git & Automated LQA (SARIF) |
|---|---|---|---|---|---|
| **Bifolio** | https://bifolio.io | Free £0; Pro **£290/yr**; Team **£990/yr** (5-seat packs, £198/seat, scale up to 45 seats at checkout); Site **£3,900/yr** (50 seats, £78/seat) | Flat annual seat tier; unlimited words and locales; offline Ed25519 keys | Signed macOS (notarised), Windows (Azure Trusted Signing), Linux musl CLI + local Browser WASM + single-binary Axum/SQLite Web CAT server | Built-in CLI (`bifolio lqa --sarif`) + MIT GitHub Action + VS Code extension (`.vsix`) |
| **RWS Trados Studio** | https://www.trados.com | Freelance **~$408/yr** (£34–£38/mo annual); Professional **~$3,435+** commercial; Team/Enterprise: contact sales | Per-seat desktop/cloud subscription + major upgrade fees | Windows desktop (VM required on macOS/Linux) | Requires external scripts or paid add-ons |
| **memoQ** | https://www.memoq.com | translator pro **€396 / $436/yr**; memoQ TMS/Server: contact sales | Per-seat annual subscription; server/team quote | Windows desktop (VM required on macOS/Linux) | Server HTTP interface / custom scripts |
| **Phrase TMS** | https://phrase.com/pricing | Freelancer ~$27/mo; **Team $1,245/mo** (annual, ~2.5M processed words/yr); Business/Enterprise: contact sales | Processed words + Strings seats + tier gates | Cloud web SaaS | HTTP / CLI sync |
| **Lokalise** | https://lokalise.com/pricing | Free (small eval); Explorer **~$144–$149/mo**; Growth **~$379–$499/mo**; Advanced **~$999–$1,049/mo**; Enterprise: contact sales | Processed words + manager seats + AI units | Cloud web SaaS | CLI / GitHub sync |
| **Crowdin** | https://crowdin.com/pricing | Free (OSS / 1 private project ~40k–60k words); Pro **~$75–$89/mo** (80k hosted words); Team **~$450/mo** (500k hosted words, 5 managers); Enterprise: contact sales | Hosted words (`source words × target locales`) + manager seats | Cloud web SaaS | CLI / GitHub Action |

---

## Architecture

Every engine shares frozen IR types and traits in `crates/bifolio-core` (`unsafe_code = "forbid"` across the entire Rust workspace). The native CLI, WebAssembly browser studio, and Axum Web CAT/TMS server invoke the same engine crates.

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
        CLI["bifolio-cli (Signed macOS / Windows / Linux CLI)"]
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

### 1. Install Signed Release `0.3.0` Desktop App & CLI Binaries (Fastest)

Download the signed native desktop installer (`.dmg`, `.msi`, `.deb`, `.AppImage`) or CLI archive for your OS (macOS Apple Silicon/Intel Developer ID signed & notarised, Windows x64 Azure Trusted Signing, static Linux x64/arm64 musl, and `SHA256SUMS.txt` / `DESKTOP-SHA256SUMS.txt`) from [GitHub Releases](https://github.com/Huckcity/bifolio/releases/latest), unpack `bifolio` onto your `PATH`, and verify:

```bash
bifolio --version
```

Or build from source (Rust 1.85+ required):

```bash
cargo build --release --bin bifolio
./target/release/bifolio --version
```

Inspect, extract, run 44-rule LQA with SARIF 2.1.0 output, and search a SQLite translation memory:

```bash
# Inspect any supported format (XLIFF 1.2/2.0/2.1, SDLXLIFF, MQXLIFF, PO, FTL, Android XML, Apple, JSON, YAML, Properties, TMX, TBX)
bifolio inspect locales/de.xlf --json

# Extract Gettext .po to XSD-valid OASIS XLIFF 2.1 and reconstruct losslessly
bifolio extract locales/de.po -o build/de.xlf --source-locale en --target-locale de
bifolio reconstruct build/de.xlf -o dist/de.po

# Run all 44 LQA rules with a TBX v3 glossary and emit OASIS SARIF 2.1.0
bifolio lqa locales/de.xlf --glossary terminology/brand.tbx --sarif reports/de.sarif --json

# Import a TMX 1.4b memory into SQLite and compute CAT leverage bands
bifolio tm-import memory/en-de.tmx --db tm/project.sqlite --json
bifolio tm-analyze locales/de.xlf --db tm/project.sqlite --json

# Verify an offline Ed25519 licence key
export BIFOLIO_LICENCE_KEY="BFL1.<payload>.<signature>"
bifolio licence status --json
```

### 2. Local Browser WASM Studio (`https://bifolio.io/studio`)

Use the live browser studio immediately at [https://bifolio.io/studio](https://bifolio.io/studio) with seeded XLIFF 2.1, Trados `.sdlxliff`, Gettext `.po`, Mozilla Fluent `.ftl`, and Android `strings.xml` samples. WebAssembly runs completely inside your browser tab so files stay on your device.

To run the React + Vite studio locally against the compiled `bifolio-wasm` bundle (`3.52 MB` raw / `1.03 MB` gzipped):

```bash
cd web
npm install
npm run dev
```

To rebuild the WebAssembly bindings after editing Rust engine code:

```bash
cargo build -p bifolio-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir web/src/wasm-pkg target/wasm32-unknown-unknown/release/bifolio_wasm.wasm
cd web && npm run build
```

### 3. Single-Binary Private Web CAT & Team TMS Server (`bifolio-server`)

Start the multi-tenant Axum + SQLite WAL server on your own machine or cloud host with RBAC (`admin`, `manager`, `reviewer`, `translator`), tenant-scoped WebSocket collaboration, and built-in static SPA hosting (`--static-dir`) serving `/tms` directly:

```bash
cargo build --release --bin bifolio-server
cd web && npm install && npm run build && cd ..
BIFOLIO_TOKEN_SECRET="$(openssl rand -hex 32)" \
./target/release/bifolio-server \
  --bind 127.0.0.1:8080 \
  --db ./data/bifolio-tms.sqlite \
  --static-dir ./web/dist
```

Open `http://127.0.0.1:8080/tms` in your browser, or verify liveness:

```bash
curl -s http://127.0.0.1:8080/health
```

See [docs/MANUAL.md](./docs/MANUAL.md) for the complete CLI subcommand reference, `bifolio.toml`, all 44 LQA rules, TMS REST/WebSocket reference, GitHub Action, and VS Code extension guide.

---

## Free and Commercial Tiers

Bifolio uses flat annual seat tiers with offline Ed25519 licence verification (`BFL1.<payload>.<sig>`), unlimited words and target locales, an instant Stripe PDF invoice, and a 14-day full refund.

| Tier | Annual Price | Seats & Delivery | Included Capabilities |
|---|---:|---|---|
| **Free** | **£0** | No account required | Browser WASM studio up to 500 segments/file (files stay local), single-file CLI inspect/extract/check, open-source and non-commercial use |
| **Pro Seat** | **£290/yr** | 1 seat; offline Ed25519 key ([Buy Pro](https://buy.stripe.com/bJedR96kA12ccYmcxI3Ru05)) | Unlimited segments across 19 formats, local SQLite TMX/TBX fuzzy memory and leverage engine, SDLXLIFF/MQXLIFF migration, batch LQA gate with MQM and SARIF 2.1.0 |
| **Team** | **£990/yr** | 5-seat packs · £198/seat/yr · scale up to 45 seats at checkout; unlimited words & locales ([Buy Team](https://buy.stripe.com/aFa3cv7oE7qA2jI0P03Ru06)) | Single-binary Web CAT & TMS server (`bifolio-server`) on your own server or cloud, shared TM and TBX termbases, bilingual review packs, GitHub Action PR checks |
| **Site** | **£3,900/yr** | 50 seats (£78/seat/yr); unlimited words & locales ([Buy Site](https://buy.stripe.com/cNi5kDaAQeT25vU1T43Ru07)) | Multi-tenant RBAC and immutable SQLite audit logs, 50 seats with shared TM/TBX on your own infrastructure, direct Rust and WebAssembly engine embedding licence |

Manage existing subscriptions and PDF invoices via the [Stripe Customer Portal](https://billing.stripe.com/p/login/5kQdR9eR6fX66zY2X83Ru00). Live Web Studio and licence retrieval run at [https://bifolio.io](https://bifolio.io) and `https://licence.bifolio.io`.

---

## Licensing

Bifolio is published by **ALGD LTD** (Company No. `NI744090`, 121 Glencam Road, Omagh, Tyrone, BT79 7HB, United Kingdom) under a dual-scope license structure:

- **Core engines, CLI, WASM studio, TMS server, web studio, and billing worker:** Business Source License 1.1 ([LICENSE](./LICENSE)). Free for evaluation, open-source projects, non-commercial use, and Free-tier single-file / 500-segment browser usage. Automatically converts to **Apache License 2.0** on **2030-12-03**. Commercial production licences are available self-serve at [https://bifolio.io](https://bifolio.io).
- **GitHub Action (`plugins/github-action/`), VS Code extension (`plugins/vscode/`), and synthetic benchmark generators (`bench/gen_lqa_corpus.py`):** MIT License ([LICENSE-MIT-PLUGINS](./LICENSE-MIT-PLUGINS)).

---

## Documentation Index

- [docs/MANUAL.md](./docs/MANUAL.md) — Reference manual (installation, Ed25519 licensing, CLI subcommands, `bifolio.toml`, all 44 LQA rules, TMS server setup, GitHub Action, VS Code extension)
- [docs/MIGRATION.md](./docs/MIGRATION.md) — Step-by-step migration guides from RWS Trados Studio, memoQ, Phrase TMS, Lokalise, and Crowdin
- [docs/BENCHMARKS.md](./docs/BENCHMARKS.md) — Independent headless judge architecture, external oracles, corpus licenses, and full benchmark reproduction
- [docs/SCOREBOARD.md](./docs/SCOREBOARD.md) — Automated judge run history (`a4840a0`)
- [docs/CLI_CONTRACT.md](./docs/CLI_CONTRACT.md) — Frozen CLI exit codes and JSON output contracts
- [docs/identity.md](./docs/identity.md) — Bilingual Codex visual identity tokens, signature detail, and voice guidelines
- [docs/GROWTH-ROUNDTABLE.md](./docs/GROWTH-ROUNDTABLE.md) — Five-seat Growth Roundtable scorecard, adjudications, and shipped conversion updates
- [docs/LAUNCH-KIT.md](./docs/LAUNCH-KIT.md) — Founder-voice distribution kit, awesome-list PRs, directory checklist, and 45-second demo script
- [docs/LAUNCH_DRAFTS.md](./docs/LAUNCH_DRAFTS.md) — Synced channel launch drafts

---

## Current Limitations

The following items remain scheduled ahead of general availability (GA):

1. **M3 Tauri desktop shell (`#1`):** Bifolio ships today as signed native CLI binaries (macOS Developer ID + Apple notarisation, Windows Azure Trusted Signing, static Linux musl), a zero-install browser WASM studio at [https://bifolio.io/studio](https://bifolio.io/studio), and a single-binary Web CAT/TMS server (`bifolio-server`). A packaged Tauri desktop shell is queued for M3.
2. **Continuous pre-GA parser fuzzing (`#2`):** An 8-target libFuzzer campaign (90s/target, `3,636,679` clean post-fix executions, 0 crashes/OOMs) is complete; extended 1-hour continuous runs per parser are scheduled before GA sign-off.
3. **Marketplace listings (`#5`):** The MIT VS Code extension ships as a packaged `.vsix` on [GitHub Releases](https://github.com/Huckcity/bifolio/releases/latest) and the MIT GitHub Action lives in `plugins/github-action/`; public Visual Studio Marketplace and GitHub Marketplace store listings are pending publisher verification.
