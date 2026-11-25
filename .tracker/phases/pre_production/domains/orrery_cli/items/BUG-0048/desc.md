## Problem Description
Audit [ARCH-04 / ARCH-05 / ARCH-06] (verified): crates/orrery-cli/src/main.rs:56-62 eagerly initializes `OsKeyringStore::new()` for all CLI commands and TUI (breaking keyring-less/headless hosts), while `Backends::real` (engine.rs:2252) creates a second instance. `dispatch_mcp` (commands.rs:804, 870) constructs full `Backends::real` (requiring `project.toml` + Docker). `MakeBackendsFn`, `Backends::real`, and `run_tui` (commands.rs:29-69, bridge.rs:765-766, engine.rs:2249) ignore `CliContext.config_home`.

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
