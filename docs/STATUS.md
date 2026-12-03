# Bifolio — Status & Resume Log

**Last Updated:** 2026-12-03  
**Current Milestone:** Pre-Release Complete (**7/7 Independent Judges PASS on `--full` at `a4840a0`**, **139/139 Rust tests + 5/5 Worker tests PASS**, **8/8 libFuzzer targets = 3,636,679 clean post-fix execs / 0 crashes**, docs & BSL 1.1 / MIT licences landed)  
**Active Branch:** `main`  
**Repo Path:** `/home/adam/switchboard/streams/s8pqmp/repos/bifolio`

---

## Current State

- **All Workstreams (WS-0 through WS-9) Merged & Independently Verified on `main`:**
  - Core Engines: `bifolio-core`, `bifolio-format` (100% across all 7 format conformance & round-trip metrics + `68f1da9` double-BOM hardening), `bifolio-srx` (99.903% F1, 26.23x Okapi), `bifolio-icu` (100% CLDR 49 / FormatJS / Fluent + `4ddb416` UTF-8 escape & bounded exponent hardening), `bifolio-tm` (99.54% R@5, r=0.9991, 4,935.1 qps on 105k TUs), `bifolio-lqa` (44 rules, 100% P / 100% R / 100% CritR, SARIF OK), `bifolio-sync` (38/38 tests), `bifolio-licence` + `worker/` (14/14 Rust + 5/5 Worker tests + live ALGD Stripe sandbox 4242 E2E).
  - Surfaces & Plugins: `bifolio-cli` (all 21 subcommands including `diff`, `align`, `migrate`, `review-pack`, `sync-plan`), `bifolio-wasm` (rebuilt post-fuzz-fix on `a4840a0`, 3.53 MB raw / 1.03 MB gzip), `web/` (Vite build PASS, 7/7 Playwright routes verified at 1440px & 380px, WCAG AA 21/21, XSS-clean, copy-lint clean), `bifolio-server` (37/37 security/isolation/RBAC/WS/E2E tests), `plugins/github-action` (`shellcheck` clean), `plugins/vscode` (`tsc` clean).
  - Hardening & Docs: 8-target standalone libFuzzer suite (`fuzz/`, **3,636,679** clean post-fix execs, 3 real bugs found & fixed, 0 crashes/OOMs), `README.md`, `LICENSE` (BSL 1.1), `LICENSE-MIT-PLUGINS`, `CLAUDE.md`, `docs/{MANUAL,MIGRATION,BENCHMARKS,LAUNCH_DRAFTS}.md`, `.github/workflows/{ci,release,pages}.yml`.
- **Workspace & Hygiene Verification (`a4840a0`):**
  - `cargo fmt --all -- --check`: PASS
  - `cargo clippy --workspace --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo test --workspace`: **139/139 PASS**
  - `node --test worker/test/worker.test.ts`: **5/5 PASS**
  - `cd web && npm run build`: **PASS** (771 ms)
  - `git log --format='%ae %ce' | sort -u`: strictly `3668866+Huckcity@users.noreply.github.com`
  - Temporary `worktrees/` & `targets/` directories: 100% cleaned up.

---

## Final Full-Corpus Scoreboard (`a4840a0`, `--full`, 202.77s — 7/7 PASS)

| Component | Judge | Charter Target | Verified `--full` Score | Elapsed | Status |
|---|---|---|---|---|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 >=99%/100%, XSD/PO/FTL/XML/TMX 100% | XLIFF2 100.0%/100.0%, XSD 100.0%, PO 100.0%, FTL 100.0%, XML 100.0%, TMX 100.0% | 157.7s | **PASS** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, F1 >=99%, >=5.0x Okapi | XSD=OK, F1 99.903%, 26.23x Okapi | 3.3s | **PASS** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent >=99% | CLDR49 100.0%, FormatJS 100.0%, Fluent 100.0% | 0.4s | **PASS** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps | DTD=OK, R@5 99.54%, r=0.9991, 4,935.1 qps | 36.6s | **PASS** |
| **bifolio-lqa** | `bench/judge_lqa.py` | P >=98%, R >=98%, CritR 100%, SARIF valid | P 100.0%, R 100.0%, CritR 100.0%, SARIF=OK | 0.2s | **PASS** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 100%, SDL/MQXLIFF 100%, Stripe E2E | Crypto 100.0% (8/8), Mig 100.0% (2/2), Stripe=OK | 0.2s | **PASS** |
| **bifolio-e2e** | `bench/judge_e2e.py` | ExtVal 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 100.0% (26/26), SARIF=OK, 5.61x tikal | 4.1s | **PASS** |

---

## Operator Approvals Owed (Batched — Do Not Execute Before Approval)

1. **Domain Purchase:** Register `bifolio.io` (or `getbifolio.com` / `bifolio.tools`) — RDAP/whois confirmed unregistered; `bifolio.dev/.com/.app` are taken.
2. **Live Stripe Objects & Cutover:** Sandbox 4242 E2E proved on `acct_1UKdiKRCupACf0ZE`; approve live Stripe products/prices/payment links (£290/yr Pro, £990/yr Team, £3,900/yr Site) and live webhook endpoint.
3. **Public Hosting / Registry Publish:** Approve GitHub repo creation/push (`Huckcity/bifolio`), GitHub Pages + Cloudflare Worker production deploy, and crates.io/npm publishing if desired.
