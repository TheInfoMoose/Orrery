## Problem Description
Audit [SEC-07 / INC-02] (verified): DockerComposeCli::run_compose (crates/orrery-core/src/docker.rs:156) redacts stderr with an empty `SecretRedactor::new()` (scrubbing built-in prefixes only, missing registered session secrets). RmcpTransport (crates/orrery-core/src/mcp.rs:540-543, 585, 664-752) drops the `spawn_stderr_forwarder` `JoinHandle` and has no explicit `close()`/`shutdown()` method.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
