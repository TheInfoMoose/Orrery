# Phase AJ3 review

Range: `fb7b57935b8f1f408049af32f145b747992dba8a..1e939d702f28bb364f9427db012d29b80dde1869`

## Independent pass

### Traced
- `crates/orrery-core/src/config.rs`: lexical checks in `validate_cargo_cache_dir` (UTF-8, `:`, control characters, `/run`, bare `/tmp`, `/home` and `/home/<user>` roots, `.ssh`/`.gnupg`) and symlink-safe preparation in `resolve_and_prepare_cargo_cache_dir` (component walk with `symlink_metadata`, dangling/non-directory rejection, canonicalization before and after `create_dir_all`, re-validation).
- `crates/orrery-core/src/llm.rs`: `CliContainerDriver::run_turn` canonical cache dir preparation and bind-mount replacement restricted to `WorkspaceMount::ReadWrite`, plus unit tests for `ReadWrite`/`ReadOnly`/`None` and symlink rejection before container run.
- `crates/orrery-core/src/docker.rs`: `bollard 0.22.0` adaptation (`start_container`/`stop_container` result mapping, mock HTTP server `GET /containers/.../json` handler for `attach_container`).
- `crates/orrery-core/src/plan.rs`: `docs_use_plain_technical_wording` coverage of `CLAUDE.md`, dynamic `docs/*.md` discovery, and negative word-boundary assertions.
- `crates/orrery-cli/src/commands.rs` & `crates/orrery-tui/src/app.rs`: CLI `add-cli`/`list`/`show` and TUI `CatalogForm` edit preservation tests for `cargo_cache_dir`.
- `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github/workflows/ci.yml`: Rust `1.101.0` bump, dependency updates (`rmcp 3.17.0` removing `chrono`, `bollard 0.22.0`, etc.), empty `deny.toml` advisory ignore list, and scheduled `security-audit` CI job.
- `README.md`, `CLAUDE.md`, `docs/cli-and-config.md`, `docs/tui.md`, `docs/themes.md`, `docs/security-and-testing.md`: technical accuracy against code (`theme.rs`, `config.rs`, `args.rs`, `tests/live_*.rs`, `.github/workflows/ci.yml`), internal links, and sensitive-data scan.
- Executed `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo check -p orrery-core --all-targets --features live-backends --locked`, and `cargo deny --offline --locked check` (all exited `0`).

### Findings

1. **`Cargo.toml:12`, `crates/orrery-core/Cargo.toml:10`, `crates/orrery-tui/Cargo.toml:10`, `crates/orrery-cli/Cargo.toml:10`** — `regression`
   - **Trigger:** Running any `cargo` command (`cargo check`, `cargo clippy`, `cargo test`, `cargo build`) after the toolchain bump in `rust-toolchain.toml:2` / `Cargo.toml:8` from `1.99.1` to `1.101.0`.
   - **Effect:** Emits 3 `cargo::redundant_homepage` manifest warnings (`package.homepage` is redundant with `package.repository`) on every Cargo invocation across all three workspace crates. Output was warning-free on `1.99.1` at `<base>`.

2. **`docs/cli-and-config.md:52`** — `new defect`
   - **Trigger:** Running the `orrery agent add-cli` example in `docs/cli-and-config.md:49-56` (`--image ghcr.io/example/coder-cli:latest`).
   - **Effect:** Command fails immediately with `Error::Validation` on `backend.image` because `validate_container_image` (`crates/orrery-core/src/config.rs:2080-2093`) forbids `:latest` and requires an explicit version tag or digest.

3. **`.github/workflows/ci.yml:17-19,22-23,49-51`** — `new defect`
   - **Trigger:** A weekly scheduled `security-audit` run (`cron: '0 6 * * 1'`) on `refs/heads/main` overlapping with a `push` to `main` (or `workflow_dispatch` on `main`).
   - **Effect:** Because both jobs share `concurrency.group: ci-${{ github.workflow }}-${{ github.ref }}` with `cancel-in-progress: true`, a scheduled `security-audit` run can cancel an in-progress `push` `gates` run on `main` (or a push to `main` can cancel the scheduled audit).

### Not checked
- Live-backend integration test execution (`--features live-backends`) against live Docker, LLM, MCP, or OS keychain daemons (compile-checked only).
- Online `cargo deny --locked check` against freshly fetched RustSec advisories / crates.io index (ran `--offline` against local cached DB due to sandbox network isolation).
- `cargo llvm-cov --workspace --locked --fail-under-lines 80` coverage measurement and `cargo build --release --workspace --locked`.
- `.rocket/` metadata files (deferred to Contract pass).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification
- **STEP 244 (`TASK-0181`, Advances `BUG-0098`, `BUG-0099`, `BUG-0100`, `TASK-0179`):** Met. `validate_cargo_cache_dir` remains purely lexical and enforces UTF-8, no `:`, no control chars, `/run`, bare `/tmp`, `/home`, `/home/<user>`, and `.ssh`/`.gnupg`. `resolve_and_prepare_cargo_cache_dir` walks with `symlink_metadata`, rejects dangling/non-directory symlinks and non-directory ancestors, canonicalizes deepest existing prefix, re-validates before `create_dir_all`, and re-canonicalizes/re-validates afterward. `CliContainerDriver::run_turn` wires it only for `WorkspaceMount::ReadWrite`, mounts the canonical path without altering `docker::mounts_for`'s signature, and all 4 named unit tests pass.
- **STEP 245 (`TASK-0182`, Advances `TASK-0179`):** Met. Both `agent_add_cli_persists_and_formats_cargo_cache_dir` (`commands.rs`) and `agent_form_edit_preserves_existing_cargo_cache_dir` (`app.rs`) exercise real CLI/TUI handlers and pass; production code untouched.
- **`[USER] AJ3-1`:** Met. Host Rust `1.101.0` (`rustfmt`, `clippy`, `llvm-tools-preview`) is active and untracked `docs/codebase-audit-report.md` was removed.
- **STEP 246 (`TASK-0183`, Advances `FEAT-0007`):** Met. Rust `1.101.0` set in `Cargo.toml` and `rust-toolchain.toml`, all 25 direct dependencies match `.phased/interfaces/phase-AJ3.md` §2.2, `Cargo.lock` refreshed via Cargo with zero `chrono`, `deny.toml` has `ignore = []` (`RUSTSEC-2026-0543` removed), `docker.rs` adapted to `bollard 0.22.0`, `mcp.rs` compiles cleanly with `rmcp 3.17.0`. Note: Independent Finding 1 (`cargo::redundant_homepage` manifest warnings under Rust `1.101.0`) arose because `crates/orrery-{core,tui,cli}/Cargo.toml` were outside `STEP 246`'s `ALLOWED_FILES` and `clippy -D warnings` does not fail on Cargo manifest warnings.
- **STEP 247 (`TASK-0184`, Advances `FEAT-0007`):** Met. `.github/workflows/ci.yml` adds weekly `schedule:` (`cron: '0 6 * * 1'`), `workflow_dispatch:`, `gates` `if: github.event_name != 'schedule'` on Rust `1.101.0` with all 7 gates intact, and `security-audit` job with pinned checkout SHA and `cargo deny --locked check`. Note: Independent Finding 3 stems directly from §3 / `STEP 247` instructing preservation of the existing `concurrency:` block unchanged.
- **STEP 248 (`TASK-0185`, Advances `FEAT-0007`):** Met, with one doc-example defect (Independent Finding 2). `README.md` refactored into a concise entry point with Build/Quickstart transitions, expected end states, separate validations, `$PATH` install instructions, and relative links to `docs/{cli-and-config,tui,themes,security-and-testing}.md`; all 4 guides cover §4.1 with zero banned wording and zero sensitive data. However, `docs/cli-and-config.md:52` uses `--image ghcr.io/example/coder-cli:latest`, which `validate_container_image` rejects.
- **STEP 249 (`TASK-0186`, Advances `TASK-0177`, `FEAT-0007`):** Met. `docs_use_plain_technical_wording` asserts `"retrospective"`, `"my_retro"`, and `"my_phosphor_id"` word boundaries, covers `CLAUDE.md`, and dynamically discovers and scans `docs/*.md` (verifying all 4 expected guides). `CLAUDE.md` and `.rocket/` docs metadata are synchronized.

### Deferrals and amendments
- **Deferrals:** `STEP 246`, `STEP 247`, and `STEP 248` were initially deferred by `on_step_start` (`PRE_GATE` failed before `[USER] AJ3-1` installed Rust `1.101.0`), then restaged via `phase-issue` (`4997c9d`) and all three completed cleanly (`bc20382`, `3776e41`, `6fecd4f`). No unresolved deferrals remain.
- **Amendments:** None (`.phased/amendments/` is empty).

### Rocket Bench hierarchy check
- `rktb --path . audit --strict` exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`). `docs` remains top-level at `col = 2, row = 2` with neither `parent_id` nor `kind = "contains"`.

### Nebulous lifecycle stage check
- `neb stage --json` reports `active_phase = "post_production"` (transition `pre_production -> post_production` already completed at Phase AJ3 staging, reconciling tagged `v0.1.0`).
- Matches `STEPPED_IMPLEMENTATION_PLAN.md` `**Nebulous stage:** post_production` and `### Future phases` (`Phase AJ3` target `post_production`; `Phase AK` transitions `post_production -> production` at Phase AK staging to open the `v0.2.0` minor feature cycle).
- No stage transition is needed during Phase AJ3 review. Closing the 6 `Advances:` items (`BUG-0098`, `BUG-0099`, `BUG-0100`, `TASK-0177`, `TASK-0179`, `FEAT-0007`) completes `post_production` (12/12 items closed).

### Independent finding origins & duplicate check
- Finding 1 (`cargo::redundant_homepage` manifest warnings): origin **`plan`** (toolchain bump to `1.101.0` without `crates/*/Cargo.toml` in `STEP 246` `ALLOWED_FILES`). No duplicate in `neb`.
- Finding 2 (`docs/cli-and-config.md:52` `:latest` image tag): origin **`coder`**. No duplicate in `neb`.
- Finding 3 (`.github/workflows/ci.yml` shared concurrency group across `push` and `schedule`): origin **`plan`** (`STEP 247` instructed preserving `concurrency:` unchanged). No duplicate in `neb`.
- No independent findings withdrawn.

## Finding Triage Cards

### Card 1 — `cargo::redundant_homepage` manifest warnings under Rust `1.101.0`
- **Class:** `regression`
- **Origin:** `plan`
- **Location:** workspace root + `orrery_core` / `orrery_tui` / `orrery_cli` — `Cargo.toml:12`, `crates/orrery-core/Cargo.toml:10`, `crates/orrery-tui/Cargo.toml:10`, `crates/orrery-cli/Cargo.toml:10`
- **Impact:** Emits 3 Cargo manifest warnings on every `cargo check`/`clippy`/`test`/`build` invocation under Rust `1.101.0` (noise only; zero runtime or gate failure impact).
- **Fix sketch:** Remove `homepage = "https://github.com/TheInfoMoose/Orrery"` from `Cargo.toml` and `homepage.workspace = true` from all three member `Cargo.toml` files (4 files).
- **Recommended disposition:** `[backlog]` — low-severity build-output noise; avoids delaying `Phase AK` for a micro-phase and can be picked up alongside `Phase AK` or a later polish pass.

### Card 2 — `docs/cli-and-config.md` `add-cli` example uses forbidden `:latest` image tag
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `docs` — `docs/cli-and-config.md:52`
- **Impact:** Copy-pasting the `orrery agent add-cli` example fails immediately with `Error::Validation` (`backend.image`) because `validate_container_image` forbids `:latest`.
- **Fix sketch:** Replace `ghcr.io/example/coder-cli:latest` with a pinned version tag such as `ghcr.io/example/coder-cli:1.0.0` (1 line in 1 file).
- **Recommended disposition:** `[backlog]` — low-severity single-line documentation example defect; does not block `Phase AK` and has zero runtime code impact.

### Card 3 — Shared CI concurrency group can cancel overlapping `push` and `schedule` runs on `main`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `docs` (CI workflow) — `.github/workflows/ci.yml:17-19`
- **Impact:** On `refs/heads/main`, a Monday `06:00 UTC` scheduled `security-audit` run shares `concurrency.group: ci-CI-refs/heads/main` (`cancel-in-progress: true`) with `push` `gates` runs and can cancel an overlapping run in either direction.
- **Fix sketch:** Include `${{ github.event_name }}` in `concurrency.group` (e.g., `ci-${{ github.workflow }}-${{ github.event_name }}-${{ github.ref }}`) or restrict `cancel-in-progress` to `github.event_name == 'pull_request'` (1–2 lines in 1 file).
- **Recommended disposition:** `[backlog]` — narrow overlap window (Monday 06:00 UTC on `main` only); does not block `Phase AK`.

## Handoff

- **Verdict:** PASS with minor findings (`STEP 244`–`STEP 249` + `[USER] AJ3-1` complete; `rktb audit --strict` clean; zero unresolved deferrals or amendments).
- **Active Nebulous stage:** `post_production` (no stage transition executed at Phase AJ3 review; `post_production` is now 12/12 closed).
- **Closed `Advances:` items:** `BUG-0098`, `BUG-0099`, `BUG-0100`, `TASK-0179`, `TASK-0177`, `FEAT-0007`.
- **Filed items (`next-phase`):** None.
- **Filed items (`backlog`, all `low`):**
  - `BUG-0102` (`backlog/inbox`): Remove redundant `package.homepage` causing `cargo::redundant_homepage` warnings under Rust `1.101.0` (`Cargo.toml`, `crates/*/Cargo.toml`).
  - `BUG-0103` (`backlog/docs`): Replace forbidden `:latest` image tag in `docs/cli-and-config.md:52`.
  - `BUG-0104` (`backlog/docs`): Scope `.github/workflows/ci.yml` concurrency group so scheduled `security-audit` and `push` `gates` on `main` do not cancel each other.
- **Deferred steps to re-split:** None.
- **Decisions for next `phase-plan`:** Open `Phase AK` (`FEAT-0008`, `FEAT-0009`, `FEAT-0010`) with `post_production -> production` stage transition at staging (`v0.2.0` cycle); consider `Carbon` escalation for complex lifecycle state-machine / blind-seal steps.
