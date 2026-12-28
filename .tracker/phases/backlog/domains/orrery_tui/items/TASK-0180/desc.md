## Problem Description
TUI preserves cargo_cache_dir on edit (crates/orrery-tui/src/app.rs:2639-2663) but neither CatalogFormKind::Agent nor Settings summary (crates/orrery-tui/src/widgets.rs:1213-1231) displays, sets, or clears it.

## Reproduction Steps
1. Inspect `crates/orrery_tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_tui`
