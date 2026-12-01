## Problem Description
Imported from roadmap step `STEP 202`: Handle SIGTERM in dispatch_run and logs --follow, clean up on stdout write error, and redact pre-engine errors (BUG-0049)
- Step ID: `STEP 202`
- Command: `/boost`
- Roadmap order: 4
- Target files:
  - `crates/orrery-cli/src/commands.rs`

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
