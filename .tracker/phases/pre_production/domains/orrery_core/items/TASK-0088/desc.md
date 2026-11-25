## Problem Description
Audit [SEC-08] (verified): crates/orrery-core/src/docker.rs:1168-1182 only sets `binds`, `memory`, and `auto_remove` in `HostConfig`, leaving `network_mode`, `cap_drop`, `security_opt` (`no-new-privileges`), and `pids_limit` at `None`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
