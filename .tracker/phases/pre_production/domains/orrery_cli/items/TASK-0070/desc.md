## Problem Description
STEP 152 spec gap: POST_GATE includes `! grep -q 'fn render_error' crates/orrery-cli/src/commands.rs`, which matches the test function `fn render_error_includes_source() {` (which FORBIDDEN_SCOPE forbids changing and the subsequent test-list check requires). The gate grep should match `fn render_error(` (or `pub fn render_error`). Location: `crates/orrery-cli/src/commands.rs:3982`.
Lapse: L1 marker grep
Kind: scope-lapse
Found during: STEP 152 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
