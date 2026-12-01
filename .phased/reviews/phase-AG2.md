# Phase AG2 review

Range: `9f15e1003f1ce241d40249784659a04f1ab2b8c1..9b9600789b84c70c59d6e22a970e2759193aa262`

## Independent pass

### Findings

1. **`crates/orrery-core/src/engine.rs:1933-1979` (`reconstruct_step_history`)** — `regression`
   - **Trigger:** A multi-agent non-Validator stage (e.g., Implementer with `agent_ids = ["imp-1", "imp-2"]`) is dispatched with a valid subset allocation (e.g., only `["imp-1"]` — permitted by `validate_stage_allocations` and executed as-is by `run_stage_turn` at line 2205), completes, and the step is later interrupted/halted and resumed.
   - **Effect:** `is_complete_stage_turn` requires every agent in `stage_cfg.agent_ids` to have a report in the `(round, stage_index)` group, ignoring the round's actual `Dispatch` allocations (recorded in the `stage_index == 0` report). As a result, `reconstruct_step_history` drops valid subset-allocated stage turns from `history` and `last_stage_run`. On resume: (a) if a subset-allocated Implementer ran after a `Confirmed` Validator, dropping it bypasses `agents_pass_rule`'s post-validator implementer check (`engine.rs:237-242`), allowing unvalidated edits to pass the step; (b) `last_stage_run` loses the completed stage, causing a subsequent re-dispatch of that stage to be treated as `Forward` instead of `Retry` (bypassing `max_step_retries`).

2. **`crates/orrery-core/src/engine.rs:1421-1432`, `1556-1561`, `1624-1647` (`enter_awaiting_operator`, `apply_operator_decision`, `complete_step_pass`)** — `regression`
   - **Trigger:** In `ValidationMode::GateAndOperator`, the operator approves at `PassCheck`, and `on_step_pass` subsequently fails with `HookFailure::Halt` (or, in any mode, the operator approves at `StepPassHook` to retry `on_step_pass` and it fails again).
   - **Effect:** At `<base>`, `complete_step_pass` set `step_statuses[step_idx] = StepStatus::Passed` before running `on_step_pass`, so `enter_awaiting_operator` saw `step_statuses[step_idx] != StepStatus::AwaitingOperator` and ran `on_halt`. Now `complete_step_pass` leaves `step_statuses[step_idx]` unchanged until after `on_step_pass` succeeds, and `apply_operator_decision` also leaves `step_statuses[step_idx]` as `AwaitingOperator` on `(PassCheck | StepPassHook, Approve)`. Thus `should_run_halt` evaluates to `false` and `on_halt` is silently skipped when `on_step_pass` halts after an operator approval.

3. **`crates/orrery-core/src/engine.rs:1424-1439` (`enter_awaiting_operator`)** — `new defect`
   - **Trigger:** A step has non-empty `state.pending_notes` and/or `state.reset_last_stage_run = true` (e.g., after a `PassCheck` rejection), enters `enter_awaiting_operator` (e.g., via `Escalate` or retries exhausted), and is cancelled while `self.run_halt_hook(state, step)` (line 1431) is running.
   - **Effect:** The pre-hook `save_state` at line 1428 persists `StepStatus::AwaitingOperator` before `pending_notes.clear()` and `reset_last_stage_run = false` execute at lines 1438-1439. On cancel during `run_halt_hook`, `handle_cancel` preserves `AwaitingOperator` without clearing those fields. If the operator later sends `Approve` (`HaltOrEscalation` -> `InProgress`, which also does not clear them) and the next orchestrator turn is interrupted, resuming loads the stale pre-escalation `pending_notes` and `reset_last_stage_run = true`.

4. **`crates/orrery-core/src/stream_log.rs:628-659` (`LogFollower::poll`)** — `old bug`
   - **Trigger:** Multiple rotations occur (`.2` and `.1` exist); `LogFollower::poll` reads `.2` into `self.partial` and then encounters a non-`NotFound` I/O error reading `.1` (before lines 642-644 reset `self.file`/`self.offset`/`self.ino`), or `file.read_to_end(&mut self.partial)` at line 654 fails after appending partial bytes.
   - **Effect:** On the next `poll()`, `rotated` is still `true` (or the active file is re-read from byte 0), duplicating already-buffered bytes in `self.partial`.

### Traced & Clean
- `crates/orrery-core/src/mcp.rs`: `resolve_stdio_command_with_pathext` — `PATHEXT` sanitization, preference over extensionless binaries when `PATHEXT` is set, explicit suffix handling, Unix fallback (`pathext: None`).
- `crates/orrery-cli/src/commands.rs`: `dispatch_operator_decision` — loads plan via `load_cli_plan` and calls `state.reconcile(&plan)?` before mutating/saving `operator_decision` (matches TUI sibling in `crates/orrery-tui/src/bridge.rs:450`).
- `crates/orrery-core/src/engine.rs`: parallel stage `fatal_error` vs `Error::Report` precedence (`lines 2267-2320`); `pending_notes` / `reset_last_stage_run` retention across stage cancellation and sync on orchestrator `Error::Report`.
- `crates/orrery-core/src/plan.rs`: test count update (`214` -> `219`).
- Sensitive data scan across all 5 changed files: clean.

### Not Checked
- Live `cargo test --workspace` / `cargo clippy` execution (static/diff trace only).
- UI layout (no UI files changed in this phase).
- Windows-native `PATHEXT` / `std::fs::metadata` execution (Linux host).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step Compliance
- **STEP 215 (`TASK-0146`)**: Met (`plan.rs` test updated to 219).
- **STEP 216 (`TASK-0147`, `BUG-0055`, `BUG-0058`)**: Implemented as contracted, but introduced two issues:
  - **Finding 1 (`BUG-0074`, origin: `plan`)**: STEP 216 Contract §3 explicitly required `reconstruct_step_history` to check every agent in `stage_cfg.agent_ids`, overlooking valid subset allocations on non-Validator stages. Causes `agents_pass_rule` bypass and `last_stage_run` loss on resume.
  - **Finding 3 (`BUG-0076`, origin: `coder`)**: Interplay between STEP 216 Contract §1 ("clear `pending_notes` and `reset_last_stage_run` before saving") and STEP 217's pre-`run_halt_hook` `save_state(state)?` left the clears only *after* `run_halt_hook`.
- **STEP 217 (`TASK-0148`, `BUG-0056`)**: Implemented as contracted, but regressed a `Must still work` invariant:
  - **Finding 2 (`BUG-0075`, origin: `plan`)**: STEP 217 Contract §1–2 moved `StepStatus::Passed` after `run_hook(StepPass)` while keeping `should_run_halt` gated on `step_statuses[step_idx] != StepStatus::AwaitingOperator`, overlooking that `apply_operator_decision` leaves `step_statuses[step_idx] == AwaitingOperator` on `(PassCheck | StepPassHook, Approve)`. Unmet `Must still work`: "Normal `on_step_pass` `HookOutcome::Halt` still invokes `on_halt`".
- **STEP 218 (`TASK-0149`, `BUG-0068`, `BUG-0069`)**: Met in full.
  - **Finding 4 (`BUG-0077`, origin: `pre-existing`)**: Mid-loop intermediate rotated-file read error or partial `read_to_end` error still mutates `self.partial` before handle state resets.
- **STEP 219 (`TASK-0150`, `BUG-0071`)**: Deferred once (`.phased/deferred/219.md`, `TASK-0151` filed for test expectation vs `reconcile` active-step guard), restaged (`abf8a1f`), and completed cleanly (`0b95698`, `9b96007`). No `.phased/amendments/` files.

### Origin Summary
| # | Item | Class | Severity | Origin |
| :---: | :--- | :--- | :---: | :--- |
| 1 | `BUG-0074` | `regression` | high | `plan` |
| 2 | `BUG-0075` | `regression` | medium | `plan` |
| 3 | `BUG-0076` | `new defect` | medium | `coder` |
| 4 | `BUG-0077` | `old bug` | low | `pre-existing` |

### Items Ready to Close (Upon Approval)
- `BUG-0055`, `BUG-0056`, `BUG-0058`, `BUG-0068`, `BUG-0069`, `BUG-0071`, `TASK-0151` (all six Phase AG2 target bugs + STEP 219's resolved deferral task; follow-up regressions/defects are tracked separately under `BUG-0074`–`BUG-0077`).

## Handoff
**Verdict:** Conditional Pass — all 5 steps (215–219) completed and resolved their target bugs, but Phase AG2 introduced 1 high and 2 medium regressions/defects in `crates/orrery-core/src/engine.rs` that should be fixed before Phase AH.
**Filed pending items (by priority):**
- High: `BUG-0074` — `reconstruct_step_history` drops valid subset-allocated non-Validator stage turns on resume (`engine.rs:1933-1979`, origin: plan).
- Medium: `BUG-0075` — `on_halt` skipped when `on_step_pass` halts after `PassCheck` or `StepPassHook` `Approve` (`engine.rs:1421-1432,1556-1561,1624-1647`, origin: plan).
- Medium: `BUG-0076` — Cancel during `run_halt_hook` in `enter_awaiting_operator` leaves stale `pending_notes`/`reset_last_stage_run` (`engine.rs:1424-1439`, origin: coder).
- Low: `BUG-0077` — `LogFollower::poll` mutates `self.partial` before intermediate rotated reads / active `read_to_end` complete (`stream_log.rs:628-659`, origin: pre-existing).
**Deferred steps to re-split:** None (STEP 219 was restaged and closed).
**User decisions:**
1. Approve closing `BUG-0055`, `BUG-0056`, `BUG-0058`, `BUG-0068`, `BUG-0069`, `BUG-0071`, and `TASK-0151`.
2. Decide whether to fold `BUG-0074`–`BUG-0076` into a quick Phase AG3 fixup or include them at the start of the next phase.
