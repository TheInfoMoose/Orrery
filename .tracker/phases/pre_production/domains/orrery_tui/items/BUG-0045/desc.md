## Problem Description
Audit [SEC-06] (verified): crates/orrery-tui/src/widgets.rs:106-117, 323, 511-575, 860-938 render `project_root`, `status_message`, `step.title`, `LiveStream` lines, and Settings values without stripping ESC (`\x1b`), `\r`, `\t`, or C0/C1 control characters.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
