## Problem Description
In crates/orrery-core/src/docker.rs:1377-1407, tokio::join!(writer, reader) does not cancel writer when reader returns Err from on_output. With stdin larger than the attach buffer, the container can block writing output while writer blocks writing stdin until the outer timeout masks the on_output error.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
