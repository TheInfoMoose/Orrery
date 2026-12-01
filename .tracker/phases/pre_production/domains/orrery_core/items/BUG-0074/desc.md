## Problem Description
crates/orrery-core/src/engine.rs:1933-1979: is_complete_stage_turn checks all stage_cfg.agent_ids instead of the round's Dispatch allocations for non-Validator stages. Valid subset-allocated Implementer runs are dropped on resume, bypassing agents_pass_rule post-validator implementer checks and losing last_stage_run (turning retries into Forward). Fix: track per-round Dispatch allocations from stage_index == 0 reports for non-Validator stages while keeping full stage_cfg.agent_ids for Validator stages.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
