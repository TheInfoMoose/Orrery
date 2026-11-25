## Problem Description
Audit [SL-02 / SEC-09] (verified): .github/workflows/ci.yml:18-33 runs only `fmt`, `clippy`, and `test`, omitting `cargo deny --locked check`, `cargo llvm-cov --workspace --locked --fail-under-lines 80`, `cargo check -p orrery-core --all-targets --features live-backends --locked`, and `cargo build --release --workspace --locked`.

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
