## Problem Description
crates/orrery-cli/src/args.rs:26-40: Cli::validate checks self.project != Path::new(".") instead of whether --project was explicitly passed, so 'orrery --project . /tmp/b' and 'orrery --project . init /tmp/b' silently accept conflicting arguments.

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
