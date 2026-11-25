## Problem Description
Audit [CORE-BUG-05 / CORE-BUG-06] (verified): crates/orrery-core/src/engine.rs:742 drains `step_state.notes` via `std::mem::take` before retry exhaustion calls `retries_exhausted_reason(..., &step_state.notes)` (844-852), making the `last failure` branch (45-65) dead. Additionally, `StepRunState::notes` and `last_stage_run = None` from PassCheck rejection (331, 1063, 1102, 1245, 1453, 1478-1490) are memory-only and lost on interrupt/restart (617-633).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
