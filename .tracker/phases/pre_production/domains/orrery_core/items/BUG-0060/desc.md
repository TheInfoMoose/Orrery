## Problem Description
Phase AC review findings #2, #3, and #6:
1. crates/orrery-core/src/engine.rs:415-425 uses ? on stream.emit for the inference shutdown failure notice, which can return early and skip self.ctx.gatekeeper.shutdown().await. Use let _ = (matching line 421).
2. crates/orrery-core/src/mcp.rs:695-705 awaits svc.cancel().await without an outer timeout wrapper (unlike stderr_task's 2s timeout); wrap cancel() in a bounded timeout so a wedged stdio MCP server cannot stall WorkflowEngine::run exit indefinitely.
3. Add a unit test exercising RmcpTransport::shutdown() and Drop directly (currently only mock transports are tested).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
