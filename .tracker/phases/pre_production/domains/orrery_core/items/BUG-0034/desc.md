## Problem Description
Audit [CORE-BUG-02 / CORE-BUG-07 / CORE-BUG-08 / TEST-04] (verified): In crates/orrery-core/src/engine.rs:494-508, when `pick_next_step_index` returns `None`, `state.phase = EnginePhase::Done` is set in memory without `checkpoints.save_state(&state)?`, leaving `AwaitingOperator` (after trailing User step at 1305-1314, 1343-1356) or `Idle` (after defer_step at 1419-1427) on disk. Also: approving a sole/trailing StepKind::User when no agent step passed/deferred in this run returns `RunOutcome::NoPendingSteps` instead of `Completed { steps_passed: 0 }` (preserving spec §9.20.5 at spec:1646), and Loop mode when all remaining steps defer returns `Completed { steps_passed: 0 }` (424-437, 496-501).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
