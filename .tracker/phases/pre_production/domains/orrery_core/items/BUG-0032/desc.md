## Problem Description
Audit [SEC-02 / CORE-SEC-01 / CORE-BUG-13] (verified): `agent_io_dir/out` is mounted RW into untrusted AgentCli containers (crates/orrery-core/src/docker.rs:715-719), and CliContainerDriver::run_turn reads `out/report.toml` via `std::fs::read_to_string` without symlink_metadata/regular-file/size checks (crates/orrery-core/src/llm.rs:1251, 1346-1360), allowing symlink/FIFO/device reads and leaking TOML parse errors into retry prompts (1349, 1366-1367). Also discards container exit status (`let _exit_status = exit_res?;` at llm.rs:1343-1344).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
