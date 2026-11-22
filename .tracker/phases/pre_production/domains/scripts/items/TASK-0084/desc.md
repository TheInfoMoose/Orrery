## Problem Description
`scripts/phased-step.sh` accepts L1-L3 amendments, but under the `gemini-phased` profile no stage can write one (orchestrator has no mount, validator is read-only). A bad gate ends in Blocked, then Escalate. Approve repeats the escalation, because the phased-orchestrator skill's first rule matches the old Blocked report again; Reject can reach the validator but hits the same gate. STEP 165 needed a hand-written amendment, a host check and commit, and `orrery mark`. Suggested fix: document that operator sequence in the profile and the router's Escalate text, or give the operator an amend-and-recheck action. Target files: `scripts/phased-step.sh`, plus the orrery-setup skill's phased profile and phased-orchestrator asset (outside this repo).
Kind: workflow-gap
Found during: Phase Y review (Claude), STEP 165

## Reproduction Steps
1. Run a step whose POST_GATE can't pass on a valid tree, under `gemini-phased`.
2. After Neon reports Blocked, run `orrery approve` and then `orrery resume`.
3. Observe: the orchestrator escalates again.

## Fix Log & Agent Notes
