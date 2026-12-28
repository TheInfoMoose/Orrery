## Problem Description
Phase AK2 review Card 1 (regression, origin: plan) at crates/orrery-core/src/lifecycle.rs:1868-1900. Bold-wrapped (**[next-phase]**, **drop**) or punctuation-suffixed (next-phase:, drop.) leading disposition tokens return None and silently fall back to FindingDisposition::Backlog. Fix: strip symmetric wrapping */_ emphasis and trailing :,.; punctuation.

## Reproduction Steps
1. Inspect `crates/orrery_core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_core`
