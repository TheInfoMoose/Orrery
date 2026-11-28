# Phase AC review

Range: `bd4a1906ecfecde7746bcdae4fa018798c7e54e7..7697ed62a24760fb474181f2c3be763d01dcb34d`

## Independent pass

### Traced
- `crates/orrery-core/src/docker.rs`: `DockerComposeCli` redactor attachment (`OnceLock`) and stderr redaction; `DockerInferenceControl` `unload_timeout` (default 30s) and `attach_redactor` delegation; `ResourceManager::end_stage` and `ResourceManager::shutdown` best-effort cleanup returning first error; `BollardContainerBackend::run_to_completion` cleanup on `attach_container` / `start_container` failure; all added unit tests.
- `crates/orrery-core/src/engine.rs`: `WorkflowEngine::run` calling `gatekeeper.shutdown()`; `Backends::live` using `DockerComposeCli::new()`; `build_engine` attaching `redactor` to `inference_control`; added unit tests.
- `crates/orrery-core/src/llm.rs`: `SseItem::Error` parsing and abort in `ResponseStreamProcessor`; `TurnState::finish_response` preserving assistant message before no-tool-call reprompt; `tool_result_is_error` handling in MCP tool execution; HTTP non-2xx bounded error body reading and transient 429/502/503/504 retry loop; added unit tests.
- `crates/orrery-core/src/mcp.rs`: `McpTransport::shutdown` trait method; `McpGatekeeper::shutdown` best-effort loop returning first error; `RmcpTransport` `peer` extraction, `service` mutex, `stderr_task` tracking, `shutdown()`, and `Drop` abort; added unit test.
- `crates/orrery-core/src/plan.rs`: step count test assertion updated `187 -> 191`.
- Checked all changed hunks for sensitive data (none found; all test URLs, tokens, and container names use placeholders).

### Findings

1. **`crates/orrery-core/src/llm.rs:1246-1250`** — `new defect`
   - **Trigger:** An upstream proxy or inference endpoint returns a transient HTTP status (`429`/`502`/`503`/`504`) and stalls or trickles the response body on an attempt that will be retried (`attempt <= MAX_TRANSIENT_HTTP_RETRIES`).
   - **Effect:** `read_bounded_error_body(candidate, self.idle_timeout).await` runs unconditionally before the retry check, blocking for up to `idle_timeout` (default 300s) to read up to 4 KiB of body that is immediately discarded before the backoff sleep. Checking `is_transient_http_status(status) && attempt <= MAX_TRANSIENT_HTTP_RETRIES` first avoids stalling on discarded retry bodies.

2. **`crates/orrery-core/src/engine.rs:415-425`** — `new defect`
   - **Trigger:** `self.ctx.resources.shutdown().await` returns `Err` AND `self.ctx.stream.emit(...)` on line 416 returns `Err` (e.g., log I/O failure or redactor error).
   - **Effect:** The `?` on line 418 returns early before `self.ctx.gatekeeper.shutdown().await` (line 420) runs, skipping MCP transport shutdown and leaking MCP child processes (line 421 uses `let _ =` for the MCP notice, but line 416 still propagates `?`).

3. **`crates/orrery-core/src/mcp.rs:695-705`** — `new defect`
   - **Trigger:** `RmcpTransport::shutdown()` is called while a stdio MCP server child process hangs or ignores stdin EOF / shutdown.
   - **Effect:** `svc.cancel().await` has no outer timeout wrapper (unlike `stderr_task` below it, which uses a 2s timeout, and `connect_with_stream` / `list_tools`, which use `MCP_CONNECT_TIMEOUT`). Unless `rmcp`'s internal `cancel()` strictly bounds child teardown in all failure modes, a wedged MCP server can block `gatekeeper.shutdown().await` and `WorkflowEngine::run` indefinitely.

4. **`crates/orrery-core/src/docker.rs:142-145, 210-212`** — `new defect`
   - **Trigger:** A `DockerComposeCli` / `DockerInferenceControl` instance is reused across more than one `build_engine` call (e.g., reloading config with new keychain secrets).
   - **Effect:** `OnceLock::set` silently discards subsequent redactors (`let _ = self.redactor.set(redactor)`), pinning compose stderr redaction to the first session's `SecretRedactor`. Currently latent in `Backends::live` (which constructs a fresh `DockerComposeCli` per call), but fragile if `Backends` is reused.

5. **`crates/orrery-core/src/llm.rs:4554-4642`** — `test defect`
   - **Trigger:** Regression removing the 4 KiB `MAX_HTTP_ERROR_BODY_BYTES` cap or breaking retry exhaustion (`MAX_TRANSIENT_HTTP_RETRIES`).
   - **Effect:** `http_non_2xx_surfaces_bounded_body_and_retries_transient_statuses` only sends a 13-byte body (`"invalid model"`) and only tests 1 transient 503 followed by 200 OK (2 attempts). It never asserts body truncation above 4096 bytes or exhaustion after `MAX_TRANSIENT_HTTP_RETRIES + 1` consecutive transient errors.

6. **`crates/orrery-core/src/mcp.rs:1858-1920` and `crates/orrery-core/src/engine.rs:8593-8668`** — `test defect`
   - **Trigger:** Regression in `RmcpTransport::shutdown()` or `RmcpTransport::drop()` (e.g., failing to cancel `RunningService` or failing to abort `stderr_task` on failed handshake / shutdown).
   - **Effect:** Both new shutdown tests exercise mock transports (`ShutdownMockTransport`, `RecordingShutdownTransport`); no unit test exercises `RmcpTransport::shutdown()` or `Drop` directly.

### Not checked
- Did not run `cargo test` or live Docker/MCP integration tests (`live_engine.rs`, `live_mcp.rs`).
- Did not inspect `rmcp` crate source in Cargo registry to verify whether `RunningService::cancel()` has an internal timeout for hung stdio child processes.
- No UI / `.slint` / TUI files were changed in this phase; UI layout checks not applicable.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step compliance
- **STEP 188** (`crates/orrery-core/src/plan.rs`): Met in full.
- **STEP 189** (`crates/orrery-core/src/docker.rs`, `BUG-0037`): Met in full (`INFERENCE_UNLOAD_TIMEOUT`, `with_unload_timeout`, best-effort `end_stage`/`shutdown`, `Created` container cleanup on attach/start failure, and all 4 tests).
- **STEP 190** (`crates/orrery-core/src/llm.rs`, `BUG-0040`): Met against contract text (reprompt role alternation, SSE `{"error": ...}` abort, MCP `isError` handling, bounded non-2xx bodies + transient retries, and all 4 tests). See findings #1 and #5 below.
- **STEP 191** (`crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/engine.rs`, `BUG-0041`): Met against contract text (active `SecretRedactor` wired into `DockerComposeCli`, `RmcpTransport` `stderr_task` tracking + `shutdown()` + `Drop`, `McpGatekeeper::shutdown()`, `WorkflowEngine::run` calling `self.ctx.gatekeeper.shutdown().await` — contract text wrote `self.ctx.mcp` instead of `self.ctx.gatekeeper`, coder used the real field name). See findings #2, #3, #4, #6 below.
- **Deferrals / Amendments:** None in Phase AC (0 deferred steps, 0 amendments).
- **Unrequested changes:** None.

### Finding origins & tracker mapping
1. Finding #1 (`llm.rs:1246-1250`, reading error body before retry check): origin `coder` -> filed `BUG-0059` (`low`, `orrery_core`).
2. Finding #2 (`engine.rs:415-425`, `?` on inference shutdown notice before `gatekeeper.shutdown()`): origin `coder` (interacting with pre-existing `?` on line 418) -> filed `BUG-0060` (`low`, `orrery_core`).
3. Finding #3 (`mcp.rs:695-705`, `svc.cancel().await` without outer timeout): origin `plan` (STEP 191 prescribed `svc.cancel().await` without timeout while specifying 2s timeout on `stderr_task`) -> filed `BUG-0060` (`low`, `orrery_core`).
4. Finding #4 (`docker.rs:142-145, 210-212`, `OnceLock` ignores subsequent `attach_redactor` calls): origin `plan` (STEP 191 explicitly prescribed `OnceLock`) -> filed `BUG-0061` (`low`, `orrery_core`).
5. Finding #5 (`llm.rs:4554-4642`, missing >4096-byte truncation and retry exhaustion assertions): origin `plan` (STEP 190 test spec only required 13-byte 400 and single 503->200) -> filed `BUG-0059` (`low`, `orrery_core`).
6. Finding #6 (`mcp.rs` / `engine.rs`, no direct `RmcpTransport::shutdown` or `Drop` unit test): origin `plan` (STEP 191 only specified mock-transport tests) -> filed `BUG-0060` (`low`, `orrery_core`).

### `Advances:` items ready to close
- `BUG-0037` (STEP 189)
- `BUG-0040` (STEP 190)
- `BUG-0041` (STEP 191)

## Handoff

- **Verdict:** PASS WITH LOW FOLLOW-UPS (0 regressions, 0 high/medium blockers, 0 deferrals/amendments; all 4 steps met contracts).
- **Pending items filed (all `low`, `orrery_core`):**
  - `BUG-0059`: Skip reading discarded non-2xx body before transient HTTP retry; add >4 KiB truncation & retry-exhaustion assertions (`llm.rs`).
  - `BUG-0060`: Make inference-shutdown notice non-fatal before `gatekeeper.shutdown()`, bound `RmcpTransport::shutdown` `svc.cancel()` with timeout, and add direct `RmcpTransport` shutdown/drop test (`engine.rs`, `mcp.rs`).
  - `BUG-0061`: Replace `OnceLock` in `DockerComposeCli` so `attach_redactor` updates on reuse (`docker.rs`).
- **Deferred steps to re-split:** None.
- **Decisions for user:** Confirm closing `BUG-0037`, `BUG-0040`, and `BUG-0041` (pending `approved`).
