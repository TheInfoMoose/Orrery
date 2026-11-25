## Problem Description
Audit [CORE-BUG-04] (verified): `complete_step_pass` (crates/orrery-core/src/engine.rs:1531-1559) persists `StepStatus::Passed` before awaiting `HookEvent::StepPass` (1540) and `enter_awaiting_operator` awaits `run_halt_hook` (1337-1344) before setting `AwaitingOperator` (1344). Cancelling during either hook hits `handle_cancel` (1207-1219), which overwrites `StepStatus::Passed` back to `InProgress` (1215) and saves it.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
