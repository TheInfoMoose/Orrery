## Problem Description
Imported from roadmap step `STEP 214`: Zeroize SecretValue::new source buffer, redact main.rs fallback errors (BUG-0067), and expand main.rs and cli_smoke.rs coverage (BUG-0054)
- Step ID: `STEP 214`
- Command: `/goal`
- Roadmap order: 6
- Target files:
  - `crates/orrery-core/src/security.rs`
  - `crates/orrery-cli/src/main.rs`
  - `crates/orrery-cli/tests/cli_smoke.rs`

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
