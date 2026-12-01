## Problem Description
In crates/orrery-core/tests/live_mcp.rs:43-53, live_stdio_list_and_call invokes tools[0] with json!({}) and asserts !tool_result_is_error(&val), which fails against compliant MCP servers whose first tool has required input parameters.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
