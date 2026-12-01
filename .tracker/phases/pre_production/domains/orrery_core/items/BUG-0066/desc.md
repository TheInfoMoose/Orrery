## Problem Description
Phase AE review (Finding 2, pre-existing sibling): crates/orrery-core/src/engine.rs:2522-2550 connects MCP servers in a loop and then validates role allowed_mcp_tools. If connecting a later server fails or validation returns Err, previously connected transports registered in gatekeeper are dropped without gatekeeper.shutdown().await, leaking MCP child processes.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
