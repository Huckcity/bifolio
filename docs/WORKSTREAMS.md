# Bifolio — Workstreams & File Ownership

Strict directory ownership prevents merge collisions across parallel agents. Each workstream owns ONLY the paths listed in its row. Changes to `crates/bifolio-core` or root `Cargo.toml` go through the Lead Architect (`architect`).

| Workstream | Owner Role | Owned Paths (Exclusive Write Scope) | Target Milestone | Status |
|---|---|---|---|---|
| **WS-0: Architecture, Spine & Contracts** | `architect` | `docs/PICK.md`, `docs/CHARTER.md`, `docs/CLI_CONTRACT.md`, `docs/WORKSTREAMS.md`, `docs/STATUS.md`, `.github/**`, `Cargo.toml`, `crates/bifolio-core/**`, `.gitignore` | Foundation + Spine (Commits 1–3) | Done |
| **WS-1: Judges & Public Corpora** | `judge-rig` → `architect` | `bench/**` (scripts, judge runners, helpers; `bench/tools/` & `bench/corpus/` gitignored) | M1 → M3 (Baseline Complete) | Done (Baseline) |
| **WS-2: Format Codec Engine** | `format-eng` | `crates/bifolio-format/**` | M1 → M2 | Planned |
| **WS-3: SRX & ICU/Fluent Engines** | `icu-srx-eng` | `crates/bifolio-srx/**`, `crates/bifolio-icu/**` | M1 | Planned |
| **WS-4: TM & Terminology Engine** | `tm-eng` | `crates/bifolio-tm/**` | M1 | Planned |
| **WS-5: Automated LQA Engine** | `lqa-eng` | `crates/bifolio-lqa/**` | M1 | Planned |
| **WS-6: Sync, Migration & Licence + Billing Worker** | `sync-licence-eng` | `crates/bifolio-sync/**`, `crates/bifolio-licence/**`, `worker/**` | M1 → M2 | Planned |
| **WS-7: CLI & WASM Bridge** | `cli-wasm-eng` | `crates/bifolio-cli/**`, `crates/bifolio-wasm/**` | M1 | Planned |
| **WS-8: TMS Server, Web CAT Studio & Plugins** | `web-tms-eng` | `crates/bifolio-server/**`, `web/**`, `plugins/**` | M1 (Landing+WASM) → M2 (Full TMS+Plugins) | Planned |
| **WS-9: Verification, Fuzzing & Release QA** | `verifier` | `fuzz/**`, `docs/SCOREBOARD.md`, read-only audit across workspace | M1 → M3 | Planned |

## Parallel Cargo Build Rules

- Every Rust build command must set `CARGO_BUILD_JOBS=4`.
- Parallel Rust workers sharing a checkout must set an isolated target directory, e.g. `CARGO_TARGET_DIR=target-<workstream>` (covered by `.gitignore`'s `/target-*/`), or work in isolated `workspace:"share"` copies.
- All crates depend on `bifolio-core` via workspace path dependency and must compile with zero warnings under `cargo check --workspace`.
