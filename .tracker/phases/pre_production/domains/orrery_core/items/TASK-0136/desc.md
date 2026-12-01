## Problem Description
Imported from roadmap step `STEP 207`: Surface LiveStreamHub emit errors from CLI container output (TASK-0003) and add PATHEXT helper for stdio MCP resolution (TASK-0001)
- Step ID: `STEP 207`
- Command: `/boost`
- Roadmap order: 5
- Target files:
  - `crates/orrery-core/src/docker.rs`
  - `crates/orrery-core/src/llm.rs`
  - `crates/orrery-core/src/mcp.rs`
  - `crates/orrery-core/tests/live_docker.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
