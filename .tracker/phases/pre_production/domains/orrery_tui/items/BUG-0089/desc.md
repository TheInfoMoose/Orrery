## Problem Description
crates/orrery-tui/src/bridge.rs:909-924 merges list_themes() errors into app.theme_warning via theme_warn.or(list_warn), and bridge.rs:497 unconditionally sets app.theme_warning = None when AppAction::SetTheme succeeds. Selecting "default" clears an active themes-directory listing error (such as an escaping symlink) from app.warnings even though the directory error still exists. Keep list_themes warnings separate or re-check list_themes on SetTheme.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
