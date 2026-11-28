# Phase AB review

Range: `8388c01e04f956c0b239fb51ecaa3c026af64c69..9323f5bbee05c6a528ae8fcbb66f513cc16f7267`

## Independent pass

Changed code files reviewed in full:
- `crates/orrery-cli/src/commands.rs`
- `crates/orrery-core/src/checkpoint.rs`
- `crates/orrery-core/src/engine.rs`
- `crates/orrery-core/src/llm.rs`
- `crates/orrery-core/src/plan.rs`

Verification run: `cargo test --workspace` (649 tests passed, 0 failed).

### Findings

1. **`crates/orrery-core/src/engine.rs:795-799`** (`new defect`) — `pending_notes` and `reset_last_stage_run` are cleared before the round finishes.
   - **Trigger:** After a `PassCheck` rejection (`reset_last_stage_run = true`, `pending_notes` populated) or a gate failure / protocol violation (`pending_notes` populated), round `R` starts and `run_orchestrator_turn` returns `Ok(Dispatch)`. Lines 795–799 immediately clear `state.pending_notes` and `state.reset_last_stage_run` and persist the checkpoint. If the run is then cancelled or crashes during `run_stage_turn`, `HookEvent::StepRetry`, or `run_gates` in round `R`, resume deletes round `R`'s reports (`delete_reports_for_id(&step.id, state.round)` at line 656) and reconstructs history from rounds `1..R-1`.
   - **Effect:** On resume, round `R` re-runs without the operator rejection / gate failure / violation note, and `reconstruct_step_history` restores `last_stage_run` from round `R-1` (e.g. `Some(1)` instead of `None`), causing stage 1 dispatch to be classified as `DispatchKind::Retry` and double-counting `retry_count` (potentially exhausting `max_step_retries` prematurely).
   - **Sibling:** When `run_orchestrator_turn` returns `Err(Error::Report { .. })` (line 802), `step_state.notes` was already drained into `turn_notes` at line 785 while `state.pending_notes` was not cleared, so an interrupt+resume replays both the prior note and the new violation note whereas a non-interrupted run sees only the new violation note.

2. **`crates/orrery-core/src/engine.rs:1272-1278`** (`new defect`) — `handle_cancel` preserving `StepStatus::Passed` silently drops an interrupted or failed `on_step_pass` hook.
   - **Trigger:** `complete_step_pass` writes `state.step_statuses[step_idx] = StepStatus::Passed` (line 1596) before running `HookEvent::StepPass` (line 1607) and, when that hook returns `HookOutcome::Halt`, before `enter_awaiting_operator` runs `run_halt_hook` (line 1406) and switches status to `AwaitingOperator` (line 1410). If cancellation arrives while `on_step_pass` is running or while `on_halt` is running after `on_step_pass` failed, `handle_cancel` sees `StepStatus::Passed`, sets `state.phase = EnginePhase::Idle`, and saves state.
   - **Effect:** On the next `orrery run`, the step is already `Passed` with `phase = Idle`, so the interrupted or failed `on_step_pass` hook (e.g., `git:commit`) is skipped permanently and the workflow advances to the next step.

3. **`crates/orrery-core/src/engine.rs:656, 705, 1896, 2074, 2165` & `crates/orrery-core/src/checkpoint.rs:715-720`** (`regression`) — No fallback to legacy positional `step_NNN/` report directories when resuming an in-flight checkpoint.
   - **Trigger:** Resuming an `InProgress` or `AwaitingOperator` checkpoint written before the `step_id_<id>/` directory migration, whose reports still reside under `.orrery/checkpoints/step_001/`.
   - **Effect:** `load_reports_for_id` only reads `step_id_<id>/` and returns empty on `NotFound`. Resuming an `AwaitingOperator` `PassCheck` step in `GateAndOperator` mode gets `last_is_step_passed = false`, misclassifying `context` as `HaltOrEscalation` (so operator `Approve` restarts the orchestrator loop instead of passing the step), and resuming an `InProgress` step drops all prior stage history.

4. **`crates/orrery-core/src/engine.rs:2226-2250, 2264-2273`** (`new defect`) — Parallel stage turn error priority drops fatal errors behind `Error::Report`, and persisted partial reports skew `reconstruct_step_history` on resume.
   - **Trigger A:** In a parallel stage turn, an earlier agent returns `Err(Error::Report { .. })` and a later agent returns a non-report fatal error (e.g., `Error::Io`, `Error::Mcp`, `Error::Driver`). Because `if turn_error.is_none()` retains only the first error, the fatal error is dropped and `run_stage_turn` returns `Ok(StageTurnOutcome::ProtocolViolation(..))` instead of `Err(...)`.
   - **Trigger B:** When one parallel agent fails with `Error::Report` and another succeeds, the `Ok` report is persisted for round `R` while `run_stage_turn` returns `ProtocolViolation` (leaving in-memory `step_state.history` and `last_stage_run` unchanged). If round `R+1` is later interrupted and resumed, `reconstruct_step_history` reads round `R`'s partial report and sets `last_stage_run = Some(stage_index)`, turning a subsequent dispatch of that stage into `DispatchKind::Retry` instead of `Forward`.

### Not checked
- Live Docker/container execution, real OS keychain integration, and real MCP server connections (covered only by mock unit tests).
- TUI rendering/layout (no TUI files changed in this range).
- Sensitive data scan outside the 5 changed code files.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step compliance (STEPS 182–187)
- **STEP 182 (`TASK-0109`):** Met (`plan.rs` step count updated `181` -> `187`).
- **STEP 183 (`TASK-0110`; advances `BUG-0050`, `TASK-0108`, supersedes `TASK-0107`):** Met (`build_engine` active-role and `on_stage` keychain scoping, `gate_tools`/`hooks` unknown MCP server validation, `logs_tail_shows_redacted_lines` updated).
- **STEP 184 (`TASK-0111`; advances `BUG-0034`):** Met (`EnginePhase::Done` persisted, sole/trailing `StepKind::User` returns `Completed { steps_passed: 0 }`, all-deferred `Loop` returns `Deferred` with single `RunFinished`).
- **STEP 185 (`TASK-0112`; advances `BUG-0035`):** Met contract verbatim, but contract itself introduces Finding #2.
- **STEP 186 (`TASK-0113`; advances `BUG-0036`):** Met contract verbatim, but contract itself introduces Finding #1 (primary).
- **STEP 187 (`TASK-0114`; advances `BUG-0051`, resolves `TASK-0115`):** Deferred once for L2 scope lapse (`TASK-0115`, missing `crates/orrery-core/src/llm.rs` in `ALLOWED_FILES`), restaged cleanly, and met restaged contract verbatim; contract introduces Findings #3 and #4.

### Amendments & deferrals
- **Amendments:** None.
- **Deferrals:** STEP 187 deferred once (`.phased/deferred/187.md`) and completed after restaging; no unresolved deferrals remain.

### Finding origins
- **Finding 1 (`BUG-0055`):** `plan` (primary: STEP 186 explicitly specified clearing `pending_notes`/`reset_last_stage_run` right after `run_orchestrator_turn` succeeds) / `coder` (sibling: `Err(Error::Report)` divergence between `step_state.notes` and `state.pending_notes`).
- **Finding 2 (`BUG-0056`):** `plan` (STEP 185 explicitly specified keeping `StepStatus::Passed` and setting `EnginePhase::Idle` on cancel during `StepPass`/`on_halt` hooks).
- **Finding 3 (`BUG-0057`):** `plan` (STEP 187 explicitly forbade positional fallback to isolate phases without specifying a pre-migration upgrade path).
- **Finding 4 (`BUG-0058`):** `plan` (STEP 187 explicitly specified first-error-wins `if turn_error.is_none()` and persisting partial `Ok` reports without adjusting `reconstruct_step_history`).

### Items ready to close (pending user approval)
- `BUG-0050`, `TASK-0108`, `TASK-0107` (STEP 183)
- `BUG-0034` (STEP 184)
- `BUG-0035` (STEP 185 — original regression fixed; follow-up tracked in `BUG-0056`)
- `BUG-0036` (STEP 186 — original gaps fixed; follow-up tracked in `BUG-0055`)
- `BUG-0051`, `TASK-0115` (STEP 187 — original gaps fixed; follow-ups tracked in `BUG-0057`, `BUG-0058`)

## Handoff

**Verdict:** Pass with follow-ups — all 6 Phase AB steps (STEPS 182–187) met their contracts and passed `cargo test --workspace` (649 tests), with 4 follow-up engine/checkpoint defects filed from the blind pass (all originating in step contract specs).

**Filed items by priority (all `pending`, scope `orrery_core`):**
- **Medium:** `BUG-0055` — defer clearing `pending_notes` / `reset_last_stage_run` until round commits (avoid losing rejection/gate notes and double-counting retries on mid-stage interrupt).
- **Medium:** `BUG-0056` — preserve failed/interrupted `on_step_pass` hook state on cancel instead of marking `Passed` + `Idle` and skipping the hook on next run.
- **Medium:** `BUG-0058` — prioritize fatal non-`Report` errors over `Error::Report` in `run_stage_turn` and prevent partial parallel reports from skewing `reconstruct_step_history` on resume.
- **Low:** `BUG-0057` — decide/handle legacy `step_NNN/` report dir migration for in-flight pre-Phase-AB checkpoints (or explicitly document as non-goal).

**Deferred steps to re-split:** None (STEP 187 was restaged and completed).

**User decisions needed:**
1. Confirm closing `BUG-0050`, `TASK-0108`, `TASK-0107`, `BUG-0034`, `BUG-0035`, `BUG-0036`, `BUG-0051`, `TASK-0115`.
2. Decide whether `BUG-0057` (legacy `step_NNN/` mid-step upgrade migration) is wanted or should be closed as won't-fix.
