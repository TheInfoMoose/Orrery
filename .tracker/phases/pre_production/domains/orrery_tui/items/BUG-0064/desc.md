## Problem Description
In crates/orrery-tui/src/bridge.rs:178-186, apply_task_result only applies EngineEvent::RunFinished(outcome) on Ok(Ok(outcome)) when app.status == RunStatus::Running. If the engine is in RunStatus::AwaitingOperator, eng_sub lags and drops RunFinished(Interrupted) on stop/shutdown, and the task exits with Ok(Ok(RunOutcome::Interrupted)), app.status stays stuck in AwaitingOperator with awaiting_operator == true. Check matches!(app.status, RunStatus::Running | RunStatus::AwaitingOperator) (or apply whenever outcome != AwaitingOperator). Found during Phase AD review (plan origin).

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
