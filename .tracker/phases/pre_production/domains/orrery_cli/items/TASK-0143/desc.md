## Problem Description
Imported from roadmap step `STEP 212`: Fix CLI flag conflicts, AddCloud options, secret ID validation, mark/reset/operator reconcile, logs checks, Lagged drain, and dispatch_run MCP shutdown (BUG-0054, BUG-0065)
- Step ID: `STEP 212`
- Command: `/boost`
- Roadmap order: 4
- Target files:
  - `crates/orrery-core/src/engine.rs`
  - `crates/orrery-cli/src/args.rs`
  - `crates/orrery-cli/src/commands.rs`

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
