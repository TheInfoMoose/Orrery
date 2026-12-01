## Problem Description
crates/orrery-tui/src/bridge.rs:1018-1033: run_event_loop refreshes stamp whenever controller.handle returns Ok(()) for edit actions, including when has_running_task() blocked the edit and restored only project.toml. That can mask concurrent external edits to roles/agents/mcp/phase.toml/plan until the next external write.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
