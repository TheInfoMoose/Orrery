## Problem Description
`crates/orrery-tui/src/widgets.rs:748` (RejectFeedback) and `:768` (DeferReason) — the typed reason renders as one `Line` (`> {input}_`) in a `Paragraph` with no `.wrap(...)`, so long input runs past the modal's right edge and is clipped; the user can't see what they're typing. The Ingest (`:682`) and CyclesEntry (`:702`) modals share the same shape. — Suggested fix: add `.wrap(Wrap { trim: false })` (already imported, used at `:920`) to these Paragraphs; if input can outgrow the 50%-height modal, keep the cursor line visible (scroll to tail).
Found during: Perigee phase review (user report), after deferring Perigee STEP 5BH.

## Reproduction Steps
1. `orrery` TUI on a step awaiting review; press reject or defer.
2. Type a reason longer than ~60% of the terminal width.
3. Observe: text stays on one line and runs out of the modal box; the `_` cursor disappears.

## Fix Log & Agent Notes
