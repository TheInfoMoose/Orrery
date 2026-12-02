## Problem Description
crates/orrery-core/src/plan.rs:528-541: acceptance_fixture_counts_plan_steps embeds live STEPPED_IMPLEMENTATION_PLAN.md via include_str! and hardcodes exact step count (currently 223), causing cargo test --workspace to fail at every phase-plan staging commit before the phase's count-bump step runs. Decide at Phase AJ spec reconciliation whether to retain the hardcoded count invariant or derive/stage it cleanly.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
