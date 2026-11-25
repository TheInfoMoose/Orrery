## Problem Description
Audit [TUI-BUG-10 / SL-05 / SL-06 / INC-04 / HYG-03 / TEST-06] (verified): `wrap_stream_text` uses `char_indices` instead of display width (widgets.rs:488); `TOP_MENU_SPEC` 3-digit width cap (layout.rs:56-57); `keep_selection_visible` scroll on grow (app.rs:1130-1158); `reload_app_from_disk`/`disk_stamp`/`save_merged` sync gaps (bridge.rs:405-443, 695-728, 857-887); Help modal omits PageUp/PageDown/End and mismatches Modal::Selector Space/Enter (widgets.rs:956-1000, app.rs:527); missing `(none)` placeholders in Settings Agents & Modal::Selector; duplicate `inner_rect`/drain loops and `.to_string()` vs `render_error`; add tests for `run_tui`/`TerminalGuard`/`drain_remaining`.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
