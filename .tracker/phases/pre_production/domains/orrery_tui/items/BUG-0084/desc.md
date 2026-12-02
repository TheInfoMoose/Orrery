## Problem Description
crates/orrery-tui/src/bridge.rs:1072-1084 omits AppAction::SetTheme(_) from the matches! arm that updates stamp = disk_stamp(...). After changing theme in the TUI, project.toml mtime changes and the next DISK_POLL_INTERVAL (2s) triggers a spurious reload_app_from_disk that redundantly reloads all state and overwrites the 'Theme set to <name>' status banner when reload returns a message (e.g. 'plan not loaded'). Add AppAction::SetTheme(_) to the stamp-refresh match arm (or refresh only when save succeeded, aligned with BUG-0073) and add a run_event_loop test.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
