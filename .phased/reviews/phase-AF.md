# Phase AF review

Range: `a367710c342d50460625be6172813ddb1ba751e1..9c632121486601938d3daea0277f272023246de8`

## Independent pass

### Findings

1. **`crates/orrery-core/src/mcp.rs:515-525` (`resolve_stdio_command_with_pathext` + `is_executable_regular_file` at `mcp.rs:463-476`) — `new defect`**
   - **Trigger:** On Windows (`#[cfg(not(unix))]`), resolving a bare command (e.g. `npx`, `yarn`, `pnpm`) when a `PATH` directory contains both an extensionless POSIX shell shim (`npx`, installed alongside `npx.cmd` by npm) and `npx.cmd` (or `tool` and `tool.exe`).
   - **Effect:** `exact = entry.join(command)` is checked before iterating `PATHEXT` extensions, and `is_executable_regular_file` returns `true` for any regular file on non-Unix. Resolution therefore returns the extensionless POSIX shim and breaks `'search` without trying `.COM`/`.EXE`/`.BAT`/`.CMD`, causing Windows process spawn to fail. Additionally, the `PATHEXT` filter at `mcp.rs:503` (`!ext.is_empty() && ext.starts_with('.')`) accepts degenerate `ext == "."` and entries containing path separators (`/` or `\`).

2. **`crates/orrery-core/src/stream_log.rs:602-669` (`LogFollower::poll`) — `new defect`**
   - **Trigger:** Log rotation occurs (`rotated == true`), `poll()` drains the old inode and appends intermediate rotated files (`1..k` or `1..10`) into `self.partial`, and then `File::open(&self.path)` returns `Err(NotFound)` (e.g. writer is mid-rotation between rename and creating the new `live_stream.log`) or another I/O error.
   - **Effect:** `self.file` and `self.ino` are only updated inside the `Ok(mut file)` branch (`stream_log.rs:650-660`). On `NotFound`, `poll()` returns the drained lines while keeping `self.file` pointing at the old rotated inode, so the next `poll()` sees `rotated == true` again and re-reads all intermediate rotated files into `self.partial`, duplicating their lines.

3. **`crates/orrery-core/src/docker.rs:1377-1407` (`BollardContainerBackend::run_to_completion`) — `new defect`**
   - **Trigger:** `on_output(line)` returns `Err` (e.g. `LiveStreamHub` writer stopped) while `stdin` exceeds the attach pipe/socket buffer and the container emits output before finishing reading `stdin`.
   - **Effect:** `tokio::join!(writer, reader)` waits for `writer` to finish even after `reader` returns `Err`. Because `reader` has stopped draining container stdout/stderr, the container can block writing output while `writer` blocks writing `stdin`, hanging until the outer `CliContainerDriver` timeout fires and masking the `on_output` error as a timeout.

4. **`crates/orrery-core/tests/live_docker.rs:204-299` (`live_cli_driver_reads_workspace_readonly`) — `test defect`**
   - **Trigger:** `WorkspaceMount::ReadOnly` accidentally mounts `/workspace` read-write while still shadowing `/workspace/.orrery`.
   - **Effect:** The container script verifies that `/workspace/.orrery/project.toml` is not readable and `/workspace/marker.txt` is readable, but never attempts to write inside `/workspace` to prove the mount is read-only. The test passes even if the `:ro` mount option is broken.

5. **`crates/orrery-core/tests/live_mcp.rs:43-53` (`live_stdio_list_and_call`) — `test defect`**
   - **Trigger:** Running `live_stdio_list_and_call` against a live stdio MCP server whose first advertised tool (`tools[0]`) requires arguments.
   - **Effect:** The test unconditionally calls `&tools[0].name` with `json!({})` and now asserts `!tool_result_is_error(&val)`. Any MCP server whose first tool has required parameters returns `isError: true` and fails the test.

### What was traced & what was not checked
- **Traced:** Full diffs of all 11 changed code/test files (`config.rs`, `docker.rs`, `llm.rs`, `mcp.rs`, `plan.rs`, `stream_log.rs`, `live_docker.rs`, `live_engine.rs`, `live_keyring.rs`, `live_llm.rs`, `live_mcp.rs`); verified `catalog_entries` classification and idempotency; `ContainerHardening` default/custom mapping and `ContainerSpec` call sites; `CliContainerDriver` stream error propagation and `BollardContainerBackend::remove` idempotency on 404; `LogWriter::record_error` once-per-hub broadcast and `flush()` error clearing; `prune_raw_runs` sequence tie-breaking; `parse_fence_open` CommonMark backtick info-string rule; sensitive data scan across all diffs; ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace --lib` (all passed).
- **Not checked:** Live integration tests (`crates/orrery-core/tests/live_*.rs`) were not executed against live Docker, OS keyring, LLM endpoints, or MCP servers; Windows runtime behavior of `resolve_stdio_command` was analyzed statically on Linux; no UI layout code changed in this phase.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step execution & scope compliance
- All 6 Phase AF steps (`STEP 203`–`STEP 208`, `TASK-0132`–`TASK-0137`) completed with zero deferrals and zero amendments.
- Every step stayed strictly within `ALLOWED_FILES` and `FORBIDDEN_SCOPE`.
- All `POST_GATE` checks pass (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --lib`, and `cargo clippy -p orrery-core --all-targets --features live-backends --locked -- -D warnings`).

### Contract gaps & deviations
- **STEP 207 (`Tests:` spec typo, non-blocking):** `STEP 207` `Tests:` stated that `ws-tool.EXE` inside `project_root` returns `Err(Error::Validation { .. })`, whereas `resolve_stdio_command` returns `Err(Error::Security { .. })` (`mcp.rs:588`). The test correctly asserts `Error::Security { .. }`.
- **No unmet contract items** across `STEP 203`–`STEP 208`; however, three plan-specified contracts left edge-case gaps captured in the independent pass (not withdrawn).

### Origin & tracker mapping for independent findings
1. **`mcp.rs:515-525` (`BUG-0068`, medium)** — Origin: `plan` (`STEP 207` explicitly specified checking exact `command` before `PATHEXT` extensions and filtering by `ext.starts_with('.')`).
2. **`stream_log.rs:602-669` (`BUG-0069`, medium)** — Origin: `coder` (`STEP 206` left `self.file`/`self.ino` unchanged on transient `NotFound` after draining old inode + intermediate rotated files).
3. **`docker.rs:1377-1407` (`BUG-0070`, low)** — Origin: `coder` (`STEP 207` used `tokio::join!(writer, reader)` without cancelling `writer` on `reader` error).
4. **`tests/live_docker.rs:204-299` (`TASK-0138`, low)** — Origin: `plan` (`STEP 205` omitted a write-denial check inside `/workspace`).
5. **`tests/live_mcp.rs:43-53` (`TASK-0139`, low)** — Origin: `plan` (`STEP 205` required `!tool_result_is_error(&val)` on `tools[0]` with `json!({})`).

### `Advances:` items status
- Ready to close: `TASK-0088`, `TASK-0089`, `BUG-0009`, `BUG-0010` (follow-up `BUG-0069`), `TASK-0003` (follow-up `BUG-0070`), `TASK-0001` (follow-up `BUG-0068`), `BUG-0052`.

## Handoff

- **Verdict:** PASS WITH FINDINGS (0 regressions, 0 high/critical; 2 medium, 3 low filed as pending).
- **Medium (fix next phase):**
  - `BUG-0068` (`orrery_core`): `resolve_stdio_command_with_pathext` exact-match shadows `PATHEXT` shims on Windows (`npx` vs `npx.cmd`) and accepts degenerate/separator `PATHEXT` entries (`mcp.rs:498-525`).
  - `BUG-0069` (`orrery_core`): `LogFollower::poll` duplicates intermediate rotated files if `File::open` returns `NotFound` mid-rotation (`stream_log.rs:602-669`).
- **Low (backlog / fold in):**
  - `BUG-0070` (`orrery_core`): `BollardContainerBackend::run_to_completion` `tokio::join!` does not cancel `writer` on `on_output` error (`docker.rs:1377-1407`).
  - `TASK-0138` (`orrery_core`): `live_cli_driver_reads_workspace_readonly` does not attempt a `/workspace` write to prove `:ro` (`tests/live_docker.rs:204-299`).
  - `TASK-0139` (`orrery_core`): `live_stdio_list_and_call` fails if `tools[0]` requires arguments (`tests/live_mcp.rs:43-53`).
- **Deferred steps to re-split:** None (0 deferrals, 0 amendments in Phase AF).
- **User decisions:**
  - Approve closing Phase AF `Advances:` items (`TASK-0088`, `TASK-0089`, `BUG-0009`, `BUG-0010`, `TASK-0003`, `TASK-0001`, `BUG-0052`), or keep `TASK-0001` open until `BUG-0068` lands.
  - Note: live-backend tests were compile/clippy-checked only, not executed against live services.
