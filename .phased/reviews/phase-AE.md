# Phase AE review

Range: `651566b0ed4fc966de5f5b3b14aef5836c9ba401..8f88380af581dbe802b4785e0a6e34b8506af63c`

## Independent pass

### Findings

1. **`crates/orrery-cli/src/commands.rs:989-991`** (`new defect`)
   - **Trigger:** `orrery run` or `orrery resume` connects one or more MCP servers during `build_engine` and `build_engine` emits at least one startup notice (e.g., an unused MCP server notice or an unreadable keychain entry notice), while stdout fails on write (e.g., `BrokenPipe` such as `orrery run | head -n 0`).
   - **Effect:** `write_stdout_line(ctx, &format_stream_event(&ev))?;` at line 990 returns `Err` before `engine.run()` is invoked. Because `WorkflowEngine` only calls `self.ctx.gatekeeper.shutdown().await` inside `engine.run()`, every MCP transport connected during `build_engine` is dropped without `shutdown()`, leaking MCP child processes. The broken-pipe cleanup guard only covers the `select!` loop (lines 1010 and 1018), not the pre-loop `recent_stream` flush.

2. **`crates/orrery-core/src/engine.rs:2522-2550`** (`old bug`)
   - **Trigger:** `build_engine` connects one or more MCP servers in the loop at line 2524, then a later server fails to connect or a subsequent validation check fails (e.g., `role.allowed_mcp_tools` referencing an unknown server at line 2545).
   - **Effect:** Sibling of finding 1: already-connected MCP transports registered in `gatekeeper` are dropped without `gatekeeper.shutdown().await`, leaking their child processes on startup error.

3. **`crates/orrery-cli/src/main.rs:86-89`** (`old bug`)
   - **Trigger:** Any CLI command other than `run`/`resume` (for example, `orrery mcp add-http` or `orrery mcp tools`) returns `Err(err)` whose formatted error text contains a secret token (`Bearer ...`, `sk-...`, `AIza...`, `ghp_...`, `xox...`).
   - **Effect:** Sibling of `dispatch_run`'s pre-engine error redaction: `main.rs:87` writes `render_error(&err)` directly to `ctx.err` without passing it through `SecretRedactor`, leaking pattern-matched secrets to stderr.

### What was traced and checked

- Read every diff hunk in full across all 6 changed code files (`crates/orrery-cli/src/commands.rs`, `crates/orrery-cli/src/main.rs`, `crates/orrery-core/src/engine.rs`, `crates/orrery-core/src/plan.rs`, `crates/orrery-core/src/security.rs`, `crates/orrery-tui/src/bridge.rs`).
- Traced `LazySecretStore` locking, caching, failure retry, and `keyring_backend()` callers (`dispatch_secret` calls `set` before `keyring_backend()`, so the keyutils note still fires).
- Verified all `OsKeyringStore`, `Backends::real`, and `ConfigStore::new` call sites across `crates/`.
- Verified `RmcpConnector` behavior with an unpopulated `stream: OnceLock::new()` when used from `orrery mcp add-*`/`tools`, and verified `transport.shutdown().await` runs even when `list_tools()` errors.
- Verified `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all exit 0.
- Checked all added code and tests for sensitive data (none found; redaction test tokens are synthetic).

### What was not checked

- Live OS `SIGTERM` / `SIGINT` signal delivery against a running `orrery` binary (unit tests use an injected shutdown future).
- Live OS keyring initialization (`OsKeyringStore::new()`) on a headless environment without D-Bus/Secret Service.
- Live Docker / container backend connection in `Backends::real_with_config_home` (unit test stops at `load_inference()`).
- UI layout rendering (no UI layout or widget files changed in this phase).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification

- **STEP 199 (`TASK-0128`, closed):** `crates/orrery-core/src/plan.rs` updated `198 -> 202` and `1..=198 -> 1..=202`. All `Contract & Behavior`, `Must still work`, and `Tests` requirements met.
- **STEP 200 (`TASK-0129`, closed, advances `BUG-0048`):** Added `LazySecretStore`, `Backends::real_with_config_home`, `run_tui_with_config_home` / `build_tui_controller`, and all 3 named unit tests (`lazy_secret_store_defers_init_and_caches_store`, `backends_real_with_config_home_uses_custom_config_home`, `build_tui_controller_propagates_config_home`). All contract requirements met.
- **STEP 201 (`TASK-0130`, closed, advances `BUG-0048`):** Replaced eager `OsKeyringStore::new()` in `main.rs` with shared `LazySecretStore::os_keyring()`, added `MakeMcpConnectorFn` and decoupled `dispatch_mcp` with `transport.shutdown().await`, propagated `CliContext.config_home` to `run_tui_with_config_home` and `make_backends`, and added all 3 named tests. All contract requirements met.
- **STEP 202 (`TASK-0131`, closed, advances `BUG-0049`):** Added `wait_for_shutdown_signal()`, `follow_logs_until`, `select!` loop stdout write-error cancel/await/abort cleanup, `write_redacted_pre_engine_error` for `dispatch_run`, and all 3 named tests. All contract requirements met.
- **Unrequested changes / validator deviations:** None.
- **Deferrals / Amendments:** None in Phase AE.

### Origin assignment for independent findings

1. **`crates/orrery-cli/src/commands.rs:989-991`** (`new defect`) — **Origin: `plan`** (`BUG-0065`). STEP 202's contract scoped stdout write-error cleanup to the active `select!` loop and post-spawn paths, omitting the pre-loop `recent_stream` flush (which runs after `build_engine` has connected MCP servers, and `WorkflowEngine` has no public pre-`run` shutdown method).
2. **`crates/orrery-core/src/engine.rs:2522-2550`** (`old bug`) — **Origin: `pre-existing`** (`BUG-0066`). Outside Phase AE's scope.
3. **`crates/orrery-cli/src/main.rs:86-89`** (`old bug`) — **Origin: `pre-existing`** (`BUG-0067`). Outside Phase AE's scope (STEP 202 targeted `dispatch_run` pre-engine errors only).

### `Advances:` items ready to close

- **`BUG-0048`** — All requirements satisfied by STEP 200 and STEP 201.
- **`BUG-0049`** — All original audit requirements (`SIGTERM` in `dispatch_run` and `logs --follow`, active `run_fut` + `signal_task.abort()` cleanup on stdout write error, pre-engine `dispatch_run` error redaction) satisfied by STEP 202; the pre-loop `recent_stream` MCP shutdown gap is split out into `BUG-0065`.

## Handoff

- **Verdict:** PASS with follow-ups (all 4 Phase AE steps met their contracts and gates; 0 regressions; 1 medium plan-scoped edge case + 2 low pre-existing siblings filed).
- **New pending items by priority:**
  - `BUG-0065` (medium, `orrery_cli`): Shut down connected MCP transports if `dispatch_run` fails writing `recent_stream` notices (`commands.rs:989-991`).
  - `BUG-0066` (low, `orrery_core`): Shut down already-connected MCP transports when `build_engine` fails mid-setup (`engine.rs:2522-2550`).
  - `BUG-0067` (low, `orrery_cli`): Redact secret patterns in `main.rs` fallback error output for non-run CLI commands (`main.rs:86-89`).
- **Deferred steps to re-split:** None.
- **Decisions for user:**
  - Approve closing `BUG-0048` and `BUG-0049` (fully satisfied against their step contracts; remaining `recent_stream` edge case tracked in `BUG-0065`).
