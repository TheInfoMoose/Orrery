## Problem Description
Imported from roadmap step `STEP 210`: Fix TUI width-aware stream wrap, top-menu width, scroll clamping on grow, Help/Selector keys, empty placeholders, and inner_rect dedup (BUG-0053)
- Step ID: `STEP 210`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `crates/orrery-tui/src/layout.rs`
  - `crates/orrery-tui/src/app.rs`
  - `crates/orrery-tui/src/widgets.rs`

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
