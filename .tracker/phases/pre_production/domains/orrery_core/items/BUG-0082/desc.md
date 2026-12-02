## Problem Description
In crates/orrery-core/src/engine.rs:931-938, state.retry_count += 1 runs before HookEvent::StepRetry (:999) and run_stage_turn (:1033). If cancellation arrives during on_step_retry or StageTurn (handle_cancel :1356-1366) or the stage returns a first StageTurnOutcome::ProtocolViolation (record_violation :1051-1068), state.retry_count is persisted as incremented while allow_recovery_retry remains true (cleared only on StageTurnOutcome::Completed :1048). On resume or the next round, the retry dispatch increments retry_count again and immediately re-halts with max step retries exhausted (affecting max_step_retries = 0 recovery retries and max_step_retries >= 1 retry accounting).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
