# Orrery

Orrery is a Linux workflow orchestrator that executes stepped Markdown implementation plans across multi-stage agent pipelines (orchestrator, implementer, and validator stages). It coordinates local `llama.cpp` inference servers, containerized CLI agents, cloud chat-completion APIs, and Model Context Protocol (MCP) tool servers through an interactive terminal UI (TUI) or a headless CLI.

## Requirements

- **Operating system:** Linux on x86_64 (`x86_64-unknown-linux-gnu`) is the tested platform. `aarch64-unknown-linux-gnu` is dependency-checked by `cargo deny` only and is untested. macOS and Windows are not supported yet (planned).
- **Rust toolchain:** Rust `1.101.0` or newer (workspace `rust-version`), edition `2024`.
- **Host build packages:** `libdbus-1-dev` and `pkg-config` (required to link D-Bus Secret Service support).
- **OS keychain:** A D-Bus Secret Service daemon on desktop sessions, or Linux kernel `keyutils` on headless hosts, for storing API keys and tokens.
- **Docker (optional):** Docker Engine (used by `AgentCli` agents and live-backend tests). Orrery honors `DOCKER_HOST`; rootless Docker and Podman are untested.
- **Local inference server (optional):** An OpenAI-compatible `llama.cpp` server (`llama-server`) when running `LocalModel` agents.

## Build

Start in the root directory of a cloned Orrery repository.

1. Install the required host development packages (Debian/Ubuntu shown; directory unchanged):

```bash
sudo apt install libdbus-1-dev pkg-config
```

Expected end state: `libdbus-1-dev` and `pkg-config` are installed on the host.

2. With the host packages installed, stay in the repository root and build the release binary:

```bash
cargo build --workspace --locked --release
```

Expected end state: the compiled binary is written to `target/release/orrery`.

3. Validation: with the release build complete, stay in the repository root and run the workspace test suite:

```bash
cargo test --workspace --locked
```

Expected end state: all workspace tests pass with exit code `0`.

4. Validation: with tests passing, stay in the repository root and verify the built binary prints its version:

```bash
./target/release/orrery --version
```

Expected end state: `orrery` prints its version string and exits with code `0`.

5. With the binary verified, install `target/release/orrery` onto `$PATH` (directory unchanged). Ensure `~/.local/bin` exists:

```bash
mkdir -p ~/.local/bin
```

Expected end state: `~/.local/bin` exists.

6. Copy the compiled binary into `~/.local/bin` (still in the repository root):

```bash
cp target/release/orrery ~/.local/bin/orrery
```

Expected end state: `~/.local/bin/orrery` is executable.

7. If `~/.local/bin` is not already on `$PATH`, add it to your shell startup file (such as `~/.bashrc` or `~/.profile`) and reload your shell, or export it for the current session:

```bash
export PATH="$HOME/.local/bin:$PATH"
```

Expected end state: `~/.local/bin` is included in `$PATH`.

8. Validation: confirm `orrery` resolves on `$PATH`:

```bash
orrery --version
```

Expected end state: `orrery` prints its version string without a relative path prefix.

## Quickstart

Start in the root directory of the target project you want to orchestrate, with `orrery` on `$PATH`, a stepped Markdown plan (for example `STEPPED_IMPLEMENTATION_PLAN.md`) in that directory, and an OpenAI-compatible `llama.cpp` server listening at `http://127.0.0.1:8080`.

1. Initialize `.orrery/` with the default 3-stage template (directory unchanged; `orrery init` exits with code `1` if `.orrery/project.toml` already exists—move `.orrery/` aside to start over):

```bash
orrery init --name my-service
```

Expected end state: `.orrery/` is created with `project.toml`, default roles, and skills.

2. With `.orrery/` initialized, stay in the target project root and register the local `llama.cpp` inference server:

```bash
orrery inference add --id coder-14b --endpoint http://127.0.0.1:8080
```

Expected end state: `coder-14b` is registered in `.orrery/project.toml`.

3. With `coder-14b` registered, stay in the target project root and register a `LocalModel` agent backed by it:

```bash
orrery agent add-local-model \
  --id local-coder \
  --name "Local Coder" \
  --inference coder-14b \
  --model Qwen2.5-Coder-14B-Instruct-Q4_K_M
```

Expected end state: `.orrery/agents/local-coder.toml` is created.

4. With `local-coder` created, stay in the target project root and assign it to stage 0 (orchestrator):

```bash
orrery workflow assign 0 local-coder
```

Next, assign `local-coder` to stage 1 (coder):

```bash
orrery workflow assign 1 local-coder
```

Next, assign `local-coder` to stage 2 (validator):

```bash
orrery workflow assign 2 local-coder
```

Expected end state: stages 0, 1, and 2 in `.orrery/project.toml` all reference `local-coder`.

5. With stages assigned, stay in the target project root and ingest the stepped implementation plan. Pass `--marker` to match your plan's step heading prefix (`"## Step "` is the default; use `"### STEP "` if your plan uses level-3 uppercase headings):

```bash
orrery ingest STEPPED_IMPLEMENTATION_PLAN.md --marker "## Step "
```

Expected end state: `plan_path` and `step_marker` are saved in `.orrery/project.toml` and the parsed step list is ready.

6. Validation: with the plan ingested, stay in the target project root and inspect the configured workflow:

```bash
orrery workflow show
```

Expected end state: the configured stages, assigned agents, and plan path are printed with no validation errors.

7. With the workflow verified, stay in the target project root and run one plan step headlessly (or run `orrery` with no subcommand to launch the TUI):

```bash
orrery run
```

Expected end state: the step finishes as `Passed` (exit code `0`), is deferred (exit code `4` in `Run` mode), or pauses awaiting an operator decision (exit code `3`, printing the reason and the next commands).

8. Validation: after `orrery run` returns, stay in the target project root and check workflow and step status:

```bash
orrery status
```

Expected end state: the current step state and checkpoint summary are printed.

9. Validation: inspect the latest redacted live-stream log entries (directory unchanged):

```bash
orrery logs --tail 50
```

Expected end state: up to 50 recent redacted events from `.orrery/logs/live_stream.log` are printed.

10. If a step pauses awaiting an operator decision (exit code `3`), record one decision from the target project root:

Approve the step:

```bash
orrery approve
```

Or reject the step with feedback:

```bash
orrery reject --feedback "needs test coverage"
```

Or defer the step with a reason:

```bash
orrery defer --reason "re-plan at phase review"
```

Expected end state: the operator decision is recorded in `.orrery/checkpoints/workflow_state.toml`.

11. After recording an operator decision, stay in the target project root and resume execution:

```bash
orrery resume
```

Expected end state: Orrery applies the decision and continues the step or exits with code `0`, `3`, or `4` depending on the outcome.

## Documentation

- [CLI and Configuration](docs/cli-and-config.md) — Global and project layout, `AgentCli` `stream-json` decoding and `cargo_cache_dir`, hooks and gates, defer workflow and exit codes, roles/protocol/skills, `orrery config set` keys, `phase.toml` queues, and global profiles.
- [Terminal UI (TUI)](docs/tui.md) — Launching the TUI, keybindings and mouse controls, automatic reload and `F5` behavior, `Ingest` modal, `Settings` modal theme picker and catalog browser/editor, and merge-on-save persistence.
- [Themes](docs/themes.md) — RON theme discovery paths, size and symlink limits, `ThemeConfig` schema, CLI/TUI selection, and a minimal valid RON example.
- [Security and Testing](docs/security-and-testing.md) — OS keychain secrets, `SecretRedactor`, MCP gatekeeper, `AgentCli` container guardrails and `cargo_cache_dir` validation, CI gates and weekly security audits, and live-backend test procedures.
