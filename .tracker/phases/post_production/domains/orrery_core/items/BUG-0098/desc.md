## Problem Description
validate_cargo_cache_dir (crates/orrery-core/src/config.rs:1295-1348) only inspects lexical components; CliContainerDriver::run_turn (crates/orrery-core/src/llm.rs:1362-1377) calls create_dir_all and mounts_for (crates/orrery-core/src/docker.rs:768-774) binds the raw path rw at /orrery/cargo-cache without canonicalizing and re-validating the resolved host target.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
