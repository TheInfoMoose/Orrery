## Problem Description
Phase AK review Card 7 (`crates/orrery-tui/src/widgets.rs:2334-2346, 2527-2570`; `crates/orrery-tui/src/app.rs:3153-3222`). At 80x24 (`body_h = 15`), pressing `x` in `Gate1Approval` on a plan with >= 12 `Drops:` lines appends the reject input prompt off-screen without auto-scrolling; in `Gate2Triage`, `detail_rect` is fixed at 3 rows for 3 wrapped lines so any `Location:` > 56 cols wraps onto row 3 and pushes `Title:` out of view. Fix: pin the reject input strip above the footer (or auto-scroll `Gate1Approval` to bottom while rejecting) and single-line truncate `Selected:` and `Location:` in `Gate2Triage`'s `detail_rect`.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
