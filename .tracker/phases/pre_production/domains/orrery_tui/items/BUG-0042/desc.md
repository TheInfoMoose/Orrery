## Problem Description
Audit [TUI-BUG-01 / INC-03] (verified): crates/orrery-tui/src/bridge.rs:852 sets `needs_redraw = true` unconditionally before `if effects.redraw` (853-855), forcing 4 Hz redraws on every 250ms Tick (`bridge.rs:33, 92-96`). Fixing this also requires ensuring `poll_finished` (191-206) triggers redraws when draining events.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
