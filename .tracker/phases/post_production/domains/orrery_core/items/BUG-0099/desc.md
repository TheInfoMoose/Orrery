## Problem Description
validate_cargo_cache_dir (crates/orrery-core/src/config.rs:1321-1346) omits /run from FORBIDDEN_TOP_LEVEL (exposing /run/docker.sock and /run/user/<uid> sockets) and permits /home, /home/<user> (exposing .ssh/.gnupg/.config read-write, bypassing the .ssh/.gnupg check), and bare /tmp.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
