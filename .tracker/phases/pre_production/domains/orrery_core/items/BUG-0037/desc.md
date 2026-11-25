## Problem Description
Audit [CORE-BUG-09 / CORE-BUG-10] (verified): DockerInferenceControl::unload (crates/orrery-core/src/docker.rs:274-286) has no HTTP timeout (unlike wait_ready at 257). ResourceManager::end_stage (921-943) and shutdown (959-990) propagate `?` inside cleanup loops, stranding remaining containers/run_io_dir/servers. BollardContainerBackend::run_to_completion (1239-1263) leaks named `Created` containers if `attach_container` or `start_container` fails.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
