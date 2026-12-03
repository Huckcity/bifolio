# Bifolio Native Desktop App (Tauri v2)

Native macOS, Windows, and Linux localization workbench powered directly by Bifolio's in-process Rust engines (`bifolio-core`, `bifolio-format`, `bifolio-sync`, `bifolio-tm`, `bifolio-lqa`, `bifolio-icu`, `bifolio-srx`, and `bifolio-licence`).

All files, local SQLite Translation Memory databases, TBX v3 termbases, LQA checks, review packs, and Ed25519 licence verifications execute strictly offline on local disk with zero telemetry.

## Architecture

- `desktop/src-tauri/` — Standalone Cargo workspace (`[workspace]` in `Cargo.toml`) referencing `../../crates/bifolio-*` by path. Exposes 18 native Tauri commands, OS menu bar (`File`, `Edit`, `Tools`, `Help`), CLI / OS file-association startup loader, and offline Ed25519 licence verification (`KeyRing::default()`, trusting `prod-2026-1` in release builds).
- `desktop/ui/` — Vite + React + TypeScript editorial workbench matching Bifolio's Bilingual Codex identity (`docs/identity.md`). Uses `@tauri-apps/plugin-dialog` for native file pickers, `@tauri-apps/api/webview` for native drag-and-drop paths, and `@tauri-apps/plugin-opener` for external links.

## OS File Associations

Configured in `desktop/src-tauri/tauri.conf.json` (`bundle.fileAssociations`, identifier `io.bifolio.desktop`):

| Extension | Format | MIME Type |
|---|---|---|
| `.xlf`, `.xliff` | OASIS XLIFF 1.2 / 2.0 / 2.1 | `application/xliff+xml` |
| `.sdlxliff` | RWS Trados Studio SDLXLIFF | `application/x-sdlxliff+xml` |
| `.mqxliff` | memoQ MQXLIFF | `application/x-mqxliff+xml` |
| `.po`, `.pot` | GNU Gettext Catalog | `text/x-gettext-translation` |
| `.ftl` | Mozilla Fluent | `text/x-fluent` |
| `.tmx` | LISA TMX 1.4b Translation Memory | `application/x-tmx+xml` |
| `.tbx` | ISO 30042 TBX v3 Termbase | `application/x-tbx+xml` |

Double-clicking any associated file or passing a path on the command line (`bifolio-desktop path/to/file.xlf`) opens it directly in the workbench (or imports `.tmx` into the local SQLite TM / loads `.tbx` as the active termbase).

## Prerequisites

- **Rust** 1.85+ and **Node.js** 22+
- **Tauri CLI v2**: `cargo install tauri-cli --version ^2`
- **Linux system libraries** (Debian / Ubuntu):
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf
  ```

## Local Development

```bash
# 1. Install and build the React UI
cd desktop/ui
npm install
npm run build

# 2. Run Rust backend verification (format, clippy, unit + integration tests)
cd ../src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# 3. Launch in development mode (Vite hot-reload + native Tauri window)
cargo tauri dev
```

## Production Build & Packaging

```bash
cd desktop/src-tauri
# Native Linux release binary + .deb package
cargo tauri build --bundles deb
```

Cross-platform signed releases (macOS `.dmg` for `aarch64` & `x86_64`, Windows `.msi` & `.exe` with Azure Trusted Signing, Linux `.deb` & `.AppImage`, plus `DESKTOP-SHA256SUMS.txt`) are built automatically by `.github/workflows/desktop-release.yml` on `v*` tags or manual `workflow_dispatch`.

## Offline Ed25519 Licensing

- **Free tier**: Edit and save any of Bifolio's 19 supported formats up to 500 segments per file, run 44-rule LQA + SARIF export, load TBX termbases, and test ICU / CLDR 49 / SRX / pseudo-localization locally.
- **Pro / Team / Site**: Unlocks unlimited segments per file, full-document SQLite TM leverage analysis, batch TMX imports above 500 TUs, and HTML/TSV/CSV review pack export.
- Activate via **Tools → Activate Offline Licence…** (or set `BIFOLIO_LICENCE_KEY`). Validated keys are stored locally at `~/.config/bifolio/licence.key` (`0600` on Unix).
