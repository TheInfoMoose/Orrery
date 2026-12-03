## Problem Description
crates/orrery-core/src/config.rs:2401-2413,2453,3035-3040,3148: When a valid global theme exists at <global>/orrery/themes/solar.ron and a directory exists at .orrery/themes/solar.ron/, list_themes() skips the project directory via sorted_entries_with_ext (!canonical_file.is_file()) and reports ThemeEntry { name: "solar", source: Global }. Selecting or loading "solar" via load_theme("solar") hits read_theme_file on the project directory first and returns Err(Error::Validation) instead of loading the advertised global theme (or flagging the shadowing directory consistently).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
