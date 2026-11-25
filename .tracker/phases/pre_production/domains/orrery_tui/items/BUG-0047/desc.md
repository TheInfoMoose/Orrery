## Problem Description
Audit [TUI-BUG-08 / ARCH-07] (verified): crates/orrery-tui/src/app.rs:626-652, 798-829, 892-999 and bridge.rs:403-443 permit config/stage mutations and `IngestPlan` while running; offline `apply_operator_decision` (bridge.rs:386-399) skips reload/reconcile; `app.rs` mutates `app.config` in memory before `save_merged` (bridge.rs:361-368, 433-437) without full rollback on save failure.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
