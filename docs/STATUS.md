# Bifolio — Status & Resume Log

**Last Updated:** 2026-12-03  
**Current Milestone:** Foundation (Commits 1–2 complete; ready for M1 parallel execution)  
**Active Branch:** `main`  
**Repo Path:** `/home/adam/switchboard/streams/s8pqmp/repos/bifolio`

---

## Current State

- **Commit 1 (`docs/PICK.md`, `e2a5b8a`):** Landed — records full 8-cluster Google Ads Keyword Planner study (GBP), incumbent pricing with official URLs, free-tool comparison, 6 independent local headless judges + real public corpora, estate duplicate check, domain availability, self-serve pricing, and zero-regulatory-claims policy.
- **Commit 2 (Charter, Frozen Contracts & Workspace Skeleton):** Landed — establishes `docs/CHARTER.md`, `docs/WORKSTREAMS.md`, `docs/STATUS.md`, `.gitignore`, workspace `Cargo.toml` (11 crates), frozen `crates/bifolio-core` contracts, and compiling stubs for all 10 downstream crates (`cargo check --workspace`, `cargo test -p bifolio-core`, and `wasm32-unknown-unknown` check all pass with zero warnings).

---

## Next 3 Actions

1. **Stand up independent judge harnesses (`WS-1`):** Download verified OASIS XLIFF 2.1/1.2 XSD & Schematron, OpenXLIFF TMX/SRX/TBX schemas, Okapi `tikal` 1.48.0, npm `cldr-core@49.0.0` + `@formatjs/icu-messageformat-parser@3.5.23` + `@fluent/syntax@0.19.0`, and sparse-checkout real corpora (Mozilla Firefox `.ftl`, GNOME/Git `.po`, Thunderbird Android `strings.xml`, OPUS GNOME/KDE4/Ubuntu TMX) under gitignored `bench/tools/` and `bench/corpus/`, then implement `bench/judge_*.py`.
2. **Launch parallel M1 core engine workstreams (`WS-2` through `WS-6`):**
   - `bifolio-format` (XLIFF 2.1/2.0/1.2, PO/POT, Fluent, Android XML, JSON/i18next/ARB, TMX 1.4b, TBX v3)
   - `bifolio-srx` (LISA SRX 2.0) & `bifolio-icu` (ICU MF 1 & 2, CLDR 49 plurals/ordinals, placeholders, pseudo-l10n)
   - `bifolio-tm` (SQLite + trigram candidate index, ICE 101%/100% + Levenshtein/token/tag fuzzy scoring, leverage report)
   - `bifolio-lqa` (35+ rules across 7 categories, MQM & SARIF 2.1.0)
   - `bifolio-licence` (Ed25519 offline signing/verification) & `worker/` (Stripe sandbox billing fulfillment)
3. **Wire M1 delivery surfaces (`WS-7` & `WS-8`):** Build `bifolio-cli`, `bifolio-wasm`, and the `web/` landing/pricing + WASM browser studio, then verify all M1 numeric exit gates + Stripe sandbox 4242 E2E + Playwright desktop/380px checks.

---

## Operator Approvals Owed (Batched — Do Not Execute Before Approval)

1. **Domain Purchase:** Register `bifolio.io` (or `getbifolio.com` / `bifolio.tools`) — RDAP/whois confirmed unregistered; `bifolio.dev/.com/.app` are taken.
2. **Live Stripe Objects & Cutover:** After proving end-to-end checkout & licence issuance in ALGD Stripe sandbox (`4242` card), approve creation of live Stripe products/prices/payment links (£290/yr Pro, £990/yr Team, £3,900/yr Site) and webhook endpoint.
3. **Public Hosting / Registry Publish:** Approve Cloudflare Pages/Worker production deploy, GitHub repo visibility (`Huckcity/bifolio`), and crates.io/npm package publishing if desired.
