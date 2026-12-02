## Problem Description
crates/orrery-core/src/engine.rs:601-637,1291-1300,1484-1489,1566-1571: apply_operator_decision clears state.operator_decision = None and state.awaiting_reason = None before defer_step awaits HookEvent::StepDefer. If cancelled while StepDefer runs, handle_cancel sees StepStatus::AwaitingOperator and persists awaiting_reason = None, causing resume to misclassify PassCheck and StepPassHook as HaltOrEscalation (Approve re-runs orchestrator instead of passing the step; Reject loses PassCheck semantics; decision-less resume overwrites awaiting_reason with awaiting operator).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
