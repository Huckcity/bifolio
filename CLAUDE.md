# CLAUDE.md — Bifolio Repository Guide

## Tracking & Estate Board

- All work in flight for Bifolio is tracked on the private Estate board: `https://github.com/users/Huckcity/projects/1`.
- Use the `board` skill before picking up new work and when closing or filing operator-owed items (domain purchase, live Stripe cutover, public deploy approvals).
- Read `docs/STATUS.md`, `docs/CHARTER.md`, and `docs/SCOREBOARD.md` before modifying engines or contracts.

## Workspace Layout

Rust 2024 workspace (`Cargo.toml`, `unsafe_code = "forbid"` across all crates):

| Path | Role |
|---|---|
| `crates/bifolio-core` | Frozen shared IR types (`Document`, `Segment`, `RichText`, `TmMatch`, `LqaReport`, `SarifReport`, `LicenceClaims`, `LicenceStatus`) and engine traits |
| `crates/bifolio-format` | Lossless skeleton-preserving codecs for 19 `SourceFormat` variants (XLIFF 2.1/2.0/1.2, SDLXLIFF, MQXLIFF, PO/POT, Fluent, Android XML, Apple `.strings`/`.xcstrings`, JSON/i18next/ARB/YAML, `.properties`, TMX 1.4b, TBX v3) |
| `crates/bifolio-srx` | LISA SRX 2.0 XML parser/exporter and multilingual sentence segmenter |
| `crates/bifolio-icu` | ICU MessageFormat 1 & 2 parser, CLDR 49 cardinal/ordinal plural evaluator, placeholder extractor, Fluent `.ftl` parser, deterministic pseudo-localization |
| `crates/bifolio-tm` | SQLite WAL + trigram/bigram CSR index + bit-parallel Myers fuzzy matcher, concordance, CAT leverage matrix |
| `crates/bifolio-lqa` | 44 deterministic LQA rules across 7 categories, MQM quality scoring, OASIS SARIF 2.1.0 emitter |
| `crates/bifolio-sync` | Semantic bilingual diff & 3-way merge, HTML/TSV/CSV review packs, Gale-Church aligner, SDLXLIFF/MQXLIFF/Lokalise/Crowdin migration, `bifolio.toml` manifest & sync planner |
| `crates/bifolio-licence` | Offline Ed25519 licence signing/verification (`BFL1.*` / `BIFOLIO-v1.*`), key rotation, revocation, tier feature gates |
| `crates/bifolio-cli` | Unified `bifolio` CLI implementing `docs/CLI_CONTRACT.md` |
| `crates/bifolio-wasm` | `wasm-bindgen` browser engine powering `web/` |
| `crates/bifolio-server` | Multi-tenant Axum + SQLite WAL TMS HTTP/WebSocket server with RBAC and Stripe webhook guard |
| `web/` | React 19 + Vite 6 product site, editorial documentation, and WASM Browser Studio |
| `worker/` | Cloudflare Worker for Stripe Checkout webhook fulfillment and Ed25519 licence issuance |
| `plugins/github-action/` | Composite GitHub Action for PR LQA gates and SARIF Code Scanning upload (MIT) |
| `plugins/vscode/` | VS Code live LQA, ICU/Fluent diagnostics, and pseudo-localization extension (MIT) |
| `bench/` | 7 independent headless judges, corpus fetcher (`fetch_corpus.sh`), and `scoreboard` runner |

## Verification Gates

Run these checks before merging any change to `main`:

```bash
# 1. Rust formatting, clippy, workspace tests, and WASM target check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p bifolio-wasm --target wasm32-unknown-unknown

# 2. Cloudflare billing worker tests and web bundle build
node --test worker/test/worker.test.ts
(cd web && npm run build)

# 3. Independent headless judge scoreboard (requires bench/fetch_corpus.sh)
cargo build --release --bin bifolio
python3 bench/scoreboard --fast --bin target/release/bifolio
python3 bench/scoreboard --full --bin target/release/bifolio
```

## Working Rules

- **Contract freeze:** Keep `crates/bifolio-core` public types and `docs/CLI_CONTRACT.md` backwards-compatible.
- **Independent judges:** Never weaken `bench/judge_*.py` thresholds or cherry-pick subsets; fix the engine if a gate fails.
- **Billing safety:** Never commit secrets or pass live Stripe keys (`sk_live_`, `rk_live_`) without explicit operator approval and `ALLOW_LIVE_STRIPE=1`.
- **Copy & claims:** Make zero regulatory compliance claims. Write plain, direct technical English without punchline constructions.
