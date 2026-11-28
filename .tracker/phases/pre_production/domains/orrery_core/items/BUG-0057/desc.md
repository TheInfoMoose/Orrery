## Problem Description
Phase AB review (Finding 3, origin: plan): crates/orrery-core/src/engine.rs:656,705,1896,2074,2165 and checkpoint.rs:715-720 read exclusively from step_id_<id>/ with no migration or fallback for legacy step_NNN/ directories. Resuming an in-flight InProgress or AwaitingOperator checkpoint created before Phase AB loses prior stage history and misclassifies GateAndOperator PassCheck resumes as HaltOrEscalation.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
