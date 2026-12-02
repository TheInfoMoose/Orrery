## Problem Description
crates/orrery-tui/src/widgets.rs:958-960 still renders the Settings modal title as " Settings (read-only — edit via CLI) " when there are no warnings, contradicting the footer hint "Press t to change theme; Esc, Enter, or q to close" (widgets.rs:1119) and the fact that Settings now persists theme changes to project.toml.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
