## Problem Description
Audit [SL-04 / SL-06 / SEC-10 / HYG-05] (verified): Document §9.20.5 StepKind::User Run/Loop continuation in README.md:207 and configurable `limits.live_stream_max_files` in README.md:138,147; reconcile ORRERY_TECHNICAL_SPECIFICATION.md:1831 (§9.24.3 `orrery reset` vs required `--step`); register `cli_stream.rs`, `phase.rs`, `scripts/phased-step.sh`, `scripts/neon-dispatch` in `.tracker/project.toml`; stop swallowing TOML parse errors in `scripts/phased-step.sh:173,260` and align `validate-step.sh:39` `STEP_ID` regex (note: `phased-step.sh:241` unquoted glob is intentional via SC2053).

## Reproduction Steps
1. Inspect `.tracker`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `.tracker`
