## Problem Description
crates/orrery-core/src/engine.rs:1421-1432,1556-1561,1624-1647: complete_step_pass no longer sets StepStatus::Passed before running on_step_pass, and apply_operator_decision leaves step_statuses[step_idx] as StepStatus::AwaitingOperator on (PassCheck | StepPassHook, Approve). When on_step_pass subsequently returns HookOutcome::Halt, enter_awaiting_operator sees step_statuses[step_idx] == AwaitingOperator and skips run_halt_hook.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
