## Problem Description
Phase AE review (Finding 1): crates/orrery-cli/src/commands.rs:989-991 returns early via ? if write_stdout_line fails (e.g., BrokenPipe) while flushing build_engine startup notices from recent_stream before engine.run() is invoked. Because WorkflowEngine only calls gatekeeper.shutdown().await inside engine.run(), connected MCP transports are dropped without shutdown(), leaking MCP child processes.

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
