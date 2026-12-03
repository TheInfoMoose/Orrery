## Problem Description
Phase AI review Card 1 (bridge.rs:426-457,513-518; app.rs:2514-2536,2642-2664): Adding a Role or Agent whose ID sorts alphabetically before the last existing item appends at len-1 in App::submit_catalog_form, then restore_catalog_from_disk reloads roles/agents in sorted filename order without updating CatalogListState.selected, leaving selection on a different item where pressing d or e deletes/edits the wrong entry.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
