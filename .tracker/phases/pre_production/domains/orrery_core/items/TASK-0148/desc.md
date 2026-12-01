## Problem Description
Imported from roadmap step `STEP 217`: Transition interrupted or halted on_step_pass hooks to AwaitingOperator on cancel so hooks are not skipped on resume (BUG-0056)
- Step ID: `STEP 217`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `crates/orrery-core/src/engine.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
