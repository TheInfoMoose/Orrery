## Problem Description
STEP 219 spec gap: `Tests:` for `operator_decision_reconciles_plan_before_recording` contradicts `WorkflowCheckpoint::reconcile` (`crates/orrery-core/src/checkpoint.rs:472-494`). Specifically, `reconcile_by_id` guards any active (`InProgress` or `AwaitingOperator`) step at `current_step_index` so that `plan.steps.get(cur)` must have the exact same `id` and `sha256_hex`, returning `Err(Error::Engine { message: "step edited: ..." })` otherwise (enforced by `reconcile_rejects_current_in_progress_edit` at `checkpoint.rs:1538` and `reconcile_by_id_guards_active_step` at `checkpoint.rs:1622`). Consequently:
- Sub-case (a) ("inserts a new step before it in the plan file -> Command::Approve succeeds...") fails inside `state.reconcile(&plan)?` with `Error::Engine` ("step edited") because step 1 shifted from index 0 to index 1. (Appending a new step *after* the awaiting step succeeds and reconciles cleanly.)
- Sub-case (b) ("modifies the awaiting step's body in the plan file (invalidating its hash so reconcile resets it to Pending) -> Command::Approve fails with 'no step awaiting operator'") fails inside `state.reconcile(&plan)?` with `Error::Engine` ("step edited") rather than resetting the `AwaitingOperator` step to `Pending` and returning `"no step awaiting operator"`.
Location: `crates/orrery-cli/src/commands.rs:1324-1350` and `crates/orrery-core/src/checkpoint.rs:472-494`.
Lapse: L4 other
Kind: scope-lapse
Found during: STEP 219 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
