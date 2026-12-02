## Problem Description
crates/orrery-core/src/theme.rs:127-132 checks self.chrome.compact_header.trim().is_empty(), which passes strings consisting only of ANSI escape sequences or C0/C1 control characters (e.g. "\x1b[31m\x1b[0m" or "\x07"). Theme::from_config (crates/orrery-tui/src/theme.rs:231) then strips those sequences via sanitize_single_line, producing an empty compact header at runtime. Reject control/ANSI-only compact_header during validation or validate after stripping controls.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
