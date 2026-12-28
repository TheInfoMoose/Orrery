## Problem Description
Cover CliContainerDriver::run_turn host dir creation and /orrery/cargo-cache mounting (ReadWrite vs ReadOnly/None), TUI edit preservation of Some(cargo_cache_dir), CLI add-cli/list/show persistence and formatting, and negative validation cases (empty, colon, /run, /home/<user>, symlink escape).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
