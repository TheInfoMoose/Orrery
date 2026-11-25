## Problem Description
Audit [SEC-04] (verified): crates/orrery-core/src/config.rs:2202-2277 (`load_skill`, `load_profile`, `save_profile`) omit `resolve_safe_within_dir`. `sorted_toml_entries` (2745-2794) and `read_single_role` (2796-2802) anchor checks to `roles/`/`agents/` instead of `.orrery/`/`global_dir`, allowing symlinked directories to escape. `load_role_rules` (2163, 2179) uses `Path::exists()`, causing broken project role symlinks to silently fall back instead of failing with `PathTraversal`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
