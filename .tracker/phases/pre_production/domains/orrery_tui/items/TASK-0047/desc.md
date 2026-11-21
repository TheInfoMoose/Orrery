## Problem Description
STEP 137 spec gap: `[POST_GATE]` runs `grep -q 'AppAction::Defer(r) => Some(vec![' crates/orrery-cli/src/commands.rs` without `-F` or escaping `[`, so GNU grep fails with `grep: Invalid regular expression` (exit 2) vs needs `grep -qF 'AppAction::Defer(r) => Some(vec!['` or `grep -q 'AppAction::Defer(r) => Some(vec!\['`. Location: `STEPPED_IMPLEMENTATION_PLAN.md:7921`.
Lapse: L1 marker grep
Kind: scope-lapse
Found during: STEP 137 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
