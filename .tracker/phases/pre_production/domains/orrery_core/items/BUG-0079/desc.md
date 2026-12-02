## Problem Description
crates/orrery-core/src/engine.rs:913-958,1604-1627: apply_operator_decision on (HaltOrEscalation, Approve | Reject) and (StepPassHook, Reject) resets state.retry_count = 0 while leaving last_stage_run = Some(_) and reset_last_stage_run = false. When max_step_retries == 0, the next Implementer dispatch is classified as DispatchKind::Retry, increments retry_count to 1 > 0, and immediately re-halts with max step retries (0) exhausted without invoking the Implementer.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
