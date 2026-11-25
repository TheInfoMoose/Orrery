## Problem Description
Audit [TEST-05] (verified): crates/orrery-core/tests/live_engine.rs:35,94-95 accepts any `RunOutcome` and loads host `~/.config/orrery/`; live_llm.rs:109,150-151,187,195 treats `Error::Report` as passing; live_mcp.rs:38-47,60-67 ignores `tool_result_is_error`, omits `step_id`, and lacks `StreamableHttp` test; live_docker.rs:83-95,144 tests only `WorkspaceMount::None` without drop cleanup; live_keyring.rs:9-23 lacks panic/drop cleanup.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
