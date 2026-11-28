## Problem Description
Imported from roadmap step `STEP 191`: Pass active SecretRedactor to DockerComposeCli and add explicit shutdown/handle tracking to RmcpTransport (BUG-0041)
- Step ID: `STEP 191`
- Command: `/goal`
- Roadmap order: 4
- Target files:
  - `crates/orrery-core/src/docker.rs`
  - `crates/orrery-core/src/mcp.rs`
  - `crates/orrery-core/src/engine.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
