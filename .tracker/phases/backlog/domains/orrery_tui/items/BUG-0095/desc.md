## Problem Description
Phase AI review Card 4 (app.rs:2678-2688): CatalogFormKind::McpServer splits write_tools on ';' or any whitespace, splitting 'write_file:path, dest' into 'write_file:path,' and 'dest' and rejecting valid specs that parse_write_tool_spec itself trims.

## Reproduction Steps
1. Inspect `crates/orrery_tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_tui`
