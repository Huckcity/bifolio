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

Before a GA release, run a 1-hour (`3600s`) continuous campaign per target (limiting concurrency to at most 4 parallel workers under `nice -n 15` on a workstation):

```bash
for target in fuzz_xliff2 fuzz_po fuzz_android_xml fuzz_tmx_tbx fuzz_icu_mf1_mf2 fuzz_fluent fuzz_srx fuzz_sdl_mqxliff; do
  maxlen=8192
  [ "$target" = "fuzz_srx" ] && maxlen=4096
  nice -n 15 cargo +nightly fuzz run --fuzz-dir fuzz "$target" -- \
    -max_total_time=3600 -max_len="$maxlen" -timeout=15 -rss_limit_mb=2048 -print_final_stats=1
done
```

## Measured Extended Campaign Results (Wave 4 — 1-Hour per Target, 8 CPU-Hours, Issue `#2`)

Run on `x86_64-unknown-linux-gnu` with `cargo-fuzz 0.13.2` (`rustc` nightly + libFuzzer + AddressSanitizer), seeded from `bench/corpus/` real-world localization corpora plus crafted hostile edge-case payloads, executed in 4-worker parallel batches under `nice -n 15` (`-max_total_time=3600`, `-timeout=15`, `-rss_limit_mb=2048`, `-max_len=8192` / `4096` for `fuzz_srx`).

The extended 1-hour campaign surfaced **2 additional real security/DoS bugs** that the 90-second Wave 3 baseline did not reach (detailed below), fixed on `main` in commits `03b402d` and `5869c62`. Both fixed targets (plus `fuzz_icu_mf1_mf2`, whose `icu_mf1.rs` parser also received the recursion-depth guard in `03b402d`) replayed all former crash/timeout artifacts cleanly in **0–4 ms** and then completed full 3,600-second post-fix verification runs on `5869c62` with zero crashes, zero OOMs, and zero timeouts:

| Target | Duration | Executions | Avg Exec/s | Peak Cov (Edges) | Peak Features | New Corpus Units | Peak RSS | Final Status (Verified Clean) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `fuzz_xliff2` | 3,601s | 6,844,660 | 1,900 | 5,542 | 18,389 | 13,789 | 586 MB | **PASS (0 crashes)** |
| `fuzz_po` | 3,601s | 5,400,109 | 1,499 | 2,106 | 12,571 | 37,668 | 562 MB | **PASS (0 crashes)** |
| `fuzz_android_xml` | 3,601s | 9,193,940 | 2,553 | 2,199 | 12,166 | 30,310 | 557 MB | **PASS (0 crashes)** |
| `fuzz_tmx_tbx` | 3,601s | 9,657,989 | 2,682 | 3,355 | 16,208 | 35,726 | 613 MB | **PASS (0 crashes)** |
| `fuzz_icu_mf1_mf2` (post-fix `03b402d` / `5869c62`) | 3,601s | 14,473,799 | 4,019 | 7,151 | 25,695 | 9,026 | 610 MB | **PASS (0 crashes)** |
| `fuzz_fluent` (post-fix `03b402d` / `5869c62`) | 3,601s | 3,371,934 | 936 | 2,727 | 13,990 | 8,951 | 581 MB | **PASS (0 crashes)** |
| `fuzz_srx` | 3,601s | 1,432,981 | 397 | 15,042 | 59,468 | 16,742 | 556 MB | **PASS (0 crashes)** |
| `fuzz_sdl_mqxliff` (post-fix `5869c62`) | 3,601s | 9,118,895 | 2,532 | 8,036 | 41,687 | 29,899 | 1,081 MB | **PASS (0 crashes)** |
| **Total (Final 8/8 Clean)** | **28,808 CPU-s (8.00 h)** | **59,494,307** | — | — | — | **182,111** | — | **8/8 PASS (0 crashes / 0 OOMs)** |

Including the pre-fix Wave 4 runs (`fuzz_fluent`: 970,084 execs in ~889s before stack-overflow discovery; `fuzz_sdl_mqxliff`: 6,258,181 execs in ~1,328s before timeout discovery; `fuzz_icu_mf1_mf2` pre-fix on `590b2db`: 14,422,602 execs in 3,601s with 0 crashes), the Wave 4 extended campaign executed **81,145,174 total inputs** across **34,626 CPU-seconds (9.62 CPU-hours)**.

## Security & Stability Bugs Found and Fixed During Wave 4

1. **`fuzz_fluent` — Stack overflow via unbounded recursion in `FtlParser` (`crates/bifolio-icu/src/fluent.rs:745,895`) — FIXED in `03b402d`**
   - **Found at:** 970,084 execs (~15 min into 1-hour run; cov 2,670, ft 13,286, peak RSS 550 MB)
   - **Reproducer:** 6,060-byte raw libFuzzer artifact (5,999 nested `{` bytes); deterministic minimal synthetic trigger (6,002 bytes): `"a=" + "{".repeat(6000)`
   - **Error:** `AddressSanitizer: stack-overflow` via alternating mutual recursion `<FtlParser>::parse_placeable` ↔ `<FtlParser>::parse_inline_expression`
   - **Cause & Fix:** `FtlParser` had no nesting depth limit across placeables, call arguments, or select variants. Commit `03b402d` added `MAX_NESTING_DEPTH = 64` + `depth` guards in both `crates/bifolio-icu/src/fluent.rs` (returning clean `E0030: maximum nesting depth exceeded`) and `crates/bifolio-icu/src/icu_mf1.rs` (`parse_tag`, `parse_select_options`, `parse_plural_options`). Both raw and synthetic crash inputs now execute in **0–1 ms**, and post-fix `fuzz_fluent` ran **3,371,934 executions** across 3,601s with zero crashes (peak RSS 581 MB).

2. **`fuzz_sdl_mqxliff` — Exponential glob brace-expansion CPU/memory DoS in `matches_glob` (`crates/bifolio-sync/src/project.rs:1294-1306`) — FIXED in `5869c62`**
   - **Found at:** 6,258,181 execs (~22 min into 1-hour run; peak RSS spiked to 1,156 MB + 18s libFuzzer timeout)
   - **Reproducer:** 1,983-byte Crowdin YAML timeout artifact; deterministic minimal synthetic trigger (194 bytes): `"files:\n  - source: " + "{a,b}".repeat(26) + "\n    translation: /%two_letters_code%/a.json\n"`
   - **Error:** `libFuzzer: timeout after 18 seconds` inside `bifolio_sync::project::matches_glob` called from `import_crowdin_bundle`
   - **Cause & Fix:** `matches_glob` expanded every `{a,b}` alternative recursively via `format!("{prefix}{alt}{suffix}")` with no expansion budget (`2^26` = 67M heap allocations from 130 bytes), and `match_glob_segments` used recursive `**` backtracking. Commit `5869c62` bounded brace expansion with a shared `MAX_GLOB_EXPANSIONS = 256` budget and `MAX_GLOB_BRACE_DEPTH = 16`, searched for `}` strictly after `{`, and replaced recursive `**` matching with an iterative two-pointer loop (`O(1)` stack, polynomial time). Both timeout inputs now execute in **3–4 ms**, and post-fix `fuzz_sdl_mqxliff` ran **9,118,895 executions** across 3,601s with zero crashes or timeouts.

## Historical Baseline Results (Wave 3 — 90s Cap per Target, Post-Fix Verification)

Run prior to Wave 4 on `x86_64-unknown-linux-gnu` with `cargo-fuzz 0.13.2` (`-max_total_time=90`, `-timeout=15`, `-rss_limit_mb=2048`, `-max_len=8192` / `4096` for `fuzz_srx`). Superseded for GA by the 1-hour Wave 4 campaign above.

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
