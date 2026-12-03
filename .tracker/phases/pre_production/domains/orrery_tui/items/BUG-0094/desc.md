## Problem Description
Phase AI review Card 3 (app.rs:2532-2540,2659-2665,2741-2747,2823-2828; bridge.rs:494-523): App::submit_catalog_form transitions self.modal to Modal::CatalogList before EngineController::handle_catalog_action runs resolve_compose_file and ConfigStore::save_*. When a relative Compose path is mistyped, missing, or traverses '..' (or disk save fails), all user-typed form fields are lost instead of keeping Modal::CatalogForm open with form.error set.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
