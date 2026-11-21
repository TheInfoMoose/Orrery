## Problem Description
Found during: STEP 142 review
Kind: bug

app.rs adds to stream_scroll with no cap; render_live_stream clamps it only for drawing. After scrolling past the top, Down/PageDown do nothing until stream_scroll drops back under the row count. Pre-existing, more visible now that scroll counts wrapped rows. Fix: clamp stream_scroll in app.rs to the last rendered row count (or store the clamp from render).

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
