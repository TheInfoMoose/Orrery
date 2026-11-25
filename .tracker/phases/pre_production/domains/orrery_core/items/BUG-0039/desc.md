## Problem Description
Audit [SEC-05 / CORE-SEC-03] (verified): In crates/orrery-core/src/config.rs, `CloudApi` (1181-1186) and `StreamableHttp` (1516-1526) do not enforce `http://`/`https://` URL schemes; `McpServerConfig::validate` (1495-1560) omits `check_no_embedded_secret`; `AgentCli.secret_env` (1148-1171) permits `=`, `\0`, or whitespace; `LocalModel`/`CloudApi` `temperature` (989, 1008, 1098, 1179) lacks `.is_finite()`.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
