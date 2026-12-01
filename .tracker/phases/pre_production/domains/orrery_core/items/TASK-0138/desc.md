## Problem Description
In crates/orrery-core/tests/live_docker.rs:204-299, live_cli_driver_reads_workspace_readonly checks marker read and .orrery masking but never attempts a write inside /workspace to verify WorkspaceMount::ReadOnly rejects writes.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
