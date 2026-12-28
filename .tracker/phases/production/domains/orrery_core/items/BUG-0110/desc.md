## Problem Description
Phase AK review Card 6 (`crates/orrery-core/src/lifecycle.rs:1716-1730, 1749-1810`). `parse_disposition_token` scans the entire line via `.contains(...)` in fixed priority order (`next-phase` > `backlog` > `drop`), silently misclassifying `[backlog]` or `[drop]` cards whose rationale mentions `next-phase` or `backlog`. Additionally, `parse_finding_triage_cards` does not track markdown code fences, so a `## ` heading inside a fenced code block terminates `in_triage_section` and drops all remaining cards. Fix: parse only the leading bracketed/first token before rationale text, and track `parse_fence_open`/`is_fence_close` inside `parse_finding_triage_cards`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
