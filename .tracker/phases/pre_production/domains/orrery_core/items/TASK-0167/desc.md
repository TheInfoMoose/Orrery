## Problem Description
Imported from roadmap step `STEP 234`: Harden ConfigStore subdirectory containment (BUG-0090), skip non-regular themes/*.ron dirs in read_theme_file (BUG-0091), and add role embedded-secret validation, parse_write_tool_spec, and load_inference_catalog (FEAT-0001)
- Step ID: `STEP 234`
- Command: `/goal`
- Roadmap order: 1
- Target files:
  - `crates/orrery-core/src/config.rs`

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
