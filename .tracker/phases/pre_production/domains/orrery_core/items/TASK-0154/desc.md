## Problem Description
Imported from roadmap step `STEP 222`: Run on_halt when on_step_pass halts after PassCheck/StepPassHook Approve (BUG-0075) and clear pending_notes/reset_last_stage_run before pre-hook save (BUG-0076)
- Step ID: `STEP 222`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `crates/orrery-core/src/engine.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
