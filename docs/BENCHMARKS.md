# Bifolio Benchmarks and Independent Verification

Every core engine in Bifolio is gated by an independent local headless judge in `bench/`. Each judge invokes the compiled `bifolio` binary as a black box and grades its outputs against external validators, public schemas, reference parsers, and real open-source localization corpora.

All summary results below were recorded on `bifolio 0.3.0` (`2026-12-03T23:32:08Z`, `--full` mode, total runtime `214.89s`, **7/7 PASS**).

---

## Reproducing the Full Scoreboard

### Prerequisites

- Rust 1.85+ (`cargo`, `rustc`)
- Python 3.10+
- Node.js 22+ and `npm`
- Java 17+ (tested on Java 25.0.5) for Okapi Framework `1.48.0`
- System CLI validators: `xmllint` (`libxml2-utils`), `msgfmt` and `msgcmp` (GNU `gettext`)

### Fetch Corpora and External Oracles

```bash
# Downloads schemas, Okapi 1.48.0, Node reference parsers, and public corpora into gitignored bench/tools/ and bench/corpus/
bash bench/fetch_corpus.sh

# Build release CLI binary
cargo build --release --bin bifolio

# Run all 7 judges in fast mode or full mode
python3 bench/scoreboard --fast --bin target/release/bifolio
python3 bench/scoreboard --full --bin target/release/bifolio
```

Individual judges can be executed directly with `--fast` or `--full`:

```bash
python3 bench/judge_format.py --full --bin target/release/bifolio
python3 bench/judge_srx.py --full --bin target/release/bifolio
python3 bench/judge_icu.py --full --bin target/release/bifolio
python3 bench/judge_tm.py --full --bin target/release/bifolio
python3 bench/judge_lqa.py --full --bin target/release/bifolio
python3 bench/judge_sync_licence.py --full --bin target/release/bifolio
python3 bench/judge_e2e.py --full --bin target/release/bifolio
```

---

## Summary Table (`bifolio 0.3.0`, `--full`)

| # | Component | Judge Script | Charter Target | Verified Result (`0.3.0`) | Elapsed | Status |
|---|---|---|---|---|---:|---|
| 1 | `bifolio-format` | `bench/judge_format.py` | XLIFF2 valid >=99%, invalid 100%, XSD/PO/FTL/XML/TMX 100% | XLIFF2 100.0%/100.0%, XSD 100.0%, PO 100.0%, FTL 100.0%, XML 100.0%, TMX 100.0% | 166.7s | **PASS** |
| 2 | `bifolio-srx` | `bench/judge_srx.py` | SRX XSD valid, F1 >=99% vs Okapi, >=5.0x speed | XSD=OK, F1 99.903%, 27.7x Okapi | 3.7s | **PASS** |
| 3 | `bifolio-icu` | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent >=99% | CLDR49 100.0%, FormatJS 100.0%, Fluent 100.0% | 0.5s | **PASS** |
| 4 | `bifolio-tm` | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps | DTD=OK, R@5 99.54%, r=0.9991, 4,481.9 qps | 38.2s | **PASS** |
| 5 | `bifolio-lqa` | `bench/judge_lqa.py` | P >=98%, R >=98%, CritR 100%, SARIF 2.1.0 valid | P 100.0%, R 100.0%, CritR 100.0%, SARIF=OK | 0.3s | **PASS** |
| 6 | `bifolio-sync/licence` | `bench/judge_sync_licence.py` | Ed25519 100%, CLI gating 100%, SDL/MQXLIFF 100%, Stripe E2E | Crypto 100.0% (8/8), Gate 100.0% (12/12), Mig 100.0% (2/2), Stripe=OK | 0.3s | **PASS** |
| 7 | `bifolio-e2e` | `bench/judge_e2e.py` | ExtVal 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 100.0% (26/26), SARIF=OK, 5.75x tikal | 4.8s | **PASS** |

---

## 1. Format Codec (`bifolio-format`)

- **Judge script:** `bench/judge_format.py`
- **Reproduction:** `python3 bench/judge_format.py --full --bin target/release/bifolio`
- **External oracles:**
  - `xmllint` (`libxml2`) validating against OASIS `xliff_core_2.0.xsd` (OASIS XLIFF 2.1 OS bundle), `xliff-core-1.2-transitional.xsd`, and OpenXLIFF `tmx14.dtd` (EPL-1.0)
  - GNU gettext `/usr/bin/msgfmt --check --strict` and `msgcmp --use-untranslated --use-fuzzy` (GPLv3+)
  - `@fluent/syntax@0.19.0` (Apache 2.0)
  - Python `xml.etree.ElementTree` structural equivalence check for Android resources
- **Corpora and licenses:**
  - Okapi mirror of OASIS XLIFF 2.1 Conformance Test Suite (`https://gitlab.com/okapiframework/Okapi`, Apache 2.0)
  - GNOME GTK (`https://github.com/GNOME/gtk`, LGPL-2.1), GIMP (`https://github.com/GNOME/gimp`, GPL-3.0), and Git (`https://github.com/git/git`, GPL-2.0) `.po` files
  - Mozilla Firefox L10n (`https://github.com/mozilla-l10n/firefox-l10n`, 12 locales, MPL-2.0) `.ftl` files
  - Thunderbird Android (`https://github.com/thunderbird/thunderbird-android`, Apache-2.0) and AntennaPod (`https://github.com/AntennaPod/AntennaPod`, GPL-3.0) `strings.xml` files
  - OPUS-GNOME v1 TMX (`https://object.pouta.csc.fi/OPUS-GNOME/v1/tmx/en-fr.tmx.gz`)
- **Verified `--full` results (`41e7db2`, `159.27s`):**
  - OASIS XLIFF 2.1 valid acceptance: **100.0%** (`51/51`, target `>= 99.0%`)
  - OASIS XLIFF 2.1 invalid rejection: **100.0%** (`157/157`, target `100.0%`)
  - Emitted XLIFF 2.1 and 1.2 XSD validation: **100.0%** (`8/8`, target `100.0%`)
  - GNU Gettext `.po` round-trip (`msgfmt --check --strict` + `msgcmp`) and XLIFF 2.1 extract/reconstruct: **100.0%** (`226/226` files, 5 extract/reconstruct pairs, target `100.0%`)
  - Mozilla Firefox `.ftl` round-trip (`@fluent/syntax` zero Junk): **100.0%** (`400/400`, target `100.0%`)
  - Android `strings.xml` round-trip (`xmllint` + structural equivalence): **100.0%** (`127/127`, target `100.0%`)
  - TMX 1.4b round-trip (`xmllint --dtdvalid tmx14.dtd`): **100.0%** (`1,500` TUs, target `100.0%`)

---

## 2. LISA SRX 2.0 Segmentation (`bifolio-srx`)

- **Judge script:** `bench/judge_srx.py`
- **Reproduction:** `python3 bench/judge_srx.py --full --bin target/release/bifolio`
- **External oracles:**
  - `xmllint --schema srx20.xsd` against OpenXLIFF SRX 2.0 XSD (`https://raw.githubusercontent.com/rmraya/OpenXLIFF/master/catalog/srx/srx20.xsd`, EPL-1.0)
  - Okapi Framework `1.48.0` `SRXDocument` (`https://okapiframework.org/binaries/main/1.48.0/okapi-apps_gtk2-linux-x86_64_1.48.0.zip`, Apache 2.0) invoked via `bench/helpers/OkapiSrxOracle.java`
- **Corpora and licenses:**
  - Real multilingual paragraphs extracted from OPUS-GNOME v1, OPUS-KDE4 v2, OPUS-Ubuntu v14.10, and OPUS-Tatoeba v2023-04-12 across 6 languages (`en`, `de`, `fr`, `es`, `ja`, `ar`) plus abbreviation stress paragraphs (`2,574` paragraphs total)
- **Verified `--full` results (`41e7db2`, `3.24s`):**
  - `bifolio srx-export` XSD validation (`srx20.xsd`): **PASS** (`default.srx validates`)
  - Overall boundary Precision: **100.0%**
  - Overall boundary Recall: **99.806%**
  - Overall boundary F1: **99.903%** (target `>= 99.0%`)
  - Per-language breakdown:
    - `en` (500 paragraphs): Precision `100.0%`, Recall `100.0%`, F1 `100.0%`
    - `ar` (500 paragraphs): Precision `100.0%`, Recall `100.0%`, F1 `100.0%`
    - `ja` (500 paragraphs): Precision `100.0%`, Recall `100.0%`, F1 `100.0%`
    - `es` (222 paragraphs): Precision `100.0%`, Recall `100.0%`, F1 `100.0%`
    - `fr` (500 paragraphs): Precision `100.0%`, Recall `99.733%`, F1 `99.866%`
    - `de` (352 paragraphs): Precision `100.0%`, Recall `99.107%`, F1 `99.552%`
  - Speedup vs Okapi `SRXDocument`: **27.26x** (`79.631 ms` Bifolio internal / `91.873 ms` wall vs `2,170.891 ms` Okapi, target `>= 5.0x`)

---

## 3. ICU MessageFormat, CLDR 49 Plurals, and Fluent (`bifolio-icu`)

- **Judge script:** `bench/judge_icu.py`
- **Reproduction:** `python3 bench/judge_icu.py --full --bin target/release/bifolio`
- **External oracles:**
  - Unicode CLDR `49.0.0` (`cldr-core@49.0.0`, `supplemental/plurals.json` and `ordinals.json`, Unicode License v3)
  - FormatJS `@formatjs/icu-messageformat-parser@3.5.23` (MIT)
  - Mozilla `@fluent/syntax@0.19.0` (Apache 2.0)
- **Corpora and licenses:**
  - All CLDR 49 cardinal (225 locales) and ordinal (109 locales) rule groups (`334` locale-kind groups, `12,280` numeric test vectors including integer, decimal, and trailing-zero operands)
  - `545` valid and malformed ICU MessageFormat cases (`407` with placeholders)
  - Official Mozilla Fluent syntax fixtures from `projectfluent/fluent.js` (`fluent-syntax/test/fixtures_structure`) and `projectfluent/fluent-rs` (`fluent-syntax/tests/fixtures`, Apache 2.0)
- **Verified `--full` results (`41e7db2`, `0.37s`):**
  - CLDR 49 plural/ordinal rule pass rate: **100.0%** (`12,280/12,280` vectors across 334 locale-kind groups, target `100.0%`)
  - FormatJS ICU accept/reject agreement: **100.0%** (`545/545`, target `>= 99.5%`)
  - Placeholder exact extraction agreement: **100.0%** (`407/407`)
  - Mozilla Fluent syntax fixtures match: **100.0%** (`98/98`, target `>= 99.0%`)

---

## 4. Translation Memory Engine (`bifolio-tm`)

- **Judge script:** `bench/judge_tm.py`
- **Reproduction:** `python3 bench/judge_tm.py --full --bin target/release/bifolio`
- **External oracles:**
  - `xmllint --dtdvalid tmx14.dtd` (OpenXLIFF TMX 1.4b DTD, EPL-1.0)
  - Exact brute-force normalized Levenshtein ground-truth scorer scanning every stored TU in the memory
- **Corpora and licenses:**
  - `105,000` unique `en -> fr` translation units streamed from OPUS-GNOME v1, OPUS-KDE4 v2, and OPUS-Ubuntu v14.10 (`https://object.pouta.csc.fi/OPUS-*`)
  - `250` fuzzy and exact evaluation queries (`217` eligible with brute-force exact score `>= 50%`)
- **Verified `--full` results (`41e7db2`, `36.52s` total including `33.33s` brute-force oracle):**
  - TMX 1.4b import (`392.5 ms` for `105,000` TUs) -> export (`807.0 ms`) DTD conformance: **PASS** (`dtd_valid=true`)
  - Recall@5 vs exact brute-force oracle: **99.54%** (`216/217`, target `>= 99.0%`)
  - Top-5 set overlap vs exact oracle: **96.47%**
  - Score correlation vs exact normalized edit distance: **Pearson r = 0.9991**
  - Query throughput on `105,000` TUs: **4,975.2 queries/sec** (`50.25 ms` engine query time across 250 queries, `628.69 ms` total wall time including SQLite open, target `>= 2,000 qps`)

---

## 5. Automated Localization QA (`bifolio-lqa`)

- **Judge script:** `bench/judge_lqa.py`
- **Corpus generator:** `bench/gen_lqa_corpus.py` (MIT)
- **Reproduction:** `python3 bench/judge_lqa.py --full --bin target/release/bifolio`
- **External oracles and cross-checks:**
  - OASIS SARIF 2.1.0 structural schema validator (`validate_sarif_210`)
  - TBX v3 RelaxNG validation (`xmllint --relaxng TBXcoreStructV03.rng`)
  - FormatJS (`45/45` broken ICU cases confirmed), GNU `msgfmt` (`10/10` printf defect cases confirmed), and `xmllint` (`10/10` malformed XML tag cases confirmed)
- **Corpus:** `1,322` labeled clean and defect-injected bilingual cases covering all 7 LQA categories (`422` clean, `900` defective including `315` critical broken ICU/tag/placeholder cases)
- **Verified `--full` results (`41e7db2`, `0.20s` total; `36.06 ms` CLI batch evaluation):**
  - Confusion matrix: `TP = 900`, `FP = 0`, `FN = 0`, `TN = 422`
  - Precision: **100.0%** (target `>= 98.0%`)
  - Recall: **100.0%** (target `>= 98.0%`)
  - F1: **100.0%**
  - Critical defect recall (broken ICU, tags, placeholders): **100.0%** (`315/315`, target `100.0%`)
  - Per-category accuracy: `clean` 422/422, `tags` 85/85, `icu_and_plurals` 105/105, `placeholders` 155/155, `numbers_dates_punctuation` 285/285, `terminology` 75/75, `ui_length_and_bidi` 95/95, `consistency_and_completeness` 100/100 (all 100.0%)
  - SARIF 2.1.0 output valid: **PASS** (0 errors)

---

## 6. Sync Migration and Ed25519 Offline Licensing (`bifolio-sync` & `bifolio-licence`)

- **Judge script:** `bench/judge_sync_licence.py`
- **Reproduction:** `python3 bench/judge_sync_licence.py --full --bin target/release/bifolio`
- **External oracles:**
  - Independent Node.js `crypto.sign(null, payload, Ed25519Key)` token signing oracle verifying CLI token acceptance and tamper rejection
  - `xmllint --noout` XML validation on round-tripped `.sdlxliff` and `.mqxliff` documents
  - Stripe sandbox end-to-end proof artifact (`bench/out/stripe_sandbox_e2e.json`) recorded against ALGD Tests Stripe sandbox (`acct_1UKdiKRCupACf0ZE`)
- **Verified `--full` results (`41e7db2`, `0.19s`):**
  - Ed25519 cryptography, expiry grace window, tamper, and fallback checks: **100.0%** (`8/8` cases: valid Pro token, expired within 14-day grace, expired past grace, tampered payload, tampered signature, wrong signing key, malformed token, missing status fallback)
  - `.sdlxliff` and `.mqxliff` inspect and round-trip XML validation: **100.0%** (`2/2`)
  - Stripe sandbox 4242 Playwright checkout -> 5 HTTP 200 webhook deliveries -> Ed25519 licence key minted -> verified by `bifolio licence verify` -> Pro-to-Team upgrade -> cancellation and revocation: **PASS** (`stripe_sandbox_e2e=true`, `cli_activated=true`)

---

## 7. End-to-End Pipeline and Okapi `tikal` Benchmark (`bifolio-e2e`)

- **Judge script:** `bench/judge_e2e.py`
- **Reproduction:** `python3 bench/judge_e2e.py --full --bin target/release/bifolio`
- **External oracles:**
  - `/usr/bin/msgfmt --check --strict -o /dev/null` for every reconstructed `.po` file
  - `@fluent/syntax@0.19.0` (zero Junk) for every reconstructed `.ftl` file
  - `xmllint --noout` for every reconstructed Android `strings.xml` file
  - `xmllint --nonet --noout --schema xliff_core_2.0.xsd` for every reconstructed `.xlf` file
  - OASIS SARIF 2.1.0 structural validator for the pipeline SARIF report
  - Okapi Framework `1.48.0` `tikal.sh -x` throughput comparison on identical Git GNU Gettext `.po` files
- **Verified `--full` results (`a4840a0`, `4.11s`):**
  - Mixed-format `bifolio pipeline` run: `26` files processed, `12,992` total segments, `9,314` TM units loaded, `193` segments safely pre-translated, `8,402` LQA findings emitted into SARIF
  - External validation on every reconstructed output file: **100.0%** (`26/26`, target `100.0%`)
  - Pipeline SARIF 2.1.0 report validity: **PASS** (0 errors)
  - Extraction throughput vs Okapi `tikal.sh -x` on `16` Git `.po` files (`11,509.8 KiB` total): **5.61x faster** (target `>= 5.0x`)

---

## 8. Parser Fuzzing Campaign (`fuzz/`)

- **Suite:** 8 standalone `libfuzzer-sys` targets under `fuzz/fuzz_targets/` (`fuzz_xliff2`, `fuzz_po`, `fuzz_android_xml`, `fuzz_tmx_tbx`, `fuzz_icu_mf1_mf2`, `fuzz_fluent`, `fuzz_srx`, `fuzz_sdl_mqxliff`).
- **Measured campaign (`a4840a0`, 90s per target, `-timeout=15`, `-rss_limit_mb=2048`):**
  - **3,636,679** clean post-fix executions across all 8 parsers (728 CPU-s): **0 crashes, 0 OOMs, 0 timeouts**.
  - **3 real parser bugs caught & fixed:** (1) `crates/bifolio-format/src/android.rs` double UTF-8 BOM slice panic (`68f1da9`), (2) `crates/bifolio-icu/src/fluent.rs` multibyte UTF-8 `\u`/`\U` escape slice panic (`4ddb416`), (3) `crates/bifolio-icu/src/cldr/mod.rs` unbounded exponent OOM/CPU DoS (`4ddb416`).
  - Full per-target coverage, execution counts, and 1-hour pre-GA reproduction commands are documented in [fuzz/README.md](../fuzz/README.md).
