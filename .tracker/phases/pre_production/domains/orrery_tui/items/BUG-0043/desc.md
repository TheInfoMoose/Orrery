## Problem Description
Audit [TUI-BUG-02] (verified): crates/orrery-tui/src/bridge.rs:711-734 clamps `step_selected` and `step_scroll` (729-731) but omits clamping `stage_selected`, `stage_scroll`, and `slot_selected`. When `stages.len()` shrinks, `compute_stage_columns` (layout.rs:143) returns empty and `keep_selection_visible` (app.rs:1127) returns early, leaving Stage Canvas blank.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
