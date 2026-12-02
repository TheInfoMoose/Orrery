## Problem Description
crates/orrery-core/src/engine.rs:1443,1455: enter_awaiting_operator clears state.reset_last_stage_run = false on disk without restoring step_state.last_stage_run = step_state.history.last().map(|r| r.stage_index) in memory. In GateAndOperator with wait_for_operator = true, PassCheck Reject followed by a pre-stage Escalate/halt and HaltOrEscalation Approve/Reject leaves step_state.last_stage_run == None in memory (classifying the next Stage 1 dispatch as Forward and skipping retry_count/StepRetry), disagreeing with checkpoint resume (which reconstructs last_stage_run == Some(1) and classifies it as Retry).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
