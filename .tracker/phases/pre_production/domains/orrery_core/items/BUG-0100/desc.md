## Problem Description
validate_cargo_cache_dir (crates/orrery-core/src/config.rs:1295-1348) allows ':' and control chars; docker::create_body (crates/orrery-core/src/docker.rs:1244-1261) formats HostConfig.Binds as host:container, so embedded colons corrupt or inject bind-mount fields.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
