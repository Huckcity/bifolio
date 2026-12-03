# Bifolio Parser Fuzzing & Security Hardening (`fuzz/`)

Standalone `cargo-fuzz` / `libFuzzer` harness covering Bifolio's untrusted-input parsers, validators, segmenters, and lossless format reconstructors.

`fuzz/Cargo.toml` defines its own `[workspace]` so it builds independently of the root workspace without modifying workspace `Cargo.toml` or engine crates.

## Targets

| Target | Crate(s) Exercised | Attack Surface |
| --- | --- | --- |
| `fuzz_xliff2` | `bifolio-format` | XLIFF 2.1 / 2.0 parse, conformance validation, lossless emit, and re-parse |
| `fuzz_po` | `bifolio-format` | GNU Gettext `.po` / `.pot` parse, lossless emit, and re-parse |
| `fuzz_android_xml` | `bifolio-format` | Android `strings.xml` parse, validation, lossless emit, and re-parse |
| `fuzz_tmx_tbx` | `bifolio-format` | TMX 1.4b (`Document` & `TmUnit`) and TBX v3 (`Document` & `Glossary`) parse + emit |
| `fuzz_icu_mf1_mf2` | `bifolio-icu`, `bifolio-core` | ICU MessageFormat 1 & 2 parsers, placeholder extractors, CLDR 49 plural operands & evaluator, LDML condition parser, BCP-47 `LocaleId::parse`, pseudo-localization |
| `fuzz_fluent` | `bifolio-icu`, `bifolio-format` | Mozilla Fluent 1.0 `.ftl` full AST parser, diagnostics summary, and lossless skeleton codec |
| `fuzz_srx` | `bifolio-srx` | LISA SRX 2.0 XML parser + serializer, custom regex compilation + segmentation (`<= 4096` bytes), default EN/DE/JA segmenter, ICU/Java regex translator |
| `fuzz_sdl_mqxliff` | `bifolio-sync`, `bifolio-format` | RWS Trados `.sdlxliff`, memoQ `.mqxliff`, Lokalise JSON, and Crowdin YAML/bundle migration importers + exporters |

## Prerequisites

- Rust nightly toolchain (`rustup toolchain install nightly`)
- `cargo-fuzz` (`cargo install cargo-fuzz`, tested with `cargo-fuzz 0.13.2`)

## Build & Run Commands

Build all 8 libFuzzer + AddressSanitizer binaries:

```bash
CARGO_BUILD_JOBS=4 cargo +nightly fuzz build --fuzz-dir fuzz
```

Run a 90-second bounded campaign on a single target (matching the measured baseline below):

```bash
nice -n 10 cargo +nightly fuzz run --fuzz-dir fuzz fuzz_xliff2 -- \
  -max_total_time=90 -max_len=8192 -timeout=15 -rss_limit_mb=2048 -print_final_stats=1
```

For `fuzz_srx`, keep `-max_len=4096` to bound arbitrary regex rule compilation and detect genuine backtracking/ReDoS cleanly:

```bash
nice -n 10 cargo +nightly fuzz run --fuzz-dir fuzz fuzz_srx -- \
  -max_total_time=90 -max_len=4096 -timeout=15 -rss_limit_mb=2048 -print_final_stats=1
```

Reproduce a specific crash or timeout artifact with full Rust backtrace:

```bash
RUST_BACKTRACE=1 cargo +nightly fuzz run --fuzz-dir fuzz <target> fuzz/artifacts/<target>/<artifact>
```

### Pre-GA Continuous Fuzzing (1-Hour Campaign)

Before a GA release, run a 1-hour (`3600s`) continuous campaign per target (limiting concurrency to at most 4 workers on a workstation):

```bash
for target in fuzz_xliff2 fuzz_po fuzz_android_xml fuzz_tmx_tbx fuzz_icu_mf1_mf2 fuzz_fluent fuzz_srx fuzz_sdl_mqxliff; do
  maxlen=8192
  [ "$target" = "fuzz_srx" ] && maxlen=4096
  nice -n 10 cargo +nightly fuzz run --fuzz-dir fuzz "$target" -- \
    -max_total_time=3600 -max_len="$maxlen" -timeout=15 -rss_limit_mb=2048 -print_final_stats=1
done
```

## Measured Campaign Results (Wave 3 — 90s Cap per Target, Post-Fix Verification)

Run on `x86_64-unknown-linux-gnu` with `cargo-fuzz 0.13.2` (`rustc` nightly + libFuzzer + AddressSanitizer), seeded from `bench/corpus/` real-world localization files plus crafted hostile edge-case payloads, executed under `nice -n 10` (`<= 4` parallel workers, `-max_total_time=90`, `-timeout=15`, `-rss_limit_mb=2048`, `-max_len=8192` / `4096` for `fuzz_srx`).

The initial Wave 3 pass surfaced **3 real hostile-input bugs** (detailed below), which were fixed on `main` in commits `68f1da9` and `4ddb416`; all 3 fixed targets then replayed their former crash/timeout artifacts cleanly (in 0–13 ms) and completed full 90-second post-fix verification runs with zero crashes, zero OOMs, and zero timeouts:

| Target | Duration | Executions | Avg Exec/s | Peak Cov (Edges) | Peak Features | New Corpus Units | Peak RSS | Final Status (on `203827e`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `fuzz_xliff2` | 91s | 289,641 | 3,182 | 4,456 | 14,046 | 2,764 | 513 MB | **PASS (0 crashes)** |
| `fuzz_po` | 91s | 92,676 | 1,018 | 1,584 | 7,711 | 2,332 | 492 MB | **PASS (0 crashes)** |
| `fuzz_android_xml` (post-fix `68f1da9`) | 91s | 534,242 | 5,870 | 1,998 | 9,602 | 2,394 | 487 MB | **PASS (0 crashes)** |
| `fuzz_tmx_tbx` | 91s | 621,015 | 6,824 | 2,942 | 10,134 | 6,727 | 540 MB | **PASS (0 crashes)** |
| `fuzz_icu_mf1_mf2` (post-fix `4ddb416`) | 91s | 807,697 | 8,875 | 6,838 | 18,021 | 5,615 | 514 MB | **PASS (0 crashes)** |
| `fuzz_fluent` (post-fix `4ddb416`) | 91s | 517,548 | 5,687 | 2,558 | 10,650 | 4,523 | 497 MB | **PASS (0 crashes)** |
| `fuzz_srx` | 91s | 140,621 | 1,545 | 14,032 | 43,734 | 4,160 | 491 MB | **PASS (0 crashes)** |
| `fuzz_sdl_mqxliff` | 91s | 633,239 | 6,958 | 6,644 | 22,113 | 10,056 | 620 MB | **PASS (0 crashes)** |
| **Total (Final 8/8 Clean)** | **728 CPU-s** | **3,636,679** | — | — | — | **38,571** | — | **8/8 PASS (0 crashes / 0 OOMs)** |

Including the 3 initial bug-finding runs (`fuzz_android_xml`: 349,543 execs in 81s; `fuzz_fluent`: 70,431 execs in 13s; `fuzz_icu_mf1_mf2`: 109,886 execs in 40s), the Wave 3 campaign executed **4,166,539 total inputs** across all 8 parsers.

> **Honesty note:** Each clean campaign entry above is a 90-second bounded run (`-max_total_time=90`, ~91s wall clock with startup/teardown), not a 1-hour continuous run. Run the pre-GA 1-hour loop above before shipping a GA release.

## Security & Stability Bugs Found and Fixed During Wave 3

1. **`fuzz_android_xml` — Panic on multiple leading UTF-8 BOMs (`crates/bifolio-format/src/android.rs:280`) — FIXED in `68f1da9`**
   - **Found at:** 349,543 execs (81s)
   - **Minimized input (7 bytes):** hex `ef bb bf ef bb bf 6d` (`"\u{feff}\u{feff}m"`), base64 `77u/77u/bQ==`
   - **Error:** `end byte index 1 is not a char boundary; it is inside '\u{feff}' (bytes 0..3 of string)`
   - **Cause & Fix:** `parse_android_xml` previously stripped only one leading `\u{feff}` before `quick_xml::Reader::from_str(body)`, causing `quick_xml`'s internal BOM stripping on a second BOM to misalign `reader.buffer_position()` against `body`. Fixed by preserving all leading BOMs in the skeleton prefix and using safe `body.get(start..end)` slicing everywhere.

2. **`fuzz_fluent` — Panic on multibyte UTF-8 inside `\u` / `\U` escape (`crates/bifolio-icu/src/fluent.rs:1227`) — FIXED in `4ddb416`**
   - **Found at:** 70,431 execs (13s)
   - **Minimized input (11 bytes):** hex `6d 3d 7b 22 5c 75 5c 75 ef bb bf` (`m={"\u\u\u{feff}`), base64 `bT17Ilx1XHXvu78=`
   - **Error:** `end byte index 10 is not a char boundary; it is inside '\u{feff}'`
   - **Cause & Fix:** `parse_unicode_escape` sliced `&self.src[self.pos..self.pos + len]` before verifying the next `len` bytes were ASCII hex digits. Fixed by validating ASCII hex bytes via `self.bytes.get(...)` before slicing UTF-8.

3. **`fuzz_icu_mf1_mf2` — Unbounded exponent allocation OOM / CPU DoS (`crates/bifolio-icu/src/cldr/mod.rs:128-160`) — FIXED in `4ddb416`**
   - **Found at:** 109,886 execs (40s; 1,804 MB peak RSS + 18s timeout)
   - **Trigger input (52 bytes):** `-999999999999999999999999999999999999100010c699990995` (base64 `LTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5OTk5MTAwMDEwYzY5OTk5MDk5NQ==`)
   - **Cause & Fix:** `PluralOperands::parse` allocated a zero-padded `String` proportional to an unbounded `i32` scientific/compact exponent (and risked `i32::MIN` negation overflow). Fixed by bounding `exp_val.unsigned_abs() <= 1024`; the former 18s / 1.8 GB timeout input now completes in 13 ms and peak RSS stays at 514 MB across 807,697 runs.

## Corpus & Artifact Hygiene

`fuzz/.gitignore` excludes `corpus/`, `artifacts/`, `target/`, `Cargo.lock`, and `*.log` so binary fuzz corpora and large build outputs are never committed to Git.
