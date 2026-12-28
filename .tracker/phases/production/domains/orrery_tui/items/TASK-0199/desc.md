## Problem Description
Imported from roadmap step `STEP 260`: Enforce resolve_safe_path symlink containment on ReviewBlind and offload TUI lifecycle subprocesses onto a tracked non-blocking background task (BUG-0112)
- Step ID: `STEP 260`
- Command: `/boost`
- Roadmap order: 5
- Target files:
  - `crates/orrery-tui/src/bridge.rs`

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
