## Problem Description
Imported from roadmap step `STEP 186`: Preserve StepRunState::notes for retries_exhausted_reason and persist PassCheck rejection state across restarts (BUG-0036)
- Step ID: `STEP 186`
- Command: `/boost`
- Roadmap order: 5
- Target files:
  - `crates/orrery-core/src/checkpoint.rs`
  - `crates/orrery-core/src/engine.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
