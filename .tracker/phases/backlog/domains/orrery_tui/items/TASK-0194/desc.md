## Problem Description
Phase AK review Card 10 (`crates/orrery-tui/src/bridge.rs:859-885`, `docs/tui.md:98-99`). TUI `AppAction::ReviewBlind` and `AppAction::ReviewContract` hardcode no-op `("true", &[])` (per `.phased/interfaces/phase-AK.md` §3.3), so pressing `b`/`c` in the TUI Lifecycle Status modal only seals/parses an externally written review file while `docs/tui.md` describes them as running the blind/contract review passes. Enhancement: add optional configurable review commands in `ProjectConfig` or clarify TUI labels (`[Seal Blind]`, `[Verify Contract]`) and `docs/tui.md`.

## Reproduction Steps
1. Inspect `crates/orrery_tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_tui`
