## Problem Description
Audit [HYG-05] (verified): crates/orrery-cli/src/args.rs:8-16 defines `#[command(name = "orrery")]` without `version` or `about`, so `orrery --version` fails as an unknown flag.

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
