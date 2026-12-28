## Problem Description
Phase AK2 review Card 4 (old bug, origin: pre-existing) at crates/orrery-core/src/lifecycle.rs:644-654. ALLOWED_FILES entries such as ./Cargo.lock or secrets\a.toml bypass Forbidden paths because matches_forbidden runs on raw path one line before normalize_relative_path. Fix: normalize first and pass normalized path to matches_forbidden.

## Reproduction Steps
1. Inspect `crates/orrery_core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_core`
