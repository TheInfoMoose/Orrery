## Problem Description
Imported from roadmap step `STEP 246`: Update Rust toolchain/MSRV (1.101.0), workspace dependencies (rmcp 3.17.0, bollard 0.22.0, serde 1.0.230, serde_json 1.0.157, latest stable), Cargo.lock, driver compatibility, and remove RUSTSEC-2026-0543 ignore (FEAT-0007)
- Step ID: `STEP 246`
- Command: `/boost`
- Roadmap order: 4
- Target files:
  - `Cargo.toml`
  - `Cargo.lock`
  - `rust-toolchain.toml`
  - `deny.toml`
  - `crates/orrery-core/src/docker.rs`
  - `crates/orrery-core/src/mcp.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
