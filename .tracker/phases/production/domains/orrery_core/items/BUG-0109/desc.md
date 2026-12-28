## Problem Description
Phase AK review Card 5 (`crates/orrery-core/src/lifecycle.rs:628-635, 790-810, 892-972`). Multi-step phases where Step 2 edits a file created with `(NEW)` in Step 1 fail `lint_plan_contract` with `step.allowed_file_missing`; header lines with trailing commentary after backticks or `**Forbidden paths:** \`none\`` misparse (`strip_wrapping_backticks` fails when text follows the closing backtick, and `none` is treated as a literal path); plans missing `### Up Next` pass with 0 diagnostics. Fix: accumulate `(NEW)` paths across `up_next_steps` in order, extract the first `` `...` `` span (treating `none` and `<...>` as empty like `scripts/phased-step.sh:118-122`), and emit a diagnostic when `agent_steps + user_steps == 0`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
