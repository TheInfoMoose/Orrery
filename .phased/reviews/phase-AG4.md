# Phase AG4 review

Range: `c141c9cca9813937e3e728666270fa431c9b2b49..0a2523ac81dd48b760eaaf7bcb04732a5fa4160e`

## Independent pass

### What was traced
- Full diff of every changed code file in range: `crates/orrery-core/src/checkpoint.rs`, `crates/orrery-core/src/engine.rs`, `crates/orrery-core/src/plan.rs`.
- All writers and readers of `allow_recovery_retry`, `reset_last_stage_run`, `pending_notes`, `awaiting_reason`, `operator_decision`, `StepRunState`, `defer_step`, `enter_awaiting_operator`, `await_operator_decision`, `apply_operator_decision`, `complete_step_pass`, and `handle_cancel` across `crates/`.
- All 6 direct `defer_step` call sites plus `enter_awaiting_operator`, `run_with_deferrals` / `run` `RunFinished` emission paths, and `HookFailure::Defer` config validation.
- New and modified unit/integration tests across all three files; verified `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all pass.
- Sensitive data scan across all changed hunks (none found).

### Findings

1. **`crates/orrery-core/src/engine.rs:931-938` (with `:993-1069`, `:1356-1366`) — `old bug`**
   - **Trigger:** With `max_step_retries = 0`, an operator approves/rejects a halt (`HaltOrEscalation` or `StepPassHook`), setting `state.retry_count = 0` and `state.allow_recovery_retry = true`. On the next round, the orchestrator dispatches a `DispatchKind::Retry` stage turn, line 932 increments `state.retry_count` to `1` *before* `on_step_retry` (`:999`) and `run_stage_turn` (`:1033`), and either (a) cancellation arrives during `on_step_retry` or `run_stage_turn` (`handle_cancel` persists `retry_count = 1` and `allow_recovery_retry = true`), or (b) the stage emits a first `StageTurnOutcome::ProtocolViolation` (`record_violation` persists `retry_count = 1` and `allow_recovery_retry = true` without halting). The same premature increment also burns a retry when `max_step_retries >= 1`.
   - **Effect:** On the resumed run (or next round after a single stage protocol violation), the recovery retry dispatch increments `state.retry_count` to `2`, which exceeds `max_retries` (`0.max(1) == 1`) and immediately re-halts with `max step retries (0) exhausted` even though the recovery stage turn never committed and `allow_recovery_retry` is still `true`. (Test `max_step_retries_zero_recovers_after_operator_decision_and_rehalts_on_second_retry` only tests cancellation during the orchestrator turn, before line 932.)

2. **`crates/orrery-core/src/engine.rs:1492-1493` (vs `:599`) — `old bug`**
   - **Trigger:** A gate check fails on `StepPassed`, setting `step_state.stage_ran_since_gate_failure = false` (`:1176`, `:1216`), and the step subsequently enters `await_operator_decision` (e.g., via two protocol violations or escalation) with `wait_for_operator = true`. The operator sends `Approve` (or `Reject`), and the orchestrator re-emits `StepPassed` and hits a gate failure again.
   - **Effect:** `await_operator_decision` synchronizes `step_state.notes` and `step_state.last_stage_run` (`:1492-1493`) with stop-and-resume (`:592-600`), but leaves `step_state.stage_ran_since_gate_failure` as `false`, whereas stop-and-resume initializes it to `true` (`:599`). Live mode therefore immediately records a protocol violation (`StepPassed again without new work after a failed gate`) where stop-and-resume records a normal gate failure note.

### Not checked
- UI layout (no `orrery-tui` or `orrery-cli` files changed in range).
- Live end-to-end execution against real external MCP servers, CLI agent subprocesses, or cloud LLM backends.
- Crash-consistency under ungraceful `SIGKILL` mid-hook (only graceful `CancellationToken` paths were traced).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step verification
- **STEP 224 (`TASK-0157`, advances `TASK-0156`) — PASS:** `crates/orrery-core/src/plan.rs` only. `acceptance_fixture_counts_plan_steps` enforces `>= 223`, contiguous `1..=plan.steps.len()`, matching IDs, non-empty bodies, Step 6 title prefix, `"1"`/`"110"` membership, and `step_by_id` resolvability for all `completed_ids`. `static_fixture_counts_exact_plan_steps` verifies exact count (`3`), fenced decoy exclusion, and `completed_ids == {"1"}`.
- **STEP 225 (`TASK-0158`, advances `BUG-0078`, `BUG-0079`) — PASS:** `crates/orrery-core/src/checkpoint.rs` and `crates/orrery-core/src/engine.rs` only. Added `WorkflowCheckpoint::allow_recovery_retry` (serde default + skip false, cleared in `new`, active `mark_passed`, `reset_from`), synced `step_state.notes` and `step_state.last_stage_run` in `enter_awaiting_operator`/`await_operator_decision`, and wired one-shot `allow_recovery_retry` on `HaltOrEscalation` `Approve`/`Reject` and `StepPassHook` `Reject` with `max_step_retries.max(usize::from(state.allow_recovery_retry))` and all required clear points and tests.
- **STEP 226 (`TASK-0159`, advances `BUG-0080`, `BUG-0081`) — PASS:** `crates/orrery-core/src/engine.rs` only. Preserved `state.awaiting_reason` across `OperatorDecision::Defer` until `defer_step` commits or halts; set `StepStatus::InProgress` before `HookEvent::StepPass` and split `handle_cancel` so `StepPass` cancel runs `on_halt` while already-`AwaitingOperator` cancel does not; refactored `defer_step` to take `wait_for_operator`, return `Result<AwaitResolution>`, update all call sites, and iteratively route `StepDefer` `Halt` through `await_operator_decision` with `on_halt` and `wait_for_operator` support. All required tests present.
- **Gates:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, and `cargo check -p orrery-core --all-targets --features live-backends --locked` all exited `0`.
- **Deviations / Deferrals / Amendments:** None (0 deferred steps, 0 amendments, 0 unrequested changes, 0 validator misses).

### Independent finding origins & filed items
- **Finding 1 (`engine.rs:931-938`) — origin: `pre-existing` -> filed `BUG-0082` (`low`, `orrery_core`, `pending`).** Premature `state.retry_count += 1` before `on_step_retry`/`run_stage_turn` commit predated AG4 and interacts with `allow_recovery_retry` on mid-stage cancel or single stage protocol violation.
- **Finding 2 (`engine.rs:1492-1493` vs `:599`) — origin: `pre-existing` -> filed `BUG-0083` (`low`, `orrery_core`, `pending`).** Sibling live-vs-resume `StepRunState` desync (`stage_ran_since_gate_failure`) in `await_operator_decision`.

### `Advances:` items ready to close on approval
- `TASK-0156`, `BUG-0078`, `BUG-0079`, `BUG-0080`, `BUG-0081` (all contracts and tests verified).

## Handoff

- **Verdict:** PASS — all 3 Phase AG4 steps (`STEP 224`–`226`) meet contract, scope lock, and locked workspace/live-backends gates with 0 regressions and 0 deferrals.
- **Closed on user approval (`Advances:`):** `TASK-0156`, `BUG-0078`, `BUG-0079`, `BUG-0080`, `BUG-0081`.
- **New pending items filed:**
  - `low`: `BUG-0082` (`orrery_core`) — `state.retry_count += 1` before `on_step_retry`/`run_stage_turn` commit burns a retry (and defeats persisted `allow_recovery_retry`) on mid-stage cancel or single stage protocol violation.
  - `low`: `BUG-0083` (`orrery_core`) — `await_operator_decision` omits `step_state.stage_ran_since_gate_failure = true`, diverging live `wait_for_operator = true` from stop-and-resume.
- **Deferred steps to re-split:** None.
- **Decisions for user:**
  - Reply `approved` to close `TASK-0156`, `BUG-0078`, `BUG-0079`, `BUG-0080`, `BUG-0081` and commit `.phased/reviews/phase-AG4.md` + `.tracker/`.
  - `BUG-0082` and `BUG-0083` are low-severity pre-existing follow-ups; safe to defer behind Phase AH or fold into a future core polish phase.
