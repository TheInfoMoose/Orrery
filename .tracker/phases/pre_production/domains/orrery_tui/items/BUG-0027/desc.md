## Problem Description
crates/orrery-tui/src/app.rs `Modal::Help` and `Modal::Settings` key handling cap the scroll offset at a fixed 500 (`saturating_add(1).min(500)`), not at content length minus the visible height. Help has 20 lines, so holding Down scrolls the text off the top and leaves an empty box; Up needs as many presses to come back. Same shape as the Live Stream bound fixed in STEP 146.
Suggested fix: clamp in the widget (`render_help_modal` / `render_settings_modal`) to `lines.len().saturating_sub(inner height)`, or store the max on render as the Live Stream does.
Kind: ux
Found during: Phase X review (Claude), STEP 162

## Reproduction Steps
1. Open the TUI, press `?`.
2. Hold Down for ~30 presses.
3. Observe: the Help box is empty.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
