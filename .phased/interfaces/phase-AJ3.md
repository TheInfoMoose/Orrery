# Phase AJ3 Authoritative Interface Reference

**Phase goal:** Harden the newly added `AgentCli` `cargo_cache_dir` path validation and runtime symlink-safe bind-mount preparation with cross-crate unit tests (`BUG-0098`, `BUG-0099`, `BUG-0100`, `TASK-0179`), add weekly scheduled security audits and manual dispatch to GitHub Actions CI, reconcile Rust toolchain/MSRV (`1.101.0`) and workspace dependencies (`rmcp 3.17.0`, `bollard 0.22.0`, `serde 1.0.230`, `serde_json 1.0.157`, and remaining latest-stable crates) with RustSec/dependency policies (eliminating `chrono` / `RUSTSEC-2026-0543`), refactor `README.md` into a concise entry point with categorized `docs/` guides per `documentation-policy.md`, expand `docs_use_plain_technical_wording` to `docs/*.md` with word-boundary coverage (`TASK-0177`), and sync `CLAUDE.md` and `.rocket/` metadata (`FEAT-0007`).

**Scope:** `orrery_core` (`crates/orrery-core/src/{config.rs,docker.rs,llm.rs,mcp.rs,plan.rs}`), `orrery_cli` (`crates/orrery-cli/src/commands.rs`), `orrery_tui` (`crates/orrery-tui/src/app.rs`), workspace manifests (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `deny.toml`), `.github/workflows/ci.yml`, and `docs` (`README.md`, `CLAUDE.md`, `docs/*.md`, `.rocket/components/docs.{toml,md}`, `.rocket/project.toml`).

## §1 `cargo_cache_dir` Hardening & Cross-Crate Test Contract (`BUG-0098`, `BUG-0099`, `BUG-0100`, `TASK-0179`)

### §1.1 Lexical Path Validation (`crates/orrery-core/src/config.rs`, `validate_cargo_cache_dir`)
- Signature: `fn validate_cargo_cache_dir(path: &Path) -> Result<()>` (pure lexical check; must NOT require the directory to exist on disk so `save_agent` and `load_agents` accept not-yet-created cache directories).
- All rejections return `Error::Validation { field: "backend.cargo_cache_dir".to_string(), message: ... }`.
- Mandatory rejection rules:
  1. Empty path (`path.as_os_str().is_empty()`).
  2. Non-UTF-8 path (`path.to_str().is_none()`), any colon character `:` (prevents corrupting Docker `HostConfig.Binds` `host:container` formatting in `docker::create_body`), or any control character (`c.is_control()`, including `\0`, `\n`, `\r`, `\x1b`, `\x7f`) (`BUG-0100`).
  3. Relative path (`!path.is_absolute()`).
  4. Any parent traversal component (`Component::ParentDir`, `..`).
  5. Filesystem root `/` (`normal_components.is_empty()`).
  6. Top-level forbidden directory (`FORBIDDEN_TOP_LEVEL`): `"etc"`, `"usr"`, `"var"`, `"boot"`, `"proc"`, `"sys"`, `"dev"`, `"root"`, `"bin"`, `"sbin"`, `"lib"`, `"lib64"`, `"run"` (`BUG-0099`).
  7. Bare `/tmp` (`first == "tmp" && normal_components.len() < 2`); subdirectories such as `/tmp/<subdir>` remain permitted (`BUG-0099`).
  8. `/home` or `/home/<user>` (`first == "home" && normal_components.len() < 3`); subdirectories such as `/home/<user>/.cache/cargo-build/orrery` remain permitted (`BUG-0099`).
  9. Any component equal to `.ssh` or `.gnupg`.

### §1.2 Runtime Symlink-Safe Preparation (`crates/orrery-core/src/config.rs`, `crates/orrery-core/src/llm.rs`) (`BUG-0098`)
- Signature in `crates/orrery-core/src/config.rs`:
  - `pub(crate) fn resolve_and_prepare_cargo_cache_dir(path: &Path) -> Result<PathBuf>`
- Required runtime sequence:
  1. Run lexical `validate_cargo_cache_dir(path)?`.
  2. Walk components downward from root using `std::fs::symlink_metadata` to identify the deepest existing prefix and any not-yet-created trailing components:
     - If an existing component is a symlink whose target cannot be canonicalized (e.g., dangling symlink), reject immediately with `Error::Validation { field: "backend.cargo_cache_dir", ... }` before any filesystem creation.
     - If an existing component is neither a directory nor a symlink to a directory, reject with `Error::Validation` (or `Error::Io`).
  3. Canonicalize the deepest existing prefix (`std::fs::canonicalize`), append any not-yet-created trailing components to obtain `resolved_target`, and run `validate_cargo_cache_dir(&resolved_target)?` **before** creating any directory (so a symlinked ancestor pointing to `/etc`, `/run`, `/home/<user>`, `/home/<user>/.ssh`, or `/tmp` cannot cause `create_dir_all` to write into a forbidden location).
  4. Create directories via `std::fs::create_dir_all(&resolved_target)` (mapping errors to `Error::Io`), then canonicalize the resulting directory (`std::fs::canonicalize(&resolved_target)`, mapping errors to `Error::Io`), and re-run `validate_cargo_cache_dir(&canonical)?` before returning `Ok(canonical)`.
- Caller wiring in `CliContainerDriver::run_turn` (`crates/orrery-core/src/llm.rs`):
  - When `*workspace_mount == WorkspaceMount::ReadWrite` and `let Some(cache_dir) = cargo_cache_dir`:
    - Call `let resolved_cache = resolve_and_prepare_cargo_cache_dir(cache_dir)?;` instead of bare `std::fs::create_dir_all(cache_dir)`.
    - Ensure the `/orrery/cargo-cache` `MountSpec::Bind` passed to Docker uses `resolved_cache` (the canonicalized, re-validated host path) rather than the raw configured `PathBuf`, while keeping `docker::mounts_for`'s public signature (`pub fn mounts_for(agent: &AgentConfig, project_root: &Path, agent_io_dir: &Path) -> Vec<MountSpec>`) unchanged and pure.

### §1.3 Required Cross-Crate Unit Tests (`TASK-0179`)
- `crates/orrery-core/src/config.rs`:
  - `cargo_cache_dir_rejects_unsafe_paths_and_chars`: verifies rejection of `""`, `/tmp/cache:v1`, `/tmp/foo:/etc:rw`, `/tmp/cache\n1`, `/tmp/cache\x1b`, `/run`, `/run/user/1000`, `/home`, `/home/testuser`, and bare `/tmp`; verifies acceptance of `/tmp/orrery-cache` and `/home/testuser/.cache/cargo-build/orrery`.
  - `resolve_and_prepare_cargo_cache_dir_rejects_symlink_escapes`: verifies rejection of (a) symlink targeting `/etc`, (b) symlinked ancestor pointing to `/etc` with non-existent child `<link>/sub/cache`, (c) dangling symlink pointing to `/etc/nonexistent`, and (d) symlink targeting `/tmp` (resolving to bare `/tmp`); verifies a real subdirectory inside a `TempDir` succeeds and returns its canonicalized path.
- `crates/orrery-core/src/llm.rs`:
  - `cli_driver_mounts_canonical_cargo_cache_dir_only_for_readwrite`: runs `CliContainerDriver::run_turn` against a mock `ContainerBackend` and verifies (a) `ReadWrite` + missing `TempDir`-scoped `cargo_cache_dir` creates the directory and passes `MountSpec::Bind { host: canonical_dir, container: "/orrery/cargo-cache", read_only: false }`, and (b) `ReadOnly` and `WorkspaceMount::None` with `Some(cache_dir)` neither create the directory nor mount `/orrery/cargo-cache`.
  - `cli_driver_rejects_symlink_cargo_cache_dir_before_container_run`: verifies `ReadWrite` + symlinked `cargo_cache_dir` pointing to `/etc` returns `Error::Validation` and invokes zero container runs on the mock backend.
- `crates/orrery-cli/src/commands.rs`:
  - `agent_add_cli_persists_and_formats_cargo_cache_dir`: runs `dispatch_agent` with `AgentCmd::AddCli` + `cargo_cache_dir: Some(<tempdir>/cache)` and verifies saved agent TOML persistence plus `cargo_cache_dir=<path>` in `AgentCmd::List` and `AgentCmd::Show` output; also verifies an `AddCli` agent with `cargo_cache_dir: None` omits `cargo_cache_dir=` in `List` and `Show` output.
- `crates/orrery-tui/src/app.rs`:
  - `agent_form_edit_preserves_existing_cargo_cache_dir`: opens `CatalogFormKind::Agent` in edit mode for an existing `AgentCli` agent with `cargo_cache_dir: Some(PathBuf::from("/tmp/orrery-test-cache"))`, submits save, and asserts the emitted `AppAction::SaveAgent` preserves `cargo_cache_dir == Some(PathBuf::from("/tmp/orrery-test-cache"))`.

## §2 Toolchain, MSRV, Dependency Targets & Advisory Policy (`FEAT-0007`)

### §2.1 Rust Toolchain & MSRV Target
- Target Rust version: **`1.101.0`** (latest stable as of 2026-12-24; edition `2024` unchanged).
- Required synchronized locations:
  - `Cargo.toml` (`[workspace.package] rust-version = "1.101.0"`)
  - `rust-toolchain.toml` (`[toolchain] channel = "1.101.0"`, `components = ["rustfmt", "clippy"]`)
  - `.github/workflows/ci.yml` (`1.101.0`)
  - `README.md` (`Requirements`), `CLAUDE.md`, and `docs/security-and-testing.md` (`CI`)
- Operator prerequisite (`[USER] AJ3-1`): host `rustup` toolchain `1.101.0` (`rustfmt`, `clippy`, `llvm-tools-preview`) and the `AgentCli` container image (providing Rust `1.101.0`, `cargo-deny`, and `rktb`, with `~/.config/orrery/agents/*.toml` updated to the rebuilt image tag) must be ready before `STEP 246` runs; untracked `docs/codebase-audit-report.md` (containing local host paths) must also be relocated or removed outside the repo before `STEP 249`.

### §2.2 Workspace Direct Dependencies (`Cargo.toml` `[workspace.dependencies]`)
All direct dependencies must declare their latest stable version (or newer compatible patch if published at execution time) and keep existing feature flags unchanged:
- `async-trait = "0.1.95"`
- `bollard = "0.22.0"`
- `clap = { version = "4.6.10", features = ["derive"] }`
- `crossterm = { version = "0.29.0", features = ["event-stream"] }`
- `dbus-secret-service-keyring-store = { version = "1.1.0", features = ["crypto-rust"] }`
- `dirs = "7.0.0"`
- `futures-util = "0.3.34"`
- `jiff = { version = "1.1.1", default-features = false, features = ["std", "serde"] }`
- `keyring-core = "1.0.1"`
- `linux-keyutils-keyring-store = "1.0.0"`
- `ratatui = { version = "0.30.2", features = ["unstable-rendered-line-info"] }`
- `reqwest = { version = "0.13.5", default-features = false, features = ["rustls", "json", "stream"] }`
- `rmcp = { version = "3.17.0", default-features = false, features = ["client", "transport-child-process", "transport-streamable-http-client-reqwest", "reqwest"] }`
- `ron = "0.12.3"`
- `rpassword = "7.5.5"`
- `secrecy = "0.10.3"`
- `serde = { version = "1.0.230", features = ["derive"] }` (replaces yanked `1.0.229`)
- `serde_json = "1.0.157"` (resolves `RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`, `RUSTSEC-2026-0659`)
- `sha2 = "0.11.3"`
- `tempfile = "3.27.0"`
- `thiserror = "2.0.26"`
- `tokio = { version = "1.55.1", features = ["sync", "macros", "rt", "rt-multi-thread", "process", "io-util", "time", "signal"] }`
- `tokio-util = "0.7.20"`
- `toml = "1.2.3"`
- `uuid = { version = "1.30.0", features = ["v4", "serde"] }`
- `zeroize = "1.9.2"`

### §2.3 Driver Compatibility & `deny.toml` Zero-Ignore Contract
- `crates/orrery-core/src/docker.rs`: adapt `BollardContainerBackend::start` (`docker.rs:1294-1311`) and `BollardContainerBackend::stop` (`docker.rs:1313-1320`) to `bollard 0.22.0`'s `StartContainerResult` / `StopContainerResult` return types while keeping `ContainerBackend` trait signatures (`Result<()>`), `Error::Docker` mapping, and `is_not_found` behavior unchanged.
- `crates/orrery-core/src/mcp.rs`: preserve all `RmcpTransport` and `McpTransport` signatures and behavior (`mcp.rs:634-907`) unchanged; modify only if required to compile cleanly against `rmcp 3.17.0`.
- `Cargo.lock`: updated solely via Cargo (`cargo update` / `cargo fetch`), never hand-edited. Must contain zero `chrono` packages (`! cargo tree -i chrono --locked`).
- `deny.toml`: remove the `RUSTSEC-2026-0543` ignore entry and comment so `[advisories].ignore = []`. Never add new advisory/yanked/license ignores without halting for explicit operator approval (`dependency-policy.md` §4).

## §3 GitHub Actions CI Contract (`.github/workflows/ci.yml`) (`FEAT-0007`)

- Triggers under `on:`:
  - `push:` (`branches: [main]`)
  - `pull_request:`
  - `schedule:` with `- cron: '0 6 * * 1'` (Monday 06:00 UTC weekly)
  - `workflow_dispatch:`
- Top-level `permissions: contents: read`, `env: CARGO_TERM_COLOR: always`, and `concurrency:` preserved.
- Jobs:
  1. `gates` (`if: github.event_name != 'schedule'`): installs Rust `1.101.0` (`rustfmt`, `clippy`, `llvm-tools-preview`), `cargo-deny`, `cargo-llvm-cov`, `libdbus-1-dev`, `pkg-config`, and runs all 7 gates unchanged:
     - `cargo fmt --all -- --check`
     - `cargo clippy --workspace --all-targets --locked -- -D warnings`
     - `cargo test --workspace --locked`
     - `cargo deny --locked check`
     - `cargo check -p orrery-core --all-targets --features live-backends --locked`
     - `cargo llvm-cov --workspace --locked --fail-under-lines 80`
     - `cargo build --release --workspace --locked`
  2. `security-audit` (`if: github.event_name == 'schedule' || github.event_name == 'workflow_dispatch'`): checks out the repo with the same pinned `actions/checkout` SHA (`3d3c42e5aac5ba805825da76410c181273ba90b1`), installs minimal Rust `1.101.0` and `cargo install --locked cargo-deny`, and runs `cargo deny --locked check` against the live RustSec advisory DB and crates.io index.

## §4 Documentation Architecture, Operational Clarity & Regression Test Contract (`FEAT-0007`, `TASK-0177`)

### §4.1 File Layout & Single-Scope Boundaries
- `README.md`: concise entry point containing:
  1. Functional overview (plain technical prose; no promotional language; color palette never a headline feature).
  2. `## Requirements` (Linux x86_64, Rust `1.101.0` or newer / edition `2024`, `libdbus-1-dev` + `pkg-config`, OS keychain, optional Docker / `llama.cpp`).
  3. `## Build` with explicit starting point (repository root), step transitions and expected end states, one execution unit per code block, separate validation step (`cargo test --workspace --locked` and `./target/release/orrery --version`), and explicit `$PATH` installation instructions (e.g., copying `target/release/orrery` to `~/.local/bin` and adding `~/.local/bin` to `$PATH`).
  4. `## Quickstart` with explicit starting point (a target project directory, `orrery` on `$PATH`), step-by-step transitions and expected end states, one execution unit per code block, and separate validation commands (`orrery workflow show`, `orrery status`, `orrery logs --tail 50`).
  5. `## Documentation` git-browsable relative-link navigation index pointing to:
     - [`docs/cli-and-config.md`](docs/cli-and-config.md)
     - [`docs/tui.md`](docs/tui.md)
     - [`docs/themes.md`](docs/themes.md)
     - [`docs/security-and-testing.md`](docs/security-and-testing.md)
- `docs/cli-and-config.md`: `.orrery/` and `~/.config/orrery/` layout, `AgentCli` `stream-json` decoding, `logs/raw/`, and optional `cargo_cache_dir` (`orrery agent add-cli --cargo-cache-dir <PATH>`, mounted read-write at `/orrery/cargo-cache` only when `workspace_mount = ReadWrite` with automatic canonicalized directory creation), hook & gate arguments (`orrery` object, embedded-secret rejection, BUG-0021 commit hook rule), defer policy and exit codes `3`/`4`, roles/protocol/skills, all 12 `orrery config set` keys (`validation_mode`, `max_step_retries`, `max_concurrent_agents`, `on_retries_exhausted`, `limits.max_tool_calls`, `limits.model_idle_timeout_secs`, `limits.mcp_call_timeout_secs`, `limits.live_stream_ring_capacity`, `limits.live_stream_max_file_bytes`, `limits.live_stream_max_files`, `limits.max_deferred_steps`, `theme`), `phase.toml` queue / step IDs / §9.20.5 `StepKind::User` continuation / `orrery mark` / `orrery reset`, phased-run `scripts/phased-step.sh amend <ID>`, and global profiles (`profile save`/`list`, `init --profile`).
- `docs/tui.md`: launching the TUI (`orrery`, `orrery <PATH>`), complete keybinding and mouse table, automatic reload & `F5` mid-run behavior, `Ingest` modal tabbing, `Settings` modal theme picker (`s` → `t`) and catalog browser/editor (`r`/`a`/`m`/`i`, OS keychain `(service, account)` secret references, preserving existing `cargo_cache_dir` on AgentCli edits), and merge-on-save config persistence.
- `docs/themes.md`: RON theme discovery (`~/.config/orrery/themes/<name>.ron`, `.orrery/themes/<name>.ron`, project overrides global, built-in `default` fallback, `65536`-byte cap, symlink containment), exact RON schema (`ThemeConfig`, `ThemePalette` RGB tuples, `ThemeChrome` `border_style` `Plain|Rounded|Double|Thick`, `compact_header` max 200 chars non-empty/non-control, `banner` 1–9 rows max 120 chars/row), CLI commands (`orrery theme list [--json]`, `orrery config set theme <name>`), TUI Settings picker (`s` → `t`), and a minimal valid RON example (zero banned stylistic theme labels).
- `docs/security-and-testing.md`: Security (OS keychain only, `SecretRedactor`, embedded secret pattern checks including `xox`, MCP gatekeeper & `write_tools`, `.orrery/` mask, §5.7.2 `AgentCli` guardrails & residual risks, and `cargo_cache_dir` path-validation and symlink-escape containment rules per §1.1–§1.2), CI gates (all 7 push/PR gates on Rust `1.101.0` + weekly Monday 06:00 UTC `schedule` & `workflow_dispatch` `cargo deny --locked check`), and Live-backend tests (explicit starting point, transitions, expected end states, one execution unit per code block, separate validation steps, and every live env var including `ORRERY_LIVE_CLOUD_KEYCHAIN_SERVICE`, `ORRERY_LIVE_CLOUD_KEYCHAIN_ACCOUNT`, `ORRERY_LIVE_MCP_HTTP_URL`, `ORRERY_LIVE_MCP_HTTP_KEYCHAIN_SERVICE`, and `ORRERY_LIVE_MCP_HTTP_KEYCHAIN_ACCOUNT`).
- Documentation hygiene invariant across all Markdown files: one execution unit per code block, relative paths over placeholders (unmistakable `<placeholder>` when unavoidable), zero real host paths/IPs/usernames/credentials (use reserved placeholders `example.com`, `192.0.2.0/24`, `testuser`), and zero `BANNED_TERMS`.

### §4.2 `docs_use_plain_technical_wording` Regression Test Contract (`crates/orrery-core/src/plan.rs`)
- Keep `find_banned_doc_term` banned-term list and identifier-boundary matching (`is_ascii_alphanumeric() || b == b'_'`).
- Word-boundary guard unit assertions (`TASK-0177`): assert `find_banned_doc_term` returns `None` on strings containing actual banned terms embedded inside larger words/identifiers covering leading, trailing, and both-side identifier boundaries — specifically asserting `"retrospective"`, `"my_retro"`, and `"my_phosphor_id"` — while still returning `Some(...)` for standalone matches (e.g., `"Enable Phosphor mode for the TUI."`, `"A World-Class workflow engine."`).
- Coverage expansion: scan `README.md`, `CLAUDE.md`, `ORRERY_TECHNICAL_SPECIFICATION.md`, `Orrery_Initial.md`, AND every `*.md` file in `<repo_root>/docs/` (resolved via `Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs")`, sorted deterministically, asserting that at least `cli-and-config.md`, `tui.md`, `themes.md`, and `security-and-testing.md` are discovered and scanned).

### §4.3 `CLAUDE.md` & `.rocket/` Synchronization
- `CLAUDE.md`: update workflow roles to current phased workflow (`Neon High` baseline for `project-plan`, `phase-plan`, blind `phase-review`, `phase-issue`; `Carbon` only for complex steps/escalations; `Hydrogen`/Orrery mechanical dispatcher; `Neon Medium` `/goal` → `Neon High` `/boost` coder), remove stale Claude `PreToolUse` / `.git/phased-unlock` / `Forbidden to Gemini` lines (clarify `ORRERY_TECHNICAL_SPECIFICATION.md`, `STEPPED_IMPLEMENTATION_PLAN.pre-2026-11-13.md`, and `Orrery_Initial.md` are forbidden to `neon-coder`, matching `**Forbidden paths:**`), note Nebulous `post_production` lifecycle (`neb --root`), `scripts/phased-step.sh amend <ID>`, `docs/` layout, and Rust `1.101.0` `--locked` gates.
- `.rocket/components/docs.toml`, `.rocket/components/docs.md`, `.rocket/project.toml`:
  - Replace the untracked `docs/codebase-audit-report.md` entry in `.rocket/components/docs.toml` `files` and `description` (and `.rocket/components/docs.md`) with the 4 tracked guides: `docs/cli-and-config.md`, `docs/tui.md`, `docs/themes.md`, and `docs/security-and-testing.md`.
  - Update `docs -> orrery_cli` and `docs -> orrery_tui` connection labels in `.rocket/project.toml` to reflect the categorized `docs/` guides.
  - Preserve `rocket-bench` invariants: `docs` remains top-level (no `parent_id` and no `kind = "contains"` edge), unique grid coordinates (`col = 2, row = 2`), valid `[[features]]`/`[[external_tasks]]`, zero `[ERROR]` from `rktb --path . audit --strict`, and zero `[WARN] HierarchyDrift`.

## §5 Cross-Step Invariants & Ownership Boundaries

- `STEP 244` owns `crates/orrery-core/src/config.rs` and `crates/orrery-core/src/llm.rs` (hardening `cargo_cache_dir` + core unit tests on the current `1.99.1` toolchain); must not alter `docker::mounts_for`'s public signature or touch manifests/CI/docs.
- `STEP 245` owns `crates/orrery-cli/src/commands.rs` and `crates/orrery-tui/src/app.rs` (`cargo_cache_dir` CLI/TUI unit tests on `1.99.1`); independent of `STEP 244` (`PRE_GATE: true`).
- `[USER] AJ3-1` gates the host/container Rust `1.101.0` upgrade (plus operator removal/relocation of untracked `docs/codebase-audit-report.md`) before `STEP 246`.
- `STEP 246` owns workspace manifests (`Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `deny.toml`) and minimal driver API adaptations (`docker.rs`, `mcp.rs`); must not edit CI or docs.
- `STEP 247` owns `.github/workflows/ci.yml` only; depends on `STEP 246` (`1.101.0` in `rust-toolchain.toml` and `Cargo.toml`).
- `STEP 248` owns `README.md` and the 4 new `docs/*.md` files only; depends on `STEP 244`, `STEP 246`, and `STEP 247` so docs accurately reflect hardened `cargo_cache_dir`, `1.101.0`, and weekly CI security audits.
- `STEP 249` owns `crates/orrery-core/src/plan.rs`, `CLAUDE.md`, and `.rocket/` doc metadata; depends on `STEP 248` (`docs/*.md` must exist for `docs_use_plain_technical_wording` and `.rocket/components/docs.toml`).
- Permanent invariants preserved across all steps: `acceptance_fixture_counts_plan_steps` (contiguous numeric IDs `244`–`249`), `tui_action_parity`, `--features live-backends` compilation, `cargo deny --locked check`, and `docs_use_plain_technical_wording`.

## §6 Nebulous Traceability

| Nebulous ID | Covered By Section(s) | Planned Step(s) / `[USER]` |
| :--- | :--- | :--- |
| `BUG-0098` | `§1.2`, `§1.3` | `STEP 244` |
| `BUG-0099` | `§1.1`, `§1.3` | `STEP 244` |
| `BUG-0100` | `§1.1`, `§1.3` | `STEP 244` |
| `TASK-0179` | `§1.3` | `STEP 244`, `STEP 245` |
| `FEAT-0007` | `§2`, `§3`, `§4.1`, `§4.2`, `§4.3` | `[USER] AJ3-1`, `STEP 246`, `STEP 247`, `STEP 248`, `STEP 249` |
| `TASK-0177` | `§4.2` | `STEP 249` |
