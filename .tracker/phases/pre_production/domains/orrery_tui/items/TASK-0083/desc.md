## Problem Description
STEP 165 spec gap: POST_GATE expects `grep -c '\.wrap(Wrap { trim: false })' crates/orrery-tui/src/widgets.rs` to equal 3, but MUTATION_SPEC items 3 and 4 plus the pre-existing `render_settings_modal` call produce 5 occurrences (lines 759, 782, 934, 1709, 1713: 3 in production code and 2 in `tail_scroll_is_zero_until_text_overflows`). Location: `crates/orrery-tui/src/widgets.rs:1709`.
Lapse: L1 marker grep
Kind: scope-lapse
Found during: STEP 165 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
