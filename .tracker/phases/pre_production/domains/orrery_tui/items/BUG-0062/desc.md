## Problem Description
In crates/orrery-tui/src/bridge.rs:456-466, when EngineController::handle blocks a config/stage/ingest edit because self.has_running_task() is true, it sets status_message and returns Ok(()) without restoring app.config from disk. If app.status already transitioned to Passed/Idle (via RunFinished) while the task handle is still tearing down, app.handle_key_event has already mutated app.config in memory, leaving UI state diverged from disk until F5 or restart. Also tighten controller_blocks_edits_while_running (bridge.rs:777-838) to mutate app.config before calling handle() and assert rollback. Found during Phase AD review (plan origin).

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
