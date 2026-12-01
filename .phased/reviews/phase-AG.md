# Phase AG review

Range: `722e526..d08e460`

## Independent pass

### Findings

1. **`crates/orrery-cli/src/commands.rs:1324-1350`** (`old bug`)
   - **Trigger:** Running `orrery approve`, `orrery reject`, or `orrery defer` (`dispatch_operator_decision`) after the plan file has been edited (steps inserted, removed, or renumbered) or when the plan file is missing.
   - **Effect:** Unlike `dispatch_reset` (`commands.rs:1372-1394`), `dispatch_mark` (`commands.rs:1396-1418`), and TUI offline `apply_operator_decision` (`crates/orrery-tui/src/bridge.rs:437-458`), `dispatch_operator_decision` does not load the project/plan or call `state.reconcile(&plan)?`. It validates and persists `operator_decision` against a stale `current_step_index` and prints the stale step ID.

2. **`crates/orrery-core/src/engine.rs:429-439`** (`old bug`)
   - **Trigger:** `WorkflowEngine::run` completes when `self.ctx.resources.shutdown().await` returns `Err` and `self.ctx.stream.emit(...)` also fails.
   - **Effect:** Line 432 propagates the `emit` error via `?`, skipping `self.ctx.gatekeeper.shutdown().await` on line 434. The newly added `WorkflowEngine::shutdown` (`engine.rs:408-420`) correctly uses `let _ =` so both subsystems always shut down, but `run()` duplicates the sequence instead of calling `self.shutdown().await`.

3. **`crates/orrery-cli/src/args.rs:26-40`** (`new defect`)
   - **Trigger:** Invoking `orrery --project . /tmp/b` or `orrery --project . init /tmp/b` with an explicit `--project .` flag alongside a positional `PATH`.
   - **Effect:** `Cli::validate()` checks `self.project != Path::new(".")` instead of whether `--project` was explicitly supplied, so it silently accepts the conflicting flags and ignores `--project .`.

4. **`crates/orrery-tui/src/bridge.rs:1018-1033`** (`new defect`)
   - **Trigger:** An external edit modifies `roles/`, `agents/`, `mcp/`, `phase.toml`, or the plan file while a run is active, and before the 500ms disk poll fires, the user attempts a blocked config edit (`SetMode`, `SetCycles`, `IngestPlan`, etc.).
   - **Effect:** `controller.handle()` restores only `project.toml` and returns `Ok(())` with `EDIT_BLOCKED_WHILE_RUNNING`, after which `run_event_loop` updates `stamp = disk_stamp(...)` on line 1032. That masks the pending external changes to the non-`project.toml` files until another external write occurs.

5. **`crates/orrery-core/src/security.rs:350-360`** (`test defect`)
   - **Trigger:** Running `secret_value_new_accepts_over_allocated_string`.
   - **Effect:** The test verifies that `SecretValue::new` accepts an over-allocated `String` and exposes/redacts the value, but cannot verify that the original `String` buffer was zeroized; it would still pass if `raw.zeroize()` were removed.

### What was checked
- Read every diff hunk in full across all 11 changed Rust files (`orrery-core`: `engine.rs`, `plan.rs`, `security.rs`; `orrery-tui`: `app.rs`, `bridge.rs`, `layout.rs`, `widgets.rs`; `orrery-cli`: `args.rs`, `commands.rs`, `main.rs`, `tests/cli_smoke.rs`).
- Verified `TOP_MENU_SPEC` column budget at 80 columns (`78` inner cells exact fit) and `wrap_stream_text` / `split_by_display_width` wide-Unicode and narrow-width termination.
- Checked `commands.rs` production code for remaining `{:?}` / `:?}` Rust Debug formatting (none found).
- Checked all changed diffs for sensitive data (none found; all URLs, tokens, and user names are synthetic placeholders).
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` — all passed.

### What was not checked
- Interactive terminal rendering (live PTY, mouse capture toggles, actual SIGTERM/SIGINT delivery to the binary).
- OS keyring integration (`LazySecretStore::os_keyring()`).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step verification (Steps 209–214)
All 6 steps (`TASK-0140`..`TASK-0145`) completed with zero deferrals and zero amendments. All `Contract & Behavior`, `Must still work`, and `Tests` requirements are met.

Minor plan-prose vs. real-code adjustments made cleanly by the coder (no defect):
- **STEP 211:** `apply_task_result_exits_awaiting_operator_on_interrupted` asserts `RunStatus::Idle` (plan prose wrote `RunStatus::Interrupted`, which does not exist in `RunStatus`).
- **STEP 212:** `AgentCmd::AddCloud --temperature` uses `f64` matching `AgentBackend::CloudApi` (plan prose wrote `<f32>`).
- **STEP 213:** `format_role_kind` and `format_stream_event_kind` match the real enum variants (`Orchestrator`/`Implementer`/`Validator`; `Output`/`Reasoning`/etc.) and `logs_follow_streams_appended_lines_until_stopped` asserts exit `130` (matching `follow_logs_until`), where plan prose had outdated placeholder names/`Ok(0)`.

### Independent findings — origin & tracking
1. `crates/orrery-cli/src/commands.rs:1324-1350` (`dispatch_operator_decision` skips plan reconcile) — Origin: `pre-existing` (missed in STEP 212 plan). Filed as **`BUG-0071`** (medium, `orrery_cli`).
2. `crates/orrery-core/src/engine.rs:429-439` (`WorkflowEngine::run` `?` on `stream.emit` can skip `gatekeeper.shutdown()`) — Origin: `pre-existing`. Already tracked by pending **`BUG-0060`** (`orrery_core`); no duplicate filed.
3. `crates/orrery-cli/src/args.rs:26-40` (explicit `--project .` + positional `PATH` accepted) — Origin: `plan` (STEP 212 specified "non-default `--project <PATH>`"). Filed as **`BUG-0072`** (low, `orrery_cli`).
4. `crates/orrery-tui/src/bridge.rs:1018-1033` (`stamp` refreshed on blocked edit while running) — Origin: `coder` (STEP 211 specified refreshing `stamp` only after a successful disk save). Filed as **`BUG-0073`** (low, `orrery_tui`).
5. `crates/orrery-core/src/security.rs:350-360` (`secret_value_new_accepts_over_allocated_string` cannot observe freed-buffer zeroization) — Origin: `plan` (safe-Rust test contract specified verbatim in STEP 214); no tracker item filed.

### Advances items ready to close
- `BUG-0053`, `BUG-0062`, `BUG-0063`, `BUG-0064` (`orrery_tui`)
- `BUG-0054`, `BUG-0065`, `BUG-0067`, `TASK-0006` (`orrery_cli`)

## Handoff

- **Verdict:** PASS (0 regressions, 0 deferrals, 0 amendments; 3 minor follow-ups filed).
- **New pending items:**
  - Medium: `BUG-0071` (`orrery_cli`: reconcile checkpoint against plan in `dispatch_operator_decision`).
  - Low: `BUG-0072` (`orrery_cli`: reject explicit `--project .` with positional `PATH`), `BUG-0073` (`orrery_tui`: don't refresh `disk_stamp` when edit is blocked while running).
- **Already tracked:** `BUG-0060` (`orrery_core`: `WorkflowEngine::run` shutdown `?` skipping MCP shutdown).
- **Deferred steps to re-split:** none.
- **Ready to close on approval:** `BUG-0053`, `BUG-0054`, `BUG-0062`, `BUG-0063`, `BUG-0064`, `BUG-0065`, `BUG-0067`, `TASK-0006`.
- **Decisions for user:** Confirm closing the 8 `Advances:` items above.
