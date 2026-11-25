## Problem Description
Audit [SEC-03 / CORE-BUG-03 / SL-03 / HYG-02] (verified): SecretRedactor::redact (crates/orrery-core/src/security.rs:195-204) omits `xox` Slack tokens despite config.rs:21 and README.md:153,244. Both `redact_prefixed` (security.rs:208-239) and `check_no_embedded_secret` (crates/orrery-core/src/config.rs:1813-1824) lack pre-prefix boundary checks (unlike `secret_token_match` at config.rs:1626-1636), corrupting words like `task-completed` and rejecting valid IDs like `task-1`/`flask-api`. Also deduplicate entries in `SecretRedactor::register` (security.rs:171-181).

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
