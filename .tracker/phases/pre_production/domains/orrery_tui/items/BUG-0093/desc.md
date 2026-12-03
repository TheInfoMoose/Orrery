## Problem Description
Phase AI review Card 2 (widgets.rs:1880-1890; app.rs:2132-2152): catalog_form_lines_and_scroll pins scroll to the bottom whenever form.error.is_some(). At 80x24 (middle_rect.height=15), AgentCli (11 fields + 3-row guardrail) with any >=2-row error or any wrapped field+error scrolls top fields (including focused_field=0) off-screen and omits them from clickable catalog_form_geometry().fields during Tab/Up/Down navigation.

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
