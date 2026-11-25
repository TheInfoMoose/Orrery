## Problem Description
Audit [CLI-BUG-01 / CLI-BUG-02 / SEC-07] (verified): crates/orrery-cli/src/commands.rs:939-944, 1255-1267 only handle `ctrl_c()`, not `SIGTERM`. `dispatch_run` (935, 955-976) returns early via `?` on `write_stdout_line` (e.g. BrokenPipe), dropping `run_fut` without cleanup or `signal_task.abort()`. Pre-engine errors at commands.rs:931-932 bypass `engine.redact(...)` (contrast 982).

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
