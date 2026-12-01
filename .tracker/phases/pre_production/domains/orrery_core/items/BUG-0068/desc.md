## Problem Description
In crates/orrery-core/src/mcp.rs:515-525, exact = entry.join(command) is checked before PATHEXT extensions, and is_executable_regular_file returns true for any regular file on non-Unix. On Windows, extensionless POSIX shims (e.g. npm's npx alongside npx.cmd) match first and fail to spawn. Also mcp.rs:503 accepts '.' and entries containing path separators.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
