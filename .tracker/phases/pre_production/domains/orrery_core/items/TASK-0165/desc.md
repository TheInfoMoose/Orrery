## Problem Description
Imported from roadmap step `STEP 232`: Filter non-regular entries in sorted_entries_with_ext (BUG-0085), anchor read_theme_file to themes/ (BUG-0086), and reject ANSI/control-only compact_header (BUG-0087)
- Step ID: `STEP 232`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `crates/orrery-core/src/config.rs`
  - `crates/orrery-core/src/theme.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
