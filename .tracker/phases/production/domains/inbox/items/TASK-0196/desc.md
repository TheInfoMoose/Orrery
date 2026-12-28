## Problem Description
Imported from roadmap step `STEP 257`: Bind stage_phase to Gate1AwaitingApproval + gate1_plan_sha256 (BUG-0108), relativize plan_path + --plan + phased marker default (BUG-0105), and fix apply_gate2_triage to neb bug --json -- + neb status with incremental persistence (BUG-0106)
- Step ID: `STEP 257`
- Command: `/boost`
- Roadmap order: 2
- Target files:
  - `crates/orrery-core/src/lifecycle.rs`
  - `crates/orrery-cli/src/commands.rs`
  - `crates/orrery-tui/src/bridge.rs`

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
