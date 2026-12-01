## Problem Description
Imported from roadmap step `STEP 204`: Add Docker container hardening options (cap_drop, no-new-privileges, pids_limit, network_mode) for AgentCli (TASK-0088)
- Step ID: `STEP 204`
- Command: `/goal`
- Roadmap order: 2
- Target files:
  - `crates/orrery-core/src/docker.rs`
  - `crates/orrery-core/src/llm.rs`
  - `crates/orrery-core/tests/live_docker.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
