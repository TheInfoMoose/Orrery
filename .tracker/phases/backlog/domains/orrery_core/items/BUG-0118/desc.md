## Problem Description
Phase AK2 review Card 5 (old bug, origin: pre-existing) at crates/orrery-core/src/lifecycle.rs:2103-2106,2149-2152. Sibling of the ReviewBlind symlink containment fix: execute_review_contract reads seal.review_path directly via fs::read_to_string without verifying canonical containment under repo_root. Fix: canonicalize and verify starts_with(canonical_root) before reading.

## Reproduction Steps
1. Inspect `crates/orrery_core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_core`
