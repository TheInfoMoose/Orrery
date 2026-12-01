## Problem Description
crates/orrery-core/src/engine.rs:1424-1439: enter_awaiting_operator saves StepStatus::AwaitingOperator before calling run_halt_hook, but only clears state.pending_notes and state.reset_last_stage_run after run_halt_hook returns. If cancelled during run_halt_hook, those stale fields remain persisted and survive a subsequent HaltOrEscalation Approve into InProgress resume. Fix: clear pending_notes and reset_last_stage_run before the pre-hook save_state.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
