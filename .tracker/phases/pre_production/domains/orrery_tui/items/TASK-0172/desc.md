## Problem Description
Imported from roadmap step `STEP 239`: Reconcile post-save CatalogList.selected after sorted disk reload (BUG-0092) and reopen CatalogForm with form.error on bridge save/compose failure (BUG-0094)
- Step ID: `STEP 239`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `crates/orrery-tui/src/app.rs`
  - `crates/orrery-tui/src/bridge.rs`

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
