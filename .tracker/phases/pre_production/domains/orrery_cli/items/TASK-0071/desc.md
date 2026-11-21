## Problem Description
STEP 156 spec gap: POST_GATE requires both `cargo fmt --all -- --check` and `grep -Fq 'assert!(out.as_string().contains("Reset steps from step 2 to Pending"));' crates/orrery-cli/src/commands.rs`, but rustfmt 1.10.0 splits that assertion across 4 lines (`assert!(\n out.as_string()\n .contains("Reset steps from step 2 to Pending")\n );`), so both checks cannot pass simultaneously. Location: `crates/orrery-cli/src/commands.rs:3800`.
Lapse: L1 marker grep
Kind: scope-lapse
Found during: STEP 156 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
