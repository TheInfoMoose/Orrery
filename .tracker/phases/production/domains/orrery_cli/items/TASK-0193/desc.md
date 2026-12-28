## Problem Description
Phase AK review Card 9 (`crates/orrery-cli/tests/cli_smoke.rs`, `crates/orrery-cli/src/commands.rs:8373-8588`, `crates/orrery-core/src/lifecycle.rs:2646-2744, 3055-3207`). All staging and triage tests used mocked `CommandRunner`s that returned exit 0 without exercising real `orrery ingest`/`config set` validation or checking `neb bug` CLI flag validity, masking 100% failures in both `stage_phase` and `apply_gate2_triage`. Fix: add an integration test whose `stage_phase` runner dispatches `orrery` commands into real `orrery ingest` and `orrery config set` against a `TempDir` project and verifies `neb bug` + `neb status` arg shapes (no `--status` on `neb bug`, `--` separator before title).

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
