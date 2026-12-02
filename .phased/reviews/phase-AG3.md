# Phase AG3 review

Range: `e23198a77863c0ddc7e42236a885e6a948657a08..4e79ef5af063ddb86d2eb59b946d65b4ee8b4b14`

Changed code files reviewed in full:
- `crates/orrery-core/src/engine.rs`
- `crates/orrery-core/src/plan.rs`
- `crates/orrery-core/src/stream_log.rs`

## Independent pass

1. **`crates/orrery-core/src/engine.rs:1443` (`:1455`) — `new defect`**
   - **Trigger:** In `ValidationMode::GateAndOperator` with `wait_for_operator = true` (TUI or `orrery run --wait`), a step completes an `Implementer` stage (`step_state.history` non-empty, `step_state.last_stage_run = Some(1)`), enters `PassCheck`, receives `OperatorDecision::Reject` (`engine.rs:1593-1594` sets `step_state.last_stage_run = None` and `state.reset_last_stage_run = true`), and on the next round halts before any stage commits (e.g., `ReportStatus::Escalate`, two consecutive protocol violations, or `StepRetry` hook `Halt`), entering `enter_awaiting_operator` and then receiving `OperatorDecision::Approve` or `Reject` on `HaltOrEscalation`.
   - **Effect:** `enter_awaiting_operator` resets `state.reset_last_stage_run = false` on disk without restoring `step_state.last_stage_run = step_state.history.last().map(|r| r.stage_index)` in memory. Live continuation (`wait_for_operator = true`) keeps `step_state.last_stage_run == None` and classifies the next Stage 1 dispatch as `DispatchKind::Forward` (skipping `state.retry_count += 1` and `HookEvent::StepRetry`), whereas checkpoint resume (`wait_for_operator = false` or after cancellation) reconstructs `last_stage_run == Some(1)` with `reset_last_stage_run == false` and classifies the same dispatch as `DispatchKind::Retry`.

2. **`crates/orrery-core/src/engine.rs:913-958` (`:1604-1627`) — `old bug`**
   - **Trigger:** With `max_step_retries = 0`, after an `Implementer` stage has completed (`last_stage_run = Some(_)`), the step halts at `AwaitingContext::HaltOrEscalation` (e.g., `"max step retries (0) exhausted"`, `Escalate`, or protocol violations) or `AwaitingContext::StepPassHook`, and the operator submits `OperatorDecision::Approve` (`HaltOrEscalation`) or `OperatorDecision::Reject` (`HaltOrEscalation` / `StepPassHook`) to permit recovery.
   - **Effect:** `apply_operator_decision` resets `state.retry_count = 0` (`engine.rs:1605,1618`) but leaves `last_stage_run = Some(_)` (`reset_last_stage_run = false`). On the next `Implementer` dispatch, `check_dispatch` returns `DispatchKind::Retry`, `state.retry_count` increments to `1 > 0` (`engine.rs:914-915`), and the engine immediately re-halts with `"max step retries (0) exhausted"` without invoking the `Implementer`, trapping the step in an unrecoverable halt loop unless deferred or force-marked.

3. **`crates/orrery-core/src/engine.rs:601-637` (`:1291-1300`, `:1484-1489`, `:1566-1571`) — `old bug`**
   - **Trigger:** While an `Agent` step is in `StepStatus::AwaitingOperator` (such as `PassCheck` or `StepPassHook`) with `hooks.on_step_defer` configured, the operator submits `OperatorDecision::Defer`, and cancellation (`cancel.cancelled()`) fires while `HookEvent::StepDefer` is running inside `defer_step`.
   - **Effect:** `apply_operator_decision` clears `state.operator_decision = None` and `state.awaiting_reason = None` (`engine.rs:1566-1567`) before `defer_step` awaits `HookEvent::StepDefer`. `handle_cancel` (`engine.rs:1291-1300`) sees `StepStatus::AwaitingOperator` and persists `awaiting_reason = None`. On resume (`engine.rs:601-611`), `PassCheck` and `StepPassHook` silently degrade to `AwaitingContext::HaltOrEscalation`: a subsequent `Approve` re-runs the orchestrator instead of passing the step, a subsequent `Reject` resets `retry_count = 0` instead of applying `PassCheck` rejection semantics, and re-entry with `operator_decision == None` (`engine.rs:637`) overwrites `awaiting_reason` with `"awaiting operator"`.

4. **`crates/orrery-core/src/engine.rs:1291-1300` (`:1502-1527`) — `old bug`**
   - **Trigger:** Two sibling `AwaitingOperator` transitions bypass `enter_awaiting_operator`: (a) cancellation during `run_hook(state, step, HookEvent::StepPass)` (`engine.rs:1641,1645`), where `handle_cancel` matches `STEP_PASS_HOOK_AWAITING_REASON` and returns before `run_halt_hook` (`engine.rs:1292-1299`) while subsequent resume passes `AwaitEntry::Reenter` (`engine.rs:649`); and (b) `HookEvent::StepDefer` returning `HookOutcome::Halt` in `defer_step` (`engine.rs:1502-1527`).
   - **Effect:** `hooks.on_halt` never executes on either halt transition, and `HookEvent::StepDefer` `Halt` ignores `wait_for_operator = true`, emitting `RunFinished(AwaitingOperator)` and exiting a live TUI / `--wait` run instead of awaiting `operator_rx`.

5. **`crates/orrery-core/src/plan.rs:528-541` — `test defect`**
   - **Trigger:** Staging a new phase in `STEPPED_IMPLEMENTATION_PLAN.md` adds `### STEP <N>` blocks before a code step updates `plan.rs`.
   - **Effect:** `acceptance_fixture_counts_plan_steps` embeds the live repository `STEPPED_IMPLEMENTATION_PLAN.md` via `include_str!` and hardcodes exact step count `223` (`plan.rs:534,536`), breaking `cargo test --workspace` at every phase's staging commit (`e23198a` had 223 steps in the plan vs `219` in `plan.rs`).

### Traced with no defects found
- `LogFollower::drain_current_file` and `LogFollower::poll` (`crates/orrery-core/src/stream_log.rs:575-694`): staging reads into local `buf`/`staged` buffers before mutating `self.partial`, `self.offset`, `self.ino`, and `self.file` prevents duplicate lines across mid-rotation and active-open `io::Error` recoveries; `SeekFrom::Start(self.offset)` protects `drain_current_file` cursor alignment.
- `WorkflowEngine::reconstruct_step_history` (`crates/orrery-core/src/engine.rs:1941-2025`): `load_reports_for_id` sorts numerically by `(round, stage_index, agent_id)`, so `stage_index == 0` `Dispatch` allocations populate `dispatched_agents` before non-zero stage records, preserving completed subset-allocated `Implementer` turns while keeping full `stage_cfg.agent_ids` completeness checks for `RoleKind::Validator` fanout.
- `AwaitEntry` (`Fresh` vs `Reenter`) across all 9 `enter_awaiting_operator` call sites (`crates/orrery-core/src/engine.rs:649,779,951,980,1054,1201,1351,1397,1652`): runs `on_halt` on fresh `Agent` halts (including `StepPass` hook `Halt` after `PassCheck`/`StepPassHook` approval) and suppresses duplicate `on_halt` on `operator_decision == None` re-entry.
- Sensitive data scan across `e23198a..4e79ef5` diffs and workspace static gates (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` — all green).

### Not checked
- Real Docker daemon container/compose lifecycles, OS keyring backends (D-Bus Secret Service / Linux keyutils), live HTTP/SSE LLM endpoints, and external child-process/HTTP MCP servers.
- Kernel-level mid-`read_to_end` `EIO` after partial byte reads on regular files in `LogFollower` (cannot be fault-injected via `std::fs::File` on local `TempDir`).
- TUI layout and rendering (`crates/orrery-tui/` had no changes in `e23198a..4e79ef5`).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step contract compliance (`STEP 220`–`STEP 223`)
- **`STEP 220` (`TASK-0152`, `crates/orrery-core/src/plan.rs`):** All `Contract & Behavior`, `Must still work`, and `Tests` items met (`acceptance_fixture_counts_plan_steps` updated to `223` and `1..=223`). No unrequested changes.
- **`STEP 221` (`TASK-0153`, advances `BUG-0074`, `crates/orrery-core/src/engine.rs`):** All `Contract & Behavior`, `Must still work`, and `Tests` items met (`reconstruct_step_history` tracks per-round `Dispatch` allocations for non-`Validator` stages while retaining `stage_cfg.agent_ids` for `RoleKind::Validator`; both required regression tests added and passing). No unrequested changes.
- **`STEP 222` (`TASK-0154`, advances `BUG-0075` and `BUG-0076`, `crates/orrery-core/src/engine.rs`):** All `Contract & Behavior`, `Must still work`, and `Tests` items met (`AwaitEntry::Fresh` vs `AwaitEntry::Reenter` wired across all 9 `enter_awaiting_operator` call sites; `state.pending_notes.clear()` and `state.reset_last_stage_run = false` executed before the pre-`run_halt_hook` save in `enter_awaiting_operator` and before `HookEvent::StepPass` in `complete_step_pass`; both required regression tests added and passing). No unrequested changes.
- **`STEP 223` (`TASK-0155`, advances `BUG-0077`, `crates/orrery-core/src/stream_log.rs`):** All `Contract & Behavior`, `Must still work`, and `Tests` items met (`drain_current_file`, intermediate rotated reads, and active-file `read_to_end` stage into local buffers before mutating `self.partial` and cursor/inode state; regression test added and passing). No unrequested changes.
- **Validator deviations / unrequested changes:** None.
- **Deferrals:** None in Phase AG3 (`.phased/deferred/{175,181,187,219}.md` predate Phase AG3).
- **Amendments:** None (`.phased/amendments/` absent/empty).
- **Phase-end gates verified:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny --offline --locked check`, `cargo check -p orrery-core --all-targets --features live-backends --locked`, and `cargo build --release --workspace --locked` all exit `0`.

### Independent finding origins (no findings withdrawn)
1. **Finding 1 (`engine.rs:1443,1455` — `enter_awaiting_operator` clears `state.reset_last_stage_run = false` without restoring `step_state.last_stage_run` in memory):** Origin: **`plan` / `pre-existing`**. At `e23198a` (`engine.rs:1438`), `enter_awaiting_operator` already cleared `state.reset_last_stage_run = false` after `run_halt_hook` without restoring `step_state.last_stage_run`, and `STEP 222`'s contract (`STEPPED_IMPLEMENTATION_PLAN.md:12873`) specified clearing `state.reset_last_stage_run = false` before `run_halt_hook` without updating `step_state.last_stage_run`. Filed as `BUG-0078` (`pending`, `medium`).
2. **Finding 2 (`engine.rs:913-958,1604-1627` — `max_step_retries = 0` deadlocks on `HaltOrEscalation` `Approve`/`Reject` and `StepPassHook` `Reject`):** Origin: **`pre-existing`**. Filed as `BUG-0079` (`pending`, `medium`).
3. **Finding 3 (`engine.rs:601-637,1291-1300,1484-1489,1566-1571` — cancel during `HookEvent::StepDefer` after `OperatorDecision::Defer` wipes `awaiting_reason = None` and misclassifies `PassCheck`/`StepPassHook`):** Origin: **`pre-existing`**. Filed as `BUG-0080` (`pending`, `medium`).
4. **Finding 4 (`engine.rs:1291-1300,1502-1527` — cancel during `HookEvent::StepPass` and `HookEvent::StepDefer` `Halt` skip `on_halt`, and `StepDefer` `Halt` ignores `wait_for_operator = true`):** Origin: **`pre-existing`**. Filed as `BUG-0081` (`pending`, `low`).
5. **Finding 5 (`plan.rs:528-541` — hardcoded step count in `acceptance_fixture_counts_plan_steps` breaks `cargo test` at `phase-plan` staging commits):** Origin: **`plan`** (`STEPPED_IMPLEMENTATION_PLAN.md:15,21` and spec §3.1/§3.2 Step 6 invariant; kept per review rules). Filed as `TASK-0156` (`pending`, `low`) for user/Phase AJ disposition.

## Handoff

- **Verdict:** PASS with follow-up items (`STEP 220`–`STEP 223` met all contracts; 0 regressions, 0 deferrals, 0 amendments).
- **Advances ready to close:** `BUG-0074`, `BUG-0075`, `BUG-0076`, `BUG-0077`.
- **New pending items by priority:**
  - **Medium:**
    - `BUG-0078` (`orrery_core`): `enter_awaiting_operator` clears `state.reset_last_stage_run` without syncing `step_state.last_stage_run` in memory (`wait_for_operator = true` vs resume mismatch).
    - `BUG-0079` (`orrery_core`): `max_step_retries = 0` deadlocks on `HaltOrEscalation` `Approve`/`Reject` and `StepPassHook` `Reject` (`last_stage_run` not reset).
    - `BUG-0080` (`orrery_core`): cancel during `HookEvent::StepDefer` after `OperatorDecision::Defer` persists `awaiting_reason = None`, misclassifying `PassCheck`/`StepPassHook` as `HaltOrEscalation`.
  - **Low:**
    - `BUG-0081` (`orrery_core`): cancel during `HookEvent::StepPass` and `HookEvent::StepDefer` `Halt` skip `hooks.on_halt`, and `StepDefer` `Halt` ignores `wait_for_operator = true`.
    - `TASK-0156` (`orrery_core`): hardcoded step count in `acceptance_fixture_counts_plan_steps` breaks `cargo test` at `phase-plan` staging commits.
- **Deferred steps to re-split:** none in Phase AG3.
- **Decisions for the user:**
  1. Schedule `BUG-0078`–`BUG-0081` in a short follow-up phase (`AG4`) before Phase AH, or batch with remaining pending `orrery_core` items?
  2. Keep Step 6's hardcoded count in `acceptance_fixture_counts_plan_steps` by design (close `TASK-0156`), or revisit in Phase AJ spec reconciliation?
