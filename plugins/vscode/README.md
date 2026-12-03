# Bifolio VS Code Extension (`plugins/vscode`)

Live inline Localization QA (44 deterministic rules, MQM quality score), ICU MessageFormat 1 & 2 validation, Mozilla Fluent `.ftl` diagnostics, deterministic pseudo-localization preview, and offline Ed25519 licence inspection inside Visual Studio Code.

## Supported Formats

- OASIS XLIFF 1.2 / 2.0 / 2.1, SDLXLIFF, MQXLIFF (`.xlf`, `.xliff`, `.sdlxliff`, `.mqxliff`)
- GNU Gettext (`.po`, `.pot`)
- Mozilla Fluent 1.0 (`.ftl`)
- Android `strings.xml`

## Features

- **Live Inline Diagnostics**: Spawns `bifolio lqa --json`, `bifolio icu-parse --stdin --json`, and `bifolio ftl-parse --json` on open, edit (debounced), and save to surface placeholder mismatches, broken ICU plurals, tag mismatches, forbidden TBX terminology, and UI expansion warnings directly in the Problems panel and editor gutter.
- **Commands**:
  - `Bifolio: Run LQA Check` (`bifolio.runLqa`) — run immediate LQA check and update the status bar with MQM score.
  - `Bifolio: Preview Pseudo-Localization` (`bifolio.previewPseudoLocalization`) — preview deterministic placeholder-preserving pseudo-localization on selected text or input prompt.
  - `Bifolio: Check Licence Status` (`bifolio.checkLicenceStatus`) — inspect active Free / Pro / Team / Site offline Ed25519 licence status via `bifolio licence status --json`.

## Settings

| Setting | Default | Description |
|---|---|---|
| `bifolio.executablePath` | `"bifolio"` | Path to the `bifolio` CLI binary. |
| `bifolio.glossaryPath` | `""` | Optional TBX v3 glossary file for terminology checks. |
| `bifolio.licenceKey` | `""` | Optional offline Ed25519 licence key (`BFL1.*`). |
| `bifolio.enableLiveDiagnostics` | `true` | Enable automatic LQA/ICU diagnostics on open/edit/save. |
| `bifolio.debounceMs` | `500` | Edit debounce delay before re-running diagnostics. |
| `bifolio.pseudoExpansionRatio` | `1.35` | Target expansion multiplier for pseudo-localization preview. |

## Development & Typechecking

```bash
cd plugins/vscode
npm install
npm run typecheck   # tsc --noEmit
npm run compile     # emits out/*.js
```
