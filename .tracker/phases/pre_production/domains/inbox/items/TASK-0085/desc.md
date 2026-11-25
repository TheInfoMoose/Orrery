## Problem Description
Audit [HYG-05] (verified): Cargo.toml:9 declares `license = "MIT OR Apache-2.0"` with no LICENSE-MIT / LICENSE-APACHE files at repo root. Root Cargo.toml and crates/{orrery-core,orrery-tui,orrery-cli}/Cargo.toml omit description, repository, homepage, documentation, readme, keywords, categories, authors, and `[profile.release]`. Also add `rust-toolchain.toml` and ignore `.agents/` in `.gitignore`.

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
