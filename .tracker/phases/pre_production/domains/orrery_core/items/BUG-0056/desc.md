## Problem Description
Phase AB review (Finding 2, origin: plan): crates/orrery-core/src/engine.rs:1272-1278 keeps StepStatus::Passed and sets EnginePhase::Idle when cancelled during HookEvent::StepPass (complete_step_pass:1607) or during run_halt_hook after on_step_pass returned HookOutcome::Halt (enter_awaiting_operator:1406). On the next run, the step is treated as already passed and the interrupted or failed on_step_pass hook (e.g., git:commit) is skipped permanently.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
