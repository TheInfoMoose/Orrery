# CLI and Configuration

This guide covers Orrery's global and project directory layouts, `AgentCli` output decoding and cargo cache mounting, hook and gate configuration, defer semantics and exit codes, phased lifecycle subcommands, roles and skills, settable project keys, phase queues, and global profiles.

## Directory Layout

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
- `~/.config/orrery/inference.toml`: `[[inference]]` server entries shared by every project. A project `[[inference]]` entry with the same `inference_id` overrides the global entry.
- `roles/<role_id>.toml` + `.md`: Role kind (`Orchestrator`, `Implementer`, or `Validator`), allowed MCP tools (`<server>:<tool>` or `<server>:*`), Markdown system-prompt rules, and optional `skills` (skill names).
- `themes/<name>.ron`: Optional RON palette and chrome definitions for the TUI; project themes override global themes with the same name (see [Themes](themes.md)).
- `agents/<agent_id>.toml`: Agent backend definition (`LocalModel`, `AgentCli`, or `CloudApi`).
- `mcp/servers.toml`: Configured `Stdio` and `StreamableHttp` MCP servers and their `write_tools` path-argument definitions.
- `checkpoints/`: Atomic workflow checkpoint (`workflow_state.toml`) and per-round stamped agent reports.
- `logs/`: Redacted JSON-lines event logs rotated across up to `limits.live_stream_max_files` files (default `3`, range `1..=10`; for example `live_stream.log`, `live_stream.log.1`, and `live_stream.log.2`). `logs/raw/<run_id>/<agent_id>.jsonl` keeps each `AgentCli` agent's raw, redacted output lines; each file is rotated once to `.jsonl.1` at `limits.live_stream_max_file_bytes`, and the newest 5 run directories are kept.

## AgentCli Output Decoding and `cargo_cache_dir`

`AgentCli` agents that emit `--output-format stream-json` (such as `agy` and Claude Code) are decoded for the Live Stream: assistant text is emitted as plain lines, each tool call is summarized on one line (tool name and main argument truncated at 160 characters), and each tool result is summarized on one line. Any other line passes through unchanged. Raw redacted lines are always preserved in `logs/raw/<run_id>/<agent_id>.jsonl`.

An `AgentCli` agent can configure an optional `cargo_cache_dir` host directory so Rust builds inside the container reuse a persistent Cargo cache:

```bash
orrery agent add-cli \
  --id cli-coder \
  --name "CLI Coder" \
  --image ghcr.io/example/coder-cli:latest \
  --mount rw \
  --cargo-cache-dir /tmp/orrery-cargo-cache \
  --command coder-cli --output-format stream-json
```

Behavior of `cargo_cache_dir`:
- Mounted read-write inside the container at `/orrery/cargo-cache` **only** when `workspace_mount = ReadWrite` (`--mount rw`). When `workspace_mount` is `ReadOnly` or `None`, Orrery neither creates the host directory nor mounts `/orrery/cargo-cache`.
- Before launching a `ReadWrite` container, Orrery validates the path lexically, resolves symlinks safely, creates any missing trailing directories, canonicalizes the target, and re-validates it before passing the canonical host path to Docker. See [Security and Testing](security-and-testing.md) for the full path-validation and symlink-containment rules.

## Hook and Gate Arguments

Each hook and gate is called with its configured `args` merged with an `orrery` object (`project_name`, `run_id`, `step_number`, `step_id`, `step_title`, `plan_step_sha256`, `event`, plus `item_id` when the phase queue sets one). `orrery` is a reserved key, and `args` cannot contain `null`. Configured `args` are rejected if any string starts a token with an embedded secret pattern (`sk-`, `Bearer `, `AIza`, `ghp_`, `xox`).

Example `.orrery/project.toml` entries (`neb:gate_run` is an example gate tool name):

```toml
[hooks.on_step_pass]
tool = "neb:git_commit_documented"
on_failure = "Halt"
args = { summary = "orrery step pass", dry_run = false }

[gate_args."neb:gate_run"]
profile = "ci"
```

Configure a hook with arguments:

```bash
orrery hook set pass neb:git_commit_documented --args '{"summary":"orrery step pass","dry_run":false}'
```

Configure gate arguments:

```bash
orrery gate args neb:gate_run '{"profile":"ci"}'
```

`orrery gate args <tool> '{}'` removes a gate's arguments; `orrery gate set` drops arguments for tools no longer listed; `orrery gate clear` clears all gate tools and arguments.

A commit hook on `on_step_pass` must treat "nothing new to commit" as success: a rerun after `orrery reset` can pass a step without new file changes, and Orrery does not special-case it (BUG-0021).

## Defer Workflow and Exit Codes

Defer sets a step aside and moves on. A step can be deferred in three ways:
- By the operator (`orrery defer --reason <TEXT>`, or `d` in the TUI).
- Automatically when retries run out and `on_retries_exhausted = "Defer"`.
- Automatically when `on_step_start` fails with `on_failure = "Defer"` (`on_failure = "Defer"` is valid only on `on_step_start`).

Before the step transitions to `Deferred` (`[»]` in the TUI), the `on_step_defer` hook runs with the reason in `orrery.defer_reason`. If `on_step_defer` fails with `on_failure = "Halt"`, the step awaits the operator instead.

Exit codes for `orrery run` and `orrery resume`:
- `0`: Run completed normally (`Completed` or `NoPendingSteps`).
- `3`: Step awaits an operator decision (`AwaitingOperator`; prints the reason and next commands).
- `4`: In `Run` mode, the step was deferred (`Deferred`); Orrery records `NeedsPhaseIssue` in `.orrery/lifecycle_state.toml` and routes to `phase-issue`.
- `5`: In `Loop` mode, the deferred-step limit (`limits.max_deferred_steps`, where `0` means no limit) was reached (`DeferLimitReached`); Orrery records `NeedsPhaseIssue` in `.orrery/lifecycle_state.toml` and routes to `phase-issue`.
- `130`: Run was interrupted (`Interrupted`, e.g. `SIGINT` / `Ctrl+C`).

`orrery reset --step <ID>` makes a deferred step pending again, and editing the step's block in the plan file does the same. When retries run out and the step awaits the operator instead of deferring, the reason ends with `; last failure: <note>` (the last gate or protocol failure, cut at 300 characters); `Approve` or `Reject` there grants a fresh round of retries, so a step whose gate can never pass needs `Defer`.

## Phased Lifecycle Subcommands

`orrery lifecycle <SUBCOMMAND>` manages the phased development lifecycle and persists state in `.orrery/lifecycle_state.toml`.

| Subcommand | Description |
| :--- | :--- |
| `orrery lifecycle lint [--plan <PATH>] [--json]` | Lints the Argon 6-tag plan contract and runs `rktb audit --strict` (when `.rocket/` is present). Exits `0` when both pass, `1` on failure. Does not access the OS keyring, Docker, or require `.orrery/project.toml`. |
| `orrery lifecycle gate1-prepare [--plan <PATH>]` | Runs plan contract lint and `rktb audit --strict`, prints the phase ID and every `Drops:` line verbatim, and sets lifecycle stage to `Gate1AwaitingApproval`. |
| `orrery lifecycle gate1-approve` | Records operator Gate 1 approval (`gate1_approved = true`) so staging can proceed. |
| `orrery lifecycle gate1-reject --reason <TEXT>` | Rejects Gate 1 with a non-empty reason and returns lifecycle stage to `PlanDrafted`. |
| `orrery lifecycle stage [--plan <PATH>] [--marker <STR>]` | Requires Gate 1 approval, re-runs lint and `rktb` audit, and runs deterministic staging in order: `neb --root <repo_root> plan import <plan_path> --write`, `scripts/phased-step.sh new-phase`, `orrery ingest <plan_path> --marker <step_marker>`, and `orrery config set limits.max_deferred_steps <limit>`. |
| `orrery lifecycle status [--json]` | Displays `.orrery/lifecycle_state.toml` (`stage`, `phase_id`, `gate1_approved`, blind-seal `seal_sha256` and `verified`, triage card counts, and `last_issue_reason`). Works without `.orrery/project.toml`. |
| `orrery lifecycle review-blind --review-file <PATH> [--model <MODEL>] [--allow-weak-override] [--cmd <ARG>...]` | Runs the independent blind review pass, verifies `.tracker/` is unchanged, computes the SHA-256 blind seal over the bytes preceding `<!-- SEALED: Independent pass locked -->`, and stores `seal_sha256` and `tracker_sha256`. |
| `orrery lifecycle review-contract [--model <MODEL>] [--allow-weak-override] [--cmd <ARG>...]` | Requires `ReviewBlindSealed`; runs the separate contract review pass, verifies `seal_sha256` and `.tracker/` integrity before and after execution, parses `## Finding Triage Cards`, and transitions to `Gate2AwaitingTriage`. |
| `orrery lifecycle triage [--decision <CARD_ID=next-phase\|backlog\|drop>]...` | Applies Gate 2 operator decisions for every parsed finding card (for example `card-1=backlog`), files `next-phase` and `backlog` items in `neb` (omitting `drop`), runs `rktb --path <repo_root> pull` when `.rocket/` exists, and transitions to `Complete`. |
| `orrery lifecycle phase-issue [--model <MODEL>] [--allow-weak-override]` | Prints `last_issue_reason` and any deferred step IDs, validates role tier, and transitions `NeedsPhaseIssue` back to `Staged`. |

Role-tier enforcement: `review-blind`, `review-contract`, and `phase-issue` default to `--model gemini-4-neon-high` and require at least `NeonHigh` (`NeonHigh`, `CarbonMedium`, or `CarbonHigh`). Models below the required tier are rejected unless `--allow-weak-override` is supplied.

Blind-seal and `.tracker/` verification: `review-blind` snapshots `.tracker/` before running and verifies no `.tracker/` files changed before sealing the review file with SHA-256. `review-contract` re-verifies both `seal_sha256` and the `.tracker/` digest before and after running; any tampering marks the seal unverified and fails with a security error. No `.tracker/` mutations occur prior to Gate 2 `orrery lifecycle triage`.

Lint a plan file and run `rktb audit --strict`:

```bash
orrery lifecycle lint --plan STEPPED_IMPLEMENTATION_PLAN.md
```

Prepare Gate 1 and print all `Drops:` lines:

```bash
orrery lifecycle gate1-prepare --plan STEPPED_IMPLEMENTATION_PLAN.md
```

Approve Gate 1:

```bash
orrery lifecycle gate1-approve
```

Stage the approved phase:

```bash
orrery lifecycle stage --plan STEPPED_IMPLEMENTATION_PLAN.md --marker "### STEP "
```

Run the blind review pass and seal the review file:

```bash
orrery lifecycle review-blind --review-file .phased/reviews/phase-current.md --model gemini-4-neon-high
```

Run the contract review pass against the sealed review file:

```bash
orrery lifecycle review-contract --model gemini-4-neon-high
```

Apply Gate 2 triage decisions:

```bash
orrery lifecycle triage --decision card-1=next-phase --decision card-2=backlog --decision card-3=drop
```

Resume from a `NeedsPhaseIssue` state after exit code `4` or `5`:

```bash
orrery lifecycle phase-issue --model gemini-4-neon-high
```

## Roles, Protocol, and Skills

Every agent's system prompt starts with an "Orrery protocol" section generated from Orrery's report checks (allowed statuses for the role, required fields, and for the orchestrator the dispatch and pass rules), so role rules files never repeat it.

The rules file (`roles/<role_id>.md`) holds the role's scope and behavior; `orrery init` writes starter rules for `orchestrator`, `coder`, and `validator`. A skill is a Markdown file `skills/<name>.md` in the project or global catalog (project wins). Each skill listed in a role's `skills` array is appended to its rules under `# Skill: <name>`. A missing skill fails the run before any agent starts.

Example `roles/reviewer.toml`:

```toml
role_id = "reviewer"
display_name = "Reviewer"
kind = "Validator"
rules_file = "reviewer.md"
allowed_mcp_tools = []
skills = ["house-style"]
```

Add a role with a skill:

```bash
orrery role add --id reviewer --name Reviewer --kind validator --rules-file reviewer.md --skill house-style
```

Set an existing role's skills (`orrery role skills <ID>` with no skill names clears them, and `orrery role show <ID>` lists them):

```bash
orrery role skills coder repo-rules
```

In `Agents` validation mode, a failed gate routes back to the Implementer stage with the gate output.

## Project Settings

`orrery config set <KEY> <VALUE>` updates one of the 12 settable project fields and validates before saving:

| Key | Description |
| :--- | :--- |
| `validation_mode` | `auto`, `agents`, or `gate-and-operator` |
| `max_step_retries` | Maximum retries per step |
| `max_concurrent_agents` | Maximum concurrent agents per stage |
| `on_retries_exhausted` | `await-operator` or `defer` |
| `limits.max_tool_calls` | Maximum MCP tool calls per turn |
| `limits.model_idle_timeout_secs` | Model stream idle timeout in seconds |
| `limits.mcp_call_timeout_secs` | MCP tool call timeout in seconds |
| `limits.live_stream_ring_capacity` | In-memory live-stream ring buffer capacity |
| `limits.live_stream_max_file_bytes` | Log rotation threshold in bytes |
| `limits.live_stream_max_files` | Rotated live-stream log files (`1..=10`, default `3`) |
| `limits.max_deferred_steps` | Maximum deferred steps in `Loop` mode before pausing (`0` = unlimited) |
| `theme` | Active TUI theme name (`default` or a discovered RON theme) |

Set the validation mode:

```bash
orrery config set validation_mode agents
```

Set the MCP call timeout:

```bash
orrery config set limits.mcp_call_timeout_secs 1800
```

Set the rotated live-stream file count:

```bash
orrery config set limits.live_stream_max_files 5
```

Set the active TUI theme:

```bash
orrery config set theme default
```

Inspect the effective project configuration and catalog sources (`global`, `project`, or `project_overrides_global`), including the `limits (effective):` section:

```bash
orrery config show
```

## Phase Queue and Step Control

An optional `.orrery/phase.toml` defines an explicit run queue for the current phase with an optional `phase` label and `[[queue]]` entries. Each entry specifies either `step` (a plan step ID) or `user` (an operator item ID), an optional tracker `item` (forwarded to hooks and gates as `orrery.item_id`), and an optional `title` on `user` entries. Queue order is the run order and unlisted plan steps are ignored; when `phase.toml` is absent, the whole plan runs in file order.

A `user` entry (`StepKind::User`) runs no hooks, no gate, and no agents, and pauses the run (`AwaitingOperator`) until the operator decides it. Under §9.20.5:
- Approving a user step (`orrery approve` followed by `orrery resume`, or `a` in the TUI) marks it `Passed` without counting it toward the single-step limit in `Run` mode, so both `Run` and `Loop` modes continue to the next queued item automatically.
- Rejecting a user step (`orrery reject --feedback "<reason>"` followed by `orrery resume`, or `x` in the TUI) keeps it `AwaitingOperator` with `user step rejected: <reason>` and halts the run until it is approved.

Example `.orrery/phase.toml`:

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

Step headings can carry step IDs: digits optionally followed by uppercase letters (`12`, `12A`; gaps are allowed, and `--step` matches a step ID first and falls back to 1-based position). Anywhere in the plan outside a code fence, a row of a `### Completed` table whose first cell is the step marker's label plus an ID (such as `STEP 12A`) starts that step `Passed`.

Check workflow and queue status:

```bash
orrery status
```

Run a specific step by ID:

```bash
orrery run --step 12A
```

Record a host-validated pass directly in the checkpoint:

```bash
orrery mark --step 12A --note "validated on the host"
```

Reset a step back to pending:

```bash
orrery reset --step 12A
```

During phased runs managed by `scripts/phased-step.sh`, bounded L1–L3 spec lapses can be applied, validated, and committed with `scripts/phased-step.sh amend <ID>`. Pass `--lapse <L1|L2|L3> --reason "<reason>" [--post-gate "<cmd>"]` to create `.phased/amendments/<ID>.toml`, or omit those flags to validate and commit an existing amendment file (`--no-gate` skips re-running the gate):

```bash
scripts/phased-step.sh amend 12A --lapse L1 --reason "update gate grep"
```

## Global Profiles

A global profile lives at `~/.config/orrery/profiles/<name>.toml` (`$XDG_CONFIG_HOME/orrery/profiles/<name>.toml`) and captures reusable workflow settings (`step_marker`, `execution_mode`, `cycle_count`, `max_concurrent_agents`, `max_step_retries`, `validation_mode`, `gate_tools`, `gate_args`, `stages`, `hooks`, `limits`, and `role_skills` for default roles). Profiles never store `project_name`, `plan_path`, or `inference`.

Save the current project's workflow settings as a global profile:

```bash
orrery profile save cloud-cli
```

List saved global profiles:

```bash
orrery profile list
```

Initialize a new project from a saved profile:

```bash
orrery init --name NewRepo --profile cloud-cli
```

MCP servers named by a profile's gate or hooks must be present in the global `mcp/servers.toml` (or added to the new project) for a run to start. Skills named in `role_skills` must be in the global skills directory or copied into the new project's `.orrery/skills/`; `orrery profile save` warns about skills found only in the source project.
