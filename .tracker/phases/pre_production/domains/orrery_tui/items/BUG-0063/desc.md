## Problem Description
In crates/orrery-tui/src/bridge.rs:428-443, the offline branch of apply_operator_decision discards reload_app_from_disk(&self.store, app)'s error return and guards cp.reconcile(plan)? behind if let Some(ref plan) = app.plan. If the plan file was deleted or is unparseable (or project.toml fails to load), reconcile is skipped (or runs against a stale plan), cp.operator_decision is written to disk, and start_run then fails in build_engine leaving the checkpoint mutated. Return an error (or reload plan explicitly) before persisting cp.operator_decision. Found during Phase AD review (plan origin).

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
