## Problem Description
`crates/orrery-tui/src/widgets.rs` (`render_modal`, `Modal::Ingest` arm): the `Path:` and `Marker:` lines don't wrap. At 80 columns the text width is 46, so a path over 40 characters is clipped and the end being typed is hidden. Spec 9.30.2 excluded this modal on the assumption that a path fits in practice, and BUG-0025 closed without covering it. Suggested fix: wrap the modal and keep the focused field's end visible; amend spec 9.30.2.
Kind: ux
Found during: Phase Y review (Claude)

## Reproduction Steps
1. Open the TUI at 80x24 and press `i`.
2. Type a path longer than 40 characters.
3. Observe: the end of the path is not shown.

## Fix Log & Agent Notes
