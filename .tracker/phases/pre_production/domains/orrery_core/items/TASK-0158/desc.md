## Problem Description
Imported from roadmap step `STEP 225`: Sync in-memory step_state.last_stage_run/notes in enter_awaiting_operator (BUG-0078) and add persisted one-shot allow_recovery_retry for max_step_retries = 0 recovery (BUG-0079)
- Step ID: `STEP 225`
- Command: `/boost`
- Roadmap order: 2
- Target files:
  - `crates/orrery-core/src/checkpoint.rs`
  - `crates/orrery-core/src/engine.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
