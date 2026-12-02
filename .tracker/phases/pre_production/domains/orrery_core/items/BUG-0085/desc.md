## Problem Description
crates/orrery-core/src/config.rs:3106-3133 (sorted_entries_with_ext) checks extension, leading dot, and canonical containment but not canonical_file.is_file(). Directories named *.ron inside .orrery/themes/ or global themes/ are listed by list_themes(), orrery theme list, and the TUI picker even though read_theme_file (config.rs:3016) rejects non-regular files. Sibling: list_profiles via sorted_toml_entries for *.toml directories.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
