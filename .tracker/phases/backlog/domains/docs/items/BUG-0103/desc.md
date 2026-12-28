## Problem Description
docs/cli-and-config.md:52 uses --image ghcr.io/example/coder-cli:latest, which fails validate_container_image (crates/orrery-core/src/config.rs:2080-2093). Replace with a pinned tag such as ghcr.io/example/coder-cli:1.0.0.

## Reproduction Steps
1. Inspect `crates/docs`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/docs`
