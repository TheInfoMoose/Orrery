## Problem Description
Audit [ARCH-03 / CORE-BUG-14] (verified): `apply_queue` (crates/orrery-core/src/phase.rs:156-157) renumbers `step.number` to 1-based queue position while `CheckpointManager` (checkpoint.rs:458-549, 649-756) keys report dirs by `step_{:03}` and `engine.rs:662` wipes `step.number`, colliding across phases/reorderings. Also: `run_stage_turn` (engine.rs:2159-2180) breaks on first `Err` leaving later parallel `Ok` reports unsaved; `reconcile_by_id`/`reconcile_positional` (checkpoint.rs:406-408, 497-513) keep `StepStatus::Failed` when a failed step is edited.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
