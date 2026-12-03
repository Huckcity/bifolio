# Bifolio GitHub Action (`plugins/github-action`)

Automated Localization QA (44 deterministic rules, MQM scoring, OASIS SARIF 2.1.0 Code Scanning) and optional Translation Memory leverage analysis for pull requests.

## Quick Start

Add `.github/workflows/bifolio-lqa.yml` to your repository:

```yaml
name: Localization QA

on:
  pull_request:
    paths:
      - 'locales/**'
      - 'translations/**'

permissions:
  contents: read
  security-events: write

jobs:
  lqa:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Run Bifolio LQA & TM Leverage
        uses: Huckcity/bifolio/plugins/github-action@v0.1.0
        with:
          files: 'locales/'
          glossary: 'terminology/brand.tbx'
          tm-path: 'tm/memory.tmx'
          sarif-file: 'bifolio-lqa.sarif'
          upload-sarif: 'true'
          fail-on-issues: 'true'
          licence-key: ${{ secrets.BIFOLIO_LICENCE_KEY }}
```

## Inputs

| Input | Required | Default | Description |
|---|---|---|---|
| `files` | Yes | — | Space- or newline-separated localization files or directories (`.xlf`, `.xliff`, `.sdlxliff`, `.mqxliff`, `.po`, `.ftl`, `.xml`, `.strings`, `.xcstrings`, `.arb`, `.json`, `.yaml`, `.properties`). |
| `format` | No | `auto` | Explicit format override or `auto` to infer per file. |
| `glossary` | No | `""` | Path to a TBX v3 glossary file for terminology & forbidden-term enforcement. |
| `tm-path` | No | `""` | Path to a SQLite TM (`.db`/`.sqlite`) or TMX 1.4b (`.tmx`) for CAT leverage analysis. |
| `min-tm-score` | No | `50` | Minimum fuzzy match score (`0–100`) for `bifolio tm-analyze`. |
| `sarif-file` | No | `bifolio-lqa.sarif` | Output path for the OASIS SARIF 2.1.0 report. |
| `upload-sarif` | No | `true` | Upload the SARIF report to GitHub Code Scanning via `github/codeql-action/upload-sarif@v3`. |
| `fail-on-issues` | No | `true` | Exit with code `2` when Critical/Error LQA findings fail the MQM gate. |
| `bifolio-version` | No | `latest` | Release tag to download if `bifolio` is not already installed on `PATH`. |
| `bifolio-bin` | No | `""` | Explicit path to a local `bifolio` binary (useful for self-hosted runners or local testing). |
| `licence-key` | No | `""` | Optional offline Ed25519 licence key (`BFL1.*`) for Pro/Team/Site tiers. |

## Outputs

- `passed` — `"true"` if every checked file passed LQA gates, `"false"` otherwise.
- `files-checked` — Number of localization files analyzed.
- `total-issues` — Total LQA findings across all files.
- `critical-or-error-issues` — Count of Critical and Error findings.
- `min-mqm-score` — Lowest MQM quality score (`0.00–100.00`) across analyzed files.
- `sarif-file` — Path to the generated SARIF 2.1.0 report.
- `tm-savings-pct` — Average estimated TM leverage savings percentage when `tm-path` is configured.

## Local Testing

```bash
INPUT_FILES="path/to/locales/de.xlf" \
INPUT_BIFOLIO_BIN="./target/debug/bifolio" \
INPUT_SARIF_FILE="/tmp/bifolio-lqa.sarif" \
bash plugins/github-action/scripts/run-action.sh
```
