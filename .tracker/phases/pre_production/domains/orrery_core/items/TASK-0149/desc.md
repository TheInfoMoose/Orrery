## Problem Description
Imported from roadmap step `STEP 218`: Fix PATHEXT precedence and entry filtering (BUG-0068) and LogFollower::poll rotation-gap duplication (BUG-0069)
- Step ID: `STEP 218`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `crates/orrery-core/src/mcp.rs`
  - `crates/orrery-core/src/stream_log.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
