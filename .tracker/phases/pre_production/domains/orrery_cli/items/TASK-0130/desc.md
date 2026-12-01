## Problem Description
Imported from roadmap step `STEP 201`: Wire lazy keyring, decouple orrery mcp from Docker/project.toml, and propagate CliContext.config_home (BUG-0048)
- Step ID: `STEP 201`
- Command: `/goal`
- Roadmap order: 3
- Target files:
  - `crates/orrery-cli/src/main.rs`
  - `crates/orrery-cli/src/commands.rs`

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
