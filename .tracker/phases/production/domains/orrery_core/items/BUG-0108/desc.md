## Problem Description
Phase AK review Card 4 (`crates/orrery-core/src/lifecycle.rs:1394-1528, 2135-2137`). `stage_phase` only checks `if !state.gate1_approved`; it does not require `state.stage == LifecycleStage::Gate1AwaitingApproval`, does not verify the plan digest matches what was approved at Gate 1, and never resets `gate1_approved = false` on `Staged` or `Complete`. Plans edited after approval (including new `Drops:`) or subsequent phases after `Complete` can bypass Gate 1 approval. Fix: record `gate1_plan_sha256: Option<String>` in `prepare_gate1`, require `Gate1AwaitingApproval` and matching plan SHA-256 in `stage_phase`, and reset `gate1_approved = false` on `Staged`/`Complete`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
