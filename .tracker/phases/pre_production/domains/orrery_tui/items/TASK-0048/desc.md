## Problem Description
Kind: amendment
Found during: STEP 137 (Hydrogen)
Lapse: L1 — grep -q 'AppAction::Defer(r) => Some(vec![' fails as BRE because '[' is unclosed; use grep -Fq.
File: .phased/amendments/137.toml

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
