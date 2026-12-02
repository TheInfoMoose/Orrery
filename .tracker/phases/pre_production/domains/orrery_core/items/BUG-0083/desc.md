## Problem Description
In crates/orrery-core/src/engine.rs:1492-1493, await_operator_decision synchronizes step_state.notes and step_state.last_stage_run with stop-and-resume (:592-600), but leaves step_state.stage_ran_since_gate_failure as false if a gate failed prior to halting. Under wait_for_operator = true, after operator Approve/Reject without a stage run, a subsequent gate failure immediately records a protocol violation instead of a gate failure note, diverging from stop-and-resume (:599 initializes stage_ran_since_gate_failure: true).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
