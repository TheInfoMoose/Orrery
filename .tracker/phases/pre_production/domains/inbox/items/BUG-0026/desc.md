## Problem Description
README.md:107 (TUI keys table, `F5` row) ends "(skipped while a run is in progress)", which reads as if the whole action is skipped. Per spec §9.29.2 and the code, only the reload is skipped: `run_tui` calls `terminal.clear()` before handling every `Refresh` (crates/orrery-tui/src/bridge.rs, `if *action == AppAction::Refresh {`), so the hard repaint still happens mid-run, and the status line shows "refresh skipped: a run is in progress". Wording came from the STEP 163 block (Claude's spec), not from Neon.
Suggested fix: "... and repaint the whole screen (mid-run it only repaints; the reload is skipped)".
Kind: doc
Found during: Phase X review (Claude)

## Reproduction Steps
1. Read README.md `F5` row against spec §9.29.2 bullet 4.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
