## Problem Description
STEP 181 spec gap: STEP 181 requires `build_engine` to only query `backends.secrets.get` for agents assigned to `project.stages` (`on_stage`), but `commands::tests::logs_tail_shows_redacted_lines` registers `cloud-helper` without assigning it to any stage, causing `cargo test --workspace --locked` in `[POST_GATE]` to fail. Location: `crates/orrery-cli/src/commands.rs:3900-3945`.
Lapse: L2 file outside ALLOWED_FILES
Kind: scope-lapse
Found during: STEP 181 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
