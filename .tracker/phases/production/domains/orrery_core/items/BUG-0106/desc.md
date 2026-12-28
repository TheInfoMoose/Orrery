## Problem Description
Phase AK review Card 2 (`crates/orrery-core/src/lifecycle.rs:1994-2145`). Live `neb bug --help` confirms `--status` does not exist on `neb bug`, so every real `orrery lifecycle triage` or TUI `[Apply]` invocation with any `next-phase` or `backlog` finding fails immediately. Additionally, partial failures leave `finding.decision` unsaved so retrying duplicates previously filed items, and titles beginning with `-` fail option parsing without `--`. Fix: run `neb --root <root> bug [--phase backlog] --json -- <title>`, parse the created item ID, then run `neb --root <root> status <ID> pending`; persist each finding's `decision` incrementally and skip already-decided cards on retry.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
