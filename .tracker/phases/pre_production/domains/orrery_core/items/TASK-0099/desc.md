## Problem Description
STEP 168 spec gap: `POST_GATE` runs `cargo clippy --workspace --all-targets --locked -- -D warnings`, which fails under `rustc 1.100.0` with `clippy::needless_range_loop` in `crates/orrery-core/src/checkpoint.rs:413`, outside `ALLOWED_FILES` (`crates/orrery-core/src/plan.rs`). Location: `crates/orrery-core/src/checkpoint.rs:413`.
Lapse: L2 file outside ALLOWED_FILES
Kind: scope-lapse
Found during: STEP 168 (Neon)

## Reproduction Steps
1. `cargo clippy --workspace --all-targets --locked -- -D warnings`
2. Observe: `error: the loop variable i is used to index self.step_statuses` at `crates/orrery-core/src/checkpoint.rs:413:22`

## Fix Log & Agent Notes
