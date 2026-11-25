## Problem Description
Audit [CORE-BUG-14 / HYG-01] (verified): `parse_fence_open` (crates/orrery-core/src/plan.rs:41-58, 155-187) treats inline triple-backtick spans at line start as unclosed code fences; `LogWriter` (crates/orrery-core/src/stream_log.rs:102, 128, 188) uses unchecked `+` instead of `saturating_add` and `prune_raw_runs` (221-225) tie-breaks equal mtimes by random UUIDv4; `ConfigStore::catalog_entries` (crates/orrery-core/src/config.rs:2700) has the sole non-test `unreachable!()`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
