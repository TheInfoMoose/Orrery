## Problem Description
Phase AB review (Finding 4, origin: plan): In crates/orrery-core/src/engine.rs:2226-2273, (A) keeping the first error via if turn_error.is_none() drops a later non-Report fatal error (e.g., Error::Io/Mcp/Driver) behind an earlier Error::Report, returning ProtocolViolation instead of Err; (B) persisting Ok reports from a failed parallel stage turn without updating in-memory history causes reconstruct_step_history on a subsequent interrupt+resume to set last_stage_run = Some(stage_index), turning the next dispatch of that stage into DispatchKind::Retry instead of Forward.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
