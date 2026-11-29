## Problem Description
Imported from roadmap step `STEP 194`: Fix 4 Hz idle redraw loop (BUG-0042) and clamp stage/slot indices on reload shrink (BUG-0043)
- Step ID: `STEP 194`
- Command: `/goal`
- Roadmap order: 3
- Target files:
  - `crates/orrery-tui/src/bridge.rs`

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
