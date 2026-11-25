## Problem Description
Audit [ARCH-01 / ARCH-02 / CORE-BUG-14] (verified): crates/orrery-core/src/engine.rs:2340-2348 and 2443-2457 load skills and validate `allowed_mcp_tools` for all global roles instead of only roles referenced in `project.stages`; 2359-2387 reads OS keychain entries for unreferenced global agents; 2314-2333 and 2443-2457 omit server-existence validation for `project.gate_tools` and `project.hooks`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
