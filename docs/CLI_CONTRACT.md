# Bifolio — Frozen CLI Contract (`bifolio`)

**Status:** Frozen for M1–M3 (`v0.2.0` adds CLI Pro+ tier gating with exit code `3`; shared across all engines and independent headless judges in `bench/`).  
**Binary:** `bifolio` (crate `crates/bifolio-cli`, built to `target/debug/bifolio` / `target/release/bifolio`).  
**JSON IR Types:** Every structured IR object (`Document`, `TmMatch`, `LeverageReport`, `LqaReport`, `SarifReport`, `SegmentedSpan`, `Placeholder`, `LicenceStatus`) serializes using the exact `serde` definitions frozen in `crates/bifolio-core`.

---

## Global Conventions

- **Exit codes:**
  - `0`: Success (or batch evaluation completed; inspect per-item `ok` / `report.passed` fields).
  - `1`: CLI usage error, I/O failure, invalid format/parse failure, or internal error.
  - `2`: Verification / gate failure on single-item checks (`bifolio lqa <file>` found Critical/Error issues; `bifolio licence verify <key>` rejected key).
  - `3`: Licence / tier gate required (unlicensed or insufficient-tier invocation of a Pro+ command). Stderr prints a plain message naming the required tier (`Pro Seat — £290/yr`), activation methods (`--licence <key-or-file>`, `BIFOLIO_LICENCE_KEY`, `~/.config/bifolio/licence.key`), and `https://bifolio.io/#pricing`. When `--json` is passed, `stdout` emits a single structured JSON error object with `"ok": false`, `"error": "licence_required"`, `"exit_code": 3`, `"required_tier"`, `"pricing_url"`, and `"licence_status"`.
- **Licence resolution precedence (global `--licence <key-or-file>`):**
  1. `--licence <key-or-file>` (accepts either a raw `BFL1.*` / `BIFOLIO-v1.*` token or a path to a key file; can be passed before or after the subcommand)
  2. `BIFOLIO_LICENCE_KEY` environment variable
  3. `~/.config/bifolio/licence.key`
- **Free vs. Pro+ CLI tier enforcement (`v0.2.0+`):**
  - **Free (no licence required):** `inspect`, `extract`, `reconstruct`, `roundtrip`, `segment`, `srx-export`, `icu-parse`, `icu-plural`, `ftl-parse`, single-file `lqa` (when neither `--sarif` nor `--batch` is used), `licence verify`, `licence status`, `--version`, `--help`.
  - **Pro+ required (valid offline Ed25519 Pro/Team/Site key):** `tm-import`, `tm-export`, `tm-query`, `tm-analyze`, `lqa --sarif`, `lqa --batch`, `migrate`, `diff`, `align`, `review-pack`, `sync-plan`, `pipeline`.
- **`--format` values (case-insensitive):**
  `auto` (default, inferred from extension/content), `xliff2` / `xliff21`, `xliff20`, `xliff12`, `sdlxliff`, `mqxliff`, `po`, `pot`, `ftl`, `android`, `strings`, `xcstrings`, `json`, `i18next`, `arb`, `yaml`, `properties`, `tmx`, `tbx`.
- **Stdout vs Stderr:** When `--json` is passed, `stdout` contains **only** a single valid JSON object (no banner, no log lines). Diagnostics/logs go strictly to `stderr`.

---

## 1. Format Inspection, Extraction, Reconstruction & Round-Trip

### `bifolio inspect <file> [--format auto|...] [--json]`
Parses `<file>` and validates format structure.
- `--json` stdout: serialized `bifolio_core::Document` JSON.
- Exit code `0` on valid parse; exit code `1` on malformed/invalid input (including invalid OASIS XLIFF conformance cases).

### `bifolio extract <file> -o <out.xlf> [--format auto|...] [--source-locale <bcp47>] [--target-locale <bcp47>] [--json]`
Extracts `<file>` into a valid OASIS XLIFF 2.1 document at `<out.xlf>`, embedding skeleton references for reconstruction.
- `--json` stdout:
```json
{
  "ok": true,
  "input": "path/to/in.po",
  "output": "path/to/out.xlf",
  "format": "gettext_po",
  "units": 42,
  "segments": 42
}
```

### `bifolio reconstruct <xlf> -o <out> [--format auto|...] [--json]`
Reconstructs a native target file at `<out>` from an XLIFF 2.1 file `<xlf>`.
- `--json` stdout:
```json
{
  "ok": true,
  "input": "path/to/in.xlf",
  "output": "path/to/out.po",
  "format": "gettext_po",
  "units": 42,
  "segments": 42
}
```

### `bifolio roundtrip <file> -o <out> [--format auto|...] [--json]`
Parses `<file>` into `bifolio_core::Document` IR and immediately re-emits it into `<out>` in the same `SourceFormat` (lossless round-trip check).
- `--json` stdout: same shape as `reconstruct`.

---

## 2. LISA SRX 2.0 Segmentation

### `bifolio segment --locale <bcp47> [--srx <rules.srx>] [--input <file> | --stdin | --batch <jsonl>] [--json]`
- **Single-input mode** (`--input <file>` or `--stdin`):
```json
{
  "locale": "en",
  "segments": [
    { "text": "Dr. Smith went home.", "start_byte": 0, "end_byte": 20 },
    { "text": "He rested.", "start_byte": 21, "end_byte": 31 }
  ]
}
```
- **Batch JSONL mode** (`--batch <jsonl>` — each line `{ "id": "p1", "locale": "en", "text": "..." }`; `locale` overrides `--locale` if present):
```json
{
  "results": [
    {
      "id": "p1",
      "locale": "en",
      "segments": [
        { "text": "Dr. Smith went home.", "start_byte": 0, "end_byte": 20 }
      ]
    }
  ],
  "elapsed_ms": 4.2
}
```

### `bifolio srx-export -o <out.srx> [--json]`
Exports Bifolio's built-in default LISA SRX 2.0 ruleset to `<out.srx>` for external `srx20.xsd` validation.
- `--json` stdout: `{ "ok": true, "output": "<out.srx>", "language_rules": 12 }`

---

## 3. ICU MessageFormat 1 & 2, CLDR 49 Plurals & Mozilla Fluent

### `bifolio icu-parse [--input <file> | --stdin | --batch <jsonl>] [--json]`
Accepts either a single raw ICU message string or JSONL lines `{ "id": "case-1", "message": "{count, plural, one {# item} other {# items}}" }`.
*(If `--input` or `--stdin` is used without `--batch`, lines starting with `{` that parse as `{"id": ..., "message": ...}` are automatically processed as batch JSONL; otherwise the full input is treated as a single message with `id: "0"`.)*
- `--json` stdout (exit code `0` in batch mode):
```json
{
  "results": [
    {
      "id": "case-1",
      "ok": true,
      "placeholders": [
        { "raw": "{count, plural, one {# item} other {# items}}", "name": "count", "position": null, "kind": "icu_plural", "format_spec": null, "span": [0, 44] }
      ],
      "error": null
    }
  ]
}
```

### `bifolio icu-plural --locale <bcp47> --kind cardinal|ordinal [--input <json> | --stdin | --batch <jsonl>] [--json]`
Evaluates CLDR 49 cardinal or ordinal plural rules.
- **Single-locale mode** (`--input <json>` or `--stdin` containing a JSON array of strings/numbers e.g. `["0", "1", "1.0", "2", "5"]` or `{"values": [...]}`):
```json
{
  "locale": "pl",
  "kind": "cardinal",
  "results": [
    { "n": "0", "category": "many" },
    { "n": "1", "category": "one" },
    { "n": "2", "category": "few" }
  ]
}
```
- **Multi-locale batch mode** (`--batch <jsonl>` where each line is `{ "locale": "pl", "kind": "cardinal", "values": ["0", "1", "2"] }`):
```json
{
  "results": [
    {
      "locale": "pl",
      "kind": "cardinal",
      "cases": [
        { "n": "0", "category": "many" },
        { "n": "1", "category": "one" },
        { "n": "2", "category": "few" }
      ]
    }
  ]
}
```

### `bifolio ftl-parse [<file>] [--batch <jsonl>] [--json]`
Parses Mozilla Fluent `.ftl` syntax and emits message IDs, term IDs, attributes, variables, and parse diagnostics.
- **Single-file mode** (`bifolio ftl-parse <file> --json`):
```json
{
  "ok": true,
  "file": "path/to/app.ftl",
  "messages": [
    { "id": "welcome", "has_value": true, "attributes": ["title"], "variables": ["name"] }
  ],
  "terms": [
    { "id": "-brand-name", "attributes": [] }
  ],
  "diagnostics": []
}
```
- **Batch mode** (`bifolio ftl-parse --batch <jsonl>` where each line is `{ "id": "f1", "path": "..." }` or `{ "id": "f1", "source": "..." }`):
```json
{
  "results": [
    {
      "id": "f1",
      "ok": true,
      "messages": [...],
      "terms": [...],
      "diagnostics": []
    }
  ]
}
```

---

## 4. Translation Memory (SQLite + TMX 1.4b) & Leverage Analysis

### `bifolio tm-import <tmx> --db <path> [--json]`
Imports TMX 1.4b units into a SQLite TM database at `<path>` (creating it if absent).
- `--json` stdout: `{ "ok": true, "db": "<path>", "imported": 12500, "total": 12500, "elapsed_ms": 410.5 }`

### `bifolio tm-export --db <path> -o <out.tmx> [--source <bcp47>] [--target <bcp47>] [--json]`
Exports stored units to a DTD-valid TMX 1.4b file at `<out.tmx>`.
- `--json` stdout: `{ "ok": true, "db": "<path>", "output": "<out.tmx>", "exported": 12500 }`

### `bifolio tm-query --db <path> --source <bcp47> --target <bcp47> [--text <str> | --batch <jsonl>] [--min-score 50] [--limit 5] [--json]`
- **Single-query mode** (`--text "..."`):
```json
{
  "query": "Save changes",
  "matches": [ /* Vec<bifolio_core::TmMatch> */ ],
  "elapsed_ms": 0.4
}
```
- **Batch mode** (`--batch <jsonl>` where each line is `{ "id": "q1", "text": "Save changes" }`):
```json
{
  "results": [
    { "id": "q1", "query": "Save changes", "matches": [ /* Vec<bifolio_core::TmMatch> */ ] }
  ],
  "total_queries": 200,
  "elapsed_ms": 48.2,
  "qps": 4149.4
}
```

### `bifolio tm-analyze <file> --db <path> [--format auto|...] [--min-score 50] [--json]`
Computes CAT word-count, repetition, and match-band leverage matrix against `<path>`.
- `--json` stdout: serialized `bifolio_core::LeverageReport`.

---

## 5. Automated Localization QA (MQM & SARIF 2.1.0)

### `bifolio lqa [<file>] [--glossary <tbx>] [--format auto|...] [--sarif <out.sarif>] [--batch <jsonl>] [--json]`
- **Single-file mode** (`bifolio lqa <file> ... --json`):
  - `--json` stdout: serialized `bifolio_core::LqaReport`.
  - If `--sarif <out.sarif>` is set, writes a schema-valid SARIF 2.1.0 file (`bifolio_core::SarifReport`).
  - Exit code `0` if `report.passed == true` (no Critical/Error issues); exit code `2` if `report.passed == false`.
- **Batch mode** (`bifolio lqa --batch <jsonl> [--glossary <tbx>] [--sarif <out.sarif>] --json`):
  - Each JSONL line is either:
    - inline bilingual case: `{ "id": "c1", "source_locale": "en", "target_locale": "de", "source": "...", "target": "...", "format": "xliff21", "max_length": null, "key": null }`
    - or file case: `{ "id": "c1", "file": "path/to/file.xlf", "format": "auto" }`
  - `--json` stdout (exit code `0`):
```json
{
  "results": [
    { "id": "c1", "report": { /* bifolio_core::LqaReport */ } }
  ],
  "total_cases": 1200,
  "elapsed_ms": 85.0
}
```

---

## 6. End-to-End Localization Pipeline

### `bifolio pipeline <input_dir> --tm <tmx_or_db> --out <out_dir> [--glossary <tbx>] [--locale <target>] [--sarif <out.sarif>] [--json]`
Walks `<input_dir>`, ingests every supported localization file, segments via SRX, loads TM (`.tmx` or `.sqlite`/`.db`) and optional TBX glossary, computes leverage & pre-translates untranslated segments, runs LQA, and reconstructs every file into `<out_dir>` preserving relative directory layout.
- `--json` stdout:
```json
{
  "ok": true,
  "files_processed": 12,
  "total_segments": 450,
  "tm_units": 5000,
  "pretranslated_segments": 120,
  "lqa_issues": 3,
  "lqa_critical_or_error": 0,
  "elapsed_ms": 64.1,
  "files": [
    {
      "input": "en/app.ftl",
      "output": "out/en/app.ftl",
      "format": "fluent_ftl",
      "segments": 40,
      "lqa_passed": true,
      "issues": 0,
      "leverage_savings_pct": 18.5
    }
  ]
}
```

---

## 7. Offline Ed25519 Licence Management

### `bifolio licence verify <key-or-file> [--now <rfc3339>] [--json]`
Verifies an offline Ed25519 licence token (or path to a key file) and prints `bifolio_core::LicenceStatus` JSON. Exit code `0` if valid (or in grace window), `2` otherwise.

### `bifolio licence status [--key <key-or-file>] [--json]`
Checks `--key` -> `--licence` -> `BIFOLIO_LICENCE_KEY` -> `~/.config/bifolio/licence.key` and prints `bifolio_core::LicenceStatus` JSON (returns `{"status":"missing"}` with exit code `0` when operating in Free tier).
