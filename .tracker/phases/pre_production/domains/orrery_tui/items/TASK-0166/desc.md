## Problem Description
Imported from roadmap step `STEP 233`: Refresh disk_stamp on idle AppAction::SetTheme (BUG-0084), skip refresh when running task blocks edits/refresh (BUG-0073), update Settings title (BUG-0088), and preserve list_themes warnings (BUG-0089)
- Step ID: `STEP 233`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `crates/orrery-tui/src/app.rs`
  - `crates/orrery-tui/src/bridge.rs`
  - `crates/orrery-tui/src/widgets.rs`

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
