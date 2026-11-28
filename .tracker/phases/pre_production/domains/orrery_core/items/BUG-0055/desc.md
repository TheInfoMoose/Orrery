## Problem Description
Phase AB review (Finding 1, origin: plan/coder): crates/orrery-core/src/engine.rs:795-799 clears state.pending_notes and state.reset_last_stage_run immediately after run_orchestrator_turn returns Ok(report). If the run is cancelled or crashes during run_stage_turn, StepRetry hook, or run_gates in the same round, resume deletes that round's reports (line 656) and reconstructs history from prior rounds, losing the rejection/gate/violation note and restoring the pre-rejection last_stage_run (causing DispatchKind::Retry double-counting). Sibling: Err(Error::Report) at line 802 leaves stale notes in state.pending_notes while step_state.notes was drained into turn_notes at line 785.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
