## Problem Description
Upgrading to Rust 1.101.0 triggers 3 cargo::redundant_homepage manifest warnings (Cargo.toml:12 and crates/orrery-{core,tui,cli}/Cargo.toml:10) because homepage equals repository. Remove homepage from [workspace.package] and homepage.workspace = true from the three crate manifests.

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
