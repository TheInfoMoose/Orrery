## Problem Description
Phase AK review Card 8 (`crates/orrery-tui/src/bridge.rs:815-907`). `LifecycleLint`, `ReviewBlind`, `ReviewContract`, and `Gate2ApplyTriage` run synchronous `StdCommandRunner` (`std::process::Command::output`) directly inside `async fn handle_action`, freezing TUI redraws, input, and `SIGTERM` handling while `rktb`/`neb` run (violating Phase D `STEP 46`). Additionally, `default_review_path` bypasses `store.resolve_safe_path`, allowing a symlink at `.phased/reviews/phase-<id>.md` to read outside `project_root`. Fix: resolve the relative review path through `store.resolve_safe_path` and offload subprocess-executing lifecycle calls via `tokio::task::spawn_blocking` (or a tracked background task).

## Reproduction Steps
1. Inspect `crates/orrery-tui`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-tui`
