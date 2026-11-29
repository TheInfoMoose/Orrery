## Problem Description
STEP 198 spec gap: Contract #2 requires calling `cp.reconcile(plan)?` before checking `StepStatus::AwaitingOperator`, and Test `offline_operator_decision_reconciles_edited_plan` states editing step 1 on disk resets an `AwaitingOperator` step to `Pending` and expects `Ok(())` with `app.status_message == Some("no step awaiting operator".into())`. In reality, `WorkflowCheckpoint::reconcile` (`crates/orrery-core/src/checkpoint.rs:472-494`, `:401-412`) returns `Err(Error::Engine { step_number: 1, message: "step edited: step 1 is in progress; finish it or run `orrery reset --step 1` before changing the plan or phase.toml" })` when the active `AwaitingOperator` step is edited, rather than resetting it to `Pending`. With `cp.reconcile(plan)?`, `controller.handle(&AppAction::Approve, &mut app).await` returns `Err` (no run starts, `operator_decision` stays `None`) and never sets `"no step awaiting operator"`. Location: `crates/orrery-tui/src/bridge.rs:416-438` and `crates/orrery-core/src/checkpoint.rs:472-494`.
Lapse: L4 other
Kind: scope-lapse
Found during: STEP 198 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
