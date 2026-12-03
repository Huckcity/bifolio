# Bifolio — Workstreams & File Ownership

Strict directory ownership prevents merge collisions across parallel agents. Each workstream owns ONLY the paths listed in its row. Changes to `crates/bifolio-core` or root `Cargo.toml` go through the Lead Architect (`architect`).

| Workstream | Owner Role | Owned Paths (Exclusive Write Scope) | Target Milestone | Status |
|---|---|---|---|---|
| **WS-0: Architecture, Spine & Contracts** | `architect` | `docs/PICK.md`, `docs/CHARTER.md`, `docs/CLI_CONTRACT.md`, `docs/WORKSTREAMS.md`, `docs/STATUS.md`, `.github/**`, `Cargo.toml`, `crates/bifolio-core/**`, `.gitignore` | Foundation + Spine | Done |
| **WS-1: Judges & Public Corpora** | `judge-rig` → `architect` | `bench/**` (scripts, judge runners, helpers; `bench/tools/` & `bench/corpus/` gitignored) | M1 → M3 | Done (7/7 Judges PASS `--full`) |
| **WS-2: Format Codec Engine** | `format-eng` | `crates/bifolio-format/**` | M1 → M2 | Done (100% PASS) |
| **WS-3: SRX & ICU/Fluent Engines** | `srx-eng`, `icu-eng` | `crates/bifolio-srx/**`, `crates/bifolio-icu/**` | M1 | Done (PASS: 99.903% F1, 100% CLDR/FormatJS/Fluent) |
| **WS-4: TM & Terminology Engine** | `tm-eng` | `crates/bifolio-tm/**` | M1 | Done (PASS: 99.54% R@5, 4,975 qps) |
| **WS-5: Automated LQA Engine** | `lqa-eng` | `crates/bifolio-lqa/**` | M1 | Done (PASS: 100% P/R/CritR, SARIF OK) |
| **WS-6: Sync, Migration & Licence + Billing Worker** | `licence-billing`, `sync-eng` | `crates/bifolio-licence/**`, `worker/**`, `crates/bifolio-sync/**` | M1 → M2 | Done (PASS: 100% Crypto/Mig + Stripe Sandbox E2E; 38/38 sync tests) |
| **WS-7: CLI, WASM Bridge & Web Studio** | `architect`, `web-studio` | `crates/bifolio-cli/**`, `crates/bifolio-wasm/**`, `web/**` | M1 | Done (PASS: WASM rebuilt on full engines, Vite build + 7/7 Playwright routes) |
| **WS-8: TMS Server & Ecosystem Plugins** | `tms-server` | `crates/bifolio-server/**`, `plugins/**` | M2 | Done (PASS: 37/37 security/isolation tests, GH Action + VS Code ext) |
| **WS-9: Verification, Fuzzing & Release QA** | `fuzzer`, `docs-release`, `architect` | `fuzz/**`, `docs/SCOREBOARD.md`, `README.md`, `LICENSE*`, `docs/{MANUAL,MIGRATION,BENCHMARKS,LAUNCH_DRAFTS}.md` | M3 | Done (8/8 Fuzz 3.64M execs / 0 crashes; 7/7 Full Scoreboard PASS) |

## Parallel Cargo Build Rules

- Every Rust build command must set `CARGO_BUILD_JOBS=4`.
- Parallel Rust workers sharing a checkout must set an isolated target directory, e.g. `CARGO_TARGET_DIR=target-<workstream>` (covered by `.gitignore`'s `/target-*/`), or work in isolated worktrees.
- All crates depend on `bifolio-core` via workspace path dependency and must compile with zero warnings under `cargo check --workspace`.
