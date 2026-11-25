## Problem Description
Audit [CORE-BUG-01 / TEST-02] (verified): DockerInferenceControl::new (crates/orrery-core/src/docker.rs:210) and HttpChatDriver::new (crates/orrery-core/src/llm.rs:689) use `reqwest::Client::new()` without loopback proxy bypass (and RmcpTransport at mcp.rs:627 uses rmcp's default reqwest client). In proxied environments without NO_PROXY, local llama.cpp inference fails and 3 unit tests (`send_timeout_is_agent_error`, `stalled_stream_is_agent_error`, `external_server_never_started`) fail or hang.

## Reproduction Steps
1. Inspect `crates/orrery-core`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-core`
