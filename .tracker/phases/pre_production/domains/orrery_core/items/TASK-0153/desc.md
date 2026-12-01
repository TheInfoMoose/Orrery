## Problem Description
Imported from roadmap step `STEP 221`: Track per-round Dispatch allocations for non-Validator stages in reconstruct_step_history while preserving full Validator fanout checks (BUG-0074)
- Step ID: `STEP 221`
- Command: `/boost`
- Roadmap order: 2
- Target files:
  - `crates/orrery-core/src/engine.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
