## Problem Description
Found during: V4 failure-path test / Phase S review
Kind: tooling

defer reverts and patches every path changed since start, so an operator's mid-step 'orrery config set' (.orrery/project.toml) is reverted and saved into the attempt patch. Fix: restore only the step's ALLOWED_FILES and NEW files; list any other changed path as needing a human. Lives in the phased-workflow skill script; the repo copy is scripts/phased-step.sh.

## Reproduction Steps
1. Inspect `scripts`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `scripts`
