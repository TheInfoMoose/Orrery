# Phase AD review

Range: `a7de539..d85c9e8`

## Independent pass

### Findings

1. **`crates/orrery-tui/src/bridge.rs:456-466` (`new defect`) — Blocked config edits while task is running do not roll back `app.config`**
   - **Trigger:** An engine run emits `EngineEvent::RunFinished(...)` and `drain_channels` transitions `app.status` to `Passed`/`Idle` (`app.is_running() == false`), while the spawned engine task is still tearing down (`self.has_running_task() == true`), and the user triggers any config edit (`SetMode`, `SetCycles`, `SetStageCount`, `SetStageRole`, `AssignAgent`, `UnassignAgent`, or `IngestPlan`).
   - **Effect:** `app.handle_key_event` mutates `app.config` in memory before emitting `AppAction`. `EngineController::handle` sees `self.has_running_task() == true`, sets `app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into())`, and returns `Ok(())` without restoring `app.config` from disk (unlike `save_merged`'s error path). Because `project.toml` on disk is unchanged, `disk_stamp` does not change and the UI continues showing the unpersisted config until `F5` or restart.

2. **`crates/orrery-tui/src/bridge.rs:777-838` (`test defect`) — `controller_blocks_edits_while_running` does not exercise the in-memory mutation path**
   - **Trigger:** Running `controller_blocks_edits_while_running`.
   - **Effect:** The test calls `controller.handle(&AppAction::SetMode(ExecutionMode::Loop), &mut app)` directly without mutating `app.config.execution_mode` first (unlike `App::handle_key_event`) and never asserts `app.config.execution_mode == ExecutionMode::Run`, so Finding 1 passes undetected.

3. **`crates/orrery-tui/src/bridge.rs:428-443` (`new defect`) — Offline operator decision discards reload error and skips plan reconciliation when plan fails to load**
   - **Trigger:** A checkpoint is `AwaitingOperator` offline (`!has_running_task()`), the plan file on disk is deleted or unparseable (or `project.toml` fails to load), and the operator triggers Approve / Reject / Defer.
   - **Effect:** `reload_app_from_disk(&self.store, app)` sets `app.plan = None` (or leaves a stale `app.plan` if `project.toml` failed to load) and returns an error message that is discarded (`let _ = ...`). Because reconciliation is guarded by `if let Some(ref plan) = app.plan`, `cp.reconcile(plan)` is skipped (or runs against a stale plan), `cp.operator_decision = Some(decision)` is saved to disk, and `self.start_run(app)` fails during `build_engine` with the checkpoint already mutated.

4. **`crates/orrery-tui/src/bridge.rs:178-186` (`new defect`) — `apply_task_result` ignores `Ok(Ok(outcome))` when `app.status == RunStatus::AwaitingOperator`**
   - **Trigger:** Engine is in `RunStatus::AwaitingOperator`, the broadcast channel lags and drops `EngineEvent::RunFinished(RunOutcome::Interrupted)` on stop/shutdown, and the engine task exits returning `Ok(Ok(RunOutcome::Interrupted))`.
   - **Effect:** `apply_task_result` only applies `RunFinished(outcome)` when `app.status == RunStatus::Running`, leaving `app.status == RunStatus::AwaitingOperator` and `app.awaiting_operator == true` after the task has exited.

### What was traced
- All four changed code files (`crates/orrery-core/src/plan.rs`, `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs`, `crates/orrery-tui/src/widgets.rs`) in full.
- `app.rs`: `block_edit_while_running` coverage across direct keys, top-menu keys, stage-canvas keys, and mouse clicks; `set_step_status` / `run_passed` deduplication and `RunOutcome::Completed` reconciliation.
- `bridge.rs`: `drain_channels` / `poll_finished` redraw flags, `apply_task_result`, `start_run` `build_engine` cancellation and `recent_stream` startup notice replay (confirmed `LiveStreamHub::recent` reads only the fresh in-memory ring), `save_merged` and `IngestPlan` rollback, `clamp_stage_selection` on disk reload, `wait_for_next_event` and `SIGTERM` shutdown loop.
- `widgets.rs`: `sanitize` / `skip_csi` control/escape stripping across all render sites, `Modal::Ingest` wrapping and focus-following scroll at 80×24 for both short and long inputs, `Settings` modal `step_defer` hook display.
- Checked all diffs for sensitive data (none found).

### What was not checked
- Live interactive terminal rendering, actual `SIGTERM` delivery in a TTY, and non-Unix signal builds (`#[cfg(not(unix))]`).
- Full workspace test execution outside `orrery-tui`.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step compliance (STEPS 192–198)
- **STEP 192 (`TASK-0120`):** Met. `acceptance_fixture_counts_plan_steps` updated `191 -> 198`.
- **STEP 193 (`TASK-0121`, `BUG-0028`, `BUG-0029`):** Met. `step_defer` added to Settings `Hooks:`, `Modal::Ingest` wraps and scrolls to focused field.
- **STEP 194 (`TASK-0122`, `BUG-0042`, `BUG-0043`):** Met (restaged once). Unconditional `needs_redraw = true` removed, `drain_channels`/`poll_finished` return redraw bool, `reload_app_from_disk` clamps stage/slot indices.
- **STEP 195 (`TASK-0123`, `BUG-0044`):** Met (restaged once). `SIGTERM` handler and testable `wait_for_next_event` added to `run_tui`.
- **STEP 196 (`TASK-0124`, `BUG-0045`):** Met. ANSI/VT and C0/C1 sanitization applied across all rendered TUI strings while preserving `\n` in `LiveStream`.
- **STEP 197 (`TASK-0125`, `BUG-0046`):** Met (restaged once). `recent_stream`, `Ok(Ok(outcome))` fallback, `run_passed` dedup/reconciliation, and cancellable `build_engine` with `render_error` all implemented.
- **STEP 198 (`TASK-0126`, `BUG-0047`):** Met (restaged twice, including after `TASK-0127` clarified `reconcile` error behavior). Edit blocking while running, offline reconcile, and failed-save rollback implemented per spec.

### Unmet items, unrequested changes, deferrals, amendments
- **Unmet contract items:** None.
- **Unrequested changes:** None.
- **Deferrals:** None remaining active (STEPS 194, 195, 197, 198 were restaged and closed).
- **Amendments:** None.

### Finding origins
- **Finding 1** (`bridge.rs:456-466`, blocked edit leaves `app.config` mutated) -> **`plan`** (STEP 198 Contract #1 instructed not to read disk or mutate `app.config` on block, missing the `RunFinished` race). Filed as `BUG-0062`.
- **Finding 2** (`bridge.rs:777-838`, `controller_blocks_edits_while_running` test gap) -> **`plan`** (STEP 198 test spec omitted pre-mutation and `app.config` rollback assertion). Tracked under `BUG-0062`.
- **Finding 3** (`bridge.rs:428-443`, offline operator decision skips reconcile when reload/plan fails) -> **`plan`** (STEP 198 Contract #2 specified `reload_app_from_disk` + `if let Some(ref plan) = app.plan` without handling reload/plan load failure). Filed as `BUG-0063`.
- **Finding 4** (`bridge.rs:178-186`, `apply_task_result` ignores `Ok(Ok(outcome))` while `AwaitingOperator`) -> **`plan`** (STEP 197 Contract #3 specified `app.status == RunStatus::Running`). Filed as `BUG-0064`.

### Tracker items ready to close
- `BUG-0028`, `BUG-0029`, `BUG-0042`, `BUG-0043`, `BUG-0044`, `BUG-0045`, `BUG-0046`, `BUG-0047` (all `Advances:` bugs for Phase AD).
- `TASK-0127` (STEP 198 spec-gap clarification, resolved in `c5a333f` and STEP 198 completion).

## Handoff

- **Verdict:** PASS with follow-up edge-case bugs (all 7 Phase AD steps met contract; 0 regressions; 3 new follow-up bugs filed from plan-level edge cases).
- **New pending items by priority:**
  - **Medium:** `BUG-0062` (roll back `app.config` when `EngineController::handle` blocks an edit while task is running + tighten test), `BUG-0063` (fail offline `apply_operator_decision` instead of skipping reconcile when plan fails to load).
  - **Low:** `BUG-0064` (apply `RunFinished` fallback in `apply_task_result` when `app.status == RunStatus::AwaitingOperator`).
- **Deferred steps to re-split:** None.
- **Decisions for user:** Confirm closing `BUG-0028`, `BUG-0029`, `BUG-0042`, `BUG-0043`, `BUG-0044`, `BUG-0045`, `BUG-0046`, `BUG-0047`, and `TASK-0127`.
