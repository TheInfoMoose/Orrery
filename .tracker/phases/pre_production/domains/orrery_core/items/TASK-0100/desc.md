## Problem Description
Phase Z review finding (plan origin): crates/orrery-core/src/lib.rs:322-356 (http_client_bypasses_proxy_for_loopback) only checks that loopback bypasses an unreachable proxy; removing the custom proxy branch in build_http_client_with_env would still pass. Add test coverage verifying non-loopback proxy routing and no_proxy handling.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
