## Problem Description
Phase AK2 review Card 3 (new defect, origin: plan) at crates/orrery-core/src/lifecycle.rs:2225-2282,2367-2398. If neb bug --json creates an item and the follow-up neb status <ID> pending fails, finding.decision stays None and retrying apply_gate2_triage re-runs neb bug, duplicating the item. Fix: persist optional created_item_id on TriageFinding after neb bug succeeds and resume at neb status.

## Reproduction Steps
1. Inspect `crates/orrery_core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_core`
