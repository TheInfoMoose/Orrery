## Problem Description
Phase AC review findings #1 and #5:
1. crates/orrery-core/src/llm.rs:1246-1250 reads up to 4 KiB of the error body with full idle_timeout (default 300s) before checking is_transient_http_status(status) && attempt <= MAX_TRANSIENT_HTTP_RETRIES, stalling retries if a failing 429/502/503/504 response hangs on body read. Check retry eligibility before reading the body.
2. crates/orrery-core/src/llm.rs:4554-4642 (http_non_2xx_surfaces_bounded_body_and_retries_transient_statuses) only sends a 13-byte error body and 1 transient 503 before 200 OK; add assertions for >4096-byte body truncation and retry exhaustion after MAX_TRANSIENT_HTTP_RETRIES + 1 attempts.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
