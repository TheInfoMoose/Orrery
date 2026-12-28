# Phase AJ3 review

**Range:** `3785c755e3b3b6c3c388168a480082609229ceac..working-tree` (code changes are uncommitted in the working tree on top of `HEAD` `3785c755e3b3b6c3c388168a480082609229ceac`; `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all pass: 90 + 3 + 516 + 177 = 786 tests passing, 0 failed).

## Independent pass

### Traced scope
- Read every diff hunk in full across all 9 modified Rust files:
  - `crates/orrery-core/src/config.rs`
  - `crates/orrery-core/src/docker.rs`
  - `crates/orrery-core/src/llm.rs`
  - `crates/orrery-core/src/engine.rs`
  - `crates/orrery-core/tests/live_docker.rs`
  - `crates/orrery-cli/src/args.rs`
  - `crates/orrery-cli/src/commands.rs`
  - `crates/orrery-tui/src/app.rs`
  - `crates/orrery-tui/src/widgets.rs`
- Traced `AgentBackend::AgentCli.cargo_cache_dir` through config serde/validation/secret checks, `ConfigStore::load_agents`/`save_agent`, `docker::mounts_for` and `docker::create_body`, `CliContainerDriver::run_turn`, CLI `add-cli`/`list`/`show`, and TUI `CatalogFormKind::Agent` edit/save and Settings summary rendering.
- Verified no real IPs, hostnames, emails, tokens, or personal paths were introduced in the code diffs (only synthetic `testuser`, `example.com`, and synthetic test token `sk-ABCDEFGH12345678`).

### Findings

1. **`crates/orrery-core/src/config.rs:1295-1348`, `crates/orrery-core/src/llm.rs:1362-1377`, `crates/orrery-core/src/docker.rs:768-774`** — `new defect`
   - **Trigger:** Configure an `AgentCli` `ReadWrite` agent with `cargo_cache_dir = "/tmp/my-cache"` where `/tmp/my-cache` (or an existing ancestor directory) is a symlink pointing to a forbidden host location such as `/etc`, `/root`, `/run`, or `/home/<user>/.ssh`.
   - **Effect:** `validate_cargo_cache_dir` checks only lexical `Path::components()`. At runtime, `CliContainerDriver::run_turn` calls `std::fs::create_dir_all(cache_dir)` (which follows symlinks) and `mounts_for` passes the raw, uncanonicalized `cache_dir` into `MountSpec::Bind { read_only: false }`, bind-mounting the forbidden symlink target read-write at `/orrery/cargo-cache`. Unlike `resolve_safe_within_dir` (`crates/orrery-core/src/config.rs:2117`), `cargo_cache_dir` is never canonicalized or re-validated against its resolved target before mounting.

2. **`crates/orrery-core/src/config.rs:1321-1346`** — `new defect`
   - **Trigger:** Set `cargo_cache_dir` to `/run` (or `/run/user/1000`), `/home`, `/home/<user>`, or `/tmp`.
   - **Effect:**
     - `/run` is missing from `FORBIDDEN_TOP_LEVEL` (`config.rs:1327-1329`), allowing read-write bind-mounting of `/run` (which contains `/run/docker.sock`, Podman sockets, and `/run/user/<uid>` keyring/dbus/agent sockets).
     - Blocking only components literally named `.ssh` or `.gnupg` (`config.rs:1338-1346`) does not block their parent directories `/home` or `/home/<user>`, so setting `cargo_cache_dir = "/home/<user>"` passes validation and exposes `.ssh`, `.gnupg`, `.config`, and shell startup files read-write inside `/orrery/cargo-cache`.
     - Exact `/tmp` (single component) is also accepted, exposing host runtime sockets under `/tmp`.

3. **`crates/orrery-core/src/config.rs:1295-1348`, `crates/orrery-core/src/docker.rs:1244-1261`** — `new defect`
   - **Trigger:** Set `cargo_cache_dir` to an absolute path containing `:` (e.g., `/tmp/cache:v1` or `/tmp/foo:/etc:rw`) or control characters (`\0`, `\n`).
   - **Effect:** `validate_cargo_cache_dir` accepts the path, `create_dir_all` creates it on the host, and `docker::create_body` (`docker.rs:1253-1258`) builds `HostConfig.Binds` using `format!("{host_str}:{container}")`. The embedded `:` splits the Docker bind specification into malformed host/container/option fields, breaking container creation or injecting bind options.

4. **`crates/orrery-core/src/llm.rs:1392-1409`** — `new defect`
   - **Trigger:** Run a `ReadWrite` `AgentCli` container with `cargo_cache_dir = Some(...)` using a Rust container image that does not hardcode `CARGO_TARGET_DIR` / `CARGO_HOME` pointing into `/orrery/cargo-cache`.
   - **Effect:** `CliContainerDriver::run_turn` mounts the host cache directory at `/orrery/cargo-cache` but does not inject `CARGO_TARGET_DIR` or `CARGO_HOME` into `ContainerSpec.env`. Any container image that does not pre-bake those environment variables ignores the mounted cache and writes build artifacts into `/workspace/target` or container-ephemeral storage.

5. **`crates/orrery-core/src/config.rs:1167-1234`, `crates/orrery-cli/src/commands.rs:134-150`** — `new defect`
   - **Trigger:** Configure `cargo_cache_dir = Some(...)` on an `AgentCli` agent with `workspace_mount = ReadOnly` or `WorkspaceMount::None` (e.g. `orrery agent add-cli --mount ro --cargo-cache-dir /tmp/cargo-cache ...`).
   - **Effect:** `AgentConfig::validate` accepts the configuration without error or warning, and `orrery agent list`/`show` prints `cargo_cache_dir=/tmp/cargo-cache`, even though `mounts_for` (`docker.rs:768`) and `CliContainerDriver::run_turn` (`llm.rs:1362`) silently ignore `cargo_cache_dir` unless `workspace_mount == WorkspaceMount::ReadWrite`.

6. **`crates/orrery-tui/src/app.rs:1956-1983`, `crates/orrery-tui/src/app.rs:2639-2663`, `crates/orrery-tui/src/widgets.rs:1213-1231`** — `new defect`
   - **Trigger:** Inspect or edit an `AgentCli` agent with `cargo_cache_dir = Some(...)` in the TUI.
   - **Effect:** `app.rs:2639-2662` preserves an existing `cargo_cache_dir` when saving an edit, but neither `CatalogFormKind::Agent` nor the Settings summary panel (`widgets.rs:1213-1231`) displays or edits `cargo_cache_dir`. Operators cannot inspect, configure, or clear `cargo_cache_dir` from the TUI (only via CLI or manual TOML edits).

7. **`crates/orrery-core/src/llm.rs:1362-1369`, `crates/orrery-tui/src/app.rs:2639-2663`, `crates/orrery-cli/src/commands.rs:134-150`, `crates/orrery-core/src/config.rs:7514-7591`** — `test defect`
   - **Trigger:** Regress `CliContainerDriver::run_turn` directory creation/mounting, TUI `existing_cargo_cache_dir` preservation, or CLI `add-cli`/`list`/`show` persistence and formatting of `cargo_cache_dir`.
   - **Effect:** The workspace test suite would still pass:
     - `llm.rs` has no unit test exercising `CliContainerDriver::run_turn` with `cargo_cache_dir: Some(...)` (neither `ReadWrite` creation/mount nor `ReadOnly`/`None` non-creation).
     - `app.rs` has no unit test proving that editing an `AgentCli` agent with `cargo_cache_dir: Some(...)` preserves it (existing test at `app.rs:5572` only uses `None`).
     - `commands.rs` has no unit test running `dispatch_agent` with `--cargo-cache-dir` and asserting saved TOML or `agent list`/`agent show` output (`format_agent_backend`); only `cli_equivalent` argv parsing (`commands.rs:4813`) includes `Some(...)`.
     - `config.rs:7514-7591` does not test empty `""` path rejection, colon rejection, `/run`, or `/home`/`/home/<user>`.

### Not checked
- Live Docker daemon integration tests (`crates/orrery-core/tests/live_docker.rs` — requires live Docker daemon and container image).
- External container image definitions (whether target `AgentCli` images pre-bake `CARGO_TARGET_DIR`/`CARGO_HOME` and directory permissions for `/orrery/cargo-cache`).
- `.orrery/roles/coder.toml`, `.orrery/roles/validator.toml`, `STEPPED_IMPLEMENTATION_PLAN.md`, `.phased/interfaces/phase-AJ3.md`, `docs/codebase-audit-report.md`, `.tracker/`, and git commit history (deferred to the post-seal Contract pass).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Phase & working-tree alignment (CRITICAL CONTRACT GAP)
- **Phase AJ3 has NOT been staged or executed.**
  - `HEAD` (`3785c75`) is `[TRACKER](plan) project-plan: add Phase AJ3 (weekly CI audits, RustSec/toolchain hygiene, docs restructuring)`.
  - `STEPPED_IMPLEMENTATION_PLAN.md` (+250 uncommitted lines) and untracked `.phased/interfaces/phase-AJ3.md` contain the **drafted, unstaged Phase AJ3 plan** (`[USER] AJ3-1`, `STEP 244`–`STEP 247`).
  - `.orrery/phase.toml` is still on `phase = "AJ2"` (`STEP 243`, `TASK-0178`), `.tracker/` has no Phase AJ3 step tasks imported, and **0 of 4 Phase AJ3 steps (`STEP 244`–`STEP 247`) have been implemented**. None of `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `deny.toml`, `.github/workflows/ci.yml`, `README.md`, `docs/{cli-and-config,tui,themes,security-and-testing}.md`, `crates/orrery-core/src/plan.rs`, `CLAUDE.md`, or `.rocket/` were modified.
  - Consequently, **`FEAT-0007` and `TASK-0177` remain unmet and must NOT be closed.**
- **Out-of-band uncommitted changes in the working tree:**
  1. **9 Rust files (`cargo_cache_dir` feature):** `crates/orrery-cli/src/{args,commands}.rs`, `crates/orrery-core/src/{config,docker,engine,llm}.rs`, `crates/orrery-core/tests/live_docker.rs`, `crates/orrery-tui/src/{app,widgets}.rs`. These implement `AgentBackend::AgentCli.cargo_cache_dir` (bind-mounting a host Cargo cache directory at `/orrery/cargo-cache` for `ReadWrite` containers), matching the global centralized build-cache policy (`rust-development.md` §4), **outside** any `STEP` block or `neb` item.
  2. **2 Orrery role manifests:** `.orrery/roles/coder.toml` and `.orrery/roles/validator.toml` add `"rocket-bench"` and `"nebulous"` to `skills`.
  3. **1 stale untracked audit report:** `docs/codebase-audit-report.md` (dated `2026-11-24`, Phase G/Z era; contains local path `/srv/devshare/Orrery` on line 4). Because `docs/` is not gitignored, leaving this file in `docs/` will also cause Phase AJ3 `STEP 247`'s `docs/*.md` wording test to scan it.
- **Amendments & deferrals:** None for Phase AJ3 (existing `.phased/deferred/{175,181,187,219}.md` are from earlier completed phases).

### Nebulous lifecycle stage check
- `neb --root /srv/devshare/Orrery stage --json` reports `active_phase = "pre_production"` (`258/281` completed items; `production = 0`, `post_production = 0`, `backlog = 5`).
- `v0.1.0` was already tagged at `e5f035e` (Phase AJ), and `STEPPED_IMPLEMENTATION_PLAN.md` declares `**Nebulous stage:** post_production (pending operator-approved transition from pre_production at Phase AJ3 staging; v0.1.0 tagged at e5f035e)`.
- The repository is **overdue** for the `pre_production -> post_production` transition (planned for Phase AJ3 staging). Note that 17 `pending` items currently sit in `pre_production` (including already-implemented `TASK-0087`, `TASK-0098`, `BUG-0038`, `BUG-0039` and low-priority parked items `BUG-0057..0083`, `TASK-0100..0139`, `BUG-0072`), plus 5 `pending` items in `backlog` (`BUG-0095`, `BUG-0096`, `BUG-0097`, `TASK-0176`, `TASK-0177`).

### Rocket Bench hierarchy check
- `.rocket/` was unchanged in the working tree.
- `rktb --path /srv/devshare/Orrery audit --strict` exited `0` (`No audit findings.` — zero `[ERROR]` and zero `[WARN] HierarchyDrift`).

### Origin assignment for Independent pass findings
- **Finding 1** (symlink escape bypassing `validate_cargo_cache_dir` before `create_dir_all` + rw mount) — **Origin:** `coder` (out-of-band `cargo_cache_dir` implementation).
- **Finding 2** (`validate_cargo_cache_dir` permits `/run`, `/home`, `/home/<user>`, `/tmp`) — **Origin:** `coder`.
- **Finding 3** (`validate_cargo_cache_dir` permits `:` / control chars, corrupting Docker `HostConfig.Binds`) — **Origin:** `coder`.
- **Finding 4** (`CliContainerDriver::run_turn` mounts `/orrery/cargo-cache` without injecting `CARGO_TARGET_DIR`/`CARGO_HOME`) — **Origin:** `plan` (per `rust-development.md` §4, Orrery's `...-cache1-mold1` container image bakes `CARGO_TARGET_DIR=/orrery/cargo-cache/target` and `CARGO_HOME=/orrery/cargo-cache/cargo-home`; not withdrawn because generic images without those baked env vars will still ignore `/orrery/cargo-cache`).
- **Finding 5** (`cargo_cache_dir` accepted and printed for `ReadOnly`/`None` agents while silently ignored at runtime) — **Origin:** `coder`.
- **Finding 6** (TUI preserves `cargo_cache_dir` on edit but does not display/edit/clear it) — **Origin:** `coder`.
- **Finding 7** (missing unit tests in `llm.rs`, `app.rs`, `commands.rs`, `config.rs` for `cargo_cache_dir`) — **Origin:** `coder`.
- **Finding 8 (Contract gap)** — Phase AJ3 (`STEP 244`–`STEP 247`) drafted in working tree but 0/4 steps staged or executed, while unrelated `cargo_cache_dir` code, `.orrery/roles/*.toml`, and stale `docs/codebase-audit-report.md` sit uncommitted. — **Origin:** `plan` (workflow sequencing).

## Finding Triage Cards (Pre-Filing — ZERO `neb` mutations executed)

Duplicates checked read-only via `neb list --status pending --json` (0 duplicates across all 22 pending items).

### Card 1 — Symlink escape bypasses `validate_cargo_cache_dir` before host `create_dir_all` and rw bind mount (High)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` — `crates/orrery-core/src/config.rs:1295-1348`, `crates/orrery-core/src/llm.rs:1362-1377`, `crates/orrery-core/src/docker.rs:768-774`
- **Impact:** Concrete runtime security boundary bypass — a symlink at or above `cargo_cache_dir` pointing to `/etc`, `/root`, `/run`, or `/home/<user>/.ssh` passes lexical validation, is traversed by `create_dir_all`, and is bind-mounted read-write at `/orrery/cargo-cache`.
- **Fix sketch:** Walk existing ancestors with `symlink_metadata`/canonicalize (or canonicalize after safe creation) and re-run `validate_cargo_cache_dir` on the canonical path before passing it to `mounts_for`, passing the canonical path to Docker. Blast radius: `crates/orrery-core/src/{config,docker,llm}.rs`.
- **Recommended disposition:** `[next-phase]` — security boundary regression on a read-write host bind mount; should be hardened before or immediately upon committing `cargo_cache_dir`.

### Card 2 — `validate_cargo_cache_dir` permits `/run`, `/home`, `/home/<user>`, and `/tmp` (High)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` — `crates/orrery-core/src/config.rs:1321-1346`
- **Impact:** Concrete runtime security gap — `/run` (containing `/run/docker.sock` and `/run/user/<uid>` sockets) is absent from `FORBIDDEN_TOP_LEVEL`, and allowing `/home`, `/home/<user>`, or bare `/tmp` exposes `.ssh`, `.gnupg`, `.config`, and host sockets read-write inside `/orrery/cargo-cache`, defeating the `.ssh`/`.gnupg` check.
- **Fix sketch:** Add `"run"` (and `"srv"`, `"mnt"`, `"media"` if desired) to `FORBIDDEN_TOP_LEVEL`, require `normal_components.len() >= 3` under `/home` (forbidding `/home` and `/home/<user>`), and require `normal_components.len() >= 2` under `/tmp`. Blast radius: `crates/orrery-core/src/config.rs`.
- **Recommended disposition:** `[next-phase]` — closes direct bypasses of the validator's own stated security boundary.

### Card 3 — `validate_cargo_cache_dir` allows `:` and control characters, breaking Docker `HostConfig.Binds` (Medium)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` — `crates/orrery-core/src/config.rs:1295-1348`, `crates/orrery-core/src/docker.rs:1244-1261`
- **Impact:** Concrete runtime failure / bind-spec injection — `docker::create_body` formats binds as `format!("{host_str}:{container}")`, so a colon or control character in `cargo_cache_dir` corrupts the Docker bind string.
- **Fix sketch:** Reject `:` and control characters (`c.is_control()`, `\0`) in `validate_cargo_cache_dir` (alongside existing `secret_env` character checks). Blast radius: `crates/orrery-core/src/config.rs`.
- **Recommended disposition:** `[next-phase]` — trivial validation hardening that bundles cleanly with Cards 1–2.

### Card 4 — Missing unit tests for `cargo_cache_dir` across `llm.rs`, `app.rs`, `commands.rs`, and `config.rs` (Medium)
- **Class:** `test defect`
- **Origin:** `coder`
- **Location:** `orrery_core` / `orrery_tui` / `orrery_cli` — `crates/orrery-core/src/llm.rs:1362-1369`, `crates/orrery-tui/src/app.rs:2639-2663`, `crates/orrery-cli/src/commands.rs:134-150`, `crates/orrery-core/src/config.rs:7514-7591`
- **Impact:** Regression risk — breaking host `create_dir_all` in `CliContainerDriver::run_turn`, TUI `existing_cargo_cache_dir` preservation, CLI `add-cli`/`list`/`show` persistence/rendering, or negative validation cases would not fail `cargo test --workspace`.
- **Fix sketch:** Add targeted unit tests in `llm.rs` (mock backend checking dir creation + mount), `app.rs` (edit `AgentCli` with `Some(cache_dir)` preserves it), `commands.rs` (`add-cli --cargo-cache-dir` + `list`/`show`), and `config.rs` (empty, `:`, `/run`, `/home/<user>`, symlink escape). Blast radius: those 4 test modules.
- **Recommended disposition:** `[next-phase]` — covers all newly added `cargo_cache_dir` code paths.

### Card 5 — `cargo_cache_dir` accepted and displayed for `ReadOnly`/`None` `AgentCli` agents but silently ignored at runtime (Low)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` / `orrery_cli` — `crates/orrery-core/src/config.rs:1167-1234`, `crates/orrery-cli/src/commands.rs:134-150`
- **Impact:** Concrete UX confusion — `orrery agent add-cli --mount ro --cargo-cache-dir /tmp/c` succeeds and `agent list`/`show` displays `cargo_cache_dir=/tmp/c`, while `mounts_for` and `CliContainerDriver::run_turn` silently skip it.
- **Fix sketch:** Either reject `cargo_cache_dir: Some(_)` when `workspace_mount != WorkspaceMount::ReadWrite` in `AgentConfig::validate`, or emit a warning/note in CLI `add-cli`/`show`. Blast radius: `crates/orrery-core/src/config.rs` (and/or `crates/orrery-cli/src/commands.rs`).
- **Recommended disposition:** `[backlog]` — non-regression UX polish; silent no-op on non-`ReadWrite` agents does not break safety.

### Card 6 — TUI preserves `cargo_cache_dir` on edit but does not display, set, or clear it (Low)
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_tui` — `crates/orrery-tui/src/app.rs:1956-1983, 2639-2663`, `crates/orrery-tui/src/widgets.rs:1213-1231`
- **Impact:** Concrete UX limitation — operators cannot inspect, configure, or clear `cargo_cache_dir` from the TUI Settings summary or Agent form (CLI/TOML only).
- **Fix sketch:** Add optional `cargo_cache_dir` field to `CatalogFormKind::Agent` (with `80×24` modal layout test) and display it in `widgets.rs:1220` when set. Blast radius: `crates/orrery-tui/src/{app,widgets}.rs`.
- **Recommended disposition:** `[backlog]` — existing TUI edit preservation avoids data loss; full TUI editing can wait without blocking Phase AJ3.

### Card 7 — `CliContainerDriver::run_turn` does not inject `CARGO_TARGET_DIR`/`CARGO_HOME` env vars for `/orrery/cargo-cache` (Low)
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `orrery_core` — `crates/orrery-core/src/llm.rs:1392-1409`
- **Impact:** Generic Rust container images that do not bake `CARGO_TARGET_DIR`/`CARGO_HOME` pointing into `/orrery/cargo-cache` will ignore the bind mount; Orrery's own `...-cache1-mold1` images already bake those vars (`rust-development.md` §4).
- **Fix sketch:** Conditionally inject `CARGO_TARGET_DIR=/orrery/cargo-cache/target` and `CARGO_HOME=/orrery/cargo-cache/cargo-home` when `workspace_mount == ReadWrite && cargo_cache_dir.is_some()` (only if compatible with all target images). Blast radius: `crates/orrery-core/src/llm.rs`.
- **Recommended disposition:** `[drop]` — intentional per `rust-development.md` §4 image contract (override to `[backlog]` if generic Rust images should work out of the box).

### Card 8 — Phase AJ3 drafted in working tree but 0/4 steps staged or executed (Contract Gap)
- **Class:** `contract gap`
- **Origin:** `plan`
- **Location:** `STEPPED_IMPLEMENTATION_PLAN.md`, `.phased/interfaces/phase-AJ3.md`, `.orrery/phase.toml`, `docs/codebase-audit-report.md`
- **Impact:** Phase AJ3 (`STEP 244`–`STEP 247`, `FEAT-0007`, `TASK-0177`) has not been staged into `.tracker/`/`.orrery/phase.toml` or executed; meanwhile uncommitted `cargo_cache_dir` code, `.orrery/roles/*.toml`, and stale `docs/codebase-audit-report.md` (with local path `/srv/devshare/Orrery` on line 4) share the working tree.
- **Fix sketch:** Do not mark Phase AJ3 complete. Decide whether to commit the passing `cargo_cache_dir` + `.orrery/roles/*.toml` changes separately (and remove/relocate `docs/codebase-audit-report.md` before `STEP 247`), then stage and execute Phase AJ3 via `phase-plan` -> Orrery.
- **Recommended disposition:** `[drop]` from `neb` filing (workflow state decision — handled directly via Gate 2 below rather than a new bug item).

## Handoff
- **Verdict:** Phase AJ3 (`STEP 244`–`STEP 247`) NOT EXECUTED (drafted/unstaged only; `FEAT-0007` and `TASK-0177` remain open). Out-of-band `cargo_cache_dir` + `.orrery/roles/*.toml` committed at `ee67f50` (786/786 tests passing, `rktb audit --strict` clean) with 4 hardening/test items filed.
- **Active Nebulous stage:** `pre_production` (transition `pre_production -> post_production` deferred to Phase AJ3 `phase-plan` staging; `v0.1.0` tagged at `e5f035e`).
- **Filed `next-phase` items (`pre_production`, status `pending`):**
  - `BUG-0098` (high, `orrery_core`): Prevent symlink escape in `cargo_cache_dir` validation and mount.
  - `BUG-0099` (high, `orrery_core`): Reject `/run`, `/home`, `/home/<user>`, and bare `/tmp` in `validate_cargo_cache_dir`.
  - `BUG-0100` (medium, `orrery_core`): Reject colons and control characters in `validate_cargo_cache_dir`.
  - `TASK-0179` (medium, `orrery_core`): Add unit tests for `cargo_cache_dir` across `llm.rs`, `app.rs`, `commands.rs`, and `config.rs`.
- **Filed `backlog` items (`backlog`, status `pending`):**
  - `BUG-0101` (low, `orrery_core`): Warn or reject `cargo_cache_dir` on `ReadOnly`/`None` `AgentCli` configs.
  - `TASK-0180` (low, `orrery_tui`): Display and edit `cargo_cache_dir` in TUI Agent form and Settings summary.
- **Deferred steps to re-split:** None.
- **Next `phase-plan` decisions / actions:**
  - Fold `BUG-0098`, `BUG-0099`, `BUG-0100`, and `TASK-0179` into Phase AJ3 (or a pre-AJ3 hardening step) while finalizing and staging the uncommitted Phase AJ3 draft (`STEPPED_IMPLEMENTATION_PLAN.md` + `.phased/interfaces/phase-AJ3.md`).
  - Execute the `pre_production -> post_production` stage transition (and carryover `neb move` decisions) during Phase AJ3 `phase-plan` staging.
  - Move or remove stale untracked `docs/codebase-audit-report.md` (contains `/srv/devshare/Orrery` on line 4) before `STEP 247` runs `docs_use_plain_technical_wording` across `docs/*.md`.
