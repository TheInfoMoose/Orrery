## Problem Description
crates/orrery-core/src/config.rs:3009-3010 (read_theme_file) calls resolve_safe_within_dir(base_dir, rel, "themes"), which only enforces containment within .orrery/ or <config>/orrery/ rather than the themes/ subdirectory. A symlink .orrery/themes/alias.ron -> ../other.ron is rejected with PathTraversal by list_themes() (sorted_entries_with_ext:3127-3131) but accepted by load_theme("alias"). Align read_theme_file with sorted_entries_with_ext and read_single_role.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
