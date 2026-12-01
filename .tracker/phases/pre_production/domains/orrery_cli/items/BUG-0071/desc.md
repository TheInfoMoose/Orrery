## Problem Description
crates/orrery-cli/src/commands.rs:1324-1350: dispatch_operator_decision (approve/reject/defer) loads the raw checkpoint without loading the project/plan or calling state.reconcile(&plan)?, unlike dispatch_reset, dispatch_mark, and TUI offline apply_operator_decision. If the plan was edited or is missing, it records operator_decision against a stale current_step_index and prints a stale step ID.

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
