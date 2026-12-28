## Problem Description
Phase AK2 review Card 2 (regression, origin: plan) at crates/orrery-core/src/lifecycle.rs:317-325,824-848. Unquoted Base gate lines with later backticked prose extract the prose token instead of the command, and individually backticked colon-separated Forbidden paths drop paths after the first closing backtick. Fix: require leading backtick via strip_prefix and parse colon-delimited backticked segments.

## Reproduction Steps
1. Inspect `crates/orrery_core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_core`
