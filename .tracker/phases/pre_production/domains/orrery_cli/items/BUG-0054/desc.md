## Problem Description
Audit [CLI-BUG-03 / SEC-10 / INC-04 / HYG-04 / TEST-03] (verified): `try_recv()` exits silently on `Lagged` (commands.rs:975-977); positional path overrides `--project` (args.rs:19-27, commands.rs:61-66,75); `logs` uninitialized dir & tail/follow TOCTOU (commands.rs:1240-1271); `mark`/`reset` skip checkpoint reconciliation and operator decision prints index not step ID (1048-1124); `run --cycles` accepted without `--loop` and `workflow mode run --cycles` mutates `cycle_count`; `AddCloud` hardcodes temperature/context (args.rs:238-251, commands.rs:570-571); `SecretCmd` allows empty service/account (889-922) and `SecretValue::new` heap capacity zeroization (main.rs:23-44); 16 plain-text `{:?}` prints in commands.rs; raise `main.rs` (59.42%) and `tests/cli_smoke.rs` coverage (complements TASK-0006).

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
