## Problem Description
Audit [CORE-BUG-11 / CORE-BUG-12 / INC-01 / TEST-04] (verified): crates/orrery-core/src/llm.rs:924-937 drops `assistant_content` before pushing a `user` reprompt (consecutive user turns); `RawSsePayload` (515-520, 590-627) ignores `{"error": ...}` SSE payloads; `finish_response` (1058-1073) ignores `mcp::tool_result_is_error` (mcp.rs:139-144); non-2xx HTTP responses (1141-1147) discard response bodies and lack transient retry. Add mock-HTTP tests for these paths.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
