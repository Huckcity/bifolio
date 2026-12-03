# Bifolio — Status & Resume Log

**Last Updated:** 2026-12-03  
**Current Milestone:** Wave 1 & Wave 2 Unified Platform Complete (**7/7 Independent Judges PASS on `--full`**, **137/137 Rust tests + 5/5 Worker tests PASS**); ready for M3 fuzzing, release hardening, and final QA (`WS-9`)  
**Active Branch:** `main`  
**Repo Path:** `/home/adam/switchboard/streams/s8pqmp/repos/bifolio`

---

## Current State

- **Unified Codebase Size (`41e7db2`):** **69,591 lines of authored code** across 135 files:
  - Rust (`crates/**/*.rs`): **56,361 lines** (86 files across all 11 crates)
  - Web Studio & Product Site (`web/src/**/*.{ts,tsx,css}` excl. `wasm-pkg`): **4,837 lines** (18 files)
  - Cloudflare Stripe Billing Worker (`worker/{src,test,scripts}`): **2,279 lines** (7 files)
  - Ecosystem Plugins (`plugins/{github-action,vscode}`): **1,386 lines** (10 files)
  - Independent Headless Judges & Helpers (`bench/`): **4,728 lines** (14 files)
  - Documentation (`docs/*.md`): **687 lines** (6 files)
- **All Workstreams Merged & Independently Verified on `main`:**
  - `ws/icu` (`b034efd`): CLDR 49 (100.0%), ICU MF1/MF2 (FormatJS 100.0%), Fluent 1.0 (100.0%), placeholders & pseudo-l10n.
  - `ws/lqa` (`db5e177`): 44 deterministic LQA rules across 7 categories, MQM & SARIF 2.1.0 (100.0% P / 100.0% R / 100.0% CritR).
  - `ws/srx` (`3e0e7d6`): LISA SRX 2.0 XML + UAX #29 + multilingual default rules (99.903% F1 vs Okapi across 2,574 paragraphs, 27.26x Okapi speed).
  - `ws/tm` (`9af3b6e`): SQLite WAL + trigram/bigram CSR index + bit-parallel Myers edit distance (99.54% Recall@5, r=0.9991, 4,975.2 qps on 105,000 OPUS TUs).
  - `ws/format` (`1da6cb5`) + E2E/perf polish (`6f476db`): OASIS XLIFF 2.1 strict core/module validator (51/51 valid, 157/157 invalid rejected), lossless PO/Android/FTL/TMX/TBX/Apple/JSON/YAML/Properties codecs + E2E pipeline (100.0% ExtVal 26/26, 5.29x Okapi `tikal`).
  - `ws/licence` (`f452e2e`): Hardened Ed25519 offline licensing + Cloudflare Stripe Billing Worker + live ALGD Tests Stripe sandbox (`acct_1UKdiKRCupACf0ZE`) 4242 Playwright checkout -> 5 HTTP 200 webhooks -> Ed25519 key verified by real `bifolio` CLI -> Pro-to-Team upgrade & cancel/revoke lifecycle.
  - `ws/sync` (`f4f5565`): Bilingual semantic diff & 3-way merge, HTML/TSV/CSV bilingual review packs, Gale-Church aligner, Trados/memoQ/Lokalise/Crowdin migration, `bifolio.toml` sync planner (38/38 tests PASS).
  - `ws/web` (`302617c` + `b84122c`): `bifolio-wasm` rebuilt on `main` with full `bifolio-format` engine (3.52 MB raw / 1.03 MB gzipped) + React/Vite editorial landing/studio/compare/docs/legal site (`tsc -b && vite build` PASS; 7/7 Playwright routes verified at 1440px & 380px, WCAG AA 21/21, XSS-clean, copy-lint clean).
  - `ws/server` (`41e7db2`): Multi-tenant Axum + SQLite WAL TMS server (37/37 auth/RBAC/cross-tenant isolation/rate-limit/WebSocket/Stripe/E2E tests PASS) + `shellcheck`-clean GitHub Action + compiled VS Code diagnostics extension.
- **Unified Workspace Gates (`41e7db2`):** `cargo fmt --all -- --check` PASS, `cargo clippy --workspace --all-targets -- -D warnings` PASS (0 warnings), `cargo test --workspace` **137/137 PASS**, `cargo check -p bifolio-wasm --target wasm32-unknown-unknown` PASS, `node --test worker/test/worker.test.ts` **5/5 PASS**, `cd web && npm run build` PASS. All temporary worktrees removed cleanly.

---

## Unified Full-Corpus Scoreboard (`41e7db2`, `--full`, 204.04s — 7/7 PASS)

| Component | Judge | Charter Target | Verified `--full` Score | Elapsed | Status |
|---|---|---|---|---|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 >=99%/100%, XSD/PO/FTL/XML/TMX 100% | XLIFF2 100.0%/100.0%, XSD 100.0%, PO 100.0%, FTL 100.0%, XML 100.0%, TMX 100.0% | 159.3s | **PASS** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, F1 >=99%, >=5.0x Okapi | XSD=OK, F1 99.903%, 27.26x Okapi | 3.2s | **PASS** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent >=99% | CLDR49 100.0%, FormatJS 100.0%, Fluent 100.0% | 0.4s | **PASS** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps | DTD=OK, R@5 99.54%, r=0.9991, 4,975.2 qps | 36.5s | **PASS** |
| **bifolio-lqa** | `bench/judge_lqa.py` | P >=98%, R >=98%, CritR 100%, SARIF valid | P 100.0%, R 100.0%, CritR 100.0%, SARIF=OK | 0.2s | **PASS** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 100%, SDL/MQXLIFF 100%, Stripe E2E | Crypto 100.0% (8/8), Mig 100.0% (2/2), Stripe=OK | 0.2s | **PASS** |
| **bifolio-e2e** | `bench/judge_e2e.py` | ExtVal 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 100.0% (26/26), SARIF=OK, 5.29x tikal | 4.0s | **PASS** |

---

## Next 3 Actions (M3 Final Release Readiness)

1. Run `cargo-fuzz` hardening targets across XLIFF, PO, Fluent, ICU, TMX, and SRX parsers (`WS-9`).
2. Run independent final QA audit (cross-check claims vs scoreboard, verify README/docs/release binaries, re-verify Playwright on rebuilt WASM bundle).
3. Present batched operator approval packet (domain registration, live Stripe cutover, public deploy/repo visibility).

---

## Operator Approvals Owed (Batched — Do Not Execute Before Approval)

1. **Domain Purchase:** Register `bifolio.io` (or `getbifolio.com` / `bifolio.tools`) — RDAP/whois confirmed unregistered; `bifolio.dev/.com/.app` are taken.
2. **Live Stripe Objects & Cutover:** Sandbox 4242 E2E proved on `acct_1UKdiKRCupACf0ZE`; approve live Stripe products/prices/payment links (£290/yr Pro, £990/yr Team, £3,900/yr Site) and live webhook endpoint.
3. **Public Hosting / Registry Publish:** Approve Cloudflare Pages/Worker production deploy, GitHub repo visibility (`Huckcity/bifolio`), and crates.io/npm package publishing if desired.
