# Security and Testing

This guide documents Orrery's security model, CI gates and scheduled security audits, and procedures for running live-backend integration tests.

## Security

### Secrets in OS Keychain Only

API keys and bearer tokens are never stored in `.orrery/` config files or read from plaintext fallback files.

Store a credential in the OS keychain:

```bash
orrery secret set --service <SERVICE> --account <ACCOUNT>
```

Remove a credential from the OS keychain:

```bash
orrery secret delete --service <SERVICE> --account <ACCOUNT>
```

`OsKeyringStore` uses D-Bus Secret Service first and falls back to Linux kernel `keyutils` on headless hosts. Kernel keyrings do not survive reboot, so re-run `orrery secret set` after a reboot on headless machines.

Config validation rejects embedded secret patterns (`sk-`, `Bearer `, `AIza`, `ghp_`, `xox`) in configured hook/gate arguments and config fields. `SecretRedactor` scrubs all registered secrets and token patterns from live-stream events and log files.

### MCP Gatekeeper and Path Scope

Agents can only call MCP tools permitted by their role's `allowed_mcp_tools` list. Tools listed in a server's `write_tools` configuration have their path arguments validated against the project root and any orchestrator-assigned `write_scope` before execution.

### `.orrery/` Mask for `AgentCli` Containers

When an `AgentCli` container mounts the project workspace at `/workspace`, Orrery bind-mounts an empty read-only directory over `/workspace/.orrery` so containerized CLI agents cannot read or modify `.orrery/` configuration, checkpoints, or role prompts.

### `AgentCli` Guardrails and Residual Risks (§5.7.2)

- **Guardrails:** The MCP gatekeeper does not see a CLI agent's built-in tools. Guardrails are `workspace_mount`, container isolation, memory and time limits, and the tool configuration shipped inside the container image.
- **Residual risk (Docker socket):** Secrets are injected as an environment variable at container creation time and the container is removed when the stage ends. Anyone with Docker socket access can inspect container environment variables while a container runs (Docker socket access is already root-equivalent).
- **Residual risk (`.git/hooks`):** A `ReadWrite` mount (`--mount rw`) can write `.git/hooks`, which the host executes on the next `git` command.

### `cargo_cache_dir` Path Validation and Symlink Containment

When an `AgentCli` agent sets `cargo_cache_dir`, Orrery enforces both lexical path validation (on config save/load and before container launch) and runtime symlink-safe directory preparation (only when `workspace_mount = ReadWrite`):

- **Lexical validation rejects:**
  - Empty paths or non-UTF-8 paths.
  - Any `:` character (prevents corrupting Docker `host:container` bind-mount syntax) or any control character (`\0`, `\n`, `\r`, `\x1b`, `\x7f`, etc.).
  - Relative paths or any `..` parent-traversal component.
  - Filesystem root `/`.
  - Top-level system directories: `/etc`, `/usr`, `/var`, `/boot`, `/proc`, `/sys`, `/dev`, `/root`, `/bin`, `/sbin`, `/lib`, `/lib64`, and `/run`.
  - Bare `/tmp` (subdirectories such as `/tmp/orrery-cache` are permitted).
  - `/home` or `/home/<user>` roots (subdirectories such as `/home/testuser/.cache/cargo-build/orrery` are permitted).
  - Any path containing a `.ssh` or `.gnupg` component.
- **Runtime symlink-safe preparation (`ReadWrite` mounts only):**
  1. Walks path components from `/` with `symlink_metadata` to find the deepest existing prefix; rejects dangling symlinks or non-directory ancestors before creating any directory.
  2. Canonicalizes the deepest existing prefix, appends any not-yet-created trailing components, and re-runs lexical validation before calling `create_dir_all`.
  3. Creates missing directories, canonicalizes the final directory, re-runs lexical validation, and bind-mounts the canonical host path read-write at `/orrery/cargo-cache`.

## CI Gates and Security Audits

`.github/workflows/ci.yml` runs on Ubuntu x86_64 with Rust `1.101.0` (`rustfmt`, `clippy`, `llvm-tools-preview`), `cargo-deny`, `cargo-llvm-cov`, `libdbus-1-dev`, and `pkg-config`.

On every push to `main` and every pull request, the `gates` job runs 7 checks (which you can run locally from the repository root):

1. Formatting check:

```bash
cargo fmt --all -- --check
```

2. Clippy lints:

```bash
cargo clippy --workspace --all-targets --locked -- -D warnings
```

3. Workspace tests:

```bash
cargo test --workspace --locked
```

4. Dependency and advisory check:

```bash
cargo deny --locked check
```

5. Live-backends compile check (CI does not execute live-backend tests because they require real backends):

```bash
cargo check -p orrery-core --all-targets --features live-backends --locked
```

6. Line coverage check:

```bash
cargo llvm-cov --workspace --locked --fail-under-lines 80
```

7. Release build:

```bash
cargo build --release --workspace --locked
```

In addition, the `security-audit` job runs `cargo deny --locked check` against the live RustSec advisory database and crates.io index on a weekly Monday `06:00 UTC` schedule (`cron: '0 6 * * 1'`) and on manual `workflow_dispatch` triggers, using minimal Rust `1.101.0` and `cargo-deny`.

## Live-Backend Tests

Live-backend integration tests live in `crates/orrery-core/tests/live_*.rs` behind the `live-backends` feature flag and are not run in the default test gate.

### Running `live_docker`

Start in the Orrery repository root with Docker Engine running and accessible to your user.

1. Pull the container image:

```bash
docker pull busybox:1.37
```

Expected end state: `busybox:1.37` is available in the local Docker image cache.

2. With `busybox:1.37` pulled, stay in the repository root and create the idle test container (`trap exit TERM` is required because `sh` as PID 1 ignores `SIGTERM`, which would otherwise force `docker stop` to wait out its 10-second grace period):

```bash
docker create --name orrery-live-test busybox:1.37 sh -c 'trap exit TERM; while :; do sleep 1; done'
```

Expected end state: container `orrery-live-test` exists in the `created` state.

3. Validation: with `orrery-live-test` created, stay in the repository root and run `live_docker`:

```bash
ORRERY_LIVE_IMAGE=busybox:1.37 ORRERY_LIVE_CONTAINER=orrery-live-test cargo test -p orrery-core --locked --features orrery-core/live-backends --test live_docker
```

Expected end state: `live_docker` passes with exit code `0` and leaves `orrery-live-test` stopped.

### Running the Full Live-Backend Suite

Start in the Orrery repository root with Docker running (`orrery-live-test` created), an active OS keychain session, and the environment variables below exported for your live backends.

1. Store the cloud LLM API key in the OS keychain (using the default service `orrery.test.cloud` and account `testuser`, or the overrides in `ORRERY_LIVE_CLOUD_KEYCHAIN_SERVICE` / `ORRERY_LIVE_CLOUD_KEYCHAIN_ACCOUNT`):

```bash
orrery secret set --service orrery.test.cloud --account testuser
```

Expected end state: the cloud API key is stored in the OS keychain.

2. If your StreamableHttp MCP server requires bearer authentication, store its token under the `(service, account)` pair set in `ORRERY_LIVE_MCP_HTTP_KEYCHAIN_SERVICE` and `ORRERY_LIVE_MCP_HTTP_KEYCHAIN_ACCOUNT` (staying in the repository root):

```bash
orrery secret set --service orrery.test.mcp --account testuser
```

Expected end state: the HTTP MCP token is stored in the OS keychain.

3. Validation: with all required environment variables exported and credentials stored, stay in the repository root and run the full live-backend suite:

```bash
cargo test --workspace --locked --features orrery-core/live-backends
```

Expected end state: all live-backend integration tests pass with exit code `0`.

### Environment Variables and Keychain Setup

- `live_keyring`: Uses the OS keychain directly (service `orrery.test`, account `testuser`); requires an active D-Bus Secret Service session or kernel `keyutils`. The unit test `security::tests::os_keyring_store_constructed_from_keyutils_exercises_store_ops` runs under the same feature and requires kernel `keyutils`, which Docker's default seccomp profile blocks.
- `ORRERY_LIVE_IMAGE`: Small container image with `/bin/sh`, such as `busybox:1.37` (`live_docker`).
- `ORRERY_LIVE_CONTAINER`: Existing idle container (`orrery-live-test`) that Orrery starts and stops (`live_docker`).
- `ORRERY_LIVE_MCP_CMD`: Executable name or command for a stdio MCP server (`live_mcp`).
- `ORRERY_LIVE_MCP_TOOL` and `ORRERY_LIVE_MCP_ARGS`: Tool name on that server and a JSON object of arguments (default `{}`), used by `live_stdio_call_with_merged_args` (`live_mcp`); the test adds the `orrery` object and asserts the result is not an error.
- `ORRERY_LIVE_MCP_HTTP_URL`: StreamableHttp MCP server endpoint URL (for example `https://mcp.example.com/mcp`) for `live_streamable_http_list_tools` (`live_mcp`).
- `ORRERY_LIVE_MCP_HTTP_KEYCHAIN_SERVICE` and `ORRERY_LIVE_MCP_HTTP_KEYCHAIN_ACCOUNT`: Optional OS keychain `(service, account)` pair providing a bearer token for `live_streamable_http_list_tools` (`live_mcp`).
- `ORRERY_LIVE_LLM_URL` and `ORRERY_LIVE_LLM_MODEL`: OpenAI-compatible local server URL (for example `http://127.0.0.1:8080`) and model ID (`live_llm` and `live_engine`).
- `ORRERY_LIVE_CLOUD_URL` and `ORRERY_LIVE_CLOUD_MODEL`: Full chat-completions URL (for example `https://api.example.com/v1/chat/completions`) and model ID for `live_cloud_api_turn` (`live_llm`).
- `ORRERY_LIVE_CLOUD_KEYCHAIN_SERVICE` and `ORRERY_LIVE_CLOUD_KEYCHAIN_ACCOUNT`: Optional OS keychain `(service, account)` overrides for `live_cloud_api_turn` (`live_llm`), defaulting to `orrery.test.cloud` and `testuser`.
