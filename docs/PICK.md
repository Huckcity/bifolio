# Bifolio — Demand-Backed Product Pick

**Product:** Bifolio — Localization, Translation Memory (CAT), ICU/Fluent & Automated LQA Engineering Platform  
**Selected Cluster:** Cluster 5 — Localization / Translation Management / CAT Tool & LQA  
**Decision Date:** 2026-12-03  
**Claims Policy:** Bifolio makes zero regulatory compliance claims (no HIPAA, PCI-DSS, SOC 2, ISO 17100 certification, GDPR legal-compliance, or similar assertions). All verification claims are strictly bounded to reproducible technical tests against public specifications, schemas, reference parsers, and corpora listed below.

---

## 1. Keyword Demand Evaluation (8 Clusters, 63 Keywords)

Source: Google Ads Keyword Planner via AdCopilot (customer `4413055045`), all locations, English, Google Search, 12-month monthly averages.  
Currency: **GBP (£)** (verified from `customer.currency_code`). `null` / `—` denotes no figure reported by Google due to low search volume.  
Gate: `>= 2,000` monthly searches of single-buyer **Paid Software Intent** across the cluster, with CPC `>= £2` on commercial terms. Incumbent brand searches are tracked separately as a market-existence signal and excluded from paid-intent volume totals.

### 1.1 Ranked Cluster Summary

| Rank | Cluster | Paid Intent Vol/mo | Free/Consumer Vol/mo | Brand Signal Vol/mo | Paid Median CPC (£) | Paid Max CPC (£) | Paid Vol-Weighted CPC (£) | Raw Bar | Single-Buyer & Free-Incumbent Verdict |
|---|---|---:|---:|---:|---:|---:|---:|---|---|
| 1 | 4. GIS / Spatial ETL, Vector Tiles & Routing | 24,770 (2,570 ex-`gis software`) | 0 | 260 | 10.60 (16.35 ex-head) | 27.56 | 6.57 (23.98 ex-head) | PASS | **FAIL** — severe buyer split + dominant free stack (QGIS/GDAL/PostGIS) |
| 2 | 3. Log Analytics, SIEM & Distributed Trace | 3,370 | 0 | 210 | 24.83 | 62.25* | 28.48 | PASS | **FAIL** — 71% in SRE APM head term; pure log/SIEM ~800/mo + strong OSS (Loki/VictoriaLogs/SigNoz) |
| 3 | 1. DB DevOps / Schema Diff / Migration & SQL | 4,110 | 0 | 210 | 10.46 | 60.29* | 15.03 | PASS | **FAIL** — 88% in ambiguous `database migration tool` (ETL/CDC vs DDL); clean schema-diff sub-terms = 510/mo |
| 4 | **5. Localization / TMS / CAT & LQA** | **2,680** | **0** | **20** | **11.03** | **15.65** | **12.41** | **PASS** | **SELECTED** — 2,680/mo pure B2B paid software intent across 6 LOW-comp terms; £5.10–£15.65 avg CPC; £262.43 max top bid |
| 5 | 7. Audio Mastering, Loudness & Restoration | 2,490 | 720 | 0 | 3.06 | 5.85 | 3.02 | PASS (borderline) | **FAIL** — prosumer/musician skew, HIGH competition, far lower B2B CPCs |
| 6 | 2. API Testing, Load & Security | 1,040 | 0 | 140 | 5.38 | 12.35 | 7.16 | FAIL (vol) | **FAIL** — below 2,000/mo volume gate |
| 7 | 6. Broadcast Video QC, Transcoding & Subtitles | 380 | 880 | 0 | 1.89 | 3.71 | 3.50 | FAIL (vol) | **FAIL** — dominated by consumer `subtitle editor software` (880/mo) |
| 8 | 8. 3D Asset Pipeline, Retopo & UV/Baking | 150 | 90 | 0 | null | null | null | FAIL (vol & CPC) | **FAIL** — negligible demand, null CPC |

*\*Notes on outliers in Clusters 1 & 3: `syslog analyzer software` (£62.25, 10/mo), `log analysis software` (£61.76, 170/mo), and `database diff tool` (£60.29, 50/mo) show reported avg CPC above their top-of-page bid ranges.*

### 1.2 Why Clusters 1, 3, and 4 Failed Single-Buyer and Free-Incumbent Tests

- **Cluster 1 (Database DevOps / Schema Diff / Migration & SQL Tuning — 4,110/mo raw):** `database migration tool` (3,600/mo @ £15.48) accounts for **88%** of the cluster's volume, and SERP/buyer intent is sharply split between two separate markets: (1) live data/cloud engine ETL & CDC migration (AWS DMS, Azure DMS, Striim, Fivetran), which drives the £15–£24 CPCs, and (2) DDL schema versioning (Flyway, Liquibase, Atlas, Bytebase). Removing the ambiguous head term leaves only **510/mo** of schema-diff/SQL-tuning searches, itself split between CI/CD developers and DBA query-tuning buyers—failing the 2,000/mo single-buyer bar.
- **Cluster 3 (Log Analytics, SIEM & Distributed Trace — 3,370/mo raw):** `application performance monitoring software` (2,400/mo @ £30.89) accounts for **71%** of volume and is purchased by SRE/application engineering teams expecting live runtime agents, multi-language SDKs, service maps, and hosted telemetry ingest. Pure log/SIEM terms (`log management software` 590, `log analysis software` 170, `siem`/`syslog`/`server log` 40) total ~800/mo split across Platform/Ops and SecOps/SOC, while Grafana Loki (AGPL-3.0), VictoriaLogs (Apache-2.0), OpenSearch (Apache-2.0), SigNoz OSS (MIT core), and ClickHouse (Apache-2.0) already cover self-hosted log analytics for free.
- **Cluster 4 (GIS / Spatial ETL, Vector Tiles & Routing — 24,770/mo raw):** `gis software` (22,200/mo @ £4.56) is heavily diluted by students, hobbyists, and QGIS/ArcGIS desktop generalists. Of the remaining 2,570/mo, `route optimization software` (1,900/mo @ £27.56, 74% of ex-head volume) is bought by fleet/delivery logistics dispatchers (VRP, driver apps, live traffic), a completely different buyer from GIS/Spatial ETL analysts. Pure GIS/ETL/geocoding/LiDAR/tile terms total ~670/mo, and QGIS (GPLv2+) + GDAL/OGR (MIT) + PostGIS (GPLv2+) already deliver mature free desktop GIS and spatial ETL.
- **Cluster 5 (Localization / TMS / CAT & LQA — 2,680/mo — PASS):** Retains all **2,680/mo** of pure B2B paid software intent across **6 distinct LOW-competition terms** (`localization software` 1,000, `software localization tool` 590, `translation memory software` 480, `xliff editor` 390, `translation management software` 170, `cat tool software` 50), zero free/consumer dilution, consistent **£5.10–£15.65** avg CPCs (median £11.03, vol-weighted £12.41), top-of-page bids reaching **£262.43** (`translation management software`), a single unified buyer persona (localization engineering / i18n dev teams and language service professionals), and 6 independent local headless judges with permissive real-world corpora.

### 1.3 Full Raw Keyword Table (All 8 Clusters, GBP £)

#### Cluster 1: Database DevOps / Schema Diff / Migration & SQL Tuning
| Keyword | Avg Monthly Searches | Avg CPC (£) | Top-of-Page Bid Low–High (£) | Competition | Classification |
|---|---:|---:|---|---|---|
| database migration tool | 3,600 | 15.48 | 1.21–24.02 | LOW (18) | Paid software intent (split: ETL/CDC vs DDL) |
| sql schema compare tool | 10 | 1.22 | null | MEDIUM (33) | Paid software intent |
| sql performance tuning software | null | null | null | null | Paid software intent |
| database diff tool | 50 | 60.29 | 1.42–5.22 | LOW (18) | Paid software intent |
| sql static analysis tool | 10 | null | null | null | Paid software intent |
| postgres query optimizer | 390 | 5.45 | 0.86–11.49 | LOW (21) | Paid software intent |
| database change management software | 10 | null | null | null | Paid software intent |
| schema drift detection | 40 | null | 3.07–14.90 | LOW (9) | Paid software intent |
| flyway alternative | 210 | 4.41 | 2.80–6.22 | LOW (9) | Incumbent brand search |

#### Cluster 2: API Testing, Load Testing & Security Workbench
| Keyword | Avg Monthly Searches | Avg CPC (£) | Top-of-Page Bid Low–High (£) | Competition | Classification |
|---|---:|---:|---|---|---|
| api testing software | 320 | 3.23 | 0.58–12.73 | LOW (26) | Paid software intent |
| api load testing tool | 30 | 3.70 | 0.61–3.56 | LOW (21) | Paid software intent |
| api security testing tool | 260 | 12.35 | 1.00–15.77 | MEDIUM (45) | Paid software intent |
| automated api testing tool | 320 | 8.25 | 0.37–8.14 | LOW (23) | Paid software intent |
| graphql testing tool | 40 | 7.07 | 0.38–7.68 | LOW (24) | Paid software intent |
| grpc testing tool | 70 | 2.36 | 0.61–3.15 | LOW (13) | Paid software intent |
| api contract testing tool | null | null | null | null | Paid software intent |
| postman enterprise alternative | null | null | null | null | Incumbent brand search |
| soapui alternative | 140 | 0.85 | 0.57–3.87 | LOW (20) | Incumbent brand search |

#### Cluster 3: Log Analytics, SIEM & Distributed Trace Forensics
| Keyword | Avg Monthly Searches | Avg CPC (£) | Top-of-Page Bid Low–High (£) | Competition | Classification |
|---|---:|---:|---|---|---|
| log analysis software | 170 | 61.76 | 0.69–21.79 | MEDIUM | Paid software intent |
| log management software | 590 | 10.70 | 1.55–43.55 | LOW | Paid software intent |
| splunk alternative | 210 | 38.90 | 1.49–18.63 | MEDIUM | Incumbent brand search |
| siem log analyzer | 10 | 2.35 | null | MEDIUM | Paid software intent |
| server log analyzer | 20 | 7.44 | 0.64–11.55 | HIGH | Paid software intent |
| distributed tracing tool | 170 | 24.83 | 0.99–9.73 | LOW | Paid software intent |
| application performance monitoring software | 2,400 | 30.89 | 3.14–35.08 | LOW | Paid software intent |
| syslog analyzer software | 10 | 62.25 | null | LOW | Paid software intent |

#### Cluster 4: GIS / Spatial ETL, Vector Tiles & Routing Platform
| Keyword | Avg Monthly Searches | Avg CPC (£) | Top-of-Page Bid Low–High (£) | Competition | Classification |
|---|---:|---:|---|---|---|
| gis software | 22,200 | 4.56 | 0.79–5.29 | LOW | Paid software intent (broad; commercial + student/QGIS) |
| geospatial analysis software | 210 | 16.35 | 3.60–10.68 | LOW | Paid software intent |
| arcgis alternative | 260 | 12.31 | 2.15–12.32 | LOW | Incumbent brand search |
| spatial etl software | 10 | null | null | LOW | Paid software intent |
| route optimization software | 1,900 | 27.56 | 1.47–38.54 | LOW | Paid software intent |
| geocoding software | 170 | 26.54 | 2.15–12.34 | LOW | Paid software intent |
| lidar processing software | 140 | 4.84 | 1.51–5.82 | LOW | Paid software intent |
| map tile server | 140 | 2.79 | 0.67–3.76 | LOW | Paid software intent |

#### Cluster 5 (SELECTED): Localization / Translation Management / CAT Tool & LQA
| Keyword | Avg Monthly Searches | Avg CPC (£) | Top-of-Page Bid Low–High (£) | Competition | Classification |
|---|---:|---:|---|---|---|
| localization software | 1,000 | 15.65 | 1.42–16.89 | LOW | Paid software intent |
| translation management software | 170 | null | 8.76–262.43 | LOW | Paid software intent |
| cat tool software | 50 | 7.83 | 0.37–10.72 | LOW | Paid software intent |
| software localization tool | 590 | 11.03 | 1.07–19.87 | LOW | Paid software intent |
| translation memory software | 480 | 13.75 | 1.66–16.04 | LOW | Paid software intent |
| xliff editor | 390 | 5.10 | 1.55–9.97 | LOW | Paid software intent |
| trados alternative | 20 | null | 0.33–6.92 | LOW | Incumbent brand search |
| localization qa tool | null | null | null | null | Paid software intent |

#### Cluster 6: Broadcast Video QC, Transcoding & Subtitle Mastering
| Keyword | Avg Monthly Searches | Avg CPC (£) | Top-of-Page Bid Low–High (£) | Competition | Classification |
|---|---:|---:|---|---|---|
| video quality control software | 30 | null | 0.57–1.48 | LOW | Paid software intent |
| broadcast qc software | 10 | null | null | LOW | Paid software intent |
| closed captioning software | 320 | 3.71 | 0.62–4.45 | LOW | Paid software intent |
| subtitle editor software | 880 | 1.09 | 0.21–1.56 | LOW | Free/consumer intent |
| batch video transcoding software | null | null | null | null | Paid software intent |
| hls dash packager | null | null | null | null | Paid software intent |
| professional subtitling software | 20 | 0.06 | null | LOW | Paid software intent |

#### Cluster 7: Audio Mastering, Broadcast Loudness & Spectral Restoration
| Keyword | Avg Monthly Searches | Avg CPC (£) | Top-of-Page Bid Low–High (£) | Competition | Classification |
|---|---:|---:|---|---|---|
| audio mastering software | 1,900 | 3.06 | 0.54–4.73 | HIGH | Paid software intent (prosumer/studio) |
| audio restoration software | 480 | 2.44 | 0.56–2.38 | HIGH | Paid software intent (prosumer/studio) |
| loudness normalization software | 30 | null | null | LOW | Paid software intent |
| broadcast loudness meter | 10 | null | null | LOW | Paid software intent |
| batch audio processing software | null | null | null | null | Paid software intent |
| stem separation software | 720 | 2.24 | 0.40–2.12 | MEDIUM | Free/consumer intent |
| audio forensic software | 70 | 5.85 | 1.15–6.25 | LOW | Paid software intent |

#### Cluster 8: 3D Asset Pipeline, Mesh Optimization, Retopology & UV/Baking
| Keyword | Avg Monthly Searches | Avg CPC (£) | Top-of-Page Bid Low–High (£) | Competition | Classification |
|---|---:|---:|---|---|---|
| 3d mesh optimization software | null | null | null | null | Paid software intent |
| 3d retopology software | 30 | null | null | LOW | Paid software intent |
| uv unwrapping software | 110 | null | null | LOW | Paid software intent |
| polygon reduction software | 10 | null | null | LOW | Paid software intent |
| 3d texture baking software | null | null | null | null | Paid software intent |
| 3d lod generator | null | null | null | null | Paid software intent |
| gltf optimizer | 90 | null | null | LOW | Free/consumer intent |

---

## 2. Incumbent Landscape, Buyer Complaints & Free Alternatives

### 2.1 Paid Incumbents & Sourced Pricing

| Incumbent | Official URL | Published Pricing | Pricing Metric / Model |
|---|---|---|---|
| **RWS Trados Studio** | https://www.trados.com | Freelance: **~$408/yr** (£34–£38/mo annual); Professional: **~$3,435+** commercial; Team/Enterprise: **contact sales** | Per-seat desktop/cloud subscription + major upgrade fees |
| **memoQ** | https://www.memoq.com | translator pro: **€396 / $436/yr** (annual; monthly available); memoQ TMS/Server: **contact sales** | Per-seat annual subscription; server/team quote |
| **Phrase TMS** | https://phrase.com/pricing | Freelancer ~$27/mo; **Team: $1,245/mo** (billed annually, unlimited TMS seats, 20 Strings seats, ~2.5M processed words/yr); Business & Enterprise: **contact sales** | Processed words + Strings seats + tier gates |
| **Lokalise** | https://lokalise.com/pricing | Free (tiny eval); **Explorer ~$144–$149/mo**; **Growth ~$379–$499/mo**; **Advanced ~$999–$1,049/mo**; Enterprise: **contact sales** | Unlimited translator seats; metered by processed words + advanced/manager seats + AI units |
| **Crowdin / Enterprise** | https://crowdin.com/pricing | Free (OSS / 1 private proj ~40k–60k words); **Pro ~$75–$89/mo** (80k hosted words); **Team ~$450/mo** (500k hosted words, 5 managers); **Enterprise: contact sales** | Hosted words (`source words × target locales`) + manager seats |
| **Smartling** | https://www.smartling.com/pricing | Platform fee: **unknown / contact sales** (procurement est. $20k–$60k/yr small, $60k–$200k+/yr mid/enterprise); published service rates: $0.0075/word MT, $0.06/word AI, $0.12/word AI+human, $0.20/word human | Custom annual platform contract + per-word volume |

### 2.2 Documented Buyer Complaints (G2, r/translationTechnology, r/TranslationStudies)

1. **Windows-only legacy desktop lock-in:** RWS Trados Studio and memoQ desktop applications remain Windows-only. Linguists and localization engineers on macOS and Linux must run VMs (Parallels/CrossOver) to open `.sdlxliff` and `.mqxliff` packages and face paid version upgrades to stay compatible with agency packages.
2. **Runaway SaaS word-count rent:** Crowdin's `source words × target locales` hosted-word ceiling and Lokalise's processed-word plus AI-credit metering push expanding multi-locale software teams quickly into $450–$1,245+/mo tiers.
3. **Dev/CI vs. CAT divide:** Traditional desktop CAT tools (Trados, memoQ) have weak Git/CI/CLI automation and suffer from inline tag explosion and XML/memory corruption on large files. Cloud TMS web UIs lag on large files, lack offline workflows, and expose raw ICU MessageFormat (`{count, plural, ...}`) and inline markup awkwardly so translators break placeholders and plural syntax.

### 2.3 Free Tools Buyers Already Have & Why Bifolio Beats Them

| Free Tool | Official URL & License | Current Capabilities & Limitations | Bifolio Differentiation |
|---|---|---|---|
| **OmegaT** | https://omegat.org (GPL) | Java desktop CAT; dated UI, folder/Git team workarounds, weak modern ICU/Fluent and CI LQA workflows | Native cross-platform Rust engine + WASM browser studio + modern Web CAT/TMS workbench with full ICU/Fluent/SRX/LQA |
| **Poedit Free** | https://poedit.com (MIT core / commercial Pro) | Primarily single-file GNU gettext `.po` editor (XLIFF/JSON gated to Pro); no centralized TM/glossary governance or multi-format CI gate | Unified multi-format codec (XLIFF 1.2/2.0/2.1, SDLXLIFF/MQXLIFF, PO, Fluent, Android, Apple, JSON/ARB/YAML, TMX, TBX) with batch CI LQA & SARIF |
| **Weblate OSS** | https://weblate.org (GPLv3) | Strong Git-native web localization, but heavy Python/Django/Celery/Postgres self-hosting ops; weaker offline CAT/TMX fuzzy workbench & XLIFF 2.1 validation | Single-binary Rust Axum + SQLite server and offline-first CLI/WASM workflow; sub-millisecond fuzzy TM engine and strict OASIS XLIFF 2.1 conformance |
| **Okapi Framework** | https://okapiframework.org (Apache 2.0) | Capable Java filter/CLI toolkit (`tikal`/CheckMate), steep Java/XML setup, lacks integrated collaborative CAT workbench & modern CI/PR UX | Complete unified platform (CLI + WASM + Web CAT/TMS + GitHub Action + VS Code extension) targeting `>= 5x` `tikal` throughput |

---

## 3. Independent Local Headless Judges & Real-World Public Corpora

Every core Bifolio engine is verified locally and headlessly against external validators, official specifications, reference parsers, and real public corpora:

| # | Judge / Oracle | Verified Download / Schema / Package URL | License / Terms URL | What It Judges |
|---|---|---|---|---|
| 1 | **OASIS XLIFF 2.1 / 2.0 / 1.2 XSD, Schematron & Conformance Test Suite** | OS Bundle: https://docs.oasis-open.org/xliff/xliff-core/v2.1/os/xliff-core-v2.1-os.zip <br> Core XSD: https://docs.oasis-open.org/xliff/xliff-core/v2.1/os/schemas/xliff_core_2.0.xsd <br> Schematron: https://docs.oasis-open.org/xliff/xliff-core/v2.1/os/schemas/xliff_core_2.1.sch <br> XLIFF 1.2 XSDs: https://docs.oasis-open.org/xliff/v1.2/os/xliff-core-1.2-strict.xsd & https://docs.oasis-open.org/xliff/v1.2/os/xliff-core-1.2-transitional.xsd <br> Test Suite: https://tools.oasis-open.org/version-control/browse/wsvn/xliff/trunk/xliff-21/test-suite/ & Okapi git mirror https://gitlab.com/okapiframework/Okapi (`okapi/libraries/lib-xliff2/src/test/resources/`) | OASIS IPR / RF-on-RAND: https://www.oasis-open.org/policies-guidelines/ipr/ <br> Okapi mirror: Apache 2.0 https://www.apache.org/licenses/LICENSE-2.0 | XLIFF 2.1/2.0/1.2 schema & Schematron validation (`xmllint`, already installed at `/usr/bin/xmllint`), valid acceptance, and invalid rejection |
| 2 | **GNU gettext (`msgfmt --check --strict`, `msgmerge`, `msgcmp`)** | https://www.gnu.org/software/gettext/ (locally installed at `/usr/bin/msgfmt`, GNU gettext-tools 1.0) | GPLv3+: https://www.gnu.org/licenses/gpl.html | Independent `.po` → `.mo` compilation, C/Python/printf placeholder checks, and plural-header validation |
| 3 | **Unicode CLDR 49.0.0 & FormatJS ICU Reference Parser** | CLDR JSON: https://github.com/unicode-org/cldr-json (tag `49.0.0`; npm `cldr-core@49.0.0`, official `supplemental/plurals.json` & `ordinals.json`) <br> ICU repo: https://github.com/unicode-org/icu <br> FormatJS parser: npm `@formatjs/icu-messageformat-parser@3.5.23` | Unicode License v3: https://www.unicode.org/license.txt <br> FormatJS: MIT | Official CLDR 49 plural/ordinal evaluation across all locales and ICU MessageFormat AST/accept/reject oracle |
| 4 | **Mozilla Project Fluent Reference Parser & Official Fixtures** | Spec: https://github.com/projectfluent/fluent <br> npm `@fluent/syntax@0.19.0` <br> Structure fixtures (124 files): https://github.com/projectfluent/fluent.js (`fluent-syntax/test/fixtures_structure`) <br> Rust fixtures (74 files): https://github.com/projectfluent/fluent-rs (`fluent-syntax/tests/fixtures`) | Apache 2.0: https://www.apache.org/licenses/LICENSE-2.0 (spec docs CC BY-SA 3.0) | 198 official Fluent syntax AST and error-recovery fixtures + Mozilla corpus round-trip validation |
| 5 | **Okapi Framework (`tikal` v1.48.0) & OpenXLIFF LISA Schemas (TMX 1.4b, SRX 2.0, TBX v3)** | Okapi Linux x64: https://okapiframework.org/binaries/main/1.48.0/okapi-apps_gtk2-linux-x86_64_1.48.0.zip (Java 25.0.5 locally installed at `/usr/bin/java`) <br> GALA specs: https://www.gala-global.org/tmx-14b & https://www.gala-global.org/ <br> TMX 1.4b DTD: https://raw.githubusercontent.com/rmraya/OpenXLIFF/master/catalog/tmx/tmx14.dtd <br> SRX 2.0 XSD: https://raw.githubusercontent.com/rmraya/OpenXLIFF/master/catalog/srx/srx20.xsd <br> TBX v3 RNG: https://raw.githubusercontent.com/rmraya/OpenXLIFF/master/catalog/tbx/TBXcoreStructV03.rng | Okapi: Apache 2.0 https://www.apache.org/licenses/LICENSE-2.0 <br> OpenXLIFF catalog: EPL-1.0 | SRX 2.0 segmentation agreement & speed benchmark vs Okapi `tikal`; TMX 1.4b DTD, SRX 2.0 XSD, and TBX v3 RNG validation |
| 6 | **Real Public Localization & TMX Corpora (100k–500k+ segments)** | Mozilla Firefox `.ftl`: https://github.com/mozilla-l10n/firefox-l10n (157 locales, ~40k+ `.ftl` files, MPL-2.0) <br> GNOME & Git `.po`: https://github.com/GNOME/gtk (117 `.po`, LGPL-2.1), https://github.com/GNOME/gimp (87 `.po`, GPL-3.0), https://github.com/git/git (22 `.po`, GPL-2.0) <br> Android `strings.xml`: https://github.com/thunderbird/thunderbird-android (75 locales, Apache-2.0), https://github.com/AntennaPod/AntennaPod (52 locales, GPL-3.0), https://github.com/signalapp/Signal-Android (82 locales, AGPL-3.0) <br> OPUS TMX (direct CSC Object Store): OPUS-GNOME v1 (`https://object.pouta.csc.fi/OPUS-GNOME/v1/tmx/en-fr.tmx.gz`, `de-en.tmx.gz`, `en-es.tmx.gz`), OPUS-KDE4 v2 (`https://object.pouta.csc.fi/OPUS-KDE4/v2/tmx/de-en.tmx.gz`, `en-fr.tmx.gz`), OPUS-Tatoeba v2023-04-12 (`https://object.pouta.csc.fi/OPUS-Tatoeba/v2023-04-12/tmx/en-fr.tmx.gz`, `de-en.tmx.gz`), OPUS-Ubuntu v14.10 (`https://object.pouta.csc.fi/OPUS-Ubuntu/v14.10/tmx/en-fr.tmx.gz`), OPUS-DGT v2019 (`https://object.pouta.csc.fi/OPUS-DGT/v2019/tmx/en-fr.tmx.gz`, `de-en.tmx.gz`, EU reuse / CC BY 4.0) | Per-corpus FOSS / CC BY 4.0 licenses as noted above | End-to-end format round-trip, TM fuzzy recall & throughput at 100k+ TUs, and LQA precision/recall against real production localization data |

---

## 4. Estate Duplicate Check & Name / Domain Availability

- **Estate Duplicate Check (`MEMORY.md`):** **PASS** — zero localization, CAT, TMS, XLIFF, TMX, ICU, Fluent, or i18n products exist anywhere in the estate.
- **Domain Availability (authoritative RDAP + `whois` + `dig` NS/A):**
  - `bifolio.io`: **AVAILABLE** (`whois`: Domain not found, no NS/A)
  - `getbifolio.com`: **AVAILABLE** (Verisign RDAP 404, `whois` NOT FOUND, no NS/A)
  - `usebifolio.com`, `bifoliohq.com`, `bifolio.tools`: **AVAILABLE** (RDAP 404)
  - Note: `bifolio.dev`, `bifolio.com`, and `bifolio.app` are taken (RDAP 200); live domain purchase requires operator approval.
- **GitHub & Package Registries:** `Huckcity/bifolio` (GitHub), `bifolio` on `crates.io`, `npm`, and `PyPI` are all **FREE** (404 across all registries).

---

## 5. Free / Paid Split & Self-Serve Pricing (Zero Per-Word Rent)

Bifolio prices cleanly by predictable seat/team licensing with offline cryptographic verification (Ed25519) and zero per-word or per-locale metering:

| Tier | Price | Licensing & Delivery | Included Capabilities |
|---|---|---|---|
| **Free** | £0 | No account required | Browser WASM XLIFF/PO/ICU/Fluent studio & checker (up to 500 segments/file) + CLI single-file check, inspect, and extract |
| **Pro Seat** | **£290/yr** | Ed25519 offline licence key (self-serve Stripe checkout) | Unlimited offline CLI & CAT workflows, SQLite TMX/TBX fuzzy & leverage engine, SDLXLIFF/MQXLIFF migration, batch CI LQA gate + SARIF 2.1.0 & MQM reports |
| **Team** | **£990/yr** | 5 seats, unlimited words & locales | Self-hosted or hosted Web CAT & TMS workbench (Axum + SQLite), shared TM & glossaries, bilingual review packs, GitHub Action PR checks |
| **Site / Enterprise** | **£3,900/yr** | 50 seats, self-serve, unlimited words & locales | SSO / audit logs, organization-wide shared TM/TBX clusters, SDK & API engine licence |

---

## 6. Architecture & Language Choice

- **Rust (`rustc` 1.100.0, stable + `wasm32-unknown-unknown`, `cargo-fuzz` 0.13.2):** All core engines (`bifolio-core`, `bifolio-format`, `bifolio-srx`, `bifolio-icu`, `bifolio-tm`, `bifolio-lqa`, `bifolio-sync`, `bifolio-licence`), unified CLI (`bifolio-cli`), browser WASM module (`bifolio-wasm`), and Axum TMS HTTP/WebSocket server (`bifolio-server`). Rust delivers native cross-platform macOS/Linux/Windows binaries (eliminating the Windows-only Trados/memoQ VM bottleneck), compiles the exact same core engines into the browser WASM studio, provides high-throughput fuzzy TM retrieval (`>= 2,000` queries/sec on 100k+ TUs), and supports continuous parser fuzzing via `cargo-fuzz`.
- **TypeScript / React (`node` v22.23.1, `pnpm` 12.14.0):** Web CAT Workbench, Browser WASM Studio, product landing/pricing site, GitHub Action wrapper, and VS Code localization diagnostics extension.
- **Billing & Deployment Surface:** Cloudflare Worker (`worker/`) for Stripe Checkout webhook fulfillment → Ed25519 signed licence issuance, verified first end-to-end against ALGD Stripe sandbox (`stripe` CLI 1.55.8 + 4242 test card) before any operator-approved live cutover.
