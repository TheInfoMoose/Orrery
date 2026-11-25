## Problem Description
Audit [SEC-01] (verified): Cargo.lock:3382-3386 pins url v2.5.8, which has a stack-overflow DoS in Url::origin() on nested blob: URLs (RUSTSEC-2026-0592, fixed in >=2.5.9), failing `cargo deny --offline --locked check`. Run `cargo update -p url` and verify `cargo deny --locked check` passes.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
