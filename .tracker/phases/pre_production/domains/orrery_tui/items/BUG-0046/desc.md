## Problem Description
Audit [TUI-BUG-04 / TUI-BUG-05 / TUI-BUG-07 / TUI-BUG-09 / SL-05] (verified): crates/orrery-tui/src/bridge.rs:266-273 never calls `engine.recent_stream(...)`, dropping startup notices; `apply_task_result` (170-189, 205, 237) ignores `Ok(Ok(outcome))`, risking stuck `RunStatus::Running` on `eng_sub` lag (326-330); `app.rs:298-300, 320-324` double-counts/undercounts `run_passed` and ignores `RunOutcome::Completed { steps_passed }`; `build_engine` (bridge.rs:264-279) is uncancellable and uses `.to_string()` instead of `render_error`.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
