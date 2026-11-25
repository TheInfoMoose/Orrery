## Problem Description
Audit [TUI-BUG-03] (verified): crates/orrery-tui/src/bridge.rs:588-638, 765-899 (`tokio::select!` at 819-844) does not await `SIGTERM`. Receiving `SIGTERM` terminates without running `TerminalGuard::drop` or `controller.shutdown`, leaving the TTY in raw/mouse-capture mode and stranding containers.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
