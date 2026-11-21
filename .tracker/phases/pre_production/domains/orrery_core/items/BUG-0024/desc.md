## Problem Description
Found during: Phase U review (STEP 146 run output)
Kind: bug

docker.rs LineSplitter caps every container output line at MAX_OUTPUT_LINE_BYTES = 4096 (docker.rs:1052; tests line_splitter_caps_long_lines etc.). agy's step_update tool DONE events embed the full command output (cargo test runs are ~100 KB), so they arrive as 4 KB chunks. No chunk parses as JSON, so CliStreamDecoder passes each one through as a raw Output line: the Live Stream and CLI output show JSON fragments, and logs/raw/ stores the event split across several lines.

Fix options: (a) the AgentCli path splits with a much larger cap (e.g. 1 MiB; memory per agent stays bounded); (b) LineSplitter marks a capped piece as continued and CliStreamDecoder reassembles before parsing (and drops a tool DONE event as today). (a) is the smaller change; the 4 KB cap was a guard for plain-text output, not JSON.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
