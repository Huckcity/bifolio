# Bifolio — Status & Resume Log

**Last Updated:** 2026-12-03  
**Current Milestone:** Wave 1 Core Engines + Licensing/Stripe Sandbox Billing Complete (**7/7 Independent Judges PASS**); Wave 2 (`ws/sync`, `ws/web`, `ws/server`) in flight  
**Active Branch:** `main`  
**Repo Path:** `/home/adam/switchboard/streams/s8pqmp/repos/bifolio`

---

## Current State

- **Foundation & Spine (Commits 1–3):** `e2a5b8a` (`docs/PICK.md`), `b78fe5a` (`docs/CHARTER.md`, frozen `crates/bifolio-core`, 11-crate workspace), `76925e7` (walking skeleton, `.github/workflows/{ci,release}.yml`, `docs/CLI_CONTRACT.md`, 7-judge `bench/` suite, baseline `docs/SCOREBOARD.md`).
- **Wave 1 Core Engines Merged & Independently Verified PASS on `main`:**
  - `ws/icu` (`b034efd`): 7,089 lines — **100.0%** CLDR 49 (12,280/12,280), **100.0%** FormatJS (545/545), **100.0%** Placeholders (407/407), **100.0%** Fluent 1.0 fixtures (98/98).
  - `ws/lqa` (`db5e177`): 5,116 lines — 44 rules across 7 categories; **100.0%** Precision, **100.0%** Recall, **100.0%** Critical Recall (1,322/1,322 cases), SARIF 2.1.0 valid.
  - `ws/srx` (`3e0e7d6`): 4,020 lines — SRX 2.0 XSD valid, **99.903%** Boundary F1 across 2,574 multilingual paragraphs, **28.75x** faster than Okapi.
  - `ws/tm` (`9af3b6e`): 4,320 lines — TMX 1.4b DTD valid, **99.54%** Recall@5 vs exact brute-force oracle, **r=0.9991**, **4,863.9 qps** on 105,000 OPUS TUs.
  - `ws/format` (`1da6cb5`) + E2E/perf polish (`6f476db`): 9,326 lines — **100.0%** across all 7 format conformance & round-trip metrics (OASIS XLIFF2 51/51 valid + 157/157 invalid rejected, XSD 8/8, PO 226/226 `msgfmt`, FTL 400/400, Android XML 127/127, TMX DTD valid) + **100.0%** E2E external validation (26/26) at **5.34x** Okapi `tikal` speed.
- **Wave 2 Licensing & Stripe Sandbox Billing Merged & Verified PASS on `main`:**
  - `ws/licence`: `crates/bifolio-licence/` (14/14 Rust tests) + `worker/` (5/5 Node tests, live-key guard, HMAC-SHA256 webhook verification, idempotency, resend) + live ALGD Tests Stripe sandbox (`acct_1UKdiKRCupACf0ZE`) 4242 checkout -> 5 HTTP 200 webhooks -> Ed25519 key verified by real `bifolio` CLI -> Pro-to-Team upgrade & cancel/revoke lifecycle (`judge_sync_licence.py --full`: **100% PASS**).
- **In Flight (Wave 2 Parallel Worktrees):**
  - `ws/sync` (`crates/bifolio-sync/`): Git bilingual diff/3-way merge, bilingual review pack, Gale-Church aligner, Trados/memoQ/Lokalise/Crowdin migration, `bifolio.toml` planner.
  - `ws/web` (`crates/bifolio-wasm/`, `web/`): Compiled WASM engine, editorial product site + interactive WASM Browser Studio + Playwright desktop/380px verification.
  - `ws/server` (`crates/bifolio-server/`, `plugins/`): Multi-tenant Axum + SQLite TMS server + GitHub Action + VS Code extension.

---

## Verified Full-Corpus Scoreboard Summary (All 7/7 Judges PASS on `main`)

| Component | Judge | Charter Target | Verified `--full` Score | Status |
|---|---|---|---|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 >=99%/100%, XSD/PO/FTL/XML/TMX 100% | XLIFF2 100.0%/100.0%, XSD 100.0%, PO 100.0%, FTL 100.0%, XML 100.0%, TMX 100.0% | **PASS** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, F1 >=99%, >=5.0x Okapi | XSD=OK, F1 99.903%, 28.75x Okapi | **PASS** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent >=99% | CLDR49 100.0%, FormatJS 100.0%, Fluent 100.0% | **PASS** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps | DTD=OK, R@5 99.54%, r=0.9991, 4,863.9 qps | **PASS** |
| **bifolio-lqa** | `bench/judge_lqa.py` | P >=98%, R >=98%, CritR 100%, SARIF valid | P 100.0%, R 100.0%, CritR 100.0%, SARIF=OK | **PASS** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 100%, SDL/MQXLIFF 100%, Stripe E2E | Crypto 100.0% (8/8), Mig 100.0% (2/2), Stripe=OK | **PASS** |
| **bifolio-e2e** | `bench/judge_e2e.py` | ExtVal 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 100.0% (26/26), SARIF=OK, 5.34x tikal | **PASS** |

---

## Next 3 Actions

1. Integrate `ws/sync`, `ws/web`, and `ws/server` into `main` with independent verification (`cargo test`, `clippy`, `fmt`, `wasm32`, Node/Vite build, Playwright desktop+380px screenshots, cross-tenant security tests).
2. Run final full-corpus `bench/scoreboard --full` and `cargo-fuzz` hardening pass across parsers (`WS-9`).
3. Prepare final M3 release artifacts and batched operator approval packet.

---

## Operator Approvals Owed (Batched — Do Not Execute Before Approval)

1. **Domain Purchase:** Register `bifolio.io` (or `getbifolio.com` / `bifolio.tools`) — RDAP/whois confirmed unregistered; `bifolio.dev/.com/.app` are taken.
2. **Live Stripe Objects & Cutover:** Sandbox 4242 E2E proved on `acct_1UKdiKRCupACf0ZE`; approve live Stripe products/prices/payment links (£290/yr Pro, £990/yr Team, £3,900/yr Site) and live webhook endpoint.
3. **Public Hosting / Registry Publish:** Approve Cloudflare Pages/Worker production deploy, GitHub repo visibility (`Huckcity/bifolio`), and crates.io/npm package publishing if desired.
