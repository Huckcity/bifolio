# Bifolio — Status & Resume Log

**Last Updated:** 2026-12-03  
**Current Milestone:** Spine Complete (Commit 3 landed; Wave 1 engine sprints ready to launch)  
**Active Branch:** `main`  
**Repo Path:** `/home/adam/switchboard/streams/s8pqmp/repos/bifolio`

---

## Current State

- **Commit 1 (`e2a5b8a`, `docs/PICK.md`):** Landed — records full 8-cluster Google Ads Keyword Planner study (GBP), incumbent pricing with official URLs, free-tool comparison, 6 independent local headless judges + real public corpora, estate duplicate check, domain availability, self-serve pricing, and zero-regulatory-claims policy.
- **Commit 2 (`b78fe5a`, Charter & Frozen Contracts):** Landed — establishes `docs/CHARTER.md`, `docs/WORKSTREAMS.md`, `docs/STATUS.md`, `.gitignore`, 11-crate workspace `Cargo.toml` + `Cargo.lock`, and frozen `crates/bifolio-core` contracts (2,093 lines across 10 modules).
- **Commit 3 (The Spine — Walking Skeleton, CI, External Judges & Baseline Scoreboard):** Landed:
  - `.github/workflows/ci.yml` (Linux/macOS/Windows `fmt`/`clippy`/`test` + Linux `wasm32-unknown-unknown`) and `.github/workflows/release.yml` (cross-platform `bifolio` release binaries).
  - `docs/CLI_CONTRACT.md` freezing all 16 `bifolio` CLI subcommands, exit codes, and `--json` schemas.
  - Walking skeleton implementations across `bifolio-format`, `bifolio-srx`, `bifolio-icu`, `bifolio-tm`, `bifolio-lqa`, `bifolio-sync`, `bifolio-licence`, and `bifolio-cli` passing `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `wasm32-unknown-unknown`.
  - Complete `bench/` independent judge rig (`fetch_corpus.sh`, `gen_lqa_corpus.py`, 7 headless judges, `scoreboard`) + verified public corpora under gitignored `bench/corpus/` (3,053 Mozilla `.ftl`, 226 GNOME/Git `.po`, 127 Android `strings.xml`, 211 OASIS XLIFF2 `.xlf`, 105 Fluent fixture `.ftl`, 8 OPUS TMX files / 2,068,014 TUs).

---

## Baseline Walking-Skeleton Scoreboard (`--fast`, `target/release/bifolio`)

| Component | Judge | Charter Target | Baseline Score | Status |
|---|---|---|---|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 valid >=99%, invalid 100%, XSD/msgfmt/FTL/Android/TMX 100% | XLIFF2 100.0%/1.67%, XSD 100.0%, PO 5.0%, FTL 100.0%, XML 13.33%, TMX 0.0% | **FAIL** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, Boundary F1 >=99% vs Okapi, >=5.0x speed | XSD=OK, F1 97.69%, 133.84x Okapi | **FAIL** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent fixtures >=99% | CLDR49 82.166%, FormatJS 91.941%, Fluent 37.76% | **FAIL** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps (100k+ TUs) | DTD=OK, R@5 44.83%, r=0.5302, 91.8 qps | **FAIL** |
| **bifolio-lqa** | `bench/judge_lqa.py` | Prec >=98%, Rec >=98%, Critical Rec 100%, SARIF 2.1.0 valid | P 93.24%, R 54.44%, CritR 69.84%, SARIF=OK | **FAIL** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 crypto/tamper 100%, SDL/MQXLIFF 100%, Stripe sandbox E2E | Crypto 100.0%, Mig 100.0%, Stripe=PENDING | **FAIL** |
| **bifolio-e2e** | `bench/judge_e2e.py` | External validators 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 81.82%, SARIF=OK, 13.63x tikal | **FAIL** |

---

## Next 3 Actions

1. **Launch parallel Wave 1 Core Engine sprints (`WS-2` through `WS-6`):**
   - `WS-2` (`bifolio-format`): full OASIS XLIFF 2.1 validation (reject 100% invalid), lossless PO/Android XML/TMX/TBX/Fluent/JSON codecs.
   - `WS-3` (`bifolio-srx` & `bifolio-icu`): full LISA SRX 2.0 Okapi-compatible rules (`F1 >= 99%`), full CLDR 49 plural/ordinal rules (`100%`), full ICU MF 1 & 2 parser (`>= 99.5%` FormatJS), and full Fluent parser (`>= 99%` fixtures).
   - `WS-4` (`bifolio-tm`): SQLite + trigram/token inverted candidate index with Trados/Okapi fuzzy scoring (`Recall@5 >= 99%`, `>= 2,000 qps` on 100k+ OPUS TUs).
   - `WS-5` (`bifolio-lqa`): full 35+ deterministic LQA rules across all 7 categories (`Prec >= 98%`, `Rec >= 98%`, `CritR 100%`).
   - `WS-6` (`bifolio-sync`, `bifolio-licence`, `worker/`): SDLXLIFF/MQXLIFF/Crowdin/Lokalise migration + Stripe sandbox 4242 checkout-to-CLI activation E2E proof.
2. **Drive every judge in `bench/scoreboard --full` to PASS** and record updated scores in `docs/SCOREBOARD.md`.
3. **Ship M1 surfaces (`WS-7` & `WS-8`):** full `bifolio-wasm` browser bindings, product landing/pricing + WASM Studio (`web/`), and Playwright desktop/380px verification.

---

## Operator Approvals Owed (Batched — Do Not Execute Before Approval)

1. **Domain Purchase:** Register `bifolio.io` (or `getbifolio.com` / `bifolio.tools`) — RDAP/whois confirmed unregistered; `bifolio.dev/.com/.app` are taken.
2. **Live Stripe Objects & Cutover:** After proving end-to-end checkout & licence issuance in ALGD Stripe sandbox (`4242` card), approve creation of live Stripe products/prices/payment links (£290/yr Pro, £990/yr Team, £3,900/yr Site) and webhook endpoint.
3. **Public Hosting / Registry Publish:** Approve Cloudflare Pages/Worker production deploy, GitHub repo visibility (`Huckcity/bifolio`), and crates.io/npm package publishing if desired.
