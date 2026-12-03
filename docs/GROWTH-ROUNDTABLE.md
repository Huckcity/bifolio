# Bifolio — Growth Roundtable Summary

Present-truth synthesis of the five-seat marketing, design, and conversion roundtable conducted against `https://bifolio.io` (release `0.1.1`, verified revision `a4840a0`).

## Conversion & Growth Scorecard

| Axis | Before | After | Key Evidence & Movement |
|---|---:|---:|---|
| **1. Search & Click Magnet** | **3 / 10** | **8.5 / 10** | Subroutes (`/studio`, `/compare`, `/docs`) returned HTTP 404 via GitHub Pages SPA fallback; missing `robots.txt`, `sitemap.xml`, `canonical`, OG/Twitter cards, JSON-LD, and switcher landing pages. Fixed by 12 static per-route HTML prerenders (HTTP 200), custom `1200×630` `og-image.png`, `robots.txt`, `sitemap.xml`, per-route `<title>`/meta/canonical/OG/JSON-LD, and 4 factual landing pages (`/xliff-editor`, `/vs-trados`, `/vs-lokalise-crowdin`, `/icu-plural-checker`); pending only live marketplace listings `#5`. |
| **2. First-5s Hook & Positioning** | **5 / 10** | **9 / 10** | Hero opened with build jargon and stale benchmark numbers (`5,028/s`, `28.67×`). Rewritten to buyer outcome ("Ship clean translations on any OS with flat annual pricing"), plain value subhead, synced to verified `a4840a0` figures (`4,935/s`, `26.23×`, `5.61×`, `12,280` CLDR 49 tests, `3.64M` fuzz execs), cleaned of unbuilt Site claims, and verified `copy-lint: clean` across every page. |
| **3. Visual Trust & Craft** | **7.5 / 10** | **9 / 10** | Strong archival codex palette and typography (`Newsreader`, `IBM Plex Sans`, `JetBrains Mono`), undercut by clipped §02 German plural textareas, 4-row Studio header bloat, vermilion comparison highlight colliding with error styling, and sticky mobile chrome. Fixed via auto-sizing textareas (`min-height: 76px`), collapsed 2-row Studio bar, indigo comparison highlight, static mobile masthead with `44px` tap targets, and documented in `docs/identity.md`. |
| **4. Product-Led Proof** | **4 / 10** | **9 / 10** | Clicking `gnome-backup.po` in live Studio caused a white-screen React crash (`m.diff_hints` undefined); `.docx` uploads failed silently; zero signed `0.1.1` binary download links existed on the site; zero local-privacy reassurance sat beside `Upload File`. Fixed with guarded TM hints + `ErrorBoundary`, inline format error banner, seeded `trados-release.sdlxliff` sample, working 1-click LQA `Apply` fixes, local-WASM badge beside Upload, and signed `0.1.1` download links everywhere. |
| **5. Path-to-Buy Friction** | **5 / 10** | **8.5 / 10** | Studio had zero pricing/checkout links; `BILLING_PORTAL_URL` was exported yet never rendered; 14-day refund and Stripe PDF invoice details were hidden in legal subpages; `/success` and `/claim` omitted binary download links. Fixed with `Pricing` in top nav, contextual Studio Pro triggers, live `Manage Billing & Invoices` Portal link, 14-day refund + Stripe PDF invoice trust bar, per-seat math (`£198/seat/yr` Team, `£78/seat/yr` Site), and `/success` + `/claim` binary downloads; pending only Bucket 3 CLI tier gating and Team seat scaling. |
| **Total** | **24.5 / 50** | **44.0 / 50** | Verified locally across all 12 static routes, desktop `1440px` and mobile `380px` (`0` overflow, `0` console/page errors), WCAG ≥ 4.5:1 across all color pairs, and `copy-lint: clean` on all pages. |

## Chair's Explicit Adjudications

Where specialist seats conflicted, the Chair resolved each trade-off explicitly:

1. **Hero proof strip vs. buyer trust pills:** Visual & SEO seats flagged the 3 raw Okapi/OPUS benchmark tiles above the fold as engineer jargon that pushed mobile users past the live workbench; Copy wanted outcome-translated benchmarks kept visible. **Decision:** Replace the above-the-fold benchmark strip with 3 concise buyer trust facts (`100% local in browser`, `Signed 0.1.1 binaries`, `14-day full refund`), and move the verified `a4840a0` benchmark bar (`100.0%` CLDR 49 across `12,280` tests, `4,935` TM lookups/sec on `105k` segments, `26.23×` faster SRX than Okapi, `5.61×` faster E2E than Okapi `tikal`, `3.64M` clean fuzz execs) directly into `§02` with links to `/docs` and GitHub.
2. **Static HTTP-200 prerendered SEO routes vs. calm `/`:** SEO requested 4 high-intent search pages while Design warned against bloating the home page. **Decision:** Keep `/` sharp and uncluttered (cutting the orphaned 3rd `Compare Incumbents` hero button) and ship 4 dedicated static HTTP-200 routes (`/xliff-editor`, `/vs-trados`, `/vs-lokalise-crowdin`, `/icu-plural-checker`) plus static prerendering for every existing route, linked cleanly from the footer and `/compare`.
3. **Free `Export Native File` vs. Pro batch SARIF:** Design noted that vermilion `.btn-primary` on `Export SARIF` visually overshadowed `Export Native File`; Pricing noted that raw SARIF export is a headline Pro commercial deliverable. **Decision:** Give `Export Native File` the primary vermilion `.btn-primary` weight so free translators complete real round-trips, keep `View SARIF` preview free as a secondary button, and turn batch SARIF export into a polite contextual Pro CLI trigger (`Batch SARIF & GitHub Checks in Pro CLI — £290/yr`).
4. **Truthful Site tier copy:** The Skeptical Buyer red-team caught unbuilt Site tier claims ("SSO configuration", "TMX/TBX clusters") and imprecise "desktop workbench" framing. **Decision:** Remove unbuilt SSO and cluster claims everywhere immediately; describe built capabilities accurately (`Multi-tenant RBAC & immutable SQLite audit logs`, `Rust & WebAssembly engine embedding licence`, `Native CLI + own-server Web CAT + Browser WASM Studio`).

## Bucket 1 — Shipped On-Site & Documentation Fixes (Autonomous)

- **Studio stability & PLG upgrades:** Fixed live `gnome-backup.po` crash (`(m.diff_hints ?? []).slice(0, 3)` + React `ErrorBoundary`), added inline supported-format error banner for invalid uploads, added seeded `trados-release.sdlxliff` sample, added 1-click LQA `Apply` fixes, collapsed header to 2 rows with `100% local WebAssembly — files never leave your browser` badge, auto-sized segment textareas (`min-height: 76px`), elevated `Export Native File` to primary CTA, and added contextual Pro CLI upgrade triggers in `>500` segment alerts, TM pane, and batch SARIF action.
- **Hero, pricing & post-purchase funnel:** Rewrote hero headline/subhead/CTAs, cut orphaned 3rd hero button, synced all verified `a4840a0` figures, fixed comparison row highlight to `--indigo-soft`, fixed mobile `380px` nav and `44px` touch targets, wired `BILLING_PORTAL_URL` (`Manage Billing & Invoices`), added pre-buy objection/refund/invoice trust bar, corrected Site tier copy, and added signed `0.1.1` binary download buttons to `/`, `/docs`, `/success`, and `/claim`.
- **Technical SEO & identity:** Added static HTTP-200 per-route HTML prerendering, unique per-route `<title>`, `<meta description>`, `canonical`, OG/Twitter meta tags, `SoftwareApplication` + `FAQPage` JSON-LD, custom `1200×630` `og-image.png`, `robots.txt`, `sitemap.xml`, 4 high-intent landing pages, `docs/identity.md`, and updated `README.md` to lead with live Browser Studio and signed `0.1.1` binaries.

## Bucket 2 — Launch & Distribution Kit (Drafted, Hold for Adam's OK)

Copy-ready, founder-voice distribution drafts live in [docs/LAUNCH-KIT.md](./LAUNCH-KIT.md) (with [docs/LAUNCH_DRAFTS.md](./LAUNCH_DRAFTS.md) synced to `a4840a0` / `0.1.1`):

- **Show HN** (free local WebAssembly XLIFF 2.1 / CLDR 49 / 44-rule LQA workbench + native Rust CLI verified by 7 external judges)
- **r/translationTechnology** (native `.sdlxliff` & `.mqxliff` handling on macOS and Linux with zero Windows VM + flat £290/yr pricing)
- **r/i18n & r/localization** (catching broken CLDR 49 plurals, tags, and TBX terminology in GitHub Actions via SARIF 2.1.0)
- **r/rust** (56k-line Rust workspace, Myers bit-parallel fuzzy TM at 4,935 lookups/sec on 105k OPUS TUs, 8-target libFuzzer campaign, native CLI + 1 MiB gzipped WASM)
- **Awesome-list PRs & Directory Checklist** (`awesome-i18n`, `awesome-rust`, AlternativeTo, VS Code Marketplace, GitHub Marketplace)
- **45-second Browser & Terminal Demo Script** for recording a crisp launch GIF/MP4

## Bucket 3 — Commercial & Money Approvals Needed from Adam

1. **CLI licence enforcement (`crates/bifolio-cli`):** Wire existing `check_feature()` and `check_segment_limit()` checks into Pro/Team CLI subcommands (`tm-*`, `lqa --sarif`, `migrate-import`, batch directory run) with clean upgrade links to `https://bifolio.io/#pricing`, preserving free single-file inspect/extract/check and open-source use.
2. **Stripe Team seat quantity scaling:** Enable Stripe Checkout quantity adjustment on the 5-seat Team pack (`£990/yr`, `£198/seat/yr`) so 10–25 seat teams can buy cleanly without jumping straight to the 50-seat Site tier (`£3,900/yr`).
3. **Marketplace publisher accounts (`#5`):** Complete Visual Studio Marketplace publisher verification + `VSCE_PAT` for `plugins/vscode/` and click publish on GitHub Marketplace for `plugins/github-action/`.
4. **Launch post sign-off (`#6`):** Approve posting the drafted Show HN, Reddit, and directory submissions in [docs/LAUNCH-KIT.md](./LAUNCH-KIT.md).
