# Bifolio — Independent Headless Judge Scoreboard

- **Last Updated (UTC):** `2026-12-03T12:24:30Z`
- **Git SHA:** `b78fe5a-dirty`
- **Binary Version:** `bifolio 0.1.0`
- **Run Mode:** `fast`
- **Overall Gate:** **FAIL** (`0/7` judges passing)

## Component Gate Table

| Component | Judge | Charter Target | Current Score | Elapsed | Status |
|---|---|---|---|---|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 valid >=99%, invalid 100%, XSD/msgfmt/FTL/Android/TMX 100% | XLIFF2 100.0%/1.67%, XSD 100.0%, PO 5.0%, FTL 100.0%, XML 13.33%, TMX 0.0% | 3.2s | **FAIL** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, Boundary F1 >=99% vs Okapi, >=5.0x speed | XSD=OK, F1 97.69%, 133.84x Okapi | 1.7s | **FAIL** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent fixtures >=99% | CLDR49 82.166%, FormatJS 91.941%, Fluent 37.76% | 0.4s | **FAIL** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps (100k+ TUs) | DTD=OK, R@5 44.83%, r=0.5302, 91.8 qps | 3.1s | **FAIL** |
| **bifolio-lqa** | `bench/judge_lqa.py` | Prec >=98%, Rec >=98%, Critical Rec 100%, SARIF 2.1.0 valid | P 93.24%, R 54.44%, CritR 69.84%, SARIF=OK | 0.5s | **FAIL** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 crypto/tamper 100%, SDL/MQXLIFF 100%, Stripe sandbox E2E | Crypto 100.0%, Mig 100.0%, Stripe=PENDING | 0.2s | **FAIL** |
| **bifolio-e2e** | `bench/judge_e2e.py` | External validators 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 81.82%, SARIF=OK, 13.63x tikal | 14.9s | **FAIL** |

## Run History

| Timestamp (UTC) | Git SHA | Binary Version | Mode | Gate | Breakdown |
|---|---|---|---|---|---|
| 2026-12-03T12:24:30Z | `b78fe5a-dirty` | `bifolio 0.1.0` | `fast` | `0/7` (FAIL) | format=FAIL, srx=FAIL, icu=FAIL, tm=FAIL, lqa=FAIL, sync_licence=FAIL, e2e=FAIL |
