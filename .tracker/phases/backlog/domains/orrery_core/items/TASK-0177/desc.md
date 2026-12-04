## Problem Description
In crates/orrery-core/src/plan.rs:647, docs_use_plain_technical_wording asserts find_banned_doc_term("unlocked_slots and secret") == None, but neither token contains any BANNED_TERMS substring. Add a negative assertion containing a banned term inside a larger identifier/word (e.g. "retrospective and my_phosphor_id") so before_ok/after_ok boundary logic is actually tested.

## Reproduction Steps
1. Inspect `crates/orrery_core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery_core`
