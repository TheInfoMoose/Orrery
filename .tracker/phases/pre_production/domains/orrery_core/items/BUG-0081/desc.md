## Problem Description
crates/orrery-core/src/engine.rs:1291-1300,1502-1527: (a) handle_cancel on STEP_PASS_HOOK_AWAITING_REASON transitions to StepStatus::AwaitingOperator and returns before run_halt_hook while decision-less resume uses AwaitEntry::Reenter, so hooks.on_halt never executes; (b) defer_step on HookEvent::StepDefer HookOutcome::Halt transitions directly to AwaitingOperator without running on_halt and ignores wait_for_operator = true, terminating live TUI / --wait runs instead of awaiting operator_rx.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
