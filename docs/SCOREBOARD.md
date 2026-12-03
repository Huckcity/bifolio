# Bifolio — Independent Headless Judge Scoreboard

- **Last Updated (UTC):** `2026-12-03T13:08:51Z`
- **Git SHA:** `1da6cb5-dirty`
- **Binary Version:** `bifolio 0.1.0`
- **Run Mode:** `full`
- **Overall Gate:** **FAIL** (`6/7` judges passing)

## Component Gate Table

| Component | Judge | Charter Target | Current Score | Elapsed | Status |
|---|---|---|---|---|---|
| **bifolio-format** | `bench/judge_format.py` | XLIFF2 valid >=99%, invalid 100%, XSD/msgfmt/FTL/Android/TMX 100% | XLIFF2 100.0%/100.0%, XSD 100.0%, PO 100.0%, FTL 100.0%, XML 100.0%, TMX 100.0% | 158.1s | **PASS** |
| **bifolio-srx** | `bench/judge_srx.py` | SRX XSD valid, Boundary F1 >=99% vs Okapi, >=5.0x speed | XSD=OK, F1 99.903%, 28.75x Okapi | 3.2s | **PASS** |
| **bifolio-icu** | `bench/judge_icu.py` | CLDR 49 100%, FormatJS >=99.5%, Fluent fixtures >=99% | CLDR49 100.0%, FormatJS 100.0%, Fluent 100.0% | 0.4s | **PASS** |
| **bifolio-tm** | `bench/judge_tm.py` | TMX DTD valid, Recall@5 >=99%, >=2,000 qps (100k+ TUs) | DTD=OK, R@5 99.54%, r=0.9991, 4863.9 qps | 37.0s | **PASS** |
| **bifolio-lqa** | `bench/judge_lqa.py` | Prec >=98%, Rec >=98%, Critical Rec 100%, SARIF 2.1.0 valid | P 100.0%, R 100.0%, CritR 100.0%, SARIF=OK | 0.2s | **PASS** |
| **bifolio-sync/licence** | `bench/judge_sync_licence.py` | Ed25519 crypto/tamper 100%, SDL/MQXLIFF 100%, Stripe sandbox E2E | Crypto 100.0%, Mig 100.0%, Stripe=PENDING | 0.2s | **FAIL** |
| **bifolio-e2e** | `bench/judge_e2e.py` | External validators 100%, SARIF valid, >=5.0x Okapi tikal | ExtVal 100.0%, SARIF=OK, 5.34x tikal | 4.0s | **PASS** |

## Run History

| Timestamp (UTC) | Git SHA | Binary Version | Mode | Gate | Breakdown |
|---|---|---|---|---|---|
| 2026-12-03T12:24:30Z | `b78fe5a-dirty` | `bifolio 0.1.0` | `fast` | `0/7` (FAIL) | format=FAIL, srx=FAIL, icu=FAIL, tm=FAIL, lqa=FAIL, sync_licence=FAIL, e2e=FAIL |
| 2026-12-03T12:59:32Z | `1da6cb5` | `bifolio 0.1.0` | `full` | `5/7` (FAIL) | format=PASS, srx=PASS, icu=PASS, tm=PASS, lqa=PASS, sync_licence=FAIL, e2e=FAIL |
| 2026-12-03T13:08:51Z | `1da6cb5-dirty` | `bifolio 0.1.0` | `full` | `6/7` (FAIL) | format=PASS, srx=PASS, icu=PASS, tm=PASS, lqa=PASS, sync_licence=FAIL, e2e=PASS |
