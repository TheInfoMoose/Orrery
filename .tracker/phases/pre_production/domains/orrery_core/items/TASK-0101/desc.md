## Problem Description
Phase Z review finding (plan origin): crates/orrery-core/src/llm.rs:1349-1360 switches to err.message() to avoid echoing raw TOML contents into retry prompts, but existing invalid-TOML test (llm.rs:3475-3510) only checks for 'Previous report was invalid'. Add a sentinel assertion ensuring raw invalid report.toml contents are not echoed in Error::Report or retry prompts.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
