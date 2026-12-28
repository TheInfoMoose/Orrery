## Problem Description
.github/workflows/ci.yml:17-19 shares concurrency.group ci-${{ github.workflow }}-${{ github.ref }} (cancel-in-progress: true) between push gates and weekly Monday 06:00 UTC schedule security-audit on main. Include github.event_name in the group or scope cancel-in-progress to pull_request.

## Reproduction Steps
1. Inspect `crates/docs`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/docs`
