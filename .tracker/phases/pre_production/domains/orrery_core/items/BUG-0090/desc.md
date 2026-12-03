## Problem Description
crates/orrery-core/src/config.rs:2287,2303,2339,2372,2637: load_skill, load_profile, save_profile, and remove_agent resolve symlinks only against base_dir (.orrery or <config>/orrery) rather than their subdirectories (skills/, profiles/, agents/). A relative symlink such as .orrery/agents/evil.toml -> ../project.toml allows remove_agent to delete .orrery/project.toml, save_profile to overwrite sibling files in <config>/orrery/, and load_skill/load_profile to read files outside their subdirectory. Additionally, skill_ids_in (config.rs:2944-2970) neither checks symlink containment nor skips non-regular directories matching *.md.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
