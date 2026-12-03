# Bifolio — Status & Resume Log

**Last Updated:** 2026-12-03  
**Current Milestone:** **v0.3.0 Released (Native Tauri v2 Desktop App, Single-Binary Self-Hosted Team TMS `/tms`, 8-CPU-Hour Extended Parser Fuzzing, Live ALGD Stripe, `https://bifolio.io`, `https://licence.bifolio.io`)**  
**Active Branch:** `main`  
**Repo Path:** `/home/adam/switchboard/streams/s8pqmp/repos/bifolio`

---

## Live Production Infrastructure (2026-12-03)

- **Domain & Hosting:** `https://bifolio.io` (Cloudflare Registrar, `$32.00 USD`, renews `2027-12-03`, `auto_renew: true`, Zone ID `7f493ac95b05a1bb67f75e447ba189d7`). GitHub Pages custom domain with HTTPS enforced; `www.bifolio.io` 301s to `https://bifolio.io`. 13 static prerendered routes including `/studio` and `/tms`. Cloudflare Email Routing enabled (`support@`, `hello@`, `licence@bifolio.io` → `adam@algd.store`, DMARC `p=reject`).
- **Licence & Billing Worker:** `https://licence.bifolio.io` (Cloudflare Worker `bifolio-billing-worker`, KV `bifolio-licences` `0ae7528944094ab3b631dfdf78c65bed`, `GET /health` → HTTP 200 `ok: true, mode: "live", key_id: "prod-2026-1"`).
- **Production Ed25519 Keypair (`prod-2026-1`):** Public key `de737530eca8ffa18cb0cf3090daca431c77e03c08ceff824258995a17b1efc4` embedded in `crates/bifolio-licence/src/keyring.rs` (`dev-1` gated strictly to `#[cfg(any(test, debug_assertions, feature = "bench-key"))]`, excluded from production `--release` binaries); private key stored in workstation encrypted `secrets` store (`BIFOLIO_LICENCE_ED25519_PRIVATE_KEY`) and Cloudflare Worker secret.
- **Native Desktop App (`v0.3.0`, Issue `#1` Closed):** Standalone Tauri v2 workspace in `desktop/` (`io.bifolio.desktop`, 18 in-process Rust engine commands, OS file associations for `.xlf`, `.xliff`, `.sdlxliff`, `.mqxliff`, `.po`, `.pot`, `.ftl`, `.tmx`, `.tbx`, 16/16 Rust backend tests, `.github/workflows/desktop-release.yml` publishing macOS `.dmg`, Windows `.msi`/`.exe`, Linux `.deb`/`.AppImage`, and `DESKTOP-SHA256SUMS.txt`).
- **Self-Hosted Team TMS UI (`v0.3.0`):** `bifolio-server --static-dir <DIR>` / `BIFOLIO_STATIC_DIR` serves the `/tms` collaborative facing-page CAT workbench, project/document/TMX/TBX dashboard, live `/ws/projects/:id` WebSocket sync, SQLite TM fuzzy match & concordance, 44-rule LQA & SARIF export, RBAC member/audit management, and offline Ed25519 licence activation (39/39 server security & isolation tests).
- **CLI Pro+ Tier Gating (`v0.2.0+`):** `bifolio-cli` enforces Pro+ offline Ed25519 verification via `check_feature()` on `tm-import`, `tm-export`, `tm-query`, `tm-analyze`, `lqa --sarif`, `lqa --batch`, `migrate`, `diff`, `align`, `review-pack`, `sync-plan`, and `pipeline` (exit code `3` with `https://bifolio.io/#pricing` guidance and `--json` error object when unlicensed; key precedence `--licence <key-or-file>` -> `BIFOLIO_LICENCE_KEY` -> `~/.config/bifolio/licence.key`). Free commands (`inspect`, `extract`, `reconstruct`, `roundtrip`, `segment`, `srx-export`, `icu-parse`, `icu-plural`, `ftl-parse`, single-file `lqa`, `licence verify`/`status`) remain unlocked with no key.
- **Live ALGD Stripe (`acct_1UMSZOI9ym0eRrS2` — public name ALGD, statement `ALGDLTD`, Lookout key `woodshed`):**
  - **Pro (£290/yr, 1 seat):** `prod_Vk7fC7tWJzJxhR` / `price_1UidQUI9ym0eRrS26e7S7gJc` / `plink_1UidQVI9ym0eRrS2q8oaJL8n` → `https://buy.stripe.com/bJedR96kA12ccYmcxI3Ru05`
  - **Team (£990/yr, 5-seat packs, 5–45 seats at checkout):** `prod_Vk7ft2hZJyN46l` / `price_1UidQWI9ym0eRrS2g1BNGBcA` / `plink_1UidQXI9ym0eRrS2AOOIwRrO` → `https://buy.stripe.com/aFa3cv7oE7qA2jI0P03Ru06`
  - **Site (£3,900/yr, 50 seats):** `prod_Vk7fHNcrOhhODj` / `price_1UidQYI9ym0eRrS2DRmxInM7` / `plink_1UidQZI9ym0eRrS2vAKo8z6E` → `https://buy.stripe.com/cNi5kDaAQeT25vU1T43Ru07`
  - **Customer Portal:** `bpc_1UidQhI9ym0eRrS2ybq1WH5C` → `https://billing.stripe.com/p/login/5kQdR9eR6fX66zY2X83Ru00`
  - **Live Webhook:** `we_1UidQiI9ym0eRrS23wxRnYr9` → `https://licence.bifolio.io/api/webhook` (signing secret stored in `secrets` as `BIFOLIO_STRIPE_WEBHOOK_SECRET` + Worker secret)
- **Signed Releases (`v0.3.0`):** `.github/workflows/release.yml` + `.github/workflows/desktop-release.yml` publish Developer ID signed & notarised macOS CLI & `.dmg`, Azure Trusted Signed Windows CLI & `.msi`/`.exe`, static Linux musl CLI & `.deb`/`.AppImage`, `bifolio-vscode-v0.3.0.vsix`, `SHA256SUMS.txt`, and `DESKTOP-SHA256SUMS.txt`.
- **Estate & Monitoring:** Registered in `Huckcity/factory/estate/estate.json`, `Huckcity/lookout/src/config.js` (`bifolio.io` page check, `licence.bifolio.io/health` `json-ok` check, all 3 Stripe Payment Links under `woodshed`), and `~/dev/homelab` Estate board + owners config.

---

## Final Full-Corpus Scoreboard (`bifolio 0.3.0`, `--full`, 214.89s — 7/7 PASS)

| Component | Judge | Charter Target | Verified `--full` Score | Elapsed | Status |
|---|---|---|---|---|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 >=99%/100%, XSD/PO/FTL/XML/TMX 100% | XLIFF2 100.0%/100.0%, XSD 100.0%, PO 100.0%, FTL 100.0%, XML 100.0%, TMX 100.0% | 166.7s | **PASS** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, F1 >=99%, >=5.0x Okapi | XSD=OK, F1 99.903%, 27.7x Okapi | 3.7s | **PASS** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent >=99% | CLDR49 100.0%, FormatJS 100.0%, Fluent 100.0% | 0.5s | **PASS** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps | DTD=OK, R@5 99.54%, r=0.9991, 4,481.9 qps | 38.2s | **PASS** |
| **bifolio-lqa** | `bench/judge_lqa.py` | P >=98%, R >=98%, CritR 100%, SARIF valid | P 100.0%, R 100.0%, CritR 100.0%, SARIF=OK | 0.3s | **PASS** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 100%, CLI gating 100%, SDL/MQXLIFF 100%, Stripe E2E | Crypto 100.0% (8/8), Gate 100.0% (12/12), Mig 100.0% (2/2), Stripe=OK | 0.3s | **PASS** |
| **bifolio-e2e** | `bench/judge_e2e.py` | ExtVal 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 100.0% (26/26), SARIF=OK, 5.75x tikal | 4.8s | **PASS** |

- **Extended Fuzzing (`fuzz/`, Issue `#2` Closed):** 8 libFuzzer + ASan targets × 3,601s each (8.00 CPU-hours), **59,494,307** clean post-fix execs (**81,145,174** total Wave 4 execs, 0 crashes/OOMs/timeouts). Caught & closed 2 additional Wave 4 DoS/crash bugs (`03b402d` Fluent/ICU recursion guard, `5869c62` glob brace-expansion DoS & iterative `**` matching).
- **Test Suites:** 148/148 workspace Rust tests + 16/16 desktop Rust tests + 8/8 worker tests PASS.

---

## Remaining Open Items (Tracked on Estate Board)

1. **`#5` (`needs-adam`):** External marketplace publisher listings (Visual Studio Marketplace publisher creation + `VSCE_PAT` [requires reCAPTCHA/DNS TXT] and GitHub Marketplace publish checkbox for `plugins/github-action`). Native macOS/Windows code signing and `.vsix` release packaging are already complete.
2. **`#6` (`needs-adam`):** Review and post public launch drafts in `docs/LAUNCH-KIT.md` (updated with live `https://bifolio.io` URLs and `v0.3.0` results) when ready.
