## Problem Description
Imported from roadmap step `STEP 226`: Preserve awaiting_reason across OperatorDecision::Defer (BUG-0080), run on_halt on StepPass cancel, and route StepDefer Halt through awaiting-operator with on_halt and wait_for_operator (BUG-0081)
- Step ID: `STEP 226`
- Command: `/boost`
- Roadmap order: 3
- Target files:
  - `crates/orrery-core/src/engine.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
