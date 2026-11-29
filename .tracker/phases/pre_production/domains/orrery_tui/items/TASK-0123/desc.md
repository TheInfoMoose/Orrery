## Problem Description
Imported from roadmap step `STEP 195`: Handle SIGTERM gracefully in run_tui to restore terminal and shut down containers (BUG-0044)
- Step ID: `STEP 195`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `crates/orrery-tui/src/bridge.rs`

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
