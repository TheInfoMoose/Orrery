## Problem Description
Phase AK review Card 11 (`crates/orrery-core/src/lifecycle.rs:155`, `crates/orrery-cli/src/commands.rs:1338-1376`, `crates/orrery-tui/src/bridge.rs:244-264`). `LifecycleStage::Running` is never transitioned to when starting a run, and recovering from a deferral via `orrery resume` / `orrery mark` + `orrery run` leaves `.orrery/lifecycle_state.toml` stuck showing `NeedsPhaseIssue`. Fix: when `.orrery/lifecycle_state.toml` exists in `Staged`, transition to `Running` on run start and clear `NeedsPhaseIssue` upon clean completion (`Completed`/`NoPendingSteps`).

## Reproduction Steps
1. Inspect `crates/orrery_core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_core`
