## Problem Description
STEP 187 spec gap: Contract & Behavior 1 requires adding `pub step_id: Option<String>` to `StampedReport` in `crates/orrery-core/src/checkpoint.rs`, which breaks compilation of the struct literal in `sample_stamped_report` in `crates/orrery-core/src/llm.rs:1530`, a file outside `ALLOWED_FILES`. Location: `crates/orrery-core/src/llm.rs:1530`.
Lapse: L2 file outside ALLOWED_FILES
Kind: scope-lapse
Found during: STEP 187 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
