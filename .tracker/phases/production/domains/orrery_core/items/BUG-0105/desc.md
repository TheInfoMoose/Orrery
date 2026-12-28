## Problem Description
Phase AK review Card 1 (`crates/orrery-core/src/lifecycle.rs:1471, 1485-1494`; `crates/orrery-cli/src/commands.rs:1694-1703, 1886-1895`). `resolve_lifecycle_plan_path` returns a canonical absolute path, which `stage_phase` passes verbatim to `orrery ingest <plan_path>`, causing `Command::Ingest` (`validate_safe_relative_path`) to fail with `Error::PathTraversal` after `neb plan import --write` and `scripts/phased-step.sh new-phase` have already mutated state. Additionally, `scripts/phased-step.sh new-phase` omits `--plan <rel_path>`, and `resolve_lifecycle_marker` falls back to `cfg.step_marker` (`"## Step "` on freshly initialized projects) instead of `"### STEP "`. Fix: relativize `plan_path` against canonical `repo_root` inside `stage_phase`, pass `--plan <rel>` to `scripts/phased-step.sh new-phase`, and default phased staging marker to `"### STEP "` when `cfg.step_marker` is still `"## Step "`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
