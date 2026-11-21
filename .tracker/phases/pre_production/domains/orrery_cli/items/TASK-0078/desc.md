## Problem Description
STEP 159 spec gap: ALLOWED_FILES only permits `crates/orrery-tui/src/app.rs` and `crates/orrery-tui/src/bridge.rs`, vs `crates/orrery-cli/src/commands.rs:3954` (`cli_equivalent`) has an exhaustive `match` on `AppAction` that fails to compile (`E0004: non-exhaustive patterns: &orrery_tui::app::AppAction::Refresh not covered`) when `AppAction::Refresh` is added. Line 4021 needs `| AppAction::Refresh` added to the `=> None` arm. Location: `crates/orrery-cli/src/commands.rs:3954-4022`.
Lapse: L2 file outside ALLOWED_FILES
Kind: scope-lapse
Found during: STEP 159 (Neon)

## Reproduction Steps
n/a (spec gap)

## Fix Log & Agent Notes
