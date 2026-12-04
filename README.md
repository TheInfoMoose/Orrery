# Orrery

Orrery is a Linux workflow orchestrator that executes stepped Markdown implementation plans across multi-stage agent pipelines (orchestrator, implementer, and validator stages). It coordinates local `llama.cpp` inference servers, containerized CLI agents, cloud chat-completion APIs, and Model Context Protocol (MCP) tool servers through either an interactive terminal UI (TUI) or a headless CLI.

## Requirements

- **Operating system:** Linux on x86_64 (`x86_64-unknown-linux-gnu`) is the tested platform. `aarch64-unknown-linux-gnu` is dependency-checked by `cargo deny` only and is untested. macOS and Windows are not supported yet (planned).
- **Rust toolchain:** Rust 1.99.1 or newer (workspace `rust-version`), edition 2024.
- **Host build packages:** `libdbus-1-dev` and `pkg-config` (required to link D-Bus Secret Service support).
- **OS keychain:** A D-Bus Secret Service daemon on desktop sessions, or Linux kernel `keyutils` on headless hosts, for storing API keys and tokens.
- **Docker (optional):** Docker Engine (used by the live-backend tests). Orrery honors `DOCKER_HOST`; rootless Docker and Podman are untested.
- **Local inference server (optional):** An OpenAI-compatible `llama.cpp` server (`llama-server`) when running `LocalModel` agents.

## Build

Install the required host development packages (Debian/Ubuntu shown):

```bash
sudo apt install libdbus-1-dev pkg-config
```

Build and verify the workspace:

```bash
cargo build --workspace --locked --release
cargo test --workspace --locked
```

The compiled binary is placed at `target/release/orrery`. Print the installed binary version with `orrery --version`.

## Quickstart

Initialize a project, register the `coder-14b` inference server at `http://127.0.0.1:8080` and the `local-coder` agent, assign the agent to the workflow stages, ingest a plan, and run:

```bash
# 1. Initialize .orrery/ with the default 3-stage template
orrery init --name my-service
# (`orrery init` refuses a directory that already has `.orrery/project.toml` with exit 1; move `.orrery/` aside to start over.)

# 2. Register an existing llama.cpp inference server
orrery inference add --id coder-14b --endpoint http://127.0.0.1:8080

# 3. Register a local-model agent backed by coder-14b
orrery agent add-local-model \
  --id local-coder \
  --name "Local Coder" \
  --inference coder-14b \
  --model Qwen2.5-Coder-14B-Instruct-Q4_K_M

# 4. Assign the agent to stages 0 (orchestrator), 1 (coder), and 2 (validator)
orrery workflow assign 0 local-coder
orrery workflow assign 1 local-coder
orrery workflow assign 2 local-coder

# 5. Ingest a stepped implementation plan
orrery ingest STEPPED_IMPLEMENTATION_PLAN.md --marker "## Step "

# 6. Inspect the workflow configuration
orrery workflow show

# 7. Run one plan step headlessly (or run `orrery` with no subcommand for the TUI)
orrery run

# 8. When a step is awaiting an operator decision, approve, reject or defer it, then resume
orrery approve
orrery reject --feedback "needs test coverage"
orrery defer --reason "re-plan at phase review"
orrery resume

# 9. View redacted live-stream logs and check workflow status
orrery logs --tail 50
orrery status
```

When a step waits for an operator, `orrery run` and `orrery resume` print the reason and the next commands, and exit with code 3.

## TUI keys

Launch the TUI with `orrery` (or `orrery <PATH>`).

| Key / Input | Action |
| :--- | :--- |
| `Tab` / `BackTab` | Cycle focus: `TopMenu` → `StepsPanel` → `StageCanvas` → `LiveStream` → `FooterMenu` |
| `Left` / `Right` | `TopMenu` and `FooterMenu`: move between items |
| `Up` / `Down` | `StepsPanel`: move the step selection |
| `Left` / `Right`, `Up` / `Down` | `StageCanvas`: `Left` / `Right` move between stages; `Up` / `Down` move between the stage header and agent slots |
| `Delete` | `StageCanvas`: unassign the agent in the selected slot (not the header) |
| `Up` / `Down`, `PageUp` / `PageDown`, `End` | `LiveStream`: `Up` / `Down` scroll one row, `PageUp` / `PageDown` scroll 10 rows (`STREAM_PAGE_STEP`); long events wrap to the panel width, `End` returns to follow mode |
| `Up` / `Down` | Selector modal: move the choice; `Settings` and `Help` modals: scroll |
| `y` / `Enter`, `n` / `Esc` | Quit confirmation (shown by `q` while a workflow runs): `y` / `Enter` quits; `n` / `Esc` cancels |
| `Enter` / `Space` | Activate the focused control, open a role/agent selector, open the `Cycles` modal in `Loop` mode, or confirm a modal |
| `+` / `-` | Adjust the focused numeric control (`Cycles` in `Loop` mode, `Stages`) |
| `Esc` | Close the active modal or cancel text entry (in `Help` and `Settings`, `Esc`, `Enter`, or `q` close the modal) |
| `Ctrl+C` | Interrupt the running workflow cleanly (does nothing when idle; does not quit) |
| `m` | Toggle mouse capture (`[Mouse: ON\|OFF]`); turn off to use native terminal text selection in the live stream |
| `d` | While a step awaits the operator (or the `[Defer]` footer button, shown next to `[Approve]` / `[Reject]`): open the `Defer Step` modal; type a reason and press `Enter` to defer the step (an empty reason is ignored), or `Esc` to cancel |
| `q` | Quit when not editing text (prompts for confirmation while a workflow is running) |
| `?` | Open the Help modal |
| `r` | Run (when no run is in progress) |
| `a` / `x` | While a step awaits the operator: Approve, or open the `Reject Step` feedback modal |
| `s` | Open the `Settings` modal |
| `i` | Open the `Ingest` modal |
| `l` | Toggle `Mode` between `Loop` and `Run` |
| `c` | Open the `Cycles` modal (`Loop` mode) |
| `[` / `]` | Stages − / + |
| `1`–`5` | Focus `TopMenu`, `StepsPanel`, `StageCanvas`, `LiveStream`, `FooterMenu` |
| `F5` | Hard refresh: reload `project.toml`, the plan, `phase.toml` and the checkpoint from disk, and repaint the whole screen (while a run is in progress it only repaints; the reload is skipped) |
| Mouse left-click / wheel | Focus and activate controls via hit-testing; scroll the panel under the cursor (when mouse capture is on) |

The TUI also reloads from disk on its own: before each Run, and every 2 seconds while no run is in progress when `project.toml`, `phase.toml`, the checkpoint or the plan file has changed. A phase started or a step reset from the CLI shows up without restarting the TUI.

In the `Ingest` modal, `Tab` / `BackTab` switches between the plan path input and the step marker input.

In the `Settings` modal (`s`), press `t` to open the theme picker or press `r` (Roles), `a` (Agents), `m` (MCP servers), or `i` (Inference servers) to open the catalog browser. Inside the catalog browser, use `Up` / `Down` to select an entry, `a` (`[+ Add]`) or `e` (`[Edit]`) to open the editor modal, `d` (`[Remove]`) to remove a project entry, and `Esc` (`[Back]`) to return to `Settings`. Catalog entries that require credentials take OS keychain `(service, account)` secret references (stored via `orrery secret set`) rather than plaintext keys.

TUI config changes reload `project.toml` from disk and write back only the changed setting, so CLI or hand edits made while the TUI is open are kept.

## Project layout

```text
~/.config/orrery/                 # Global catalog (optional). Project files override by id.
├── roles/<role_id>.toml + .md
├── skills/<name>.md
├── profiles/<name>.toml
├── themes/<name>.ron
├── agents/<agent_id>.toml
├── inference.toml                # [[inference]] servers shared by every project
└── mcp/servers.toml

<project_root>/.orrery/
├── project.toml
├── phase.toml                                    # optional: this phase's run queue
├── roles/<role_id>.toml + .md
├── skills/<name>.md
├── themes/<name>.ron
├── agents/<agent_id>.toml
├── mcp/servers.toml
├── checkpoints/
│   ├── workflow_state.toml                       # WorkflowCheckpoint
│   └── step_001/round_02_stage_01_<agent_id>.toml # StampedReport
├── agent_io/<run_id>/<agent_id>/                 # AgentCli mounts: in/ (ro), out/ (rw), mask/ (empty, ro over /workspace/.orrery). Deleted after the stage.
└── logs/live_stream.log, .log.1, .log.2, raw/<run_id>/<agent_id>.jsonl
```

- `project.toml`: Workflow stages, `plan_path`, `step_marker`, `execution_mode` (`Run` or `Loop`), `validation_mode` (`Auto`, `Agents`, or `GateAndOperator`), `gate_tools` (with optional `[gate_args]`), `[hooks]` (each with optional `args`), `[[inference]]`, optional `[limits]`, and optional `theme`.
- `~/.config/orrery/inference.toml`: `[[inference]]` server entries shared by every project. A project's `[[inference]]` entry with the same `inference_id` overrides the global one.
- `roles/<role_id>.toml` + `.md`: Role kind (`Orchestrator`, `Implementer`, or `Validator`), allowed MCP tools (`<server>:<tool>` or `<server>:*`), Markdown system-prompt rules, and optional `skills` (skill names).
- `themes/<name>.ron`: Optional RON color palette definitions for the TUI; project themes override global themes with the same name.
- `agents/<agent_id>.toml`: Agent backend definition (`LocalModel`, `AgentCli`, or `CloudApi`).
- `mcp/servers.toml`: Configured `Stdio` and `StreamableHttp` MCP servers and their `write_tools` path-argument definitions.
- `checkpoints/`: Atomic workflow checkpoint (`workflow_state.toml`) and per-round stamped agent reports.
- `logs/`: Redacted JSON-lines event logs rotated across up to `limits.live_stream_max_files` files (default `3`, range `1..=10`; e.g., `live_stream.log`, `live_stream.log.1`, and `live_stream.log.2`). `logs/raw/<run_id>/<agent_id>.jsonl` keeps each AgentCli agent's raw, redacted output lines; each file is rotated once to `.jsonl.1` at `limits.live_stream_max_file_bytes`, and the newest 5 run dirs are kept.

AgentCli agents that print `--output-format stream-json` (agy and Claude Code) are decoded for the Live Stream: assistant text as plain lines, one tool-call line per tool call (the tool and its main argument, cut at 160 characters) and a one-line result. Any other line passes through unchanged. The raw lines stay in `logs/raw/`.

### Hook and gate arguments

Each hook and gate is called with its configured `args` merged with an `orrery` object (`project_name`, `run_id`, `step_number`, `step_title`, `plan_step_sha256`, `event`); `orrery` is a reserved key, and `args` cannot contain `null` (`neb:gate_run` below is an example gate tool name). The `orrery` object also carries `step_id`, and `item_id` when the queue sets one. Configured `args` are rejected if any string starts a token with an embedded secret pattern (`sk-`, `Bearer `, `AIza`, `ghp_`, `xox`).

```toml
[hooks.on_step_pass]
tool = "neb:git_commit_documented"
on_failure = "Halt"
args = { summary = "orrery step pass", dry_run = false }

[gate_args."neb:gate_run"]
profile = "ci"
```

```bash
orrery hook set pass neb:git_commit_documented --args '{"summary":"orrery step pass","dry_run":false}'
orrery gate args neb:gate_run '{"profile":"ci"}'
```

`orrery gate args <tool> '{}'` removes a gate's args; `gate set` drops args for tools no longer listed; `gate clear` clears them.

Defer sets a step aside and moves on. The operator decides it (`orrery defer --reason <TEXT>`, or `d` in the TUI); `on_retries_exhausted = "Defer"` decides it when retries run out; a start hook with `on_failure = "Defer"` decides it when the hook fails. Before the step becomes `Deferred` (`[»]` in the TUI), the `on_step_defer` hook runs with the reason in `orrery.defer_reason`; if that hook fails with `on_failure = "Halt"`, the step awaits the operator instead. `on_failure = "Defer"` is valid only on `on_step_start`. In `Run` mode a deferred step ends the run with exit code 4. In `Loop` mode the run moves on to the next pending step, and stops with exit code 3 once more than `limits.max_deferred_steps` steps were deferred in the run (`0`, the default, means no limit). `orrery reset --step <ID>` makes a deferred step pending again, and so does editing its block. When retries run out and the step awaits the operator instead, the reason ends with `; last failure: <note>` (the last gate or protocol failure, cut at 300 characters); `Approve` or `Reject` there grants a fresh round of retries, so a step whose gate can never pass needs `Defer`.

A commit hook on `on_step_pass` must treat "nothing new to commit" as success: a rerun after `orrery reset` can pass a step without new changes, and Orrery does not special-case it (BUG-0021).

### Roles, protocol and skills

Every agent's system prompt starts with an "Orrery protocol" section that Orrery generates from its report checks (allowed statuses for the role, required fields, and for the orchestrator the dispatch and pass rules), so rules files never repeat it. The rules file (`roles/<role_id>.md`) holds the role's scope and behavior; `orrery init` writes starting rules for the orchestrator, coder and validator. A skill is a markdown file `skills/<name>.md` (project, or the global catalog; project wins); a role lists skills by name, and each is appended to its rules under `# Skill: <name>`. A missing skill fails the run before any agent starts.

```toml
role_id = "reviewer"
display_name = "Reviewer"
kind = "Validator"
rules_file = "reviewer.md"
allowed_mcp_tools = []
skills = ["house-style"]
```

```bash
orrery role add --id reviewer --name Reviewer --kind validator --rules-file reviewer.md --skill house-style
orrery role skills coder repo-rules
```

`orrery role skills <ID> [NAME]...` sets an existing role's skills (passing no names clears them, and `orrery role show <ID>` lists them). In `Agents` validation mode, a failed gate routes back to the Implementer stage with the gate output.

### Project settings

`orrery config set <KEY> <VALUE>` updates one of the twelve settable project fields (`validation_mode`, `max_step_retries`, `max_concurrent_agents`, `on_retries_exhausted` (`await-operator` or `defer`), `limits.max_tool_calls`, `limits.model_idle_timeout_secs`, `limits.mcp_call_timeout_secs`, `limits.live_stream_ring_capacity`, `limits.live_stream_max_file_bytes`, `limits.live_stream_max_files` (`1..=10`, default `3`), `limits.max_deferred_steps`, `theme`) and validates before saving. `orrery config show [--json]` prints the project configuration plus every catalog entry marked `global`, `project`, or `project_overrides_global`. `config show` ends its project section with `limits (effective):`, the limits in force even when `project.toml` leaves them out.

```bash
orrery config set validation_mode agents
orrery config set limits.mcp_call_timeout_secs 1800
orrery config set limits.live_stream_max_files 5
orrery config set theme default
```

### Themes

TUI palettes can be customized with RON files placed in `~/.config/orrery/themes/<name>.ron` (global) or `.orrery/themes/<name>.ron` (project, overriding a global theme with the same name). When `theme` is unset or set to `default`, Orrery falls back to its built-in default palette. List discovered themes with `orrery theme list [--json]`, set the active theme with `orrery config set theme <name>`, or pick a theme interactively in the TUI `Settings` modal (`s` → `t`).

```bash
orrery theme list
orrery theme list --json
orrery config set theme <name>
```

### Phase queue

An optional `.orrery/phase.toml` defines an explicit run queue for the current phase with an optional `phase` label and `[[queue]]` entries (each with either `step` for a plan step ID or `user` for an operator item ID, an optional tracker `item`, and an optional `title` on `user` entries). The queue order is the run order and every other plan step is ignored; `item` reaches hooks and gates as `orrery.item_id`, and with no `phase.toml` the whole plan runs in file order.

A `user` entry (`StepKind::User`) runs no hooks, no gate, and no agents, and pauses the run (`AwaitingOperator`) until the operator decides it. Under §9.20.5, approving a user step (`orrery approve` followed by `orrery resume`, or `a` in the TUI) marks it `Passed` without counting it toward the single-step limit in `Run` mode, so both `Run` and `Loop` modes continue to the next queued item automatically. Rejecting a user step (`orrery reject --feedback "<reason>"` followed by `orrery resume`, or `x` in the TUI) keeps it `AwaitingOperator` with `user step rejected: <reason>` and halts the run until it is approved.

```toml
phase = "O"
[[queue]]
step = "12A"
item = "TASK-0042"
[[queue]]
user = "VM-1"
title = "Boot test on the VM"
[[queue]]
step = "12B"
```

Step headings can carry step IDs: digits, optionally followed by uppercase letters (`12`, `12A`; gaps are allowed, and `--step` takes a step ID and falls back to 1-based position). Anywhere in the plan outside a code fence, a row of a `### Completed` table whose first cell is the step marker's label plus an ID (such as `STEP 12A`) starts that step `Passed`, and `orrery mark` records a host-validated pass directly in the checkpoint:

```bash
orrery status
orrery run --step 12A
orrery mark --step 12A --note "validated on the host"
orrery reset --step 12A
```

During phased runs managed by `scripts/phased-step.sh`, bounded L1–L3 spec lapses can be applied, validated, and committed with `scripts/phased-step.sh amend <ID>` (pass `--lapse <L1|L2|L3> --reason "<reason>" [--post-gate "<cmd>"]` to create `.phased/amendments/<ID>.toml`, or omit those flags to validate and commit an existing amendment file; `--no-gate` skips re-running the gate).

### Global profiles

A global profile lives at `~/.config/orrery/profiles/<name>.toml` (`$XDG_CONFIG_HOME/orrery/profiles/<name>.toml`) and captures reusable workflow settings (`step_marker`, `execution_mode`, `cycle_count`, `max_concurrent_agents`, `max_step_retries`, `validation_mode`, `gate_tools`, `gate_args`, `stages`, `hooks`, `limits`, and `role_skills` for default roles), never `project_name`, `plan_path`, or `inference`.

```bash
orrery profile save cloud-cli
orrery profile list
orrery init --name NewRepo --profile cloud-cli
```

MCP servers named by a profile's gate or hooks must be present in the global `mcp/servers.toml` (or added to the new project) for a run to start. Skills named in `role_skills` must be in the global skills directory or copied into the new project's `.orrery/skills/`, and `orrery profile save` warns about skills found only in the source project.

## Security

- **Secrets in OS keychain only:** API keys and bearer tokens are never stored in `.orrery/` config files or read from plaintext fallback files. Store credentials with `orrery secret set --service <S> --account <A>` and remove them with `orrery secret delete --service <S> --account <A>`. `OsKeyringStore` uses D-Bus Secret Service first and falls back to Linux kernel `keyutils` on headless machines (kernel keyrings do not survive reboot, so re-run `orrery secret set` after a reboot). Config validation also rejects embedded key patterns (`sk-`, `Bearer `, `AIza`, `ghp_`, `xox`), and `SecretRedactor` scrubs registered secrets and token patterns from all live-stream events and log files.
- **MCP gatekeeper & path scope:** Agents can only call MCP tools permitted by their role's `allowed_mcp_tools`. Tools listed in a server's `write_tools` have their path arguments validated against the project root and any orchestrator-assigned `write_scope` before execution.
- **`.orrery/` mask for `AgentCli` containers:** When an `AgentCli` container mounts the project workspace at `/workspace`, Orrery bind-mounts an empty read-only directory over `/workspace/.orrery` so containerized CLI agents cannot read or tamper with `.orrery/` configs, checkpoints, or role prompts.
- **`AgentCli` guardrails and residual risks (§5.7.2):**
  - Guardrails: The MCP gatekeeper does not see a CLI's built-in tools. Guardrails are: `workspace_mount`, container isolation, memory/time limits, and whatever tool config the image ships.
  - Residual risk: Secrets are injected as an environment variable at container create time and the container is removed when the stage ends. Anyone with Docker socket access can read container environment variables while it runs (that access is already root-equivalent).
  - Residual risk: A `ReadWrite` mount (`--mount rw`) can write `.git/hooks`, which the host runs at the next `git` command.

## CI

`.github/workflows/ci.yml` runs the following gates on every push to `main` and every pull request (and you can run the same gates locally):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny --locked check
cargo check -p orrery-core --all-targets --features live-backends --locked
cargo llvm-cov --workspace --locked --fail-under-lines 80
cargo build --release --workspace --locked
```

CI runs on Ubuntu x86_64 with Rust 1.99.1 (`rustfmt`, `clippy`, `llvm-tools-preview`), `cargo-deny`, `cargo-llvm-cov`, `libdbus-1-dev`, and `pkg-config`. CI compile-checks the `live-backends` feature with `cargo check`, but does not execute the live-backend tests because they require real backends.

## Live-backend tests

Live-backend integration tests live in `crates/orrery-core/tests/live_*.rs` behind the `live-backends` feature flag and are not run in the default test gate.

To set up and run the `live_docker` test:

```bash
docker pull busybox:1.37
docker create --name orrery-live-test busybox:1.37 sh -c 'trap exit TERM; while :; do sleep 1; done'
ORRERY_LIVE_IMAGE=busybox:1.37 ORRERY_LIVE_CONTAINER=orrery-live-test cargo test -p orrery-core --locked --features orrery-core/live-backends --test live_docker
```

`trap exit TERM` matters: `sh` as PID 1 ignores SIGTERM, so without it `docker stop` waits out its 10 s grace period.

To run the full live-backend suite:

```bash
cargo test --workspace --locked --features orrery-core/live-backends
```

Required environment variables and keychain setup for the full suite:

- `live_keyring`: Uses the OS keychain directly (service `orrery.test`, account `testuser`); requires an active D-Bus Secret Service session or kernel `keyutils`. The unit test `security::tests::os_keyring_store_constructed_from_keyutils_exercises_store_ops` runs under the same feature and needs kernel `keyutils`, which Docker's default seccomp profile blocks.
- `ORRERY_LIVE_MCP_CMD`: Executable name or command for a stdio MCP server (`live_mcp`).
- `ORRERY_LIVE_MCP_TOOL` and `ORRERY_LIVE_MCP_ARGS`: Tool name on that server and a JSON object of arguments (default `{}`), used by `live_stdio_call_with_merged_args` (`live_mcp`); the test adds the `orrery` object itself and asserts the result is not an error.
- `ORRERY_LIVE_IMAGE`: Small container image with `/bin/sh`, such as `busybox:1.37` (`live_docker`).
- `ORRERY_LIVE_CONTAINER`: Existing idle container (`orrery-live-test`) that Orrery starts and stops (`live_docker`).
- `ORRERY_LIVE_LLM_URL` and `ORRERY_LIVE_LLM_MODEL`: OpenAI-compatible local server URL (e.g. `http://127.0.0.1:8080`) and model ID (`live_llm` and `live_engine`).
- `ORRERY_LIVE_CLOUD_URL` and `ORRERY_LIVE_CLOUD_MODEL`: Full chat-completions URL (e.g. `https://api.example.com/v1/chat/completions`) and model ID for `live_cloud_api_turn` (`live_llm`), with its API key stored beforehand via `orrery secret set --service orrery.test.cloud --account testuser`.
