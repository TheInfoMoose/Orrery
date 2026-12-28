## Problem Description
AgentConfig::validate accepts cargo_cache_dir and CLI list/show prints it for ReadOnly/None AgentCli agents even though mounts_for and CliContainerDriver::run_turn silently ignore it unless workspace_mount == ReadWrite.

## Reproduction Steps
1. Inspect `crates/orrery_core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_core`
