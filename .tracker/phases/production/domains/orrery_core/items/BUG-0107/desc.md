## Problem Description
Phase AK review Card 3 (`crates/orrery-core/src/lifecycle.rs:1831-1859, 1892-1969`). `execute_review_contract` persists `LifecycleStage::ReviewContractRunning` before running `contract_cmd`, reading the review file, or computing the post-seal. Any non-security failure (spawn error, non-zero exit, I/O error) returns `Err` without restoring `ReviewBlindSealed`, permanently wedging subsequent `review-contract` retries unless `review-blind` is re-run and overwrites the blind seal. Similarly, failed `execute_review_blind` leaves stale `ReviewBlindRunning` on disk. Fix: roll `state.stage` back to `ReviewBlindSealed` (and prior stage in `execute_review_blind`) and save atomically on non-security errors.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
