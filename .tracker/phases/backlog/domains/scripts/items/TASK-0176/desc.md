## Problem Description
scripts/phased-step.sh:410-423 added a fourth embedded python3 -I block to serialize 3-4 flat TOML string assignments, conflicting with language-priority.md. Replace with a POSIX/Bash basic-string escaper or retire when Phase AK native Rust phased lifecycle supersedes phased-step.sh.

## Reproduction Steps
1. Inspect `crates/scripts`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/scripts`
