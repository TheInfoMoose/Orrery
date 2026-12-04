## Problem Description
In scripts/phased-step.sh:395-437 and 536-547, amend --lapse/--reason/--post-gate writes .phased/amendments/<ID>.toml before validating trimmed reason or read_amendment rules, and check writes amend_hash before read_amendment validates (also running rejected post_gate). Any invalid CLI flag permanently wedges the step until amend_hash is manually removed or the step is deferred. Validate candidate amendment before writing the file and before locking amend_hash.

## Reproduction Steps
1. Inspect `crates/scripts`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/scripts`
