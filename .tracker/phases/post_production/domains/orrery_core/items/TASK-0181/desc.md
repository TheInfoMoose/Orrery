## Problem Description
Imported from roadmap step `STEP 244`: Harden cargo_cache_dir path validation (reject /run, /home, /home/<user>, bare /tmp, :, control chars) and symlink-safe runtime preparation/mount in CliContainerDriver::run_turn + core unit tests (BUG-0098, BUG-0099, BUG-0100, TASK-0179)
- Step ID: `STEP 244`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `crates/orrery-core/src/config.rs`
  - `crates/orrery-core/src/llm.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
