# Orrery — Stepped Implementation Plan

This plan builds Orrery one step block at a time: `orrery-core` (Steps 1–26), `orrery-tui` (27–32) and `orrery-cli` (33–37), then the Phase D follow-up (38–51), Phase E (52–57), Phase F (58), the Phase G audit (59–64), Phase H fixes (65–76), Phase I tidy-ups (77–79), Phase J secret-handling fixes (80–83), Phase K (84–87), Phase L configured tool arguments (88–92), Phase M role protocol and skills (93–99) Phase N config safety and global profiles (100–110) Phase O phase queue, step IDs and completed steps (111–122) and Phase P follow-ups (123–124). `ORRERY_TECHNICAL_SPECIFICATION.md` (the spec) is the design. Each step block below says which spec lines it implements, which files it may touch, which tests it must add, and the exact shell lines that gate it.

Restructured 2026-11-13 to the Nebulous plan format (roadmap tables, one-line gates, `ALLOWED_FILES` / `READ_ONLY_REFS` / `FORBIDDEN_SCOPE`, a fixed `HALT_INVARIANT`). Step numbers, scopes and test names are unchanged from the 2026-11-12 plan. The old text is kept in `STEPPED_IMPLEMENTATION_PLAN.pre-2026-11-13.md`.

---

## Step Execution Roadmap

**Workflow:** phased

**Base gate:** `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked`

**Regression catches:** Every phase's `phase-plan` must include named regression tests for each fixed defect and explicit `Must still work` invariants. Starting at the end of Phase Z (`BUG-0030` + `TASK-0087`), CI and phase-end checks enforce `cargo deny --locked check`, `cargo check -p orrery-core --all-targets --features live-backends --locked`, `cargo llvm-cov --workspace --locked --fail-under-lines 80`, and `cargo build --release --workspace --locked`. Permanent invariants: `tui_action_parity` (CLI/TUI parity), `acceptance_fixture_counts_plan_steps`, §9.20.5 `User`-step continuation, and (from Phase AJ) an automated documentation check blocking promotional phrasing and stylistic theme labels.

**Forbidden paths:** `ORRERY_TECHNICAL_SPECIFICATION.md:STEPPED_IMPLEMENTATION_PLAN.pre-2026-11-13.md:Orrery_Initial.md`

**Planning files:** `ORRERY_TECHNICAL_SPECIFICATION.md`, `Orrery_Initial.md`

**How to read this:** work goes strictly top to bottom through **Up Next**, one step at a time. Step numbers are permanent: spec §3.1 and §3.2 name steps by number, and Step 6's acceptance test counts the `### STEP ` headings in this file (208). Never add, remove or renumber a step heading without updating that test and the spec in the same change. A step whose "Waits on" names an Open Question or a **[USER]** action doesn't start until that's resolved.

**Who runs what (phased workflow, since 2026-11-20; Steps 1–124 ran under the hybrid workflow):**
- **Hydrogen (`project-plan` / `phase-plan` / `phase-review`, fresh session per role):** plans the roadmap (`project-plan`), writes one phase at a time as behavior/interface/test contract steps with real-dependency `PRE_GATE`s (`phase-plan`, never pre-writing function bodies), and runs an independent code-first review at phase end (`phase-review`).
- **Hydrogen (`hydrogen-orchestrator`) or Orrery (`gemini-phased` profile):** runs the phase. For each step it runs `neb start`, `scripts/phased-step.sh start`, dispatches Neon, runs `scripts/phased-step.sh check`, inspects the diff, and commits with `scripts/phased-step.sh commit`. Failures are corrected, amended (`.phased/amendments/`, bounded by the script), or deferred (`scripts/phased-step.sh defer`). Nothing failing is committed.
- **Neon (`neon-coder` / `phase-issue`, fresh session):** executes one contract step from its step block **in this file** (`### STEP <N>:`), choosing the implementation internals inside `ALLOWED_FILES`. It never commits, never edits this file, and never edits the forbidden paths. It files bugs and scope lapses as **pending** neb items. Mid-phase stopped/deferred steps are unblocked in a fresh Neon `phase-issue` session.
- **Two code-fault failures** on one step, or a scope lapse that can't be amended → the step is deferred. A step whose `PRE_GATE` then fails is deferred without running. Too many deferrals (`max(2, ⌈steps/3⌉)`) stop the phase early.
- **The operator** approves each phase, starts Orrery/Hydrogen once per phase, runs `sudo`, installs host packages and tools, and runs the live-backend tests.

**Phase goal (Phase AF):** Clear every remaining `orrery-core` hardening, live-stream, MCP portability, and live-test item: `AgentCli` Docker container hardening (`TASK-0088`), tightened `live-backends` integration tests (`TASK-0089`), writer-thread live-stream error emission (`BUG-0009`), `LogFollower` rotation-gap closure (`BUG-0010`), `CliContainerDriver` emit-error propagation (`TASK-0003`), `PATHEXT` stdio MCP resolution (`TASK-0001`), and P2 core edge cases in `plan.rs`, `stream_log.rs`, and `config.rs` (`BUG-0052`).

**Side findings, bugs and scope lapses** become **pending neb items**, reviewed once at phase end. Every Up Next row has a neb task (`source_ref` = step ID); commits start with `[<TASK-ID>](<scope>)`.

**Orrery:** `.orrery/` has the `gemini-phased` profile (Loop mode; start hook runs PRE_GATE and defers on failure; `on_retries_exhausted = Defer`; `on_step_defer` runs `phased-step.sh defer`). Before each phase: `orrery config set limits.max_deferred_steps <LIMIT>` from `scripts/phased-step.sh status`. Phases run with `orrery run` or on the desktop Hydrogen path (`orrery-setup` → `references/phased-profile.md`).

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
| :---: | :--- | :---: | :--- | :--- | :--- |
| 1 | **STEP 203** | `/goal` | Step-heading count for Phase AF | `crates/orrery-core/src/plan.rs` | — |
| 2 | **STEP 204** | `/goal` | Add Docker container hardening options (`cap_drop`, `no-new-privileges`, `pids_limit`, `network_mode`) for `AgentCli` (`TASK-0088`) | `crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/llm.rs`, `crates/orrery-core/tests/live_docker.rs` | STEP 203 |
| 3 | **STEP 205** | `/goal` | Tighten `live-backends` integration tests (`TASK-0089`) | `crates/orrery-core/tests/live_engine.rs`, `crates/orrery-core/tests/live_llm.rs`, `crates/orrery-core/tests/live_mcp.rs`, `crates/orrery-core/tests/live_docker.rs`, `crates/orrery-core/tests/live_keyring.rs` | STEP 204 |
| 4 | **STEP 206** | `/goal` | Emit live-stream writer errors from the writer thread (`BUG-0009`) and close the `LogFollower` rotation gap (`BUG-0010`) | `crates/orrery-core/src/stream_log.rs` | STEP 203 |
| 5 | **STEP 207** | `/boost` | Surface `LiveStreamHub` emit errors from CLI container output (`TASK-0003`) and add `PATHEXT` helper for stdio MCP resolution (`TASK-0001`) | `crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/llm.rs`, `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/tests/live_docker.rs` | STEP 204, STEP 206 |
| 6 | **STEP 208** | `/goal` | Fix P2 core edge cases in `plan.rs`, `stream_log.rs`, and `config.rs` (`BUG-0052`) | `crates/orrery-core/src/plan.rs`, `crates/orrery-core/src/stream_log.rs`, `crates/orrery-core/src/config.rs` | STEP 206 |

### Completed

| Step | Status | Command | Scope | Target Files |
| :--- | :---: | :---: | :--- | :--- |
| **STEP 1** | **COMPLETED** (2026-11-12) | `/goal` | Workspace scaffold, gates, core errors | `Cargo.toml`, `deny.toml`, `clippy.toml`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs` |
| **STEP 2** | **COMPLETED** (2026-11-12) | `/goal` | Config models and validation | `crates/orrery-core/src/config.rs`, `crates/orrery-core/src/lib.rs` |
| **STEP 3** | **COMPLETED** (2026-11-12) | `/goal` | `ConfigStore` and layered loading | `crates/orrery-core/src/config.rs`, `crates/orrery-core/Cargo.toml`, `Cargo.toml` |
| **STEP 4** | **COMPLETED** (gates re-run by Claude 2026-11-13) | `/goal` | `SecretValue`, `SecretStore`, OS keychain | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/security.rs`, `crates/orrery-core/tests/live_keyring.rs` |
| **STEP 5** | **COMPLETED** (gates re-run by Claude 2026-11-13) | `/goal` | `SecretRedactor` | `crates/orrery-core/src/security.rs` |
| **STEP 6** | **COMPLETED** (2026-11-13, validate-step PASS) | `/goal` | Plan step parser (`plan.rs`), `sha2` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/plan.rs` |
| **STEP 7** | **COMPLETED** (2026-11-13, validate-step PASS) | `/goal` | Agent reports, `chrono` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/checkpoint.rs` |
| **STEP 8** | **COMPLETED** (2026-11-14, validate-step PASS) | `/goal` | Workflow checkpoint and reconcile, `uuid` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/checkpoint.rs` |
| **STEP 9** | **COMPLETED** (2026-11-14, validate-step PASS) | `/goal` | Live stream hub and rotating log, `tokio` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/stream_log.rs` |
| **STEP 10** | **COMPLETED** (2026-11-14, validate-step PASS) | `/goal` | MCP gatekeeper, `WriteScope`, mock transport, `async-trait` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/mcp.rs` |
| **STEP 11** | **COMPLETED** (2026-11-14, validate-step PASS) | `/goal` | MCP transport via `rmcp`, `reqwest`, deny targets | `Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/tests/live_mcp.rs` |
| **STEP 12** | **COMPLETED** (2026-11-14, validate-step PASS) | `/goal` | Inference config: attach to existing servers | `crates/orrery-core/src/config.rs` |
| **STEP 13** | **COMPLETED** (2026-11-14, validate-step PASS) | `/goal` | Container and inference types, mocks, pure helpers | `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/docker.rs` (NEW) |
| **STEP 14** | **COMPLETED** (2026-11-14, validate-step PASS + Claude review fixes) | `/boost` | `ResourceManager`, inference control, `.orrery` mask, path scope | `crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/config.rs` |
| **STEP 15** | **COMPLETED** (2026-11-14, validate-step PASS + Claude review fixes) | `/goal` | Docker backend via `bollard`, `futures-util` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/docker.rs`, `crates/orrery-core/tests/live_docker.rs` (NEW) |
| **STEP 16** | **COMPLETED** (2026-11-14, validate-step PASS) | `/goal` | Prompt builders, `AgentDriver`, mock driver | `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/llm.rs` (NEW) |
| **STEP 17** | **COMPLETED** (2026-11-14, validate-step PASS + Claude review fix) | `/goal` | HTTP chat: request building and SSE parsing (pure) | `crates/orrery-core/src/llm.rs` |
| **STEP 18** | **COMPLETED** (2026-11-14, validate-step PASS) | `/boost` | `HttpChatDriver` turn loop | `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/llm.rs`, `crates/orrery-core/tests/live_llm.rs` (NEW) |
| **STEP 19** | **COMPLETED** (2026-11-14, validate-step PASS + Claude review fixes) | `/goal` | `CliContainerDriver` | `crates/orrery-core/src/llm.rs` |
| **STEP 20** | **COMPLETED** (2026-11-14, validate-step PASS) | `/goal` | Engine types and pure rules, `tokio-util` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/engine.rs` (NEW) |
| **STEP 21** | **COMPLETED** (2026-11-14, validate-step PASS) | `/boost` | Engine core loop, Run and Loop modes | `crates/orrery-core/src/engine.rs` |
| **STEP 22** | **COMPLETED** (2026-11-15, validate-step PASS after spec-gap correction) | `/boost` | Engine gates, retries, escalation, operator | `crates/orrery-core/src/engine.rs` |
| **STEP 23** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | Engine lifecycle hooks | `crates/orrery-core/src/engine.rs` |
| **STEP 24** | **COMPLETED** (2026-11-15, validate-step PASS after spec-gap correction) | `/goal` | Engine stage concurrency, validator broadcast | `crates/orrery-core/src/engine.rs` |
| **STEP 25** | **COMPLETED** (2026-11-15, validate-step PASS after spec-gap correction) | `/goal` | Engine interrupt, resume, plan reconcile | `crates/orrery-core/src/engine.rs` |
| **STEP 26** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | Engine assembly (`Backends`, `build_engine`), stdio command resolution | `crates/orrery-core/src/engine.rs`, `crates/orrery-core/src/mcp.rs` |
| **STEP 27** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | TUI crate, theme, banner, `ratatui`, `crossterm` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-tui/Cargo.toml` (NEW), `crates/orrery-tui/src/lib.rs` (NEW), `crates/orrery-tui/src/theme.rs` (NEW) |
| **STEP 28** | **COMPLETED** (2026-11-15, validate-step PASS after spec-gap correction) | `/goal` | TUI layout and hit testing | `crates/orrery-tui/src/lib.rs`, `crates/orrery-tui/src/layout.rs` (NEW) |
| **STEP 29** | **COMPLETED** (2026-11-15, validate-step PASS) | `/boost` | TUI app state and keyboard input | `crates/orrery-tui/src/lib.rs`, `crates/orrery-tui/src/app.rs` (NEW) |
| **STEP 30** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | TUI mouse input | `crates/orrery-tui/src/app.rs` |
| **STEP 31** | **COMPLETED** (2026-11-15, validate-step PASS) | `/boost` | TUI widgets and rendering | `crates/orrery-tui/src/lib.rs`, `crates/orrery-tui/src/widgets.rs` (NEW) |
| **STEP 32** | **COMPLETED** (2026-11-15, POST_GATE PASS; check flagged only Claude's mid-step plan and spec edits) | `/goal` | TUI ↔ engine bridge, `run_tui`; steps-list scroll, Settings MCP servers | `crates/orrery-tui/src/lib.rs`, `crates/orrery-tui/src/bridge.rs` (NEW), `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/widgets.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 33** | **COMPLETED** (2026-11-15, POST_GATE PASS; check flagged only Claude's mid-step plan and spec edits) | `/goal` | CLI crate and argument parsing, `clap` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-cli/Cargo.toml` (NEW), `crates/orrery-cli/src/main.rs` (NEW), `crates/orrery-cli/src/args.rs` (NEW) |
| **STEP 34** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | CLI project and workflow commands | `crates/orrery-cli/src/main.rs`, `crates/orrery-cli/src/commands.rs` (NEW) |
| **STEP 35** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | CLI catalog and secret commands, `rpassword` | `Cargo.toml`, `Cargo.lock`, `crates/orrery-cli/Cargo.toml`, `crates/orrery-cli/src/main.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 36** | **COMPLETED** (2026-11-15, validate-step PASS) | `/boost` | CLI run, operator, status commands; TUI launch | `crates/orrery-cli/src/main.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 37** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | Release readiness: CLI smoke test, steps-panel label, final checks | `crates/orrery-cli/tests/cli_smoke.rs` (NEW), `crates/orrery-tui/src/widgets.rs` |
| **[USER] LIVE-1** | **COMPLETED** (2026-11-15, operator; all live tests pass) | — | Live-backend tests on the Step 37 tree | — |
| **STEP 38** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | MCP child stderr into the live stream | `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 39** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | `[limits]` table, guardrail note constant | `crates/orrery-core/src/config.rs` |
| **STEP 40** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | Chat idle timeout, sensitive header, limits wiring | `crates/orrery-core/src/llm.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 41** | **COMPLETED** (2026-11-15, validate-step PASS) | `/boost` | Live stream writer thread, configured sizes | `crates/orrery-core/src/stream_log.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 42** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | Context preflight, unmappable tool names | `crates/orrery-core/src/llm.rs` |
| **STEP 43** | **COMPLETED** (2026-11-15, validate-step PASS) | `/goal` | Connect referenced MCP servers only, cap hook history | `crates/orrery-core/src/engine.rs`, `crates/orrery-core/src/checkpoint.rs` |
| **STEP 44** | **COMPLETED** (2026-11-15, validate-step PASS) | `/boost` | Halted step-pass hook: Approve re-runs the hook | `crates/orrery-core/src/engine.rs` |
| **STEP 45** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | CLI error causes, status hint, log follower | `crates/orrery-cli/src/commands.rs`, `crates/orrery-cli/src/main.rs`, `crates/orrery-core/src/stream_log.rs` |
| **STEP 46** | **COMPLETED** (2026-11-16, validate-step PASS) | `/boost` | TUI controller never blocks the render loop | `crates/orrery-tui/src/bridge.rs` |
| **STEP 47** | **COMPLETED** (2026-11-16, validate-step PASS) | `/boost` | TUI operator answers in every mode and after restart | `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs`, `crates/orrery-tui/src/widgets.rs` |
| **STEP 48** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | TUI cycles entry, Loop progress, ingest marker | `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/widgets.rs`, `crates/orrery-tui/src/bridge.rs` |
| **STEP 49** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | TUI Settings warnings and agent details | `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/widgets.rs` |
| **STEP 50** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Live tests: CloudApi, AgentCli, real-backends run | `crates/orrery-core/tests/live_llm.rs`, `crates/orrery-core/tests/live_docker.rs`, `crates/orrery-core/tests/live_engine.rs`, `crates/orrery-core/Cargo.toml` |
| **STEP 51** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Operator README | `README.md` |
| **STEP 52** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Zeroized Bearer header copy | `crates/orrery-core/src/llm.rs` |
| **STEP 53** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Report hidden MCP tools | `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 54** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Byte-safe log follower | `crates/orrery-core/src/stream_log.rs` |
| **STEP 55** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Surface live-stream log write errors | `crates/orrery-core/src/stream_log.rs` |
| **STEP 56** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | TUI operator forwarder and Loop progress reset | `crates/orrery-tui/src/bridge.rs` |
| **STEP 57** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | README states only what is verified | `README.md` |
| **STEP 58** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | README TUI keys per panel | `README.md` |
| **STEP 59** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Audit: engine and checkpoints | `audit/59-engine-checkpoint.md` |
| **STEP 60** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Audit: config, security, plan, errors | `audit/60-config-security-plan.md` |
| **STEP 61** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Audit: docker and agent drivers | `audit/61-docker-llm.md` |
| **STEP 62** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Audit: MCP gatekeeper and live stream | `audit/62-mcp-stream.md` |
| **STEP 63** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Audit: TUI | `audit/63-tui.md` |
| **STEP 64** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Audit: CLI and README | `audit/64-cli-readme.md` |
| **STEP 65** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | Config ID integrity | `crates/orrery-core/src/config.rs` |
| **STEP 66** | **COMPLETED** (2026-11-16, validate-step PASS) | `/goal` | MCP write-scope hardening | `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 67** | **COMPLETED** (2026-11-17, validate-step PASS after a gate fix; not a strike) | `/goal` | MCP timeouts | `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/config.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 68** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | MCP stderr bytes and log tail | `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/stream_log.rs` |
| **STEP 69** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | Engine exit shutdown and stale decisions | `crates/orrery-core/src/engine.rs` |
| **STEP 70** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | Fresh step reports and keychain notices | `crates/orrery-core/src/engine.rs`, `crates/orrery-core/src/checkpoint.rs` |
| **STEP 71** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | CLI container cleanup | `crates/orrery-core/src/llm.rs`, `crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 72** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | Container output line splitter | `crates/orrery-core/src/docker.rs` |
| **STEP 73** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | TUI decisions, interrupt, shutdown on error | `crates/orrery-tui/src/bridge.rs` |
| **STEP 74** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | TUI drain and checkpoint reconcile | `crates/orrery-tui/src/bridge.rs` |
| **STEP 75** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | TUI slot replace and footer keys | `crates/orrery-tui/src/app.rs`, `crates/orrery-core/src/config.rs` |
| **STEP 76** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | CLI: add-cli hyphens, status reconcile, startup notices | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 77** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | Line splitter caps every line | `crates/orrery-core/src/docker.rs` |
| **STEP 78** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | MCP stderr uses the line splitter | `crates/orrery-core/src/mcp.rs` |
| **STEP 79** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | remove_role checks peers first | `crates/orrery-core/src/config.rs` |
| **STEP 80** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | Redacted run errors in the CLI | `crates/orrery-core/src/engine.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 81** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | Redacted run errors in the TUI | `crates/orrery-tui/src/bridge.rs` |
| **STEP 82** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | MCP bearer header | `crates/orrery-core/src/mcp.rs` |
| **STEP 83** | **COMPLETED** (2026-11-17, validate-step PASS) | `/goal` | Secret input without copies | `crates/orrery-cli/src/main.rs` |
| **STEP 84** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | Swap chrono for jiff in orrery-core | `Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `checkpoint.rs`, `stream_log.rs`, `llm.rs`, `engine.rs` |
| **STEP 85** | **COMPLETED** (2026-11-18, gate fixed by Claude, re-run by Claude) | `/goal` | Spec and `deny.toml` follow Step 84 | `ORRERY_TECHNICAL_SPECIFICATION.md`, `deny.toml` |
| **STEP 86** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | GitHub Actions CI: fmt, clippy, test | `.github/workflows/ci.yml` (NEW) |
| **STEP 87** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | README CI section | `README.md` |
| **STEP 88** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | `HookConfig.args`, `ProjectConfig.gate_args`, `validate_tool_args` | `crates/orrery-core/src/config.rs`, `crates/orrery-core/src/engine.rs`, `crates/orrery-cli/src/commands.rs`, `crates/orrery-tui/src/widgets.rs` |
| **STEP 89** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | `merge_tool_args`; hooks and gates send merged args | `crates/orrery-core/src/engine.rs` |
| **STEP 90** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | `hook set --args`, `gate args`, stale `gate_args` cleanup | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 91** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | Live MCP call with merged args | `crates/orrery-core/tests/live_mcp.rs` |
| **STEP 92** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | README hook/gate args and live env vars | `README.md` |
| **[USER] NEB-1** | **COMPLETED** (2026-11-18, operator run) | — | Acceptance: `on_step_pass` → Nebulous `git_commit_documented` | scratch repo: `dry_run: false` committed `.tracker/` only; `dry_run` omitted → no commit, hook reported `"dry_run": true`. Model: Qwen3.8-27B IQ3_XXS with written role rules. |
| **STEP 93** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | `allowed_statuses`, `requires_feedback`, `protocol_contract`, `build_agent_system_prompt` | `crates/orrery-core/src/checkpoint.rs`, `crates/orrery-core/src/llm.rs` |
| **STEP 94** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | Engine sends the contract in every system prompt | `crates/orrery-core/src/engine.rs` |
| **STEP 95** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | `RoleConfig.skills` + validation | `crates/orrery-core/src/config.rs` + one-line literal fixes in 10 files |
| **STEP 96** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | `load_skill`, `compose_role_rules`, skills in `build_engine` | `crates/orrery-core/src/config.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 97** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | `role add --skill`, awaiting-operator message, parked comment | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 98** | **COMPLETED** (2026-11-18, validate-step PASS) | `/goal` | Default role rules describe behavior; parked `rustfmt::skip` | `crates/orrery-core/src/config.rs` |
| **STEP 99** | **COMPLETED** (2026-11-18, validate-step PASS with empty `XDG_CONFIG_HOME`) | `/goal` | README roles, protocol and skills | `README.md` |
| **STEP 100** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | `init` refuses a configured project (BUG-0013) | `crates/orrery-core/src/config.rs` |
| **STEP 101** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | TUI saves merge into the file on disk (BUG-0015) | `crates/orrery-tui/src/bridge.rs` |
| **STEP 102** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | Gate-failure rule in the Agents protocol (BUG-0014) | `crates/orrery-core/src/llm.rs` |
| **STEP 103** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | `role skills`, `role show` lists skills (TASK-0007) | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 104** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | `ProjectConfig::set_field`, `SETTABLE_KEYS` | `crates/orrery-core/src/config.rs` |
| **STEP 105** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | `ConfigStore::catalog_entries` with sources | `crates/orrery-core/src/config.rs` |
| **STEP 106** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | CLI `config set` / `config show` | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs`, `crates/orrery-cli/Cargo.toml`, `Cargo.lock` |
| **STEP 107** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | `ProjectProfile`, load/save/list profiles | `crates/orrery-core/src/config.rs` |
| **STEP 108** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | `init_project_with_profile` | `crates/orrery-core/src/config.rs` |
| **STEP 109** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | CLI `init --profile`, `profile save` / `list` | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 110** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | README config, profiles and gate routing | `README.md` |
| **[USER] LOOP-1** | **COMPLETED** (2026-11-19, steps 2–4 pass; step 5 skipped) | — | Profile init, init refusal, TUI keeps CLI edits, Run ↔ Loop | scratch repo |
| **STEP 111** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | Plan step IDs (BUG-0001) | `crates/orrery-core/src/plan.rs`, `llm.rs`, `tests/live_docker.rs`, `tests/live_llm.rs` |
| **STEP 112** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | Completed table → `completed_ids` (BUG-0018) | `crates/orrery-core/src/plan.rs` |
| **STEP 113** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | `phase.toml` queue, `apply_queue`, `load_run_plan` (FEAT-0004) | `crates/orrery-core/src/phase.rs`, `lib.rs` |
| **STEP 114** | **COMPLETED** (2026-11-19, validate-step PASS) | `/boost` | Checkpoints by step ID, completed seeding, `mark_passed` (BUG-0018, FEAT-0002) | `crates/orrery-core/src/checkpoint.rs` |
| **STEP 115** | **COMPLETED** (2026-11-19, validate-step PASS) | `/boost` | User steps pause the engine (FEAT-0004) | `crates/orrery-core/src/engine.rs` |
| **STEP 116** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | Engine `--step` by ID, `step_id`/`item_id` hook args (BUG-0001) | `crates/orrery-core/src/engine.rs`, `crates/orrery-cli/src/args.rs` |
| **STEP 117** | **COMPLETED** (2026-11-19, validate-step PASS) | `/goal` | CLI `reset`/`mark` by ID, queue-aware `status`/`ingest` | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 118** | **COMPLETED** (2026-11-20, validate-step PASS) | `/goal` | TUI loads the run plan, seeds completed steps | `crates/orrery-tui/src/bridge.rs` |
| **STEP 119** | **COMPLETED** (2026-11-20, validate-step PASS) | `/goal` | Secret patterns in hook and gate args (BUG-0016) | `crates/orrery-core/src/config.rs` |
| **STEP 120** | **COMPLETED** (2026-11-20, validate-step PASS) | `/goal` | Profiles keep default-role skills only (BUG-0017) | `crates/orrery-core/src/config.rs` |
| **STEP 121** | **COMPLETED** (2026-11-20, validate-step PASS) | `/goal` | Effective limits in `config show` (FEAT-0003) | `crates/orrery-cli/src/commands.rs` |
| **STEP 122** | **COMPLETED** (2026-11-20, validate-step PASS) | `/goal` | README phase queue, step IDs, `mark` | `README.md` |
| **[USER] LOOP-2** | **COMPLETED** (2026-11-20, steps 2–5 pass; step 4 rerun after adding the project-only `repo-rules` skill, BUG-0020) | — | Lettered plan, Completed seeding, queue with user items, `approve`, `mark`, `reset` by ID | scratch repo |
| **STEP 123** | **COMPLETED** (2026-11-20, validate-step PASS) | `/goal` | Checkpoint list lengths (BUG-0019) | `crates/orrery-core/src/checkpoint.rs` |
| **STEP 124** | **COMPLETED** (2026-11-20, validate-step PASS) | `/goal` | `profile save` warns on project-only skills (BUG-0020) | `crates/orrery-cli/src/commands.rs`, `README.md` |
| **[USER] CI-1** | **COMPLETED** (2026-11-20, `gates` green on push runs, latest 44732110786 for `8ec8e74`; the `pull_request` trigger not yet exercised) | — | First CI run on GitHub | — |
| **[USER] LIVE-3** | **COMPLETED** (2026-11-20, run by Claude in `~/scratch/orrery-live3b`: step 3 Passed with a `.tracker/`-only commit; step 4 validator summary began `LIVE3.`; the rerun's commit hook then failed on "no changes", parked) | — | Fresh `init` passes on local 27B; skill reaches prompt | scratch repo |
| **STEP 125** | **COMPLETED** (2026-11-20, phased: Hydrogen `check` PASS, commit `a9b2752`; Claude phase review PASS) | `/goal` | Step-heading count for Phase Q | `crates/orrery-core/src/plan.rs` |
| **STEP 126** | **COMPLETED** (2026-11-20, phased: Hydrogen `check` PASS, commit `329023e`; Claude phase review PASS) | `/goal` | README: global `inference.toml` (TASK-0005) | `README.md` |
| **STEP 127** | **COMPLETED** (2026-11-20, phased: Hydrogen `check` PASS, commit `402df18`; Claude phase review PASS) | `/goal` | Reject reserved role ids (BUG-0005) | `crates/orrery-core/src/config.rs` |
| **STEP 128** | **COMPLETED** (2026-11-20, phased: Hydrogen `check` PASS, commit `68cc301`; Claude phase review PASS) | `/goal` | Stage header resets `slot_scroll` (BUG-0011) | `crates/orrery-tui/src/app.rs` |
| **STEP 129** | **COMPLETED** (2026-11-20, phased: Hydrogen `check` PASS, commit `e598fa7`; Claude phase review PASS) | `/goal` | Operator decisions without `unreachable!()` (TASK-0004) | `crates/orrery-tui/src/bridge.rs` |
| **STEP 130** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `fb4c083`; Claude phase review PASS) | `/goal` | Step-heading count for Phase R | `crates/orrery-core/src/plan.rs` |
| **STEP 131** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `3f429be`; Claude phase review PASS) | `/goal` | `Deferred` step status | `crates/orrery-core/src/checkpoint.rs`, `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/widgets.rs` |
| **STEP 132** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `b61f483`; Claude phase review PASS) | `/goal` | Defer hook event, retries policy, defer limit | `crates/orrery-core/src/config.rs`, `crates/orrery-core/src/engine.rs`, `crates/orrery-cli/src/args.rs` |
| **STEP 133** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `269436a`; Claude phase review PASS) | `/goal` | `Deferred` / `DeferLimitReached` run outcomes | `crates/orrery-core/src/engine.rs`, `crates/orrery-cli/src/commands.rs`, `crates/orrery-tui/src/app.rs` |
| **STEP 134** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `5d3941c`; Claude phase review PASS) | `/boost` | Defer decision and `defer_step` | `crates/orrery-core/src/checkpoint.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 135** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `e7fb679`; Claude phase review PASS) | `/boost` | Defer without an operator, Loop continuation, limit | `crates/orrery-core/src/config.rs`, `crates/orrery-core/src/engine.rs`, `crates/orrery-cli/src/args.rs` |
| **STEP 136** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `07ed513`; Claude phase review PASS) | `/goal` | `orrery defer --reason` | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 137** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `f0bcb71`, L1 amendment ratified (`grep -Fq`); Claude phase review PASS) | `/goal` | TUI Defer action (`d`) | `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/widgets.rs`, `crates/orrery-tui/src/bridge.rs`, `crates/orrery-cli/src/commands.rs` (test helper) |
| **STEP 138** | **COMPLETED** (2026-11-21, phased: Hydrogen `check` PASS, commit `421d53c`; Claude phase review PASS) | `/goal` | README documents defer | `README.md` |
| **STEP 139** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `9660209`; Claude phase review PASS) | `/goal` | Step-heading count for Phase S | `crates/orrery-core/src/plan.rs` |
| **STEP 140** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `d7503c1`; Claude phase review PASS) | `/boost` | Stream-json decoder (`cli_stream.rs`) | `crates/orrery-core/src/cli_stream.rs` (NEW), `crates/orrery-core/src/lib.rs` |
| **STEP 141** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `62690d9`; Claude phase review PASS) | `/goal` | Raw stream files (`emit_raw`) | `crates/orrery-core/src/stream_log.rs` |
| **STEP 142** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `a1bdfb2`; Claude phase review PASS) | `/goal` | Wrapped Live Stream | `crates/orrery-tui/src/widgets.rs` |
| **STEP 143** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `5251877`; Claude phase review PASS) | `/goal` | Decoding in the AgentCli driver | `crates/orrery-core/src/llm.rs` |
| **STEP 144** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `36debf4`; Claude phase review PASS) | `/goal` | README documents the readable Live Stream | `README.md` |
| **STEP 145** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `728eced`, `use super::*;` deviation ratified; Claude phase review PASS) | `/goal` | Keyutils test behind `live-backends`; heading count; README | `crates/orrery-core/src/plan.rs`, `crates/orrery-core/src/security.rs`, `README.md` |
| **STEP 146** | **COMPLETED** (2026-11-21, phased via Orrery with `.orrery/phase.toml`: host `check` PASS, commit `76454f0`; Claude phase review PASS) | `/goal` | Live Stream scroll upper bound; heading count | `crates/orrery-core/src/plan.rs`, `crates/orrery-tui/src/widgets.rs`, `crates/orrery-tui/src/app.rs` |
| **STEP 147** | **COMPLETED** (2026-11-21, phased via Orrery with `.orrery/phase.toml`: host `check` PASS, commit `1b42e28`; Claude phase review PASS) | `/goal` | Per-splitter line cap, 1 MiB for AgentCli; heading count | `crates/orrery-core/src/plan.rs`, `crates/orrery-core/src/docker.rs` |
| **STEP 148** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `715c5f3`; Claude phase review PASS) | `/goal` | Step-heading count for Phase W | `crates/orrery-core/src/plan.rs` |
| **STEP 149** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `baac04e`; Claude phase review PASS) | `/goal` | TUI `[Defer]` footer button | `crates/orrery-tui/src/layout.rs`, `crates/orrery-tui/src/widgets.rs`, `crates/orrery-tui/src/app.rs` |
| **STEP 150** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `9f5e22e`; Claude phase review PASS) | `/goal` | Escalation reason names the last failure | `crates/orrery-core/src/engine.rs` |
| **STEP 151** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `0af6831`; Claude phase review PASS) | `/goal` | Notice for tool calls after `submit_report` | `crates/orrery-core/src/llm.rs` |
| **STEP 152** | **COMPLETED** (2026-11-21, phased via Orrery, rerun: host `check` PASS, commit `3427420` (POST_GATE grep fixed at the first review); Claude phase review PASS) | `/goal` | `render_error` moves to `orrery_core` | `crates/orrery-core/src/lib.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 153** | **COMPLETED** (2026-11-21, phased via Orrery, rerun: host `check` PASS, commit `6ad3fa4`; Claude phase review PASS) | `/goal` | TUI status messages keep the error chain | `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs` |
| **STEP 154** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `64de2ef`; Claude phase review PASS) | `/goal` | Keyutils note asks the store in use | `crates/orrery-core/src/security.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 155** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `47bac1b`; Claude phase review PASS) | `/goal` | Compose paths resolve after layering | `crates/orrery-core/src/config.rs` |
| **STEP 156** | **COMPLETED** (2026-11-21, phased via Orrery, rerun: host `check` PASS, commit `b50c966` (POST_GATE grep fixed at the first review); Claude phase review PASS) | `/goal` | CLI test: reset without a checkpoint | `crates/orrery-cli/src/commands.rs` |
| **STEP 157** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `df6a8c0`; Claude phase review PASS) | `/goal` | README: Defer button, escalation reason | `README.md` |
| **STEP 158** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `509fac5`; Claude phase review PASS) | `/goal` | Step-heading count for Phase X | `crates/orrery-core/src/plan.rs` |
| **STEP 159** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `a355b73`; Claude phase review PASS) | `/goal` | Hard refresh on `F5`; `cli_equivalent` lists `Refresh` as TUI-only | `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 160** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `78a982c`; Claude phase review PASS) | `/goal` | Reload before Run and while idle | `crates/orrery-tui/src/bridge.rs` |
| **STEP 161** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `7e39264`; Claude phase review PASS) | `/goal` | Direct keys for every control | `crates/orrery-tui/src/app.rs` |
| **STEP 162** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `e4b99b4`; Claude phase review PASS) | `/goal` | Help lists every key and scrolls | `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/widgets.rs` |
| **STEP 163** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `d3a04d0`; Claude phase review PASS) | `/goal` | README: refresh and direct keys | `README.md` |
| **STEP 164** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `7b35288`; Claude phase review PASS) | `/goal` | Step-heading count for Phase Y | `crates/orrery-core/src/plan.rs` |
| **STEP 165** | **COMPLETED** (2026-11-21, phased via Orrery, finished by the operator: host `check` PASS with an L1 amendment, commit `6c805c7` (POST_GATE wrap count 3 → 5, ratified); Claude phase review PASS) | `/goal` | Reason modals wrap and keep the cursor row | `Cargo.toml`, `crates/orrery-tui/src/widgets.rs` |
| **STEP 166** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `1b0d188` (POST_GATE wrap count 4 → 6 fixed before start, `33bb1cf`); Claude phase review PASS) | `/goal` | Help and Settings stop at their last row | `crates/orrery-tui/src/widgets.rs`, `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs` |
| **STEP 167** | **COMPLETED** (2026-11-21, phased via Orrery: host `check` PASS, commit `a7dda20`; Claude phase review PASS) | `/goal` | README: `F5` mid-run only repaints | `README.md` |
| **STEP 168** | **COMPLETED** (2026-11-26, phased via Orrery: host `check` PASS, commit `7a32bdd`; phase review PASS) | `/goal` | Step-heading count for Phase Z | `crates/orrery-core/src/plan.rs` |
| **STEP 169** | **COMPLETED** (2026-11-26, phased via Orrery, restaged: host `check` PASS, commit `2f4898c`; phase review PASS) | `/goal` | Update `url` to `>=2.5.9` in `Cargo.lock` (`BUG-0030`) | `Cargo.lock` |
| **STEP 170** | **COMPLETED** (2026-11-26, phased via Orrery: host `check` PASS, commit `b419a26`; phase review PASS) | `/goal` | Shared loopback-safe `reqwest` client builder (`BUG-0031`) | `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/llm.rs`, `crates/orrery-core/src/mcp.rs` |
| **STEP 171** | **COMPLETED** (2026-11-26, phased via Orrery: host `check` PASS, commit `a71954f`; phase review PASS) | `/goal` | Harden `CliContainerDriver` `report.toml` read and exit status (`BUG-0032`) | `crates/orrery-core/src/llm.rs` |
| **STEP 172** | **COMPLETED** (2026-11-26, phased via Orrery: host `check` PASS, commit `40d5f64`; phase review PASS) | `/goal` | Add `xox` Slack redaction and pre-prefix boundary checks (`BUG-0033`) | `crates/orrery-core/src/security.rs`, `crates/orrery-core/src/config.rs` |
| **STEP 173** | **COMPLETED** (2026-11-26, phased via Orrery, restaged: host `check` PASS, commit `2288183`; phase review PASS) | `/goal` | Root LICENSE files, crate metadata, release profile, toolchain, `.gitignore` (`TASK-0085`) | `LICENSE-MIT` (NEW), `LICENSE-APACHE` (NEW), `rust-toolchain.toml` (NEW), `.gitignore`, `Cargo.toml`, `crates/orrery-core/Cargo.toml`, `crates/orrery-tui/Cargo.toml`, `crates/orrery-cli/Cargo.toml` |
| **STEP 174** | **COMPLETED** (2026-11-26, phased via Orrery, restaged: host `check` PASS, commit `95d121d`; phase review PASS) | `/goal` | Add `#[command(version)]` and `about` to CLI parser (`TASK-0086`) | `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/tests/cli_smoke.rs` |
| **STEP 176** | **COMPLETED** (2026-11-27, phased via Orrery: host `check` PASS, commit `f6f89f8`) | `/goal` | Step-heading count for Phase AA | `crates/orrery-core/src/plan.rs` |
| **STEP 177** | **COMPLETED** (2026-11-27, phased via Orrery: host `check` PASS, commit `41b7072`) | `/goal` | Upgrade CI with `cargo deny`, `llvm-cov`, `live-backends`, `--release` (`TASK-0087`) | `.github/workflows/ci.yml` |
| **STEP 178** | **COMPLETED** (2026-11-27, phased via Orrery: host `check` PASS, commit `68b767d`) | `/goal` | Non-loopback proxy/`no_proxy` and invalid `report.toml` non-leakage tests (`TASK-0100`, `TASK-0101`) | `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/llm.rs` |
| **STEP 179** | **COMPLETED** (2026-11-27, phased via Orrery: host `check` PASS, commit `fd1746b`) | `/goal` | Enforce symlink containment in `ConfigStore` (`BUG-0038`) | `crates/orrery-core/src/config.rs` |
| **STEP 180** | **COMPLETED** (2026-11-27, phased via Orrery: host `check` PASS, commit `13916e2`) | `/goal` | Tighten `AgentConfig` and `McpServerConfig` validation (`BUG-0039`) | `crates/orrery-core/src/config.rs` |
| **STEP 182** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `0824822`; phase review PASS) | `/goal` | Step-heading count for Phase AB | `crates/orrery-core/src/plan.rs` |
| **STEP 183** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `20e78b2`; phase review PASS) | `/goal` | Scope `build_engine` loading to active stages and validate `gate_tools`/`hooks` server IDs (`BUG-0050`, `TASK-0108`) | `crates/orrery-core/src/engine.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 184** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `b39a5fa`; phase review PASS) | `/goal` | Persist `EnginePhase::Done` on queue completion and fix sole/trailing `User` and `Loop` deferral outcomes (`BUG-0034`) | `crates/orrery-core/src/engine.rs` |
| **STEP 185** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `b80a71e`; phase review PASS with follow-up `BUG-0056`) | `/goal` | Preserve `StepStatus::Passed` on cancel during `StepPass` or halt hooks (`BUG-0035`) | `crates/orrery-core/src/engine.rs` |
| **STEP 186** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `46d7d72`; phase review PASS with follow-up `BUG-0055`) | `/boost` | Preserve `StepRunState::notes` for `retries_exhausted_reason` and persist `PassCheck` rejection state across restarts (`BUG-0036`) | `crates/orrery-core/src/checkpoint.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 187** | **COMPLETED** (2026-11-28, phased via Orrery, restaged: host `check` PASS, commit `1882c81`; phase review PASS with follow-ups `BUG-0057`, `BUG-0058`) | `/boost` | Key checkpoint report directories by `step_id`, persist all parallel `Ok` reports, and reconcile edited `Failed` steps (`BUG-0051`) | `crates/orrery-core/src/checkpoint.rs`, `crates/orrery-core/src/engine.rs`, `crates/orrery-core/src/llm.rs` |
| **STEP 188** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `42fe023`; phase review PASS) | `/goal` | Step-heading count for Phase AC | `crates/orrery-core/src/plan.rs` |
| **STEP 189** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `848164a`; phase review PASS) | `/goal` | Add unload HTTP timeout, best-effort `end_stage`/`shutdown` cleanup, and `Created` container cleanup (`BUG-0037`) | `crates/orrery-core/src/docker.rs` |
| **STEP 190** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `39d964b`; phase review PASS with follow-up `BUG-0059`) | `/boost` | Fix `HttpChatDriver` reprompt alternation, SSE error payloads, non-2xx bodies/retries, and MCP `isError` handling (`BUG-0040`) | `crates/orrery-core/src/llm.rs` |
| **STEP 191** | **COMPLETED** (2026-11-28, phased via Orrery: host `check` PASS, commit `921ed0a`; phase review PASS with follow-ups `BUG-0060`, `BUG-0061`) | `/goal` | Pass active `SecretRedactor` to `DockerComposeCli` and add explicit shutdown/handle tracking to `RmcpTransport` (`BUG-0041`) | `crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/engine.rs` |
| **STEP 192** | **COMPLETED** (2026-11-29, phased via Orrery: host `check` PASS, commit `f4a14bd`; phase review PASS) | `/goal` | Step-heading count for Phase AD | `crates/orrery-core/src/plan.rs` |
| **STEP 193** | **COMPLETED** (2026-11-29, phased via Orrery: host `check` PASS, commit `6558bff`; phase review PASS) | `/goal` | Settings lists `step_defer` hook (`BUG-0028`) and Ingest modal wraps/follows focused field (`BUG-0029`) | `crates/orrery-tui/src/widgets.rs` |
| **STEP 194** | **COMPLETED** (2026-11-29, phased via Orrery, restaged: host `check` PASS, commit `51c697c`; phase review PASS) | `/goal` | Fix 4 Hz idle redraw loop (`BUG-0042`) and clamp stage/slot indices on reload shrink (`BUG-0043`) | `crates/orrery-tui/src/bridge.rs` |
| **STEP 195** | **COMPLETED** (2026-11-29, phased via Orrery, restaged: host `check` PASS, commit `7006ddc`; phase review PASS) | `/goal` | Handle `SIGTERM` gracefully in `run_tui` to restore terminal and shut down containers (`BUG-0044`) | `crates/orrery-tui/src/bridge.rs` |
| **STEP 196** | **COMPLETED** (2026-11-29, phased via Orrery: host `check` PASS, commit `463da49`; phase review PASS) | `/goal` | Sanitize ANSI escape and C0/C1 control sequences in rendered TUI strings (`BUG-0045`) | `crates/orrery-tui/src/widgets.rs` |
| **STEP 197** | **COMPLETED** (2026-11-29, phased via Orrery, restaged: host `check` PASS, commit `dda5ae4`; phase review PASS with follow-up `BUG-0064`) | `/boost` | Surface `recent_stream`, handle `Ok(Ok(outcome))`, fix `run_passed`, and make `build_engine` cancellable (`BUG-0046`) | `crates/orrery-tui/src/bridge.rs`, `crates/orrery-tui/src/app.rs` |
| **STEP 198** | **COMPLETED** (2026-11-29, phased via Orrery, restaged: host `check` PASS, commit `233548c`; phase review PASS with follow-ups `BUG-0062`, `BUG-0063`) | `/boost` | Block edits while running, reconcile offline operator decisions, and roll back failed disk saves (`BUG-0047`) | `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs` |
| **STEP 199** | **COMPLETED** (2026-11-30, phased via Orrery: host `check` PASS, commit `8986556`; phase review PASS) | `/goal` | Step-heading count for Phase AE | `crates/orrery-core/src/plan.rs` |
| **STEP 200** | **COMPLETED** (2026-11-30, phased via Orrery: host `check` PASS, commit `db60333`; phase review PASS) | `/goal` | Add `LazySecretStore`, `Backends::real_with_config_home`, and `run_tui_with_config_home` (`BUG-0048`) | `crates/orrery-core/src/security.rs`, `crates/orrery-core/src/engine.rs`, `crates/orrery-tui/src/bridge.rs` |
| **STEP 201** | **COMPLETED** (2026-11-30, phased via Orrery: host `check` PASS, commit `cd093e7`; phase review PASS) | `/goal` | Wire lazy keyring, decouple `orrery mcp` from Docker/`project.toml`, and propagate `CliContext.config_home` (`BUG-0048`) | `crates/orrery-cli/src/main.rs`, `crates/orrery-cli/src/commands.rs` |
| **STEP 202** | **COMPLETED** (2026-11-30, phased via Orrery: host `check` PASS, commit `a697bb4`; phase review PASS with follow-ups `BUG-0065`, `BUG-0066`, `BUG-0067`) | `/boost` | Handle `SIGTERM` in `dispatch_run` and `logs --follow`, clean up on stdout write error, and redact pre-engine errors (`BUG-0049`) | `crates/orrery-cli/src/commands.rs` |

### Future phases

Outlines only (goal, done criteria, and step titles). Full contract step blocks are written in each phase's `phase-plan` session. Source audit: `docs/codebase-audit-report.md` (2026-11-24).

**Roadmap decisions (2026-11-25):**
- Revert the uncommitted pre-audit Phase Z draft (`BUG-0028`, `BUG-0029`), run P0 audit blockers first in Phase Z, and fold `BUG-0028`/`BUG-0029` into the TUI remediation phase (Phase AD).
- Clear 100% of the pre-release queue (40/40 open and pending `neb` items: all P0, P1, P2 audit items plus all parked low/medium bugs, tasks, and `FEAT-0001`) across Phases Z–AJ so zero backlog remains at release before transitioning to post-release improvement and buildout.
- Pull CI regression gates (`TASK-0087`: `cargo deny`, `llvm-cov` 80% floor, `live-backends` compile check, `--release` build) into Phase Z so every subsequent phase (AA–AJ) is guarded continuously against advisory, coverage, feature-target, and release-build regressions; require named regression tests and `Must still work` catches in every phase.
- Add user-customizable RON theme files (color palette, border style, and header chrome; global `~/.config/orrery/themes/` + project `.orrery/themes/` layering with built-in amber fallback; CLI + TUI Settings selection) in Phase AH, and TUI catalog editing (`FEAT-0001`) in Phase AI.
- Remove promotional phrasing and stylistic theme labels across `Orrery_Initial.md`, `ORRERY_TECHNICAL_SPECIFICATION.md`, and `README.md` (`Orrery_Initial.md` cleaned at project-plan; `README.md`, spec drift, phased-run amendment path `TASK-0084`, and an automated doc-wording regression catch completed in Phase AJ).

#### Phase Z — P0 Release Blockers, Packaging & CI Regression Gates
- **Goal:** Resolve every P0 release blocker from `docs/codebase-audit-report.md` and immediately activate full CI regression gates (`TASK-0087`) so Phases AA–AJ run under continuous advisory, coverage, `live-backends`, and release-build protection.
- **Advances:** `BUG-0030`, `BUG-0031`, `BUG-0032`, `BUG-0033`, `TASK-0085`, `TASK-0086`, `TASK-0087`.
- **Done when:** `cargo deny --locked check` passes (`url >= 2.5.9`); default `cargo test --workspace --locked` passes even with `HTTP_PROXY` set; `CliContainerDriver` rejects symlink/non-regular/oversized `report.toml` and non-zero exits; `SecretRedactor` scrubs `xox` tokens and pre-prefix boundaries prevent false positives (`task-1`, `disk-check`, `flask-api`); root `LICENSE-MIT`/`LICENSE-APACHE`, crate metadata, `[profile.release]`, `rust-toolchain.toml`, and `.gitignore` `.agents/` exist; `orrery --version` works; CI enforces `cargo deny`, `llvm-cov` 80% floor, `live-backends` check, and `--release` build.
- **Regression catches:** Named tests for loopback proxy bypass under `HTTP_PROXY`, symlink/FIFO/oversized `report.toml` and non-zero container exit rejection, `xox` redaction + non-alphanumeric boundary false-positive cases, and `orrery --version` CLI smoke test; CI gates catch advisory, coverage, `live-backends`, and release regressions from Phase AA onward.
- **Step titles:**
  - Step-heading count for Phase Z
  - Update `url` to `>=2.5.9` in `Cargo.lock` (`RUSTSEC-2026-0592`, `BUG-0030`)
  - Shared loopback-safe `reqwest` client builder for inference, LLM, and MCP (`BUG-0031`)
  - Harden `CliContainerDriver` `report.toml` read and enforce container exit status (`BUG-0032`)
  - Add `xox` Slack redaction and pre-prefix boundary checks (`BUG-0033`)
  - Add root `LICENSE-MIT`/`LICENSE-APACHE`, crate package metadata, release profile, `rust-toolchain.toml`, and `.gitignore` `.agents/` (`TASK-0085`)
  - Add `#[command(version)]` and `about` metadata to CLI parser (`TASK-0086`)
  - Upgrade CI workflow with `cargo deny`, `llvm-cov` 80% gate, `live-backends` check, and `--release` build (`TASK-0087`)

#### Phase AA — Core Config Security & Engine Loading Boundaries
- **Goal:** Close symlink containment gaps in `ConfigStore`, tighten agent/MCP config validation, and scope `build_engine` skill/MCP/keychain loading strictly to active `project.stages`.
- **Advances:** `BUG-0038`, `BUG-0039`, `BUG-0050`.
- **Done when:** `load_skill`, profiles, roles, and directory listings enforce symlink containment anchored to `.orrery/`/`global_dir`; `AgentConfig` and `McpServerConfig` validate URL schemes, embedded secrets, `secret_env` characters, and finite `temperature`; `build_engine` loads skills, MCP servers, and keychain entries only for active stages and validates `gate_tools`/`hooks` server IDs.
- **Regression catches:** Symlink-escape tests for project skills, profiles, roles, and symlinked `roles/`/`agents/` dirs; negative validation tests for non-HTTP schemes, `NaN`/`Inf` temperature, malformed `secret_env`, and embedded MCP secrets; `build_engine` test with broken/secret-bearing unused global roles/agents proving active projects still start without touching unrelated keychain entries.
- **Step titles:**
  - Step-heading count for Phase AA
  - Enforce symlink containment in `ConfigStore` (`load_skill`, profiles, roles, `sorted_toml_entries`) (`BUG-0038`)
  - Tighten `AgentConfig` and `McpServerConfig` validation (`BUG-0039`)
  - Scope `build_engine` skill/MCP/keychain loading to active stages and validate `gate_tools`/`hooks` server IDs (`BUG-0050`)

#### Phase AB — Engine State-Machine & Checkpoint Correctness
- **Goal:** Fix workflow engine state persistence, cancel races, retry-note/PassCheck durability, and cross-phase checkpoint report isolation (isolated risky state-machine phase).
- **Advances:** `BUG-0034`, `BUG-0035`, `BUG-0036`, `BUG-0051`.
- **Done when:** Queue completion persists `EnginePhase::Done` and sole/trailing `User` and `Loop` deferral runs return accurate `RunOutcome` values while preserving §9.20.5 `User`-step continuation; cancelling during `StepPass`/halt hooks keeps `StepStatus::Passed`; `StepRunState::notes` and `PassCheck` rejection state persist across retries and restarts; `CheckpointManager` keys report directories by `step_id` across phases, persists all parallel `Ok` reports, and reconciles edited `Failed` steps.
- **Regression catches:** Must preserve `user_step_pauses_then_approve_passes` (§9.20.5); add tests for sole/trailing `User` returning `Completed { steps_passed: 0 }` with persisted `EnginePhase::Done`, `Loop` all-deferred outcome, cancel during `StepPass`/halt hook keeping `StepStatus::Passed`, restart-durable `StepRunState::notes` & `PassCheck` rejection, cross-phase `step_id` report isolation (no `step_001` overwrite), parallel partial-failure report persistence, and edited `Failed` step reset to `Pending`.
- **Step titles:**
  - Step-heading count for Phase AB
  - Persist `EnginePhase::Done` on queue completion and fix sole/trailing `User` and `Loop` deferral outcomes (`BUG-0034`)
  - Preserve `StepStatus::Passed` when cancelled during `StepPass` or halt hooks (`BUG-0035`)
  - Preserve `StepRunState::notes` for `retries_exhausted_reason` and persist `PassCheck` rejection state across restarts (`BUG-0036`)
  - Key checkpoint report directories by `step_id`, fix parallel report persistence, and reconcile edited `Failed` steps (`BUG-0051`)

#### Phase AC — Docker, LLM Driver & MCP Transport Reliability
- **Goal:** Eliminate container/inference leak paths, add unload HTTP timeout, fix HTTP chat/SSE/MCP protocol handling, and enforce compose redaction and explicit MCP transport shutdown.
- **Advances:** `BUG-0037`, `BUG-0040`, `BUG-0041`.
- **Done when:** `DockerInferenceControl::unload` enforces a timeout; `ResourceManager::end_stage`/`shutdown` run best-effort cleanup across every resource and `run_to_completion` removes `Created` containers on attach/start failure; `HttpChatDriver` maintains alternating roles on reprompt, parses SSE error payloads, surfaces non-2xx error bodies, and handles MCP `isError: true`; `DockerComposeCli::run_compose` uses the active `SecretRedactor` and `RmcpTransport` supports explicit shutdown and stderr task tracking.
- **Regression catches:** Mock-HTTP tests for stalled `unload` timeout, non-2xx bodies, SSE `{"error": ...}` payloads, reprompt role alternation, and MCP `isError: true`; mock-backend tests proving first cleanup error does not skip remaining containers/servers, `Created` container cleanup on attach/start failure, compose stderr secret redaction, and explicit `RmcpTransport` shutdown.
- **Step titles:**
  - Step-heading count for Phase AC
  - Add unload HTTP timeout, best-effort `end_stage`/`shutdown` cleanup, and `Created` container cleanup (`BUG-0037`)
  - Fix `HttpChatDriver` reprompt alternation, SSE error payloads, non-2xx bodies, and MCP `isError` handling (`BUG-0040`)
  - Pass active `SecretRedactor` to `DockerComposeCli` and add explicit shutdown/handle tracking to `RmcpTransport` (`BUG-0041`)

#### Phase AD — TUI Stability, Sanitization & Deferred UI Fixes
- **Goal:** Fix TUI idle redraws, stage-shrink index clamping, `SIGTERM` terminal restoration, ANSI/control sanitization, engine-bridge state consistency, and the folded Settings/Ingest modal fixes (`BUG-0028`, `BUG-0029`).
- **Advances:** `BUG-0028`, `BUG-0029`, `BUG-0042`, `BUG-0043`, `BUG-0044`, `BUG-0045`, `BUG-0046`, `BUG-0047`.
- **Done when:** Settings lists `step_defer` and Ingest wraps/follows the focused field; idle TUI no longer forces 4 Hz redraws; stage shrink clamps `stage_selected`/`stage_scroll`/`slot_selected`; `run_tui` handles `SIGTERM` and restores terminal + shuts down containers; rendered TUI strings strip ESC/C0/C1 control sequences; `recent_stream`, `apply_task_result`, `run_passed`, and cancellable `build_engine` behave reliably; edits are blocked during runs, failed disk saves roll back, and offline operator decisions reconcile.
- **Regression catches:** Preserve `tui_action_parity`; add unit tests for no-op `Tick` returning `redraw == false` while `poll_finished` triggers redraw, stage-count shrink clamping, ANSI/C0/C1 stripping across stream/title/status/modal rendering, `recent_stream` startup notices, `run_passed` no-double-count on halted `StepPass`, edit-locking during runs + failed-save rollback, Settings `step_defer`, and wrapped `Modal::Ingest`.
- **Step titles:**
  - Step-heading count for Phase AD
  - Settings lists `step_defer` hook (`BUG-0028`) and Ingest modal wraps/follows focused field (`BUG-0029`)
  - Fix unconditional 4 Hz idle redraw loop and `poll_finished` redraw signal (`BUG-0042`)
  - Clamp `stage_selected`, `stage_scroll`, and `slot_selected` on stage shrink (`BUG-0043`)
  - Handle `SIGTERM` in `run_tui` to restore terminal state and shut down containers (`BUG-0044`)
  - Sanitize ANSI escape and C0/C1 control sequences in rendered TUI strings (`BUG-0045`)
  - Surface `recent_stream`, fix `apply_task_result` / `run_passed`, and make `build_engine` cancellable (`BUG-0046`)
  - Block edits while running, reconcile offline operator decisions, and roll back failed disk saves (`BUG-0047`)

#### Phase AE — CLI Decoupling, Signals & Lifecycle Safety
- **Goal:** Decouple headless CLI commands from eager keyring/Docker initialization, propagate `CliContext.config_home`, handle `SIGTERM` and stdout write errors cleanly, and redact pre-engine run errors.
- **Advances:** `BUG-0048`, `BUG-0049`.
- **Done when:** `OsKeyringStore` initializes lazily only for secret operations; `orrery mcp` does not require `.orrery/project.toml` or Docker; `CliContext.config_home` flows to `Backends::real` and `run_tui`; `dispatch_run` and `logs --follow` handle `SIGTERM`; stdout write errors trigger full shutdown cleanup; pre-engine `dispatch_run` errors are redacted.
- **Regression catches:** Tests proving non-secret CLI commands and `orrery mcp` work without a keyring, `.orrery/project.toml`, or Docker; `config_home` propagation test; stdout write-error (`BrokenPipe`) cleanup test and pre-engine secret-redaction test.
- **Step titles:**
  - Step-heading count for Phase AE
  - Lazily initialize `OsKeyringStore`, decouple `orrery mcp` from Docker/`project.toml`, and propagate `CliContext.config_home` (`BUG-0048`)
  - Handle `SIGTERM` in `dispatch_run` and `logs --follow`, clean up on stdout write error, and redact pre-engine errors (`BUG-0049`)

#### Phase AF — Core Hardening, Live-Stream/MCP Lows & Live-Test Tightening
- **Goal:** Clear every remaining `orrery-core` hardening, live-stream, MCP portability, and live-test item (`TASK-0088`, `TASK-0089`, `BUG-0009`, `BUG-0010`, `TASK-0001`, `TASK-0003`, `BUG-0052`).
- **Advances:** `TASK-0088`, `TASK-0089`, `BUG-0009`, `BUG-0010`, `TASK-0001`, `TASK-0003`, `BUG-0052`.
- **Done when:** `AgentCli` containers support `cap_drop`, `no-new-privileges`, `pids_limit`, and `network_mode`; `tests/live_*.rs` enforce strict assertions, isolated configs, and drop cleanup; `LogWriter` emits writer errors from the writer thread (`BUG-0009`), `LogFollower` closes the rotation-gap window (`BUG-0010`), and CLI container output surfaces `LiveStreamHub::emit` errors (`TASK-0003`); `resolve_stdio_command` supports `PATHEXT` resolution on Windows via a pure cross-platform-tested helper (`TASK-0001`); `plan.rs` inline backtick fences, `stream_log.rs` saturating addition/tie-break, and `config.rs` `unreachable!()` are resolved (`BUG-0052`).
- **Regression catches:** Container hardening wire tests (`TASK-0088`), strict `live-backends` assertions + panic/drop cleanup (`TASK-0089`), writer-thread error delivery on final event (`BUG-0009`), multi-rotation `LogFollower` capture test (`BUG-0010`), `CliContainerDriver` emit-error propagation test (`TASK-0003`), pure `PATHEXT` resolution unit tests on Linux (`TASK-0001`), and inline-fence/overflow/panic-free `config.rs` tests (`BUG-0052`).
- **Step titles:**
  - Step-heading count for Phase AF
  - Add Docker container hardening options (`cap_drop`, `no-new-privileges`, `pids_limit`, `network_mode`) for `AgentCli` (`TASK-0088`)
  - Tighten `live-backends` integration tests (`TASK-0089`)
  - Emit live-stream writer errors from the writer thread (`BUG-0009`) and close the `LogFollower` rotation gap (`BUG-0010`)
  - Surface `LiveStreamHub` emit errors from CLI container output (`TASK-0003`) and add `PATHEXT` helper for stdio MCP resolution (`TASK-0001`)
  - Fix P2 core edge cases in `plan.rs`, `stream_log.rs`, and `config.rs` (`BUG-0052`)

#### Phase AG — TUI & CLI P2 Edge Cases & Coverage Polish
- **Goal:** Clear every remaining P2/low TUI and CLI edge case, formatting defect, and test coverage gap (`BUG-0053`, `BUG-0054`, `TASK-0006`).
- **Advances:** `BUG-0053`, `BUG-0054`, `TASK-0006`.
- **Done when:** Minor TUI layout/scroll/sync, Help modal keys, empty placeholders, helper duplication, and event-loop tests are resolved (`BUG-0053`); minor CLI flag/dispatch edge cases, secret input validation, plain-text `{:?}` formatting, `logs --follow` / `run --step` / exit 130 unit tests (`TASK-0006`), and `main.rs` (>80% line coverage) + `cli_smoke.rs` coverage are complete (`BUG-0054`).
- **Regression catches:** TUI event-loop, `TerminalGuard`, modal scroll, Help-key, and empty-placeholder tests (`BUG-0053`); CLI tests for `logs --follow`, `run --step` / exit 130 (`TASK-0006`), flag conflicts, empty secret rejection, plain-text formatting, and `main.rs` exit-code wiring (`BUG-0054`).
- **Step titles:**
  - Step-heading count for Phase AG
  - Fix P2 TUI layout/scroll/Help/placeholder/duplication issues and add event-loop tests (`BUG-0053`)
  - Fix P2 CLI flag/validation/Debug-formatting issues and add `logs --follow` / `run --step` / exit-130 and `main.rs` coverage tests (`BUG-0054`, `TASK-0006`)

#### Phase AH — RON Theme Customization (Palette, Chrome & CLI/TUI Selection)
- **Goal:** Support user-customizable RON theme files controlling TUI color palette, border styles, and header chrome (layered from `~/.config/orrery/themes/<name>.ron` and `.orrery/themes/<name>.ron`, with the built-in amber theme as default fallback), selectable via CLI and TUI Settings.
- **Done when:** `ron` crate is added and passes `cargo deny`; `ThemeConfig` parses and validates RON themes with symlink containment and default fallback; `orrery-tui` renders palette, border styles, and header/banner chrome entirely through the active `Theme`; `project.toml` (`theme` field), `orrery config set theme <name>`, `orrery theme list`, and a TUI Settings theme picker allow selecting and persisting themes cleanly.
- **Regression catches:** Default built-in `Theme` matches existing amber RGB/banner output (no visual regression with zero config); malformed, missing, or symlink-escaping RON files fail safely without panicking; `tui_action_parity` covers TUI Settings theme selection; ANSI/control sanitization from Phase AD applies to custom RON header/banner chrome.
- **Step titles:**
  - Step-heading count for Phase AH
  - Add `ron` dependency and RON `ThemeConfig` schema/loader with symlink containment and built-in default fallback
  - Refactor `orrery-tui` (`theme.rs`, `widgets.rs`, `app.rs`, `bridge.rs`) to render palette, border style, and header chrome from active `Theme`
  - Wire `theme` config field, CLI `config set theme` / `orrery theme list`, and TUI Settings theme selector

#### Phase AI — TUI Catalog Editing (`FEAT-0001`)
- **Goal:** Add interactive add/edit/remove flows in the TUI for all four catalog kinds (agents, roles, MCP servers, and inference servers), closing `FEAT-0001` with full CLI parity and validation safety.
- **Advances:** `FEAT-0001`.
- **Done when:** Operators can add, edit, and remove agents, roles, MCP servers, and inference servers from the TUI; edits are validated through `orrery-core`, merged atomically to disk without overwriting concurrent edits, blocked while a workflow is running, and rolled back on save failure; secret references store `(service, account)` only (never raw keys).
- **Regression catches:** `tui_action_parity` remains green across all new TUI catalog actions; tests verify validation errors block invalid saves, edit-lock blocks catalog edits during runs, failed disk saves roll back in-memory catalog state, embedded-secret rejection applies identically to TUI inputs, and ANSI/control sanitization applies to catalog fields.
- **Step titles:**
  - Step-heading count for Phase AI
  - TUI catalog editor state, modals, and validation wiring for roles and inference (`FEAT-0001`)
  - TUI catalog editor flows for agents and MCP servers with atomic persistence and rollback (`FEAT-0001`)
  - TUI catalog editor rendering, key/mouse hit-testing, and `tui_action_parity` tests (`FEAT-0001`)

#### Phase AJ — Documentation Cleanup, Phased Amendment Path & Metadata Reconciliation
- **Goal:** Ensure all user-facing and technical documentation uses plain technical language (no promotional phrasing or stylistic theme labels), add an automated doc-wording regression catch, implement the in-repo phased-run amendment path (`TASK-0084`), harden `scripts/phased-step.sh` TOML error handling, and reconcile spec and tracker metadata (`TASK-0090`).
- **Advances:** `TASK-0084`, `TASK-0090`.
- **Done when:** `README.md`, `ORRERY_TECHNICAL_SPECIFICATION.md`, and `Orrery_Initial.md` use plain technical prose with zero promotional or stylistic theme labels; an automated check fails if banned promotional/stylistic wording re-enters docs; `README.md` documents RON themes, TUI catalog editing, `--version`, User-step `Run`/`Loop` continuation (§9.20.5), updated CI gates, and the phased-run amendment path; `scripts/phased-step.sh` supports the phased-run amendment/recheck path (`TASK-0084`) and handles malformed TOML explicitly (`TASK-0090`); spec drift (§6.3, §7, §9.10, §9.18.5, §9.19.5, §9.24.3) and `.tracker/project.toml` component registry are reconciled (note: any external `orrery-setup` skill asset update for `TASK-0084` is recorded as an operator follow-up at Phase AJ review).
- **Regression catches:** Automated doc-style regression check rejecting promotional phrasing and stylistic theme labels across `README.md`, `ORRERY_TECHNICAL_SPECIFICATION.md`, and `Orrery_Initial.md`; `scripts/phased-step.sh` malformed-TOML and amendment-path tests.
- **Step titles:**
  - Step-heading count for Phase AJ
  - Add phased-run amendment path (`TASK-0084`) and harden TOML error handling (`TASK-0090`) in `scripts/phased-step.sh`
  - Clean `README.md` wording, document RON themes / TUI catalog editing / §9.20.5 / CI / phased amendments, and add automated doc-wording regression check (`TASK-0090`)
  - Reconcile `ORRERY_TECHNICAL_SPECIFICATION.md` drift and `.tracker/project.toml` metadata (Hydrogen/Claude planning pass at Phase AJ, `TASK-0090`)

### Open Questions

_None yet._

---

## Rules for every step

These apply to every block. A block never repeats them.

- **Load the Rust skills** before editing (`Orrery_Initial.md`).
- **Where the design lives.** `READ_ONLY_REFS` names spec lines as `ORRERY_TECHNICAL_SPECIFICATION.md:<from>-<to>`. Those lines are binding: copy the signatures as written. `MUTATION_SPEC` adds only what the spec leaves out (file placement, test names and inputs). Each `PRE_GATE` checks that the spec's section heading still sits on the cited line, so a stale reference fails the pre-gate instead of misleading you.
- **Dependencies.** Add exactly the lines the step gives (from spec §3.1). Don't look up versions or features. After editing manifests, run `cargo fetch` once. It's the only cargo command without `--locked`. Never hand-edit `Cargo.lock`.
- **Every other cargo command except `cargo fmt` uses `--locked`.** Run `cargo fmt --all` before the `POST_GATE`.
- **Code rules.** No `#[ignore]`, no `#[allow(...)]`, no empty or assertion-free tests, no `.unwrap()`/`.expect()` outside tests. Tests go in `#[cfg(test)] mod tests` at the bottom of the file they test (spec §9.0), so test paths are `<module>::tests::<name>`.
- **Tests.** The named tests are the minimum, each with real assertions, using exactly the given names and inputs. The `POST_GATE` counts them by name, so extra tests (for the coverage floor) never break it.
- **Fixtures** use reserved placeholders only (spec §8): `example.com` / `.test`, `192.0.2.0/24`, `198.51.100.0/24`, `203.0.113.0/24`, `testuser`. No absolute host paths. No server product other than llama.cpp.
- **Paths.** Committed files (code, tests, fixtures, docs) never hold a host's absolute path; tests build every path from a `TempDir`. At run time Orrery takes host paths only from the launch workspace, the machine-scope global dir or `PATH`, and checks each one before use (spec §9.6a path scope, §9.5 `resolve_stdio_command`).
- **Live-backend tests** (`tests/live_*.rs`) are written and compiled, never run by the agent. The operator runs them.
- **Free choices.** Anything spec §9.0 calls a free choice (private helpers, extra derives, field order, test helpers): decide, don't halt. List each one in one line of the step report.
- **Network.** If the sandbox blocks network, run `cargo deny --offline check` in place of `cargo deny check` and say so in the report.
- **Halt** only when:
  - the `PRE_GATE` exits non-zero;
  - the `POST_GATE` can't be made to pass inside `ALLOWED_FILES`;
  - a cited spec signature doesn't compile as written;
  - a named test can't pass as described.
  Report the exact command, its output, and the spec line involved.
- **Step report** (on finish or halt): gate results, files changed, free choices made, anything the operator must do.

---

## Steps 1–5 (completed; kept as executed)

These blocks are the record of what ran, in the pre-2026-11-13 format. They aren't re-run.

### STEP 1: Workspace Scaffold, Gates & Core Errors

**Status:** DONE (gates passed 2026-11-12). Kept as written.

**Recommended Slash Command:** `/goal`

```text
[STEP_ID]
STEP-01: Workspace Scaffold, Gates & Core Errors

[SCOPE_LOCK]
- Cargo.toml
- deny.toml
- clippy.toml
- crates/orrery-core/Cargo.toml
- crates/orrery-core/src/lib.rs

[PRE_GATE]
- `cargo deny --version` and `cargo llvm-cov --version` succeed. If `cargo llvm-cov` is missing, halt and ask the operator to run `cargo install cargo-llvm-cov --locked`. Also verify `rustup component list --installed` includes `llvm-tools`; if not, halt and ask the operator to run `rustup component add llvm-tools-preview`.

[MUTATION_SPEC]
1. Root `Cargo.toml`: virtual workspace, resolver 3, member `crates/orrery-core`, `[workspace.package]` (edition 2024, `rust-version` = installed stable), `[workspace.dependencies]` with only `thiserror`, `serde`, `serde_json`, `toml`, `tempfile` (latest stable now), and `[workspace.lints]` per spec §8.
2. `deny.toml` per spec §8. `clippy.toml` with the test allowances in spec §8.
3. `crates/orrery-core/Cargo.toml` using workspace deps and `lints.workspace = true`.
4. `lib.rs`: `Error` and `Result` per spec §5.1, **only** the variants that need no crate beyond this step (`Io`, `TomlDe`, `TomlSer`, `Json`, `PathTraversal`, `Validation`, `Security`, `PlanParse`, `Report`, `Agent`, `Engine`, `Interrupted`). Later steps add the others.
5. Tests: `From` conversions and that `source()` is preserved for wrapped errors.
6. Generate and keep `Cargo.lock`.
Note: 5 files because the gates need a member crate and a deny policy to run at all.

[POST_GATE]
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets --locked -- -D warnings
- cargo test --workspace --locked
- cargo deny check
- cargo llvm-cov --workspace --locked --fail-under-lines 80

[HALT_INVARIANT]
Halt if any post-gate fails, if a file outside [SCOPE_LOCK] would change, or if this step conflicts with the spec (report the conflict; the spec wins). Also halt if `openssl-sys` appears in `cargo tree`.
```

---

### STEP 2: Config Models & Validation

**Status:** DONE (gates passed 2026-11-12). Kept as written.

**Recommended Slash Command:** `/goal`

```text
[STEP_ID]
STEP-02: Config Models & Validation

[SCOPE_LOCK]
- crates/orrery-core/src/config.rs
- crates/orrery-core/src/lib.rs

[PRE_GATE]
- `STEP-01` post-gates pass.

[MUTATION_SPEC]
1. Implement the types in spec §5.2 and the schemas in spec §4.1–§4.4 (`deny_unknown_fields` on all of them).
2. Implement `default_template`, `validate`, `validate_for_run`, `effective_validation_mode`, `set_stage_count`, `set_stage_role`, `assign_agent`, `remove_agent`, `clear_stage`, `AgentConfig::validate_no_embedded_secrets`.
3. Tool-id rule from spec §5.8 (ids must map to `[A-Za-z0-9_-]{1,64}` as `<server>__<tool>`): validate at load.
4. Tests: every invariant in spec §4.1 at its boundary (1 and 16 stages rejected; 2 and 15 accepted; orchestrator not at stage 0 rejected; two orchestrator stages rejected; 16 agents rejected; Auto→Agents with a validator, Auto→GateAndOperator without); TOML round-trips for each example in spec §4; embedded-secret rejection.

[POST_GATE]
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets --locked -- -D warnings
- cargo test --workspace --locked
- cargo deny check
- cargo llvm-cov --workspace --locked --fail-under-lines 80

[HALT_INVARIANT]
Halt if any post-gate fails, if a file outside [SCOPE_LOCK] would change, or if this step conflicts with the spec (report the conflict; the spec wins). No file I/O in this step.
```

---

### STEP 3: ConfigStore & Layered Loading

**Status:** DONE (gates passed 2026-11-12). Kept as written.

**Recommended Slash Command:** `/goal`

```text
[STEP_ID]
STEP-03: ConfigStore & Layered Loading

[SCOPE_LOCK]
- crates/orrery-core/src/config.rs
- crates/orrery-core/Cargo.toml
- Cargo.toml

[PRE_GATE]
- `STEP-02` post-gates pass.

[MUTATION_SPEC]
1. Add `dirs` to workspace deps.
2. Implement `ConfigStore` per spec §5.2: `new`, `init_project`, `resolve_safe_path`, load/save/remove for project, roles (+ `.md`), agents, MCP servers, inference. Atomic writes per spec §4 (temp file in same dir, fsync, rename).
3. Layering: global first, project replaces by id.
4. Tests in `tempfile::TempDir` with injected XDG dir: init layout matches spec §4, override by id, `..` and symlink escape rejected, atomic save leaves no temp files, missing optional files load as empty.

[POST_GATE]
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets --locked -- -D warnings
- cargo test --workspace --locked
- cargo deny check
- cargo llvm-cov --workspace --locked --fail-under-lines 80

[HALT_INVARIANT]
Halt if any post-gate fails, if a file outside [SCOPE_LOCK] would change, or if this step conflicts with the spec (report the conflict; the spec wins).
```

---

### STEP 4: SecretValue, SecretStore & OS Keychain

**Recommended Slash Command:** `/goal`

```text
[STEP_ID]
STEP-04: SecretValue, SecretStore & OS Keychain

[SCOPE_LOCK]
- Cargo.toml
- Cargo.lock
- crates/orrery-core/Cargo.toml
- crates/orrery-core/src/lib.rs
- crates/orrery-core/src/security.rs
- crates/orrery-core/tests/live_keyring.rs

[PRE_GATE]
- `cargo test --workspace --locked` passes.
- `pkg-config --exists dbus-1` succeeds. If not, halt and ask the operator to run `sudo apt install libdbus-1-dev pkg-config`.

[MUTATION_SPEC]
1. Root `Cargo.toml` `[workspace.dependencies]`, add:
     secrecy = "0.10.3"
     zeroize = "1.9.1"
     keyring-core = "1.0.1"
     dbus-secret-service-keyring-store = { version = "1.0.1", features = ["crypto-rust"] }
     linux-keyutils-keyring-store = "1.0.0"
   `crates/orrery-core/Cargo.toml` `[dependencies]`: the same five as `<name>.workspace = true`.
   `crates/orrery-core/Cargo.toml`: add `[features]` with `live-backends = []`, and
     [[test]]
     name = "live_keyring"
     required-features = ["live-backends"]
   Run `cargo fetch`.
2. `lib.rs`: add `pub mod security;` and the variant `#[error("keychain error")] Keychain(#[source] keyring_core::Error)` (spec §5.1).
3. `security.rs`: implement §9.1 `REDACTED`, `SecretValue`, `SecretStore`, `KeyringBackend`, `OsKeyringStore`, `InMemorySecretStore`. (`SecretRedactor` is Step 5.)
4. `tests/live_keyring.rs`: one test `os_keyring_round_trip` — `OsKeyringStore::new()`, set/get/delete service `"orrery.test"`, account `"testuser"`, value `"live-test-value-123"`; then `get` returns `Error::Keychain`. Print `backend()` with `eprintln!`.
5. Unit tests in `security.rs`:
   - `secret_value_debug_and_display_are_redacted` — `format!("{:?}")` and `format!("{}")` both equal `"[REDACTED]"` and don't contain the value.
   - `secret_value_len_and_expose` — `len()`, `is_empty()`, `expose()` return the original.
   - `in_memory_set_get_delete` — round trip; second `delete` is `Ok`.
   - `in_memory_missing_is_keychain_no_entry` — `get` on an unknown pair matches `Error::Keychain(keyring_core::Error::NoEntry)`.
   - `in_memory_entries_are_keyed_by_service_and_account` — same account, two services, two values.
   - `keychain_error_preserves_source` — `Error::Keychain(NoEntry).source()` is `Some`.

[POST_GATE]
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets --locked -- -D warnings
- cargo test --workspace --locked
- cargo deny check
- cargo llvm-cov --workspace --locked --fail-under-lines 80

[HALT_INVARIANT]
Halt if any post-gate fails, if a file outside [SCOPE_LOCK] would change, or if this step conflicts with the spec (report the conflict; the spec wins). Also halt if `cargo tree --locked -i zbus` reports a match (a "did not match any packages" error is the expected result), or if `SecretValue` implements `Clone`, `Serialize` or a non-redacting `Debug`/`Display`.
```

---

### STEP 5: SecretRedactor

**Recommended Slash Command:** `/goal`

```text
[STEP_ID]
STEP-05: SecretRedactor

[SCOPE_LOCK]
- crates/orrery-core/src/security.rs

[PRE_GATE]
- `cargo test --workspace --locked` passes.

[MUTATION_SPEC]
1. Implement §9.1 `SecretRedactor` (`new`, `register`, `redact`) with the private helper `redact_prefixed` exactly as §9.1 describes. No regex crate.
2. Tests:
   - `redacts_registered_secret` — register `"s3cr3t-value-xyz"`; `"token=s3cr3t-value-xyz;"` → `"token=[REDACTED];"`.
   - `short_registered_secret_is_ignored` — register `"abc1234"` (7 chars); text containing it is unchanged.
   - `longest_registered_secret_wins` — register `"abcdefgh"` and `"abcdefgh-ijkl"`; `"abcdefgh-ijkl"` → `"[REDACTED]"` (not `"[REDACTED]-ijkl"`).
   - `redacts_bearer_token` — `"Authorization: Bearer abc.def"` → `"Authorization: [REDACTED]"`.
   - `redacts_sk_key_at_min_length` — `"sk-ABCDEFGH"` → `"[REDACTED]"`; `"sk-ABCDEFG"` (7) unchanged.
   - `redacts_google_key` — `"AIza"` + 20 × `"A"` → `"[REDACTED]"`; with 19 unchanged.
   - `redacts_github_token` — `"ghp_"` + 20 × `"a"` → `"[REDACTED]"`; `"ghp_"` + 20 × `"-"` unchanged.
   - `multiple_matches_in_one_line` — one Bearer and one `sk-` in the same string are both redacted.
   - `plain_text_unchanged` — `"cargo test passed in 3.2s"` unchanged.

[POST_GATE]
- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets --locked -- -D warnings
- cargo test --workspace --locked
- cargo deny check
- cargo llvm-cov --workspace --locked --fail-under-lines 80

[HALT_INVARIANT]
Halt if any post-gate fails, if a file outside [SCOPE_LOCK] would change, or if this step conflicts with the spec (report the conflict; the spec wins).
```

---

## Phase A — `orrery-core` (Steps 6–26)

### STEP 6: Plan Step Parser

* **Recommended Command:** `/goal`

Scope note (written 2026-11-13, checked against the Step 5 tree: 39 tests, all gates green):
- **`lib.rs`** has `pub mod config;` and `pub mod security;` (lines 1–2). `Error::PlanParse { line: usize, message: String }` (line 33) and `Error::Io { path, source }` (line 9) already exist, so this step adds no variant.
- **No `sha2` yet** in either manifest. `sha2 = "0.11.1"` is the spec §3.1 line, resolved and `cargo deny`-checked 2026-11-12.
- **Why Gemini halted on the old block (2026-11-13):** the prompt it was given said 36 steps, while this file has 37. The prompt was a stale copy. This file is the source now (see "Who runs what").
- **Acceptance fixture marker:** this file's step headings are `### STEP <N>: <title>`, so the fixture parses with marker `"### STEP "`. Each title then starts `"<N>: "` and numbers 1..=37. Spec §5.4 says the same, as of 2026-11-13. The product default `step_marker = "## Step "` in `config.rs` is for users' plans and doesn't change.

```text
[STEP_ID]
STEP 6: plan.rs — ImplementationPlan / PlanStep parser with fence tracking, contiguous numbering and SHA-256 step hashes

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:700-717 (§9.2: signatures in the rust block, then the normalize/fence/title/body/number/hash rules; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:343-355 (§5.4: parser summary and acceptance fixture)
  - ORRERY_TECHNICAL_SPECIFICATION.md:649-656 (§9.0: derives, test placement)
  - crates/orrery-core/src/lib.rs:1-2 (module list), :8-13 (Io variant), :32-33 (PlanParse variant)
  - STEPPED_IMPLEMENTATION_PLAN.md (the acceptance fixture; read only)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No new Error variant. No `hex` or `regex` crate: hex is hand-written per §9.2. config.rs is untouched (its `step_marker = "## Step "` default stays). This file and the spec are never edited.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && test ! -e crates/orrery-core/src/plan.rs && ! grep -q '^sha2' Cargo.toml && grep -q 'PlanParse { line: usize, message: String }' crates/orrery-core/src/lib.rs && sed -n 700p $S | grep -q '^### 9.2 ' && sed -n 343p $S | grep -q '^### 5.4 ' && sed -n 354p $S | grep -q 'marker `### STEP `' && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 37

[MUTATION_SPEC]
1. Root Cargo.toml `[workspace.dependencies]`: add `sha2 = "0.11.1"` (alphabetical, after `serde_json`). crates/orrery-core/Cargo.toml `[dependencies]`: add `sha2.workspace = true`. Run `cargo fetch`.
2. lib.rs: add `pub mod plan;` between `pub mod config;` and `pub mod security;`.
3. plan.rs: the §9.2 rust block (spec lines 701-711) as written, implementing the rules on spec lines 712-716. `PlanStep` and `ImplementationPlan` derive `Debug, Clone, PartialEq, Eq`. `from_file` sets `source_path = Some(path.to_path_buf())`. A read error becomes `Error::Io { path, source }`.
4. Tests in `#[cfg(test)] mod tests` at the bottom of plan.rs. Marker `"## S "` unless stated otherwise:
   - `sha256_hex_known_vector`: `sha256_hex(b"abc")` == `"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"`.
   - `parses_preamble_and_steps`: input `"intro\n## S 1: a\nbody a\n## S 2: b\nbody b\n"`. `preamble == "intro"`; titles `"1: a"`, `"2: b"`; bodies `"body a"`, `"body b"`; `index` 0, 1; `number` 1, 2.
   - `marker_inside_backtick_fence_ignored`: input `"## S 1: a\n` + three backticks + `\n## S 2: fake\n` + three backticks + `\n"`. One step, and its body contains `"## S 2: fake"`.
   - `marker_inside_tilde_fence_ignored`: the same with `~~~`.
   - `longer_fence_contains_shorter_fence_line`: a step whose body opens a 4-backtick fence, then has a 3-backtick line and a `"## S 2: fake"` line, then closes the 4-backtick fence. Still one step.
   - `unclosed_fence_errors_with_line`: input `"## S 1: a\ntext\n` + three backticks + `\n## S 2: b\n"` gives `Error::PlanParse { line: 3, .. }`.
   - `empty_marker_rejected`: `parse("## S 1: a\n", "")` matches `Error::PlanParse { .. }`.
   - `zero_steps_rejected`: `"no markers here\n"` matches `Error::PlanParse { .. }`.
   - `numbering_gap_rejected`: `"## S 1: a\n## S 3: b\n"` gives `Error::PlanParse { line: 2, .. }`.
   - `mixed_numbered_and_unnumbered_rejected`: `"## S 1: a\n## S b\n"` gives `Error::PlanParse { line: 2, .. }`.
   - `unnumbered_titles_use_index`: `"## S alpha\n## S beta\n"` gives numbers 1, 2.
   - `crlf_and_lf_hash_identical`: the `parses_preamble_and_steps` input with `"\n"` and with `"\r\n"`. Every `sha256_hex` and `plan_sha256()` is equal.
   - `body_edit_changes_hash`: the same input with `"body b"` changed to `"body c"`. Step 2's hash and `plan_sha256()` differ; step 1's hash is equal.
   - `step_lookup_by_number`: on the `parses_preamble_and_steps` plan, `step(2)` has title `"2: b"`; `step(3)` and `step(0)` are `None`.
   - `from_file_reads_and_sets_source_path`: write the `parses_preamble_and_steps` input to `tempfile::TempDir` + `plan.md`. `from_file` gives 2 steps and `source_path == Some(<that path>)`.
   - `from_file_missing_is_io_error`: a missing file in a TempDir matches `Error::Io { .. }`.
   - `acceptance_fixture_counts_plan_steps`: `ImplementationPlan::parse(include_str!("../../../STEPPED_IMPLEMENTATION_PLAN.md"), "### STEP ")`. `steps.len() == 37`; the `number`s equal `(1..=37).collect::<Vec<_>>()`; `steps[5].title` starts with `"6: "`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^sha2 = "0.11.1"$' Cargo.toml && grep -q '^sha2.workspace = true$' crates/orrery-core/Cargo.toml && grep -q '^pub mod plan;$' crates/orrery-core/src/lib.rs && ! grep -qE '^(hex|regex)' Cargo.toml crates/orrery-core/Cargo.toml && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^plan::tests::(sha256_hex_known_vector|parses_preamble_and_steps|marker_inside_backtick_fence_ignored|marker_inside_tilde_fence_ignored|longer_fence_contains_shorter_fence_line|unclosed_fence_errors_with_line|empty_marker_rejected|zero_steps_rejected|numbering_gap_rejected|mixed_numbered_and_unnumbered_rejected|unnumbered_titles_use_index|crlf_and_lf_hash_identical|body_edit_changes_hash|step_lookup_by_number|from_file_reads_and_sets_source_path|from_file_missing_is_io_error|acceptance_fixture_counts_plan_steps): test$')" -eq 17

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

Decisions the contract leaves open:
- **The acceptance test reads this file at compile time.** An unbalanced code fence or a renumbered heading here breaks `cargo test` for every later step. Whoever edits this file runs `cargo test -p orrery-core --lib --locked plan::tests::acceptance_fixture_counts_plan_steps` afterwards.
- **Two tests are new** compared with the 2026-11-12 block: `mixed_numbered_and_unnumbered_rejected` and `step_lookup_by_number`. Both test §9.2 rules the old list didn't cover.

---

### STEP 7: Agent Reports

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13 against the Step 5 tree. Claude re-checks the `PRE_GATE` against the Step 6 tree before handing it off.

```text
[STEP_ID]
STEP 7: checkpoint.rs part 1 — AgentReport, ReportStatus, SubtaskAllocation, validate_for_role, report_json_schema, StampedReport

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/checkpoint.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:718-747 (§9.3 first rust block + validate_for_role rules 1-5 + report_json_schema; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:356-381 (§5.5: status-per-role table)
  - ORRERY_TECHNICAL_SPECIFICATION.md:649-656 (§9.0)
  - crates/orrery-core/src/config.rs (RoleConfig, RoleKind; validate_safe_relative_path for write scopes)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Nothing from the second §9.3 block (WorkflowCheckpoint, CheckpointManager: Step 8). No uuid yet.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^pub mod plan;$' crates/orrery-core/src/lib.rs && test ! -e crates/orrery-core/src/checkpoint.rs && ! grep -q '^chrono' Cargo.toml && sed -n 718p $S | grep -q '^### 9.3 ' && sed -n 748p $S | grep -q '^```rust'

[MUTATION_SPEC]
1. Root `[workspace.dependencies]`: `chrono = { version = "0.4.45", default-features = false, features = ["clock", "std", "serde"] }`. Crate `[dependencies]`: `chrono.workspace = true`. Run `cargo fetch`.
2. lib.rs: `pub mod checkpoint;` (alphabetical, before `pub mod config;`).
3. checkpoint.rs: the first §9.3 rust block (spec lines 719-738), with `validate_for_role` applying rules 1-5 (lines 739-744) in that order and `report_json_schema` per lines 746-747.
4. Tests (test helper `fn role(kind: RoleKind) -> RoleConfig`, a free choice):
   - `orchestrator_statuses`: `Dispatch`/`StepPassed`/`Escalate` allowed; the other 4 rejected.
   - `implementer_statuses`: `Complete`/`Blocked` allowed; others rejected.
   - `validator_statuses`: `Confirmed`/`Denied` allowed; others rejected.
   - `summary_empty_or_too_long_rejected`: `"  "` rejected; 4096 bytes accepted; 4097 rejected.
   - `dispatch_requires_target_and_allocations`: with `stage_count = 3`, each of these is rejected: missing `target_stage`, `target_stage = 0`, `target_stage = 3`, empty allocations.
   - `dispatch_rejects_bad_write_scope`: allocation write scope `"../x"` rejected.
   - `non_dispatch_rejects_target_or_allocations`.
   - `feedback_required_for_denied_blocked_escalate`.
   - `unknown_field_rejected`: TOML with an extra key fails to deserialize.
   - `stamped_report_toml_round_trip`.
   - `json_schema_required_matches_struct`:
     - schema `required` == `["status","summary"]`;
     - schema property names == keys of a fully populated `AgentReport` serialized to JSON;
     - `status.enum` has 7 entries;
     - a JSON value with only `status` + `summary` deserializes into `AgentReport`, and one missing `summary` doesn't.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^chrono = ' Cargo.toml && grep -q '^pub mod checkpoint;$' crates/orrery-core/src/lib.rs && ! grep -q 'struct WorkflowCheckpoint' crates/orrery-core/src/checkpoint.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^checkpoint::tests::(orchestrator_statuses|implementer_statuses|validator_statuses|summary_empty_or_too_long_rejected|dispatch_requires_target_and_allocations|dispatch_rejects_bad_write_scope|non_dispatch_rejects_target_or_allocations|feedback_required_for_denied_blocked_escalate|unknown_field_rejected|stamped_report_toml_round_trip|json_schema_required_matches_struct): test$')" -eq 11

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 8: Workflow Checkpoint & Reconcile

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. `config::atomic_write` is `pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()>` (config.rs:1274).

```text
[STEP_ID]
STEP 8: checkpoint.rs part 2 — WorkflowCheckpoint (new, reconcile, reset_from), ReconcileOutcome, CheckpointManager

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/checkpoint.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:748-778 (§9.3 second rust block + reconcile rule; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:125-146 (§4: checkpoints/ layout and report file names)
  - crates/orrery-core/src/config.rs:1274 (atomic_write; reuse, don't re-implement)
  - crates/orrery-core/src/plan.rs (ImplementationPlan::parse for test plans)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. lib.rs is not edited (the module exists). Every write goes through config::atomic_write.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct AgentReport' crates/orrery-core/src/checkpoint.rs && ! grep -q 'struct WorkflowCheckpoint' crates/orrery-core/src/checkpoint.rs && ! grep -q '^uuid' Cargo.toml && sed -n 748p $S | grep -q '^```rust' && grep -q '^pub fn atomic_write' crates/orrery-core/src/config.rs

[MUTATION_SPEC]
1. Root: `uuid = { version = "1.29.2", features = ["v4", "serde"] }`. Crate: `uuid.workspace = true`. Run `cargo fetch`.
2. checkpoint.rs: the second §9.3 rust block (spec lines 748-776): `StepStatus`, `EnginePhase`, `OperatorDecision`, `HookResult`, `WorkflowCheckpoint` (`new`, `reconcile`, `reset_from`), `ReconcileOutcome`, `CheckpointManager`. `reconcile` follows spec lines 777-778.
3. Tests (TempDir; plans built with `ImplementationPlan::parse`):
   - `new_checkpoint_all_pending`.
   - `state_save_load_round_trip`.
   - `load_state_missing_is_none`.
   - `report_path_format`: `save_report` returns a path ending `step_001/round_02_stage_01_local-coder.toml`.
   - `load_reports_filters_and_sorts`: 3 reports over 2 rounds. `round: Some(1)` returns only round 1; `None` returns all, in (round, stage, agent) order.
   - `delete_reports_removes_round_only`.
   - `reconcile_unchanged`.
   - `reconcile_accepts_later_edit`: step 3 edited while current is step 1 gives `Updated { changed_steps: [2], .. }`, and the stored hash changes.
   - `reconcile_accepts_appended_step`.
   - `reconcile_rejects_passed_step_edit`: gives `Error::Engine { step_number: 1, .. }`.
   - `reconcile_rejects_current_in_progress_edit`.
   - `reconcile_removed_pending_ok_removed_passed_err`.
   - `reset_from_marks_later_pending`: steps 1-3 `Passed`, then `reset_from(2)`, gives `[Passed, Pending, Pending]` and `current_step_index == 1`.
   - `unknown_field_in_state_rejected`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^uuid = ' Cargo.toml && grep -q 'atomic_write' crates/orrery-core/src/checkpoint.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^checkpoint::tests::(new_checkpoint_all_pending|state_save_load_round_trip|load_state_missing_is_none|report_path_format|load_reports_filters_and_sorts|delete_reports_removes_round_only|reconcile_unchanged|reconcile_accepts_later_edit|reconcile_accepts_appended_step|reconcile_rejects_passed_step_edit|reconcile_rejects_current_in_progress_edit|reconcile_removed_pending_ok_removed_passed_err|reset_from_marks_later_pending|unknown_field_in_state_rejected): test$')" -eq 14

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 9: Live Stream Hub & Rotating Log

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. tokio's feature list is replaced (not appended) at Steps 9, 10, 11 and 33 (spec §3.2).

```text
[STEP_ID]
STEP 9: stream_log.rs — LiveStreamHub (ring, redaction, rotating JSON-lines log, broadcast) and tail_log

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/stream_log.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:779-801 (§9.4 rust block + file format, emit order, rotation, oversize rule; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:382-390 (§5.6)
  - ORRERY_TECHNICAL_SPECIFICATION.md:112-124 (§3.2 tokio features: Step 9 row)
  - crates/orrery-core/src/security.rs (SecretRedactor::redact returns Result)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. tokio features exactly ["sync"] in this step.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'struct WorkflowCheckpoint' crates/orrery-core/src/checkpoint.rs && test ! -e crates/orrery-core/src/stream_log.rs && ! grep -q '^tokio' Cargo.toml && sed -n 779p $S | grep -q '^### 9.4 '

[MUTATION_SPEC]
1. Root: `tokio = { version = "1.54.1", features = ["sync"] }`. Crate: `tokio.workspace = true`. Run `cargo fetch`.
2. lib.rs: `pub mod stream_log;` (alphabetical).
3. stream_log.rs: §9.4 as written (spec lines 780-796), with the emit order, rotation and oversize-line rules on lines 797-801.
4. Tests (TempDir; small caps `max_file_bytes = 512`, `max_files = 3`, `ring_capacity = 4`):
   - `ring_evicts_oldest`: after 6 emits, `recent(10)` returns the last 4 in order.
   - `secret_redacted_in_ring_and_file`: a registered secret never appears in `recent` or in any log file.
   - `rotation_order`: after enough emits, `.log`, `.log.1` and `.log.2` exist, and `.log.2` holds the oldest surviving events.
   - `oldest_file_dropped`: `.log.3` never exists.
   - `total_bytes_never_exceed_cap`: 1,000 emits; after each, the three file sizes sum to ≤ `512 * 3`.
   - `oversize_line_is_shortened`: one event with 2,000-char text is written as a line ≤ 512 bytes.
   - `subscriber_receives_redacted_event`: a `tokio::sync::broadcast` receiver's `try_recv` gets it (no runtime needed).
   - `emit_without_subscribers_is_ok`.
   - `tail_log_reads_across_rotated_files`: returns the last N lines, oldest first, across `.log.2`, `.log.1` and `.log`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^tokio = { version = "1.54.1", features = \["sync"\] }$' Cargo.toml && grep -q '^pub mod stream_log;$' crates/orrery-core/src/lib.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^stream_log::tests::(ring_evicts_oldest|secret_redacted_in_ring_and_file|rotation_order|oldest_file_dropped|total_bytes_never_exceed_cap|oversize_line_is_shortened|subscriber_receives_redacted_event|emit_without_subscribers_is_ok|tail_log_reads_across_rotated_files): test$')" -eq 9

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 10: MCP Gatekeeper, WriteScope & Mock Transport

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. `config::format_mapped_tool_name` (config.rs:1098) and `config::validate_concrete_tool_ref` (config.rs:1116) are public; reuse them.

```text
[STEP_ID]
STEP 10: mcp.rs part 1 — McpTransport/McpConnector traits, WriteScope, McpGatekeeper, result helpers, mocks; Error::Mcp

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/mcp.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:802-843 (§9.5 rust block + path normalization + execute_for_role order; binding. The RmcpTransport::connect bullet is Step 11)
  - ORRERY_TECHNICAL_SPECIFICATION.md:418-430 (§5.8)
  - ORRERY_TECHNICAL_SPECIFICATION.md:298-324 (§5.1: Mcp variant text)
  - crates/orrery-core/src/config.rs:1098 (format_mapped_tool_name), :1116 (validate_concrete_tool_ref)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No RmcpTransport/RmcpConnector and no rmcp/reqwest dependency (Step 11).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^pub mod stream_log;$' crates/orrery-core/src/lib.rs && test ! -e crates/orrery-core/src/mcp.rs && ! grep -q '^async-trait' Cargo.toml && sed -n 802p $S | grep -q '^### 9.5 '

[MUTATION_SPEC]
1. Root: add `async-trait = "0.1.92"`; replace the tokio line's features with `["sync", "macros", "rt"]`. Crate: `async-trait.workspace = true`. Run `cargo fetch`.
2. lib.rs: `pub mod mcp;` (alphabetical) and the variant `#[error("MCP error on {server_id}")] Mcp { server_id: String, #[source] source: Box<dyn std::error::Error + Send + Sync> }`, placed after `Keychain` in §5.1 order.
3. mcp.rs, from §9.5: `McpToolSchema`, `McpTransport`, `McpConnector`, `WriteScope`, `scopes_overlap`, `tool_result_is_error`, `tool_result_text`, `McpGatekeeper`, `MockMcpTransport`, `MockMcpConnector`.
4. Tests (`#[tokio::test]` where async):
   - `exact_pattern_allows_only_that_tool`.
   - `server_wildcard_allows_server_tools`.
   - `star_star_not_honored`.
   - `disallowed_call_is_security_error_and_never_reaches_transport`: the mock's `calls()` is empty afterwards.
   - `unregistered_server_is_security_error`.
   - `write_tool_path_outside_scope_rejected`: scope `["src"]`, path `"docs/a.md"` gives `Error::Security` and zero calls.
   - `write_tool_path_inside_scope_allowed`: `"src/lib.rs"` reaches the mock.
   - `write_tool_dotdot_rejected`: `"src/../etc/x"` rejected.
   - `write_tool_non_string_path_rejected`.
   - `non_write_tool_ignores_scope`.
   - `anywhere_scope_contains_relative_paths`.
   - `anywhere_scope_rejects_absolute`.
   - `scopes_overlap_cases`: `("src","src/lib.rs")` true, `("src","src2")` false, `("./src/","src")` true.
   - `tools_for_role_filters_catalog`: after `refresh_catalog`, only allowed tools are returned.
   - `tool_result_helpers`: `isError: true` is detected; text parts are joined with `"\n"`.
   - `failing_tool_returns_mcp_error`.
   - `mock_connector_unknown_server_errors`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^async-trait = "0.1.92"$' Cargo.toml && grep -q 'features = \["sync", "macros", "rt"\]' Cargo.toml && grep -q '^pub mod mcp;$' crates/orrery-core/src/lib.rs && ! grep -q 'Rmcp' crates/orrery-core/src/mcp.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^mcp::tests::(exact_pattern_allows_only_that_tool|server_wildcard_allows_server_tools|star_star_not_honored|disallowed_call_is_security_error_and_never_reaches_transport|unregistered_server_is_security_error|write_tool_path_outside_scope_rejected|write_tool_path_inside_scope_allowed|write_tool_dotdot_rejected|write_tool_non_string_path_rejected|non_write_tool_ignores_scope|anywhere_scope_contains_relative_paths|anywhere_scope_rejects_absolute|scopes_overlap_cases|tools_for_role_filters_catalog|tool_result_helpers|failing_tool_returns_mcp_error|mock_connector_unknown_server_errors): test$')" -eq 17

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 11: MCP Transport via `rmcp`

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. `deny.toml` has no `[graph]` table yet. `cargo deny` passes today, but `reqwest`/`rustls` bring in the Android-only `webpki-root-certs` (CDLA-Permissive-2.0), which fails the license check unless the targets are limited (spec §8).

Amended 2026-11-14 after Step 10's review: `execute_for_role` only checked path args via `args.get(..)`, so a JSON array or string as args skipped the write-scope check. The spec relied on `RmcpTransport::call_tool` rejecting non-object args, which can't be unit-tested without a live server. Spec §9.5 line 841 now has check (0) in the gatekeeper itself, and this step adds it plus `non_object_args_rejected_before_transport`.

```text
[STEP_ID]
STEP 11: mcp.rs part 2 — RmcpTransport + RmcpConnector (stdio, streamable HTTP), Error::Http, deny.toml targets, live_mcp test

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - deny.toml
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/mcp.rs
  - crates/orrery-core/tests/live_mcp.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:802-843 (§9.5: RmcpTransport, RmcpConnector and the RmcpTransport::connect bullet; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:621-644 (§8: deny targets, live-test env vars)
  - ORRERY_TECHNICAL_SPECIFICATION.md:112-124 (§3.2: Step 11 tokio row)
  - crates/orrery-core/tests/live_keyring.rs (live-test layout to follow)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No openssl. The live test is compiled, never run.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct McpGatekeeper' crates/orrery-core/src/mcp.rs && ! grep -q '^rmcp' Cargo.toml && ! grep -q '^\[graph\]' deny.toml && test ! -e crates/orrery-core/tests/live_mcp.rs && sed -n 802p $S | grep -q '^### 9.5 '

[MUTATION_SPEC]
1. Root `[workspace.dependencies]`:
     reqwest = { version = "0.13.5", default-features = false, features = ["rustls", "json", "stream"] }
     rmcp = { version = "3.9.0", default-features = false, features = ["client", "transport-child-process", "transport-streamable-http-client-reqwest", "reqwest"] }
   and replace tokio's features with `["sync", "macros", "rt", "process", "io-util", "time"]`. Crate: `reqwest.workspace = true`, `rmcp.workspace = true`, and
     [[test]]
     name = "live_mcp"
     required-features = ["live-backends"]
   Run `cargo fetch`.
2. deny.toml: append
     [graph]
     targets = ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"]
3. lib.rs: variant `#[error("HTTP error")] Http(#[source] reqwest::Error)` in §5.1 order (after `Agent`).
4. mcp.rs: §9.5 `RmcpTransport` (+ its `McpTransport` impl) and `RmcpConnector`, built exactly as the `RmcpTransport::connect` bullet says. Also add check (0) from the `execute_for_role` bullet (spec line 841) as the first statement of `McpGatekeeper::execute_for_role`: `if !args.is_object()` → `Error::Security`, before the allowed-tool check.
5. tests/live_mcp.rs: `live_stdio_list_and_call`. Read `ORRERY_LIVE_MCP_CMD` and split it on whitespace into command + args (a missing var is a `panic!` with a clear message). Connect; `list_tools` is non-empty; call the first tool with `{}` and assert an `Ok` or an MCP-level error result, not a transport error.
6. Unit tests in mcp.rs:
   - `missing_http_secret_is_keychain_error_before_network`: `StreamableHttp` at `https://mcp.example.com/mcp` with a keychain pair and an empty `InMemorySecretStore` gives `Error::Keychain`.
   - `stdio_missing_command_errors`: command `"orrery-test-no-such-binary"` gives an `Err` (any variant), no panic.
   - `non_object_args_rejected_before_transport` (`#[tokio::test]`): a gatekeeper with a `MockMcpTransport` whose tool is a registered write tool and allowed for the role. Calling it with `json!(["src/lib.rs"])` and with `json!("src/lib.rs")` each gives `Error::Security`, and the mock's `calls()` is empty afterwards.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo clippy -p orrery-core --all-targets --features live-backends --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! cargo tree --locked -i openssl-sys >/dev/null 2>&1 && grep -q '^\[graph\]$' deny.toml && grep -q 'fn live_stdio_list_and_call' crates/orrery-core/tests/live_mcp.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^mcp::tests::(missing_http_secret_is_keychain_error_before_network|stdio_missing_command_errors|non_object_args_rejected_before_transport): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 12: Inference Server Config (Attach to Existing Servers)

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. config.rs still has the old shape: `InferenceGpu` (line 844, with private repr types), `UnloadStrategy` (line 895), `InferenceConfig` (line 903). This step replaces it. Orrery attaches to model servers the operator already runs. It never sets images, ports, GPUs, memory or volumes for them.

```text
[STEP_ID]
STEP 12: config.rs — InferenceConfig to the §9.6a attach-only shape (InferenceMode, InferenceLifecycle, chat_url, validate); old GPU/unload types removed

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:922-955 (§9.6a rust block + mode/lifecycle tables; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:204-280 (§4.3: the three inference examples, used as fixtures)
  - crates/orrery-core/src/config.rs:840-930 (current InferenceGpu, UnloadStrategy, InferenceConfig)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `InferenceFile` and `ProjectConfig.inference` stay. No fixture or test mentions any server product other than llama.cpp. `Compose.file` may be absolute or relative, but fixtures use relative placeholders.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct RmcpConnector' crates/orrery-core/src/mcp.rs && grep -q 'pub enum InferenceGpu' crates/orrery-core/src/config.rs && grep -q 'pub enum UnloadStrategy' crates/orrery-core/src/config.rs && sed -n 922p $S | grep -q '^### 9.6a '

[MUTATION_SPEC]
1. config.rs: replace `InferenceConfig` with the §9.6a shape: `InferenceMode`, `InferenceLifecycle`, `chat_url`, `validate`, `default_true`, `default_startup_timeout` (300). Delete `InferenceGpu`, its private repr types, and `UnloadStrategy`.
2. Rewrite every existing inference test and TOML fixture in config.rs to the new shape. The three §4.3 examples are the fixtures.
3. Tests (in config::tests):
   - `inference_defaults`: TOML with only `inference_id` + `endpoint_url` gives `mode == Single`, `lifecycle == External`, `unload_after_stage == true` and `startup_timeout_secs == 300`.
   - `inference_spec_examples_round_trip`: the three §4.3 examples parse, validate and round-trip.
   - `inference_chat_url_trims_slash`: `"http://127.0.0.1:8080/"` gives `"http://127.0.0.1:8080/v1/chat/completions"`.
   - `inference_rejects_bad_endpoint`: `"127.0.0.1:8080"` and `"ftp://x"` are rejected.
   - `inference_rejects_empty_container_and_compose`: `Container { name: "" }` and `Compose { file: "" }` are rejected.
   - `inference_rejects_removed_fields`: TOML containing `image`, `gpu`, `host_port` or `models_volume` fails (`deny_unknown_fields`).
   - `inference_rejects_embedded_secret_in_endpoint`: an endpoint containing `sk-ABCDEFGH12345678` is rejected.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -qE 'InferenceGpu|UnloadStrategy|models_volume|keep_alive' crates/orrery-core/src/config.rs && ! grep -rqi 'ollama' crates && grep -q 'pub enum InferenceLifecycle' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(inference_defaults|inference_spec_examples_round_trip|inference_chat_url_trims_slash|inference_rejects_bad_endpoint|inference_rejects_empty_container_and_compose|inference_rejects_removed_fields|inference_rejects_embedded_secret_in_endpoint): test$')" -eq 7

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 13: Container & Inference Types, Mocks & Pure Helpers

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. Only the pure parts and mocks of §9.6. Real Docker comes in Steps 14–15.

```text
[STEP_ID]
STEP 13: docker.rs part 1 — container/inference types and traits, mocks, effective_concurrency, mounts_for, unload_request, cli_container_name, agent_io_dir

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/docker.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:844-921 (§9.6 rust block + effective_concurrency and mounts_for bullets; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:391-417 (§5.7, §5.7.1 mounts, §5.7.2 guardrails)
  - ORRERY_TECHNICAL_SPECIFICATION.md:922-955 (§9.6a: Router unload endpoint)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No DockerComposeCli, DockerInferenceControl, ResourceManager or BollardContainerBackend (Steps 14-15). No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub enum InferenceLifecycle' crates/orrery-core/src/config.rs && test ! -e crates/orrery-core/src/docker.rs && sed -n 844p $S | grep -q '^### 9.6 '

[MUTATION_SPEC]
1. lib.rs: `pub mod docker;` (alphabetical).
2. docker.rs, from §9.6: `EnvValue`, `MountSpec`, `ContainerState`, `ExitStatus`, `ContainerSpec`, `ContainerBackend`, `ComposeRunner`, `InferenceControl`, `InferenceCall`, `MockInferenceControl`, `unload_request`, `MockCall`, `MockRunScript`, `MockContainerBackend`, `cli_container_name`, `agent_io_dir`, `effective_concurrency`, `mounts_for`.
   - `MockContainerBackend`:
     - `start` of a name that wasn't added gives the §9.6 `Error::Validation`; `start` sets `Running`;
     - `inspect` of an unknown name gives `Missing`;
     - `stop` gives `Exited { code: 0 }`; `remove` gives `Missing`;
     - `run_to_completion` sleeps the delay (if set), calls the script, feeds each output line to `on_output`, records `RunToCompletion`, and returns `ExitStatus { code }`.
   - `MockInferenceControl`: `is_running` reads the set; `start` adds and `stop` removes; `wait_ready`/`unload` record and return `Ok`. Every call is recorded.
3. Tests:
   - `concurrency_non_writer_uses_cap`: max 4 with 2 agents gives 2; max 2 with 5 agents gives 2; 0 agents gives 1.
   - `concurrency_writer_without_scopes_is_one`.
   - `concurrency_writer_disjoint_scopes`: `["src/a"]` and `["src/b"]` give the cap.
   - `concurrency_writer_overlapping_scopes_is_one`: `["src"]` vs `["src/lib.rs"]`.
   - `concurrency_writer_with_rw_cli_is_one`.
   - `mounts_local_and_cloud_empty`.
   - `mounts_cli_readonly`.
   - `mounts_cli_readwrite`.
   - `mounts_cli_none_has_no_project_mount`.
   - `mounts_never_bind_orrery_dir`: for every mount mode, no `Bind.host` equals `<root>/.orrery`.
   - `unload_request_router_only`: `Router` gives `("http://127.0.0.1:8081/models/unload", {"model": m})`; `Single` gives `None`.
   - `cli_container_name_format`.
   - `mock_start_unknown_container_fails` (`#[tokio::test]`).
   - `mock_records_calls_and_runs_script` (`#[tokio::test]`).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^pub mod docker;$' crates/orrery-core/src/lib.rs && ! grep -qE 'struct (ResourceManager|BollardContainerBackend|DockerComposeCli|DockerInferenceControl)' crates/orrery-core/src/docker.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^docker::tests::(concurrency_non_writer_uses_cap|concurrency_writer_without_scopes_is_one|concurrency_writer_disjoint_scopes|concurrency_writer_overlapping_scopes_is_one|concurrency_writer_with_rw_cli_is_one|mounts_local_and_cloud_empty|mounts_cli_readonly|mounts_cli_readwrite|mounts_cli_none_has_no_project_mount|mounts_never_bind_orrery_dir|unload_request_router_only|cli_container_name_format|mock_start_unknown_container_fails|mock_records_calls_and_runs_script): test$')" -eq 14

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 14: ResourceManager, Inference Control & Path Scope

* **Recommended Command:** `/boost`

Scope note: written 2026-11-13; amended 2026-11-14 after Step 13's review.
- Step 13's `/workspace` bind exposed `<root>/.orrery` to CLI agents. A `ReadWrite` agent could then edit `.orrery/mcp/servers.toml`, whose stdio commands Orrery runs on the host, or forge checkpoints. This step masks it.
- It also adds the path-scope rules (spec §9.6a): project-scope config holds only relative paths, and compose files are resolved and checked before Orrery ever runs `docker compose`.
- `external_server_never_started` needs a `ComposeRunner` that records calls. If §9.6 doesn't define one, write a private one inside `mod tests` (a free choice).

```text
[STEP_ID]
STEP 14: docker.rs part 2 — DockerComposeCli (+ compose_args), DockerInferenceControl, ResourceManager, StageLease, SlotPermit, .orrery mask in mounts_for; config.rs — ConfigScope, resolve_compose_file, project-scope path checks

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/docker.rs
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:844-921 (§9.6: DockerComposeCli, begin_stage steps 1-5, end_stage, shutdown, mounts_for; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:922-955 (§9.6a: path scope, ConfigScope, resolve_compose_file, project-scope MCP checks, lifecycle table, readiness; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:410-417 (§5.7.1 mounts, §5.7.2)
  - ORRERY_TECHNICAL_SPECIFICATION.md:204-280 (§4.3 inference examples, used as fixtures)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No bollard (Step 15). Tests never run docker: compose argv is checked through compose_args only.
  - A resolved (absolute) path is never written to a project-scope file. No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct MockContainerBackend' crates/orrery-core/src/docker.rs && ! grep -q 'struct ResourceManager' crates/orrery-core/src/docker.rs && ! grep -q 'enum ConfigScope' crates/orrery-core/src/config.rs && sed -n 844p $S | grep -q '^### 9.6 ' && sed -n 922p $S | grep -q '^### 9.6a ' && sed -n 939p $S | grep -q 'resolve_compose_file' && sed -n 911p $S | grep -q 'agent_io_dir/mask'

[MUTATION_SPEC]
1. docker.rs, from §9.6: `DockerComposeCli` (+ `ComposeRunner`), `DockerInferenceControl` (+ `new`, `InferenceControl`), `ResourceManager` (`new`; `begin_stage` steps 1-5; `end_stage`; `shutdown`), `StageLease` (`acquire_slot`, `concurrency`, `Drop`), `SlotPermit`.
   - `DockerComposeCli` builds its argv with a private pure fn `compose_args(file, service, op) -> Vec<String>`.
   - Each `ComposeRunner` method first rejects a relative `file` with the §9.6 `Error::Validation`, before any process starts.
2. docker.rs, `mounts_for` (spec line 911): when the project is mounted, insert `Bind { agent_io_dir.join("mask"), "/workspace/.orrery", read_only: true }` right after the `/workspace` bind. Order: `/workspace`, mask, `/orrery/in`, `/orrery/out`. `WorkspaceMount::None` gets no mask. Update Step 13's `mounts_cli_readonly` and `mounts_cli_readwrite` to expect the mask.
3. config.rs, from §9.6a (spec lines 923 and 939):
   - `pub enum ConfigScope { Project, Machine }` (derive `Debug, Clone, Copy, PartialEq, Eq`).
   - `pub fn resolve_compose_file(..)` exactly as specified. Reuse `resolve_safe_within_dir` for the Project case.
   - `McpServerConfig::validate_project_scope(&self) -> Result<()>`: a Stdio `command` containing `/` or `` → `Error::Validation { field: "transport.command", .. }`; any `args` entry where `Path::new(a).is_absolute()` → `Error::Validation { field: "transport.args", .. }`.
   - `InferenceConfig::validate_project_scope(&self) -> Result<()>`: a Compose `file` that `is_absolute()` → the same `Error::Validation` as `resolve_compose_file` (Project).
   - `ConfigStore::load_inference`: resolve each Compose `file` with `resolve_compose_file` before `upsert_by_key`. Global entries use `Machine` with `global_dir()`; `.orrery/inference.toml` and `project.toml` entries use `Project`, after `validate_project_scope`.
   - `ConfigStore::load_mcp_servers`: call `validate_project_scope` on every project-scope entry.
   - `save_inference`, `save_mcp_server` and `save_project`: call `validate_project_scope` on what they write.
4. Fix Step 3's `config_store_layering_global_first_project_replaces_by_id` (it loads the global `router` Compose entry): create `<global_dir>/docker-models/router/compose.yaml` first, then assert that the loaded `file` equals its canonical path. Don't weaken any other assertion.
5. Tests (`#[tokio::test]` where async; `MockContainerBackend` + `MockInferenceControl`; TempDir project root and TempDir global dir; inference configs from the §4.3 examples; every path is built from a TempDir):
   docker::tests:
   - `second_begin_stage_fails_while_open`.
   - `begin_after_end_succeeds`.
   - `dropped_lease_does_not_block_next_stage`.
   - `stopped_server_started_and_waited`: a server that isn't running gets `Start`, then `WaitReady`.
   - `running_server_not_started_or_stopped`: `set_running(true)` first; no `Start`; `shutdown` records no `Stop`.
   - `external_server_never_started`: `DockerInferenceControl` with the mock backend and a recording `ComposeRunner`. `External` makes no container or compose calls.
   - `same_server_next_stage_not_restarted`: two stages on `coder-14b` give one `Start` and no `Stop`.
   - `single_mode_swapped_between_stages`: stage A uses `coder-14b`, stage B uses a different `Single` server. B's `begin_stage` records `Stop(coder-14b)` before `Start(other)`.
   - `router_unloads_models_next_stage_drops`: stage A uses router model `m1`, stage B uses router model `m2`. B's `begin_stage` records `Unload(router, m1)`; `m2` isn't unloaded.
   - `unload_after_stage_false_keeps_server`: no `Stop`/`Unload` between stages.
   - `end_stage_removes_cli_containers_and_agent_io`: `Remove(cli_container_name(..))` is recorded and `.orrery/agent_io/<run_id>` is gone.
   - `unknown_inference_id_is_validation_error`.
   - `slots_limit_parallelism`: with concurrency 1, a second `acquire_slot` doesn't complete while the first permit is held (a 50 ms `tokio::time::timeout` elapses).
   - `shutdown_unloads_router_and_stops_only_started`.
   - `compose_args_shapes`:
     - up: `["compose","-f",F,"up","-d",S]`;
     - down without a service: `[...,"down"]`;
     - down with a service: `[...,"stop",S]`;
     - ps: `[...,"ps","--status","running","-q",S]`.
   - `mounts_mask_orrery_dir`: `ReadOnly` and `ReadWrite` each give exactly one mount with `container == "/workspace/.orrery"`, `read_only: true`, host `agent_io_dir/mask`. `None` gives no mount whose container starts with `/workspace`.
   - `compose_cli_rejects_relative_file`: `DockerComposeCli.up(Path::new("compose.yaml"), None)` gives `Error::Validation` with `field == "compose"`.
   config::tests:
   - `project_compose_resolves_under_orrery`: `<root>/.orrery/compose/router.yaml` exists; `resolve_compose_file("compose/router.yaml", Project, ..)` returns its canonical path.
   - `project_compose_absolute_rejected`: an absolute path (from a TempDir) with `Project` gives `Error::Validation` with `field == "lifecycle.file"`.
   - `project_compose_escape_rejected`: `"../outside.yaml"` with `Project` gives `Error::PathTraversal`.
   - `machine_compose_absolute_outside_workspace_allowed`: an absolute file in a separate TempDir with `Machine` returns its canonical path.
   - `compose_inside_workspace_rejected`: an absolute `<root>/compose.yaml` with `Machine` gives `Error::Security`; an absolute `<root>/.orrery/compose.yaml` with `Machine` is `Ok`.
   - `compose_missing_file_is_io_error`.
   - `project_stdio_command_with_separator_rejected`: saving a project-scope Stdio server with command `"bin/server"` gives `Error::Validation` with `field == "transport.command"`, and nothing is written.
   - `project_stdio_absolute_arg_rejected`: loading a project `.orrery/mcp/servers.toml` whose args hold an absolute TempDir path gives `Error::Validation` with `field == "transport.args"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub struct ResourceManager' crates/orrery-core/src/docker.rs && grep -q 'fn compose_args' crates/orrery-core/src/docker.rs && grep -q '"/workspace/.orrery"' crates/orrery-core/src/docker.rs && grep -q 'pub fn resolve_compose_file' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^docker::tests::(second_begin_stage_fails_while_open|begin_after_end_succeeds|dropped_lease_does_not_block_next_stage|stopped_server_started_and_waited|running_server_not_started_or_stopped|external_server_never_started|same_server_next_stage_not_restarted|single_mode_swapped_between_stages|router_unloads_models_next_stage_drops|unload_after_stage_false_keeps_server|end_stage_removes_cli_containers_and_agent_io|unknown_inference_id_is_validation_error|slots_limit_parallelism|shutdown_unloads_router_and_stops_only_started|compose_args_shapes|mounts_mask_orrery_dir|compose_cli_rejects_relative_file): test$')" -eq 17 && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(project_compose_resolves_under_orrery|project_compose_absolute_rejected|project_compose_escape_rejected|machine_compose_absolute_outside_workspace_allowed|compose_inside_workspace_rejected|compose_missing_file_is_io_error|project_stdio_command_with_separator_rejected|project_stdio_absolute_arg_rejected): test$')" -eq 8

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 15: Docker Backend via `bollard`

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13; amended 2026-11-14. AMD/ROCm host: no NVIDIA device requests anywhere, and model servers are never created by Orrery. `connect()` takes no socket path: bollard's local defaults honor `DOCKER_HOST`, so no path ever lands in config (spec line 906).

```text
[STEP_ID]
STEP 15: docker.rs part 3 — BollardContainerBackend (connect() with no socket argument, create_body, ContainerBackend impl), Error::Docker, live_docker tests

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/docker.rs
  - crates/orrery-core/tests/live_docker.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:844-921 (§9.6: BollardContainerBackend and the create_body bullet; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:621-644 (§8: ORRERY_LIVE_CONTAINER, ORRERY_LIVE_IMAGE)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `start` never creates a container. No device_requests, devices, port_bindings or exposed_ports. The live tests never remove ORRERY_LIVE_CONTAINER.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct ResourceManager' crates/orrery-core/src/docker.rs && ! grep -q '^bollard' Cargo.toml && test ! -e crates/orrery-core/tests/live_docker.rs && sed -n 844p $S | grep -q '^### 9.6 ' && sed -n 906p $S | grep -q 'pub fn connect() -> Result<Self>'

[MUTATION_SPEC]
1. Root: `bollard = "0.21.1"`, `futures-util = "0.3.34"`. Crate: both as `.workspace = true`, and
     [[test]]
     name = "live_docker"
     required-features = ["live-backends"]
   Run `cargo fetch`.
2. lib.rs: variant `#[error("docker error")] Docker(#[source] bollard::errors::Error)` in §5.1 order (after `Report`).
3. docker.rs: `BollardContainerBackend::connect()` (`Docker::connect_with_local_defaults()`, no arguments), `create_body` (§9.6 bullet), and `ContainerBackend for BollardContainerBackend`:
   - `inspect`: `inspect_container`. 404 gives `Missing`; `state.running` gives `Running`; `state.status == created` gives `Created`; anything else gives `Exited { code: state.exit_code }`.
   - `start`: `inspect` first. `Missing` gives the §9.6 `Error::Validation`; `Running` gives `Ok`; anything else calls `start_container`.
   - `stop` and `remove` (`force: true`): 404 gives `Ok(())`.
   - `run_to_completion` (AgentCli), in order:
     - `create_container` with `create_body`;
     - `attach_container` (stdin, stdout, stderr, stream), then `start_container`;
     - write all of `stdin` to the attach input, then shut it down, concurrently (`tokio::join!`) with reading output via `futures_util::StreamExt`, split into lines for `on_output` (amended 2026-11-14 at review: sequential order can deadlock);
     - `wait_container`, returning `ExitStatus { code: status_code }`.
   Use the `bollard::query_parameters::*OptionsBuilder` types and `bollard::models::{ContainerCreateBody, HostConfig}`.
4. tests/live_docker.rs (a missing env var is a `panic!` with a clear message):
   - `live_start_stop_existing_container`: the container named by `ORRERY_LIVE_CONTAINER` (stopped is fine). `start`; `inspect` == `Running`; `stop`; `inspect` is `Exited`. It's never removed.
   - `live_run_to_completion_echoes_stdin`: image `ORRERY_LIVE_IMAGE`, `cmd ["cat"]`, stdin `"hello\n"`. Output contains `"hello"`, exit 0, then `remove`.
5. Unit tests (pure, no Docker):
   - `create_body_maps_image_cmd_env_memory`.
   - `create_body_binds_readonly_with_ro_suffix`.
   - `create_body_sets_no_gpu_or_ports`: `device_requests`, `devices`, `port_bindings` and `exposed_ports` are all `None`.
   - `secret_env_only_in_create_body`: `format!("{spec:?}")` doesn't contain the secret value; the `create_body` env does.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo clippy -p orrery-core --all-targets --features live-backends --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! cargo tree --locked -i openssl-sys >/dev/null 2>&1 && ! grep -qi 'nvidia' crates/orrery-core/src/docker.rs && ! grep -q 'connect_with_socket' crates/orrery-core/src/docker.rs && grep -q 'fn live_start_stop_existing_container' crates/orrery-core/tests/live_docker.rs && grep -q 'fn live_run_to_completion_echoes_stdin' crates/orrery-core/tests/live_docker.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^docker::tests::(create_body_maps_image_cmd_env_memory|create_body_binds_readonly_with_ro_suffix|create_body_sets_no_gpu_or_ports|secret_env_only_in_create_body): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 16: Prompt Builders, AgentDriver & Mock Driver

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. `format_mapped_tool_name` (config.rs:1098) already builds `server__tool`. `parse_mapped_tool_name` is its inverse.

```text
[STEP_ID]
STEP 16: llm.rs part 1 — AgentInvocation, StageSummary, prompt builders, parse_mapped_tool_name, AgentDriver trait, MockAgentDriver

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:956-980 (§9.7 first rust block + system/user prompt text bullets; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:431-440 (§5.9: AgentDriver signature)
  - crates/orrery-core/src/config.rs:1098 (format_mapped_tool_name)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No HTTP or container code (Steps 17-19). Prompts never read LiveStreamHub contents.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct BollardContainerBackend' crates/orrery-core/src/docker.rs && test ! -e crates/orrery-core/src/llm.rs && sed -n 956p $S | grep -q '^### 9.7 '

[MUTATION_SPEC]
1. lib.rs: `pub mod llm;` (alphabetical).
2. llm.rs, from the first §9.7 block: `AgentInvocation` (derive `Clone`), `StageSummary`, `SUBMIT_REPORT_TOOL`, `CLI_REPORT_PATH`, `build_system_prompt`, `build_user_prompt`, `build_orchestrator_prompt` (text exactly per the prompt bullets, spec lines 978-980), `parse_mapped_tool_name`, `AgentDriver` (§5.9 signature), `MockAgentDriver`.
3. Tests:
   - `user_prompt_contains_step_allocation_prior_and_notes`.
   - `user_prompt_omits_empty_sections`.
   - `user_prompt_never_contains_stream_text`: emit an event with text `"STREAM-SENTINEL-7f3a"` to a `LiveStreamHub`, then build every prompt kind for the same step. None contains the sentinel.
   - `system_prompt_chat_backends_mention_submit_report`.
   - `system_prompt_cli_mentions_report_path_and_schema`.
   - `orchestrator_prompt_lists_stages`.
   - `mapped_name_round_trip`: `("filesystem","read_file")` → `"filesystem__read_file"` → back.
   - `mapped_name_rejects_invalid`: `"nodelimiter"`, `"__tool"`, `"server__"` and a 65-char name.
   - `mock_driver_returns_scripted_reports_in_order` (`#[tokio::test]`).
   - `mock_driver_exhausted_is_agent_error` (`#[tokio::test]`).
   - `mock_driver_tracks_max_in_flight`: two concurrent `run_turn` calls with a 50 ms delay give `max_in_flight() == 2`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^pub mod llm;$' crates/orrery-core/src/lib.rs && ! grep -qE 'struct (HttpChatDriver|CliContainerDriver)' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::(user_prompt_contains_step_allocation_prior_and_notes|user_prompt_omits_empty_sections|user_prompt_never_contains_stream_text|system_prompt_chat_backends_mention_submit_report|system_prompt_cli_mentions_report_path_and_schema|orchestrator_prompt_lists_stages|mapped_name_round_trip|mapped_name_rejects_invalid|mock_driver_returns_scripted_reports_in_order|mock_driver_exhausted_is_agent_error|mock_driver_tracks_max_in_flight): test$')" -eq 11

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 17: HTTP Chat — Request Building & Stream Parsing

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. Pure code only. No network in this step.

```text
[STEP_ID]
STEP 17: llm.rs part 2 — endpoint_for, build_chat_request, SseParser, ToolCallAccumulator and their chunk types (pure)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:981-997 (§9.7 second rust block + endpoint_for, build_chat_request and SseParser bullets; binding. The turn-loop bullet on line 998 is Step 18)
  - crates/orrery-core/src/checkpoint.rs (report_json_schema)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No reqwest call, no HttpChatDriver.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct MockAgentDriver' crates/orrery-core/src/llm.rs && ! grep -q 'struct SseParser' crates/orrery-core/src/llm.rs && sed -n 981p $S | grep -q '^```rust'

[MUTATION_SPEC]
1. From the second §9.7 block, pure parts only: `endpoint_for`, `build_chat_request`, `ToolCallDelta`, `ChatChunk`, `SseParser`, `SseItem`, `AssembledToolCall`, `ToolCallAccumulator`.
2. Tests (inline fixture strings):
   - `endpoint_local_model_uses_chat_url`.
   - `endpoint_cloud_uses_url`.
   - `endpoint_cli_rejected`.
   - `endpoint_unknown_inference_rejected`.
   - `request_includes_tools_and_submit_report`: tool names are `server__tool`; the last tool is `submit_report` with `report_json_schema()` as its parameters; `stream: true`.
   - `sse_content_chunk`.
   - `sse_reasoning_content_and_reasoning_keys`: both spellings map to `reasoning`.
   - `sse_split_across_pushes`: one `data:` line split over two `push` calls yields one chunk.
   - `sse_done_marker`.
   - `sse_ignores_comments_and_blank_lines`: lines starting with `:`.
   - `sse_bad_json_is_json_error`.
   - `accumulator_joins_argument_fragments`: 3 deltas for index 0 give one call with the full arguments.
   - `accumulator_keeps_parallel_calls_ordered`: indices 1 and 0 come out ordered 0, 1.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'struct HttpChatDriver' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::(endpoint_local_model_uses_chat_url|endpoint_cloud_uses_url|endpoint_cli_rejected|endpoint_unknown_inference_rejected|request_includes_tools_and_submit_report|sse_content_chunk|sse_reasoning_content_and_reasoning_keys|sse_split_across_pushes|sse_done_marker|sse_ignores_comments_and_blank_lines|sse_bad_json_is_json_error|accumulator_joins_argument_fragments|accumulator_keeps_parallel_calls_ordered): test$')" -eq 13

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 18: HttpChatDriver Turn Loop

* **Recommended Command:** `/boost`

Scope note: written 2026-11-13; amended 2026-11-14 after Steps 9 and 17's reviews. No new crates, so `Cargo.lock` isn't in scope. The per-response handler is a private helper (a free choice under §9.0). Its only constraint is that the unit tests can drive it with fixture `SseItem`s and no network.
- **Line-buffered events.** `LiveStreamHub::emit` redacts each event on its own and writes the log file under a std `Mutex`. One event per token delta would let a secret split across two deltas past the redactor, and would do a file write per token on the async worker. So output and reasoning are buffered per kind and emitted one line at a time (spec line 998).
- **Generated tool-call ids.** llama.cpp can stream tool calls without an `id`, and Step 17's accumulator then yields `id: ""`. Give each such call a generated id, so the `tool` reply matches its call.
- Moving `emit`'s file IO off the async worker is a `stream_log.rs` change, out of scope here and left for a later refresh.

```text
[STEP_ID]
STEP 18: llm.rs part 3 — HttpChatDriver (new, with_max_tool_calls) and its AgentDriver turn loop; live_llm test

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/llm.rs
  - crates/orrery-core/tests/live_llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:981-998 (§9.7: HttpChatDriver block and the "Turn loop" bullet on line 998; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:621-644 (§8: ORRERY_LIVE_LLM_URL, ORRERY_LIVE_LLM_MODEL)
  - crates/orrery-core/src/mcp.rs (McpGatekeeper::execute_for_role), crates/orrery-core/src/stream_log.rs (LiveStreamHub)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. A secret exists only inside a SecretValue and is fetched right before the request that uses it. Bearer auth only for CloudApi.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct SseParser' crates/orrery-core/src/llm.rs && ! grep -q 'struct HttpChatDriver' crates/orrery-core/src/llm.rs && test ! -e crates/orrery-core/tests/live_llm.rs && sed -n 998p $S | grep -q '^- Turn loop' && sed -n 998p $S | grep -q 'orrery_call_'

[MUTATION_SPEC]
1. crates/orrery-core/Cargo.toml:
     [[test]]
     name = "live_llm"
     required-features = ["live-backends"]
2. llm.rs: `HttpChatDriver` (`new`, `with_max_tool_calls`; default 50) and `AgentDriver for HttpChatDriver` per the turn-loop bullet (spec line 998). Per-response handling is a private helper that takes fixture `SseItem`s, so the tests below need no network.
   - A private line buffer per event kind (`Output`, `Reasoning`): append each delta; emit every complete line without its `'\n'`; flush the remainder at end of response, and whenever the buffer passes 4096 bytes (cut at a char boundary). Empty lines are not emitted.
   - After `ToolCallAccumulator::finish`, a call with an empty `id` gets `format!("orrery_call_{n}")`, with `n` counting calls across the turn. The same id goes in the assistant message's `tool_calls` and in the `tool` reply's `tool_call_id`.
3. tests/live_llm.rs: `live_single_turn`. A `LocalModel`-style agent pointed at `ORRERY_LIVE_LLM_URL` with model `ORRERY_LIVE_LLM_MODEL` (a missing var is a `panic!` with a message), and an empty gatekeeper. `run_turn` returns `Ok` or `Error::Report` (the model didn't comply), never `Http`/`Agent`.
4. Unit tests (fixture-driven, no network):
   - `submit_report_ends_turn`.
   - `invalid_report_reprompted_once_then_error`: the first invalid report queues a `tool` message with the error; the second gives `Error::Report`.
   - `no_tool_call_reprompted_once_then_error`.
   - `disallowed_tool_returns_error_to_model_and_emits_event`: the `tool` message starts with `"error:"`; a `ToolCall` event containing `"denied"` is in `stream.recent(..)`; the mock transport has zero calls.
   - `allowed_tool_result_returned_to_model`.
   - `tool_call_cap_enforced`: `with_max_tool_calls(2)` and 3 calls give `Error::Agent`.
   - `bearer_only_for_cloud_api`: the private header builder returns `Some("Bearer …")` for `CloudApi` (secret from `InMemorySecretStore`) and `None` for `LocalModel`.
   - `cloud_missing_secret_is_keychain_error`.
   - `output_emitted_per_line`: content deltas `"hel"`, `"lo\nwor"`, `"ld"` then end of response give exactly two `Output` events, `"hello"` and `"world"`.
   - `secret_split_across_deltas_redacted`: register `SecretValue::new("sk-SPLITTEST-0123456789")` with the hub's redactor; deltas `"key sk-SPLIT"` and `"TEST-0123456789 end\n"`. `stream.recent(..)` contains `"[REDACTED]"` and no event text contains the secret.
   - `empty_tool_call_id_gets_generated_id`: a fixture tool call with no `id` gives an assistant message whose `tool_calls[0].id` is non-empty and equals the following `tool` message's `tool_call_id`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo clippy -p orrery-core --all-targets --features live-backends --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn live_single_turn' crates/orrery-core/tests/live_llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::(submit_report_ends_turn|invalid_report_reprompted_once_then_error|no_tool_call_reprompted_once_then_error|disallowed_tool_returns_error_to_model_and_emits_event|allowed_tool_result_returned_to_model|tool_call_cap_enforced|bearer_only_for_cloud_api|cloud_missing_secret_is_keychain_error|output_emitted_per_line|secret_split_across_deltas_redacted|empty_tool_call_id_gets_generated_id): test$')" -eq 11

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 19: CliContainerDriver

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13; amended 2026-11-14. `run_turn` also creates the empty `mask` dir that `mounts_for` binds over `/workspace/.orrery` (Step 14). The spec's `ContainerSpec` literal no longer lists `port`/`gpu`; those fields don't exist (§9.6).

```text
[STEP_ID]
STEP 19: llm.rs part 4 — CliContainerDriver (new) and its AgentDriver run_turn

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1000-1005 (§9.7 CliContainerDriver block + run_turn bullet; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:414-417 (§5.7.2 AgentCli guardrails and secrets)
  - crates/orrery-core/src/docker.rs (MockContainerBackend, MockRunScript, agent_io_dir, mounts_for)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Secrets reach the container only as secret env, never as plain env or in the prompt file.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct HttpChatDriver' crates/orrery-core/src/llm.rs && ! grep -q 'struct CliContainerDriver' crates/orrery-core/src/llm.rs && sed -n 1000p $S | grep -q '^```rust' && sed -n 1004p $S | grep -q 'dir/mask' && grep -q '"/workspace/.orrery"' crates/orrery-core/src/docker.rs

[MUTATION_SPEC]
1. `CliContainerDriver::new` and `AgentDriver for CliContainerDriver`, per the §9.7 `run_turn` bullet (spec line 1004). Create `dir/mask` (empty) only when `workspace_mount` isn't `None`.
2. Tests (`#[tokio::test]`; `MockContainerBackend` with a run script that writes `<host out mount>/report.toml`, found in `spec.mounts` by `container == "/orrery/out"`):
   - `valid_report_accepted`: also, `in/prompt.md` exists and the stdin length equals the prompt length.
   - `output_lines_streamed`: the script's output lines appear as `Output` events.
   - `missing_report_reprompted_then_error`: 2 `RunToCompletion` calls, then `Error::Report`.
   - `invalid_then_valid_report_accepted`: the first run writes bad TOML, the second a valid report, giving `Ok`. The second prompt contains `"Previous report was invalid"`.
   - `timeout_is_agent_error_and_removes_container`: `timeout_secs = 1` and a 2 s mock delay give `Error::Agent`, with a `Remove` call recorded.
   - `secret_env_injected_as_secret`: the recorded `secret_env == ["ANTHROPIC_API_KEY"]`, and `plain_env` doesn't include it.
   - `missing_secret_fails_before_run`: an empty secret store gives `Error::Keychain` and zero `RunToCompletion` calls.
   - `mask_dir_exists_and_empty_during_run`: `ReadWrite` agent; inside the run script, the host side of the `/workspace/.orrery` mount is an existing, empty dir.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub struct CliContainerDriver' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::(valid_report_accepted|output_lines_streamed|missing_report_reprompted_then_error|invalid_then_valid_report_accepted|timeout_is_agent_error_and_removes_container|secret_env_injected_as_secret|missing_secret_fails_before_run|mask_dir_exists_and_empty_during_run): test$')" -eq 8

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 20: Engine Types & Pure Rules

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. `run` is a stub in this step only, and Step 21 replaces it. The stub's error text is fixed so Step 21's `POST_GATE` can prove it's gone.

```text
[STEP_ID]
STEP 20: engine.rs part 1 — DriverSet, EngineContext, RunOptions, RunOutcome, EngineEvent, DispatchKind, StageTurnRecord, check_dispatch, agents_pass_rule, WorkflowEngine (new/subscribe/operator_sender, run stub)

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1006-1037 (§9.8 rust block + check_dispatch and agents_pass_rule bullets; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:441-492 (§5.10 flow, pass rule, modes)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No run logic beyond the stub.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct CliContainerDriver' crates/orrery-core/src/llm.rs && test ! -e crates/orrery-core/src/engine.rs && ! grep -q '^tokio-util' Cargo.toml && sed -n 1006p $S | grep -q '^### 9.8 '

[MUTATION_SPEC]
1. Root: `tokio-util = "0.7.20"`. Crate: `tokio-util.workspace = true`. Run `cargo fetch`.
2. lib.rs: `pub mod engine;` (alphabetical).
3. engine.rs, from §9.8: `DriverSet`, `EngineContext`, `RunOptions`, `RunOutcome`, `EngineEvent`, `DispatchKind`, `StageTurnRecord`, `check_dispatch`, `agents_pass_rule`, and `WorkflowEngine` with `new`, `subscribe` and `operator_sender`. `run` has the §9.8 signature and its body is exactly `Err(Error::Engine { step_number: 0, message: "not implemented until Step 21".into() })`.
   Inside `#[cfg(test)] mod tests`: `pub(super) fn test_context(dir: &Path, stages: &[(RoleKind, &[&str])]) -> EngineContext`. It builds roles, agents (all `LocalModel`), a 3-step plan, mocks and a TempDir `.orrery/`. Steps 21-25 reuse it.
4. Tests:
   - `dispatch_forward_from_start`: `None` with target 1 gives `Forward`; target 2 is an error.
   - `dispatch_forward_next`: last 1, target 2 gives `Forward`.
   - `dispatch_retry_to_earlier_implementer`: kinds `[O, I, V]`, last 2, target 1 gives `Retry`.
   - `dispatch_to_orchestrator_rejected`.
   - `dispatch_retry_to_validator_rejected`.
   - `dispatch_out_of_range_rejected`.
   - `pass_rule_all_validators_confirmed`.
   - `pass_rule_one_denied_fails`.
   - `pass_rule_missing_validator_report_fails`.
   - `pass_rule_implementer_after_validator_fails`.
   - `pass_rule_gate_failed_fails`.
   - `pass_rule_no_validator_stage_fails`.
   - `new_rejects_config_invalid_for_run`: a stage with zero agents gives `Err`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^tokio-util = "0.7.20"$' Cargo.toml && grep -q '^pub mod engine;$' crates/orrery-core/src/lib.rs && grep -q 'fn test_context' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(dispatch_forward_from_start|dispatch_forward_next|dispatch_retry_to_earlier_implementer|dispatch_to_orchestrator_rejected|dispatch_retry_to_validator_rejected|dispatch_out_of_range_rejected|pass_rule_all_validators_confirmed|pass_rule_one_denied_fails|pass_rule_missing_validator_report_fails|pass_rule_implementer_after_validator_fails|pass_rule_gate_failed_fails|pass_rule_no_validator_stage_fails|new_rejects_config_invalid_for_run): test$')" -eq 13

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 21: Engine Core Loop, Run & Loop Modes

* **Recommended Command:** `/boost`

Scope note: written 2026-11-13. `Agents` validation mode only. Gates, retries and the operator are Step 22. Agents in a stage run one at a time here. Concurrency is Step 24.
- Amended 2026-11-14 after Step 20's review:
  - Delete the placeholder `let _ = (&engine.ctx, &engine.operator_rx, &engine.current_lease);` in `WorkflowEngine::new`. This step uses those fields, so the line has no purpose left.
  - `test_context` hands back its mock driver only as `Arc<dyn AgentDriver>`. To script reports, build your own `Arc<MockAgentDriver>` and assign `ctx.drivers = DriverSet { chat, cli }` (the field is public).

```text
[STEP_ID]
STEP 21: engine.rs part 2 — WorkflowEngine::run core loop (orchestrator ↔ stage turns, StepPassed check, protocol violations, Run and Loop modes)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:443-471 (§5.10.1 flow per plan step, §5.10.2 pass rule)
  - ORRERY_TECHNICAL_SPECIFICATION.md:482-485 (§5.10.5 modes)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1006-1044 (§9.8; binding)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No gates, hooks, retries, operator waits, concurrency or cancel handling (Steps 22-25).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'not implemented until Step 21' crates/orrery-core/src/engine.rs && sed -n 443p $S | grep -q '^#### 5.10.1 '

[MUTATION_SPEC]
1. Replace the `run` stub. For each plan step:
   a. Load or create the checkpoint (`load_state` / `WorkflowCheckpoint::new`). Pick the first `Pending` step, or `start_step`. None gives `NoPendingSteps`.
   b. Mark it `InProgress` and emit `StepStatusChanged`.
   c. Round loop: `round += 1`, emit `RoundStarted`, save state. Orchestrator turn:
      - build the prompt with `build_orchestrator_prompt`, using this step's saved reports and the current notes;
      - pick the driver by backend through `DriverSet`;
      - stamp the report and `save_report` it, then emit a `ReportSaved` stream event.
   d. `Dispatch` → `check_dispatch` → stage turn:
      - `resources.begin_stage` (store the lease in `current_lease`);
      - run each allocated agent **one at a time** with `build_user_prompt`, calling `acquire_slot` per agent;
      - stamp and save each report, then `end_stage`;
      - record a `StageTurnRecord` and save state.
      An allocation whose `target_agent_id` isn't in the stage is a protocol violation.
   e. `StepPassed` → `agents_pass_rule(history, gate_ok = true)`. If it holds: `Passed`, `steps_passed_this_run += 1`, save, emit. If it fails: protocol violation.
   f. Protocol violation (bad dispatch, bad allocation, failed rule, driver `Error::Report`): add the note `"protocol violation: {msg}"` and redo the orchestrator turn. A second consecutive violation returns `Err(Error::Engine { .. })` (Step 22 changes this to awaiting the operator).
   g. Mode: `Run` stops after one `Passed` (`Completed { steps_passed: 1 }`). `Loop` continues until `cycles > 0 && steps_passed_this_run == cycles`, or until no step is `Pending`. `opts.mode`/`opts.cycles` override the project values when `Some`.
2. Tests (`test_context` + `MockAgentDriver`; stages `[Orchestrator, Implementer, Validator]`):
   - `run_mode_passes_one_step_and_stops`: step 2 is still `Pending`.
   - `loop_cycles_three_passes_three`: a 4-step plan.
   - `loop_cycles_zero_passes_all`.
   - `orchestrator_runs_between_every_stage_turn`: the stage indices of the invocations alternate `0, s, 0, s, …`.
   - `step_passed_while_validator_denied_is_violation`: the orchestrator says `StepPassed` after a `Denied`, and a note containing `"protocol violation"` reaches the next orchestrator prompt.
   - `dispatch_skipping_stage_is_violation`.
   - `checkpoint_saved_after_every_round`: `load_state` after the run shows `round` == the number of orchestrator turns.
   - `reports_stamped_with_step_hash_and_round`.
   - `stage_lease_closed_after_run`: a fresh `begin_stage` on the same `ResourceManager` succeeds.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'not implemented until Step 21' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(run_mode_passes_one_step_and_stops|loop_cycles_three_passes_three|loop_cycles_zero_passes_all|orchestrator_runs_between_every_stage_turn|step_passed_while_validator_denied_is_violation|dispatch_skipping_stage_is_violation|checkpoint_saved_after_every_round|reports_stamped_with_step_hash_and_round|stage_lease_closed_after_run): test$')" -eq 9

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 22: Engine Gates, Retries, Escalation & Operator

* **Recommended Command:** `/boost`

Scope note: written 2026-11-13.
- Amended 2026-11-14 after Step 21's review: delete the placeholder `let _ = &self.operator_rx;` at the top of `WorkflowEngine::run`. This step reads `operator_rx`, so the line has no purpose left.

```text
[STEP_ID]
STEP 22: engine.rs part 3 — MCP gates at pass-check time, GateAndOperator mode, retries, escalation, awaiting-operator handling and stored operator decisions

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1006-1044 (§9.8: gates, operator decisions, wait_for_operator, steps_passed_this_run bullets; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:443-471 (§5.10.1 retries, §5.10.2 pass rule)
  - crates/orrery-core/src/config.rs (effective_validation_mode)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The orchestrator can never override a validator denial.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'not implemented until Step 21' crates/orrery-core/src/engine.rs && cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -q '^engine::tests::run_mode_passes_one_step_and_stops: test$' && sed -n 1006p $S | grep -q '^### 9.8 '

[MUTATION_SPEC]
1. Gates per §9.8: role `"__orrery_gate"`, run at pass-check time, `GateResult` events. `gate_ok` now comes from the gate run; empty `gate_tools` means `true`.
2. `GateAndOperator` mode (`effective_validation_mode`): `StepPassed` → gate. Pass → awaiting operator. Fail → a note with the gate output, back to the orchestrator.
3. Retries (§5.10.1):
   - `DispatchKind::Retry` after a `Denied` report or a failed gate increments `retry_count`; `retry_count > max_step_retries` → awaiting operator.
   - `Escalate` → awaiting operator.
   - A second consecutive protocol violation → awaiting operator (this replaces Step 21's `Err`).
4. Awaiting operator, per §9.8:
   - set phase and status `AwaitingOperator`, set `awaiting_reason`, emit `AwaitingOperator`, save;
   - `wait_for_operator = true` awaits `operator_rx`; `false` returns `RunOutcome::AwaitingOperator`;
   - on entry to `run`, a stored `operator_decision` is applied and cleared;
   - decision effects are exactly as the "Operator decisions" bullet says.
5. Tests:
   - `deny_revise_confirm_passes`: this sequence ends `Passed` with `retry_count == 1`:
     - V `Denied`;
     - O dispatches to stage 1 (retry 1);
     - I `Complete`;
     - V `Confirmed`;
     - O `StepPassed`.
   - `retries_exhausted_awaits_operator`: `max_step_retries = 1` and two denials give `AwaitingOperator`, saved in the checkpoint with that status.
   - `escalate_awaits_operator_headless`: `wait_for_operator = false` gives `RunOutcome::AwaitingOperator`.
   - `stored_approve_resumes_after_escalation`: set `operator_decision = Approve` in the checkpoint and run again. An orchestrator turn runs and `retry_count == 0`.
   - `gate_failure_blocks_pass`: `MockMcpTransport::with_failing_tool`. `StepPassed` doesn't pass, and the next orchestrator prompt has a gate note.
   - `gate_and_operator_approve_passes`: 2-stage workflow `[O, I]`, `wait_for_operator = true`. Sending `Approve` on `operator_sender()` gives `Passed`.
   - `gate_and_operator_reject_feeds_feedback`: `Reject { feedback: "fix the README" }`. The next orchestrator prompt contains it and `retry_count == 1`.
   - `protocol_violation_twice_awaits_operator`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '__orrery_gate' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(deny_revise_confirm_passes|retries_exhausted_awaits_operator|escalate_awaits_operator_headless|stored_approve_resumes_after_escalation|gate_failure_blocks_pass|gate_and_operator_approve_passes|gate_and_operator_reject_feeds_feedback|protocol_violation_twice_awaits_operator): test$')" -eq 8

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 23: Engine Lifecycle Hooks

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. Step 25 calls `on_halt` on cancel. This step only provides it.

```text
[STEP_ID]
STEP 23: engine.rs part 4 — lifecycle hooks (step_start, step_retry, step_pass, halt) with Halt/Warn failure handling and redacted, truncated HookResult

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:477-481 (§5.10.4 hooks and the args object)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1006-1044 (§9.8 hooks bullet; binding)
  - crates/orrery-core/src/mcp.rs (McpGatekeeper::is_tool_allowed)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The hook role may call only the configured hook tools.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '__orrery_gate' crates/orrery-core/src/engine.rs && ! grep -q '__orrery_hooks' crates/orrery-core/src/engine.rs && sed -n 477p $S | grep -q '^#### 5.10.4 '

[MUTATION_SPEC]
1. Hooks per §5.10.4 and §9.8:
   - `on_step_start` runs before the first round of a step;
   - `on_step_retry` runs before each retry dispatch;
   - `on_step_pass` runs after `Passed`;
   - `on_halt` runs on entering `AwaitingOperator`, and on cancel (Step 25 calls it).
   Each hook runs as role `"__orrery_hooks"` with the args object from §5.10.4, and the phase is `Hook` while it runs.
2. Store a `HookResult`: output redacted through `stream.redactor()`, then truncated to 4096 bytes at a char boundary.
3. On failure: `Halt` → awaiting operator with reason `"hook {event} failed"`. `Warn` → a `SystemNotice` event, then continue.
4. Tests:
   - `hook_args_contain_orrery_object`: the mock call args have all 6 keys and `event == "step_start"`.
   - `step_retry_hook_runs_before_each_retry`: two retries give two `on_step_retry` calls, each before the retried stage's invocation.
   - `step_pass_hook_runs_after_pass`.
   - `halt_hook_failure_awaits_operator`.
   - `warn_hook_failure_continues_with_notice`.
   - `hook_role_can_call_only_hook_tools`: a hook configured as `git:commit`, while the gatekeeper also has `git:push`. Build the hook role and assert `McpGatekeeper::is_tool_allowed(&role, "git", "push") == false`.
   - `hook_output_redacted_and_truncated`: mock result text with a registered secret and 5,000 chars gives stored output with `[REDACTED]` and ≤ 4096 bytes.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '__orrery_hooks' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(hook_args_contain_orrery_object|step_retry_hook_runs_before_each_retry|step_pass_hook_runs_after_pass|halt_hook_failure_awaits_operator|warn_hook_failure_continues_with_notice|hook_role_can_call_only_hook_tools|hook_output_redacted_and_truncated): test$')" -eq 7

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 24: Engine Stage Concurrency & Validator Broadcast

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. `futures-util` is already a dependency (Step 15). Agents from different stages are never in flight at the same time (`Orrery_Initial.md` Decisions → Concurrency).
- Amended 2026-11-14 after Step 21's review: `run_stage_turn` awaits `acquire_slot()` while holding the `current_lease` mutex. Once agents run in parallel, every permit request would queue behind that lock. Take what the agents need out of the lease (or keep the lease in a local and store it in `current_lease` only for interrupt handling) so no `.await` on a permit happens under the mutex.

```text
[STEP_ID]
STEP 24: engine.rs part 5 — concurrent agents within a stage (lease-bounded join_all), per-agent write scopes, validator broadcast

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:472-476 (§5.10.3 concurrency within a stage)
  - ORRERY_TECHNICAL_SPECIFICATION.md:910-921 (§9.6 effective_concurrency bullet)
  - crates/orrery-core/src/config.rs (RoleConfig::is_writer), crates/orrery-core/src/mcp.rs (WriteScope::new, WriteScope::anywhere)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No manifest change. A stage turn completes (end_stage) before the next orchestrator turn starts.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '__orrery_hooks' crates/orrery-core/src/engine.rs && ! grep -q 'join_all' crates/orrery-core/src/engine.rs && grep -q '^futures-util.workspace = true$' crates/orrery-core/Cargo.toml && sed -n 472p $S | grep -q '^#### 5.10.3 '

[MUTATION_SPEC]
1. A stage turn runs its agents concurrently: one future per agent, each doing `acquire_slot().await` then `run_turn`, joined with `futures_util::future::join_all`. The lease sets the concurrency (`effective_concurrency`). `writer` = `RoleConfig::is_writer(&servers, &stage_agents)`.
2. Each agent's write scope is `WriteScope::new(allocation.write_scope)`, or `WriteScope::anywhere()` when empty.
3. Validator broadcast (§5.10.3): in a `Validator` stage, every agent in the stage runs. An agent with its own allocation uses it; the others get the first allocation's instructions. `StageTurnRecord.expected_agents` = all the stage's agents.
4. Tests:
   - `non_writer_stage_runs_in_parallel`: 2 implementers, `max_concurrent_agents = 2` and a 50 ms mock delay give `max_in_flight() == 2`.
   - `writer_stage_serialized_without_scopes`: `max_in_flight() == 1`.
   - `writer_stage_parallel_with_disjoint_scopes`: `2`.
   - `writer_stage_serialized_with_overlapping_scopes`: `src` and `src/lib.rs` give `1`.
   - `validator_broadcast_runs_every_validator`: 2 validators and 1 allocation. Both are invoked with the same instructions.
   - `pass_requires_every_broadcast_validator`: one of two validators `Denied` means the step doesn't pass.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'join_all' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(non_writer_stage_runs_in_parallel|writer_stage_serialized_without_scopes|writer_stage_parallel_with_disjoint_scopes|writer_stage_serialized_with_overlapping_scopes|validator_broadcast_runs_every_validator|pass_requires_every_broadcast_validator): test$')" -eq 6

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 25: Engine Interrupt, Resume & Plan Reconcile

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13.
- Amended 2026-11-14 after Steps 8 and 21's reviews:
  - **Resume an in-progress step.** Step 21's `pick_next_step_index` takes the first `Pending` step. A step left `InProgress` (or `AwaitingOperator`) by an interrupted run is skipped and stays that way forever. Resume must continue that step first.
  - **`changed_steps` is 0-based.** `ReconcileOutcome::Updated.changed_steps` holds plan indices, not step numbers. Convert with `+ 1` (or look up `plan.steps[i].number`) wherever a step number is shown or compared.
  - **Removing trailing steps.** When the plan shrinks, `reconcile` clamps `current_step_index` to `new_len - 1`, which can point at a `Passed` step. Resume must not continue a `Passed` step; fall through to the next `Pending` one.
- Amended 2026-11-15 after Step 24's review:
  - **Drop the stage turn before ending its lease.** `current_lease` holds an `Arc<StageLease>`, and a running `run_stage_turn` holds its own clone. Its end-of-turn guard returns `Error::Engine` ("stage lease still shared") when `Arc::try_unwrap` fails. So the cancel path must let the stage-turn future (and every clone it holds) drop first, then take `current_lease` and `end_stage` it. Race the whole `run_stage_turn(..)` call in `run` with `cancel.cancelled()`, not the `join_all` inside it. Otherwise Ctrl+C mid-stage returns that error instead of `Interrupted`.
  - A fresh `begin_stage` succeeding after a cancel does not prove `end_stage` ran: `StageLease`'s `Drop` also clears the open flag. The new test below checks the recorded `Remove` call instead.

```text
[STEP_ID]
STEP 25: engine.rs part 6 — cancel (lease closed, checkpoint saved, on_halt), resume of an interrupted round, plan reconcile on start, start_step

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:486-492 (§5.10.6 interrupt and resume)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1006-1044 (§9.8 Cancel bullet; binding)
  - crates/orrery-core/src/checkpoint.rs (reconcile, delete_reports)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Cancel never leaves a stage lease open.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'join_all' crates/orrery-core/src/engine.rs && ! grep -q 'cancelled()' crates/orrery-core/src/engine.rs && sed -n 486p $S | grep -q '^#### 5.10.6 '

[MUTATION_SPEC]
1. Cancel, per the §9.8 "Cancel" bullet: race every await in `run` with `cancel.cancelled()` (`tokio::select!`). On cancel:
   - end the stored lease;
   - save the checkpoint (`InProgress`, phase `OrchestratorTurn`, same `round`);
   - run `on_halt`;
   - return `RunOutcome::Interrupted`.
2. Resume: a step found `InProgress` at start → `delete_reports(step, round)`, then restart that round from its orchestrator turn. Don't increment `round` for it.
3. On start, reconcile an existing checkpoint against the plan (`reconcile`). An `Err` is returned before any agent runs.
4. `start_step = Some(n)`: step `n` must be `Pending` (otherwise `Error::Engine { step_number: n, .. }`), and it becomes the current step.
5. Tests:
   - `cancel_mid_stage_saves_checkpoint_and_closes_lease`: a 500 ms mock delay, cancelled after 50 ms, gives `Interrupted`. The checkpoint step is `InProgress`, and a new `begin_stage` succeeds.
   - `cancel_runs_halt_hook`.
   - `resume_restarts_interrupted_round_orchestrator`: after the cancel above, `run` again. The first invocation is the orchestrator with the same `round`, and that round's stale reports are gone.
   - `edited_passed_step_blocks_start`: pass step 1, edit its body, then `run` a new engine. It gives `Err(Error::Engine { step_number: 1, .. })` with zero driver invocations.
   - `appended_step_accepted_on_start`.
   - `start_step_must_be_pending`.
   - `cancel_mid_cli_stage_removes_container`: make the stage-1 agent `AgentCli` (`ctx.agents` edit), and replace `ctx.resources` with a `ResourceManager` built on an `Arc<MockContainerBackend>` the test keeps. The CLI driver is a `MockAgentDriver` with a 500 ms delay; cancel after 50 ms. Gives `Interrupted`, and the backend's `calls()` contain `MockCall::Remove(cli_container_name(&run_id, agent_id))`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'cancelled()' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(cancel_mid_stage_saves_checkpoint_and_closes_lease|cancel_runs_halt_hook|resume_restarts_interrupted_round_orchestrator|edited_passed_step_blocks_start|appended_step_accepted_on_start|start_step_must_be_pending|cancel_mid_cli_stage_removes_container): test$')" -eq 7

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 26: Engine Assembly (`Backends`, `build_engine`)

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13; amended 2026-11-14. `Backends::real` is never called in tests (it touches the keychain and Docker). Tests use mocks.
- The amendment adds stdio command resolution to `mcp.rs` (spec line 842), because `Backends::real` is where `RmcpConnector` gets the workspace root and `PATH`. `RmcpConnector` resolves the command before spawning, skips relative `PATH` entries (so a `.` in `PATH` can't pick a workspace binary), refuses binaries inside the agent-writable workspace, and starts the child with `cwd` = the workspace root.
- MCP child stderr is still inherited. Piping it into the live stream is a later refresh.

```text
[STEP_ID]
STEP 26: engine.rs part 7 — Backends (+ Backends::real) and build_engine wiring config, plan, redactor, stream hub, gatekeeper, resources and checkpoints; mcp.rs — resolve_stdio_command, RmcpTransport::connect_in, RmcpConnector { project_root, search_path }

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
  - crates/orrery-core/src/mcp.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1006-1044 (§9.8 Backends, build_engine; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:836-842 (§9.5 RmcpTransport::connect_in, RmcpConnector fields, resolve_stdio_command; binding)
  - crates/orrery-core/src/config.rs (ConfigStore::load_*, resolve_safe_path, load_role_rules)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Tests never call Backends::real. `RmcpTransport::connect`'s signature and behavior stay as they are (live_mcp.rs still calls it). No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'cancelled()' crates/orrery-core/src/engine.rs && ! grep -q 'pub struct Backends' crates/orrery-core/src/engine.rs && ! grep -q 'fn resolve_stdio_command' crates/orrery-core/src/mcp.rs && sed -n 1006p $S | grep -q '^### 9.8 ' && sed -n 842p $S | grep -q 'resolve_stdio_command'

[MUTATION_SPEC]
1. `Backends` and `Backends::real` (§9.8). `real` takes `project_root`, builds a `ConfigStore` itself (the inference list comes from `ConfigStore::load_inference`), and builds:
   - `OsKeyringStore::new()?`;
   - `BollardContainerBackend::connect()?`;
   - `DockerInferenceControl::new(containers.clone(), Arc::new(DockerComposeCli))`;
   - `RmcpConnector { secrets, project_root, search_path: std::env::var_os("PATH") }`;
   - `DriverSet { chat: HttpChatDriver::new(..), cli: CliContainerDriver::new(..) }`.
2. `build_engine(store, backends)`, in this order:
   a. Load the project, roles (+ `load_role_rules` for each), agents, MCP servers and inference.
   b. `ImplementationPlan::from_file(resolve_safe_path(plan_path), step_marker)`.
   c. A `SecretRedactor` with every secret the run will use registered: each agent keychain pair, and each HTTP MCP pair that `secrets.get` returns `Ok` for.
   d. `LiveStreamHub::new(<.orrery>/logs, Default, redactor)`.
   e. A gatekeeper with every server `connector.connect`ed and `refresh_catalog` called.
   f. `ResourceManager::new(..)` and `CheckpointManager::new(<.orrery>/checkpoints)`.
   g. `WorkflowEngine::new(ctx)`.
3. mcp.rs (spec lines 836-842):
   - `pub fn resolve_stdio_command(..)` exactly as specified. The exec-bit check is `#[cfg(unix)]` (`std::os::unix::fs::PermissionsExt`, `mode() & 0o111 != 0`); elsewhere a regular file is enough.
   - `RmcpTransport::connect_in(server, secrets, workdir)`: today's `connect` body plus `.current_dir(workdir)` on the stdio `Command`. `connect` becomes a one-line call to `connect_in(.., Path::new("."))`.
   - `RmcpConnector` gets `project_root` and `search_path`. For `Stdio`, its `connect` clones the server, swaps in `command` = `resolve_stdio_command(..)` (a non-UTF-8 result → `Error::Validation`), then calls `connect_in(&clone, .., &self.project_root)`. `StreamableHttp` is unchanged. Update the existing `RmcpConnector { secrets }` test literal.
4. Tests (a TempDir project from `ConfigStore::init_project`, a 2-step plan file, `MockMcpConnector`, mocks for the rest):
   - `build_engine_from_initialized_project`: after assigning one agent per stage, `build_engine` succeeds, and `run` with scripted mocks passes step 1.
   - `build_engine_registers_secrets_with_redactor`: a `CloudApi` agent's secret emitted in a stream event is stored as `[REDACTED]`.
   - `build_engine_missing_plan_is_io_error`.
   - `build_engine_unknown_mcp_server_errors`: a role allows a server the connector doesn't know, giving `Err`.
   mcp::tests (every path built from a TempDir; search paths built with `std::env::join_paths`):
   - `resolve_stdio_bare_name_on_path`: an executable `<tmp>/bin/fake-mcp`; search path `[<tmp>/bin]` returns its canonical path.
   - `resolve_stdio_only_relative_entries_not_found`: search path `["bin", ""]` gives `Error::Validation` with `field == "transport.command"`.
   - `resolve_stdio_rejects_workspace_binary`: an executable `<root>/bin/fake-mcp` with search path `[<root>/bin]` gives `Error::Security`; one at `<root>/.orrery/bin/fake-mcp` is `Ok`.
   - `resolve_stdio_absolute_requires_executable` (`#[cfg(unix)]`): an absolute non-executable file gives `Error::Validation`; after `chmod 0o755` it's `Ok`.
   - `resolve_stdio_relative_with_separator_rejected`: `"bin/fake-mcp"` gives `Error::Validation`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub struct Backends' crates/orrery-core/src/engine.rs && grep -q 'pub async fn build_engine\|pub fn build_engine' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(build_engine_from_initialized_project|build_engine_registers_secrets_with_redactor|build_engine_missing_plan_is_io_error|build_engine_unknown_mcp_server_errors): test$')" -eq 4 && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^mcp::tests::(resolve_stdio_bare_name_on_path|resolve_stdio_only_relative_entries_not_found|resolve_stdio_rejects_workspace_binary|resolve_stdio_absolute_requires_executable|resolve_stdio_relative_with_separator_rejected): test$')" -eq 5

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase B — `orrery-tui` (Steps 27–32)

### STEP 27: TUI Crate, Theme & Banner

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. **Changed from the 2026-11-12 block:** `tokio-util` is added to the TUI crate's dependencies here. Step 32's `EngineController` holds a `CancellationToken`, and Step 32 can't edit this manifest.

```text
[STEP_ID]
STEP 27: orrery-tui crate (workspace member, manifest) + theme.rs (palette, BANNER, COMPACT_HEADER, banner_line, block styles)

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-tui/Cargo.toml
  - crates/orrery-tui/src/lib.rs
  - crates/orrery-tui/src/theme.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:521-558 (§6.3 palette table, full banner block, compact header block; binding)
  - crates/orrery-core/Cargo.toml (workspace package fields to mirror)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. lib.rs has `pub mod theme;` only. No rendering code.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct Backends' crates/orrery-core/src/engine.rs && test ! -e crates/orrery-tui && ! grep -q '^ratatui' Cargo.toml && sed -n 521p $S | grep -q '^### 6.3 ' && sed -n 537p $S | grep -q '^```text'

[MUTATION_SPEC]
1. Root Cargo.toml: add `"crates/orrery-tui"` to `members`. `[workspace.dependencies]`: `ratatui = "0.30.2"`, `crossterm = { version = "0.29.0", features = ["event-stream"] }`, `orrery-core = { path = "crates/orrery-core" }`.
2. crates/orrery-tui/Cargo.toml:
   - `name = "orrery-tui"`, with the workspace package fields as in orrery-core;
   - `[dependencies]`: `orrery-core`, `ratatui`, `crossterm`, `tokio`, `tokio-util`, `futures-util` (all `.workspace = true`);
   - `[dev-dependencies]`: `tempfile.workspace = true`;
   - `[lints] workspace = true`.
   Run `cargo fetch`.
3. lib.rs: `pub mod theme;` only.
4. theme.rs per §6.3:
   - the 7 colour constants as `ratatui::style::Color::Rgb(..)` from the table;
   - `BANNER: [&str; 9]`, copied byte for byte from the spec's full-banner text block as raw strings (`r"..."`);
   - `COMPACT_HEADER` from the compact block;
   - `banner_line(row)`;
   - `base_block`, `focused_block`, `alert_block`, `muted`, `highlight`.
5. Tests (theme::tests):
   - `palette_rgb_values`: each constant equals its §6.3 RGB.
   - `banner_shape`: 9 rows, ASCII only, each ≤ 72 chars.
   - `banner_matches_spec_block`: read `include_str!("../../../ORRERY_TECHNICAL_SPECIFICATION.md")` and find the line starting `Full banner (9 rows`. Then find the next line that is exactly three backticks followed by `text`. The 9 lines after it equal `BANNER` exactly.
   - `banner_letter_cell_is_primary`: row 3, column 15 (`_`, 1-based) is `AMBER_PRIMARY`.
   - `banner_planet_cell_is_bright`: row 5, column 3 (`@`) is `AMBER_BRIGHT`.
   - `banner_orbit_cell_is_dim`: row 2, column 13 (`~`, inside the letter columns but on an orbit row) is `AMBER_DIM`.
   - `banner_star_rows_are_dark`: in rows 1 and 9, every span is `AMBER_DARK`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '"crates/orrery-tui"' Cargo.toml && grep -q '^tokio-util.workspace = true$' crates/orrery-tui/Cargo.toml && test "$(grep -c '^pub mod' crates/orrery-tui/src/lib.rs)" -eq 1 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^theme::tests::(palette_rgb_values|banner_shape|banner_matches_spec_block|banner_letter_cell_is_primary|banner_planet_cell_is_bright|banner_orbit_cell_is_dim|banner_star_rows_are_dark): test$')" -eq 7

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 28: TUI Layout & Hit Testing

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13.

```text
[STEP_ID]
STEP 28: layout.rs — UiLayoutRegions::compute, menu item rects, stage canvas columns and slots, hit testing (no rendering)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/lib.rs
  - crates/orrery-tui/src/layout.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1045-1064 (§9.9 layout block + too_small, menu items, canvas bullets; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:495-511 (§6.1 vertical split: Length/Fill; main_workspace Percentage(25) / Fill(1))
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No widget rendering.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && test -f crates/orrery-tui/src/theme.rs && test ! -e crates/orrery-tui/src/layout.rs && sed -n 1045p $S | grep -q '^### 9.9 ' && sed -n 495p $S | grep -q '^### 6.1 '

[MUTATION_SPEC]
1. lib.rs: `pub mod layout;`.
2. layout.rs: the §9.9 layout block and its bullets, plus §6.1.
3. Tests (layout::tests):
   - `too_small_below_80x24`: 79×24 and 80×23 give `too_small` and empty item lists.
   - `rows_cover_height_80x24`: header 3, top 3, main 9, live 6, footer 3.
   - `rows_cover_height_at_120x40_and_200x60`: the five heights sum to the area height, and the header is 11.
   - `header_switches_at_40`: height 39 gives 3; height 40 gives 11.
   - `regions_do_not_overlap`: at 80×24, 120×40 and 200×60, the five vertical rects are pairwise disjoint, and the steps panel and canvas are disjoint.
   - `fifteen_stages_scroll_horizontally`: at 80×24 with 15 stages, visible columns × 18 ≤ the canvas inner width, and the first column index == `stage_scroll`.
   - `slots_scroll_vertically`: at 80×24, the column slot count < 15, and the first slot index == `slot_scroll`.
   - `hit_test_corners`: for every rect in `top_items`, in `footer_items`, each column header and each slot, all four corner cells return that region.
   - `hit_test_outside_is_none`: a border cell returns `None`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^pub mod layout;$' crates/orrery-tui/src/lib.rs && ! grep -q 'Frame' crates/orrery-tui/src/layout.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^layout::tests::(too_small_below_80x24|rows_cover_height_80x24|rows_cover_height_at_120x40_and_200x60|header_switches_at_40|regions_do_not_overlap|fifteen_stages_scroll_horizontally|slots_scroll_vertically|hit_test_corners|hit_test_outside_is_none): test$')" -eq 9

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 29: TUI App State & Keyboard Input

* **Recommended Command:** `/boost`

Scope note: written 2026-11-13. `handle_mouse_event` returns `Vec::new()` in this step only (Step 30 fills it in). `other_modifier_chords_do_nothing` compares the `App` against a clone. If §9.9 doesn't derive `Clone, PartialEq` on `App`, add them (a free choice under §9.0).

```text
[STEP_ID]
STEP 29: app.rs — App, Focus, modals, AppAction, handle_key_event (key table rows 1-11), apply_engine_event, push_stream_event, unlocked_slots, approve_visible

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/lib.rs
  - crates/orrery-tui/src/app.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1065-1103 (§9.9 app block + key table rows 1-11 + config-edit rule; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:559-573 (§6.4 input)
  - crates/orrery-core/src/config.rs (ProjectConfig::set_stage_count, set_stage_role, assign_agent, remove_agent, clear_stage)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No modifier chord other than Ctrl+C produces an action. Config edits go through the ProjectConfig methods only.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && test -f crates/orrery-tui/src/layout.rs && test ! -e crates/orrery-tui/src/app.rs && sed -n 1091p $S | grep -q '^Key table'

[MUTATION_SPEC]
1. lib.rs: `pub mod app;`.
2. app.rs, the §9.9 app block:
   - types, `App::new`;
   - `handle_key_event`, applying key table rows 1-11 in order;
   - `apply_engine_event`, `push_stream_event`, `unlocked_slots`, `approve_visible`;
   - `handle_mouse_event` returns `Vec::new()` (the allowed stub).
3. Tests (app::tests; `key(code)` and `ctrl(c)` helpers):
   - `ctrl_c_interrupts_only_when_running`.
   - `other_modifier_chords_do_nothing`: `Ctrl+Q`, `Ctrl+S`, `Alt+X` and `Ctrl+Tab` give no actions, and `App` is unchanged (compared against a clone).
   - `tab_and_backtab_cycle_focus`.
   - `q_quits_when_idle_confirms_when_running`.
   - `quit_confirm_enter_interrupts_and_quits`.
   - `question_mark_opens_help_esc_closes`.
   - `m_toggles_mouse_capture`.
   - `text_entry_keeps_q_and_m_as_text`: in the Ingest modal, typing `q`, `m` and `?` appends them.
   - `ingest_enter_emits_path`.
   - `mode_toggle_emits_set_mode`.
   - `cycles_plus_minus_and_dimmed_in_run`.
   - `stage_count_clamps_2_to_15`.
   - `role_selection_unlocks_first_slot`.
   - `orchestrator_has_one_slot`.
   - `other_roles_unlock_up_to_15`.
   - `delete_unassigns_agent`.
   - `invalid_edit_sets_status_message_no_action`: for example, setting the orchestrator role on stage 2.
   - `live_stream_scroll_and_end_follows`.
   - `approve_hidden_unless_gate_and_operator`.
   - `engine_events_update_status`: an `AwaitingOperator` event gives `status == AwaitingOperator`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^pub mod app;$' crates/orrery-tui/src/lib.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^app::tests::(ctrl_c_interrupts_only_when_running|other_modifier_chords_do_nothing|tab_and_backtab_cycle_focus|q_quits_when_idle_confirms_when_running|quit_confirm_enter_interrupts_and_quits|question_mark_opens_help_esc_closes|m_toggles_mouse_capture|text_entry_keeps_q_and_m_as_text|ingest_enter_emits_path|mode_toggle_emits_set_mode|cycles_plus_minus_and_dimmed_in_run|stage_count_clamps_2_to_15|role_selection_unlocks_first_slot|orchestrator_has_one_slot|other_roles_unlock_up_to_15|delete_unassigns_agent|invalid_edit_sets_status_message_no_action|live_stream_scroll_and_end_follows|approve_hidden_unless_gate_and_operator|engine_events_update_status): test$')" -eq 20

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 30: TUI Mouse Input

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13.
- Amended 2026-11-15 after Step 29's review:
  - **Make clicks on the Stages and Cycles controls work.** A click acts as `Enter`, but Step 29 gives `Enter` no meaning on `CyclesControl`, `StagesMinus` or `StagesPlus` (only the `+`/`-` keys work there). Make `Enter`/`Space` on `StagesMinus` act as `-` and on `StagesPlus` as `+` (same clamping and no-action-if-unchanged rule). Leave `Enter` on `CyclesControl` as nothing; it keeps the `+`/`-` keys.
  - **Keep the selection visible.** `App` has no layout, so Step 29 assumes 3 visible stage columns on `Right` and never moves `slot_scroll` on `Down`. Add `pub fn keep_selection_visible(&mut self, regions: &UiLayoutRegions)`: from `regions.stage_columns` (visible count and the visible slot indices), adjust `stage_scroll` so `stage_selected` is in a visible column, and `slot_scroll` so `slot_selected` (when > 0) is a visible slot. Remove the hardcoded `stage_scroll + 3` from `handle_stage_canvas_key`. Step 32's bridge calls the new method after every `compute`.
  - In `apply_selector_choice`, drop the `.or_else(..slot - 1..)` fallback when removing an agent; "(remove)" is only offered on an occupied slot.
  - Tests: `click_stage_plus_minus_changes_count` and `keep_selection_visible_scrolls_slots_and_stages`.

```text
[STEP_ID]
STEP 30: app.rs — handle_mouse_event (click acts as Enter on the hit region; wheel scrolls; ignored when mouse capture is off)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1104 (§9.9 "Mouse" line; binding)
  - crates/orrery-tui/src/layout.rs (UiLayoutRegions::compute, region_at)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Approve/Reject clicks do nothing unless approve_visible().

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'fn handle_mouse_event' crates/orrery-tui/src/app.rs && sed -n 1104p $S | grep -q '^Mouse:'

[MUTATION_SPEC]
1. Replace the `handle_mouse_event` stub per the §9.9 "Mouse" line:
   - ignored when `!mouse_capture`;
   - left-down → `region_at` → set focus, with the same effect as `Enter` on that item;
   - wheel over `StepsList`, `LiveStream` or a stage column → `Up`/`Down` there.
2. Tests (app::tests; layout from `UiLayoutRegions::compute` at 120×40):
   - `click_run_emits_run`.
   - `click_ingest_opens_modal`.
   - `click_stage_header_opens_role_selector`.
   - `click_locked_slot_does_nothing`.
   - `wheel_scrolls_live_stream`.
   - `mouse_ignored_when_capture_off`.
   - `click_hidden_approve_does_nothing`.
   - `click_stage_plus_minus_changes_count`: with 3 stages, clicking `StagesPlus` gives `[SetStageCount(4)]`, then clicking `StagesMinus` gives `[SetStageCount(3)]`.
   - `keep_selection_visible_scrolls_slots_and_stages`: at 80×24, a stage with 8 agents and `slot_selected = 8` gives a `slot_scroll` that makes slot index 7 visible; at 200×60 with 10 stages and `stage_selected = 5` from `stage_scroll = 0`, `stage_scroll` stays 0 (all fit).
3. The scope-note items above (Enter on Stages ±, `keep_selection_visible`, the removed fallback).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^app::tests::(click_run_emits_run|click_ingest_opens_modal|click_stage_header_opens_role_selector|click_locked_slot_does_nothing|wheel_scrolls_live_stream|mouse_ignored_when_capture_off|click_hidden_approve_does_nothing|click_stage_plus_minus_changes_count|keep_selection_visible_scrolls_slots_and_stages): test$')" -eq 9

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 31: TUI Widgets & Rendering

* **Recommended Command:** `/boost`

Scope note: written 2026-11-13.

```text
[STEP_ID]
STEP 31: widgets.rs — render(frame, app, regions): every §6.2 widget and modal inside its region, theme styles only

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/lib.rs
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1106-1108 (§9.9 render signature; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:512-520 (§6.2 widgets, badges, labels)
  - crates/orrery-tui/src/theme.rs (the only source of styles)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No colour literal outside theme.rs. Every cell background is BG_BLACK, or PANEL_BG inside modals.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -q '^app::tests::click_run_emits_run: test$' && test ! -e crates/orrery-tui/src/widgets.rs && sed -n 512p $S | grep -q '^### 6.2 '

[MUTATION_SPEC]
1. lib.rs: `pub mod widgets;`.
2. widgets.rs: `render(frame, app, regions)`:
   - draws every widget and modal of §6.2, each strictly inside its `UiLayoutRegions` rect, using styles from theme.rs only;
   - `too_small` → only the centered notice `"Terminal too small (need 80×24)"`;
   - modals are centered at 60% × 50% of the area (min 40×8) and cleared with `ratatui::widgets::Clear` first.
3. Tests (widgets::tests; `ratatui::backend::TestBackend` + `Terminal::draw`):
   - `banner_at_80x40_compact_at_80x24`: the buffer contains banner row 3 at height 40, and the `COMPACT_HEADER` text at height 24.
   - `too_small_notice_at_79x24`.
   - `status_badges`: each `RunStatus` renders its §6.2 label.
   - `top_menu_labels`: `[Ingest]`, `[Mode: RUN]`, `[Stages:`.
   - `steps_panel_badges`: `[ ]`, `[>]`, `[✓]`, `[?]`, `[!]`.
   - `slot_backend_tags`: `LM`, `CLI`, `API`.
   - `locked_slots_use_amber_dark`: the fg of a locked slot cell == `AMBER_DARK`.
   - `denial_text_uses_amber_alert`.
   - `approve_reject_only_when_awaiting_gate_and_operator`.
   - `every_cell_has_black_or_panel_background`: scan the whole buffer.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^pub mod widgets;$' crates/orrery-tui/src/lib.rs && ! grep -q 'Color::Rgb' crates/orrery-tui/src/widgets.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^widgets::tests::(banner_at_80x40_compact_at_80x24|too_small_notice_at_79x24|status_badges|top_menu_labels|steps_panel_badges|slot_backend_tags|locked_slots_use_amber_dark|denial_text_uses_amber_alert|approve_reject_only_when_awaiting_gate_and_operator|every_cell_has_black_or_panel_background): test$')" -eq 10

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 32: TUI ↔ Engine Bridge & `run_tui`

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. `tokio-util` is in the TUI manifest since Step 27, for `CancellationToken`.
- Amended 2026-11-15 after Step 29's review: after every `UiLayoutRegions::compute`, call `app.keep_selection_visible(&regions)` (added in Step 30), then recompute if `stage_scroll` or `slot_scroll` changed, so the drawn frame matches the selection.
- Amended 2026-11-15 after Step 31's review: two fixes that need `app.rs` and `widgets.rs` move here. (1) The steps list scrolled from `step_selected` at draw time while a click mapped the clicked row straight to a step index, so clicks picked the wrong step once the list scrolled; `App` now stores `step_scroll`. (2) Settings showed `gate_tools` because `App` had no MCP server list; `App` now holds `mcp_servers`, filled by `run_tui`.
- Amended 2026-11-15 during Step 32's correction: `WorkflowEngine` had no way to reach its `LiveStreamHub` (it lives in the private `ctx`), so `engine.rs` joins ALLOWED_FILES for one accessor, `subscribe_stream()` (§9.8). This edit lands mid-step, so `check 32` will flag the plan, the spec and `engine.rs`; Claude runs the POST_GATE directly and reviews the `engine.rs` diff by hand.

```text
[STEP_ID]
STEP 32: bridge.rs — BridgeInput, Effects, step(), EngineController (config persistence, engine spawn, interrupt, operator), run_tui with terminal guard and panic hook

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/lib.rs
  - crates/orrery-tui/src/bridge.rs
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/widgets.rs
  - crates/orrery-core/src/engine.rs (only `WorkflowEngine::subscribe_stream`)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1106-1119 (§9.9 bridge block; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:574-580 (§6.5 engine bridge)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1075-1078 (§9.9 App fields incl. mcp_servers, step_scroll; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:519 (§6.2 Settings modal lists MCP servers)
  - crates/orrery-core/src/engine.rs (build_engine, Backends, RunOptions, WorkflowEngine::operator_sender)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The render loop never awaits engine work. Tests never open a terminal.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && test -f crates/orrery-tui/src/widgets.rs && test ! -e crates/orrery-tui/src/bridge.rs && grep -q '^tokio-util.workspace = true$' crates/orrery-tui/Cargo.toml && sed -n 574p $S | grep -q '^### 6.5 ' && sed -n 1075p $S | grep -q 'pub mcp_servers: Vec<McpServerConfig>' && ! grep -q 'step_scroll' crates/orrery-tui/src/app.rs

[MUTATION_SPEC]
1. lib.rs: `pub mod bridge;` and `pub use bridge::run_tui;`.
2. bridge.rs, the §9.9 bridge block:
   - `step` maps inputs to `App` calls and returns `Effects`. `redraw` is true for every input except a `Tick` with no change; `quit` = `app.should_quit`.
   - `EngineController::handle`:
     - config-edit actions → save via `ConfigStore::save_project`;
     - `IngestPlan` → parse with `ImplementationPlan::from_file`, set `plan_path`/`step_marker`, save;
     - `Run` → `build_engine(store, make_backends()?)`, then spawn `engine.run(RunOptions { wait_for_operator: true, ..Default }, cancel.child_token())` on a Tokio task, and forward its `EngineEvent`s and its `LiveStreamHub` events (`engine.subscribe_stream()`, added to `engine.rs` as `self.ctx.stream.subscribe()`) into the app's channels;
     - `Interrupt` → `cancel()`;
     - `Approve`/`Reject` → `operator_sender().send(..)`.
   - `run_tui`:
     - enable raw mode, the alternate screen and mouse capture;
     - install a panic hook that restores the terminal, then calls the previous hook; a guard struct also restores on drop;
     - loop with `tokio::select!` over `crossterm::event::EventStream` (`futures_util::StreamExt::next`), the engine/stream channels and a 250 ms tick;
     - recompute `UiLayoutRegions` on each draw;
     - `SetMouseCapture` toggles crossterm mouse capture;
     - builds the `App` with `App::new(..)`, then sets `app.mcp_servers = store.load_mcp_servers()?`.
3. app.rs (§9.9 fields):
   - add `pub mcp_servers: Vec<McpServerConfig>` (empty in `new`) and `pub step_scroll: usize` (0 in `new`);
   - `keep_selection_visible` also keeps `step_selected` inside `step_scroll..step_scroll + rows`, where rows = the steps panel's inner height (`steps_panel` minus its border); skip it when `rows == 0`;
   - a left click on `StepsList` selects `step_scroll + clicked_row` (still only when that index is `< len`).
4. widgets.rs:
   - `render_steps_panel` draws from `app.step_scroll` instead of deriving the scroll from `step_selected`;
   - the Settings modal's tools line becomes `MCP servers: <server_id, ...>` from `app.mcp_servers` (`(none)` when empty); gate tools stay on their own `Gate tools:` line.
5. Tests (bridge::tests; no terminal; `EngineController` with mock `Backends`; `#[tokio::test]`):
   - `step_key_returns_actions`.
   - `step_engine_event_updates_app`.
   - `step_stream_event_appends`.
   - `run_action_starts_engine_status_running`.
   - `interrupt_cancels_and_saves_checkpoint`: the status returns to `Idle`, and the checkpoint step is `InProgress`.
   - `approve_reaches_operator_channel`: with the engine awaiting the operator, `Approve` makes the step `Passed`.
   - `config_edit_persists`: `SetStageCount(4)`, then `ConfigStore::load_project` shows 4 stages.
6. Tests (app::tests): `keep_selection_visible_scrolls_steps`: 20 steps, 80×24, `step_selected = 18` → `step_scroll` such that 18 is the last visible row; then `step_selected = 0` → `step_scroll == 0`. `steps_click_respects_scroll`: with `step_scroll = 12`, a click on the first inner row selects step 12.
7. Tests (widgets::tests): `settings_lists_mcp_servers`: one MCP server `fs` in `app.mcp_servers`, Settings modal open → the buffer contains `MCP servers: fs`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^pub use bridge::run_tui;$' crates/orrery-tui/src/lib.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^bridge::tests::(step_key_returns_actions|step_engine_event_updates_app|step_stream_event_appends|run_action_starts_engine_status_running|interrupt_cancels_and_saves_checkpoint|approve_reaches_operator_channel|config_edit_persists): test$')" -eq 7 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(app::tests::(keep_selection_visible_scrolls_steps|steps_click_respects_scroll)|widgets::tests::settings_lists_mcp_servers): test$')" -eq 3 && grep -q 'pub step_scroll: usize' crates/orrery-tui/src/app.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase C — `orrery-cli` (Steps 33–37)

### STEP 33: CLI Crate & Argument Parsing

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. **Changed from the 2026-11-12 block:** `tokio-util` is added to the CLI crate's dependencies. `orrery run` cancels the engine on Ctrl+C through a `CancellationToken`. `main` prints the parsed command in this step only (Step 34 replaces it).
- Amended 2026-11-15 during Step 33's review: §9.10's `args_conflicts_with_subcommands = true` broke `orrery --project ./x status` under clap 4.6.7 (parsed as `path = "status"`), and without it `orrery ./x status` silently dropped `./x`. Replaced by `Cli::validate` (§9.10). This edit lands mid-step, so `check 33` will flag the plan and the spec; Claude runs the POST_GATE directly.

```text
[STEP_ID]
STEP 33: orrery-cli crate (workspace member, [[bin]] orrery) + args.rs (every spec §7 command and flag)

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-cli/Cargo.toml
  - crates/orrery-cli/src/main.rs
  - crates/orrery-cli/src/args.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:581-620 (§7 command table; names binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1121-1123 (§9.10 args bullet; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:112-124 (§3.2: Step 33 tokio row)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Command and flag names exactly as §7. No handlers (Step 34).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && test -f crates/orrery-tui/src/bridge.rs && test ! -e crates/orrery-cli && ! grep -q '^clap' Cargo.toml && sed -n 581p $S | grep -q '^## 7\. ' && sed -n 1121p $S | grep -q '^### 9.10 '

[MUTATION_SPEC]
1. Root:
   - add `"crates/orrery-cli"` to `members`;
   - `[workspace.dependencies]`: `clap = { version = "4.6.7", features = ["derive"] }`, `orrery-tui = { path = "crates/orrery-tui" }`;
   - replace tokio's features with `["sync", "macros", "rt", "rt-multi-thread", "process", "io-util", "time", "signal"]`.
2. crates/orrery-cli/Cargo.toml:
   - `name = "orrery-cli"`, with the workspace package fields;
   - `[[bin]] name = "orrery"`, `path = "src/main.rs"`;
   - `[dependencies]`: `orrery-core`, `orrery-tui`, `clap`, `tokio`, `tokio-util`, `serde_json` (all `.workspace = true`);
   - `[dev-dependencies]`: `tempfile.workspace = true`;
   - `[lints] workspace = true`.
   Run `cargo fetch`.
3. args.rs: the §9.10 args bullet, with every §7 command and flag under exactly those names.
4. main.rs: `mod args;` and a `main` that parses `Cli`, calls `cli.validate()` (on `Err`, `e.exit()`), and prints `{:?}` of `into_command()`.
5. Tests (args::tests; `Cli::try_parse_from`):
   - `every_spec_row_parses`: one assertion per §7 row (table-driven `&[&[&str]]`).
   - `bare_orrery_is_tui_dot`.
   - `orrery_path_is_tui_path`.
   - `stage_count_out_of_range_rejected`: `workflow stages 1` and `16` fail; `2` and `15` parse.
   - `project_flag_is_global`: `orrery status --project ./x` and `orrery --project ./x status` both parse.
   - `path_with_subcommand_is_usage_error`: `orrery ./x status` → `validate()` is `Err` with kind `ArgumentConflict`; `orrery ./x`, `orrery status` and `orrery --project ./x status` validate `Ok`, the last as `Status`.
   - `mount_and_inference_flags`: `--mount rw` and `--mode router` parse; `--mount bad` and `--mode other` fail; `inference add` with both `--container` and `--compose` fails.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '"crates/orrery-cli"' Cargo.toml && grep -q '"signal"' Cargo.toml && grep -q '^tokio-util.workspace = true$' crates/orrery-cli/Cargo.toml && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^args::tests::(every_spec_row_parses|bare_orrery_is_tui_dot|orrery_path_is_tui_path|stage_count_out_of_range_rejected|project_flag_is_global|mount_and_inference_flags): test$')" -eq 6

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 34: CLI Project & Workflow Commands

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. Commands not handled yet return a fixed `Validation` error in this step only. Steps 35–36 replace it, and Step 36's `POST_GATE` proves the text is gone.

```text
[STEP_ID]
STEP 34: commands.rs — CliContext, dispatch, exit_code_for; handlers for init, ingest, workflow *, gate *, hook *; real async main

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/main.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1121-1133 (§9.10 commands block, main bullet, JSON shapes; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:581-620 (§7)
  - crates/orrery-core/src/config.rs (ConfigStore, ProjectConfig methods; the only validation used)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No duplicated validation logic in handlers.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && test -f crates/orrery-cli/src/args.rs && test ! -e crates/orrery-cli/src/commands.rs && sed -n 1121p $S | grep -q '^### 9.10 '

[MUTATION_SPEC]
1. commands.rs: `CliContext`, `dispatch`, `exit_code_for` (§9.10).
   - Handlers in this step: `init`, `ingest`, `workflow show|stages|set-role|assign|unassign|clear|mode`, `gate set|clear`, `hook set|clear`. Each uses `ConfigStore` + `ProjectConfig` methods only.
   - `workflow show --json` has the §9.10 shape.
   - Every other command returns exactly `Err(Error::Validation { field: "command".into(), message: "not implemented until Step 35/36".into() })`.
2. main.rs: `mod commands;` and the real `main` per §9.10: async, a `CliContext` with `OsKeyringStore`, exit codes.
3. Tests (commands::tests; TempDirs; `CliContext` writing to `Vec<u8>`; `InMemorySecretStore`):
   - `init_creates_layout_and_template`.
   - `ingest_sets_plan_and_prints_steps`.
   - `ingest_bad_plan_exits_1`.
   - `workflow_show_json_shape`.
   - `workflow_stages_grows_and_shrinks`.
   - `workflow_set_role_assign_unassign_clear`.
   - `workflow_invalid_edit_exits_1`: the orchestrator role on stage 2.
   - `workflow_mode_loop_with_cycles`.
   - `gate_set_and_clear`.
   - `hook_set_and_clear`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^mod commands;$' crates/orrery-cli/src/main.rs && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(init_creates_layout_and_template|ingest_sets_plan_and_prints_steps|ingest_bad_plan_exits_1|workflow_show_json_shape|workflow_stages_grows_and_shrinks|workflow_set_role_assign_unassign_clear|workflow_invalid_edit_exits_1|workflow_mode_loop_with_cycles|gate_set_and_clear|hook_set_and_clear): test$')" -eq 10

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 35: CLI Catalog & Secret Commands

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13; amended 2026-11-14. The fixtures `llama-coder-14b` and `docker-models/router/compose.yaml` are placeholders, not host paths.
- The amendment makes `mcp add-*` validate the connection before saving, so a server that's saved has already answered `list_tools`.
- `inference add --compose` now takes a path relative to `.orrery/` (spec §7 rows, §9.6a path scope).

```text
[STEP_ID]
STEP 35: commands.rs — agent *, inference *, role *, mcp *, secret * handlers; read_secret wiring (rpassword)

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-cli/Cargo.toml
  - crates/orrery-cli/src/main.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:581-620 (§7 rows for agent, inference, role, mcp, secret)
  - ORRERY_TECHNICAL_SPECIFICATION.md:414-417 (§5.7.2 residual-risk and guardrail notes)
  - ORRERY_TECHNICAL_SPECIFICATION.md:336-342 (§5.3 keyutils re-run note)
  - ORRERY_TECHNICAL_SPECIFICATION.md:939 (§9.6a resolve_compose_file, ConfigScope, project-scope checks)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. A secret value never reaches stdout, stderr or a log.
  - A server or inference entry that fails its check is never written. No absolute path in any fixture.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && test -f crates/orrery-cli/src/commands.rs && ! grep -q '^rpassword' Cargo.toml && sed -n 414p $S | grep -q '^#### 5.7.2 ' && sed -n 939p $S | grep -q 'resolve_compose_file' && grep -q 'pub fn resolve_compose_file' crates/orrery-core/src/config.rs

[MUTATION_SPEC]
1. Root: `rpassword = "7.5.5"`. CLI crate: `rpassword.workspace = true`. Run `cargo fetch`.
2. Handlers: `agent add-local-model|add-cli|add-cloud|list|show|remove`, `inference add|list|remove`, `role add|list|show|remove`, `mcp add-stdio|add-http|list|tools|remove`, `secret set|delete`.
   - `agent add-cli` prints both §5.7.2 residual-risk notes (Docker socket env, `.git/hooks`); `agent show` for `AgentCli` prints the §5.7.2 guardrail note.
   - `mcp add-stdio` / `add-http`: build the `McpServerConfig`, run `validate` and `validate_project_scope`, then `make_backends(project)?.connector.connect(&server)` and `list_tools()`. Save only if both succeed, then print `"{id}: {n} tools"`. Any failure exits 1 with the error and writes nothing.
   - `inference add --compose <FILE>`: run `resolve_compose_file(FILE, ConfigScope::Project, root, None)` first and save the relative path as given (never the resolved one). Failure exits 1 and writes nothing.
   - `role add --rules-file` reads that Markdown file and saves it via `save_role`.
   - `mcp tools <ID>` connects through `make_backends(project)?.connector`.
   - `secret set` uses `ctx.read_secret` and `ctx.secrets.set` and never prints the value. When the real store's backend is `Keyutils`, it prints the §5.3 re-run note.
3. main.rs: wire `read_secret` (rpassword on a TTY, a stdin line otherwise).
4. Tests (commands::tests):
   - `agent_add_each_backend_and_list_json`.
   - `agent_add_cli_prints_residual_risk`.
   - `agent_add_with_embedded_secret_exits_1`: `--model sk-ABCDEFGH12345678`.
   - `agent_show_and_remove`.
   - `inference_add_defaults_external_single`: only `--id` and `--endpoint` give `mode == Single` and `lifecycle == External`.
   - `inference_add_container_and_compose`: `--container llama-coder-14b` gives `Container`. With `<root>/.orrery/docker-models/router/compose.yaml` created first, `--compose docker-models/router/compose.yaml --service llama --mode router` gives `Compose` + `Router`, and the saved `file` is still the relative path.
   - `inference_add_compose_absolute_rejected`: an absolute TempDir path exits 1, and `inference list` shows nothing.
   - `inference_list_remove`.
   - `role_add_reads_rules_file`.
   - `mcp_add_stdio_and_http_list`: `MockMcpConnector` has transports for both ids; each add prints its tool count.
   - `mcp_add_unreachable_server_not_saved`: the connector has no transport for the id. Exit 1, and `mcp list` is empty.
   - `mcp_tools_lists_mock_tools`: `MockMcpConnector` via `make_backends`.
   - `secret_set_and_delete`: the value lands in the `InMemorySecretStore`, and the output doesn't contain it.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^rpassword = "7.5.5"$' Cargo.toml && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(agent_add_each_backend_and_list_json|agent_add_cli_prints_residual_risk|agent_add_with_embedded_secret_exits_1|agent_show_and_remove|inference_add_defaults_external_single|inference_add_container_and_compose|inference_list_remove|role_add_reads_rules_file|mcp_add_stdio_and_http_list|mcp_tools_lists_mock_tools|secret_set_and_delete|inference_add_compose_absolute_rejected|mcp_add_unreachable_server_not_saved): test$')" -eq 13

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 36: CLI Run, Operator & Status Commands; TUI Launch

* **Recommended Command:** `/boost`

Scope note: written 2026-11-13. After this step every `Command` variant is handled and the Step 34 stub text is gone.
- Amended 2026-11-15 after Step 34's review: a plan step's `title` already includes its number (spec §5.4: the marker line minus the marker, e.g. `1: Alpha`), so `ingest` printing `Step {number}: {title}` shows `Step 1: 1: Alpha`. Item 2 makes it print the title alone.
- Amended 2026-11-15 after Step 35's review: `secret set` stored an empty value (for example `echo "" | orrery secret set ...`), which only shows up later as a confusing auth failure. Item 3 rejects it.

```text
[STEP_ID]
STEP 36: commands.rs — run, approve, reject, resume, reset, status, logs handlers; bare `orrery` launches the TUI; TUI ↔ CLI action parity test

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/main.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1121-1133 (§9.10: run output format, exit codes, approve/reject, JSON shapes; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:581-620 (§7)
  - crates/orrery-core/src/stream_log.rs (tail_log), crates/orrery-tui/src/app.rs (AppAction), crates/orrery-tui/src/bridge.rs (run_tui)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Bare `orrery` routes to the TUI.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'not implemented until Step 35/36' crates/orrery-cli/src/commands.rs && grep -q '^rpassword.workspace = true$' crates/orrery-cli/Cargo.toml && sed -n 1121p $S | grep -q '^### 9.10 '

[MUTATION_SPEC]
1. Handlers: `run [--loop] [--cycles] [--step]`, `approve`, `reject --feedback`, `resume`, `reset --step`, `status [--json]`, `logs [--tail] [--follow]`, and `Command::Tui { path }` → `orrery_tui::run_tui(path)`.
   - Behaviour and exit codes per §9.10: `RunOptions { wait_for_operator: false, .. }`; Ctrl+C via `tokio::signal::ctrl_c()` cancelling a `CancellationToken`.
   - `logs` uses `stream_log::tail_log`; `--follow` polls the file every 500 ms until Ctrl+C.
   - Remove the Step 34 stub, so every `Command` variant is handled.
2. `ingest` prints each step as `{title}` alone (no `Step {number}: ` prefix); update `ingest_sets_plan_and_prints_steps` to expect `1: Setup` and `2: Build`, and to assert the output does not contain `Step 1: 1:`.
3. `secret set`: when `ctx.read_secret` returns an empty string, return `Err(Error::Validation { field: "secret".into(), message: "secret value is empty".into() })` (exit 1) before calling `ctx.secrets.set`.
4. Tests (commands::tests; mock `Backends` via `make_backends`):
   - `secret_set_empty_rejected`: `read_secret` returns `""`; exit 1, and `InMemorySecretStore::get` for that service/account finds nothing.
   - `run_mode_passes_one_step_exit_0`.
   - `run_loop_cycles_two`.
   - `escalation_exits_3_then_approve_resume_completes`.
   - `reject_records_feedback`: the next orchestrator prompt (from `MockAgentDriver::invocations`) contains it.
   - `approve_without_awaiting_step_exits_1`.
   - `reset_step_one_marks_pending`.
   - `status_json_shape`.
   - `logs_tail_shows_redacted_lines`.
   - `tui_action_parity`: `fn cli_equivalent(a: &AppAction) -> Option<Vec<String>>`, a `match` with one arm per `AppAction` variant and no `_` arm, so a new variant fails to compile. The arms:
     - `Run` → `["orrery","run"]`;
     - `Approve` → `["orrery","approve"]`;
     - `Reject(f)` → `["orrery","reject","--feedback",f]`;
     - `IngestPlan(p)` → `["orrery","ingest",p]`;
     - `SetMode` → `["orrery","workflow","mode","run"|"loop"]`;
     - `SetCycles(n)` → `["orrery","workflow","mode","loop","--cycles",n]`;
     - `SetStageCount(n)` → `["orrery","workflow","stages",n]`;
     - `SetStageRole` → `set-role`; `AssignAgent` → `assign`; `UnassignAgent` → `unassign`;
     - `None` only for `Interrupt` (Ctrl+C during `orrery run`), `SetMouseCapture` and `Quit`.
     Assert that every `Some` argv parses with `Cli::try_parse_from`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'not implemented until Step' crates/orrery-cli/src/commands.rs && grep -q 'run_tui' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(run_mode_passes_one_step_exit_0|run_loop_cycles_two|escalation_exits_3_then_approve_resume_completes|reject_records_feedback|approve_without_awaiting_step_exits_1|reset_step_one_marks_pending|status_json_shape|logs_tail_shows_redacted_lines|tui_action_parity|secret_set_empty_rejected): test$')" -eq 10

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 37: Release Readiness Check

* **Recommended Command:** `/goal`

Scope note: written 2026-11-13. The smoke plan uses the product default marker `## Step ` (what `init` writes), not this file's `### STEP `.
- Amended 2026-11-15 after Step 34's review: the TUI steps panel (Step 31) prints `{badge} {number}. {title}`, but `title` already includes the number (`[ ] 1. 1: first`). `widgets.rs` joins ALLOWED_FILES for item 3 only.

```text
[STEP_ID]
STEP 37: tests/cli_smoke.rs — end-to-end CLI smoke test of the built binary; final dependency and live-test compile checks

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/tests/cli_smoke.rs
  - crates/orrery-tui/src/widgets.rs (only `render_steps_panel`'s label and `steps_panel_badges`)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:621-644 (§8: live-backend env vars and command)
  - ORRERY_TECHNICAL_SPECIFICATION.md:581-620 (§7)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The smoke test uses no network, no Docker and no keychain.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'not implemented until Step' crates/orrery-cli/src/commands.rs && test ! -e crates/orrery-cli/tests/cli_smoke.rs && sed -n 621p $S | grep -q '^## 8\. '

[MUTATION_SPEC]
1. tests/cli_smoke.rs, one test `init_ingest_show_status_exit_zero`. Run `env!("CARGO_BIN_EXE_orrery")` in a TempDir:
   - `init --name smoke`;
   - write `plan.md` as `"## Step 1: first\nalpha\n## Step 2: second\nbeta\n"`;
   - `ingest plan.md`;
   - `workflow show --json` (parse the output with `serde_json`);
   - `status`.
   Each exits 0.
2. widgets.rs: when a plan is loaded, `render_steps_panel` labels each step `{badge} {title}` (title as-is). Extend `steps_panel_badges` to assert the panel shows `[ ] 1: A`-style labels with no `1. 1:`.
3. Step report to the operator: the live-backend command
     cargo test --workspace --locked --features orrery-core/live-backends
   with `ORRERY_LIVE_MCP_CMD`, `ORRERY_LIVE_IMAGE`, `ORRERY_LIVE_CONTAINER`, `ORRERY_LIVE_LLM_URL`, `ORRERY_LIVE_LLM_MODEL` (§8). `live_keyring` needs a desktop session or keyutils.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo clippy --workspace --all-targets --features orrery-core/live-backends --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! cargo tree --locked -i openssl-sys >/dev/null 2>&1 && ! cargo tree --locked -i zbus >/dev/null 2>&1 && cargo test -p orrery-cli --test cli_smoke --locked 2>&1 | grep -q 'test result: ok. 1 passed' && ! grep -q 'step.number, step.title' crates/orrery-tui/src/widgets.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase D — follow-up (Steps 38–51)

**Phase goal (frozen until the phase ends):** close the review notes parked during Steps 1–37 and the spec-vs-code gaps found after Step 37, so every config field does what it says, MCP servers and model servers can't hang or garble a run, the TUI never blocks or hides an operator decision, and operators have a README. Design: spec §9.11 (`ORRERY_TECHNICAL_SPECIFICATION.md:1135-1296`).

Written 2026-11-15 against the Step 37 tree (`152d415`). Line numbers in `READ_ONLY_REFS` are from that tree; a step that edits a file before a later step reads it shifts them, so later steps name functions as well as lines.

**Decisions the contract leaves open** (settled here, not by the executor):
- `max_tool_calls`, the model idle timeout and the live-stream sizes live in one project-level `[limits]` table (§9.11.2), not per agent. Per-agent fields would add a field to every `AgentBackend` struct literal (about 50 sites in 9 files).
- `max_context_tokens` is a preflight check that fails the turn (§9.11.5). No history trimming and no tokenizer.
- On a halted `on_step_pass` hook, Approve re-runs the hook only (§9.11.7, operator's call 2026-11-15).
- Approve/Reject show in the TUI whenever a step awaits the operator, in every validation mode (§9.11.10).
- Windows stays out of scope for this phase (spec §8 is silent on platform; §9.12.1 now states Linux only for now). `PATHEXT` is parked.

### User Step: LIVE-1 — run the live-backend tests first (COMPLETED 2026-11-15)
Done by the operator; every live test passed. `live_docker` needs an existing container and a small image, which nothing documented. The operator's setup (Step 51 puts it in the README):
```bash
docker pull busybox:1.37
docker create --name orrery-live-test busybox:1.37 sh -c 'trap exit TERM; while :; do sleep 1; done'
ORRERY_LIVE_IMAGE=busybox:1.37 ORRERY_LIVE_CONTAINER=orrery-live-test cargo test -p orrery-core --locked --features orrery-core/live-backends --test live_docker
```
`trap exit TERM` matters: `sh` as PID 1 ignores SIGTERM, so without it `docker stop` waits out its 10 s grace period.

The full run:
```bash
cargo test --workspace --locked --features orrery-core/live-backends
```
Env vars: `ORRERY_LIVE_MCP_CMD`, `ORRERY_LIVE_IMAGE`, `ORRERY_LIVE_CONTAINER`, `ORRERY_LIVE_LLM_URL`, `ORRERY_LIVE_LLM_MODEL`. `live_keyring` needs Secret Service or keyutils.

### Parked
Tracked in neb since 2026-11-18 (`neb list --status pending`). The four items below → TASK-0001 (PATHEXT), FEAT-0001 (TUI catalog editing), BUG-0003 (TUI error chain), TASK-0002 (chrono); the 13 open Phase G Lows → BUG-0004…0012, TASK-0003…0006; Nebulous audit A3 → BUG-0001. Kept below for history; do not add here.

Phase D review (2026-11-16): the operator picked six items for Phase E (Steps 52–56). The rest stay parked.
Phase E review (2026-11-16): the README keys note became Step 58; LIVE-2 runs the live suite.
Phase H review (2026-11-17): the operator picked the four cheap Lows for Phase I (Steps 77–79; the §7 `add-cli` synopsis was fixed in the spec directly). The rest stay parked.
Phase I review (2026-11-17): the operator picked the secret-handling Phase G Lows F63-9, F64-5 and F62-5 for Phase J (Steps 80–83). The other 13 Phase G Lows (validation notes) and the items below stay parked.
- `mcp.rs` `resolve_stdio_command` — Windows `PATHEXT` for bare names — needs Windows as a target first (spec §9.12.1: Linux only for now; Windows planned).
- TUI catalog editing (agents, roles, MCP servers, inference) — §6.2 leaves editing to the CLI in v1.
- `orrery-tui` `status_message = Some(err.to_string())` (`app.rs`, `bridge.rs`) drops the error's source chain, like the CLI did before Step 45 — reuse a core helper once one exists.
- `crates/orrery-core` `chrono` use (`Utc::now`, `DateTime<Utc>` in `stream_log.rs`, `checkpoint.rs`, `llm.rs`) — RUSTSEC-2026-0543 marks chrono unmaintained; `deny.toml` ignores it (operator, 2026-11-17) because rmcp 3.9 depends on it too. Migrate orrery-core to `jiff` or `time` to cut our direct use, and drop the ignore once rmcp no longer pulls chrono. Low.

---

### STEP 38: MCP Child Stderr into the Live Stream

* **Recommended Command:** `/goal`

Scope note: the Step 11 and Step 26 notes. A stdio MCP server's stderr is inherited today, so any server that logs draws over the TUI. `RmcpConnector` is built in `Backends::real` before the hub exists, so the hub reaches it through a default-no-op trait method instead of a new `Backends` field (no change to the `Backends` literals in the CLI and TUI tests).

```text
[STEP_ID]
STEP 38: mcp.rs + engine.rs — stdio MCP stderr is piped, line-split and emitted as redacted SystemNotice events once build_engine attaches the hub; CLI-only connects keep inherited stderr

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/mcp.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1138-1159 (§9.11.1; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:802-842 (§9.5)
  - crates/orrery-core/src/mcp.rs:442-519 (RmcpTransport::connect_in), 559-614 (RmcpConnector, MockMcpConnector)
  - crates/orrery-core/src/engine.rs:1839-1880 (Backends, Backends::real), 1882-1943 (build_engine up to the connect loop)
  - rmcp 3.9.0 `src/transport/child_process.rs` in the cargo registry (TokioChildProcess::builder, TokioChildProcessBuilder::stderr, spawn → (TokioChildProcess, Option<tokio::process::ChildStderr>))
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The `Backends` struct fields, `RmcpTransport::connect` and `connect_in` signatures stay as they are.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'attach_stream' crates/orrery-core/src/mcp.rs && grep -q 'TokioChildProcess::new(cmd)' crates/orrery-core/src/mcp.rs && sed -n 1138p $S | grep -q '^#### 9.11.1 '

[MUTATION_SPEC]
1. mcp.rs: `McpConnector` gains `fn attach_stream(&self, _stream: Arc<LiveStreamHub>) {}` (default body; `MockMcpConnector` keeps the default).
2. mcp.rs: `RmcpConnector` gains `pub stream: std::sync::OnceLock<Arc<LiveStreamHub>>`; its `attach_stream` is `let _ = self.stream.set(stream);`. Its `connect`, Stdio arm, calls `RmcpTransport::connect_with_stream(&clone, self.secrets.as_ref(), &self.project_root, self.stream.get().cloned())`.
3. mcp.rs: `RmcpTransport::connect_with_stream(server, secrets, workdir, stream: Option<Arc<LiveStreamHub>>)` holds today's `connect_in` body. Stdio with `None` → `TokioChildProcess::new(cmd)` as now. Stdio with `Some(hub)` → `TokioChildProcess::builder(cmd).stderr(std::process::Stdio::piped()).spawn()`; on `Some(handle)` call `spawn_stderr_forwarder(server_id.clone(), handle, hub)` before `serve`. `connect_in` becomes a one-line call to it with `None`.
4. mcp.rs: `pub fn spawn_stderr_forwarder<R>(server_id: String, stderr: R, stream: Arc<LiveStreamHub>) -> tokio::task::JoinHandle<()> where R: tokio::io::AsyncRead + Unpin + Send + 'static` per §9.11.1 (`tokio::io::AsyncBufReadExt::lines`; skip lines whose `trim()` is empty; text `"[mcp:{server_id}] {line}"`; ignore `emit` errors).
5. engine.rs: `Backends::real` sets `stream: std::sync::OnceLock::new()`. `build_engine` calls `backends.connector.attach_stream(Arc::clone(&stream));` right after the hub is created, before the connect loop.
6. Tests:
   - `mcp::tests::stderr_forwarder_emits_redacted_notices` (`#[tokio::test]`): a `SecretRedactor` with `SecretValue::new("hunter2-secret-value")` registered; hub in a `TempDir`; input `&b"first line\n\n   \nleaks hunter2-secret-value\n"[..]` (`&[u8]` implements `AsyncRead`); await the handle; `hub.recent(10)` has exactly 2 `SystemNotice` events with text `"[mcp:fs] first line"` and `"[mcp:fs] leaks [REDACTED]"`.
   - `mcp::tests::attach_stream_first_wins`: an `RmcpConnector` with `stream: OnceLock::new()`; attach hub A, then hub B; `Arc::ptr_eq(connector.stream.get().unwrap(), &a)`.
   - `engine::tests::build_engine_attaches_stream_to_connector` (`#[tokio::test]`): a test-only connector that wraps `MockMcpConnector` and sets an `AtomicBool` in `attach_stream`; build the engine with it (the existing `build_engine` test setup); the flag is `true`.
   - Update every `RmcpConnector { .. }` literal in `mcp.rs` tests with `stream: std::sync::OnceLock::new()`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn attach_stream' crates/orrery-core/src/mcp.rs && grep -q 'Stdio::piped()' crates/orrery-core/src/mcp.rs && grep -q 'attach_stream(Arc::clone(&stream))' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(mcp::tests::(stderr_forwarder_emits_redacted_notices|attach_stream_first_wins)|engine::tests::build_engine_attaches_stream_to_connector): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 39: Runtime Limits Table and Guardrail Note Constant

* **Recommended Command:** `/goal`

Scope note: config surface only. Steps 40, 41 and 45 read these. `ProjectConfig` has one struct literal (`default_template`), so the new field breaks nothing else.

```text
[STEP_ID]
STEP 39: config.rs — RuntimeLimits as an optional [limits] table in project.toml, validated in validate_staging; AGENT_CLI_GUARDRAIL_NOTE constant

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1160-1192 (§9.11.2; binding)
  - crates/orrery-core/src/config.rs:150-311 (ProjectConfig, default_template, validate_staging)
  - crates/orrery-cli/src/commands.rs:420-427 (the guardrail literal the constant copies)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Existing ProjectConfig fields and their serde attributes stay as they are; a project.toml without [limits] serializes byte-for-byte as before.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'fn attach_stream' crates/orrery-core/src/mcp.rs && ! grep -q 'RuntimeLimits' crates/orrery-core/src/config.rs && sed -n 1160p $S | grep -q '^#### 9.11.2 '

[MUTATION_SPEC]
1. config.rs: `RuntimeLimits` with the derives, serde attributes, defaults, `validate` and `is_default` of §9.11.2.
2. config.rs: `ProjectConfig` gains `#[serde(default, skip_serializing_if = "RuntimeLimits::is_default")] pub limits: RuntimeLimits` after `inference`; `default_template` sets `limits: RuntimeLimits::default()`.
3. config.rs: `validate_staging` calls `self.limits.validate()?;` right after `self.hooks.validate()?;`.
4. config.rs: `pub const AGENT_CLI_GUARDRAIL_NOTE: &str` with exactly the §9.11.2 text.
5. Tests (config::tests):
   - `limits_default_when_omitted`: `ProjectConfig::default_template("p")` serialized with `toml::to_string` has no `[limits]`; parsing a project.toml without `[limits]` gives `RuntimeLimits::default()`.
   - `limits_round_trip`: `max_tool_calls = 7`, `model_idle_timeout_secs = 42` (others default) → `toml::to_string` contains `[limits]` → parses back equal.
   - `limits_validation_bounds`: each of `max_tool_calls = 0`, `model_idle_timeout_secs = 0`, `live_stream_ring_capacity = 0`, `live_stream_max_file_bytes = 4095`, `live_stream_max_files = 11` (one at a time on a default) → `Error::Validation` whose `field` is `"limits.<that name>"`; `max_tool_calls = 1001` fails too; a default-template project with `max_files = 11` fails `validate_staging`.
   - `limits_unknown_key_rejected`: `[limits]\nmax_tools = 3\n` in a project.toml fails to parse.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub struct RuntimeLimits' crates/orrery-core/src/config.rs && grep -q 'pub const AGENT_CLI_GUARDRAIL_NOTE' crates/orrery-core/src/config.rs && grep -q 'self.limits.validate()?' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(limits_default_when_omitted|limits_round_trip|limits_validation_bounds|limits_unknown_key_rejected): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 40: Chat Driver Idle Timeout, Sensitive Header, Limits Wiring

* **Recommended Command:** `/goal`

Scope note: the Step 17/18 notes. `reqwest::Client::new()` has no timeout, so a model server that stops sending hangs the run until Ctrl+C. The timeout goes around `send()` and each chunk read, not on the client, so `HttpChatDriver::new` stays infallible. The timeout tests use a loopback `tokio::net::TcpListener` (no external network); the existing turn-loop tests drive a private handler with fixture items and stay as they are.

```text
[STEP_ID]
STEP 40: llm.rs + engine.rs — HttpChatDriver::with_idle_timeout around send() and every chunk; Authorization header marked sensitive; Backends::real applies [limits] max_tool_calls and idle timeout

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1193-1201 (§9.11.3; binding)
  - crates/orrery-core/src/llm.rs:567-612 (DEFAULT_MAX_TOOL_CALLS, HttpChatDriver, bearer_header), 951-993 (run_turn)
  - crates/orrery-core/src/engine.rs:1847-1880 (Backends::real)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `HttpChatDriver::new` keeps its signature and stays infallible; no client-builder timeouts.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct RuntimeLimits' crates/orrery-core/src/config.rs && ! grep -q 'with_idle_timeout' crates/orrery-core/src/llm.rs && sed -n 1193p $S | grep -q '^#### 9.11.3 '

[MUTATION_SPEC]
1. llm.rs: `HttpChatDriver` gains a private `idle_timeout: Duration` (default `Duration::from_secs(300)`, a `const DEFAULT_IDLE_TIMEOUT_SECS: u64 = 300`) and `pub fn with_idle_timeout(mut self, timeout: Duration) -> Self`.
2. llm.rs: `run_turn` wraps `req.send()` and every `byte_stream.next()` in `tokio::time::timeout(self.idle_timeout, ..)`; elapsed → `Error::Agent { agent_id: inv.agent.agent_id.clone(), message: format!("no response from model within {}s", self.idle_timeout.as_secs()) }`.
3. llm.rs: replace `bearer_header` with private `fn auth_header_value(agent: &AgentConfig, secrets: &dyn SecretStore) -> Result<Option<reqwest::header::HeaderValue>>`: `CloudApi` → `HeaderValue::from_str(&format!("Bearer {}", secret.expose()))` (error → the §9.11.3 `Error::Validation`), `set_sensitive(true)`, `Some`; other backends → `None`. `run_turn` passes the value to `req.header(AUTHORIZATION, value)`. Update `bearer_only_for_cloud_api` to the new helper (cloud → `Some` and `is_sensitive()`; local → `None`).
4. engine.rs: `Backends::real` loads `let limits = store.load_project()?.limits;` and builds the chat driver with `.with_max_tool_calls(limits.max_tool_calls).with_idle_timeout(Duration::from_secs(limits.model_idle_timeout_secs))`.
5. Tests (llm::tests):
   - `send_timeout_is_agent_error` (`#[tokio::test]`): a `TcpListener` on `127.0.0.1:0` that accepts and reads but never writes; a `LocalModel` agent whose inference `endpoint_url` is `http://<that addr>`; driver `.with_idle_timeout(Duration::from_secs(1))`; `run_turn` → `Error::Agent` with message `"no response from model within 1s"`.
   - `stalled_stream_is_agent_error` (`#[tokio::test]`): the listener writes `HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n` (no length: the body runs until close) and then `data: {"choices":[{"delta":{"content":"hi"}}]}\n\n`, then stalls with the socket open; same driver and error.
   - `auth_header_marked_sensitive`: `CloudApi` agent with an `InMemorySecretStore` holding `"test-token-123"` → `Some(v)`, `v.is_sensitive()`, `v.to_str().unwrap() == "Bearer test-token-123"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn with_idle_timeout' crates/orrery-core/src/llm.rs && grep -q 'set_sensitive(true)' crates/orrery-core/src/llm.rs && ! grep -q 'fn bearer_header' crates/orrery-core/src/llm.rs && grep -q 'with_idle_timeout(Duration::from_secs(limits.model_idle_timeout_secs))' crates/orrery-core/src/engine.rs && grep -q 'with_max_tool_calls(limits.max_tool_calls)' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::(send_timeout_is_agent_error|stalled_stream_is_agent_error|auth_header_marked_sensitive): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 41: Live Stream Writer Thread and Configured Sizes

* **Recommended Command:** `/boost`

Scope note: the Step 17 note. `emit` opens, appends to and closes the log file under a std `Mutex` on whichever async worker emits. This moves file IO to one writer thread and takes the sizes from `[limits]`. Callers outside `stream_log.rs` that read the log file (the CLI `logs` test) do so after the engine, and so the hub, is dropped; `Drop` joins the writer, so they see every line.

```text
[STEP_ID]
STEP 41: stream_log.rs + engine.rs — LiveStreamHub writes the log on a dedicated thread (flush + Drop join); build_engine sizes the hub from project [limits]

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/stream_log.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1202-1215 (§9.11.4; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:779-800 (§9.4: rotation rule, file format, line fitting)
  - crates/orrery-core/src/stream_log.rs:50-297 (LiveStreamConfig, LiveStreamHub, rotate_files, tail_log, fit_event_line)
  - crates/orrery-core/src/engine.rs:1925-1935 (hub creation in build_engine)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Public signatures of new, emit, subscribe, recent, redactor and tail_log stay as they are; the on-disk format and rotation rule don't change.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub fn with_idle_timeout' crates/orrery-core/src/llm.rs && ! grep -q 'pub fn flush' crates/orrery-core/src/stream_log.rs && sed -n 1202p $S | grep -q '^#### 9.11.4 '

[MUTATION_SPEC]
1. stream_log.rs: the writer thread, `WriterMsg`, `flush` and `Drop` of §9.11.4. The hub's `Mutex` holds only the ring buffer. Rotation moves into the writer, unchanged in behaviour (same `.log → .log.1 → .log.2` rule, before a write would pass `max_file_bytes`). The writer keeps one append handle and reopens it after a rotation.
2. stream_log.rs: `emit` follows the §9.11.4 order and never touches the file system.
3. stream_log.rs tests: every existing test that reads a log file after `emit` calls `hub.flush().unwrap()` first. No assertion is weakened.
4. engine.rs: `build_engine` builds `LiveStreamConfig` from `project.limits` (§9.11.4 last bullet).
5. New tests (stream_log::tests):
   - `drop_writes_pending_lines`: emit 100 events, drop the hub, `tail_log(dir, usize::MAX)` has 100 lines.
   - `flush_reports_write_error`: create a directory named `live_stream.log` inside the log dir; `emit` returns `Ok`; `flush` returns `Err(Error::Io { .. })`; a second `flush` returns `Ok` (the error was taken).
   - `rotation_unchanged_with_writer_thread`: `max_file_bytes = 300`, `max_files = 3`, emit 30 events, `flush`; `.log`, `.log.1`, `.log.2` exist, no `.log.3`, and each file is ≤ 300 bytes.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn flush' crates/orrery-core/src/stream_log.rs && grep -q 'orrery-log-writer' crates/orrery-core/src/stream_log.rs && grep -q 'impl Drop for LiveStreamHub' crates/orrery-core/src/stream_log.rs && grep -q 'project.limits.live_stream_max_files' crates/orrery-core/src/engine.rs && ! grep -q 'LiveStreamConfig::default(),' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^stream_log::tests::(drop_writes_pending_lines|flush_reports_write_error|rotation_unchanged_with_writer_thread): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 42: Context Preflight and Unmappable Tool Names

* **Recommended Command:** `/goal`

Scope note: `max_context_tokens` is validated but never used, and a tool name that can't map to a function name is silently renamed (`llm.rs` `unwrap_or_else` in `build_chat_request`), so the model can never call it. (In practice `tools_for_role` already filters those names, so the rename never ran; item 3 removes the dead fallback.)

```text
[STEP_ID]
STEP 42: llm.rs — estimate_tokens preflight against max_context_tokens before every chat request; unmappable tool names left out of requests

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1216-1224 (§9.11.5; binding)
  - crates/orrery-core/src/llm.rs:330-377 (build_chat_request), the run_turn turn loop
  - crates/orrery-core/src/config.rs format_mapped_tool_name
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `build_chat_request` keeps its signature.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub fn flush' crates/orrery-core/src/stream_log.rs && grep -q 'unwrap_or_else(|_| format!("{}__{}"' crates/orrery-core/src/llm.rs && sed -n 1216p $S | grep -q '^#### 9.11.5 '

[MUTATION_SPEC]
1. llm.rs: `pub fn estimate_tokens(body: &serde_json::Value) -> usize` per §9.11.5.
2. llm.rs: in `run_turn`, after each `build_chat_request` and before the request, compare against the agent's `max_context_tokens` (`LocalModel` / `CloudApi`) and return the §9.11.5 `Error::Agent` when over.
3. llm.rs: `build_chat_request` uses `filter_map` and drops tools whose mapped name fails; the `unwrap_or_else` fallback is gone.
4. Withdrawn 2026-11-15: `McpGatekeeper::is_tool_allowed` (mcp.rs:165-167) already drops unmappable tools from `tools_for_role`, so a `build_engine` check could never fire. `engine.rs` is not changed.
5. Tests:
   - `llm::tests::estimate_tokens_bytes_div_4`: `json!("abcd")` (6 bytes serialized) → 2; `json!({})` (2 bytes) → 1.
   - `llm::tests::context_preflight_rejects_before_request` (`#[tokio::test]`): `LocalModel` agent with `max_context_tokens: 10` and an inference whose `endpoint_url` is `http://127.0.0.1:9` (nothing listens there); `run_turn` → `Error::Agent` whose message starts `"prompt is about "` and contains `"over max_context_tokens 10"` (not `Error::Http`, so no request was sent).
   - `llm::tests::unmappable_tool_left_out_of_request`: tools `fs:read_file` and `fs:read.file`; the request's `tools` names are exactly `["fs__read_file", "submit_report"]`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn estimate_tokens' crates/orrery-core/src/llm.rs && ! grep -q 'unwrap_or_else(|_| format!("{}__{}"' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(llm::tests::(estimate_tokens_bytes_div_4|context_preflight_rejects_before_request|unmappable_tool_left_out_of_request)): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 43: Connect Only Referenced MCP Servers; Cap Hook History

* **Recommended Command:** `/goal`

Scope note: `build_engine` connects every configured MCP server, so one unused server that is down fails every run. `hook_results` grows by one entry per hook call for as long as the checkpoint lives (the Step 23 note).

```text
[STEP_ID]
STEP 43: engine.rs + checkpoint.rs — referenced_mcp_servers decides which servers build_engine connects (others get a notice); WorkflowCheckpoint::push_hook_result keeps the last 200

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
  - crates/orrery-core/src/checkpoint.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1225-1236 (§9.11.6; binding)
  - crates/orrery-core/src/checkpoint.rs:247-307 (HookResult, WorkflowCheckpoint, new)
  - crates/orrery-core/src/engine.rs run_hook (the hook_results.push), build_engine (the connect loop and the unknown-server check)
  - crates/orrery-core/src/config.rs HooksConfig, validate_concrete_tool_ref
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. WorkflowCheckpoint's serde shape is unchanged (old state files load).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub fn estimate_tokens' crates/orrery-core/src/llm.rs && grep -q 'state.hook_results.push(' crates/orrery-core/src/engine.rs && sed -n 1225p $S | grep -q '^#### 9.11.6 '

[MUTATION_SPEC]
1. checkpoint.rs: `pub const MAX_HOOK_RESULTS: usize = 200;` and `WorkflowCheckpoint::push_hook_result` per §9.11.6.
2. engine.rs: `run_hook` calls `state.push_hook_result(HookResult { .. })`.
3. engine.rs: `pub fn referenced_mcp_servers(project: &ProjectConfig, roles: &[RoleConfig]) -> BTreeSet<String>` per §9.11.6.
4. engine.rs: `build_engine` connects only servers in that set and emits the §9.11.6 notice for each other server. Keep the unknown-server check as it is.
5. Tests:
   - `checkpoint::tests::hook_results_capped`: push 205 results with `step_number` 1..=205 → `len() == 200` and `hook_results[0].step_number == 6`.
   - `engine::tests::referenced_servers_from_stages_gates_hooks`: stage roles allow `fs:read_file` and `git:*`; an unstaged role allows `web:fetch`; `gate_tools = ["cargo:test"]`; `on_step_pass.tool = "notify:send"` → `{"cargo", "fs", "git", "notify"}` (no `"web"`).
   - `engine::tests::build_engine_skips_unused_server` (`#[tokio::test]`): servers `fs` and `unused` in config; the `MockMcpConnector` knows only `fs`; roles reference only `fs` → `build_engine` is `Ok` (it was `Err` before this step).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub const MAX_HOOK_RESULTS: usize = 200' crates/orrery-core/src/checkpoint.rs && grep -q 'push_hook_result(' crates/orrery-core/src/engine.rs && ! grep -q 'state.hook_results.push(' crates/orrery-core/src/engine.rs && grep -q 'pub fn referenced_mcp_servers' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(checkpoint::tests::hook_results_capped|engine::tests::(referenced_servers_from_stages_gates_hooks|build_engine_skips_unused_server)): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 44: Approve on a Halted Step-Pass Hook Re-runs the Hook Only

* **Recommended Command:** `/boost`

Scope note: the Step 23 note. Today a `Halt` from `on_step_pass` returns a passed step to `AwaitingOperator`, and Approve restarts the orchestrator turn, so agents redo finished work. The operator decided 2026-11-15 that Approve re-runs the hook only. `MockMcpTransport` results are fixed per tool, so the "hook passes after approve" test uses a second engine on the same project dir with a succeeding transport, like a CLI resume.

```text
[STEP_ID]
STEP 44: engine.rs — AwaitingContext::StepPassHook; Approve re-runs on_step_pass without agent turns (loop in complete_step_pass), Reject restarts the orchestrator turn; resume detects it by awaiting_reason

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1237-1243 (§9.11.7; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1006-1044 (§9.8 operator decisions, resume)
  - crates/orrery-core/src/engine.rs: PASS_CHECK_AWAITING_REASON (36), AwaitingContext (222), run() AwaitingOperator resume branch (~403-476), enter_awaiting_operator, apply_operator_decision, complete_step_pass, run_hook's Halt reason
  - crates/orrery-core/src/engine.rs tests step_pass_hook_runs_after_pass and halt_hook_failure_awaits_operator (helpers test_context, attach_mock_driver, script_passing_step)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. PassCheck and HaltOrEscalation behaviour is unchanged for every other awaiting reason.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub fn referenced_mcp_servers' crates/orrery-core/src/engine.rs && ! grep -q 'StepPassHook' crates/orrery-core/src/engine.rs && sed -n 1237p $S | grep -q '^#### 9.11.7 '

[MUTATION_SPEC]
1. engine.rs: `const STEP_PASS_HOOK_AWAITING_REASON: &str = "hook step_pass failed";` and `AwaitingContext::StepPassHook`. `complete_step_pass` awaits with that reason and context on a `Halt` from `on_step_pass`.
2. engine.rs: `apply_operator_decision`: `(StepPassHook, Approve)` → `AwaitResolution::PassStep` with `retry_count` unchanged and the step status left for `complete_step_pass` to set; `(StepPassHook, Reject { feedback })` → exactly the `HaltOrEscalation` reject arm.
3. engine.rs: `complete_step_pass` is a `loop`: on a `Halt`, `PassStep` goes round again (re-runs the hook), `ContinueOrchestrator` → `StepPassOutcome::ContinueRound`, `HaltRun` → `FinishedRun`.
4. engine.rs: in `run`'s resume branch, `awaiting_reason == STEP_PASS_HOOK_AWAITING_REASON` → `StepPassHook`, checked before the `PassCheck` condition.
5. Tests (engine::tests):
   - `step_pass_hook_halt_approve_reruns_hook_only` (`#[tokio::test]`): run 1 with `on_step_pass = git:commit` (Halt) failing (`isError: true`) and `wait_for_operator: false` → `AwaitingOperator { reason: "hook step_pass failed" }`. Set `operator_decision = Some(Approve)` on the saved checkpoint. Run 2 on the same dir with a succeeding `commit` and a fresh `MockAgentDriver` with no scripts → `Completed { steps_passed: 1 }`, run 2's driver has no invocations, run 2's transport saw exactly one `commit` call, step 1 is `Passed`.
   - `step_pass_hook_halt_reject_reruns_orchestrator` (`#[tokio::test]`): same run 1; decision `Reject { feedback: "tag missing" }`; run 2 scripted with `script_passing_step` → the first orchestrator invocation's `user_prompt` contains `"operator rejected: tag missing"`.
   - `step_pass_hook_halt_approve_while_waiting` (`#[tokio::test]`): `wait_for_operator: true`, the hook always fails; after the first `EngineEvent::AwaitingOperator`, send `Approve`; wait for the second `AwaitingOperator`; the transport saw 2 `commit` calls, and the driver's invocation count did not change between the two; cancel the token and await the run.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'STEP_PASS_HOOK_AWAITING_REASON' crates/orrery-core/src/engine.rs && grep -q 'AwaitingContext::StepPassHook' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(step_pass_hook_halt_approve_reruns_hook_only|step_pass_hook_halt_reject_reruns_orchestrator|step_pass_hook_halt_approve_while_waiting): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 45: CLI Error Causes, Status Hint, Log Follower

* **Recommended Command:** `/goal`

Scope note: the Step 36 notes. `main.rs` prints `{err}` only, so every `Error::Io` loses its cause (`status` before `ingest` prints just `I/O error at <path>`). `logs --follow` re-reads all log files every 500 ms, makes a new `ctrl_c()` future each loop, and stops printing once rotation keeps the line count flat.

```text
[STEP_ID]
STEP 45: commands.rs + main.rs + stream_log.rs — render_error prints the source chain; status hints at ingest; logs --follow uses LogFollower and one pinned ctrl_c; agent show uses AGENT_CLI_GUARDRAIL_NOTE

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/commands.rs
  - crates/orrery-cli/src/main.rs
  - crates/orrery-core/src/stream_log.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1244-1260 (§9.11.8; binding)
  - crates/orrery-cli/src/commands.rs:420-427 (agent show guardrail), 820-902 (dispatch_status), 904-938 (dispatch_logs)
  - crates/orrery-cli/src/main.rs:40-73
  - crates/orrery-core/src/stream_log.rs tail_log, LOG_FILE
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Exit codes and the §9.10 output formats are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'AwaitingContext::StepPassHook' crates/orrery-core/src/engine.rs && grep -q 'pub const AGENT_CLI_GUARDRAIL_NOTE' crates/orrery-core/src/config.rs && ! grep -q 'LogFollower' crates/orrery-core/src/stream_log.rs && sed -n 1244p $S | grep -q '^#### 9.11.8 '

[MUTATION_SPEC]
1. commands.rs: `pub fn render_error(err: &Error) -> String` per §9.11.8; main.rs prints it at both error sites.
2. commands.rs: `dispatch_status` returns the §9.11.8 `plan_path` validation error when the resolved plan isn't a regular file.
3. stream_log.rs: `LogFollower` with `new` and `poll` per §9.11.8.
4. commands.rs: `dispatch_logs --follow` per §9.11.8 (tail, then `LogFollower::new`, pinned `ctrl_c`, 500 ms sleep, print `poll()`).
5. commands.rs: `agent show` writes `orrery_core::config::AGENT_CLI_GUARDRAIL_NOTE`; the literal is gone.
6. Tests:
   - `stream_log::tests::follower_reads_appended_lines`: write `"a\n"` to `live_stream.log`, `new` (positioned at end), append `"b\nc\n"` → `poll() == ["b", "c"]`, then `poll()` is empty.
   - `stream_log::tests::follower_survives_rotation`: `new` on `"a\n"`; append `"b\n"`; rename `live_stream.log` to `live_stream.log.1`; write a new `live_stream.log` with `"c\n"` → `poll() == ["b", "c"]`.
   - `stream_log::tests::follower_keeps_partial_line`: `new` on an empty file; append `"par"` → `poll()` empty; append `"tial\n"` → `poll() == ["partial"]`.
   - `commands::tests::render_error_includes_source`: `Error::Io { path: "plan.md".into(), source: io::Error::new(io::ErrorKind::NotFound, "missing") }` → the string contains `"plan.md"` and `"missing"`.
   - `commands::tests::status_before_ingest_hints_ingest` (`#[tokio::test]`): `init` in a `TempDir`, then `status` → `Err(Error::Validation { field, message })` with `field == "plan_path"` and `message` containing `"orrery ingest"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn render_error' crates/orrery-cli/src/commands.rs && grep -q 'render_error(&err)' crates/orrery-cli/src/main.rs && grep -q 'tokio::pin!(ctrl_c)' crates/orrery-cli/src/commands.rs && ! grep -q 'tail_log(&log_dir, usize::MAX)?.len()' crates/orrery-cli/src/commands.rs && grep -q 'AGENT_CLI_GUARDRAIL_NOTE' crates/orrery-cli/src/commands.rs && grep -q 'pub struct LogFollower' crates/orrery-core/src/stream_log.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^stream_log::tests::(follower_reads_appended_lines|follower_survives_rotation|follower_keeps_partial_line): test$')" -eq 3 && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(render_error_includes_source|status_before_ingest_hints_ingest): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 46: TUI Engine Controller Never Blocks the Render Loop

* **Recommended Command:** `/boost`

Scope note: `handle(Run)` awaits `build_engine` (every MCP connect) on the render loop, and `handle(Interrupt)` awaits the engine task, then the forwarder. The forwarder's `send().await` into the bounded stream channel can block while nothing drains it, which deadlocks the TUI on Interrupt. Existing bridge tests that call `handle(Interrupt)` and then check the checkpoint (`interrupt_cancels_and_saves_checkpoint`, `run_action_starts_engine_status_running`) call `controller.shutdown(&mut app).await` after it.

```text
[STEP_ID]
STEP 46: bridge.rs — Run spawns make_backends + build_engine + run in one task; Interrupt only cancels; stream forwarding uses try_send; operator decisions go through a controller-owned channel; EngineController::shutdown drains and waits (30 s) at TUI exit

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1261-1267 (§9.11.9; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:574-579 (§6.5)
  - crates/orrery-tui/src/bridge.rs:97-330 (EngineController), 332-375 (drain_remaining), 469-574 (run_tui), 575- (tests)
  - crates/orrery-tui/src/app.rs:231-306 (apply_engine_event; RunFinished(Interrupted) sets Idle)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `EngineController::new`, `handle`, `step` and `run_tui` keep their signatures.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub struct LogFollower' crates/orrery-core/src/stream_log.rs && ! grep -q 'pub async fn shutdown' crates/orrery-tui/src/bridge.rs && sed -n 1261p $S | grep -q '^#### 9.11.9 '

[MUTATION_SPEC]
1. bridge.rs: `make_backends` stored as `Arc<dyn Fn() -> Result<Backends> + Send + Sync>` (`Arc::from(box)` in `new`).
2. bridge.rs: `handle(Run)` per §9.11.9: create the operator channel, then spawn one task that runs `make_backends()`, `build_engine`, the subscriptions, the event forwarding and `engine.run(RunOptions { wait_for_operator: true, .. }, child_token)`. Set `app.status = Running` before returning. No `.await` on engine work in `handle(Run)`.
3. bridge.rs: stream forwarding and the task's error notice use `try_send` with the dropped-count notice of §9.11.9; engine events keep `send().await`.
4. bridge.rs: `handle(Interrupt)` cancels and sets `status_message = Some("Stopping…".into())`; nothing else. `Approve` / `Reject` use `try_send` on the controller's operator channel.
5. bridge.rs: `pub async fn shutdown(&mut self, app: &mut App)` per §9.11.9; `run_tui` calls it after the loop, before returning.
6. Tests (bridge::tests):
   - `run_build_failure_reported_via_poll` (`#[tokio::test]`): `make_backends` returns `Err(Error::Validation { field: "x".into(), message: "no backends".into() })`; `handle(&Run, ..)` returns `Ok(())` and `app.status == Running`; poll `poll_finished` (with `tokio::time::sleep(10 ms)` between, at most 2 s) until it returns `true`; then `app.status == Error` and `status_message` contains `"no backends"`.
   - `interrupt_returns_without_waiting` (`#[tokio::test]`): mock driver with `set_delay(Duration::from_secs(10))`; after `Run` and the first `RoundStarted` event, `tokio::time::timeout(Duration::from_millis(100), controller.handle(&Interrupt, &mut app))` completes; then `shutdown` completes within 5 s and the saved checkpoint's step 1 is `InProgress`.
   - Update `interrupt_cancels_and_saves_checkpoint` and any other test that relied on `Interrupt` awaiting the task to call `shutdown` after it. No assertion is weakened.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub async fn shutdown' crates/orrery-tui/src/bridge.rs && grep -q 'controller.shutdown(&mut app).await' crates/orrery-tui/src/bridge.rs && grep -q 'try_send' crates/orrery-tui/src/bridge.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^bridge::tests::(run_build_failure_reported_via_poll|interrupt_returns_without_waiting): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 47: TUI Operator Answers in Every Mode and After Restart

* **Recommended Command:** `/boost`

Scope note: `approve_visible()` requires `GateAndOperator`, so in `Agents` mode (the default 3-stage workflow) a TUI user can't answer an escalation, exhausted retries or a `Halt` hook. A step left awaiting by `orrery run` also shows no Approve/Reject until Run is pressed, and Approve then has no engine to talk to. `approve_hidden_unless_gate_and_operator` is replaced, not weakened: its new form asserts the new rule. The same goes for `widgets::tests::approve_reject_only_when_awaiting_gate_and_operator` (added 2026-11-16 after the first run halted on it).

```text
[STEP_ID]
STEP 47: app.rs + bridge.rs + widgets.rs — approve_visible = awaiting_operator in every mode; load_initial_app restores the awaiting state; Approve/Reject without a running engine save operator_decision and start the engine

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/bridge.rs
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1268-1272 (§9.11.10; binding)
  - crates/orrery-tui/src/app.rs:204-207 (approve_visible), 1532-1575 (approve_hidden_unless_gate_and_operator)
  - crates/orrery-tui/src/widgets.rs:1107-1133 (approve_reject_only_when_awaiting_gate_and_operator)
  - crates/orrery-tui/src/bridge.rs load_initial_app, EngineController::handle (Approve, Reject, Run)
  - crates/orrery-cli/src/commands.rs approve/reject handlers (the same checkpoint write)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. AppAction and Modal are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub async fn shutdown' crates/orrery-tui/src/bridge.rs && grep -q 'fn approve_hidden_unless_gate_and_operator' crates/orrery-tui/src/app.rs && sed -n 1268p $S | grep -q '^#### 9.11.10 '

[MUTATION_SPEC]
1. app.rs: `approve_visible` returns `self.awaiting_operator`. Drop the now-unused imports.
2. app.rs: rename `approve_hidden_unless_gate_and_operator` to `approve_visible_whenever_awaiting`: with the default (`Agents`) config, `awaiting_operator = true` → visible, footer Approve → `[Approve]`, Reject opens `RejectFeedback`; `awaiting_operator = false` → hidden and both footer buttons do nothing.
3. bridge.rs: `load_initial_app` restores the awaiting state per §9.11.10.
4. bridge.rs: `handle(Approve | Reject)` with no running task per §9.11.10.
5. Tests (bridge::tests):
   - `initial_app_shows_awaiting_step`: a project whose saved checkpoint has step 1 `AwaitingOperator` with `awaiting_reason = Some("escalated")` → `load_initial_app` gives `status == AwaitingOperator`, `awaiting_operator`, `status_message == Some("escalated")`.
   - `approve_without_running_engine_resumes` (`#[tokio::test]`): that checkpoint plus a mock driver scripted to pass step 1; `handle(&Approve, ..)`; `shutdown` → the saved checkpoint has step 1 `Passed` and `operator_decision == None`.
   - `approve_without_awaiting_step_sets_message` (`#[tokio::test]`): a checkpoint with step 1 `Pending` → `handle(&Approve, ..)` is `Ok`, `status_message == Some("no step awaiting operator")`, no engine started.
6. widgets.rs (tests only; no non-test code changes): rename `approve_reject_only_when_awaiting_gate_and_operator` to `approve_reject_whenever_awaiting`. Keep its idle block (`GateAndOperator`, not awaiting → no `[Approve]`/`[Reject]`, `[Mouse: OFF]`) and its `GateAndOperator` + awaiting block (both shown). The `Agents` + awaiting block now asserts `[Approve]` and `[Reject]` are present. Add one block: `Agents`, `awaiting_operator = false`, `status = Idle` → neither shown.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'approve_hidden_unless_gate_and_operator' crates/orrery-tui/src/app.rs && ! sed -n '/pub fn approve_visible/,/^    }/p' crates/orrery-tui/src/app.rs | grep -q 'GateAndOperator' && grep -q 'no step awaiting operator' crates/orrery-tui/src/bridge.rs && ! grep -q 'approve_reject_only_when_awaiting_gate_and_operator' crates/orrery-tui/src/widgets.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(app::tests::approve_visible_whenever_awaiting|bridge::tests::(initial_app_shows_awaiting_step|approve_without_running_engine_resumes|approve_without_awaiting_step_sets_message)|widgets::tests::approve_reject_whenever_awaiting): test$')" -eq 5

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 48: TUI Cycles Entry, Loop Progress, Ingest Marker

* **Recommended Command:** `/goal`

Scope note: clicking `[Cycles]` does nothing (it routes to `Enter`, which has no Cycles arm), `[Passed: X/Y]` never shows Loop progress toward `cycle_count`, and the Ingest modal can't set the step marker (`orrery ingest --marker` can). `AppAction::IngestPlan(PathBuf)` stays as it is: the marker travels in `app.config`, which `IngestPlan` already parses with and saves, so `tui_action_parity` in the CLI crate still compiles.

```text
[STEP_ID]
STEP 48: app.rs + widgets.rs + bridge.rs — Modal::CyclesEntry opened by Enter/click on Cycles in Loop mode; Ingest modal with a marker field (Tab switches); App::run_passed drives [Passed: X/cycles] in Loop mode; failed ingest restores the saved marker

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/widgets.rs
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1273-1282 (§9.11.11; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1045-1120 (§9.9 key table and Modal)
  - crates/orrery-tui/src/app.rs:80-95 (Modal), 336-380 (text modals), 579-630 (handle_top_menu_key), 231-306 (apply_engine_event)
  - crates/orrery-tui/src/widgets.rs:151-200 (render_top_menu), 556-635 (render_modal)
  - crates/orrery-tui/src/bridge.rs EngineController::handle (IngestPlan, Run)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. AppAction is unchanged. Top-menu label widths are unchanged (layout.rs is not touched).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'fn approve_visible_whenever_awaiting' crates/orrery-tui/src/app.rs && ! grep -q 'CyclesEntry' crates/orrery-tui/src/app.rs && sed -n 1273p $S | grep -q '^#### 9.11.11 '

[MUTATION_SPEC]
1. app.rs: `Modal::CyclesEntry { input: String }` and `Modal::Ingest { input, marker, marker_focused }` with the key handling of §9.11.11; Enter/Space on Cycles in Loop mode opens `CyclesEntry`.
2. app.rs: `pub run_passed: usize` (0 in `new`), incremented on `StepStatusChanged { status: Passed }`.
3. widgets.rs: the two modals' rendering and the `[Passed: X/Y]` rule of §9.11.11.
4. bridge.rs: `handle(Run)` sets `app.run_passed = 0` when it starts a run; `IngestPlan` restores `app.config.step_marker` from the saved project when `from_file` fails.
5. Update existing tests that build `Modal::Ingest { input }` to the new shape (`marker` = the config's marker, `marker_focused: false`).
6. Tests:
   - `app::tests::cycles_entry_sets_cycles`: Loop mode, top menu index 2, `Enter` opens `CyclesEntry { input: "0" }`; `Backspace`, type `"12"`, `Enter` → `[SetCycles(12)]`, `config.cycle_count == 12`, modal closed.
   - `app::tests::cycles_entry_ignored_in_run_mode`: Run mode, index 2, `Enter` → `[]`, `modal == Modal::None`.
   - `app::tests::ingest_modal_edits_marker`: open Ingest, type `"plan.md"`, `Tab`, clear the marker with `Backspace`es, type `"### STEP "`, `Enter` → `[IngestPlan("plan.md")]` and `config.step_marker == "### STEP "`.
   - `app::tests::ingest_empty_marker_rejected`: marker cleared to `"   "` → `Enter` gives `[]`, modal still `Ingest`, `status_message == Some("step marker must not be empty")`.
   - `app::tests::run_passed_counts_passed_events`: two `StepStatusChanged { status: Passed }` events → `run_passed == 2`.
   - `widgets::tests::passed_counter_shows_loop_progress`: Loop mode, `cycle_count = 5`, `run_passed = 2` → the rendered top menu contains `"[Passed: 2/5]"`; Run mode → `"[Passed: <passed>/<total>]"` as before.
   - `bridge::tests::failed_ingest_restores_marker` (`#[tokio::test]`): saved marker `"## Step "`; set `app.config.step_marker = "@@ "` and handle `IngestPlan("missing.md")` → `Err`, and `app.config.step_marker == "## Step "`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'CyclesEntry' crates/orrery-tui/src/app.rs && grep -q 'marker_focused' crates/orrery-tui/src/widgets.rs && grep -q 'pub run_passed: usize' crates/orrery-tui/src/app.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(app::tests::(cycles_entry_sets_cycles|cycles_entry_ignored_in_run_mode|ingest_modal_edits_marker|ingest_empty_marker_rejected|run_passed_counts_passed_events)|widgets::tests::passed_counter_shows_loop_progress|bridge::tests::failed_ingest_restores_marker): test$')" -eq 7

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 49: TUI Settings Shows Warnings and Agent Details

* **Recommended Command:** `/goal`

Scope note: spec §4.1 says validation warnings show "in CLI/TUI", and §5.7.2 says the AgentCli guardrail note shows in the TUI agent details. Neither happens: Settings lists agent names only.

```text
[STEP_ID]
STEP 49: app.rs + widgets.rs — App::warnings refreshed on load and after config edits; Settings lists warnings and per-agent details with AGENT_CLI_GUARDRAIL_NOTE; Settings scrolls with Up/Down

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1283-1288 (§9.11.12; binding)
  - crates/orrery-tui/src/app.rs App::new, the config-edit arms that set status_message on Err, the Help/Settings modal keys (~428)
  - crates/orrery-tui/src/widgets.rs render_settings_modal (~637-705)
  - crates/orrery-core/src/config.rs ProjectConfig::validate (Vec<Warning>), Warning, AGENT_CLI_GUARDRAIL_NOTE
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Settings stays read-only.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'CyclesEntry' crates/orrery-tui/src/app.rs && ! grep -q 'settings_scroll' crates/orrery-tui/src/app.rs && sed -n 1283p $S | grep -q '^#### 9.11.12 '

[MUTATION_SPEC]
1. app.rs: `pub warnings: Vec<String>`, `pub settings_scroll: u16`, `pub fn refresh_warnings(&mut self)` per §9.11.12, called at the end of `new` and after each config edit that succeeds.
2. app.rs: Settings modal keys per §9.11.12 (Help keeps its keys).
3. widgets.rs: `render_settings_modal` per §9.11.12 (title, line order, detail lines, guardrail note in the alert style, wrap, scroll).
4. Tests:
   - `app::tests::warnings_refreshed_after_edit`: a config whose roles have no validator and `gate_tools` empty → `warnings` non-empty after `new`; set `validation_mode` to `Agents` through the same path the edits use → `refresh_warnings` runs and `warnings` changes accordingly (assert the exact count before and after).
   - `app::tests::settings_scroll_keys`: open Settings; `Down` ×3 → 3; `Up` → 2; `Esc` closes and resets to 0.
   - `widgets::tests::settings_shows_agent_details_and_guardrail`: one `AgentCli` agent (`image = "registry.example.com/agents/cli@sha256:0000"`) and one `LocalModel` → the rendered buffer contains `"image registry.example.com/agents/cli@sha256:0000"`, `"inference "` and the first 40 chars of `AGENT_CLI_GUARDRAIL_NOTE`.
   - `widgets::tests::settings_title_counts_warnings`: two warnings → the title contains `"2 warning(s)"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn refresh_warnings' crates/orrery-tui/src/app.rs && grep -q 'AGENT_CLI_GUARDRAIL_NOTE' crates/orrery-tui/src/widgets.rs && grep -q 'settings_scroll' crates/orrery-tui/src/widgets.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(app::tests::(warnings_refreshed_after_edit|settings_scroll_keys)|widgets::tests::(settings_shows_agent_details_and_guardrail|settings_title_counts_warnings)): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 50: Live Tests for CloudApi, AgentCli and a Real-Backends Run

* **Recommended Command:** `/goal`

Scope note: no live test covers `CloudApi` with a real keychain key, `CliContainerDriver` against real Docker, or `build_engine` over `Backends::real`. These are written and compiled only; the operator runs them (Rules: live-backend tests).

```text
[STEP_ID]
STEP 50: tests/live_llm.rs, tests/live_docker.rs, tests/live_engine.rs (NEW) — live_cloud_api_turn, live_cli_driver_reads_report, live_engine_run_with_real_backends; Cargo [[test]] entry for live_engine

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/tests/live_llm.rs
  - crates/orrery-core/tests/live_docker.rs
  - crates/orrery-core/tests/live_engine.rs (NEW)
  - crates/orrery-core/Cargo.toml (one [[test]] entry only)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1289-1294 (§9.11.13; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:621-644 (§8: live-test rules; a missing var panics with a clear message)
  - crates/orrery-core/tests/live_llm.rs (live_single_turn, the pattern to copy), crates/orrery-core/tests/live_docker.rs
  - crates/orrery-core/src/config.rs ConfigStore (init_project, save_project, save_agent), AgentBackend
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No live test runs in the default gate.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub fn refresh_warnings' crates/orrery-tui/src/app.rs && test ! -e crates/orrery-core/tests/live_engine.rs && sed -n 1289p $S | grep -q '^#### 9.11.13 '

[MUTATION_SPEC]
1. Cargo.toml: `[[test]]` `name = "live_engine"`, `required-features = ["live-backends"]`, after `live_llm`.
2. live_llm.rs `live_cloud_api_turn`: as `live_single_turn`, with a `CloudApi` agent (`endpoint_url` = `ORRERY_LIVE_CLOUD_URL`, `model` = `ORRERY_LIVE_CLOUD_MODEL`, `max_context_tokens: 16384`, `keychain_service: "orrery.test.cloud"`, `keychain_account: "testuser"`) and `OsKeyringStore::new()` as the secret store.
3. live_docker.rs `live_cli_driver_reads_report`: `ORRERY_LIVE_IMAGE`; `CliContainerDriver::new(Arc::new(BollardContainerBackend::connect()?), Arc::new(InMemorySecretStore::new()), tempdir)`; agent `AgentCli { image, command: ["sh", "-c", "cat >/dev/null; printf 'status = \"Complete\"\\nsummary = \"live cli\"\\n' > /orrery/out/report.toml"], workspace_mount: None, memory_limit_mb: 256, timeout_secs: 120, no keychain, no secret_env }`; an Implementer role → report `status == Complete`, `summary == "live cli"`; afterwards `inspect(cli_container_name(..)) == ContainerState::Missing`.
4. live_engine.rs `live_engine_run_with_real_backends` per §9.11.13: `ConfigStore::new(tmp, None)`, `init_project("live")`, write `plan.md` = `"## Step 1: trivial\nCall submit_report now.\n"`, set `plan_path`, `max_step_retries = 1`, one `External` inference (`ORRERY_LIVE_LLM_URL`, trimmed as `live_single_turn` does), one `LocalModel` agent `live-lm` on all three stages; `build_engine(&store, Backends::real(tmp)?)`; `tokio::time::timeout(600 s, engine.run(RunOptions { wait_for_operator: false, ..Default::default() }, CancellationToken::new()))`; `Ok(Ok(_))` passes, anything else panics with the error.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo clippy --workspace --all-targets --features orrery-core/live-backends --locked -- -D warnings && cargo test --workspace --locked && cargo test --workspace --locked --features orrery-core/live-backends --no-run && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn live_cloud_api_turn' crates/orrery-core/tests/live_llm.rs && grep -q 'fn live_cli_driver_reads_report' crates/orrery-core/tests/live_docker.rs && grep -q 'fn live_engine_run_with_real_backends' crates/orrery-core/tests/live_engine.rs && grep -q 'name = "live_engine"' crates/orrery-core/Cargo.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 51: Operator README

* **Recommended Command:** `/goal`

Scope note: the repo has the spec and this plan, and nothing an operator reads first. The README describes what exists after Step 50, so it is the last step.

```text
[STEP_ID]
STEP 51: README.md (NEW) — requirements, build, quickstart, TUI keys, .orrery layout, security notes, live tests

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md (NEW)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1295-1296 (§9.11.14; binding)
  - ORRERY_TECHNICAL_SPECIFICATION.md:125-295 (§4 layout and schemas), 559-573 (§6.4 keys), 581-620 (§7 CLI), 621-644 (§8), 414-416 (§5.7.2)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No host paths, real hostnames or real accounts (§8 fixtures rule).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'fn live_engine_run_with_real_backends' crates/orrery-core/tests/live_engine.rs && test ! -e README.md && sed -n 1295p $S | grep -q '^#### 9.11.14 '

[MUTATION_SPEC]
1. README.md with these `##` sections, in order: `Requirements`, `Build`, `Quickstart`, `TUI keys`, `Project layout`, `Security`, `Live-backend tests`. Content per §9.11.14; every command is one that §7 lists, with flags as §7 spells them.
2. Quickstart uses `my-service`, `coder-14b`, `http://127.0.0.1:8080` and `local-coder` (the §4 examples), and ends with `orrery status`.
3. `Live-backend tests` includes the `live_docker` setup from "User Step: LIVE-1" verbatim: the `busybox:1.37` pull, the `docker create --name orrery-live-test ...` line with `trap exit TERM`, and why the trap is there.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && test "$(grep -cE '^## (Requirements|Build|Quickstart|TUI keys|Project layout|Security|Live-backend tests)$' README.md)" -eq 7 && grep -q 'orrery-core/live-backends' README.md && grep -q 'orrery init' README.md && grep -q 'trap exit TERM' README.md && grep -q 'ORRERY_LIVE_CONTAINER=orrery-live-test' README.md && ! grep -qE '/(home|srv|Users|root)/' README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase E — parked fixes and doc accuracy (Steps 52–57)

**Phase goal (frozen until the phase ends):** fix the six parked Phase D findings the operator picked (2026-11-16: the zeroized Bearer copy, hidden MCP tools, `logs --follow` on split UTF-8, log write errors, the TUI operator forwarder, Loop progress after Approve/Reject), and make the README state only what has been verified, platform support above all. Design: spec §9.12 (`ORRERY_TECHNICAL_SPECIFICATION.md:1298-1328`).

Written 2026-11-16 against the Step 51 tree (`8ed077a`). Line numbers in `READ_ONLY_REFS` are from that tree. Steps 54 and 55 both edit `stream_log.rs`, so Step 55 names functions as well as lines.

**Decisions the contract leaves open** (settled here, not by the executor):
- Platform: Linux x86_64 is the only tested target. macOS and Windows are planned but not in this phase; docs say "not supported yet" (§9.12.1, operator 2026-11-16).
- A log write error is reported once per `kept_error` episode: once ever in production, where nothing calls `flush()`, and again after each `flush()` in tests (§9.12.5).
- Step 52 adds no test: zeroization on drop can't be observed from safe code. `bearer_only_for_cloud_api` keeps the header value covered.

### STEP 52: Zeroized Bearer Header Copy

* **Recommended Command:** `/goal`

Scope note: Parked from Step 40. `auth_header_value` formats `"Bearer {key}"` into a plain `String` that is dropped without being wiped.

```text
[STEP_ID]
STEP 52: llm.rs — auth_header_value builds the Bearer string in zeroize::Zeroizing<String>

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1306-1307 (§9.12.2; binding)
  - crates/orrery-core/src/llm.rs:611-633 (auth_header_value), the test bearer_only_for_cloud_api
  - crates/orrery-core/Cargo.toml (zeroize is already a dependency)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The auth_header_value signature, its error mapping and set_sensitive(true) stay as they are. No test is added or changed.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'Zeroizing' crates/orrery-core/src/llm.rs && grep -q 'from_str(&format!("Bearer {}", secret.expose()))' crates/orrery-core/src/llm.rs && sed -n 1306p $S | grep -q '^#### 9.12.2 '

[MUTATION_SPEC]
1. llm.rs auth_header_value, CloudApi arm: `let bearer = zeroize::Zeroizing::new(format!("Bearer {}", secret.expose()));` then `reqwest::header::HeaderValue::from_str(&bearer)` with today's `map_err`. Nothing else changes.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'Zeroizing::new(format!("Bearer {}", secret.expose()))' crates/orrery-core/src/llm.rs && ! grep -q 'from_str(&format!("Bearer' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -c '^llm::tests::bearer_only_for_cloud_api: test$')" -eq 1

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 53: Report Hidden MCP Tools

* **Recommended Command:** `/goal`

Scope note: Parked from Step 42. A `<server>:*` role pattern silently drops a tool whose name can't map to a function name, so the operator never learns it's unavailable.

```text
[STEP_ID]
STEP 53: mcp.rs + engine.rs — McpGatekeeper::catalog accessor; build_engine emits one notice per unmappable catalog tool

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/mcp.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1309-1311 (§9.12.3; binding)
  - crates/orrery-core/src/mcp.rs:122-198 (McpGatekeeper, refresh_catalog, is_tool_allowed, tools_for_role), 270-290 (MockMcpTransport::new, with_tool), 656-674 (MockMcpConnector)
  - crates/orrery-core/src/config.rs:1269-1285 (format_mapped_tool_name), 1341-1361 (allowed chars [A-Za-z0-9_-])
  - crates/orrery-core/src/engine.rs:1993-2025 (build_engine connect loop through refresh_catalog), 5550-5595 (test build_engine_skips_unused_server, the pattern to copy)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. is_tool_allowed, tools_for_role and the catalog field stay as they are.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'pub fn catalog(&self)' crates/orrery-core/src/mcp.rs && grep -q 'gatekeeper.refresh_catalog().await?;' crates/orrery-core/src/engine.rs && sed -n 1309p $S | grep -q '^#### 9.12.3 '

[MUTATION_SPEC]
1. mcp.rs: `impl McpGatekeeper` gains `pub fn catalog(&self) -> &[McpToolSchema] { &self.catalog }`.
2. engine.rs build_engine: right after `gatekeeper.refresh_catalog().await?;`, loop `for tool in gatekeeper.catalog()`; where `format_mapped_tool_name(&tool.server_id, &tool.name).is_err()`, `stream.emit(StreamEvent::notice(format!("MCP tool '{}:{}' is hidden: its name can't map to a function name", tool.server_id, tool.name)))?;`. Import `format_mapped_tool_name` from `crate::config` if it isn't already.
3. Tests:
   - `mcp::tests::catalog_returns_unfiltered_tools` (`#[tokio::test]`): register a `MockMcpTransport::new("fs")` with tools `read_file` and `read.file`; `refresh_catalog().await`; `catalog()` has 2 entries with names `["read_file", "read.file"]` in that order.
   - `engine::tests::build_engine_reports_hidden_tool` (`#[tokio::test]`): copy `build_engine_skips_unused_server`, with the coder role's `allowed_mcp_tools = vec!["fs:*".to_string()]`, only the `fs` server saved, and the `fs` mock having tools `read_file` and `read.file`. After `build_engine`, `engine.ctx.stream.recent(20)` has exactly 1 `SystemNotice` with text `"MCP tool 'fs:read.file' is hidden: its name can't map to a function name"`, and no event's text contains `"'fs:read_file' is hidden"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn catalog(&self) -> &\[McpToolSchema\]' crates/orrery-core/src/mcp.rs && grep -q "is hidden: its name can't map to a function name" crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(mcp::tests::catalog_returns_unfiltered_tools|engine::tests::build_engine_reports_hidden_tool): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 54: Byte-Safe Log Follower

* **Recommended Command:** `/goal`

Scope note: Parked from Step 45. If a `poll` lands in the middle of a multi-byte UTF-8 character, `read_to_string` fails with `InvalidData` and `orrery logs --follow` exits on an I/O error.

```text
[STEP_ID]
STEP 54: stream_log.rs — LogFollower.partial is Vec<u8>; complete lines decode with from_utf8_lossy

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/stream_log.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1313-1314 (§9.12.4; binding)
  - crates/orrery-core/src/stream_log.rs:334-437 (LogFollower, new, poll), 948-970 (test follower_keeps_partial_line, the pattern to copy)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. LogFollower::new and poll keep their signatures; the rotation and inode logic in poll stays as it is. LogWriter and LiveStreamHub are untouched (Step 55).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '    partial: String,' crates/orrery-core/src/stream_log.rs && sed -n 1313p $S | grep -q '^#### 9.12.4 '

[MUTATION_SPEC]
1. stream_log.rs: `LogFollower.partial: Vec<u8>`; both constructors in `new` use `Vec::new()`.
2. poll: both `file.read_to_string(&mut self.partial)` calls become `file.read_to_end(&mut self.partial)` with the same error mapping.
3. poll line split: `while let Some(pos) = self.partial.iter().position(|&b| b == b'\n')`; take `let raw: Vec<u8> = self.partial.drain(..=pos).collect();`, decode `String::from_utf8_lossy(&raw[..pos])`, trim a trailing `'\r'` as now, and push it as an owned `String`.
4. Test `stream_log::tests::follower_handles_split_utf8`: copy `follower_keeps_partial_line`; append `b"first\nsplit \xC3"` → `poll()` is `Ok(vec!["first".to_string()])`; append `b"\xA9 done\n"` → `poll()` is `Ok(vec!["split é done".to_string()])`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '    partial: Vec<u8>,' crates/orrery-core/src/stream_log.rs && ! grep -q 'read_to_string(&mut self.partial)' crates/orrery-core/src/stream_log.rs && grep -q 'from_utf8_lossy' crates/orrery-core/src/stream_log.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -c '^stream_log::tests::follower_handles_split_utf8: test$')" -eq 1

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 55: Surface Live-Stream Log Write Errors

* **Recommended Command:** `/goal`

Scope note: Parked from Step 41. `LogWriter` keeps a write error only for `flush()`, and nothing in production calls `flush()`, so a full disk or a permissions error is never seen.

```text
[STEP_ID]
STEP 55: stream_log.rs — LogWriter shares its first write error with the hub; the next emit broadcasts one Error event

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/stream_log.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1316-1319 (§9.12.5; binding), 1202-1215 (§9.11.4)
  - crates/orrery-core/src/stream_log.rs (8ed077a lines; Step 54 edits only LogFollower, below these): 29-49 (StreamEvent, notice), 74-121 (LogWriter, record_error, write_line), 123-232 (LiveStreamHub, new, emit), 845-862 (test flush_reports_write_error, the pattern to copy)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The signatures of emit, flush and LiveStreamHub::new stay as they are, and so does flush's behavior. The Error event is never sent to the writer.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '    partial: Vec<u8>,' crates/orrery-core/src/stream_log.rs && ! grep -q 'write_error: Arc<Mutex' crates/orrery-core/src/stream_log.rs && sed -n 1316p $S | grep -q '^#### 9.12.5 '

[MUTATION_SPEC]
1. stream_log.rs: `LogWriter` gains `shared_error: Arc<Mutex<Option<String>>>`. In `record_error`, inside `if self.kept_error.is_none()`, after setting `kept_error`, also set the shared slot to the same message: `if let Ok(mut slot) = self.shared_error.lock() { *slot = Some(msg.clone()); }`. A poisoned lock here is skipped, because the writer thread has no caller to return an error to.
2. `LiveStreamHub` gains `write_error: Arc<Mutex<Option<String>>>`. `new` creates it, gives a clone to the writer as `shared_error`, and stores it.
3. emit: after `let _ = self.sender.send(event);`, take the slot (poisoned lock → `Error::Security { message: "LiveStreamHub lock poisoned".into() }`). On `Some(msg)`, build `StreamEvent { timestamp: Utc::now(), step_number: None, stage_index: None, agent_id: None, kind: StreamEventKind::Error, text: self.redactor.redact(&format!("live stream log write failed: {msg}"))? }`, push it to the ring with the same capacity rule as the main event, and broadcast it. Don't send it to the writer.
4. Test `stream_log::tests::write_error_broadcasts_once`: copy `flush_reports_write_error`'s setup (directory at `LOG_FILE`). Emit notice "a"; `hub.flush()` is `Err` (this also syncs with the writer); emit notice "b"; `hub.recent(20)` has exactly 1 event with `kind == StreamEventKind::Error` whose text starts with `"live stream log write failed: "`.
5. `flush_reports_write_error` stays unchanged and passing.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'shared_error: Arc<Mutex<Option<String>>>' crates/orrery-core/src/stream_log.rs && grep -q 'write_error: Arc<Mutex<Option<String>>>' crates/orrery-core/src/stream_log.rs && grep -q 'live stream log write failed: {msg}' crates/orrery-core/src/stream_log.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^stream_log::tests::(write_error_broadcasts_once|flush_reports_write_error): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 56: TUI Operator Forwarder and Loop Progress Reset

* **Recommended Command:** `/goal`

Scope note: Parked from Steps 46 and 48. The run task's `eng_op_tx.send(dec).await` can stall the same `select!` that polls `engine.run`. And `run_passed` resets only on `Run`, so a run started by Approve or Reject overstates `[Passed: X/cycles]`.

```text
[STEP_ID]
STEP 56: bridge.rs — forward_operator_decision uses try_send with a dropped notice; run_passed reset moves into start_run

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1321-1323 (§9.12.6; binding)
  - crates/orrery-tui/src/bridge.rs:224-300 (start_run and the run task's select!), 365-371 (handle Run), 383-389 (the existing "operator decision dropped" message), 405-440 (flush_dropped_notice, forward_stream_event: helper style to copy), 1529-1641 (test approve_without_running_engine_resumes)
  - crates/orrery-core/src/engine.rs:338-340 (operator_sender returns tokio::sync::mpsc::Sender<OperatorDecision>)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other select! arm changes; the 8-slot channel sizes stay as they are.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'let _ = eng_op_tx.send(dec).await;' crates/orrery-tui/src/bridge.rs && ! grep -q 'fn forward_operator_decision' crates/orrery-tui/src/bridge.rs && sed -n 1321p $S | grep -q '^#### 9.12.6 '

[MUTATION_SPEC]
1. bridge.rs: add a free function `fn forward_operator_decision(eng_op_tx: &mpsc::Sender<OperatorDecision>, stream_tx: &mpsc::Sender<StreamEvent>, dec: OperatorDecision)` next to `flush_dropped_notice`. It matches `eng_op_tx.try_send(dec)`: `Ok(())` and `Err(Closed(_))` do nothing; `Err(Full(_))` runs `let _ = stream_tx.try_send(StreamEvent::notice("operator decision dropped: channel full"));`.
2. The run task's `Some(dec) =>` arm becomes `forward_operator_decision(&eng_op_tx, &stream_tx, dec);` with no `.await`.
3. Move `app.run_passed = 0;` from `handle(AppAction::Run)` into `start_run`, directly after `app.awaiting_operator = false;`.
4. Tests (in `mod tests`):
   - `forward_operator_decision_delivers` (`#[tokio::test]`): `mpsc::channel(1)` for each of the operator and stream channels; call once with `Approve`; the operator receiver gets `Approve`, and `stream_rx.try_recv()` is `Err`.
   - `forward_operator_decision_full_sends_notice` (`#[tokio::test]`): fill the 1-slot operator channel with `Approve`, then call with `Reject { feedback: "x".into() }`; the stream receiver gets one `SystemNotice` with text `"operator decision dropped: channel full"`, and the operator channel still holds only the first `Approve`.
   - `approve_without_running_engine_resumes`: set `app.run_passed = 5;` right after `load_initial_app(..)`, and at the end assert `app.run_passed == 1`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'eng_op_tx.send(dec).await' crates/orrery-tui/src/bridge.rs && grep -q 'fn forward_operator_decision' crates/orrery-tui/src/bridge.rs && test "$(grep -c 'app.run_passed = 0;' crates/orrery-tui/src/bridge.rs)" -eq 1 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^bridge::tests::(forward_operator_decision_delivers|forward_operator_decision_full_sends_notice|approve_without_running_engine_resumes): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 57: README States Only What Is Verified

* **Recommended Command:** `/goal`

Scope note: Checked 2026-11-16 against the code and the live-test record, the README claims more than has been verified. It lists aarch64 as supported, but only `cargo deny` sees that target. It lists rootless Docker and Podman, which have never been tested. It gives the Rust version as "stable supporting Edition 2024", while the workspace pins `rust-version = "1.99.1"`. And it says arrow keys scroll Help, which doesn't scroll (`app.rs` `Modal::Help` handles only `Esc`/`Enter`/`q`).

```text
[STEP_ID]
STEP 57: README.md — platform, Rust and Docker lines match §9.12.1; TUI key rows match the Help/Settings modal code

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1300-1304 (§9.12.1), 1325-1328 (§9.12.7; binding)
  - README.md:5-12 (Requirements), 73-90 (TUI keys)
  - Cargo.toml:7-8 (edition, rust-version), deny.toml:35 (targets)
  - crates/orrery-tui/src/app.rs:505-535 (Modal::Help and Modal::Settings key handling)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The seven `##` sections, the Quickstart, Project layout, Security and Live-backend tests stay word for word. No host paths, real hostnames or real accounts.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'aarch64-unknown-linux-gnu' README.md && grep -q 'Podman' README.md && sed -n 1325p $S | grep -q '^#### 9.12.7 '

[MUTATION_SPEC]
1. Requirements, the OS line: Linux on x86_64 (`x86_64-unknown-linux-gnu`) is the tested platform. `aarch64-unknown-linux-gnu` is dependency-checked by `cargo deny` only and is untested. macOS and Windows are not supported yet (planned).
2. Requirements, the Rust line: "Rust 1.99.1 or newer (workspace `rust-version`), edition 2024."
3. Requirements, the Docker line: Docker Engine (used by the live-backend tests). Orrery honors `DOCKER_HOST`; rootless Docker and Podman are untested.
4. TUI keys: the arrow-key row says arrows scroll the Settings modal (not Help). The `Esc` row, or a new row, says that in Help and Settings, `Esc`, `Enter` or `q` close the modal.
5. No other line changes.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && test "$(grep -cE '^## (Requirements|Build|Quickstart|TUI keys|Project layout|Security|Live-backend tests)$' README.md)" -eq 7 && grep -q '1.99.1' README.md && grep -qi 'macOS and Windows are not supported yet' README.md && grep -qi 'untested' README.md && ! grep -qE 'modal \(`Settings`, `Help`\)' README.md && grep -q 'trap exit TERM' README.md && ! grep -qE '/(home|srv|Users|root)/' README.md && test "$(git diff --numstat -- README.md | awk '{print $1}')" -le 8

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase F — README keys and live verification (Step 58, User Step LIVE-2)

**Phase goal (frozen until the phase ends):** the README's TUI keys table lists every key `app.rs` handles in each panel, so keyboard-only operation is documented as base function; and the operator runs the live-backend suite against Steps 50–57, since nothing from that range has touched a real backend yet. Design: spec §9.13 (`ORRERY_TECHNICAL_SPECIFICATION.md:1330-1341`).

Written 2026-11-16 against `7dba031`. LIVE-2 and Step 58 don't depend on each other. Any LIVE-2 failure is parked and reviewed at phase end, like any side finding.

### User Step: LIVE-2 — live-backend suite after Phase E (COMPLETED 2026-11-16)
Done by the operator; every live test passed. Values: `qwen25-coder-3b-q4` on `127.0.0.1:8080` for `ORRERY_LIVE_LLM_*` and for `ORRERY_LIVE_CLOUD_*` (the CloudApi path against a local OpenAI-compatible server, not a real cloud provider); `npx -y @modelcontextprotocol/server-everything` for `ORRERY_LIVE_MCP_CMD`; busybox and `orrery-live-test` for Docker. The only warnings came from npm deprecation and update notices.
The operator runs this; it needs their endpoints and API key. It is the first real run of `live_cloud_api_turn`, `live_cli_driver_reads_report` and `live_engine_run_with_real_backends` (Step 50). It also exercises the Step 52 Bearer path, the Step 53 hidden-tool scan and the Step 55 log path.
```bash
cargo run -p orrery-cli --locked -- secret set --service orrery.test.cloud --account testuser
docker inspect orrery-live-test >/dev/null 2>&1 || docker create --name orrery-live-test busybox:1.37 sh -c 'trap exit TERM; while :; do sleep 1; done'
# Fill in the five quoted values first (no angle brackets: bash reads <x> as a redirect).
export ORRERY_LIVE_MCP_CMD="FILL_ME"        # stdio MCP server command line; split on whitespace
export ORRERY_LIVE_IMAGE=busybox:1.37
export ORRERY_LIVE_CONTAINER=orrery-live-test
export ORRERY_LIVE_LLM_URL="FILL_ME"        # llama-server base URL, e.g. http://127.0.0.1:8080
export ORRERY_LIVE_LLM_MODEL="FILL_ME"
export ORRERY_LIVE_CLOUD_URL="FILL_ME"      # full chat-completions URL
export ORRERY_LIVE_CLOUD_MODEL="FILL_ME"
cargo test --workspace --locked --features orrery-core/live-backends
```
Report: pass/fail per test, and the panic text of any failure. `live_engine_run_with_real_backends` can take up to 600 s.

### STEP 58: README TUI Keys Per Panel

* **Recommended Command:** `/goal`

Scope note: Found validating Step 57. The README folds all four arrows into one vague row, so `Left`/`Right` look unsupported even though TopMenu, StageCanvas and FooterMenu use them. It also leaves out LiveStream's `PageUp`/`PageDown`/`End`, StageCanvas `Delete` and the quit-confirmation keys.

```text
[STEP_ID]
STEP 58: README.md — TUI keys table gets one arrow row per focus area plus LiveStream paging, StageCanvas Delete and quit-confirm keys

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1332-1341 (§9.13.1; binding)
  - README.md:73-90 (TUI keys)
  - crates/orrery-tui/src/app.rs:19 (STREAM_PAGE_STEP), 459-505 (Selector and QuitConfirm modals), 516-533 (Settings modal), 682-692 (handle_top_menu_key), 749-830 (handle_steps_panel_key, handle_stage_canvas_key incl. Delete), 879-903 (handle_live_stream_key), 905-916 (handle_footer_menu_key)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the TUI keys table changes. The seven `##` sections and every other section stay word for word. No host paths, real hostnames or real accounts.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^| `Up` / `Down` / `Left` / `Right` |' README.md && ! grep -q 'PageUp' README.md && sed -n 1332p $S | grep -q '^#### 9.13.1 '

[MUTATION_SPEC]
1. README.md TUI keys table: replace the `| `Up` / `Down` / `Left` / `Right` | … |` row with one row per §9.13.1 bullet, in that order (TopMenu/FooterMenu, StepsPanel, StageCanvas arrows, StageCanvas `Delete`, LiveStream, Selector/Settings/Help). Each row's first cell names the keys; the second names the focus area or modal and the action.
2. Add a row for the quit confirmation: `y` / `Enter` quits, `n` / `Esc` cancels.
3. No other row, line or section changes.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && test "$(grep -cE '^## (Requirements|Build|Quickstart|TUI keys|Project layout|Security|Live-backend tests)$' README.md)" -eq 7 && ! grep -q '^| `Up` / `Down` / `Left` / `Right` |' README.md && grep -q 'PageUp' README.md && grep -q 'PageDown' README.md && grep -q '`End`' README.md && grep -q '`Delete`' README.md && grep -q 'FooterMenu' README.md && grep -qE '`y`' README.md && grep -q 'macOS and Windows are not supported yet' README.md && grep -q 'trap exit TERM' README.md && ! grep -qE '/(home|srv|Users|root)/' README.md && test "$(git diff --numstat -- README.md | awk '{print $2}')" -le 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase G — full audit (Steps 59–64)

**Phase goal (frozen until the phase ends):** find what the build gates can't see before the project closes out. That means spec requirements with no code or no test, actions or commands that aren't wired through, swallowed errors and logic that's wrong but passes, and docs that disagree with the code. Each step audits one area and writes one report. Nothing is fixed in this phase; the operator picks which findings become fix steps at phase end.

Written 2026-11-16 against `c1a7776`. All line numbers below are from that tree. No step edits code, so they stay valid for the whole phase.

**Decisions the contract leaves open** (settled here, not by the executor):
- Reports live in `audit/` at the repo root and are committed, so the next phase can cite them.
- POST_GATE checks the report's shape and that every cited `path:line` exists. It runs `cargo fmt --check` only: the scope lock already proves no code changed. Claude checks the content during validation: each finding is re-read at its location, and fabricated or mis-cited findings fail the step.
- Findings marked `Confidence: Low`, and spec questions that need cross-area context, go to Claude reviewers at phase end. Gemini doesn't chase them across areas.

### Phase G audit contract (every Step 59–64 follows this)

**Read first:** the step's spec ranges, then every `####` amendment heading in spec §9.11–§9.13 (`grep -n '^#### 9.1[123]' ORRERY_TECHNICAL_SPECIFICATION.md`). An amendment marked "(overrides §X)" replaces §X where they differ; "(adds to §X)" extends it. Audit against the amended spec, not the original text.

**Non-test code** is everything above the file's first `#[cfg(test)]`. Tests are read only for check C11.

**Checks.** Run all twelve; each one gets a row in the report's `## Checklist` table:
- C1 Spec coverage: every requirement in the step's spec ranges is implemented as written (names, signatures, ordering, messages, defaults).
- C2 `let _ =` on a `Result`, a `Future` or a `send`/`try_send` in non-test code: each one is either justified by the spec or is a finding.
- C3 Error swallowing: `.ok()`, `unwrap_or_default()`, `unwrap_or(..)`, `if let Ok(..)` with no `else`, and `Err(_) =>` arms that discard an error the operator should see.
- C4 Catch-all `_ =>` arms on this crate's enums that would silently absorb a new variant.
- C5 `unreachable!`, `panic!`, `todo!`, `unimplemented!`, `unwrap`/`expect` (and any `#[allow(..)]`) in non-test code.
- C6 Numeric `as` casts that can truncate or wrap; arithmetic that can overflow or underflow without `saturating_`/`checked_`.
- C7 Concurrency: a lock held across `.await`; a `select!` arm whose body awaits something that can block the other arms; a bounded channel whose sender can block or silently drop; a task that's spawned and never joined or aborted.
- C8 File I/O: writes the spec calls atomic that aren't (write-to-temp plus rename); partial-write and crash windows; missing `fsync` where the spec requires durability.
- C9 Paths: user- or agent-supplied paths that skip `resolve_safe_path` or the write-scope checks; symlink escapes; `..` handling.
- C10 Secrets: any path where a secret or API key reaches a log, the live stream, an error message, `Debug` output or a file without redaction.
- C11 Tests: spec'd behaviors with no test; tests whose assertions don't check the spec'd outcome; `#[ignore]` or assertion-free tests.
- C12 Leftovers: `TODO`, `FIXME`, `XXX`, `HACK`, stub bodies, dead code kept behind `#[allow(dead_code)]`, commented-out code.

**Report format.** Exactly this; POST_GATE parses it.
```markdown
# Audit: <area> (Step <N>)

## Scope
- Files read: <each path and the line range read>
- Spec ranges: <each § and line range read, including the amendments that apply>

## Findings
### F<N>-<k>: <one-line title>
- Severity: Critical | High | Medium | Low
- Confidence: High | Medium | Low
- Category: missing-feature | wiring | bug | error-handling | concurrency | file-io | path-safety | secrets | test-gap | leftover | doc-drift | spec-gap
- Location: `<repo-relative path>:<line>`
- Spec: §<x.y> | none
- Evidence: <the code or spec text that shows it, at most 5 lines, quoted inline or in a fenced block>
- Impact: <a concrete input or state, and the wrong result or crash it causes>
- Suggested fix: <one or two lines>

## Coverage
| Spec § | Requirement (short) | Status | Where |
| :--- | :--- | :--- | :--- |
| §x.y | ... | Implemented / Partial / Missing / N/A | `path:line` |

## Checklist
| Check | Result | Notes |
| :--- | :--- | :--- |
| C1 | findings: F<N>-1, … / none | what was examined |
| … one row per C1–C12 … |
```
Rules:
- `<k>` counts from 1 in report order. Each finding has exactly one `Location:` line (other locations go in Evidence), and it must point to the line that shows the problem.
- Severity: **Critical** = data loss, a secret leak, or a run that corrupts its checkpoint. **High** = a wrong result or a hang in normal use. **Medium** = a wrong result in an edge case, or a missing spec'd behavior. **Low** = docs, tests, or hygiene.
- If something only *might* be wrong and depends on code outside the step's files, write it with `Confidence: Low` and say what would settle it. Don't chase it.
- No finding without evidence. "Looks risky" isn't a finding.
- Don't edit any file except the step's report. Don't run live tests.

---

### Phase G validation notes (Claude's verdict per finding; reviewed at phase end)
- **F59-1** confirmed, High. `ResourceManager::shutdown` (`docker.rs:944`) has no non-test caller in any crate, so inference servers Orrery started are never stopped when a run ends. It's also a spec gap: neither §5.7 nor §9.8 says who calls `shutdown`.
- **F59-2** confirmed as described, reclassified Low / spec-gap. On resume, `consecutive_violations` and `stage_ran_since_gate_failure` both reset after an operator decision, which reads as intentional. The spec doesn't say whether an operator decision resets them.
- **F59-3** confirmed, Medium. `engine.rs:1964` and `:1975` skip keychain errors with `if let Ok`.
- **F59-4** confirmed, raised to Medium and widened. `AgentConfig::validate` (`config.rs:768`) checks `agent_id` only for emptiness. `load_agents` and `read_agents_from_dir` never call `validate_config_file_id` (`config.rs:1512`, which `save_agent` uses), so a hand-edited `agent_id = "../x"` loads and reaches `save_report` (`checkpoint.rs:447`) and the `agent_io/<run_id>/<agent_id>/` mounts. Recheck under Steps 60/61.
- **F59-5** confirmed, Medium. A fresh step start (`engine.rs:511`) resets `round` but never calls `delete_reports`, so the reports from before `reset --step` survive and are loaded by `load_reports(step, None)` into the new prompts.
- **F60-1** confirmed, Medium. This is the same defect as F59-4, extended to `RoleConfig::validate` (`config.rs:645`) and `InferenceConfig::validate`. Fix it once for all three IDs.
- **F60-2** confirmed, Medium. `load_role_rules` (`config.rs:1710`) looks up `{role_id}.toml` by filename, while the loaders key by the `role_id` field inside the file, so a file-stem mismatch passes load and fails at `build_engine`. `sorted_toml_entries` skips dot-files (`config.rs:2103`) that `validate_config_file_id` allows.
- **F60-3** confirmed, Low. The reserved role IDs from §9.0 (spec line 655) aren't rejected anywhere.
- **F60-4** confirmed, Medium. `config.rs:1802` `.unwrap_or_default()`: one bad role file makes `remove_role` delete a shared rules file.
- **F60-5** confirmed, Low. The global Compose `file` is canonicalized (`config.rs:1953`) before the project override by `inference_id` applies.
- **F60-6** confirmed, Low edge case. The `usize` overflow is dropped by `.ok()` (`plan.rs:74`). It only matters when every numbered title overflows; a mixed plan already fails the all-or-none rule.
- **F61-1** partly wrong; corrected, Medium. Attach and start errors do NOT leak: they come back as `Ok(Err(..))` in `exit_res`, and `llm.rs:1201` `remove(&name)` runs before `exit_res?`. What is real: orchestrator turns (`engine.rs:1620`) open no `StageLease`, so a cancel during an AgentCli orchestrator turn drops the future with no `remove`. `end_stage` (`docker.rs:922`) never runs, and the container (secret env included) and `agent_io/<run_id>` are left behind. A 409 on resume with the same `run_id` is plausible but unverified.
- **F61-2** confirmed, Medium. `docker.rs:1189` splits each attach chunk with `.lines()` and has no carry-over buffer. Docker frames follow the process's writes, not line boundaries, so lines can split and a secret split across two frames escapes redaction. `HttpChatDriver` avoids this with `LineBuffer`.
- **F61-3** confirmed, Low. The `llm.rs:1170` `let _ = stream.emit(..)` is forced by the `Fn(String)` callback type.
- **F61-4** is the same defect as F59-4 and F60-1 (`docker.rs:622` `agent_io_dir`, plus `remove_dir_all` in `run_turn`).
- **F61-5** confirmed, Low. `llm.rs:880` returns at the first valid `submit_report`, so later tool calls in the same batch are dropped silently. The spec doesn't say what a mixed batch should do.
- **F62-1** confirmed, High, spec-gap (the code matches §9.5's lexical rule). The `.orrery/` part is the serious one. A stage allocation with an empty `write_scope` (the default) gets `WriteScope::anywhere()` (`engine.rs:1725-1727`), so MCP write tools can write `.orrery/roles/*.md` (the next run's system prompt), `project.toml` and checkpoints. AgentCli masks `.orrery`; MCP doesn't. The symlink part is Medium confidence, since it depends on whether a tool can create symlinks.
- **F62-2** confirmed, Medium, spec-gap. §9.5 checks only `path_args` keys that are *present*, so omitting the key skips the scope check.
- **F62-3** confirmed, High. `mcp.rs` has no timeout anywhere: not on the handshake, `list_tools` or `call_tool`. A stalled server hangs `build_engine`, turns, gates and hooks. This contradicts the Phase D goal that "MCP servers ... can't hang ... a run".
- **F62-4** confirmed, Medium. `mcp.rs:553` `while let Ok(..)` ends the forwarder on the first non-UTF-8 stderr line and drops the pipe, so the child's later stderr writes hit EPIPE/SIGPIPE. The line buffer is also unbounded. (The dropped `JoinHandle` only detaches the task and isn't a bug by itself.)
- **F62-5** confirmed, Low. `rmcp`'s `auth_header(String)` holds an unzeroized copy; this needs an `rmcp` API check before choosing a fix.
- **F62-6** confirmed, Medium. `tail_log` (`stream_log.rs:356`) hardcodes `.log.2`/`.log.1`/`.log`, ignoring `live_stream_max_files`, and uses `read_to_string`, so one non-UTF-8 byte fails `orrery logs`.
- **F62-7** confirmed, Low. This is a limit of the §9.12.5 design I wrote: the Error event appears on the *next* `emit`, so a failure on a run's last events is never shown. The fix is to emit from the writer thread.
- **F62-8** confirmed, Low. `LogFollower` can miss bytes written to the old inode between its read and its stat, the same window `tail -F` has.
- **F63-1** confirmed, downgraded to Medium. In `AwaitingOperator` with no task, `is_running()` (`app.rs:195`) shows `[Stop]`, and Interrupt only overwrites the status message with "Stopping…". It doesn't hang: Approve and Reject still start the run through the no-task branch. Footer `[Run]` is unreachable in that state.
- **F63-2** confirmed, High. An occupied slot's selector (`app.rs:858-866`) lists every agent plus `(remove)`, and choosing an agent calls `assign_agent`, which appends (`app.rs:631`). Replacing the orchestrator's agent always fails the 1-agent limit, and on other stages the agent lands in the next slot.
- **F63-3** confirmed, Medium. `drain_channels` (`bridge.rs:136`) has test callers only, so `run_tui` handles one input per loop and draws between inputs; under heavy stream traffic it falls behind and drops events. The `eng_sub` lag being ignored is real, but broadcast lag on engine events is rare.
- **F63-4** plausible, Medium, Confidence Low. Whether stale queued decisions can auto-answer a later pause depends on whether the engine drains `operator_rx` on entering `AwaitingOperator`; check `engine.rs` `enter_awaiting_operator`.
- **F63-5** accepted on the quoted evidence (`bridge.rs:580`), Medium: `load_initial_app` uses a length check instead of `reconcile` and silently drops load errors.
- **F63-6** confirmed, Medium (keyboard-first). `handle_footer_menu_key` (`app.rs:908`) walks onto the hidden Approve/Reject indices, so the highlight disappears for two key presses.
- **F63-7** accepted on the quoted evidence, Low: `slot_scroll` isn't reset when the header is selected.
- **F63-8** confirmed, Medium. `run_tui`'s `?` and `return Err` (`bridge.rs:640`, `:662`, `:689`) skip `controller.shutdown`, detaching a running engine.
- **F63-9** accepted, Low. The `err.to_string()` sent on `stream_tx` bypasses the hub redactor.
- **F63-10** confirmed, Low. The nested `_ => unreachable!()` is at `bridge.rs:382`.
- **F64-1** confirmed, Medium. `dispatch_status` (`commands.rs:850`) maps checkpoint statuses by index with no `reconcile`. This is the CLI twin of F63-5.
- **F64-2** confirmed by running it, raised to High. `orrery agent add-cli ... --command sh -c 'true'` exits 2 with `unexpected argument '-c' found` (`args.rs:203` lacks `allow_hyphen_values`). No AgentCli command with a flag can be registered from the CLI, including the §4.3 example.
- **F64-3** confirmed, Medium. `subscribe_stream()` (`commands.rs:735`) runs after `build_engine`, so its startup notices (unused server, hidden tools from Step 53) never reach `orrery run` stdout.
- **F64-4** to **F64-7** accepted on the quoted evidence, Low. In order: the `OsKeyringStore` probe bypasses `ctx.secrets`; stdin secret copies aren't zeroized and errors aren't redacted in `main`; the README layout omits `inference.toml` (confirmed against `README.md:95-99`); and there are CLI test gaps.

**Phase G totals:** 41 findings and 39 distinct defects (F60-1 and F61-4 duplicate F59-4): 5 High, 18 Medium, 16 Low. For Claude re-review: F63-4 (does the engine drain stale operator decisions?), F61-1's 409-on-resume claim, the symlink half of F62-1, F62-5 (what the rmcp `auth_header` API allows), and F59-2 (operator's call on reset semantics).
- **F59-2 settled** (operator, 2026-11-16): an operator decision resets `consecutive_violations` and `stage_ran_since_gate_failure`, as the code does now. No code change; the next phase writes this rule into the spec.

**Claude re-review (2026-11-16, two read-only reviewers; key claims spot-checked against the code):**
- **F63-4** confirmed, raised to High. `engine.rs:1105-1111` is the only reader of `operator_rx` and calls `recv()` with no drain. A double Approve or Reject on one pause leaves a stale decision in the 8-slot channel, and it answers the *next* pause (this step or a later one) with no operator input. That's a hidden operator decision, which Phase D was meant to prevent. Fix: drain with `try_recv` at the top of the awaiting path (the real guard), and clear `app.awaiting_operator` after a successful `try_send` (`bridge.rs:384`).
- **F61-1** resume half confirmed, stays Medium. `run_id` persists in the checkpoint, so the CLI container name repeats. The first `resume` after a cancelled AgentCli orchestrator turn fails with a Docker name conflict, and its force-remove (`llm.rs:1201`) cleans the leak, so a second `resume` works. The leaked container runs with its secret env until then. Fix: remove `name` before `run_to_completion`, and have `handle_cancel` clean up the orchestrator's CLI container. Stage-turn cancels are already cleaned by `end_stage`.
- **F62-1** confirmed on both halves, High. Nothing resolves write-tool paths on disk. An AgentCli agent with `--mount rw` can plant `src/escape -> /etc` (or `-> ../.orrery`, which gets around the container mask), and a later MCP write under scope `src` passes `contains`. Separately, an `anywhere()` scope can write `.orrery/`, which `resolve_stdio_command` (`mcp.rs:438-439`) treats as trusted for stdio commands, so planting an executable there is possible (the escalation needs a config pointing at it). Fix: always reject a first segment of `.orrery`, and canonicalize the longest existing ancestor under `project_root`, then check it against the root, `.orrery` and the scope prefix (still TOCTOU against a concurrent rw CLI stage; that's a design note).
- **F62-5** partly, Low. rmcp 3.9.0 `StreamableHttpClientTransportConfig` derives `Debug` with `pub auth_header: Option<String>` (checked), cloned per request. On the wire it's `bearer_auth`, which reqwest marks sensitive. There's no log path today; the `Debug` print is a latent hazard. Zeroizing isn't possible with rmcp 3.9. Fix: pass a `set_sensitive(true)` `AUTHORIZATION` header via `custom_headers` instead of `auth_header`, and update spec §9.5 to match.

**Revised Phase G totals:** 39 distinct defects: **6 High** (F59-1, F62-1, F62-3, F63-2, F63-4, F64-2), 17 Medium, 16 Low. No open questions remain.

### STEP 59: Audit — Engine and Checkpoints

* **Recommended Command:** `/goal`

Scope note: `engine.rs` drives every run and `checkpoint.rs` holds every resume point, so a slip here costs the most.

```text
[STEP_ID]
STEP 59: audit/59-engine-checkpoint.md (NEW) — Phase G audit of engine.rs and checkpoint.rs

[SCOPE_LOCK]
ALLOWED_FILES:
  - audit/59-engine-checkpoint.md (NEW)
READ_ONLY_REFS:
  - STEPPED_IMPLEMENTATION_PLAN.md "### Phase G audit contract" (binding: checks C1–C12 and the report format)
  - crates/orrery-core/src/engine.rs:1-2062 (non-test), 2063-5972 (tests, C11 only)
  - crates/orrery-core/src/checkpoint.rs:1-543 (non-test), 544-1266 (tests, C11 only)
  - ORRERY_TECHNICAL_SPECIFICATION.md:26-45 (§2), 356-381 (§5.5), 441-492 (§5.10), 718-778 (§9.3), 1006-1044 (§9.8), 1160-1192 (§9.11.2), 1225-1243 (§9.11.6, §9.11.7), 1309-1311 (§9.12.3)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No code, test, spec or plan edits. No live tests.

[PRE_GATE]
test ! -e audit/59-engine-checkpoint.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^### Phase G audit contract' STEPPED_IMPLEMENTATION_PLAN.md

[MUTATION_SPEC]
1. Write audit/59-engine-checkpoint.md per the Phase G audit contract, with `<N>` = 59 and area "Engine and Checkpoints".
2. Cover in the Coverage table: the engine state machine phases and transitions, retries and `max_step_retries`, escalation, the three validation modes, operator decisions (including §9.11.7), hooks (`on_run_start`, `on_step_pass`, `on_retry`, `on_halt`) and their `on_failure`, Loop mode cycles, interrupt and cancel, resume, `build_engine` (including §9.12.3), and checkpoint save/load atomicity and the stamped-report paths.
3. Run C1–C12 on both files.

[POST_GATE]
R=audit/59-engine-checkpoint.md && cargo fmt --all -- --check && test -s $R && for h in '# Audit: Engine and Checkpoints (Step 59)' '## Scope' '## Findings' '## Coverage' '## Checklist'; do grep -qxF "$h" $R || exit 1; done && test "$(grep -cE '^\| C([1-9]|1[0-2]) \|' $R)" -eq 12 && n=$(grep -cE '^### F59-[0-9]+: ' $R) && test "$(grep -cE '^- Severity: (Critical|High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Confidence: (High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Location: `[^`]+:[0-9]+`$' $R)" -eq "$n" && test "$(grep -cE '^- (Category|Spec|Evidence|Impact|Suggested fix): ' $R)" -eq "$((n*5))" && grep -oE '^- Location: `[^`]+:[0-9]+`$' $R | sed -E 's/^- Location: `([^`]+):([0-9]+)`$/\1 \2/' | while read -r p l; do test -f "$p" && test "$l" -ge 1 && test "$l" -le "$(wc -l < "$p")" || { echo "bad location $p:$l"; exit 1; }; done

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 60: Audit — Config, Security, Plan, Errors

* **Recommended Command:** `/goal`

Scope note: config validation is the first line of defense: secret patterns, tool names, paths, limits. `security.rs` owns the keychain and redaction.

```text
[STEP_ID]
STEP 60: audit/60-config-security-plan.md (NEW) — Phase G audit of config.rs, security.rs, plan.rs and lib.rs

[SCOPE_LOCK]
ALLOWED_FILES:
  - audit/60-config-security-plan.md (NEW)
READ_ONLY_REFS:
  - STEPPED_IMPLEMENTATION_PLAN.md "### Phase G audit contract" (binding)
  - crates/orrery-core/src/config.rs:1-2293, security.rs:1-233, plan.rs:1-222, lib.rs:1-63 (non-test); the rest of each file for C11 only
  - ORRERY_TECHNICAL_SPECIFICATION.md:125-295 (§4), 298-355 (§5.1–§5.4), 649-717 (§9.0–§9.2), 922-955 (§9.6a), 1160-1192 (§9.11.2), 1300-1304 (§9.12.1)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No code, test, spec or plan edits. No live tests.

[PRE_GATE]
test ! -e audit/60-config-security-plan.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^### Phase G audit contract' STEPPED_IMPLEMENTATION_PLAN.md

[MUTATION_SPEC]
1. Write audit/60-config-security-plan.md per the Phase G audit contract, with `<N>` = 60 and area "Config, Security, Plan, Errors".
2. Cover in the Coverage table: every §4 schema field (exists, has the spec'd default, is validated, and is actually read somewhere; use `grep -rn '<field>' crates/` to confirm it's read outside config.rs, and report a field nothing reads as `wiring`), global-vs-project catalog override by id, `resolve_safe_path`, the embedded-key pattern rejection, `[limits]` validation, the keychain headless fallback, `SecretRedactor`, plan parsing (marker, numbering, sha256) and the `Error` variants in §5.1.
3. Run C1–C12 on all four files.

[POST_GATE]
R=audit/60-config-security-plan.md && cargo fmt --all -- --check && test -s $R && for h in '# Audit: Config, Security, Plan, Errors (Step 60)' '## Scope' '## Findings' '## Coverage' '## Checklist'; do grep -qxF "$h" $R || exit 1; done && test "$(grep -cE '^\| C([1-9]|1[0-2]) \|' $R)" -eq 12 && n=$(grep -cE '^### F60-[0-9]+: ' $R) && test "$(grep -cE '^- Severity: (Critical|High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Confidence: (High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Location: `[^`]+:[0-9]+`$' $R)" -eq "$n" && test "$(grep -cE '^- (Category|Spec|Evidence|Impact|Suggested fix): ' $R)" -eq "$((n*5))" && grep -oE '^- Location: `[^`]+:[0-9]+`$' $R | sed -E 's/^- Location: `([^`]+):([0-9]+)`$/\1 \2/' | while read -r p l; do test -f "$p" && test "$l" -ge 1 && test "$l" -le "$(wc -l < "$p")" || { echo "bad location $p:$l"; exit 1; }; done

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 61: Audit — Docker and Agent Drivers

* **Recommended Command:** `/goal`

Scope note: these are the three agent backends (LocalModel, AgentCli, CloudApi) plus container and inference lifecycle: the code that talks to the outside world.

```text
[STEP_ID]
STEP 61: audit/61-docker-llm.md (NEW) — Phase G audit of docker.rs and llm.rs

[SCOPE_LOCK]
ALLOWED_FILES:
  - audit/61-docker-llm.md (NEW)
READ_ONLY_REFS:
  - STEPPED_IMPLEMENTATION_PLAN.md "### Phase G audit contract" (binding)
  - crates/orrery-core/src/docker.rs:1-1231, llm.rs:1-1240 (non-test); the rest of each file and crates/orrery-core/tests/live_docker.rs, live_llm.rs for C11 only
  - ORRERY_TECHNICAL_SPECIFICATION.md:391-417 (§5.7), 431-440 (§5.9), 844-921 (§9.6), 956-1005 (§9.7), 1193-1201 (§9.11.3), 1216-1224 (§9.11.5), 1283-1288 (§9.11.12), 1306-1307 (§9.12.2)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No code, test, spec or plan edits. No live tests, no docker commands.

[PRE_GATE]
test ! -e audit/61-docker-llm.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^### Phase G audit contract' STEPPED_IMPLEMENTATION_PLAN.md

[MUTATION_SPEC]
1. Write audit/61-docker-llm.md per the Phase G audit contract, with `<N>` = 61 and area "Docker and Agent Drivers".
2. Cover in the Coverage table: the `ContainerBackend` operations and `cli_container_name`, AgentCli mounts (`in/`, `out/`, the `.orrery` mask), memory/time limits and cleanup on every exit path (success, error, timeout, cancel), `secret_env` injection, `ResourceManager` (`max_concurrent_agents`, inference start/stop, `unload_after_stage`, `startup_timeout_secs`, External/Container/Compose lifecycles), `HttpChatDriver` (request shape, tool-call loop and `max_tool_calls`, idle timeout, context preflight, streaming, report parsing), and the Bearer header (§9.12.2).
3. Run C1–C12 on both files.

[POST_GATE]
R=audit/61-docker-llm.md && cargo fmt --all -- --check && test -s $R && for h in '# Audit: Docker and Agent Drivers (Step 61)' '## Scope' '## Findings' '## Coverage' '## Checklist'; do grep -qxF "$h" $R || exit 1; done && test "$(grep -cE '^\| C([1-9]|1[0-2]) \|' $R)" -eq 12 && n=$(grep -cE '^### F61-[0-9]+: ' $R) && test "$(grep -cE '^- Severity: (Critical|High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Confidence: (High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Location: `[^`]+:[0-9]+`$' $R)" -eq "$n" && test "$(grep -cE '^- (Category|Spec|Evidence|Impact|Suggested fix): ' $R)" -eq "$((n*5))" && grep -oE '^- Location: `[^`]+:[0-9]+`$' $R | sed -E 's/^- Location: `([^`]+):([0-9]+)`$/\1 \2/' | while read -r p l; do test -f "$p" && test "$l" -ge 1 && test "$l" -le "$(wc -l < "$p")" || { echo "bad location $p:$l"; exit 1; }; done

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 62: Audit — MCP Gatekeeper and Live Stream

* **Recommended Command:** `/goal`

Scope note: the gatekeeper is the security boundary for agent tool calls. The live stream is the only thing the operator sees, and it must redact.

```text
[STEP_ID]
STEP 62: audit/62-mcp-stream.md (NEW) — Phase G audit of mcp.rs and stream_log.rs

[SCOPE_LOCK]
ALLOWED_FILES:
  - audit/62-mcp-stream.md (NEW)
READ_ONLY_REFS:
  - STEPPED_IMPLEMENTATION_PLAN.md "### Phase G audit contract" (binding)
  - crates/orrery-core/src/mcp.rs:1-680, stream_log.rs:1-555 (non-test); the rest of each file and crates/orrery-core/tests/live_mcp.rs for C11 only
  - ORRERY_TECHNICAL_SPECIFICATION.md:382-390 (§5.6), 418-430 (§5.8), 779-843 (§9.4, §9.5), 1138-1159 (§9.11.1), 1202-1224 (§9.11.4, §9.11.5), 1309-1319 (§9.12.3–§9.12.5)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No code, test, spec or plan edits. No live tests.

[PRE_GATE]
test ! -e audit/62-mcp-stream.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^### Phase G audit contract' STEPPED_IMPLEMENTATION_PLAN.md

[MUTATION_SPEC]
1. Write audit/62-mcp-stream.md per the Phase G audit contract, with `<N>` = 62 and area "MCP Gatekeeper and Live Stream".
2. Cover in the Coverage table: `is_tool_allowed` and role patterns, `write_tools` path-argument checks against the project root and `write_scope` (try `..`, absolute paths, symlinks and missing arguments in your reasoning), Stdio and StreamableHttp transports (connect, handshake, timeouts, auth header), the stderr forwarder, `tools_for_role`, tool-result handling, and for the live stream: redaction of every event, the ring, the writer thread, rotation, `tail_log`, `LogFollower` and the write-error event.
3. Run C1–C12 on both files.

[POST_GATE]
R=audit/62-mcp-stream.md && cargo fmt --all -- --check && test -s $R && for h in '# Audit: MCP Gatekeeper and Live Stream (Step 62)' '## Scope' '## Findings' '## Coverage' '## Checklist'; do grep -qxF "$h" $R || exit 1; done && test "$(grep -cE '^\| C([1-9]|1[0-2]) \|' $R)" -eq 12 && n=$(grep -cE '^### F62-[0-9]+: ' $R) && test "$(grep -cE '^- Severity: (Critical|High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Confidence: (High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Location: `[^`]+:[0-9]+`$' $R)" -eq "$n" && test "$(grep -cE '^- (Category|Spec|Evidence|Impact|Suggested fix): ' $R)" -eq "$((n*5))" && grep -oE '^- Location: `[^`]+:[0-9]+`$' $R | sed -E 's/^- Location: `([^`]+):([0-9]+)`$/\1 \2/' | while read -r p l; do test -f "$p" && test "$l" -ge 1 && test "$l" -le "$(wc -l < "$p")" || { echo "bad location $p:$l"; exit 1; }; done

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 63: Audit — TUI

* **Recommended Command:** `/goal`

Scope note: the TUI must never block, never hide an operator decision, and be fully usable from the keyboard. Mouse support is an addition on top, not a substitute (operator, 2026-11-16).

```text
[STEP_ID]
STEP 63: audit/63-tui.md (NEW) — Phase G audit of orrery-tui (app, bridge, layout, widgets, theme)

[SCOPE_LOCK]
ALLOWED_FILES:
  - audit/63-tui.md (NEW)
READ_ONLY_REFS:
  - STEPPED_IMPLEMENTATION_PLAN.md "### Phase G audit contract" (binding)
  - crates/orrery-tui/src/app.rs:1-1157, bridge.rs:1-710, layout.rs:1-282, widgets.rs:1-886, theme.rs:1-84 (non-test); the rest of each file for C11 only
  - ORRERY_TECHNICAL_SPECIFICATION.md:493-580 (§6), 1045-1120 (§9.9), 1261-1288 (§9.11.9–§9.11.12), 1321-1323 (§9.12.6), 1332-1341 (§9.13.1)
  - README.md:73-97 (TUI keys)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No code, test, spec or plan edits. Don't launch the TUI.

[PRE_GATE]
test ! -e audit/63-tui.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^### Phase G audit contract' STEPPED_IMPLEMENTATION_PLAN.md

[MUTATION_SPEC]
1. Write audit/63-tui.md per the Phase G audit contract, with `<N>` = 63 and area "TUI".
2. Cover in the Coverage table, plus these extra rows:
   - every `AppAction` variant (`app.rs` `pub enum AppAction`): where `bridge.rs` handles it, and what it does when no run is active;
   - every `UiRegion` variant (`layout.rs`): the keyboard path that reaches the same action (focus area, keys); a region with no keyboard path is a `wiring` finding;
   - every row of the README TUI keys table: the `app.rs` handler that implements it; a mismatch is a `doc-drift` finding;
   - every modal: how it opens, how it closes, and that `Esc` always gets out;
   - the render path: nothing in the draw loop awaits engine work (§9.11.9).
3. Run C1–C12 on all five files.

[POST_GATE]
R=audit/63-tui.md && cargo fmt --all -- --check && test -s $R && for h in '# Audit: TUI (Step 63)' '## Scope' '## Findings' '## Coverage' '## Checklist'; do grep -qxF "$h" $R || exit 1; done && test "$(grep -cE '^\| C([1-9]|1[0-2]) \|' $R)" -eq 12 && n=$(grep -cE '^### F63-[0-9]+: ' $R) && test "$(grep -cE '^- Severity: (Critical|High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Confidence: (High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Location: `[^`]+:[0-9]+`$' $R)" -eq "$n" && test "$(grep -cE '^- (Category|Spec|Evidence|Impact|Suggested fix): ' $R)" -eq "$((n*5))" && grep -oE '^- Location: `[^`]+:[0-9]+`$' $R | sed -E 's/^- Location: `([^`]+):([0-9]+)`$/\1 \2/' | while read -r p l; do test -f "$p" && test "$l" -ge 1 && test "$l" -le "$(wc -l < "$p")" || { echo "bad location $p:$l"; exit 1; }; done && grep -q 'AppAction' $R && grep -q 'UiRegion' $R

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 64: Audit — CLI and README

* **Recommended Command:** `/goal`

Scope note: the CLI is the operator's scripting surface, and §7 is its contract. The README must match both.

```text
[STEP_ID]
STEP 64: audit/64-cli-readme.md (NEW) — Phase G audit of orrery-cli and README.md against the code

[SCOPE_LOCK]
ALLOWED_FILES:
  - audit/64-cli-readme.md (NEW)
READ_ONLY_REFS:
  - STEPPED_IMPLEMENTATION_PLAN.md "### Phase G audit contract" (binding)
  - crates/orrery-cli/src/args.rs:1-443, commands.rs:1-953, main.rs:1-73 (non-test); the rest of each file and crates/orrery-cli/tests/cli_smoke.rs for C11 only
  - README.md (whole file)
  - ORRERY_TECHNICAL_SPECIFICATION.md:581-644 (§7, §8), 1121-1134 (§9.10), 1244-1260 (§9.11.8), 1289-1296 (§9.11.13, §9.11.14), 1300-1328 (§9.12)
  - For README checks only: crates/orrery-core/src/config.rs (field names, defaults), crates/orrery-core/tests/live_*.rs (env var names)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No code, test, spec or plan edits. Don't run the orrery binary against a real project and don't run live tests. `cargo run -p orrery-cli --locked -- <cmd> --help` is allowed.

[PRE_GATE]
test ! -e audit/64-cli-readme.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q '^### Phase G audit contract' STEPPED_IMPLEMENTATION_PLAN.md

[MUTATION_SPEC]
1. Write audit/64-cli-readme.md per the Phase G audit contract, with `<N>` = 64 and area "CLI and README".
2. Cover in the Coverage table, plus these extra rows:
   - every §7 command row: the `args.rs` variant, every flag spelled as §7 spells it, and the `commands.rs` handler; a missing or misspelled flag is a `wiring` finding;
   - the exit codes (0, 1, 2, 3, 130): where each is produced, and that `run` returns 3 when a step awaits the operator;
   - every README command, flag, env var, path and default: the code that backs it; a mismatch is a `doc-drift` finding;
   - every README statement about platform, Docker or the keychain, checked against §9.12.1.
3. Run C1–C12 on the three CLI files.

[POST_GATE]
R=audit/64-cli-readme.md && cargo fmt --all -- --check && test -s $R && for h in '# Audit: CLI and README (Step 64)' '## Scope' '## Findings' '## Coverage' '## Checklist'; do grep -qxF "$h" $R || exit 1; done && test "$(grep -cE '^\| C([1-9]|1[0-2]) \|' $R)" -eq 12 && n=$(grep -cE '^### F64-[0-9]+: ' $R) && test "$(grep -cE '^- Severity: (Critical|High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Confidence: (High|Medium|Low)$' $R)" -eq "$n" && test "$(grep -cE '^- Location: `[^`]+:[0-9]+`$' $R)" -eq "$n" && test "$(grep -cE '^- (Category|Spec|Evidence|Impact|Suggested fix): ' $R)" -eq "$((n*5))" && grep -oE '^- Location: `[^`]+:[0-9]+`$' $R | sed -E 's/^- Location: `([^`]+):([0-9]+)`$/\1 \2/' | while read -r p l; do test -f "$p" && test "$l" -ge 1 && test "$l" -le "$(wc -l < "$p")" || { echo "bad location $p:$l"; exit 1; }; done

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase H — audit fixes (Steps 65–76)

**Phase goal (frozen until the phase ends):** fix every High and Medium defect the Phase G audit confirmed. That's 23 defects:
- the 6 High: F59-1, F62-1, F62-3, F63-2, F63-4, F64-2
- the 17 Medium

Each fix is exactly as Claude's validation notes and the re-review describe it, with nothing beyond them. The 16 Low findings stay parked for a later pass. Design: spec §9.14 (`ORRERY_TECHNICAL_SPECIFICATION.md:1343-1421`).

Written 2026-11-16 against `b816aa4`. Several files are edited by more than one step (config.rs: 65, 67, 75; mcp.rs: 66–68; engine.rs: 66, 67, 69–71, 76; bridge.rs: 73, 74; docker.rs: 71, 72). Later steps name functions as well as lines, because earlier steps shift line numbers.

**Decisions the contract leaves open** (settled here, not by the executor):
- Required `path_args` (F62-2): a write tool's listed path argument must be present. Omitting it is a security error, not a pass.
- MCP timeouts (F62-3): the handshake and `list_tools` use a fixed 60 s. Tool calls use the new `[limits] mcp_call_timeout_secs`, default 600 s, because gate tools may run long test suites.
- `orrery status` on an edited step (F64-1) fails with the reconcile error instead of showing stale statuses.
- `agent add-cli --command` (F64-2) must be the last option, since it takes everything after it.
- F63-1 is fixed in the bridge only: Interrupt with no task explains itself. The footer label logic in `app.rs` is unchanged.
- F59-2 (operator, 2026-11-16): operator decisions keep resetting the violation counters. Only the spec records it (§9.14.5).

### STEP 65: Config ID Integrity

* **Recommended Command:** `/goal`

Scope note: F59-4 / F60-1 / F61-4 (ids with path characters load from hand-edited files), F60-2 (file name vs id, leading-dot ids), F60-4 (`remove_role` deletes a shared rules file on a parse error).

```text
[STEP_ID]
STEP 65: Config ID Integrity

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1346-1351 (§9.14.1; binding)
  - crates/orrery-core/src/config.rs:645 (RoleConfig::validate), 768 (AgentConfig::validate), InferenceConfig::validate (~1050), 1512-1525 (validate_config_file_id), 1780-1812 (remove_role), 2100-2110 (sorted_toml_entries dot-file skip), 2129 (read_single_role), 2164 (read_roles_from_dir), 2173-2185 (read_agents_from_dir)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Signatures stay as they are. MCP `server_id` handling is unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q "id.starts_with('.')" crates/orrery-core/src/config.rs && grep -Pzq 'read_roles_from_dir\(&roles_dir\)\s*\.unwrap_or_default\(\)' crates/orrery-core/src/config.rs && sed -n 1346p $S | grep -q '^#### 9.14.1 '

[MUTATION_SPEC]
1. `validate_config_file_id`: after the existing checks, `if id.starts_with('.') { return Err(Error::PathTraversal { path: PathBuf::from(id) }); }`.
2. `AgentConfig::validate`, `RoleConfig::validate` and `InferenceConfig::validate`: the first statement is `validate_config_file_id(&self.agent_id, "agent_id")?;` / `(&self.role_id, "role_id")` / `(&self.inference_id, "inference_id")`. Keep each existing emptiness check after it.
3. `read_single_role(roles_dir, path)` and the loop in `read_agents_from_dir`: after parsing, compare `path.file_stem().and_then(|s| s.to_str())` with the id. On a mismatch (or a `None` stem), return `Error::Validation { field: "role_id" | "agent_id", message: format!("file '{stem}.toml' declares id '{id}'; the file must be named '{id}.toml'") }`.
4. `remove_role`: `Self::read_roles_from_dir(&roles_dir).unwrap_or_default()` becomes `Self::read_roles_from_dir(&roles_dir)?`.
5. Tests (in `config::tests`):
   - `validate_rejects_path_ids`: `AgentConfig`, `RoleConfig` and `InferenceConfig` with ids `"../x"`, `"a/b"` and `".hidden"` each fail `validate()` with `Error::PathTraversal`.
   - `load_rejects_mismatched_file_stem`: write `.orrery/roles/custom.toml` with `role_id = "reviewer"` (plus a rules file); `load_roles()` is `Err(Error::Validation { field: "role_id", .. })`. The same check for an agent file `agents/a1.toml` with `agent_id = "a2"`.
   - `load_rejects_hand_edited_traversal_id`: `agents/x.toml` with `agent_id = "../x"` makes `load_agents()` an `Err`.
   - `remove_role_keeps_rules_when_peer_unreadable`: two roles share `rules_file`, and a third role file is malformed TOML. `remove_role(first)` is `Err`, and the shared rules file still exists.
6. If an existing test writes a role or agent file whose name differs from its id, that test hits the bug this step fixes: rename the file in the test to `<id>.toml`. Don't weaken any assertion.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q "id.starts_with('.')" crates/orrery-core/src/config.rs && ! grep -Pzq 'read_roles_from_dir\(&roles_dir\)\s*\.unwrap_or_default\(\)' crates/orrery-core/src/config.rs && grep -q 'the file must be named' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(config::tests::validate_rejects_path_ids|config::tests::load_rejects_mismatched_file_stem|config::tests::load_rejects_hand_edited_traversal_id|config::tests::remove_role_keeps_rules_when_peer_unreadable): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 66: MCP Write-Scope Hardening

* **Recommended Command:** `/goal`

Scope note: F62-1 (High: MCP write tools can reach `.orrery/`, and symlinks escape a scope) and F62-2 (an omitted `path_args` key skips the check).

```text
[STEP_ID]
STEP 66: MCP Write-Scope Hardening

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/mcp.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1352-1361 (§9.14.2; binding), 802-843 (§9.5)
  - crates/orrery-core/src/mcp.rs:36-91 (WriteScope, normalize_path_segments), 122-127 (McpGatekeeper fields; it derives Default), 204-260 (execute_for_role)
  - crates/orrery-core/src/engine.rs:1993 (build_engine `let mut gatekeeper = McpGatekeeper::new();`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `scopes_overlap` and `normalize_path_segments` keep their behavior. No change to `WriteScope::new`.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'fn resolve_write_path' crates/orrery-core/src/mcp.rs && grep -q 'if let Some(val) = args.get(arg_name)' crates/orrery-core/src/mcp.rs && sed -n 1352p $S | grep -q '^#### 9.14.2 '

[MUTATION_SPEC]
1. `WriteScope::contains`: after normalizing, `if path_segs.first() == Some(&".orrery") { return false; }`, before the empty-prefix check.
2. `execute_for_role`, write-tool loop: replace `if let Some(val) = args.get(arg_name)` with `let Some(val) = args.get(arg_name) else { return Err(Error::Security { message: format!("write tool '{server_id}:{tool}' is missing path argument '{arg_name}'") }); };`, then the existing string and `contains` checks.
3. `McpGatekeeper` gains `project_root: Option<PathBuf>` and `pub fn set_project_root(&mut self, root: PathBuf) { self.project_root = Some(root); }`.
4. Add `pub fn resolve_write_path(root: &Path, rel: &str) -> Result<PathBuf>` per §9.14.2: `fs::canonicalize(root)`, then walk `normalize_path_segments(rel)` (None → `Error::Security`). For each segment: `symlink_metadata(&next)` `Ok` → `fs::canonicalize(&next)` (an error → `Error::Security { message: format!("path '{rel}' contains an unresolvable entry") }`); `Err(NotFound)` → push that segment and the rest lexically and stop; another `Err` → `Error::Io`.
5. In `execute_for_role`, after `scope.contains(path_str)` passes and when `self.project_root` is `Some(root)`: `let canonical_root = fs::canonicalize(root)` (`Error::Io`); `let resolved = resolve_write_path(root, path_str)?;`. Fail with the §9.14.2 message unless `resolved.starts_with(&canonical_root)`, `!resolved.starts_with(canonical_root.join(".orrery"))`, and, when `!scope.prefixes().is_empty()`, some prefix has `resolved.starts_with(resolve_write_path(root, prefix)?)`.
6. engine.rs `build_engine`: right after `let mut gatekeeper = McpGatekeeper::new();`, add `gatekeeper.set_project_root(store.project_root().to_path_buf());`.
7. Tests in `mcp::tests` (symlink tests under `#[cfg(unix)]`, using `std::os::unix::fs::symlink` and `tempfile::TempDir`):
   - `write_scope_rejects_orrery_first_segment`: `anywhere().contains(".orrery/project.toml")` and `contains("./.orrery/x")` are false; `contains("src/.orrery/x")` is true.
   - `execute_rejects_missing_path_arg`: a write tool `fs:write_file` with `path_args = ["path"]`, called with `{}`, returns `Error::Security`.
   - `execute_rejects_symlink_escape`: root `r` with `r/src/` and `r/src/escape -> <second TempDir>`; `set_project_root(r)`; scope `["src"]`; `{"path": "src/escape/x"}` → `Error::Security`; `{"path": "src/ok.txt"}` → `Ok`.
   - `execute_rejects_symlink_into_orrery`: `r/.orrery/` exists and `r/src/o -> r/.orrery`; scope `anywhere()`; `{"path": "src/o/x"}` → `Error::Security`.
   Use `MockMcpTransport::new("fs").with_tool("write_file", json!({}))` and a role that allows `fs:write_file`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn resolve_write_path' crates/orrery-core/src/mcp.rs && grep -q 'pub fn set_project_root' crates/orrery-core/src/mcp.rs && grep -q 'is missing path argument' crates/orrery-core/src/mcp.rs && grep -q 'gatekeeper.set_project_root(store.project_root().to_path_buf());' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(mcp::tests::write_scope_rejects_orrery_first_segment|mcp::tests::execute_rejects_missing_path_arg|mcp::tests::execute_rejects_symlink_escape|mcp::tests::execute_rejects_symlink_into_orrery): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 67: MCP Timeouts

* **Recommended Command:** `/goal`

Scope note: F62-3 (High): there's no timeout anywhere in `mcp.rs`, so a stalled MCP server hangs `build_engine`, turns, gates and hooks.

```text
[STEP_ID]
STEP 67: MCP Timeouts

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/mcp.rs
  - crates/orrery-core/src/config.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1362-1367 (§9.14.3; binding), 1160-1192 (§9.11.2)
  - crates/orrery-core/src/config.rs:152-205 (RuntimeLimits, Default, validate), the `RuntimeLimits {` literals in config.rs tests (~3915-3970)
  - crates/orrery-core/src/mcp.rs: `RmcpTransport::connect_with_stream` (the two `rmcp::ServiceExt::serve(..).await` calls), `impl McpTransport for RmcpTransport` (`list_tools`, `call_tool`), `McpGatekeeper` and `execute_for_role` (after Step 66)
  - crates/orrery-core/src/engine.rs build_engine (the `set_project_root` line Step 66 added)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other limit changes. Timeouts aren't applied in `MockMcpTransport`.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub fn resolve_write_path' crates/orrery-core/src/mcp.rs && ! grep -q 'mcp_call_timeout_secs' crates/orrery-core/src/config.rs && sed -n 1362p $S | grep -q '^#### 9.14.3 '

[MUTATION_SPEC]
1. config.rs `RuntimeLimits`: add `pub mcp_call_timeout_secs: u64` after `model_idle_timeout_secs`, default `600`. In `validate`, right after the `model_idle_timeout_secs` check: `1..=86_400`, otherwise `Error::Validation { field: "limits.mcp_call_timeout_secs", message: "mcp_call_timeout_secs must be in 1..=86_400" }`. Add the field to every `RuntimeLimits { .. }` literal in the tests.
2. mcp.rs: `pub const MCP_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);`. Wrap both `rmcp::ServiceExt::serve(..)` awaits and the body of `RmcpTransport::list_tools` in `tokio::time::timeout(MCP_CONNECT_TIMEOUT, ..)`. On `Elapsed`, return `Error::Mcp { server_id, source: Box::new(std::io::Error::new(std::io::ErrorKind::TimedOut, "MCP handshake timed out after 60s")) }` (`"list_tools timed out after 60s"` for `list_tools`).
3. `McpGatekeeper` gains `call_timeout: Option<std::time::Duration>` and `pub fn set_call_timeout(&mut self, timeout: std::time::Duration)`. `execute_for_role`'s final `transport.call_tool(tool, args).await` runs inside `tokio::time::timeout(t, ..)` when `Some(t)`. Elapsed → `Error::Mcp { server_id: server_id.to_string(), source: Box::new(io::Error::new(TimedOut, format!("tool '{server_id}:{tool}' timed out after {}s", t.as_secs()))) }`.
4. engine.rs `build_engine`: next to `set_project_root`, add `gatekeeper.set_call_timeout(std::time::Duration::from_secs(project.limits.mcp_call_timeout_secs));`.
5. Tests:
   - `config::tests::limits_mcp_call_timeout_bounds`: the default is 600; 0 and 86_401 fail with field `limits.mcp_call_timeout_secs`; 1 and 86_400 pass.
   - `mcp::tests::execute_times_out_slow_tool` (`#[tokio::test]`): a test-only `struct SlowTransport` implementing `McpTransport` whose `call_tool` sleeps 30 s; `set_call_timeout(Duration::from_millis(50))`; `execute_for_role` returns `Error::Mcp` within 5 s (wrap the call in a 5 s `tokio::time::timeout` and assert the inner `Err`).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub mcp_call_timeout_secs: u64' crates/orrery-core/src/config.rs && grep -q 'pub const MCP_CONNECT_TIMEOUT' crates/orrery-core/src/mcp.rs && grep -q 'pub fn set_call_timeout' crates/orrery-core/src/mcp.rs && grep -Pzq 'set_call_timeout\(\s*std::time::Duration::from_secs\(\s*project\.limits\.mcp_call_timeout_secs,?\s*\),?\s*\)' crates/orrery-core/src/engine.rs && ! grep -q 'rustfmt::skip' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(config::tests::limits_mcp_call_timeout_bounds|mcp::tests::execute_times_out_slow_tool): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 68: MCP Stderr Bytes and Log Tail

* **Recommended Command:** `/goal`

Scope note: F62-4 (invalid UTF-8 on an MCP server's stderr ends the forwarder and closes the pipe; lines are unbounded) and F62-6 (`tail_log` ignores `live_stream_max_files` and fails on non-UTF-8).

```text
[STEP_ID]
STEP 68: MCP Stderr Bytes and Log Tail

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/mcp.rs
  - crates/orrery-core/src/stream_log.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1368-1378 (§9.14.4; binding), 1138-1159 (§9.11.1)
  - crates/orrery-core/src/mcp.rs `spawn_stderr_forwarder` (~542-558) and the test `stderr_forwarder_emits_redacted_notices`
  - crates/orrery-core/src/stream_log.rs `tail_log` (~355-376), `rotated_log_path`
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `spawn_stderr_forwarder` and `tail_log` keep their signatures and return types. The existing forwarder test stays unchanged and passing.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'while let Ok(Some(line)) = lines.next_line().await' crates/orrery-core/src/mcp.rs && grep -q 'rotated_log_path(log_dir, 2),' crates/orrery-core/src/stream_log.rs && sed -n 1368p $S | grep -q '^#### 9.14.4 '

[MUTATION_SPEC]
1. mcp.rs `spawn_stderr_forwarder`: replace the `BufReader::lines` loop with `use tokio::io::AsyncReadExt; let mut chunk = [0u8; 4096]; let mut pending: Vec<u8> = Vec::new();`. Loop on `stderr.read(&mut chunk).await`:
   - `Ok(0)` → emit the non-empty remainder and stop;
   - `Ok(n)` → extend `pending`, then while it holds a `b'\n'`, drain through it and emit the line (without `\n` and a trailing `\r`);
   - if `pending.len() >= 4096`, drain and emit 4096 bytes;
   - `Err(_)` → stop.

   Emitting means `let text = String::from_utf8_lossy(&bytes); if !text.trim().is_empty() { let _ = stream.emit(StreamEvent::notice(format!("[mcp:{server_id}] {text}"))); }`. The `let _ =` is spec'd: the forwarder has no caller to report to.
2. stream_log.rs `tail_log`: build the candidate list as `(1..=9).rev().map(|i| rotated_log_path(log_dir, i))` followed by `log_dir.join(LOG_FILE)`. Read each with `fs::read`, skipping `NotFound` as now, and take `String::from_utf8_lossy(&bytes).lines()`.
3. Tests:
   - `mcp::tests::stderr_forwarder_survives_invalid_utf8`: input `&b"ok\n\xff\xfebad\nafter\n"[..]` gives 3 notices: `"[mcp:fs] ok"`, `"[mcp:fs] \u{FFFD}\u{FFFD}bad"`, `"[mcp:fs] after"`.
   - `mcp::tests::stderr_forwarder_caps_long_lines`: 5000 × `b'a'` then `b"\n"` gives 2 notices, with 4096 and 904 `a`s after the `"[mcp:fs] "` prefix.
   - `stream_log::tests::tail_log_reads_high_rotations`: files `.log.4` = `"a\n"`, `.log.1` = `"b\n"`, `.log` = `"c\n"` → `tail_log(dir, 10)` is `["a", "b", "c"]`.
   - `stream_log::tests::tail_log_tolerates_invalid_utf8`: `.log` = `b"x\xffy\n"` → `Ok(["x\u{FFFD}y"])`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'lines.next_line().await' crates/orrery-core/src/mcp.rs && ! grep -q 'rotated_log_path(log_dir, 2),' crates/orrery-core/src/stream_log.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(mcp::tests::stderr_forwarder_survives_invalid_utf8|mcp::tests::stderr_forwarder_caps_long_lines|mcp::tests::stderr_forwarder_emits_redacted_notices|stream_log::tests::tail_log_reads_high_rotations|stream_log::tests::tail_log_tolerates_invalid_utf8): test$')" -eq 5

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 69: Engine Exit Shutdown and Stale Decisions

* **Recommended Command:** `/goal`

Scope note: F59-1 (High: inference servers Orrery started are never stopped) and the engine half of F63-4 (High: a stale queued decision answers the next pause).

```text
[STEP_ID]
STEP 69: Engine Exit Shutdown and Stale Decisions

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1379-1383 (§9.14.5; binding)
  - crates/orrery-core/src/engine.rs:346 (`pub async fn run`), 1068-1112 (`enter_awaiting_operator`, the only `operator_rx` reader), 2097-2190 (`test_context`), 4308-4317 (`set_max_concurrency`: rebuilding `ctx.resources`)
  - crates/orrery-core/src/docker.rs:289-326 (`InferenceCall`, `MockInferenceControl::calls`; it records `Stop(inference_id)`), 944 (`ResourceManager::shutdown`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other engine behavior changes. `run`'s signature is unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'async fn run_steps' crates/orrery-core/src/engine.rs && ! grep -q 'rx.try_recv().is_ok()' crates/orrery-core/src/engine.rs && sed -n 1379p $S | grep -q '^#### 9.14.5 '

[MUTATION_SPEC]
1. Rename the current `pub async fn run` body to `async fn run_steps(&self, opts: RunOptions, cancel: CancellationToken) -> Result<RunOutcome>`. The new `pub async fn run(&self, opts, cancel)` does `let result = self.run_steps(opts, cancel).await; if let Err(err) = self.ctx.resources.shutdown().await { self.ctx.stream.emit(StreamEvent::notice(format!("inference shutdown failed: {err}")))?; } result`.
2. `enter_awaiting_operator`: as its first statement, `{ let mut rx = self.operator_rx.lock().await; while rx.try_recv().is_ok() {} }`.
3. Tests (in `engine::tests`):
   - `run_stops_started_inference_on_exit` (`#[tokio::test]`): `test_context` with the `"router"` inference changed to `lifecycle: InferenceLifecycle::Container { name: "llama-test".into() }`, `mode: InferenceMode::Single`, `unload_after_stage: false`. Rebuild `ctx.resources` as `set_max_concurrency` does, keeping an `Arc<MockInferenceControl>` handle. Script one passing step and run with `wait_for_operator: false`; then `handle.calls()` contains `InferenceCall::Stop("router".into())`.
   - `stale_operator_decision_is_drained` (`#[tokio::test]`): send `OperatorDecision::Approve` on `engine.operator_sender()` *before* the run; script the orchestrator to `Escalate` on step 1; spawn `run` with `wait_for_operator: true`. Wait (timeout 5 s) for `EngineEvent::AwaitingOperator` on `engine.subscribe()`, then assert the run is still pending after 200 ms (`tokio::time::timeout(200ms, &mut handle)` is `Err`). Send `Reject { feedback: "x".into() }`, then cancel and await the handle.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'async fn run_steps' crates/orrery-core/src/engine.rs && grep -q 'while rx.try_recv().is_ok() {}' crates/orrery-core/src/engine.rs && grep -q 'inference shutdown failed: {err}' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(engine::tests::run_stops_started_inference_on_exit|engine::tests::stale_operator_decision_is_drained): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 70: Fresh Step Reports and Keychain Notices

* **Recommended Command:** `/goal`

Scope note: F59-5 (after `reset --step`, old reports feed the new prompts) and F59-3 (an unreadable keychain entry silently skips redaction).

```text
[STEP_ID]
STEP 70: Fresh Step Reports and Keychain Notices

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
  - crates/orrery-core/src/checkpoint.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1384-1387 (§9.14.6; binding)
  - crates/orrery-core/src/checkpoint.rs:422-470 (CheckpointManager: save_report, load_reports, delete_reports)
  - crates/orrery-core/src/engine.rs `run_steps` (after Step 69): the fresh-start `else` branch that sets `StepStatus::InProgress` and `state.round = 0`; `build_engine` (~1947-1990: the agent and server secret loops, the hub creation, `referenced_mcp_servers`); the test helper `init_project_with_agents`
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Report file naming and the `delete_reports` behavior are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'async fn run_steps' crates/orrery-core/src/engine.rs && ! grep -q 'pub fn clear_step' crates/orrery-core/src/checkpoint.rs && sed -n 1384p $S | grep -q '^#### 9.14.6 '

[MUTATION_SPEC]
1. checkpoint.rs: `pub fn clear_step(&self, step_number: usize) -> Result<()>` removes `self.root.join(format!("step_{step_number:03}"))` with `fs::remove_dir_all` when it exists. Use the same directory expression `save_report` uses; `NotFound` → `Ok`, other errors → `Error::Io`.
2. engine.rs fresh-start branch: before the `StepRunState` is built, `self.ctx.checkpoints.clear_step(step.number)?;`.
3. engine.rs `build_engine`: `let mut keychain_notices: Vec<String> = Vec::new();`.
   - Agent loop: only for agents whose id appears in some `project.stages[*].agent_ids`, `match backends.secrets.get(service, account) { Ok(secret) => redactor.register(&secret)?, Err(err) => keychain_notices.push(format!("keychain entry {service}/{account} for agent '{}' could not be read ({err}); it will not be redacted", agent.agent_id)) }`.
   - Server loop: only for servers in `referenced_mcp_servers(&project, &roles)` (compute it once before both loops and reuse it for the connect loop), with `"MCP server '<id>'"` in the message.
   - After the hub is created, emit each as `StreamEvent::notice(..)` with `?`.
4. Tests:
   - `checkpoint::tests::clear_step_removes_reports`: save two reports for step 2, then `clear_step(2)`; `load_reports(2, None)` is empty, and `clear_step(9)` is `Ok`.
   - `engine::tests::fresh_step_start_clears_old_reports`: before the run, `save_report` a stale report for step 1 with summary `"stale-from-before-reset"`. Run one passing step; no report from `load_reports(1, None)` has that summary.
   - `engine::tests::build_engine_warns_on_unreadable_keychain`: from `init_project_with_agents(dir, true)`, add a `CloudApi` agent `cloud-missing` (keychain `orrery.test.missing` / `testuser`, endpoint `https://api.example.com/v1/chat/completions`) and assign it to stage 1, with no secret stored. `build_engine` is `Ok`, and `recent(50)` has a `SystemNotice` containing `"orrery.test.missing/testuser for agent 'cloud-missing' could not be read"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn clear_step' crates/orrery-core/src/checkpoint.rs && grep -q 'checkpoints.clear_step(step.number)?' crates/orrery-core/src/engine.rs && grep -q 'it will not be redacted' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(checkpoint::tests::clear_step_removes_reports|engine::tests::fresh_step_start_clears_old_reports|engine::tests::build_engine_warns_on_unreadable_keychain): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 71: CLI Container Cleanup

* **Recommended Command:** `/goal`

Scope note: F61-1: cancelling during an AgentCli orchestrator turn leaks the container (secret env included) and its `agent_io` dir, and the first resume fails with a name conflict.

```text
[STEP_ID]
STEP 71: CLI Container Cleanup

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
  - crates/orrery-core/src/docker.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1388-1392 (§9.14.7; binding)
  - crates/orrery-core/src/llm.rs `CliContainerDriver::run_turn` (~1073-1230: `let name = cli_container_name(..)`, the `for _attempt in 0..2` loop)
  - crates/orrery-core/src/docker.rs `ResourceManager::end_stage` (~920-942: the remove + agent_io cleanup pattern to copy), `agent_io_dir` (~622), `MockContainerBackend` and `MockCall`
  - crates/orrery-core/src/engine.rs `handle_cancel` (~993-1012)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `end_stage`, `begin_stage` and `run_to_completion` stay as they are.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'pub async fn remove_cli_agent' crates/orrery-core/src/docker.rs && sed -n 1388p $S | grep -q '^#### 9.14.7 '

[MUTATION_SPEC]
1. llm.rs `run_turn`: right after `let name = cli_container_name(..);`, `self.backend.remove(&name).await?;` (backends return `Ok` for a missing container).
2. docker.rs `impl ResourceManager`: `pub async fn remove_cli_agent(&self, run_id: &uuid::Uuid, agent_id: &str) -> Result<()>` calls `self.backend.remove(&cli_container_name(run_id, agent_id)).await?`, then removes `agent_io_dir(&self.project_root, run_id, agent_id)` with `fs::remove_dir_all` when it exists (`Error::Io` on failure).
3. engine.rs `handle_cancel`: when the `current_lease` `take()` yields `None`, for each id in `self.ctx.project.stages.first().map(|s| s.agent_ids.clone()).unwrap_or_default()` whose agent (`self.find_agent(id)?`) has `AgentBackend::AgentCli { .. }`, call `self.ctx.resources.remove_cli_agent(&state.run_id, id).await?;`.
4. Tests:
   - `docker::tests::remove_cli_agent_removes_container_and_io`: create `agent_io_dir(root, &run_id, "cli-orch")/in`; `remove_cli_agent` → the mock backend recorded `MockCall::Remove(..)` of `cli_container_name(&run_id, "cli-orch")`, and the dir is gone.
   - `llm::tests::cli_driver_removes_stale_container_first`: with `MockContainerBackend`, the first recorded call naming that container is `MockCall::Remove(name)`, before `MockCall::RunToCompletion { name, .. }`.
   - `engine::tests::cancel_without_lease_removes_cli_orchestrator`: `test_context` whose stage-0 agent is changed to `AgentBackend::AgentCli` (image `busybox@sha256:` plus 64 zeros, command `["sh"]`, `WorkspaceMount::None`, 256 MB, 60 s, no keychain or secret_env), with `ctx.resources` rebuilt around a kept `Arc<MockContainerBackend>`; call `handle_cancel(&mut state, 0, &step)` directly with no lease open; the backend recorded `MockCall::Remove(cli_container_name(&state.run_id, <stage-0 agent id>))`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub async fn remove_cli_agent' crates/orrery-core/src/docker.rs && grep -q 'remove_cli_agent(&state.run_id' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(docker::tests::remove_cli_agent_removes_container_and_io|llm::tests::cli_driver_removes_stale_container_first|engine::tests::cancel_without_lease_removes_cli_orchestrator): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 72: Container Output Line Splitter

* **Recommended Command:** `/goal`

Scope note: F61-2: container output is split into lines per Docker frame, so lines break, and a secret split across two frames escapes redaction.

```text
[STEP_ID]
STEP 72: Container Output Line Splitter

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/docker.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1393-1398 (§9.14.8; binding)
  - crates/orrery-core/src/docker.rs `BollardContainerBackend::run_to_completion` (~1145-1230; the `reader` async block with `text.lines()`)
  - crates/orrery-core/src/llm.rs `LineBuffer` (~635: the UTF-8 boundary logic to mirror; read only)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The `ContainerBackend` trait and the `on_output` callback type are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'for line in text.lines()' crates/orrery-core/src/docker.rs && ! grep -q 'struct LineSplitter' crates/orrery-core/src/docker.rs && sed -n 1393p $S | grep -q '^#### 9.14.8 '

[MUTATION_SPEC]
1. docker.rs: `const MAX_OUTPUT_LINE_BYTES: usize = 4096;` and `#[derive(Default)] pub(crate) struct LineSplitter { pending: Vec<u8> }` with:
   - `pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<String>`: extend `pending`; while it holds `b'\n'`, drain through it and push `String::from_utf8_lossy` of the line without `\n` and a trailing `\r`. Then, while `pending.len() >= MAX_OUTPUT_LINE_BYTES`, cut at `match std::str::from_utf8(&pending[..MAX_OUTPUT_LINE_BYTES]) { Ok(_) => MAX_OUTPUT_LINE_BYTES, Err(e) if e.valid_up_to() > 0 => e.valid_up_to(), Err(_) => MAX_OUTPUT_LINE_BYTES }` and push that piece.
   - `pub(crate) fn finish(&mut self) -> Option<String>`: the non-empty remainder, lossy-decoded, leaving `pending` empty.
2. `run_to_completion`'s `reader`: `let mut out_lines = LineSplitter::default(); let mut err_lines = LineSplitter::default();`. For each chunk, pick the splitter by `matches!(chunk, LogOutput::StdErr { .. })` (import `bollard::container::LogOutput` as the existing code needs) and pass `chunk.as_ref()`; call `on_output` for every returned line. After the stream ends, call `finish()` on both.
3. Tests in `docker::tests`:
   - `line_splitter_joins_across_chunks`: push `b"hel"` → `[]`; push `b"lo\r\nwor"` → `["hello"]`; `finish()` → `Some("wor")`.
   - `line_splitter_keeps_utf8_across_chunks`: push `b"caf\xc3"` → `[]`; push `b"\xa9\n"` → `["café"]`.
   - `line_splitter_caps_long_lines`: push 4095 × `b'a'` followed by `"é"` (2 bytes, 4097 bytes total, no newline) → `["a"×4095]`, cut at the char boundary before `é`; then push `b"\n"` → `["é"]`. (Two pushes: the cap only applies to `pending` with no newline left in it.)
   - `line_splitter_keeps_secret_whole`: push `b"token sk-abc"` then `b"def123\n"` → exactly `["token sk-abcdef123"]`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub(crate) struct LineSplitter' crates/orrery-core/src/docker.rs && ! grep -q 'for line in text.lines()' crates/orrery-core/src/docker.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(docker::tests::line_splitter_joins_across_chunks|docker::tests::line_splitter_keeps_utf8_across_chunks|docker::tests::line_splitter_caps_long_lines|docker::tests::line_splitter_keeps_secret_whole): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 73: TUI Decisions, Interrupt and Shutdown on Error

* **Recommended Command:** `/goal`

Scope note: The TUI half of F63-4 (Approve/Reject stay live after sending), F63-1 (`[Stop]` with no task overwrites the message) and F63-8 (a terminal error skips `controller.shutdown`).

```text
[STEP_ID]
STEP 73: TUI Decisions, Interrupt and Shutdown on Error

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1399-1403 (§9.14.9; binding), 1261-1272 (§9.11.9, §9.11.10)
  - crates/orrery-tui/src/bridge.rs:372-375 (`AppAction::Interrupt`), 376-392 (Approve/Reject running branch), 601-710 (`run_tui`), 1136 (test `approve_reaches_operator_channel`), 1529-1560 (setup of `approve_without_running_engine_resumes`: an `AwaitingOperator` checkpoint with no task)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `EngineController` method signatures and channel sizes are unchanged. Don't change `app.rs` or `widgets.rs`.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'app.status_message = Some("Stopping…".into());' crates/orrery-tui/src/bridge.rs && ! grep -q 'let loop_result' crates/orrery-tui/src/bridge.rs && sed -n 1399p $S | grep -q '^#### 9.14.9 '

[MUTATION_SPEC]
1. Approve/Reject while `self.has_running_task()`: match `tx.try_send(decision)`: `Ok(())` → `app.awaiting_operator = false; app.status = RunStatus::Running;`; `Err(Full(_))` → the existing message; `Err(Closed(_))` → `app.status_message = Some("engine stopped; decision not sent".into())`.
2. `AppAction::Interrupt`: when `!self.has_running_task()`, set `app.status_message` to `"no run in progress; Approve or Reject the waiting step"` if `app.awaiting_operator`, else `"no run in progress"`, and return without cancelling. Otherwise keep the current behavior.
3. `run_tui`: wrap everything from `loop {` to the loop's end in `let loop_result: Result<()> = async { loop { … } Ok(()) }.await;`, so the existing `?`s and `return Err(..)`s inside become the block's. Then `controller.shutdown(&mut app).await;` and `loop_result`. Setup before the loop (terminal enter, sizes) keeps its `?`s.
4. Tests (in `bridge::tests`):
   - `approve_while_running_clears_awaiting`: as `approve_reaches_operator_channel`; after `handle(&AppAction::Approve, ..)`, `app.awaiting_operator` is `false` and `app.status == RunStatus::Running`.
   - `interrupt_without_task_keeps_awaiting_state`: as the setup of `approve_without_running_engine_resumes` (checkpoint `AwaitingOperator`, `load_initial_app`, no task); `handle(&AppAction::Interrupt, ..)` leaves `app.status == RunStatus::AwaitingOperator` and `app.awaiting_operator == true`, with the waiting-step message.
   `run_tui` needs a real terminal, so item 3 is checked by POST_GATE greps, not by a test.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'let loop_result: Result<()> = async' crates/orrery-tui/src/bridge.rs && grep -q 'no run in progress; Approve or Reject the waiting step' crates/orrery-tui/src/bridge.rs && test "$(grep -c 'controller.shutdown(&mut app).await;' crates/orrery-tui/src/bridge.rs)" -ge 1 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(bridge::tests::approve_while_running_clears_awaiting|bridge::tests::interrupt_without_task_keeps_awaiting_state): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 74: TUI Drain and Checkpoint Reconcile

* **Recommended Command:** `/goal`

Scope note: F63-3 (`drain_channels` is never called, and engine lag is silent) and F63-5 (TUI startup and ingest compare step counts instead of reconciling, and drop load errors).

```text
[STEP_ID]
STEP 74: TUI Drain and Checkpoint Reconcile

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1404-1412 (§9.14.10; binding)
  - crates/orrery-tui/src/bridge.rs: `drain_channels` (~136), the run task's `eng_sub.recv()` arm (`RecvError::Lagged(_) => {}`), `handle(AppAction::IngestPlan(..))` (~339-364), `load_initial_app` (~572-600), `run_tui` (after Step 73)
  - crates/orrery-core/src/checkpoint.rs:283-375 (`ReconcileOutcome`, `WorkflowCheckpoint::reconcile`; it returns `Err(Error::Engine)` with message "step edited; run `orrery reset --step N`" for an edited passed or active step)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `App` fields and `step()` are unchanged. Don't save the reconciled checkpoint (the TUI only views it).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'let loop_result: Result<()> = async' crates/orrery-tui/src/bridge.rs && ! grep -q 'fn load_step_statuses' crates/orrery-tui/src/bridge.rs && sed -n 1404p $S | grep -q '^#### 9.14.10 '

[MUTATION_SPEC]
1. `run_tui`: right after `let effects = step(&mut app, &regions, input);`, call `controller.drain_channels(&mut app, &regions); needs_redraw = true;`.
2. The run task's `eng_sub` arm: `Err(RecvError::Lagged(n)) => { let _ = stream_tx.try_send(StreamEvent::notice(format!("{n} engine events dropped; statuses may be stale"))); }`. The `let _ =` is spec'd, matching the stream-drop handling beside it.
3. `fn load_step_statuses(store: &ConfigStore, plan: &ImplementationPlan, app: &mut App) -> Vec<StepStatus>`: `CheckpointManager::new(store.orrery_dir().join("checkpoints")).load_state()`.
   - `Ok(Some(mut cp))` → `match cp.reconcile(plan) { Ok(_) => { set the AwaitingOperator fields as today when cp.step_statuses.get(cp.current_step_index) == Some(&StepStatus::AwaitingOperator); cp.step_statuses } Err(e) => { app.status_message = Some(e.to_string()); vec![Pending; plan.steps.len()] } }`
   - `Ok(None)` → all `Pending`.
   - `Err(e)` → all `Pending`, with `status_message = e.to_string()`.
4. `load_initial_app`: use it. Replace the `if let Ok(..) && let Ok(..)` with a `match` that sets `app.status_message = Some(format!("plan not loaded: {e}"))` on either error.
5. `IngestPlan`: after the plan parses and saves, `app.step_statuses = load_step_statuses(&self.store, &plan, app);` in place of the all-`Pending` reset.
6. Tests (in `bridge::tests`):
   - `initial_load_reconciles_appended_step`: a checkpoint for the 3-step plan with step 1 `Passed`; append a 4th step to the plan file; `load_initial_app` → statuses `[Passed, Pending, Pending, Pending]`.
   - `initial_load_reports_edited_step`: the same checkpoint; edit step 1's body → statuses all `Pending`, and `status_message` contains `"step edited"`.
   - `ingest_reconciles_checkpoint`: the same as the first, through `handle(&AppAction::IngestPlan(path), ..)`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn load_step_statuses' crates/orrery-tui/src/bridge.rs && grep -q 'controller.drain_channels(&mut app, &regions);' crates/orrery-tui/src/bridge.rs && grep -q 'engine events dropped; statuses may be stale' crates/orrery-tui/src/bridge.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(bridge::tests::initial_load_reconciles_appended_step|bridge::tests::initial_load_reports_edited_step|bridge::tests::ingest_reconciles_checkpoint): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 75: TUI Slot Replace and Footer Keys

* **Recommended Command:** `/goal`

Scope note: F63-2 (High: picking an agent for an occupied slot appends it) and F63-6 (footer Left/Right walk onto the hidden Approve/Reject).

```text
[STEP_ID]
STEP 75: TUI Slot Replace and Footer Keys

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1413-1417 (§9.14.11; binding)
  - crates/orrery-core/src/config.rs `ProjectConfig::assign_agent` / `remove_agent` (~521-560: the clone, validate_staging, commit pattern)
  - crates/orrery-tui/src/app.rs: `apply_selector_choice` agent branch (~607-645), `open_stage_canvas_selector` (~841-875), `handle_footer_menu_key` (~905-960), `approve_visible` (~224)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No change to `assign_agent`, `remove_agent`, the selector options or `widgets.rs`.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && ! grep -q 'pub fn replace_agent' crates/orrery-core/src/config.rs && sed -n 1413p $S | grep -q '^#### 9.14.11 '

[MUTATION_SPEC]
1. config.rs: `pub fn replace_agent(&mut self, index: usize, slot: usize, agent_id: impl Into<String>) -> Result<()>`. An out-of-range `index` gets the same error as `assign_agent`. An out-of-range `slot` → `Error::Validation { field: format!("stages[{index}].agent_ids"), message: format!("slot {slot} out of bounds (len {})", ..) }`. Otherwise clone, set `next.stages[index].agent_ids[slot] = agent_id.into()`, `next.validate_staging()?`, then `*self = next`.
2. app.rs `apply_selector_choice`, agent branch, not `REMOVE_OPTION`: if `slot < self.config.stages[stage].agent_ids.len()`, call `replace_agent(stage, slot, option.clone())`; on `Ok` → `refresh_warnings()` and `vec![AppAction::AssignAgent { stage, agent_id: option }]`; on `Err` → `status_message`. Otherwise keep `assign_agent`.
3. `handle_footer_menu_key`: first, `if !self.approve_visible() && (1..=2).contains(&self.footer_index) { self.footer_index = 0; }`. `Right`: increment, and while hidden and on 1 or 2, increment again (stop at 6). `Left`: decrement, and while hidden and on 1 or 2, decrement again (stop at 0).
4. Tests:
   - `config::tests::replace_agent_swaps_slot`: stage 1 `[a, b]` → `replace_agent(1, 0, "c")` gives `[c, b]`; slot 5 → `Err(Validation)`; replacing stage 0's agent keeps the 1-agent limit satisfied.
   - `app::tests::selector_replaces_occupied_slot`: stage 0 holds one agent and the roles/agents list has a second; open the selector on slot 1 (the agent slot), choose the second agent → `config.stages[0].agent_ids == [second]` and the actions are `[AssignAgent { stage: 0, agent_id: second }]`.
   - `app::tests::footer_nav_skips_hidden_buttons`: `awaiting_operator = false`, focus `FooterMenu`, index 0, `Right` → 3, `Left` → 0; with `awaiting_operator = true`, `Right` from 0 → 1.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn replace_agent' crates/orrery-core/src/config.rs && grep -q 'replace_agent(stage, slot' crates/orrery-tui/src/app.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(config::tests::replace_agent_swaps_slot): test$')" -eq 1 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(app::tests::selector_replaces_occupied_slot|app::tests::footer_nav_skips_hidden_buttons): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---
### STEP 76: CLI: add-cli Hyphens, Status Reconcile, Startup Notices

* **Recommended Command:** `/goal`

Scope note: F64-2 (High: `agent add-cli --command sh -c ..` exits 2 on `-c`), F64-1 (`status` doesn't reconcile the checkpoint) and F64-3 (`run` misses the engine's startup notices, and lag is silent).

```text
[STEP_ID]
STEP 76: CLI: add-cli Hyphens, Status Reconcile, Startup Notices

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/src/commands.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1418-1421 (§9.14.12; binding), 581-620 (§7)
  - crates/orrery-cli/src/args.rs:180-215 (`AgentCmd::AddCli`, `#[arg(long, required = true, num_args = 1..)] command`), the args tests module
  - crates/orrery-cli/src/commands.rs:731-780 (`dispatch_run`), 827-870 (`dispatch_status`), the test `logs_tail_shows_redacted_lines` (CLI test harness pattern)
  - crates/orrery-core/src/engine.rs:342-344 (`subscribe_stream`: add the accessor next to it)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the `recent_stream` accessor is added to engine.rs. No other flag changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'num_args = 1..)]' crates/orrery-cli/src/args.rs && ! grep -q 'pub fn recent_stream' crates/orrery-core/src/engine.rs && sed -n 1418p $S | grep -q '^#### 9.14.12 '

[MUTATION_SPEC]
1. args.rs `AddCli.command`: `#[arg(long, required = true, num_args = 1.., allow_hyphen_values = true, help = "Container command and its arguments; must be the last option")]`.
2. engine.rs: `pub fn recent_stream(&self, limit: usize) -> Result<Vec<StreamEvent>> { self.ctx.stream.recent(limit) }`, next to `subscribe_stream`.
3. commands.rs `dispatch_run`: right after `let mut stream_rx = engine.subscribe_stream();`, `for ev in engine.recent_stream(usize::MAX)? { write_stdout_line(ctx, &format_stream_event(&ev))?; }`. In the `select!`, `Err(RecvError::Lagged(n)) => { write_stdout_line(ctx, &format!("[SystemNotice] -: {n} stream events dropped"))?; }`.
4. commands.rs `dispatch_status`: `Some(mut cp) => { cp.reconcile(&plan)?; … }`, so an edited step makes `status` fail with the reconcile error.
5. Tests:
   - in args.rs tests, `add_cli_accepts_hyphenated_command`: parse `["orrery","agent","add-cli","--id","c1","--name","C1","--image","busybox@sha256:<64 zeros>","--mount","ro","--command","sh","-c","true"]` → `command == ["sh","-c","true"]` and mount `ro`;
   - in commands.rs tests, `status_reports_edited_step`: a checkpoint with step 1 `Passed`, then step 1's plan body edited → `dispatch` of `status` is `Err`, and the message contains `"step edited"`;
   - in commands.rs tests, `run_prints_startup_notices`: a project with an MCP server that no role references (as `build_engine_skips_unused_server` sets up in engine tests), using the CLI test backends → captured stdout contains `"is not used by this workflow"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'allow_hyphen_values = true, help = "Container command and its arguments; must be the last option"' crates/orrery-cli/src/args.rs && grep -q 'pub fn recent_stream' crates/orrery-core/src/engine.rs && grep -q 'stream events dropped' crates/orrery-cli/src/commands.rs && grep -q 'cp.reconcile(&plan)?' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-cli --bins --locked -- --list 2>/dev/null | grep -cE '^(args::tests::add_cli_accepts_hyphenated_command|commands::tests::status_reports_edited_step|commands::tests::run_prints_startup_notices): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase I — parked Low tidy-ups (Steps 77–79)

**Phase goal (frozen until the phase ends):** fix the four cheap Low items the operator picked from the Phase H Parked list (2026-11-17): the `LineSplitter` cap gap, the MCP stderr UTF-8 cut, the `remove_role` deletion order, and the §7 `add-cli` synopsis. Minimal fixes only. Design: spec §9.15 (`ORRERY_TECHNICAL_SPECIFICATION.md:1423-1433`).

Written 2026-11-17 against `119aa59`. The §7 synopsis fix is a spec-only change, made by Claude in the planning commit (spec line 598 now ends with `--command <ARG>...`), so it has no step. Each remaining step edits one file.

### STEP 77: Line Splitter Caps Every Line

* **Recommended Command:** `/goal`

Scope note: Parked (Step 72 validation): a line whose `\n` arrives in the same chunk is drained before the cap, so it can exceed `MAX_OUTPUT_LINE_BYTES`.

```text
[STEP_ID]
STEP 77: Line Splitter Caps Every Line

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/docker.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1426-1427 (§9.15.1; binding), 1393-1398 (§9.14.8)
  - crates/orrery-core/src/docker.rs:1052-1091 (`MAX_OUTPUT_LINE_BYTES`, `LineSplitter`, `push`, `finish`), 2584-2620 (the four `line_splitter_*` tests)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `run_to_completion` and the four existing `line_splitter_*` tests are unchanged. `push` and `finish` keep their signatures.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub(crate) struct LineSplitter' crates/orrery-core/src/docker.rs && ! grep -q 'fn char_cut' crates/orrery-core/src/docker.rs && sed -n 1426p $S | grep -q '^#### 9.15.1 '

[MUTATION_SPEC]
1. docker.rs, a private free function next to `LineSplitter`: `fn char_cut(bytes: &[u8]) -> usize` (caller guarantees `bytes.len() >= MAX_OUTPUT_LINE_BYTES`) returning `match std::str::from_utf8(&bytes[..MAX_OUTPUT_LINE_BYTES]) { Ok(_) => MAX_OUTPUT_LINE_BYTES, Err(e) if e.valid_up_to() > 0 => e.valid_up_to(), Err(_) => MAX_OUTPUT_LINE_BYTES }`.
2. A private free function `fn push_capped(lines: &mut Vec<String>, raw: &[u8])`: `let mut rest = raw; while rest.len() > MAX_OUTPUT_LINE_BYTES { let cut = char_cut(rest); lines.push(String::from_utf8_lossy(&rest[..cut]).into_owned()); rest = &rest[cut..]; } lines.push(String::from_utf8_lossy(rest).into_owned());`. Note `>`, not `>=`: a piece of exactly the cap is pushed whole, so there is never an empty trailing piece, and an empty line still yields one `""`.
3. `push`, newline loop: after stripping `\n` and a trailing `\r`, call `push_capped(&mut lines, &raw)` instead of pushing the lossy line directly.
4. `push`, pending loop: keep `while self.pending.len() >= MAX_OUTPUT_LINE_BYTES`, but compute the cut with `let cut = char_cut(&self.pending);`.
5. Tests in `docker::tests`:
   - `line_splitter_caps_newline_terminated_lines`: one `push` of 4095 × `b'a'` + `"é"` (2 bytes) + `b"\n"` → `["a"×4095, "é"]`.
   - `line_splitter_exact_multiple_has_no_empty_piece`: one `push` of 8192 × `b'a'` + `b"\n"` → `["a"×4096, "a"×4096]` (exactly two items).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn char_cut(bytes: &\[u8\]) -> usize' crates/orrery-core/src/docker.rs && grep -q 'fn push_capped(lines: &mut Vec<String>, raw: &\[u8\])' crates/orrery-core/src/docker.rs && grep -q 'while rest.len() > MAX_OUTPUT_LINE_BYTES' crates/orrery-core/src/docker.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^docker::tests::line_splitter_[a-z0-9_]+: test$')" -eq 6 && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(docker::tests::line_splitter_caps_newline_terminated_lines|docker::tests::line_splitter_exact_multiple_has_no_empty_piece): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 78: MCP Stderr Uses the Line Splitter

* **Recommended Command:** `/goal`

Scope note: Parked (Step 68 validation): `spawn_stderr_forwarder`'s `pending.drain(..4096)` can split a multi-byte UTF-8 character, which then shows as U+FFFD on both sides.

```text
[STEP_ID]
STEP 78: MCP Stderr Uses the Line Splitter

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/mcp.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1429-1430 (§9.15.2; binding), 1368-1378 (§9.14.4)
  - crates/orrery-core/src/mcp.rs:648-690 (`spawn_stderr_forwarder`), 1422-1500 (tests `stderr_forwarder_emits_redacted_notices`, `stderr_forwarder_survives_invalid_utf8`, `stderr_forwarder_caps_long_lines`)
  - crates/orrery-core/src/docker.rs: `LineSplitter` (`pub(crate)`, `Default`, `push(&mut self, &[u8]) -> Vec<String>`, `finish(&mut self) -> Option<String>`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES (docker.rs is read-only here). The forwarder's signature, the `[mcp:<id>] ` prefix and blank-line suppression are unchanged. The three existing `stderr_forwarder_*` tests are unchanged and must still pass.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pending.drain(..4096)' crates/orrery-core/src/mcp.rs && grep -q 'fn push_capped' crates/orrery-core/src/docker.rs && sed -n 1429p $S | grep -q '^#### 9.15.2 '

[MUTATION_SPEC]
1. `spawn_stderr_forwarder`'s task body becomes:
   - `use tokio::io::AsyncReadExt; let mut stderr = stderr; let mut chunk = [0u8; 4096]; let mut lines = crate::docker::LineSplitter::default();`
   - `let emit = |text: &str| { if !text.trim().is_empty() { let _ = stream.emit(StreamEvent::notice(format!("[mcp:{server_id}] {text}"))); } };`
   - `while let Ok(n) = stderr.read(&mut chunk).await { if n == 0 { break; } for line in lines.push(&chunk[..n]) { emit(&line); } }`
   - after the loop (EOF or read error alike): `if let Some(rest) = lines.finish() { emit(&rest); }`
   The `pending` vector, the manual newline loop and `pending.drain(..4096)` are removed.
2. Test in `mcp::tests`: `stderr_forwarder_keeps_utf8_at_cut` (`#[tokio::test]`, hub set up as in `stderr_forwarder_caps_long_lines`): input `std::io::Cursor::new(..)` of 4095 × `b'a'` + `"é"` + `b"\n"` → `hub.recent(10)` texts are exactly `[format!("[mcp:fs] {}", "a".repeat(4095)), "[mcp:fs] é"]`, and no event text contains `'\u{FFFD}'`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'crate::docker::LineSplitter::default()' crates/orrery-core/src/mcp.rs && ! grep -q 'pending.drain(..4096)' crates/orrery-core/src/mcp.rs && grep -q 'lines.finish()' crates/orrery-core/src/mcp.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(mcp::tests::stderr_forwarder_keeps_utf8_at_cut|mcp::tests::stderr_forwarder_emits_redacted_notices|mcp::tests::stderr_forwarder_survives_invalid_utf8|mcp::tests::stderr_forwarder_caps_long_lines): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 79: remove_role Checks Peers First

* **Recommended Command:** `/goal`

Scope note: Parked (Step 65 validation): `remove_role` deletes the role's TOML before the fallible peer scan, so an unreadable peer file makes the command fail with the role already gone.

```text
[STEP_ID]
STEP 79: remove_role Checks Peers First

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1432-1433 (§9.15.3; binding), 1346-1351 (§9.14.1)
  - crates/orrery-core/src/config.rs:1823-1860 (`ConfigStore::remove_role`), 4190-4220 (test `remove_role_keeps_rules_when_peer_unreadable`: setup pattern)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only `remove_role`'s body and the two new tests change. The not-found error and the `validate_config_file_id` call are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'fn remove_role_keeps_rules_when_peer_unreadable' crates/orrery-core/src/config.rs && ! grep -q 'let orphaned_rules' crates/orrery-core/src/config.rs && sed -n 1432p $S | grep -q '^#### 9.15.3 '

[MUTATION_SPEC]
1. `remove_role`, after `let role = Self::read_single_role(&roles_dir, &role_toml_path)?;` and before any deletion:
   `let orphaned_rules = match resolve_safe_within_dir(&roles_dir, Path::new(&role.rules_file), "rules_file") { Ok(rules_path) if rules_path.exists() => { let still_used = Self::read_roles_from_dir(&roles_dir)?.iter().any(|other| other.role_id != role.role_id && other.rules_file == role.rules_file); (!still_used).then_some(rules_path) } _ => None };`
   The `other.role_id != role.role_id` filter is required: the role's own TOML still exists during the scan.
2. Then `fs::remove_file(&role_toml_path)` (same `Error::Io` mapping as now), then `if let Some(rules_path) = orphaned_rules { fs::remove_file(&rules_path).map_err(|source| Error::Io { path: rules_path, source })?; }`. The old post-delete `if let Ok(rules_path) = … && rules_path.exists()` block is removed.
3. Tests in `config::tests`:
   - `remove_role_keeps_toml_when_peer_unreadable`: the setup of `remove_role_keeps_rules_when_peer_unreadable` (two roles sharing `shared.md`, plus `broken.toml` containing `role_id = [\n`); `remove_role("role-one")` is `Err`, and both `roles/role-one.toml` and `roles/shared.md` still exist.
   - `remove_role_deletes_own_rules_after_peer_scan`: `init_project`, then `save_role` of `solo` (rules `solo.md`) and `other` (rules `other.md`); `remove_role("solo")` is `Ok`; `roles/solo.toml` and `roles/solo.md` are gone; `roles/other.toml` and `roles/other.md` still exist.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'let orphaned_rules' crates/orrery-core/src/config.rs && grep -q 'other.role_id != role.role_id' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(config::tests::remove_role_keeps_toml_when_peer_unreadable|config::tests::remove_role_deletes_own_rules_after_peer_scan|config::tests::remove_role_keeps_rules_when_peer_unreadable): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase J — secret-handling Lows (Steps 80–83)

**Phase goal (frozen until the phase ends):** fix the three Phase G Lows that touch secret handling, picked by the operator on 2026-11-17:
- F63-9: the TUI shows run errors without redacting them.
- F64-5: the CLI prints run errors without redacting them, and its secret input makes a second plaintext copy.
- F62-5: the MCP HTTP bearer token goes into rmcp as a plain `String`.

Minimal fixes only. Design: spec §9.16 (`ORRERY_TECHNICAL_SPECIFICATION.md:1435-1450`).

Written 2026-11-17 against `2639c13`. The other 13 Phase G Lows stay parked in the validation notes. F63-9's non-secret parts (the build-failure stream notice and clearing `status_message`) aren't in scope.

### STEP 80: Redacted Run Errors in the CLI

* **Recommended Command:** `/goal`

Scope note: F64-5, error half: `main` prints `render_error(&err)` without redaction, so a run error carrying a registered secret reaches stderr in plaintext.

```text
[STEP_ID]
STEP 80: Redacted Run Errors in the CLI

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1438-1440 (§9.16.1; binding)
  - crates/orrery-core/src/engine.rs:342-350 (`subscribe_stream`, `recent_stream`: add `redact` next to them)
  - crates/orrery-core/src/security.rs:158-190 (`SecretRedactor::redact(&self, &str) -> Result<String>`), crates/orrery-core/src/stream_log.rs:316 (`LiveStreamHub::redactor`)
  - crates/orrery-cli/src/commands.rs:37-59 (`render_error`, `exit_code_for`, `write_stdout_line`), 731-786 (`dispatch_run`), 2655-2720 (`push_one_step_pass`, `setup_runnable_project`), 3115-3125 (`InMemorySecretStore::set` usage)
  - crates/orrery-cli/src/main.rs (read-only: its `Err` arm stays as is)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only `redact` is added to engine.rs. Only `dispatch_run`'s handling of `outcome_res` and one new test change in commands.rs. Errors returned before `build_engine` succeeds keep propagating with `?`.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub fn recent_stream' crates/orrery-core/src/engine.rs && ! grep -q 'pub fn redact(&self, text: &str) -> String' crates/orrery-core/src/engine.rs && grep -q 'match outcome_res? {' crates/orrery-cli/src/commands.rs && sed -n 1438p $S | grep -q '^#### 9.16.1 '

[MUTATION_SPEC]
1. engine.rs, next to `recent_stream`: `pub fn redact(&self, text: &str) -> String { self.ctx.stream.redactor().redact(text).unwrap_or_else(|_| "[error text withheld: redactor unavailable]".to_string()) }`.
2. commands.rs `dispatch_run`: replace `match outcome_res? {` with `let outcome = match outcome_res { Ok(outcome) => outcome, Err(err) => { let text = engine.redact(&render_error(&err)); writeln!(ctx.err, "{text}").map_err(|source| Error::Io { path: PathBuf::from("<stderr>"), source })?; return Ok(exit_code_for(&err)); } }; match outcome {` (the three outcome arms are unchanged).
3. Tests:
   - `engine::tests::redact_masks_registered_secret`: `test_context`, register `SecretValue::new("sk-test-leak-123")` on `ctx.stream.redactor()`, build the engine; `engine.redact("echo sk-test-leak-123 done")` contains `"[REDACTED]"` and not `"sk-test-leak-123"`.
   - `commands::tests::run_error_is_redacted`: `setup_runnable_project` with a one-step plan and `secrets` holding `orrery.test` / `testuser` = `sk-test-leak-123`. Then, through `ConfigStore::new(dir, None)`: `save_agent` a `CloudApi` agent `cloud-orch` (endpoint `https://api.example.com/v1/chat/completions`, model `cloud-model`, temperature 0.0, 8192 context, keychain `orrery.test` / `testuser`), and `load_project` → `replace_agent(0, 0, "cloud-orch")` → `save_project`. Push `driver.push("cloud-orch", Err(Error::Agent { agent_id: "cloud-orch".into(), message: "upstream echoed sk-test-leak-123".into() }))`. `dispatch(Command::Run { r#loop: false, cycles: None, step: None }, ..)` is `Ok(1)`; the captured stderr contains `"[REDACTED]"` and does not contain `"sk-test-leak-123"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn redact(&self, text: &str) -> String' crates/orrery-core/src/engine.rs && grep -q 'error text withheld: redactor unavailable' crates/orrery-core/src/engine.rs && grep -q 'engine.redact(&render_error(&err))' crates/orrery-cli/src/commands.rs && ! grep -q 'match outcome_res? {' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::redact_masks_registered_secret: test$')" -eq 1 && test "$(cargo test -p orrery-cli --bins --locked -- --list 2>/dev/null | grep -cE '^commands::tests::run_error_is_redacted: test$')" -eq 1

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 81: Redacted Run Errors in the TUI

* **Recommended Command:** `/goal`

Scope note: F63-9, secret half: the run task sends `err.to_string()` straight to `stream_tx`, bypassing the hub's redactor, and `apply_task_result` puts the same text in `status_message`.

```text
[STEP_ID]
STEP 81: Redacted Run Errors in the TUI

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1442-1443 (§9.16.2; binding)
  - crates/orrery-tui/src/bridge.rs:102 (`task: Option<JoinHandle<Result<RunOutcome>>>`), 145-164 (`apply_task_result`), 166-218 (`poll_finished`, `shutdown`), 228-336 (`start_run` and the run task), 865-919 (`setup_project_dir`, `make_mock_backends`)
  - crates/orrery-core/src/engine.rs: `WorkflowEngine::redact(&self, text: &str) -> String` (added by Step 80)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The select loop, `drain_remaining`, and the build-failure behavior (no stream notice) are unchanged. `status_message` is not cleared anywhere new.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'pub fn redact(&self, text: &str) -> String' crates/orrery-core/src/engine.rs && grep -q 'task: Option<JoinHandle<Result<RunOutcome>>>' crates/orrery-tui/src/bridge.rs && sed -n 1442p $S | grep -q '^#### 9.16.2 '

[MUTATION_SPEC]
1. `EngineController.task`: `Option<JoinHandle<std::result::Result<RunOutcome, String>>>`.
2. The run task: `let backends = (make_backends)().map_err(|e| e.to_string())?; let engine = build_engine(&store, backends).await.map_err(|e| e.to_string())?;`. After `drain_remaining(..)`: `let res = res.map_err(|err| engine.redact(&err.to_string()));` then `if let Err(ref text) = res { let _ = stream_tx.try_send(StreamEvent { kind: StreamEventKind::Error, text: text.clone(), ..StreamEvent::notice("") }); }` and return `res`.
3. `apply_task_result(app, res: std::result::Result<std::result::Result<RunOutcome, String>, String>) -> bool`: the `Ok(Err(text))` arm sets `app.status_message = Some(text)`; the other arms are unchanged. `poll_finished` and `shutdown` keep calling it as now.
4. Test in `bridge::tests`: `run_error_is_redacted_in_tui` (`#[tokio::test]`): `setup_project_dir(ValidationMode::Auto)`; `store.save_agent` a `CloudApi` agent `cloud-orch` (endpoint `https://api.example.com/v1/chat/completions`, model `cloud-model`, temperature 0.0, 8192 context, keychain `orrery.test` / `testuser`); `app.config.replace_agent(0, 0, "cloud-orch")` then `store.save_project(&app.config)`. The backends factory returns `make_mock_backends(driver)` with `secrets` replaced by an `InMemorySecretStore` holding `orrery.test` / `testuser` = `sk-test-leak-123`. `driver.push("cloud-orch", Err(Error::Agent { agent_id: "cloud-orch".into(), message: "upstream echoed sk-test-leak-123".into() }))`. `handle(&AppAction::Run, ..)`, then loop `poll_finished` (5 s timeout, 20 ms sleeps) until it returns `true`. Then `app.status == RunStatus::Error`, `app.status_message` contains `"[REDACTED]"` and not `"sk-test-leak-123"`, and no `app.stream` event text contains `"sk-test-leak-123"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'engine.redact(&err.to_string())' crates/orrery-tui/src/bridge.rs && grep -q 'JoinHandle<std::result::Result<RunOutcome, String>>' crates/orrery-tui/src/bridge.rs && ! grep -q 'text: err.to_string(),' crates/orrery-tui/src/bridge.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^bridge::tests::run_error_is_redacted_in_tui: test$')" -eq 1

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 82: MCP Bearer Header

* **Recommended Command:** `/goal`

Scope note: F62-5 (re-reviewed): `cfg.auth_header(secret.expose())` keeps the token in rmcp's `Debug`-deriving config as a plain `Option<String>`, cloned per request, and never checks it is a valid header value.

```text
[STEP_ID]
STEP 82: MCP Bearer Header

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/mcp.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1445-1446 (§9.16.3; binding)
  - crates/orrery-core/src/mcp.rs:604-628 (`McpTransportConfig::StreamableHttp` arm of `connect_with_stream`)
  - crates/orrery-core/src/llm.rs:611-633 (`auth_header_value`: the `Zeroizing` + `set_sensitive` pattern to copy)
  - rmcp 3.9.0 `StreamableHttpClientTransportConfig::custom_headers(HashMap<HeaderName, HeaderValue>)`; `http` 1.5.0 is the only `http` in Cargo.lock, so `reqwest::header` types are the same types
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No Cargo.toml change. The both-or-neither keychain check and the connect timeouts are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && grep -q 'cfg = cfg.auth_header(secret.expose());' crates/orrery-core/src/mcp.rs && ! grep -q 'fn mcp_bearer_headers' crates/orrery-core/src/mcp.rs && sed -n 1445p $S | grep -q '^#### 9.16.3 '

[MUTATION_SPEC]
1. mcp.rs, a free function: `pub(crate) fn mcp_bearer_headers(secret: &SecretValue) -> Result<std::collections::HashMap<reqwest::header::HeaderName, reqwest::header::HeaderValue>>`: `let bearer = zeroize::Zeroizing::new(format!("Bearer {}", secret.expose())); let mut value = reqwest::header::HeaderValue::from_str(&bearer).map_err(|_| Error::Validation { field: "keychain".to_string(), message: "MCP bearer token is not a valid HTTP header value".to_string() })?; value.set_sensitive(true); Ok(std::collections::HashMap::from([(reqwest::header::AUTHORIZATION, value)]))`.
2. The `(Some(svc), Some(acc))` arm: `let secret = secrets.get(svc, acc)?; cfg = cfg.custom_headers(mcp_bearer_headers(&secret)?);`. No `auth_header` call remains.
3. Tests in `mcp::tests`:
   - `mcp_bearer_headers_are_sensitive`: `mcp_bearer_headers(&SecretValue::new("tok-123"))` has exactly one entry, under `AUTHORIZATION`; its value `to_str()` is `"Bearer tok-123"`, `is_sensitive()` is true, and `format!("{value:?}")` does not contain `"tok-123"`.
   - `mcp_bearer_headers_reject_invalid`: `mcp_bearer_headers(&SecretValue::new("bad\ntoken"))` is `Err(Error::Validation { .. })`, and its `to_string()` does not contain `"bad"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub(crate) fn mcp_bearer_headers' crates/orrery-core/src/mcp.rs && grep -q 'cfg.custom_headers(mcp_bearer_headers(&secret)?)' crates/orrery-core/src/mcp.rs && ! grep -q 'auth_header(' crates/orrery-core/src/mcp.rs && grep -q 'set_sensitive(true)' crates/orrery-core/src/mcp.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(mcp::tests::mcp_bearer_headers_are_sensitive|mcp::tests::mcp_bearer_headers_reject_invalid): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 83: Secret Input Without Copies

* **Recommended Command:** `/goal`

Scope note: F64-5, copy half: `trim_end_matches(..).to_string()` allocates a second plaintext copy of the secret and drops the original without zeroizing it.

```text
[STEP_ID]
STEP 83: Secret Input Without Copies

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/main.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1448-1449 (§9.16.4; binding)
  - crates/orrery-cli/src/main.rs:15-37 (`read_secret_from_stdin`, `read_secret_input`)
  - crates/orrery-cli/src/commands.rs:690-700 (the caller moves the `String` into `SecretValue::new`, which zeroizes on drop)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `main`'s body and both functions' signatures are unchanged. No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && cargo test --workspace --locked >/dev/null 2>&1 && test "$(grep -c "trim_end_matches(\['\\\\r', '\\\\n'\]).to_string()" crates/orrery-cli/src/main.rs)" -eq 2 && ! grep -q 'fn trim_line_end_in_place' crates/orrery-cli/src/main.rs && sed -n 1448p $S | grep -q '^#### 9.16.4 '

[MUTATION_SPEC]
1. main.rs: `fn trim_line_end_in_place(mut s: String) -> String { let len = s.trim_end_matches(['\r', '\n']).len(); s.truncate(len); s }`.
2. `read_secret_from_stdin` returns `Ok(trim_line_end_in_place(line))`; `read_secret_input`'s TTY branch returns `Ok(trim_line_end_in_place(value))`. No `.to_string()` copy of the secret remains.
3. A `#[cfg(test)] mod tests` at the end of main.rs with `trim_line_end_keeps_allocation`: `let mut s = String::with_capacity(32); s.push_str("tok\r\n"); let ptr = s.as_ptr(); let out = trim_line_end_in_place(s);` → `out == "tok"` and `out.as_ptr() == ptr`; and `trim_line_end_in_place("plain".to_string()) == "plain"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn trim_line_end_in_place(mut s: String) -> String' crates/orrery-cli/src/main.rs && ! grep -q "trim_end_matches(\['\\\\r', '\\\\n'\]).to_string()" crates/orrery-cli/src/main.rs && test "$(cargo test -p orrery-cli --bins --locked -- --list 2>/dev/null | grep -cE '^tests::trim_line_end_keeps_allocation: test$')" -eq 1

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---


## Phase K — chrono to jiff, then GitHub CI (Steps 84–87)

**Phase goal (frozen until the phase ends):** drop `chrono` from Orrery's own code in favor of `jiff` (RUSTSEC-2026-0543: chrono is unmaintained), and add the project's first GitHub Actions workflow so the fmt, clippy and test gates run on every push and pull request.

Written 2026-11-18 against `96b5270`. Facts checked while planning:
- `chrono` is used only in `orrery-core` (`checkpoint.rs`, `stream_log.rs`, `llm.rs`, `engine.rs`). `orrery-tui` and `orrery-cli` have no direct use.
- `rmcp 3.9` still depends on `chrono` (`cargo tree -i chrono`). Step 84 removes only our direct dependency. The RUSTSEC-2026-0543 ignore in `deny.toml` stays until rmcp drops chrono; Step 85 rewords it.
- `jiff::Timestamp` serializes through `Display` as RFC 3339 with a `Z` suffix, the same shape chrono wrote (`2026-11-13T18:00:00Z`, or nine fractional digits). Step 84 pins that with tests instead of assuming it, because checkpoints and the live stream log written by older builds must still load.
- The live-backend tests sit behind the `live-backends` feature (`crates/orrery-core/tests/live_*.rs`, `required-features`), so `cargo test --workspace --locked` already skips them. CI needs no exclusion list and no secrets.
- `dbus-secret-service-keyring-store` needs `libdbus-1-dev` and `pkg-config` on the build host, so the CI runner must install them (Step 86).
- Out of scope, by operator choice (2026-11-18): CI jobs for `cargo deny`, `cargo llvm-cov` and aarch64. Those gates stay in each step's `POST_GATE`.

### STEP 84: Swap chrono for jiff in orrery-core

* **Recommended Command:** `/goal`

Scope note: the timestamp type is shared by four files, so none of them compiles alone. This is one mechanical step over four source files. Splitting it would leave a tree that doesn't build.

```text
[STEP_ID]
STEP 84: orrery-core uses jiff::Timestamp instead of chrono::DateTime<Utc>; chrono is no longer a direct dependency

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - Cargo.lock
  - crates/orrery-core/Cargo.toml
  - crates/orrery-core/src/checkpoint.rs
  - crates/orrery-core/src/stream_log.rs
  - crates/orrery-core/src/llm.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/checkpoint.rs:215-218, 255-258 (`StampedReport.recorded_at`, `HookResult.recorded_at`)
  - crates/orrery-core/src/checkpoint.rs:556-562 (`mod tests` imports), 852, 929, 984, 1286 (`Utc.with_ymd_and_hms(..)` in tests)
  - crates/orrery-core/src/stream_log.rs:9, 31, 42 (`StreamEvent.timestamp`, `StreamEvent::notice`)
  - crates/orrery-core/src/llm.rs:8, 1246 (imports)
  - crates/orrery-core/src/engine.rs:6, 2138 (imports)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Field names, field order, `serde` attributes and every public signature other than the timestamp type stay the same. No new dependency besides `jiff`. orrery-tui and orrery-cli are not edited (they have no direct chrono use).

[PRE_GATE]
grep -q '^chrono = ' Cargo.toml && ! grep -q '^jiff' Cargo.toml && test "$(grep -rlE 'use chrono|chrono::' crates | wc -l)" -eq 4 && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. Cargo.toml (workspace `[workspace.dependencies]`): remove the `chrono = ...` line. Add, in alphabetical position (after `futures-util`): `jiff = { version = "1.0.1", default-features = false, features = ["std", "serde"] }`. Why: only UTC instants are used, so no time-zone database is needed; `std` gives `Timestamp::now()`.
2. crates/orrery-core/Cargo.toml: replace `chrono.workspace = true` with `jiff.workspace = true`, kept in alphabetical order (after `futures-util.workspace = true`, before `keyring-core.workspace = true`).
3. checkpoint.rs: `recorded_at: chrono::DateTime<chrono::Utc>` becomes `recorded_at: jiff::Timestamp` in both structs (lines 217 and 257). In `mod tests`, replace `use chrono::{TimeZone, Utc};` with `use jiff::Timestamp;`. Replace each `Utc.with_ymd_and_hms(2026, 11, 13, H, M, 0).unwrap()` (4 sites) with `"2026-11-13THH:MM:00Z".parse::<Timestamp>().unwrap()` using the same hour and minute (18:00, 19:00, 19:30, 19:30).
4. stream_log.rs: `use chrono::{DateTime, Utc};` becomes `use jiff::Timestamp;`; `timestamp: DateTime<Utc>` becomes `timestamp: Timestamp`; every `Utc::now()` becomes `Timestamp::now()` (non-test code at line 42 and 251). In `mod tests`, `use chrono::Utc;` becomes `use jiff::Timestamp;` and its `Utc::now()` becomes `Timestamp::now()`.
5. llm.rs and engine.rs: `use chrono::Utc;` becomes `use jiff::Timestamp;` at the top of each file and in each `mod tests`; every `Utc::now()` becomes `Timestamp::now()`. No other edits. Keep the import blocks in rustfmt order.
6. Tests (all use `serde_json`, already a dependency):
   - checkpoint.rs `mod tests`, `stamped_report_reads_legacy_timestamp`: build a `StampedReport { step_number: 7, plan_step_sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string(), round: 1, stage_index: 0, role_id: "orchestrator".to_string(), agent_id: "local-orch".to_string(), recorded_at: Timestamp::UNIX_EPOCH, report: base_report(ReportStatus::Dispatch) }`. For each text in `["2026-11-13T18:00:00Z", "2026-11-13T10:00:00.123456789Z"]`: `let mut value = serde_json::to_value(&stamped).unwrap(); value["recorded_at"] = serde_json::json!(text);` then `let decoded: StampedReport = serde_json::from_value(value).unwrap();`. Assert `decoded.recorded_at == text.parse::<Timestamp>().unwrap()` and `serde_json::to_value(&decoded).unwrap()["recorded_at"] == text`. Why: pins that timestamps written by the chrono-era builds still load and re-serialize unchanged.
   - checkpoint.rs `mod tests`, `hook_result_reads_legacy_timestamp`: the same loop over a `HookResult { event: HookEvent::StepStart, step_number: 2, tool: "git:status".to_string(), success: true, output: "clean".to_string(), recorded_at: Timestamp::UNIX_EPOCH }`.
   - stream_log.rs `mod tests`, `stream_event_reads_legacy_timestamp`: the same loop over `StreamEvent::notice("hello")`, using the `"timestamp"` key.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -rnE 'use chrono|chrono::|^chrono' crates Cargo.toml && grep -q '^jiff = ' Cargo.toml && grep -q '^jiff.workspace = true' crates/orrery-core/Cargo.toml && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(checkpoint::tests::stamped_report_reads_legacy_timestamp|checkpoint::tests::hook_result_reads_legacy_timestamp|stream_log::tests::stream_event_reads_legacy_timestamp): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 85: Spec and deny.toml Follow Step 84

* **Recommended Command:** `/goal`

Scope note: docs and config only. The advisory ignore stays because `rmcp 3.9` still pulls in chrono.

```text
[STEP_ID]
STEP 85: the spec names jiff instead of chrono, and the deny.toml ignore says chrono now arrives only through rmcp

[SCOPE_LOCK]
ALLOWED_FILES:
  - ORRERY_TECHNICAL_SPECIFICATION.md
  - deny.toml
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:96 (dependency table row for `chrono`)
  - ORRERY_TECHNICAL_SPECIFICATION.md:737, 752 (`recorded_at: chrono::DateTime<chrono::Utc>`)
  - ORRERY_TECHNICAL_SPECIFICATION.md:782 (`StreamEvent`, `timestamp: DateTime<Utc>`)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1318 (`timestamp: Utc::now()`)
  - deny.toml:4-9 (the `ignore` entry)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The RUSTSEC-2026-0543 entry is NOT removed: `cargo deny check` fails without it while rmcp depends on chrono. No other spec line changes.

[PRE_GATE]
grep -q 'jiff = ' Cargo.toml && test "$(grep -cE 'chrono|Utc' ORRERY_TECHNICAL_SPECIFICATION.md)" -eq 5 && grep -q 'RUSTSEC-2026-0543' deny.toml

[MUTATION_SPEC]
1. Spec line 96: replace the `chrono` table row with `| `jiff` | `jiff = { version = "1.0.1", default-features = false, features = ["std", "serde"] }` | Timestamps: `jiff::Timestamp` (UTC instant, RFC 3339 with `Z` on the wire). Replaced chrono in Step 84 | Step 7 |`. Keep the row's position and column count.
2. Spec lines 737 and 752: `chrono::DateTime<chrono::Utc>` becomes `jiff::Timestamp`.
3. Spec line 782: `timestamp: DateTime<Utc>` becomes `timestamp: Timestamp`. Spec line 1318: `Utc::now()` becomes `Timestamp::now()`.
4. deny.toml: replace the comment and `reason` of the RUSTSEC-2026-0543 entry. Comment: `# chrono is unmaintained (all versions; no safe upgrade). orrery-core no longer uses it (Step 84), but rmcp 3.9 still depends on it, so it stays in the tree. Revisit when rmcp drops chrono. Accepted 2026-11-17, narrowed 2026-11-18.` Reason: `"chrono unmaintained; transitive via rmcp 3.9 only, no safe upgrade"`. The `id` stays.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && test "$(grep -cE 'chrono|Utc' ORRERY_TECHNICAL_SPECIFICATION.md)" -eq 1 && grep -q 'Replaced chrono in Step 84' ORRERY_TECHNICAL_SPECIFICATION.md && grep -q 'transitive via rmcp 3.9 only' deny.toml && grep -q 'RUSTSEC-2026-0543' deny.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 86: GitHub Actions CI Workflow

* **Recommended Command:** `/goal`

Scope note: the repo has no `.github/` directory. One workflow, one job. `deny`, `llvm-cov` and aarch64 are out of scope by operator choice.

```text
[STEP_ID]
STEP 86: .github/workflows/ci.yml runs fmt, clippy and tests on every push to main and every pull request

[SCOPE_LOCK]
ALLOWED_FILES:
  - .github/workflows/ci.yml (NEW)
READ_ONLY_REFS:
  - Cargo.toml:5 (`rust-version = "1.99.1"`)
  - README.md:5-13 (Requirements: libdbus-1-dev and pkg-config)
  - crates/orrery-core/Cargo.toml:`[[test]]` tables (the live tests need the `live-backends` feature, so a default test run skips them)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No secrets, no deploy or release job, no third-party actions: `actions/checkout` is the only `uses:`. No `cargo deny`, `cargo llvm-cov` or aarch64 job.

[PRE_GATE]
test ! -e .github && grep -q '^jiff = ' Cargo.toml && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. Create `.github/workflows/ci.yml` with `name: CI`.
2. `on:` `push` with `branches: [main]`, and `pull_request`.
3. Top-level `permissions: { contents: read }` and `env: { CARGO_TERM_COLOR: always }`.
4. Top-level `concurrency: { group: ci-${{ github.workflow }}-${{ github.ref }}, cancel-in-progress: true }`.
5. One job, `gates`, `runs-on: ubuntu-latest`, `timeout-minutes: 30`. Steps, in order:
   a. `uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1`
   b. Install system packages: `sudo apt-get update && sudo apt-get install -y --no-install-recommends libdbus-1-dev pkg-config`. Why: `dbus-secret-service-keyring-store` links libdbus.
   c. Install the toolchain from `rust-version`: `rustup toolchain install 1.99.1 --profile minimal --component rustfmt --component clippy && rustup default 1.99.1`. Why: runners ship rustup, so no third-party action is needed.
   d. `cargo fmt --all -- --check`
   e. `cargo clippy --workspace --all-targets --locked -- -D warnings`
   f. `cargo test --workspace --locked`
   Give each of d–f its own `name:`. No `continue-on-error` anywhere.
6. Do not add a build cache. Why: it would need a third-party action; revisit if CI time hurts.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && python3 -c "import sys,yaml; yaml.safe_load(open('.github/workflows/ci.yml'))" && grep -q 'actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1' .github/workflows/ci.yml && grep -q 'libdbus-1-dev' .github/workflows/ci.yml && grep -q 'cargo clippy --workspace --all-targets --locked -- -D warnings' .github/workflows/ci.yml && grep -q 'cargo test --workspace --locked' .github/workflows/ci.yml && test "$(grep -c 'uses:' .github/workflows/ci.yml)" -eq 1 && ! grep -q 'continue-on-error' .github/workflows/ci.yml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 87: README CI Section

* **Recommended Command:** `/goal`

Scope note: the README must state only what has been verified. The section says what the workflow runs; the first green run on GitHub is the operator's check (`[USER] CI-1`).

```text
[STEP_ID]
STEP 87: the README has a CI section naming what the workflow runs and how to run the same gates locally

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - README.md:135-152 (`## Live-backend tests`; the new section goes directly above it)
  - .github/workflows/ci.yml (the three gate commands)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other README section changes.

[PRE_GATE]
test -f .github/workflows/ci.yml && grep -q '^## Live-backend tests' README.md && ! grep -q '^## CI' README.md

[MUTATION_SPEC]
1. README.md: add `## CI` directly above `## Live-backend tests`. Content: one sentence that `.github/workflows/ci.yml` runs on every push to `main` and every pull request; the three gates as a `bash` code block (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`); one sentence that CI runs on Ubuntu x86_64 with Rust 1.99.1 and installs `libdbus-1-dev` and `pkg-config`; one sentence that the live-backend tests are not run in CI because they need a feature flag and real backends. State nothing about `cargo deny`, coverage or aarch64 in CI.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q '^## CI' README.md && grep -q 'libdbus-1-dev' README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### User Step: CI-1

After Step 86 is committed, the operator pushes a branch and opens a pull request. The check is that the `CI` workflow's `gates` job goes green. This is the only place the workflow itself runs; the local gates prove the commands, not the YAML on GitHub's runner.

---

## Phase L — configured tool arguments for hooks and gates (Steps 88–92, User Step NEB-1)

**Phase goal (frozen until the phase ends):** let hooks and gates send fixed, configured arguments next to the `orrery` object, so Orrery can drive Nebulous MCP tools that need them (`git_commit_documented` needs `summary`, and only commits with `dry_run: false`). Existing `project.toml` files load unchanged. Done when User Step NEB-1 shows the `on_step_pass` hook committing `.tracker/` with `dry_run: false`, and not committing with `dry_run` left out. Design: spec §9.17 (`ORRERY_TECHNICAL_SPECIFICATION.md:1451-1472`).

Written 2026-11-18 against `b1a58bc`. Facts checked while planning:
- `toml 1.1.5` round-trips a `serde_json::Map<String, serde_json::Value>` field (inline tables, arrays, nested tables, ints, floats, bools), and a config with no `args` key loads with an empty map. It fails to serialize a JSON `null` (`UnsupportedType(Some("unit"))`), which is why `validate_tool_args` rejects `null` before `save_project` writes anything (`save_project` runs `validate_staging` first, `config.rs:1727-1736`).
- Gate args go in a parallel `gate_args` map keyed by tool ref, so `gate_tools = ["server:tool", …]` keeps its shape.
- Nebulous `git_commit_documented` (`Nebulous/crates/backend_core/src/mcp/mod.rs:2235-2290`) deserializes its args without `deny_unknown_fields`, so the extra `orrery` key is ignored. `dry_run` defaults to `true`; `summary` must be non-empty.
- `neb mcp` picks its project from the registry's **active** project first and the working directory second (`resolve_active_storage`, same file, 171-189). User Step NEB-1 switches the active project first so the commit can't land in the wrong repo.
- Adding `HookConfig.args` breaks every `HookConfig { .. }` literal: 1 in `config.rs` tests, 17 in `engine.rs` tests, 2 in `commands.rs`, 1 in `widgets.rs`. Step 88 fixes them with one added line each.

### STEP 88: Hook and Gate Args in Config

* **Recommended Command:** `/goal`

Scope note: four source files, but `engine.rs`, `commands.rs` and `widgets.rs` only get one `args: Default::default(),` line per existing `HookConfig` literal so the workspace compiles. All logic is in `config.rs`.

```text
[STEP_ID]
STEP 88: HookConfig gains args and ProjectConfig gains gate_args (JSON objects, default empty); validation rejects the reserved 'orrery' key, null values, and gate_args keys not in gate_tools

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
  - crates/orrery-core/src/engine.rs (test literals only)
  - crates/orrery-cli/src/commands.rs (two literals only)
  - crates/orrery-tui/src/widgets.rs (one test literal only)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1454-1458 (§9.17.1; binding)
  - crates/orrery-core/src/config.rs:1-10 (imports), 60-73 (`HookConfig`, `HookConfig::validate`), 123-138 (`HooksConfig::validate` field names), 224-243 (`ProjectConfig`), 245-273 (`default_template`), 374-378 (`gate_tools` loop in `validate_staging`), 1328-1346 (`validate_concrete_tool_ref`), 2995-3020 (`hooks_and_inference_validation_edges`)
  - crates/orrery-core/src/config.rs:1727-1736 (`save_project` runs `validate_staging` before `toml::to_string_pretty`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `gate_tools` stays `Vec<String>`. No change to `tool`, `on_failure`, their serde attributes, or `#[serde(deny_unknown_fields)]`. No engine logic change (Step 89). No CLI logic change (Step 90): `commands.rs:282` gets `args: Default::default(),` only.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1454p $S | grep -q '^#### 9.17.1 ' && ! grep -q 'pub gate_args' crates/orrery-core/src/config.rs && ! grep -q 'fn validate_tool_args' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs imports: add `use std::collections::BTreeMap;` in rustfmt order (first `std` line, before `use std::ffi::OsStr;`).
2. config.rs `HookConfig`: after `on_failure`, add
   `#[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]`
   `pub args: serde_json::Map<String, serde_json::Value>,`
   Keep the existing derives (`serde_json::Map` and `Value` implement `Eq`).
3. config.rs, directly after `validate_concrete_tool_ref`: add
   `pub fn validate_tool_args(args: &serde_json::Map<String, serde_json::Value>, field: &str) -> Result<()>`
   - `args.contains_key("orrery")` → `Err(Error::Validation { field: field.to_string(), message: "'orrery' is reserved for Orrery's call context".to_string() })`.
   - any value in `args` holds a JSON null at any depth → `Err(Error::Validation { field: field.to_string(), message: "null is not allowed (project.toml can't store it)".to_string() })`. Use a private recursive helper `fn json_contains_null(value: &serde_json::Value) -> bool` (`Null` → true; `Array` → any element; `Object` → any value; else false).
   - otherwise `Ok(())`.
   Why null: `toml` can't serialize unit, so `save_project` would fail after the edit with an unhelpful error.
4. config.rs `HookConfig::validate(&self, field)`: after the `validate_concrete_tool_ref` call add
   `let args_field = format!("{}.args", field.strip_suffix(".tool").unwrap_or(field));`
   `validate_tool_args(&self.args, &args_field)?;`
   So `"hooks.on_step_pass.tool"` reports args errors as `"hooks.on_step_pass.args"`.
5. config.rs `ProjectConfig`: directly after `gate_tools`, add
   `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`
   `pub gate_args: BTreeMap<String, serde_json::Map<String, serde_json::Value>>,`
   `default_template`: add `gate_args: BTreeMap::new(),` after `gate_tools: Vec::new(),`.
6. config.rs `validate_staging`: directly after the `gate_tools` loop, add
   `for (key, args) in &self.gate_args {`
   `    let field = format!("gate_args.\"{key}\"");`
   `    if !self.gate_tools.iter().any(|t| t == key) { return Err(Error::Validation { field, message: format!("no gate_tools entry '{key}'") }); }`
   `    validate_tool_args(args, &field)?;`
   `}`
7. Every other `HookConfig { .. }` struct literal in the workspace gets `args: Default::default(),` as its last field and nothing else: `config.rs` test at ~3001, all 19 in `engine.rs` `mod tests` (`grep -n 'HookConfig {' crates/orrery-core/src/engine.rs`), `commands.rs` ~282 and ~1606, `widgets.rs` ~1256.
8. Tests in config.rs `mod tests` (build JSON maps with `serde_json::json!({..}).as_object().unwrap().clone()`):
   - `hook_and_gate_args_round_trip_toml`: `let mut cfg = ProjectConfig::default_template("args-proj");` set `cfg.hooks.on_step_pass = Some(HookConfig { tool: "neb:git_commit_documented".to_string(), on_failure: HookFailure::Halt, args: <{"summary": "orrery step pass", "dry_run": false}> })`, `cfg.gate_tools = vec!["neb:gate_run".to_string()]`, `cfg.gate_args.insert("neb:gate_run".to_string(), <{"profile": "ci", "paths": ["src"]}>)`. Assert `cfg.validate_staging()` is `Ok`. `let text = toml::to_string_pretty(&cfg).unwrap(); let back: ProjectConfig = toml::from_str(&text).unwrap();` assert `back == cfg`.
   - `hook_without_args_loads_empty_and_omits_key`: `let hook: HookConfig = toml::from_str("tool = \"git:commit\"\n").unwrap();` assert `hook.args.is_empty()`; assert `!toml::to_string(&hook).unwrap().contains("args")`. Then `let cfg = ProjectConfig::default_template("p");` assert `cfg.gate_args.is_empty()` and `!toml::to_string_pretty(&cfg).unwrap().contains("gate_args")`.
   - `tool_args_reject_reserved_orrery_key`: hook on `on_step_pass` with tool `"neb:git_commit_documented"` and args `{"orrery": {}}` → `validate_staging()` is `Err(Error::Validation { field, .. })` with `field == "hooks.on_step_pass.args"`. Separately, a fresh template with `gate_tools = ["neb:gate_run"]` and `gate_args["neb:gate_run"] = {"orrery": 1}` → `field == "gate_args.\"neb:gate_run\""`.
   - `tool_args_reject_null`: hook on `on_step_start` (tool `"git:status"`) with args `{"a": {"b": [1, null]}}` → `Err(Error::Validation { field, message })` with `field == "hooks.on_step_start.args"` and `message.contains("null")`.
   - `gate_args_key_must_be_gate_tool`: template with empty `gate_tools` and `gate_args["neb:gate_run"] = {}` → `Err(Error::Validation { field, .. })` with `field == "gate_args.\"neb:gate_run\""`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn validate_tool_args(args: &serde_json::Map<String, serde_json::Value>, field: &str) -> Result<()>' crates/orrery-core/src/config.rs && grep -q 'pub gate_args: BTreeMap<String, serde_json::Map<String, serde_json::Value>>' crates/orrery-core/src/config.rs && grep -q 'pub args: serde_json::Map<String, serde_json::Value>' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(hook_and_gate_args_round_trip_toml|hook_without_args_loads_empty_and_omits_key|tool_args_reject_reserved_orrery_key|tool_args_reject_null|gate_args_key_must_be_gate_tool): test$')" -eq 5

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 89: Merge Configured Args into Hook and Gate Calls

* **Recommended Command:** `/goal`

Scope note: one file. The `orrery` object's contents don't change; only where it sits.

```text
[STEP_ID]
STEP 89: a pure pub fn merge_tool_args builds call args from configured args plus the orrery object, and run_hook / run_gates use it

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1460-1462 (§9.17.2; binding)
  - crates/orrery-core/src/engine.rs:1292-1330 (`run_hook`, its `let args = serde_json::json!({ "orrery": .. })`)
  - crates/orrery-core/src/engine.rs:1392-1432 (`run_gates`, its `args` and the per-tool loop passing `args.clone()`)
  - crates/orrery-core/src/engine.rs:1945 (`pub fn referenced_mcp_servers`: the new fn goes directly above it)
  - crates/orrery-core/src/engine.rs:2166 (`test_context`), 2358 (`script_passing_step`), 3427-3470 (`gate_failure_blocks_pass`: gate test setup), 4052-4096 (`step_pass_hook_runs_after_pass`: hook test setup)
  - crates/orrery-core/src/mcp.rs:391 (`MockMcpTransport::calls() -> Vec<(String, serde_json::Value)>`)
  - crates/orrery-core/src/config.rs (`HookConfig.args`, `ProjectConfig.gate_args`, from Step 88)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The keys and values inside the `orrery` object stay exactly as they are. No change to hook role, gate role, `WriteScope`, success/failure handling or event emission.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1460p $S | grep -q '^#### 9.17.2 ' && grep -q 'pub gate_args: BTreeMap' crates/orrery-core/src/config.rs && ! grep -q 'pub fn merge_tool_args' crates/orrery-core/src/engine.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. engine.rs, directly above `pub fn referenced_mcp_servers`:
   `pub fn merge_tool_args(configured: &serde_json::Map<String, serde_json::Value>, orrery: serde_json::Value) -> serde_json::Value {`
   `    let mut merged = configured.clone();`
   `    merged.insert("orrery".to_string(), orrery);`
   `    serde_json::Value::Object(merged)`
   `}`
   Let rustfmt wrap the signature; no `#[rustfmt::skip]`.
   Why insert last: config validation already rejects an `orrery` key; inserting last means Orrery's object still wins if a config bypassed validation.
2. `run_hook`: replace `let args = serde_json::json!({ "orrery": { <fields> } });` with `let orrery = serde_json::json!({ <the same fields> });` then `let args = merge_tool_args(&hook_cfg.args, orrery);`.
3. `run_gates`: replace `let args = serde_json::json!({ "orrery": { <fields> } });` with `let orrery = serde_json::json!({ <the same fields, "event": "gate"> });` and `let no_args = serde_json::Map::new();`. Inside the `for (idx, tool_ref)` loop, before `execute_for_role`: `let args = merge_tool_args(self.ctx.project.gate_args.get(tool_ref).unwrap_or(&no_args), orrery.clone());` and pass `args` (not `args.clone()`).
4. Tests in engine.rs `mod tests` (maps via `serde_json::json!({..}).as_object().unwrap().clone()`):
   - `merge_tool_args_adds_orrery_and_keeps_configured`: configured `{"summary": "s", "dry_run": false}`, orrery `json!({"event": "step_pass"})` → result `== json!({"summary": "s", "dry_run": false, "orrery": {"event": "step_pass"}})`.
   - `merge_tool_args_empty_config_is_orrery_only`: `serde_json::Map::new()`, orrery `json!({"event": "gate"})` → `== json!({"orrery": {"event": "gate"}})`.
   - `merge_tool_args_orrery_wins_over_configured`: configured `{"orrery": "x", "a": 1}`, orrery `json!({"event": "halt"})` → `== json!({"a": 1, "orrery": {"event": "halt"}})`.
   - `step_pass_hook_sends_configured_args`: copy `step_pass_hook_runs_after_pass`'s setup with `HookConfig { tool: "git:tag".to_string(), on_failure: HookFailure::Halt, args: <{"summary": "orrery step pass", "dry_run": false}> }`. After the run (`RunOutcome::Completed { steps_passed: 1 }`): `calls.len() == 1`, `calls[0].1["summary"] == "orrery step pass"`, `calls[0].1["dry_run"] == false`, `calls[0].1["orrery"]["event"] == "step_pass"`.
   - `gate_sends_per_tool_args`: `test_context` with orch/imp/val as in `gate_failure_blocks_pass`; `ctx.project.gate_tools = vec!["cargo:test".to_string(), "cargo:clippy".to_string()]`; `ctx.project.gate_args.insert("cargo:test".to_string(), <{"profile": "ci"}>)`; transport `MockMcpTransport::new("cargo")` `.with_tool("test", json!({"content": [{"type": "text", "text": "ok"}]}))` `.with_tool("clippy", json!({"content": [{"type": "text", "text": "clean"}]}))`, registered on a `McpGatekeeper` as in that test; `script_passing_step(&mock, "orch", "imp", "val")`. Run → `RunOutcome::Completed { steps_passed: 1 }`. `calls.len() == 2`; `calls[0].0 == "test"`, `calls[0].1["profile"] == "ci"`, `calls[0].1["orrery"]["event"] == "gate"`; `calls[1].0 == "clippy"`, `calls[1].1.get("profile").is_none()`, `calls[1].1["orrery"]["event"] == "gate"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn merge_tool_args(' crates/orrery-core/src/engine.rs && grep -q 'merge_tool_args(&hook_cfg.args, orrery)' crates/orrery-core/src/engine.rs && grep -q 'gate_args.get(tool_ref)' crates/orrery-core/src/engine.rs && test "$(grep -c 'let orrery = serde_json::json!({' crates/orrery-core/src/engine.rs)" -eq 2 && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(merge_tool_args_adds_orrery_and_keeps_configured|merge_tool_args_empty_config_is_orrery_only|merge_tool_args_orrery_wins_over_configured|step_pass_hook_sends_configured_args|gate_sends_per_tool_args): test$')" -eq 5

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 90: CLI --args for Hooks and gate args

* **Recommended Command:** `/goal`

Scope note: two files. Reserved-key and null checks are not repeated in the CLI: `save_project` runs `validate_staging` (Step 88), so a bad value fails before anything is written.

```text
[STEP_ID]
STEP 90: orrery hook set takes --args <JSON>, orrery gate args <SERVER:TOOL> <JSON> sets per-gate args, gate set drops stale gate_args and gate clear clears them

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1464-1467 (§9.17.3; binding)
  - crates/orrery-cli/src/args.rs:384-391 (`GateCmd`), 428-442 (`HookCmd`), 448-638 (`every_spec_row_parses` rows array, `hook` rows at ~612-623)
  - crates/orrery-cli/src/commands.rs:251-303 (`dispatch_gate`, `dispatch_hook`), 305-313 (`edit_project`: load, mutate, `save_project`), 1510-1620 (`gate_set_and_clear`, `hook_set_and_clear`: test setup to copy)
  - crates/orrery-core/src/config.rs:1727-1736 (`save_project` → `validate_staging`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `GateCmd::Set { tools }` and `GateCmd::Clear` keep their argv shape. No change to other subcommands.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1464p $S | grep -q '^#### 9.17.3 ' && grep -q 'pub fn merge_tool_args' crates/orrery-core/src/engine.rs && ! grep -q 'fn parse_tool_args' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. args.rs `HookCmd::Set`: after `on_failure`, add `#[arg(long)] args: Option<String>,`.
2. args.rs `GateCmd`: add variant `Args { tool: String, json: String },` between `Set` and `Clear`. Subcommand name is `args` (clap's default kebab-case of the variant).
3. args.rs `every_spec_row_parses` rows: add `&["orrery", "hook", "set", "pass", "neb:git_commit_documented", "--args", "{\"dry_run\":false}"]` and `&["orrery", "gate", "args", "fs:test", "{\"profile\":\"ci\"}"]`.
4. commands.rs: private `fn parse_tool_args(text: &str, field: &str) -> Result<serde_json::Map<String, serde_json::Value>>`: `serde_json::from_str::<serde_json::Value>(text)`; parse error → `Error::Validation { field: field.to_string(), message: format!("invalid JSON: {e}") }`; `Value::Object(map)` → `Ok(map)`; any other value → `Error::Validation { field: field.to_string(), message: "expected a JSON object".to_string() }`.
5. commands.rs `dispatch_hook` `HookCmd::Set`: destructure `args`; `let args = match args { Some(text) => parse_tool_args(&text, "--args")?, None => serde_json::Map::new() };` and use it in the `HookConfig` literal (replacing Step 88's `args: Default::default()` there).
6. commands.rs `dispatch_gate`:
   - `Set { tools }`: inside `edit_project`, `cfg.gate_args.retain(|key, _| tools.contains(key));` before `cfg.gate_tools = tools;`.
   - `Clear`: also `cfg.gate_args.clear();`.
   - new `Args { tool, json }`: `let args = parse_tool_args(&json, "gate args")?;` then `edit_project`: if `!cfg.gate_tools.contains(&tool)` → `Err(Error::Validation { field: "gate args".to_string(), message: format!("'{tool}' is not in gate_tools; run 'orrery gate set' first") })`; if `args.is_empty()` → `cfg.gate_args.remove(&tool)`, else `cfg.gate_args.insert(tool.clone(), args)`. Print `Cleared gate args for <tool>` or `Set gate args for <tool>` with `write_stdout_line`. Return `Ok(0)`.
7. Existing tests: `hook_set_and_clear`'s `HookCmd::Set { .. }` literal gets `args: None`. No other existing test changes.
8. New tests in commands.rs `mod tests` (each starts with `TempDir`, `test_ctx()` and `Command::Init` as `hook_set_and_clear` does):
   - `hook_set_with_args_saves_them`: `HookCmd::Set { event: HookEventArg::Pass, tool: "neb:git_commit_documented".to_string(), on_failure: HookFailureArg::Halt, args: Some(r#"{"summary":"orrery step pass","dry_run":false}"#.to_string()) }` → code 0; loaded `cfg.hooks.on_step_pass.unwrap().args == json!({"summary": "orrery step pass", "dry_run": false}).as_object().unwrap().clone()`.
   - `hook_set_rejects_bad_args`: `args: Some(r#"{"orrery":{}}"#)` → `dispatch` returns `Err(Error::Validation { field, .. })` with `field == "hooks.on_step_pass.args"`, and the loaded config's `on_step_pass` is `None`. Then `args: Some("[1]")` → `Err(Error::Validation { field, .. })` with `field == "--args"`.
   - `gate_args_set_replace_and_clear`: `gate set fs:test fs:lint`; `GateCmd::Args { tool: "fs:test", json: r#"{"profile":"ci"}"# }` → code 0, `cfg.gate_args["fs:test"]["profile"] == "ci"`; `Args { tool: "fs:missing", json: "{}" }` → `Err(Error::Validation { field, .. })` with `field == "gate args"`; `Args { tool: "fs:test", json: "{}" }` → `gate_args` empty; set `{"profile":"ci"}` again, then `gate set fs:lint` → `gate_args` empty; set `fs:lint` args `{"x":1}`, then `GateCmd::Clear` → `gate_tools` and `gate_args` both empty.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn parse_tool_args(' crates/orrery-cli/src/commands.rs && grep -q 'gate_args.retain' crates/orrery-cli/src/commands.rs && grep -q 'Args { tool: String, json: String }' crates/orrery-cli/src/args.rs && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(hook_set_with_args_saves_them|hook_set_rejects_bad_args|gate_args_set_replace_and_clear): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 91: Live MCP Call with Merged Args

* **Recommended Command:** `/goal`

Scope note: one test file. Written and compiled, never run by the agent (Rules: live-backend tests). The operator runs it in User Step NEB-1.

```text
[STEP_ID]
STEP 91: tests/live_mcp.rs gains live_stdio_call_with_merged_args, which calls ORRERY_LIVE_MCP_TOOL with merge_tool_args(ORRERY_LIVE_MCP_ARGS, orrery object) and asserts the result is not an error

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/tests/live_mcp.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1469-1470 (§9.17.4; binding)
  - crates/orrery-core/tests/live_mcp.rs:1-41 (`live_stdio_list_and_call`: env parsing and connect)
  - crates/orrery-core/src/mcp.rs:139-146 (`tool_result_is_error`, `tool_result_text`)
  - crates/orrery-core/src/engine.rs (`merge_tool_args`, from Step 89)
  - crates/orrery-core/Cargo.toml:40-42 (`live_mcp` needs `live-backends`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `live_stdio_list_and_call` keeps its behavior. Don't run the live test.

[PRE_GATE]
grep -q 'pub fn merge_tool_args' crates/orrery-core/src/engine.rs && ! grep -q 'live_stdio_call_with_merged_args' crates/orrery-core/tests/live_mcp.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. live_mcp.rs: move the `ORRERY_LIVE_MCP_CMD` parsing and `McpServerConfig` building into `fn live_server() -> McpServerConfig` (same `expect` messages, `server_id: "live"`), and use it from `live_stdio_list_and_call`. Why: both tests connect the same way.
2. New `#[tokio::test] async fn live_stdio_call_with_merged_args()`:
   - `let tool = std::env::var("ORRERY_LIVE_MCP_TOOL").expect("ORRERY_LIVE_MCP_TOOL must name a tool on the ORRERY_LIVE_MCP_CMD server");`
   - `let raw = std::env::var("ORRERY_LIVE_MCP_ARGS").unwrap_or_else(|_| "{}".to_string());` parse with `serde_json::from_str::<serde_json::Value>`, `.expect("ORRERY_LIVE_MCP_ARGS must be JSON")`, then `.as_object().cloned().expect("ORRERY_LIVE_MCP_ARGS must be a JSON object")`.
   - `let orrery = json!({ "project_name": "live-test", "run_id": "00000000-0000-0000-0000-000000000000", "step_number": 1, "step_title": "live merged args", "plan_step_sha256": "0".repeat(64), "event": "step_pass" });`
   - `let args = orrery_core::engine::merge_tool_args(&configured, orrery);`
   - connect with `RmcpTransport::connect(&live_server(), &InMemorySecretStore::new())`, then `let val = transport.call_tool(&tool, args).await.unwrap_or_else(|err| panic!("transport error calling '{tool}': {err}"));`
   - `assert!(!tool_result_is_error(&val), "'{tool}' returned isError: {}", tool_result_text(&val));`
3. Update the `use orrery_core::mcp::{..}` line to also import `tool_result_text`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo clippy -p orrery-core --all-targets --locked --features live-backends -- -D warnings && cargo test --workspace --locked && grep -q 'async fn live_stdio_call_with_merged_args' crates/orrery-core/tests/live_mcp.rs && grep -q 'ORRERY_LIVE_MCP_TOOL' crates/orrery-core/tests/live_mcp.rs && grep -q 'merge_tool_args(&configured, orrery)' crates/orrery-core/tests/live_mcp.rs && grep -q '!tool_result_is_error(&val)' crates/orrery-core/tests/live_mcp.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 92: README Hook and Gate Args

* **Recommended Command:** `/goal`

Scope note: docs only. The README states only what Steps 88–91 built; it makes no claim about Nebulous behavior beyond the tool's own argument names.

```text
[STEP_ID]
STEP 92: the README documents hook and gate args, the reserved orrery key, the new CLI forms, and the ORRERY_LIVE_MCP_TOOL / ORRERY_LIVE_MCP_ARGS env vars

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1451-1472 (§9.17; binding)
  - README.md:117-124 (project layout bullets; the `project.toml` bullet), 147-172 (`## Live-backend tests`, env var list)
  - crates/orrery-cli/src/args.rs (`HookCmd::Set`, `GateCmd::Args`, from Step 90)
  - crates/orrery-core/tests/live_mcp.rs (`live_stdio_call_with_merged_args`, from Step 91)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other README section changes.

[PRE_GATE]
grep -q 'live_stdio_call_with_merged_args' crates/orrery-core/tests/live_mcp.rs && grep -q '^## Live-backend tests' README.md && ! grep -q '^### Hook and gate arguments' README.md

[MUTATION_SPEC]
1. README.md: in the `project.toml` bullet, change ``gate_tools`` to ``gate_tools` (with optional `[gate_args]`)` and ``[hooks]`` to ``[hooks]` (each with optional `args`)`.
2. README.md: add `### Hook and gate arguments` directly after the project layout bullet list (before `## Security`). Content:
   - One sentence: each hook and gate is called with its configured `args` plus an `orrery` object (`project_name`, `run_id`, `step_number`, `step_title`, `plan_step_sha256`, `event`); `orrery` is reserved, and `args` can't contain `null`.
   - A `toml` block:
     `[hooks.on_step_pass]` / `tool = "neb:git_commit_documented"` / `on_failure = "Halt"` / `args = { summary = "orrery step pass", dry_run = false }`, then `[gate_args."neb:gate_run"]` / `profile = "ci"`.
   - A `bash` block: `orrery hook set pass neb:git_commit_documented --args '{"summary":"orrery step pass","dry_run":false}'` and `orrery gate args neb:gate_run '{"profile":"ci"}'`.
   - One sentence: `orrery gate args <tool> '{}'` removes a gate's args; `gate set` drops args for tools no longer listed; `gate clear` clears them.
   Use `neb:gate_run` only as an example name; state it's an example.
3. README.md env var list: directly after the `ORRERY_LIVE_MCP_CMD` bullet, add one bullet naming `ORRERY_LIVE_MCP_TOOL` (tool name on that server) and `ORRERY_LIVE_MCP_ARGS` (JSON object of args, default `{}`), used by `live_stdio_call_with_merged_args` in `live_mcp`. Say the test adds the `orrery` object itself and asserts the result is not an error. Match the existing bullets' format (backticked names, then a colon).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q '^### Hook and gate arguments' README.md && grep -q 'ORRERY_LIVE_MCP_TOOL' README.md && grep -q 'orrery gate args' README.md && grep -q -- '--args' README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### User Step: NEB-1

After Step 92 is committed. This is the phase's acceptance check. `neb` must be built from Nebulous `bc00dd3` (STEP 40A) or later: older builds have no `dry_run` default and commit on every `git_commit_documented` call, so step 2 would commit. Rebuild with `/srv/devshare/Nebulous/scripts/install.sh --user` if `~/.local/bin/neb` predates 2026-11-18 11:48. Use a scratch project, not a real one: the hook makes a real git commit.

1. Make a scratch git repo with a Nebulous tracker and make it neb's **active** project (`neb mcp` uses the registry's active project before its working directory):

   ```bash
   mkdir -p ~/scratch/orrery-neb && cd ~/scratch/orrery-neb && git init && neb init
   ```

   ```bash
   neb project switch ~/scratch/orrery-neb
   ```

2. Live test, safe form (`dry_run` left out, so neb only reports). From the Orrery repo:

   ```bash
   ORRERY_LIVE_MCP_CMD="neb mcp" ORRERY_LIVE_MCP_TOOL=git_commit_documented ORRERY_LIVE_MCP_ARGS='{"summary":"orrery live test"}' cargo test -p orrery-core --locked --features orrery-core/live-backends --test live_mcp live_stdio_call_with_merged_args
   ```

   Expect: passes; `git -C ~/scratch/orrery-neb log --oneline` shows no new commit.

3. Hook, commit form. Needs your llama.cpp server running; the hook fires only when a step passes, so this is a real (one-step) agent run.

   a. Install Orrery from this repo. It lands in `~/.cargo/bin`, which is on your PATH:

   ```bash
   cargo install --path /srv/devshare/Orrery/crates/orrery-cli --locked
   ```

   ```bash
   command -v orrery
   ```

   b. Set up Orrery in the scratch repo. `init` writes the default orchestrator, coder and validator roles. Put your server's URL and model ID in the two `<...>` spots:

   ```bash
   cd ~/scratch/orrery-neb && orrery init --name orrery-neb
   ```

   ```bash
   orrery inference add --id local --endpoint <your llama.cpp URL>
   ```

   ```bash
   orrery agent add-local-model --id local-agent --name "Local Agent" --inference local --model <model id>
   ```

   ```bash
   orrery workflow assign 0 local-agent && orrery workflow assign 1 local-agent && orrery workflow assign 2 local-agent
   ```

   c. A one-step plan that changes no files, so a local model can pass it without write tools:

   ```bash
   printf '## Step 1: Acknowledge\n\nNo files change. The implementer reports Complete; the validator confirms.\n' > PLAN.md
   ```

   ```bash
   orrery ingest PLAN.md --marker "## Step "
   ```

   d. Register neb and the hook:

   ```bash
   orrery mcp add-stdio --id neb --command neb --arg mcp
   ```

   ```bash
   orrery hook set pass neb:git_commit_documented --args '{"summary":"orrery step pass","dry_run":false}'
   ```

   e. Make a `.tracker/` change, run one step, and look:

   ```bash
   neb task "orrery hook check 1"
   ```

   ```bash
   orrery run
   ```

   ```bash
   git log -1 --stat
   ```

   Expect: `orrery run` ends with the step `Passed`, and the last commit is from `orrery step pass` and touches only `.tracker/`. If the hook fails, `on_failure = "Halt"` leaves the step awaiting the operator, and `orrery logs --tail 50` shows the tool's error.

4. Hook, no-commit form: `orrery hook set pass neb:git_commit_documented --args '{"summary":"orrery step pass"}'`, then `orrery reset --step 1`, `neb task "orrery hook check 2"` and `orrery run` again. Expect: no new commit; the hook result in `orrery status` / the live log shows `"dry_run": true`.

Report back: pass/fail for 2–4, plus `git log --oneline -3` from the scratch repo.

### Parked (Phase L)

All three picked for Phase M (2026-11-18): items 1 → Step 98, 2 → Step 97, 3 → Step 97.

- `crates/orrery-core/src/config.rs:1376` — `#[rustfmt::skip]` on `validate_tool_args` exists only so Step 88's POST_GATE grep could match the signature on one line (planning error: the signature is 129 chars). — Remove the attribute and run `cargo fmt --all`; Steps 89–90 markers no longer grep full signatures.
- `crates/orrery-cli/src/args.rs:390` — comment `// Args { tool: String, json: String }` exists only so Step 90's POST_GATE grep matched (rustfmt splits the variant over lines; planning error). — Delete the comment.
- `crates/orrery-cli/src/commands.rs` (`dispatch_run`) — `orrery run` exits 0 with no output when the current step is already `AwaitingOperator` (seen in NEB-1). — Print `awaiting operator: <reason>; run orrery approve or orrery reject` before returning.

---

## Phase M — role protocol, skills and parked fixes (Steps 93–99, User Step LIVE-3)

**Phase goal (frozen until the phase ends):** every agent's system prompt carries Orrery's report protocol, generated from the code that enforces it; `init` writes role rules that describe scope and behavior; roles can pull in named markdown skills from `.orrery/skills/` (or the global catalog); and the three Phase L parked items are fixed. Done when User Step LIVE-3 passes a one-step plan on the local Qwen3.8-27B from a fresh `orrery init` with no hand-edited rules. Design: spec §9.18 (`ORRERY_TECHNICAL_SPECIFICATION.md:1474-1517`).

Written 2026-11-18 against `71e9b6a`. Facts checked while planning:
- An agent's system prompt today is `# Role: <name>`, the rules file and one reporting line (`llm.rs:52-72`). Nothing tells it its allowed statuses, the `Dispatch` fields or the pass rule; those live only in `checkpoint.rs:50-152`. In NEB-1 the 27B failed until hand-written rules spelled them out, then passed first try twice.
- Skills are `.md` fragments (operator choice, 2026-11-18), not MCP prompts.
- Adding `RoleConfig.skills` breaks 48 `RoleConfig { .. }` literals in 11 files. Step 95 is that mechanical change alone.
- `orrery run` returns exit 3 on `RunOutcome::AwaitingOperator` but prints nothing (`commands.rs:841-845`); hit three times in NEB-1.

### STEP 93: Protocol Contract Text from the Enforcing Code

* **Recommended Command:** `/goal`

Scope note: two files, pure functions only. Nothing calls the new prompt builder until Step 94.

```text
[STEP_ID]
STEP 93: checkpoint.rs exposes allowed_statuses / requires_feedback (validate_for_role uses them), and llm.rs gains protocol_contract and build_agent_system_prompt

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/checkpoint.rs
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1477-1491 (§9.18.1; binding, including the exact contract text)
  - crates/orrery-core/src/checkpoint.rs:12 (`MAX_SUMMARY_BYTES`), 14-23 (`ReportStatus`), 50-152 (`validate_for_role`)
  - crates/orrery-core/src/llm.rs:12-16 (imports), 52-72 (`build_system_prompt`), 1277 (`sample_local_agent`), 1485-1525 (system prompt tests)
  - crates/orrery-core/src/config.rs (`RoleKind`, `ValidationMode`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `validate_for_role`'s accepted reports and every error message stay exactly as they are. `build_system_prompt` keeps its signature and output.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1477p $S | grep -q '^#### 9.18.1 ' && ! grep -q 'fn allowed_statuses' crates/orrery-core/src/checkpoint.rs && ! grep -q 'fn protocol_contract' crates/orrery-core/src/llm.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. checkpoint.rs, above `impl AgentReport`: `pub fn allowed_statuses(kind: RoleKind) -> &'static [ReportStatus]` and `pub fn requires_feedback(status: ReportStatus) -> bool`, per §9.18.1.
2. checkpoint.rs `validate_for_role`: the status check becomes `let allowed = allowed_statuses(role.kind).contains(&self.status);`; the feedback check becomes `if requires_feedback(self.status) && self.feedback...`. Same messages.
3. llm.rs: `pub fn protocol_contract(kind: RoleKind, stage_index: usize, stage_count: usize, mode: ValidationMode) -> String`, producing §9.18.1's text line for line (lines joined with `\n`, one blank line after the heading). Build the status list from `allowed_statuses(kind)` and the feedback lines from `requires_feedback`, never from literals, so the text can't drift from the checks. `GateAndOperator` gets rule list 9; every other mode gets list 10.
4. llm.rs: `pub fn build_agent_system_prompt(role: &RoleConfig, rules_markdown: &str, backend: &AgentBackend, stage_index: usize, stage_count: usize, mode: ValidationMode) -> String` per §9.18.1.
5. llm.rs imports: add `allowed_statuses`, `requires_feedback`, `MAX_SUMMARY_BYTES`, `ReportStatus` from `crate::checkpoint` and `ValidationMode` from `crate::config`, as needed.
6. Tests, checkpoint.rs `mod tests`:
   - `allowed_statuses_match_role_kinds`: the three slices equal §9.18.1's lists; `requires_feedback` is true for exactly `Denied`, `Blocked`, `Escalate` (loop over all 7 variants).
7. Tests, llm.rs `mod tests`:
   - `contract_lists_orchestrator_statuses_and_dispatch_rules`: `protocol_contract(RoleKind::Orchestrator, 0, 3, ValidationMode::Agents)` starts with `"# Orrery protocol\n\n"`, contains ``"Allowed statuses: `Dispatch`, `StepPassed`, `Escalate`."``, ``"`Escalate` requires `feedback` saying why."``, `"Stages run from 0 to 2."`, `"It never means the work has happened."`, and ``"no Implementer stage ran after it → `StepPassed`."``.
   - `contract_gate_mode_passes_without_validator`: same call with `ValidationMode::GateAndOperator` contains `"Orrery then runs the gate tools and asks the operator."` and does not contain `` "`Denied`" ``.
   - `contract_for_implementer_and_validator`: Implementer at stage 1 of 3 contains ``"Allowed statuses: `Complete`, `Blocked`."``, ``"`Blocked` requires `feedback`"``, ``"Never include `target_stage` or `allocations`."``, and does not contain `"Decide with the first rule"`. Validator at stage 2 contains ``"Allowed statuses: `Confirmed`, `Denied`."``.
   - `agent_system_prompt_puts_contract_before_rules`: `build_agent_system_prompt(&role, "Write clean Rust.", &sample_local_agent("coder-1").backend, 1, 3, ValidationMode::Agents)` for an Implementer role: the index of `"# Orrery protocol"` is less than the index of `"Write clean Rust."`, and it still contains `"submit_report"`. With rules `"   "`, the output contains no `"\n\n\n"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn allowed_statuses(' crates/orrery-core/src/checkpoint.rs && grep -q 'pub fn requires_feedback(' crates/orrery-core/src/checkpoint.rs && grep -q 'pub fn protocol_contract(' crates/orrery-core/src/llm.rs && grep -q 'pub fn build_agent_system_prompt(' crates/orrery-core/src/llm.rs && grep -q 'allowed_statuses(role.kind)' crates/orrery-core/src/checkpoint.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(checkpoint::tests::allowed_statuses_match_role_kinds|llm::tests::(contract_lists_orchestrator_statuses_and_dispatch_rules|contract_gate_mode_passes_without_validator|contract_for_implementer_and_validator|agent_system_prompt_puts_contract_before_rules)): test$')" -eq 5

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 94: Engine Sends the Protocol Contract

* **Recommended Command:** `/goal`

Scope note: one file, two call sites.

```text
[STEP_ID]
STEP 94: run_orchestrator_turn and run_stage_turn build system prompts with build_agent_system_prompt, so every agent gets the protocol contract

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1493-1494 (§9.18.2; binding)
  - crates/orrery-core/src/engine.rs:1659-1690 (`run_orchestrator_turn`, `build_system_prompt` call), 1712-1785 (`run_stage_turn`, `build_system_prompt` call in the allocation loop)
  - crates/orrery-core/src/config.rs (`ProjectConfig::effective_validation_mode(&self, roles: &[RoleConfig]) -> ValidationMode`)
  - crates/orrery-core/src/llm.rs (`build_agent_system_prompt`, from Step 93; `MockAgentDriver::invocations()` at ~229)
  - crates/orrery-core/src/engine.rs:2166 (`test_context`), 2283 (`attach_mock_driver`), 2358 (`script_passing_step`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. User prompts, tools, write scope and report handling don't change.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1493p $S | grep -q '^#### 9.18.2 ' && grep -q 'pub fn build_agent_system_prompt(' crates/orrery-core/src/llm.rs && ! grep -q 'build_agent_system_prompt' crates/orrery-core/src/engine.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. `run_orchestrator_turn`: replace `build_system_prompt(&role, rules, &agent.backend)` with `build_agent_system_prompt(&role, rules, &agent.backend, 0, self.ctx.project.stages.len(), self.ctx.project.effective_validation_mode(&self.ctx.roles))`.
2. `run_stage_turn`: the same replacement in the allocation loop, with `stage_index` in place of `0`. Compute the mode once before the loop.
3. Imports: add `build_agent_system_prompt` to the `crate::llm` import. Remove `build_system_prompt` from it only if nothing else in the non-test code uses it.
4. Tests in engine.rs `mod tests`:
   - `agents_receive_protocol_contract`: `test_context` with orch/imp/val, `attach_mock_driver`, `script_passing_step(&mock, "orch", "imp", "val")`, run → `RunOutcome::Completed { steps_passed: 1 }`. From `mock.invocations()`: the first one with `stage_index == 0` has a `system_prompt` containing ``"Allowed statuses: `Dispatch`, `StepPassed`, `Escalate`."``; the first with `stage_index == 1` contains ``"Allowed statuses: `Complete`, `Blocked`."``; the first with `stage_index == 2` contains ``"Allowed statuses: `Confirmed`, `Denied`."``. Every invocation's `system_prompt` contains `"# Orrery protocol"`.
   - `orchestrator_contract_follows_validation_mode`: same setup but `ctx.project.validation_mode = ValidationMode::GateAndOperator`, with stages orch/imp only (no validator) and a script that passes in that mode (Dispatch to imp, imp Complete, orch StepPassed; the run then awaits the operator). The first orchestrator invocation's `system_prompt` contains `"Orrery then runs the gate tools and asks the operator."`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && test "$(grep -c 'build_agent_system_prompt(' crates/orrery-core/src/engine.rs)" -ge 2 && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(agents_receive_protocol_contract|orchestrator_contract_follows_validation_mode): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 95: RoleConfig Skills Field

* **Recommended Command:** `/goal`

Scope note: eleven files, but only `config.rs` gets logic. Everywhere else is one added `skills: Vec::new(),` line per existing `RoleConfig { .. }` literal so the workspace compiles. Splitting it would leave a tree that doesn't build.

```text
[STEP_ID]
STEP 95: RoleConfig gains skills (Vec<String>, default empty, omitted when empty); validate checks names and rejects duplicates

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
  - crates/orrery-core/src/checkpoint.rs (literals only)
  - crates/orrery-core/src/engine.rs (literals only)
  - crates/orrery-core/src/llm.rs (literals only)
  - crates/orrery-core/src/mcp.rs (literals only)
  - crates/orrery-core/tests/live_docker.rs (literals only)
  - crates/orrery-core/tests/live_llm.rs (literals only)
  - crates/orrery-cli/src/commands.rs (literals only)
  - crates/orrery-tui/src/app.rs (literals only)
  - crates/orrery-tui/src/bridge.rs (literals only)
  - crates/orrery-tui/src/widgets.rs (literals only)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1496-1498 (§9.18.3; binding)
  - crates/orrery-core/src/config.rs:648-657 (`RoleConfig`), 702-721 (`RoleConfig::validate`), 1598-1616 (`validate_config_file_id`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other field or serde attribute changes. In the "(literals only)" files the only change is `skills: Vec::new(),` as the last field of each `RoleConfig { .. }` literal (`grep -rn 'RoleConfig {' crates`). No skill loading (Step 96), no CLI flag (Step 97).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1496p $S | grep -q '^#### 9.18.3 ' && grep -q 'build_agent_system_prompt(' crates/orrery-core/src/engine.rs && ! grep -q 'pub skills: Vec<String>' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs `RoleConfig`: after `allowed_mcp_tools`, add `#[serde(default, skip_serializing_if = "Vec::is_empty")]` / `pub skills: Vec<String>,`.
2. config.rs `RoleConfig::validate`: after the `allowed_mcp_tools` loop, for `(idx, name)` in `self.skills`: `validate_config_file_id(name, &format!("skills[{idx}]"))?;` and if `self.skills[..idx].contains(name)` → `Err(Error::Validation { field: format!("skills[{idx}]"), message: format!("duplicate skill '{name}'") })`.
3. Every `RoleConfig { .. }` literal in the 11 files: add `skills: Vec::new(),` as the last field. This includes the 3 in `default_roles_with_rules`.
4. Tests in config.rs `mod tests`:
   - `role_skills_default_empty_and_omitted`: `toml::from_str::<RoleConfig>("role_id = \"coder\"\ndisplay_name = \"Coder\"\nkind = \"Implementer\"\nrules_file = \"coder.md\"\n")` → `skills.is_empty()`; `toml::to_string(&role)` does not contain `"skills"`.
   - `role_skills_round_trip_and_validate`: a role with `skills: vec!["rust-style".to_string(), "neb-tracker".to_string()]` validates `Ok`, and survives `toml::to_string` → `toml::from_str` unchanged.
   - `role_skills_reject_bad_names`: `skills: vec!["../x".to_string()]` → `Err(Error::PathTraversal { .. })`; `vec!["a".to_string(), "a".to_string()]` → `Err(Error::Validation { field, message })` with `field == "skills[1]"` and `message == "duplicate skill 'a'"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo clippy -p orrery-core --all-targets --locked --features live-backends -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub skills: Vec<String>' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(role_skills_default_empty_and_omitted|role_skills_round_trip_and_validate|role_skills_reject_bad_names): test$')" -eq 3

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 96: Skill Files Load into Role Rules

* **Recommended Command:** `/goal`

Scope note: two files. `config.rs` finds and reads a skill; `engine.rs` appends skills to each role's rules when the engine is built.

```text
[STEP_ID]
STEP 96: ConfigStore::load_skill reads .orrery/skills/<name>.md (project over global), and build_engine appends each role's skills to its rules via compose_role_rules

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1500-1504 (§9.18.4; binding)
  - crates/orrery-core/src/config.rs:1598-1616 (`validate_config_file_id`), 1676 (`ConfigStore::new(project_root, xdg_override)`), 1713-1725 (`global_dir`), 1801-1842 (`load_role_rules`: project-then-global pattern to copy), 1845-1860 (`save_role`)
  - crates/orrery-core/src/engine.rs:1982-1990 (`build_engine` role_rules loop), 5391 (`init_project_with_agents`), 5463-5481 (`build_engine_from_initialized_project`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `load_role_rules` doesn't change. A role with no skills gets exactly its rules text, as today.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1500p $S | grep -q '^#### 9.18.4 ' && grep -q 'pub skills: Vec<String>' crates/orrery-core/src/config.rs && ! grep -q 'fn load_skill' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs `impl ConfigStore`, after `load_role_rules`: `pub fn load_skill(&self, name: &str) -> Result<String>` per §9.18.4. Project path `self.orrery_dir().join("skills").join(format!("{name}.md"))`; global path `global_dir.join("skills").join(format!("{name}.md"))`. Read with `fs::read_to_string`, mapping errors other than not-found to `Error::Io { path, source }`.
2. engine.rs, next to `merge_tool_args`: `pub fn compose_role_rules(rules_markdown: &str, skills: &[(String, String)]) -> String` per §9.18.4.
3. engine.rs `build_engine`: in the role loop, `let skills = role.skills.iter().map(|name| Ok((name.clone(), store.load_skill(name)?))).collect::<Result<Vec<_>>>()?;` then `role_rules.insert(role.role_id.clone(), compose_role_rules(&rules, &skills));`.
4. Tests in config.rs `mod tests`:
   - `load_skill_project_overrides_global`: `TempDir` project and `TempDir` global, with `ConfigStore::new(project, Some(global_dir_path))` set up so `global_dir()` returns `<global>/orrery` (create that dir). Write `<global>/orrery/skills/style.md` = `"global style"` and `<global>/orrery/skills/only-global.md` = `"g"`; write `<project>/.orrery/skills/style.md` = `"project style"`. `load_skill("style") == "project style"`; `load_skill("only-global") == "g"`.
   - `load_skill_missing_or_bad_name`: `load_skill("nope")` → `Err(Error::Validation { field, message })` with `field == "skills"` and `message.contains("skill 'nope' not found")`; `load_skill("../x")` → `Err(Error::PathTraversal { .. })`.
5. Tests in engine.rs `mod tests`:
   - `compose_role_rules_appends_skills`: `compose_role_rules("Rules.", &[("a".into(), "  Body A\n".into()), ("b".into(), "Body B".into())]) == "Rules.\n\n# Skill: a\n\nBody A\n\n# Skill: b\n\nBody B"`; with no skills it returns `"Rules."` unchanged.
   - `build_engine_includes_role_skills`: `init_project_with_agents(dir.path(), true)`; write `.orrery/skills/house-style.md` = `"Keep functions short."`; load the `coder` role with `store.load_roles()`, set `skills = vec!["house-style".into()]`, and save it with `store.save_role(&role, &store.load_role_rules("coder").unwrap())`. `build_engine` → `engine.ctx.role_rules["coder"]` contains `"# Skill: house-style\n\nKeep functions short."`. Then set the skill to `"missing"`, save, and `build_engine` → `Err(Error::Validation { .. })`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn load_skill(' crates/orrery-core/src/config.rs && grep -q 'pub fn compose_role_rules(' crates/orrery-core/src/engine.rs && grep -q 'store.load_skill(' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(config::tests::(load_skill_project_overrides_global|load_skill_missing_or_bad_name)|engine::tests::(compose_role_rules_appends_skills|build_engine_includes_role_skills)): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 97: CLI role add --skill and the Awaiting-Operator Message

* **Recommended Command:** `/goal`

Scope note: two files. Also removes the Phase L parked comment at `args.rs:390`.

```text
[STEP_ID]
STEP 97: orrery role add takes --skill <NAME> (repeatable); run/resume print the awaiting-operator reason and next commands; the stray Args comment is removed

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1506-1509 (§9.18.5; binding)
  - crates/orrery-cli/src/args.rs:323-335 (`RoleCmd::Add`), 390 (`// Args { tool: String, json: String }`), 455-650 (`every_spec_row_parses`; `role add` row at ~568-584)
  - crates/orrery-cli/src/commands.rs:553-575 (`dispatch_role` `RoleCmd::Add`), 779-845 (`dispatch_run`: `engine.redact`, the final `match outcome`), 1069-1080 (`test_ctx`), 1049 (`SharedVec::as_string`), 2509 (`role_add_reads_rules_file`), 2959 (`escalate_report`), 2978 (`setup_runnable_project`, returns `(ctx, out, err)`), 3161-3200 (`escalation_exits_3_then_approve_resume_completes`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Exit codes don't change. Only the `AwaitingOperator` arm prints; other outcomes stay silent.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1506p $S | grep -q '^#### 9.18.5 ' && grep -q 'pub fn load_skill(' crates/orrery-core/src/config.rs && grep -q '// Args { tool: String, json: String }' crates/orrery-cli/src/args.rs && ! grep -q 'Awaiting operator for step' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. args.rs `RoleCmd::Add`: after `allow_tools`, add `#[arg(long = "skill")] skills: Vec<String>,`.
2. args.rs: delete the line `// Args { tool: String, json: String }`.
3. args.rs `every_spec_row_parses`: append `"--skill", "house-style"` to the existing `role add` row.
4. commands.rs `dispatch_role` `RoleCmd::Add`: destructure `skills` and set `skills` in the `RoleConfig` literal (replacing Step 95's `skills: Vec::new()` there). `save_role` validates it.
5. commands.rs `dispatch_run`: the `RunOutcome::AwaitingOperator { step_number, reason }` arm writes, with `write_stdout_line`, `format!("Awaiting operator for step {step_number}: {}", engine.redact(&reason))` and then `"Run 'orrery approve' or 'orrery reject --feedback <TEXT>', then 'orrery resume'."`, then returns `Ok(3)`. If `resume` uses a separate function with its own outcome match, apply the same there.
6. Existing test literals of `RoleCmd::Add { .. }` get `skills: Vec::new()`.
7. Tests in commands.rs `mod tests`:
   - `role_add_with_skills_saves_them`: copy `role_add_reads_rules_file`'s setup, add `skills: vec!["house-style".to_string()]` → the loaded role's `skills == vec!["house-style"]`. Then a second add with `skills: vec!["../x".to_string()]` → `Err(Error::PathTraversal { .. })`.
   - `awaiting_operator_run_prints_reason_and_next_steps`: as `escalation_exits_3_then_approve_resume_completes`, keep the `out` handle from `setup_runnable_project`. First `Command::Run` → code 3, and `out.as_string()` contains `"Awaiting operator for step 1: "` and `"Run 'orrery approve' or 'orrery reject --feedback <TEXT>', then 'orrery resume'."`. `out.clear()`, run again (still awaiting) → code 3, and `out.as_string()` again contains `"Awaiting operator for step 1: "`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q '// Args { tool: String, json: String }' crates/orrery-cli/src/args.rs && grep -q 'Awaiting operator for step' crates/orrery-cli/src/commands.rs && grep -q 'long = "skill"' crates/orrery-cli/src/args.rs && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(role_add_with_skills_saves_them|awaiting_operator_run_prints_reason_and_next_steps): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 98: Default Role Rules Describe Behavior

* **Recommended Command:** `/goal`

Scope note: one file. The text comes from the NEB-1 scratch rules that worked, minus everything the generated contract now covers. Also removes the Phase L parked `#[rustfmt::skip]`.

```text
[STEP_ID]
STEP 98: orrery init writes orchestrator, coder and validator rules that describe scope and behavior (no protocol), and validate_tool_args loses its #[rustfmt::skip]

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1511-1513 (§9.18.6; binding)
  - crates/orrery-core/src/config.rs:1376 (`#[rustfmt::skip]` above `validate_tool_args`), 1736 (`init_project`), 2375-2410 (`default_roles_with_rules`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Role ids, names, kinds, rules file names and empty tool lists stay as they are. `validate_tool_args` changes only by losing the attribute and being reformatted.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && sed -n 1511p $S | grep -q '^#### 9.18.6 ' && grep -q 'Awaiting operator for step' crates/orrery-cli/src/commands.rs && grep -q 'Coordinate stage execution' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs: delete `#[rustfmt::skip]` above `validate_tool_args`; `cargo fmt --all` wraps the signature.
2. config.rs `default_roles_with_rules`: replace the three rules strings with exactly this text (each ends with one `\n`; a raw string or `concat!` is a free choice):
   Orchestrator:
     # Orchestrator Role Rules
     (blank)
     You coordinate the stages. You never do the work yourself.
     (blank)
     - Give each allocation clear, self-contained instructions: what to do, which files or areas, and what "done" looks like.
     - Keep each allocation to one concern. Split bigger work across allocations or rounds.
     - When a Validator reports `Denied`, pass its feedback on word for word.
     - If you can't tell what the plan step wants, `Escalate` and say what is unclear. Don't guess.
   Coder:
     # Implementation Role Rules
     (blank)
     You do only what "# Your assignment" says, inside its write scope.
     (blank)
     - Don't fix, improve or reformat anything you weren't asked to change.
     - If the assignment says no files change, change nothing.
     - If you need a tool you don't have, or the assignment is unclear, report `Blocked` and say what you need. Don't guess.
     - Your summary says what you changed, or that you changed nothing.
   Validator:
     # Validator Role Rules
     (blank)
     You check the Implementer's work against the plan step. You never change anything.
     (blank)
     - Compare the plan step and "# Your assignment" with the Implementer's latest report in "# Prior reports", and with whatever your tools let you inspect.
     - Confirm only what you can check. When the plan step changes no files, the Implementer's report that it changed nothing is enough.
     - If the Implementer's report is missing, `Blocked`, or contradicts the plan step, report `Denied`.
     - Your feedback names exactly what is wrong, so the Implementer can fix it.
3. Test in config.rs `mod tests`, `default_role_rules_describe_behavior_only`: for each `(role, text)` in `default_roles_with_rules()`: `text` does not contain `"Allowed statuses"` or `"target_stage"`, and ends with `"\n"`. The orchestrator text contains `"You never do the work yourself."`, the coder text `"Don't guess."`, the validator text `"You never change anything."`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'rustfmt::skip' crates/orrery-core/src/config.rs && ! grep -q 'Coordinate stage execution' crates/orrery-core/src/config.rs && grep -q 'You never do the work yourself.' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::default_role_rules_describe_behavior_only: test$')" -eq 1

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### STEP 99: README Roles, Protocol and Skills

* **Recommended Command:** `/goal`

Scope note: docs only. States only what Steps 93–98 built.

```text
[STEP_ID]
STEP 99: the README explains the generated protocol section, what role rules are for, skills, role add --skill and the awaiting-operator message

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1474-1517 (§9.18; binding)
  - README.md:98-124 (`## Project layout`: tree and bullets), 125-145 (`### Hook and gate arguments`: the new section goes directly after it)
  - crates/orrery-core/src/config.rs (`default_roles_with_rules`, from Step 98)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other section changes.

[PRE_GATE]
grep -q 'You never do the work yourself.' crates/orrery-core/src/config.rs && grep -q '^### Hook and gate arguments' README.md && ! grep -q '^### Roles, protocol and skills' README.md

[MUTATION_SPEC]
1. Project layout tree: add `├── skills/<name>.md` under `<project_root>/.orrery/` (after `roles/`) and under `~/.config/orrery/` (after `roles/`).
2. The `roles/<role_id>.toml` bullet: add "and optional `skills` (skill names)".
3. New `### Roles, protocol and skills` directly after the "Hook and gate arguments" section:
   - One sentence: every agent's system prompt starts with an "Orrery protocol" section that Orrery generates from its report checks (allowed statuses for the role, required fields, and for the orchestrator the dispatch and pass rules), so rules files never repeat it.
   - One sentence: the rules file (`roles/<role_id>.md`) holds the role's scope and behavior; `orrery init` writes starting rules for the orchestrator, coder and validator.
   - One sentence: a skill is a markdown file `skills/<name>.md` (project, or the global catalog; project wins); a role lists skills by name, and each is appended to its rules under `# Skill: <name>`. A missing skill fails the run before any agent starts.
   - A `toml` block: a role TOML with `skills = ["house-style"]`; a `bash` block: `orrery role add --id reviewer --name Reviewer --kind validator --rules-file reviewer.md --skill house-style`.
4. Quickstart step 8's comment, or one line below its block: when a step waits for an operator, `orrery run` and `orrery resume` print the reason and the next commands, and exit with code 3.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q '^### Roles, protocol and skills' README.md && grep -q 'skills/<name>.md' README.md && grep -q -- '--skill house-style' README.md && grep -q 'Orrery protocol' README.md

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

### User Step: LIVE-3

After Step 99 is committed. Proves the generated protocol plus the new default rules are enough for a local model, with no hand-written rules. Needs `llama-qwen38-27b` running on 8085 and `neb` from Nebulous `bc00dd3` or later.

1. Reinstall Orrery from this repo:

   ```bash
   cargo install --path /srv/devshare/Orrery/crates/orrery-cli --locked
   ```

2. Fresh scratch repo, set up with defaults only:

   ```bash
   mkdir -p ~/scratch/orrery-live3 && cd ~/scratch/orrery-live3 && git init && neb init && neb project switch ~/scratch/orrery-live3
   ```

   ```bash
   orrery init --name orrery-live3 && orrery inference add --id local --endpoint http://127.0.0.1:8085
   ```

   ```bash
   orrery agent add-local-model --id local-agent --name "Local Agent" --inference local --model qwen3.8-27b
   ```

   ```bash
   orrery workflow assign 0 local-agent && orrery workflow assign 1 local-agent && orrery workflow assign 2 local-agent
   ```

   ```bash
   printf '## Step 1: Acknowledge\n\nThis step changes no files.\n' > PLAN.md && orrery ingest PLAN.md --marker "## Step "
   ```

   ```bash
   orrery mcp add-stdio --id neb --command neb --arg mcp && orrery hook set pass neb:git_commit_documented --args '{"summary":"orrery step pass","dry_run":false}'
   ```

3. Don't edit anything under `.orrery/roles/`. Run:

   ```bash
   neb task "live3 check" && orrery run
   ```

   ```bash
   orrery status && git log -1 --stat
   ```

   Expect: step 1 `Passed`; the last commit is `orrery step pass` and touches only `.tracker/`.

4. Skill check: add a skill to the validator, reset, run, and check the skill reached the prompt (the reasoning stream quotes it, or `orrery logs` shows it):

   ```bash
   mkdir -p .orrery/skills && printf 'Start every summary with the word LIVE3.\n' > .orrery/skills/live3-mark.md
   ```

   Add `skills = ["live3-mark"]` to `.orrery/roles/validator.toml`, then:

   ```bash
   orrery reset --step 1 && orrery run
   ```

   Expect: the validator's `Confirmed` summary starts with `LIVE3`.

Report back: pass/fail for 3 and 4, plus `orrery status`.

### Parked (Phase M)

Migrated to neb BUG-0002 (2026-11-18). Kept for history; do not add here.

- `crates/orrery-cli/src/commands.rs:1145` (and every `ConfigStore::new(dir.path(), None)` / `dispatch` test) — CLI tests resolve the global catalog through `dirs::config_dir()`, so any real `~/.config/orrery/agents/*.toml` leaks into `load_agents` and fails `agent_add_each_backend_and_list_json` (6 ≠ 3), `agent_show_and_remove` and `agent_add_with_embedded_secret_exits_1`. Seen during the Step 99 check; it passed with `XDG_CONFIG_HOME` pointed at an empty dir — tests should pass an explicit temp `xdg_override` (or the CLI context should carry one) so they never read the operator's catalog.

---

## Phase N — config safety, global profiles and the gate-failure rule (Steps 100–110, User Step LOOP-1)

**Phase goal (frozen until the phase ends):** a project's configuration is never silently overwritten, every project setting has a CLI, and a machine-wide setup can be written into a new project in one command: `init` refuses a configured project (BUG-0013); TUI saves merge into the file on disk (BUG-0015); the Agents-mode protocol routes a failed gate back to the implementer (BUG-0014); `role skills`, `config set` and `config show` (with each catalog entry's source) cover what was hand-edited (TASK-0007); `init --profile` applies a global profile saved with `profile save`. Loop behavior itself doesn't change. Done when User Step LOOP-1 passes. Design: spec §9.19 (`ORRERY_TECHNICAL_SPECIFICATION.md:1519-1590`).

Written 2026-11-18 against `014aeb1`. Facts checked while planning:
- `init_project` (`config.rs:1749`) writes `project.toml` and all three default roles with no existence check. A trial refusal broke no existing test (no test re-inits the same directory).
- The TUI loads `ProjectConfig` once (`bridge.rs:633`) and six actions save that whole copy (`bridge.rs:338-344`, `366`).
- Orrery notes reach the orchestrator once (`engine.rs:601`, `std::mem::take`), so a "gate failed" note is always new on the turn it appears. The orchestrator test at `llm.rs:3680` asserts no rule number, so renumbering breaks nothing.
- No CLI today for `validation_mode`, `max_step_retries`, `max_concurrent_agents`, `[limits]`, or an existing role's `skills` (the orrery-setup skill hand-edits all of them).
- CLI tests use `test_config_home()` (`commands.rs`, BUG-0002), a per-process path shared by every test. Tests that write a profile must use their own `config_home` under their `TempDir`, or they leak into other tests.

### STEP 100: init Refuses a Configured Project

* **Recommended Command:** `/goal`

Advances: BUG-0013.

```text
[STEP_ID]
STEP 100: ConfigStore::init_project returns a Validation error, before writing anything, when .orrery/project.toml already exists

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1522-1523 (§9.19.1; binding)
  - crates/orrery-core/src/config.rs:1749-1766 (`init_project`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No `--force`, no new CLI flag. The rest of `init_project` is unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.1 ' $S && ! grep -q 'never overwrites a configured project' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs `init_project`: as its first statement after `let project_name = name.into();`, add:
   `let existing = self.orrery_dir().join("project.toml");`
   `if existing.exists() { return Err(Error::Validation { field: "init".to_string(), message: format!("{} already exists; orrery init never overwrites a configured project. Move .orrery/ aside to start over.", existing.display()) }); }`
2. Test in config.rs `mod tests`, `init_project_refuses_existing_project`: `TempDir` project and `TempDir` global; `ConfigStore::new(project, Some(global))`; `init_project("t")` ok. Load the project, set `max_step_retries = 7`, `save_project`; write `.orrery/roles/coder.md` = `"custom rules\n"`. Second `init_project("t")` → `Err(Error::Validation { field, message })` with `field == "init"` and `message.contains("never overwrites a configured project")`. Then `load_project().max_step_retries == 7` and `.orrery/roles/coder.md` reads `"custom rules\n"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'never overwrites a configured project' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::init_project_refuses_existing_project: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 101: TUI Saves Merge into the File on Disk

* **Recommended Command:** `/goal`

Advances: BUG-0015.

```text
[STEP_ID]
STEP 101: the TUI reloads project.toml before each config save and writes back only the fields the action changed (merge_action_into), so CLI and hand edits survive

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1525-1532 (§9.19.2; binding)
  - crates/orrery-tui/src/bridge.rs:336-372 (`EngineController::handle`), 871-911 (`setup_project_dir`), 1314 (`config_edit_persists`)
  - crates/orrery-tui/src/app.rs:101-115 (`AppAction`), 188 (`pub fn refresh_warnings`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `app.rs` is not touched: the App still edits `app.config` first and emits the action. The failed-ingest paths that restore `step_marker` from disk stay as they are.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.2 ' $S && grep -q 'never overwrites a configured project' crates/orrery-core/src/config.rs && ! grep -q 'fn merge_action_into(' crates/orrery-tui/src/bridge.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. bridge.rs, a free function above `impl EngineController`: `pub fn merge_action_into(disk: &mut ProjectConfig, edited: &ProjectConfig, action: &AppAction)` with one `match action`:
   - `AppAction::SetMode(_)` → `disk.execution_mode = edited.execution_mode;`
   - `AppAction::SetCycles(_)` → `disk.cycle_count = edited.cycle_count;`
   - `AppAction::SetStageCount(_) | AppAction::SetStageRole { .. } | AppAction::AssignAgent { .. } | AppAction::UnassignAgent { .. }` → `disk.stages = edited.stages.clone();`
   - `AppAction::IngestPlan(_)` → `disk.plan_path = edited.plan_path.clone(); disk.step_marker = edited.step_marker.clone();`
   - `_ => {}`
2. `EngineController::handle`: in the six-action arm and in the successful `IngestPlan` path, replace `self.store.save_project(&app.config)?;` with:
   `let mut disk = self.store.load_project()?;`
   `merge_action_into(&mut disk, &app.config, action);`
   `self.store.save_project(&disk)?;`
   `app.config = disk;`
   `app.refresh_warnings();`
   (A private helper `fn save_merged(&self, action: &AppAction, app: &mut App) -> Result<()>` holding these five lines is a free choice.)
3. Tests in bridge.rs `mod tests`:
   - `merge_action_into_copies_only_action_fields`: `disk = ProjectConfig::default_template("d")`, `disk.gate_tools = vec!["srv:gate".into()]`; `edited = disk.clone()` with `execution_mode = ExecutionMode::Loop`, `cycle_count = 4`, `gate_tools = Vec::new()`, `stages[1].agent_ids = vec!["a".into()]`. `merge_action_into(&mut disk, &edited, &AppAction::SetMode(ExecutionMode::Loop))` → `disk.execution_mode == Loop`, `disk.cycle_count == 0`, `disk.gate_tools == ["srv:gate"]`, `disk.stages[1].agent_ids.is_empty()`. Then `SetCycles(4)` → `cycle_count == 4`. Then `AssignAgent { stage: 1, agent_id: "a".into() }` → `disk.stages[1].agent_ids == ["a"]`, `gate_tools` still `["srv:gate"]`. Then `AppAction::Quit` → `disk` unchanged.
   - `tui_save_keeps_disk_changes`: `let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);` build an `EngineController` as `config_edit_persists` does. Simulate a CLI edit: `let mut cfg = store.load_project().unwrap(); cfg.max_step_retries = 9; cfg.limits.mcp_call_timeout_secs = 1800; store.save_project(&cfg).unwrap();`. In the TUI: `app.config.execution_mode = ExecutionMode::Loop;` then `controller.handle(&AppAction::SetMode(ExecutionMode::Loop), &mut app).await.unwrap()`. Reloaded from disk: `execution_mode == Loop`, `max_step_retries == 9`, `limits.mcp_call_timeout_secs == 1800`; and `app.config.max_step_retries == 9`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn merge_action_into(' crates/orrery-tui/src/bridge.rs && test "$(grep -c 'save_project(&app.config)' crates/orrery-tui/src/bridge.rs)" -le 2 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^bridge::tests::(merge_action_into_copies_only_action_fields|tui_save_keeps_disk_changes): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

The `-le 2` allows the two existing `save_project(&app.config)` calls inside test helpers (`bridge.rs:899`, `2081`); production code has none after this step.

### STEP 102: Gate-Failure Rule in the Agents Protocol

* **Recommended Command:** `/goal`

Advances: BUG-0014.

```text
[STEP_ID]
STEP 102: the Agents-mode orchestrator contract gets rule 2, "a gate failed → Dispatch back to the Implementer with the gate output", and the later rules renumber to 3–5

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1534-1541 (§9.19.3; binding)
  - crates/orrery-core/src/llm.rs:135-149 (the non-GateAndOperator rule lines), 3680-3700 (contract tests)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The GateAndOperator rules and every other contract line are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.3 ' $S && grep -q 'pub fn merge_action_into(' crates/orrery-tui/src/bridge.rs && ! grep -q 'says a gate failed' crates/orrery-core/src/llm.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. llm.rs `protocol_contract`, the `else` branch (any mode other than GateAndOperator): after the rule-1 push, push
   `"2. \"# Notes from Orrery\" says a gate failed → `Dispatch` back to the Implementer stage, with the gate output from the note in `instructions`."`
   and renumber the existing three rules: `Denied` becomes `3.`, `Confirmed` becomes `4.`, `Otherwise` becomes `5.`. Their text after the number is unchanged.
2. Test in llm.rs `mod tests`, `contract_agents_mode_routes_gate_failure`: `protocol_contract(RoleKind::Orchestrator, 0, 3, ValidationMode::Agents)` contains `"2. \"# Notes from Orrery\" says a gate failed → `Dispatch` back to the Implementer stage"`, `"3. The latest Validator report is `Denied`"`, `"4. The latest Validator stage reported `Confirmed`"` and `"5. Otherwise → `Dispatch` to the next stage in order."`; the GateAndOperator contract does not contain `"says a gate failed"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'says a gate failed' crates/orrery-core/src/llm.rs && grep -q '5. Otherwise' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::contract_agents_mode_routes_gate_failure: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 103: CLI role skills and role show Lists Skills

* **Recommended Command:** `/goal`

Advances: TASK-0007.

```text
[STEP_ID]
STEP 103: orrery role skills <ID> [NAME]... sets an existing role's skills, and orrery role show prints a skills: line

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1543-1545 (§9.19.4; binding)
  - crates/orrery-cli/src/args.rs:323-348 (`RoleCmd`), the `every_spec_row_parses` test
  - crates/orrery-cli/src/commands.rs:559-625 (`dispatch_role`, `RoleCmd::Show`), the `role_add_reads_rules_file` test
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `role add` is unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.4 ' $S && grep -q 'says a gate failed' crates/orrery-core/src/llm.rs && ! grep -q 'Set skills for role' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. args.rs `RoleCmd`: new variant after `Show`: `Skills { id: String, names: Vec<String> },` (both positional; `names` may be empty).
2. args.rs `every_spec_row_parses`: add rows `&["orrery", "role", "skills", "coder", "house-style", "repo-rules"]` and `&["orrery", "role", "skills", "coder"]`.
3. commands.rs `dispatch_role`, new arm `RoleCmd::Skills { id, names }`: find the role in `store.load_roles()?` (none → `Error::Validation { field: "role_id".into(), message: format!("unknown role_id '{id}'") }`), `let rules = store.load_role_rules(&id)?;`, set `role.skills = names;`, `store.save_role(&role, &rules)?;`, then `write_stdout_line(ctx, &format!("Set skills for role '{id}': {:?}", role.skills))?;` and `Ok(0)`.
4. commands.rs `RoleCmd::Show`: right after the `allowed_mcp_tools:` line, `write_stdout_line(ctx, &format!("skills: {:?}", role.skills))?;`.
5. Tests in commands.rs `mod tests`:
   - `role_skills_sets_and_clears`: `init` a project (as `role_add_reads_rules_file` does). `RoleCmd::Skills { id: "coder", names: ["house-style", "repo-rules"] }` → code 0; the loaded `coder` role has `skills == ["house-style", "repo-rules"]` and `load_role_rules("coder")` is unchanged from before. Then `names: []` → `skills` is empty. Then `id: "nope"` → `Err(Error::Validation { .. })`. Then `names: ["../x"]` → `Err(Error::PathTraversal { .. })`.
   - `role_show_prints_skills`: after setting `coder` skills to `["house-style"]`, `out.clear()`, `RoleCmd::Show { id: "coder" }` → stdout contains `skills: ["house-style"]`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'Set skills for role' crates/orrery-cli/src/commands.rs && grep -q '"skills: {:?}"' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(role_skills_sets_and_clears|role_show_prints_skills): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 104: Settable Project Fields

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 104: ProjectConfig::set_field(key, value) sets validation_mode, max_step_retries, max_concurrent_agents and the six limits.* fields from strings, listed in SETTABLE_KEYS

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1547-1554 (§9.19.5; binding)
  - crates/orrery-core/src/config.rs:159-179 (`RuntimeLimits`), 229-249 (`ProjectConfig`), 303 (`validate_staging`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No CLI yet (Step 106). `execution_mode`, `cycle_count`, `plan_path` and `step_marker` are not settable here.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.5 ' $S && grep -q 'Set skills for role' crates/orrery-cli/src/commands.rs && ! grep -q 'pub fn set_field(' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs, above `impl ProjectConfig`: `pub const SETTABLE_KEYS: [&str; 9] = [...]` with exactly the nine keys of §9.19.5, in that order.
2. config.rs `impl ProjectConfig`: `pub fn set_field(&mut self, key: &str, value: &str) -> Result<()>` per §9.19.5: one `match key`; `validation_mode` matches the six accepted spellings; each integer key uses `value.parse::<T>()` for its field's type (`usize` or `u64`) and maps a parse error to the §9.19.5 message; the unknown-key message joins `SETTABLE_KEYS` with `", "`. The function ends with `self.validate_staging()`.
3. Tests in config.rs `mod tests`:
   - `set_field_known_keys`: on `ProjectConfig::default_template("t")`: `set_field("validation_mode", "agents")` → `Agents`; `"GateAndOperator"` → `GateAndOperator`; `"auto"` → `Auto`; `set_field("max_step_retries", "2")` → 2; `set_field("max_concurrent_agents", "1")` → 1; `set_field("limits.mcp_call_timeout_secs", "1800")` → 1800; and each of the other five `limits.*` keys with a valid value (`max_tool_calls` 40, `model_idle_timeout_secs` 120, `live_stream_ring_capacity` 500, `live_stream_max_file_bytes` 1048576, `live_stream_max_files` 2) lands in its field. `SETTABLE_KEYS.len() == 9`.
   - `set_field_rejects_bad_input`: `set_field("validation_mode", "sometimes")` → `Validation { field: "validation_mode", .. }`; `set_field("max_step_retries", "-1")` → `Validation { field: "max_step_retries", message }` with `message.contains("non-negative integer")`; `set_field("execution_mode", "loop")` → `Validation { field: "config", message }` with `message.contains("unknown key 'execution_mode'")` and `message.contains("limits.max_tool_calls")`; `set_field("max_concurrent_agents", "0")` → `Validation { field: "max_concurrent_agents", .. }` (from `validate_staging`); `set_field("limits.max_tool_calls", "0")` → `Validation { field: "limits.max_tool_calls", .. }`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn set_field(' crates/orrery-core/src/config.rs && grep -q 'pub const SETTABLE_KEYS' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(set_field_known_keys|set_field_rejects_bad_input): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 105: Catalog Sources

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 105: ConfigStore::catalog_entries lists every agent, role, skill, MCP server and inference id with its source (Global, Project or ProjectOverridesGlobal)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1556-1561 (§9.19.6; binding)
  - crates/orrery-core/src/config.rs:1726 (`global_dir`), 1796 (`load_roles`), 1858 (`load_skill`), 1959 (`load_agents`), 2016 (`load_mcp_servers`), 2088 (`load_inference`), 2318-2410 (`read_*` helpers), 1611 (`validate_config_file_id`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The existing `load_*` functions are unchanged. No CLI yet (Step 106).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.6 ' $S && grep -q 'pub fn set_field(' crates/orrery-core/src/config.rs && ! grep -q 'pub fn catalog_entries(' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs: `CatalogKind`, `CatalogSource` and `CatalogEntry` exactly as §9.19.6 (derives and serde attributes as written; variant order as written).
2. config.rs `impl ConfigStore`: `pub fn catalog_entries(&self) -> Result<Vec<CatalogEntry>>` per §9.19.6. Read the global and project sides separately with the existing helpers (`read_roles_from_dir`, `read_agents_from_dir`, `read_mcp_servers_file`, `read_inference_file`; project inference also includes `load_project()?.inference` when `project.toml` exists). For skills, a private helper `fn skill_ids_in(dir: &Path) -> Result<Vec<String>>` lists `*.md` stems that pass `validate_config_file_id`, and returns empty when `dir` doesn't exist. Sort the result by `(kind, id)`.
3. Test in config.rs `mod tests`, `catalog_entries_report_sources`: `TempDir` project and global; `ConfigStore::new(project, Some(global))` and `init_project("t")` (writes the three default roles in the project). Global: write `<global>/orrery/agents/g-only.toml` and `<global>/orrery/agents/both.toml` (valid `LocalModel` agents with `inference_id = "inf"`; copy the shape another config.rs test uses), `<global>/orrery/roles/coder.toml` + `coder.md` (a copy of the default coder), `<global>/orrery/skills/style.md`, and `<global>/orrery/skills/notes.txt`. Project: `.orrery/agents/both.toml`, `.orrery/skills/style.md` and `.orrery/skills/p-skill.md`. Expect, among the entries: `(Agent, "g-only", Global)`, `(Agent, "both", ProjectOverridesGlobal)`, `(Role, "coder", ProjectOverridesGlobal)`, `(Role, "validator", Project)`, `(Skill, "style", ProjectOverridesGlobal)`, `(Skill, "p-skill", Project)`; no entry has id `"notes"`; and the list equals itself sorted by `(kind, id)`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn catalog_entries(' crates/orrery-core/src/config.rs && grep -q 'pub enum CatalogSource' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::catalog_entries_report_sources: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 106: CLI config set and config show

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 106: orrery config set <KEY> <VALUE> edits project.toml through set_field, and orrery config show [--json] prints the project config and the catalog with sources

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/src/commands.rs
  - crates/orrery-cli/Cargo.toml (add `toml.workspace = true` only)
  - Cargo.lock (only the change Cargo makes for that dependency)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1563-1567 (§9.19.7; binding)
  - crates/orrery-cli/src/args.rs:37-110 (`Command`), the `every_spec_row_parses` test
  - crates/orrery-cli/src/commands.rs:114-150 (`dispatch` match), 357-365 (`edit_project`), 1091 (`test_ctx`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `orrery-core` is not touched. No temp files or directories at runtime.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.7 ' $S && grep -q 'pub fn catalog_entries(' crates/orrery-core/src/config.rs && ! grep -q 'ConfigCmd::Show' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. args.rs: `Command::Config { #[command(subcommand)] command: ConfigCmd }` (after `Hook`), and `pub enum ConfigCmd { Set { key: String, value: String }, Show { #[arg(long)] json: bool } }` with the same derives as `GateCmd`.
2. args.rs `every_spec_row_parses`: rows `&["orrery", "config", "set", "max_step_retries", "2"]`, `&["orrery", "config", "show"]`, `&["orrery", "config", "show", "--json"]`.
3. commands.rs: `dispatch` routes `Command::Config { command }` to a new `fn dispatch_config(command: ConfigCmd, project: &Path, ctx: &mut CliContext) -> Result<u8>` that builds `ConfigStore::new(project, ctx.config_home.clone())?` and implements §9.19.7. Text `show`: `kind`/`source` strings come from `serde_json::to_value(...)` of the enum (a `Value::String`), not a hand-written match. Text `show` prints `toml::to_string_pretty(&cfg)?` of the loaded config (`Error::TomlSer` converts via `?`); no scratch directory, no `save_project` round-trip.
4. Tests in commands.rs `mod tests`:
   - `config_set_updates_project`: `init`; `ConfigCmd::Set { key: "validation_mode", value: "agents" }` → 0 and stdout contains `Set validation_mode = agents`; `"limits.mcp_call_timeout_secs"`/`"1800"` → 0; the loaded project has `validation_mode == Agents` and `limits.mcp_call_timeout_secs == 1800`. `"bogus"`/`"1"` → `Err(Error::Validation { .. })`, and the loaded project still has `validation_mode == Agents`.
   - `config_show_text_and_json`: `init`; `Show { json: false }` → stdout contains `project: `, `validation_mode = `, `catalog:` and `  role coder (project)`. `out.clear()`; `Show { json: true }` → stdout parses as a `serde_json::Value` with `["project"]["project_name"]` a string and `["catalog"]` an array containing `{"kind": "role", "id": "coder", "source": "project"}`.

5. crates/orrery-cli/Cargo.toml `[dependencies]`: add `toml.workspace = true` (alphabetical, after `serde_json`). Run `cargo check -p orrery-cli` once without `--locked` so Cargo.lock records it; no other lock changes.
[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'ConfigCmd::Show' crates/orrery-cli/src/commands.rs && grep -q 'fn dispatch_config(' crates/orrery-cli/src/commands.rs && grep -q 'toml::to_string_pretty(&cfg)' crates/orrery-cli/src/commands.rs && ! grep -q 'fn format_project_toml' crates/orrery-cli/src/commands.rs && grep -q '^toml.workspace = true' crates/orrery-cli/Cargo.toml && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(config_set_updates_project|config_show_text_and_json): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 107: Global Profiles

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 107: ProjectProfile (from_project, apply) and ConfigStore::load_profile / save_profile / list_profiles over <global_dir>/profiles/<name>.toml

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1569-1576 (§9.19.8; binding)
  - crates/orrery-core/src/config.rs:38-100 (`StageConfig`, `HooksConfig`), 159 (`RuntimeLimits`), 229-249 (`ProjectConfig`), 1544 (`atomic_write`), 1611 (`validate_config_file_id`), 1726 (`global_dir`), 1858 (`load_skill`, the not-found error shape)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `init_project` is unchanged (Step 108). No CLI yet (Step 109).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.8 ' $S && grep -q 'ConfigCmd::Show' crates/orrery-cli/src/commands.rs && ! grep -q 'pub struct ProjectProfile' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs: `pub struct ProjectProfile` exactly as §9.19.8 (derives, `deny_unknown_fields`, field order, per-field serde attributes, all fields `pub`).
2. config.rs `impl ProjectProfile`: `pub fn from_project(cfg: &ProjectConfig, roles: &[RoleConfig]) -> Self` and `pub fn apply(&self, cfg: &mut ProjectConfig)` per §9.19.8.
3. config.rs `impl ConfigStore`: `pub fn load_profile(&self, name: &str) -> Result<ProjectProfile>`, `pub fn save_profile(&self, name: &str, profile: &ProjectProfile) -> Result<PathBuf>`, `pub fn list_profiles(&self) -> Result<Vec<String>>` per §9.19.8, with the error fields and messages as written.
4. Tests in config.rs `mod tests`:
   - `profile_round_trip_and_apply`: `cfg = ProjectConfig::default_template("src")` with `validation_mode = Agents`, `max_step_retries = 2`, `max_concurrent_agents = 1`, `gate_tools = ["hybrid:step_check"]`, `stages[1].agent_ids = ["agy-impl"]`, `limits.mcp_call_timeout_secs = 1800`, and `hooks.on_step_start = Some(HookConfig { tool: "hybrid:step_start".into(), on_failure: HookFailure::Halt, args: serde_json::Map::new() })`; roles = the default roles with `coder.skills = ["repo-rules"]`. `p = ProjectProfile::from_project(&cfg, &roles)`; `p.role_skills == {"coder": ["repo-rules"]}`. Save with `save_profile("cloud", &p)` into a `TempDir` global; the returned path ends with `profiles/cloud.toml`; `load_profile("cloud") == p`. `target = ProjectConfig::default_template("dst")`; `p.apply(&mut target)`; `target.project_name == "dst"`, `target.plan_path` unchanged, and `validation_mode`, `max_step_retries`, `gate_tools`, `stages`, `hooks`, `limits` equal `cfg`'s. `ProjectProfile::default().apply(&mut x)` leaves `x` equal to a fresh template.
   - `profile_load_errors_and_list`: empty global `TempDir`: `list_profiles() == []`; `load_profile("nope")` → `Validation { field: "profile", message }` with `message.contains("profile 'nope' not found")`; `load_profile("../x")` → `PathTraversal { .. }`. Write `profiles/b.toml` = `max_step_retries = 1\n`, `profiles/a.toml` = `"validation_mode = \"Agents\"\n"`, `profiles/notes.md`; `list_profiles() == ["a", "b"]`. Write `profiles/bad.toml` = `"project_name = \"x\"\n"` → `load_profile("bad")` is `Err(Error::TomlDe { .. })` (deny_unknown_fields).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub struct ProjectProfile' crates/orrery-core/src/config.rs && grep -q 'pub fn load_profile(' crates/orrery-core/src/config.rs && grep -q 'pub fn save_profile(' crates/orrery-core/src/config.rs && grep -q 'pub fn list_profiles(' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(profile_round_trip_and_apply|profile_load_errors_and_list): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 108: init with a Profile

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 108: ConfigStore::init_project_with_profile applies a profile's settings and role skills to a new project, validating everything before writing; init_project wraps it with None

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1578-1581 (§9.19.9; binding)
  - crates/orrery-core/src/config.rs:1749 (`init_project`, with Step 100's check), `default_roles_with_rules`, `RoleConfig::validate`
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `init_project`'s signature and its callers are unchanged. Skill files are not checked at init.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.9 ' $S && grep -q 'pub fn list_profiles(' crates/orrery-core/src/config.rs && ! grep -q 'pub fn init_project_with_profile(' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs `impl ConfigStore`: `pub fn init_project_with_profile(&self, name: impl Into<String>, profile: Option<&ProjectProfile>) -> Result<ProjectConfig>` doing exactly the §9.19.9 order. Default role ids come from `default_roles_with_rules()`.
2. `init_project(&self, name)` body becomes `self.init_project_with_profile(name, None)`.
3. Tests in config.rs `mod tests`:
   - `init_with_profile_applies_settings_and_skills`: profile with `validation_mode: Some(Agents)`, `max_step_retries: Some(2)`, `gate_tools: Some(vec!["hybrid:step_check".into()])`, `role_skills: {"orchestrator": ["hybrid-orchestrator", "repo-rules"], "coder": ["repo-rules"]}`. `init_project_with_profile("p", Some(&profile))` → the loaded project has those three values and `project_name == "p"`; loaded `orchestrator.skills == ["hybrid-orchestrator", "repo-rules"]`, `coder.skills == ["repo-rules"]`, `validator.skills` empty; `load_role_rules("coder")` equals the default coder rules text.
   - `init_with_bad_profile_writes_nothing`: (a) `role_skills: {"reviewer": ["x"]}` → `Validation { field: "role_skills", message }` with `message.contains("unknown default role 'reviewer'")`; (b) `max_concurrent_agents: Some(0)` → `Validation { field: "max_concurrent_agents", .. }`; (c) `role_skills: {"coder": ["../x"]}` → `PathTraversal { .. }`. After each, `.orrery/` does not exist in that project dir (use a fresh `TempDir` per case).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn init_project_with_profile(' crates/orrery-core/src/config.rs && grep -q 'self.init_project_with_profile(name, None)' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(init_with_profile_applies_settings_and_skills|init_with_bad_profile_writes_nothing): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 109: Profile CLI

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 109: orrery init --profile <P>, orrery profile save <NAME> and orrery profile list [--json]

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1583-1586 (§9.19.10; binding)
  - crates/orrery-cli/src/args.rs:42-46 (`Command::Init`), the `every_spec_row_parses` test
  - crates/orrery-cli/src/commands.rs:76-99 (`Command::Init` dispatch), 1091 (`test_ctx`), the `test_config_home` helper
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `orrery-core` is not touched. Tests never write a profile under `test_config_home()`.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.10 ' $S && grep -q 'pub fn init_project_with_profile(' crates/orrery-core/src/config.rs && ! grep -q 'Applied profile' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. args.rs `Command::Init`: add `#[arg(long)] profile: Option<String>,` after `name`. New `Command::Profile { #[command(subcommand)] command: ProfileCmd }` (after `Config`) and `pub enum ProfileCmd { Save { name: String }, List { #[arg(long)] json: bool } }` with the same derives as `GateCmd`.
2. args.rs `every_spec_row_parses`: rows `&["orrery", "init", "--profile", "cloud-cli"]`, `&["orrery", "profile", "save", "cloud-cli"]`, `&["orrery", "profile", "list", "--json"]`. Existing `Command::Init { .. }` literals in tests gain `profile: None`.
3. commands.rs `Command::Init` arm: per §9.19.10. Without `--profile` it calls `init_project` exactly as today.
4. commands.rs: `dispatch` routes `Command::Profile { command }` to a new `fn dispatch_profile(command: ProfileCmd, project: &Path, ctx: &mut CliContext) -> Result<u8>` implementing `save` and `list` per §9.19.10.
5. Tests in commands.rs `mod tests`, each setting `ctx.config_home = Some(<its TempDir>.path().join("xdg"))` right after `test_ctx()`:
   - `profile_save_then_init_with_profile`: project A: `init`, then `ConfigCmd::Set` `validation_mode` → `agents` and `max_step_retries` → `2`, then `RoleCmd::Skills { id: "coder", names: ["repo-rules"] }`; `ProfileCmd::Save { name: "cloud" }` → 0, stdout contains `Saved profile 'cloud' to ` and `profiles/cloud.toml` exists under the xdg dir. Project B (another `TempDir`, same `ctx`): `Command::Init { path: None, name: Some("b"), profile: Some("cloud") }` → 0, stdout contains `Applied profile 'cloud'`; B's project has `validation_mode == Agents`, `max_step_retries == 2`, `project_name == "b"`, and B's `coder.skills == ["repo-rules"]`. `Init` with `profile: Some("missing")` in a third dir → `Err(Error::Validation { .. })` and that dir has no `.orrery/`.
   - `profile_list_json`: save profiles `b` and `a` from an initialized project; `ProfileCmd::List { json: true }` → stdout parses as `["a", "b"]`; `out.clear()`; `List { json: false }` → stdout is `"a\nb\n"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'Applied profile' crates/orrery-cli/src/commands.rs && grep -q 'fn dispatch_profile(' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(profile_save_then_init_with_profile|profile_list_json): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 110: README Config, Profiles and Gate Routing

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 110: the README documents config set/show, role skills, global profiles, the init refusal, TUI merge-on-save and gate-failure routing

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1519-1590 (§9.19; binding)
  - README.md: the project layout tree, the "Hook and gate arguments" and "Roles, protocol and skills" sections, the quickstart
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. State only what §9.19 specifies; no claims about untested behavior.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.19.11 ' $S && grep -q 'Applied profile' crates/orrery-cli/src/commands.rs && ! grep -q '^### Global profiles' README.md && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. Layout tree, under `~/.config/orrery/`: add `├── profiles/<name>.toml` after `skills/<name>.md`.
2. Quickstart, right after the `orrery init` line: one sentence that `orrery init` refuses a directory that already has `.orrery/project.toml` (exit 1); move `.orrery/` aside to start over.
3. "Roles, protocol and skills" section: add a `bash` line `orrery role skills coder repo-rules` with one sentence (sets an existing role's skills; no names clears them; `role show` lists them); and one sentence that in Agents mode a failed gate goes back to the Implementer with the gate output.
4. New `### Project settings` section after it: one sentence each for `orrery config set <KEY> <VALUE>` (the nine `SETTABLE_KEYS`, listed in one inline-code list) and `orrery config show [--json]` (the project config plus every catalog entry marked `global`, `project` or `project_overrides_global`), and a `bash` block with `orrery config set validation_mode agents` and `orrery config set limits.mcp_call_timeout_secs 1800`.
5. New `### Global profiles` section after that: what a profile holds (§9.19.8 fields, and never `project_name`, `plan_path` or `inference`), where it lives, and a `bash` block: `orrery profile save cloud-cli`, `orrery profile list`, `orrery init --name NewRepo --profile cloud-cli`. One sentence: MCP servers named by a profile's gate or hooks must be in the global `mcp/servers.toml` (or added to the new project) for the run to start.
6. TUI keys section: one sentence that TUI config changes reload `project.toml` and write back only the changed setting, so CLI or hand edits made while the TUI is open are kept.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q '^### Global profiles' README.md && grep -q '^### Project settings' README.md && grep -q 'profiles/<name>.toml' README.md && grep -q 'orrery role skills coder repo-rules' README.md && grep -q 'orrery init --name NewRepo --profile cloud-cli' README.md && grep -q 'project_overrides_global' README.md

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### User Step: LOOP-1

After Step 110 is committed. Proves the Phase N goal on a throwaway repo with the real binary. Uses only local, no-agent commands plus one `run` with this repo's cloud-cli agents. If you'd rather not spend agent time, skip 5 and report it as skipped.

1. Reinstall Orrery:

   ```bash
   cargo install --path /srv/devshare/Orrery/crates/orrery-cli --locked
   ```

2. Save this repo's setup as a profile, then build a fresh project from it:

   ```bash
   cd /srv/devshare/Orrery && orrery profile save cloud-cli && orrery profile list
   ```

   ```bash
   mkdir -p ~/scratch/orrery-loop1 && cd ~/scratch/orrery-loop1 && git init && orrery init --name loop1 --profile cloud-cli
   ```

   ```bash
   orrery config show
   ```

   Expect: `validation_mode = "Agents"`, `max_step_retries = 2`, `gate_tools = ["hybrid:step_check"]`, the three stage assignments, `[hooks.on_step_start]` and `mcp_call_timeout_secs = 1800`; the catalog shows the three agents as `(global)`; `orrery role show orchestrator` lists `skills: ["hybrid-orchestrator", "repo-rules"]`.

3. Init refusal:

   ```bash
   orrery config set max_step_retries 5 && orrery init --name loop1; echo "exit $?" && orrery config show | grep max_step_retries
   ```

   Expect: `exit 1`, and `max_step_retries = 5` is still there.

4. TUI keeps CLI edits: open `orrery` (the TUI) in `~/scratch/orrery-loop1`. In another shell there, run:

   ```bash
   orrery config set limits.mcp_call_timeout_secs 900 && orrery config set max_step_retries 4
   ```

   In the TUI, toggle the mode to Loop and back to Run, then quit. Then:

   ```bash
   orrery config show | grep -E 'execution_mode|mcp_call_timeout_secs|max_step_retries|gate_tools'
   ```

   Expect: `execution_mode = "Run"`, `mcp_call_timeout_secs = 900`, `max_step_retries = 4`, and `gate_tools = ["hybrid:step_check"]`.

5. Run ↔ Loop on one project (optional; uses agents): in this repo, with a pending step that's safe to run, `orrery run --step <POSITION>`, then `orrery workflow mode loop --cycles 1 && orrery run`, then `orrery workflow mode run`. Expect: no `project.toml` change other than `execution_mode` / `cycle_count` (`git diff .orrery/project.toml`).

Report back: pass/fail for 2–5, and the `orrery config show` output from step 2.

## Phase O — phase queue, step IDs and completed steps (Steps 111–122, User Step LOOP-2)

**Phase goal (frozen until the phase ends):** Orrery runs exactly what it's given, in order, and never re-runs finished work. A plan's step IDs (`1A`, `102`) are carried through parsing, checkpoints, hooks and `--step` (BUG-0001). Steps listed in the plan's Completed table start `Passed` (BUG-0018). An optional `.orrery/phase.toml` names this phase's queue (plan steps plus operator "user" items that pause the run) (FEAT-0004). `orrery mark` records a host-validated pass (FEAT-0002). Also: secret patterns are rejected in hook and gate args (BUG-0016), saved profiles always apply (BUG-0017), and `config show` prints the effective limits (FEAT-0003). Done when User Step LOOP-2 passes. Design: spec §9.20 (`ORRERY_TECHNICAL_SPECIFICATION.md:1592-1674`).

Written 2026-11-19 against `7072d20`. Facts checked while planning:
- `WorkflowCheckpoint::new` (`checkpoint.rs:299`) sets every step `Pending`. `status` with no checkpoint (`commands.rs:1072`) and the TUI (`bridge.rs:652-658`) do the same. Nothing reads the Completed table.
- Orrery's Completed rows look like `| **STEP 102** | **COMPLETED** … |`; Perigee's look like `| STEP 1A | ✅ \`b9f8909\` … |`. Both tables are in the preamble, before the first step heading, so they never touch a step hash.
- `parse_title_number` (`plan.rs:67`) makes `1A` unnumbered, and one plain `12:` heading among lettered ones fails ingest. `number` is used as the position everywhere (`pick_next_step_index` `engine.rs:1543`, report dirs `step_{:03}` `checkpoint.rs:452`, `reset_from` `checkpoint.rs:390`).
- `PlanStep` struct literals outside plan.rs: `llm.rs:1357`, `tests/live_docker.rs:152`, `tests/live_llm.rs:68` and `:151`. `RunOptions.start_step` users: `commands.rs:150` (passes the `Option` through) and engine tests `engine.rs:3117`, `5216`, `5236`, `5252`.
- The hybrid gate reads the step ID from `orrery.step_title` (`~/.local/bin/orrery-hybrid-gate`), so adding `step_id` breaks nothing.
- "step edited" is matched by `bridge.rs:2039` and `commands.rs:3857`, so the new reconcile errors keep that prefix.
- No `project.toml` in `/srv/devshare` sets hook or gate args today, so the new args secret check rejects nothing that exists. `"sk-"` would match inside `task-`, which is why the args check matches only at a token start.

### STEP 111: Plan Step IDs

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 111: PlanStep carries the plan's step ID (1A, 102), its kind (Agent/User) and an optional tracker item; numbering is positional, gaps and letters parse, duplicates and mixed headings fail, and resolve_step finds a step by ID then position

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
  - crates/orrery-core/src/llm.rs (only the `sample_step` literal at 1357)
  - crates/orrery-core/tests/live_docker.rs (only the `PlanStep` literal at 152)
  - crates/orrery-core/tests/live_llm.rs (only the `PlanStep` literals at 68 and 151)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1595-1602 (§9.20.1; binding)
  - crates/orrery-core/src/plan.rs:7-22 (`PlanStep`, `ImplementationPlan`), 67-78 (`parse_title_number`), 143-187 (numbering in `parse`), 217-219 (`step`), 301-319 (numbering tests), 371-383 (`acceptance_fixture_counts_plan_steps`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No Completed table yet (Step 112). Nothing reads `id`, `kind` or `item_id` yet. `number` stays the 1-based position.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.1 ' $S && ! grep -q 'pub fn parse_step_id(' crates/orrery-core/src/plan.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. plan.rs: `#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)] pub enum StepKind { #[default] Agent, User }`. `PlanStep` gains, after `number`, in order: `pub id: String`, `pub kind: StepKind`, `pub item_id: Option<String>`.
2. plan.rs: replace `parse_title_number` with `pub fn parse_step_id(title: &str) -> Option<&str>` and add `pub fn is_step_id(s: &str) -> bool`, both per §9.20.1.
3. plan.rs `ImplementationPlan::parse`: replace the numbering block (143-174) per §9.20.1. Collect `parse_step_id` for every title. If any is `Some`: a `None` → the "step heading without an ID" `PlanParse` at that marker line; a repeat → the "duplicate step ID" `PlanParse` at the repeat's marker line, naming the first line. If all are `None`: `id = (index + 1).to_string()`. `number = index + 1` always; `kind: StepKind::Agent`; `item_id: None`.
4. plan.rs: `pub fn step_by_id(&self, id: &str) -> Option<&PlanStep>` and `pub fn resolve_step(&self, arg: &str) -> Option<&PlanStep>` per §9.20.1. `step(number)` is unchanged.
5. The four struct literals outside plan.rs gain `id: "<their number>".to_string(), kind: StepKind::Agent, item_id: None` (import `StepKind` where needed).
6. Tests in plan.rs `mod tests`:
   - Delete `numbering_gap_rejected`. Add `ids_allow_gaps_and_letters`: `"## S 1: a\n## S 3: b\n## S 3A: c\n"` → ids `["1", "3", "3A"]`, numbers `[1, 2, 3]`, all `kind == StepKind::Agent`, all `item_id == None`.
   - `mixed_numbered_and_unnumbered_rejected` keeps its input and still expects `PlanParse { line: 2, .. }`.
   - Add `duplicate_id_rejected`: `"## S 1: a\n## S 2: b\n## S 1: c\n"` → `PlanParse { line: 3, message }` with `message.contains("duplicate step ID '1'")` and `message.contains("line 1")`.
   - `unnumbered_titles_use_index` also asserts ids `"1"` and `"2"`.
   - Add `resolve_step_prefers_id_then_position`: on `"## S 2: a\n## S 1: b\n"`, `resolve_step("1")` has title `"1: b"`, `resolve_step("9")` is `None`, `step_by_id("2")` has title `"2: a"`. On `"## S 1A: a\n## S 1B: b\n"`, `resolve_step("2")` has title `"1B: b"` and `resolve_step("1C")` is `None`.
   - `acceptance_fixture_counts_plan_steps` also asserts every step has `id == number.to_string()`. Leave its count and range as they are.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn parse_step_id(' crates/orrery-core/src/plan.rs && grep -q 'pub fn resolve_step(' crates/orrery-core/src/plan.rs && ! grep -q 'fn parse_title_number' crates/orrery-core/src/plan.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^plan::tests::(ids_allow_gaps_and_letters|duplicate_id_rejected|resolve_step_prefers_id_then_position): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 112: Completed Table

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 112: ImplementationPlan::parse fills completed_ids from the plan's Completed roadmap table (rows whose first cell is "<marker label> <ID>", bold or plain), outside code fences

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1603-1609 (§9.20.2; binding)
  - crates/orrery-core/src/plan.rs (`parse`, its fence tracking, `is_step_id` from Step 111)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Nothing reads `completed_ids` yet (Step 114). Step hashes and step bodies are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.2 ' $S && grep -q 'pub fn parse_step_id(' crates/orrery-core/src/plan.rs && ! grep -q 'pub completed_ids:' crates/orrery-core/src/plan.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. plan.rs `ImplementationPlan`: `pub completed_ids: BTreeSet<String>` after `steps`.
2. plan.rs `parse`: during the existing line loop, using the same fence state (a line inside a fence is never a heading or a row), track the completed section and collect IDs exactly per §9.20.2. Put the row-cell logic in a private `fn completed_row_id<'a>(line: &'a str, label: &str) -> Option<&'a str>` or an owned-`String` equivalent. The label is computed once from `step_marker`.
3. Tests in plan.rs `mod tests`:
   - `completed_table_ids`: marker `"### STEP "`, input (one string, `\n` line ends):
     `# P` / `### Up Next` / `| # | Step |` / `| 1 | **STEP 3** |` / `### Completed` / `| Step | Status |` / `| :--- | :---: |` / `| **STEP 1** | **COMPLETED** |` / `| STEP 2A | done abc1234 |` / `| [USER] CI-1 | done |` / `| \`STEP 9\` | x |` / `| STEP x1 | bad id |` / `### Notes` / `| STEP 3 | not done |` / `### STEP 1: a` / `body` / a ``` fence holding `### Completed` and `| STEP 3 | fenced |` and its closing ``` / `### STEP 2A: b` / `### STEP 3: c`.
     → `completed_ids == {"1", "2A", "9"}`; the three steps still parse with ids `["1", "2A", "3"]`.
   - `completed_table_absent_is_empty`: `SAMPLE_PLAN` with marker `"## S "` → `completed_ids` is empty.
   - `acceptance_fixture_counts_plan_steps` also asserts `completed_ids` contains `"1"` and `"110"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub completed_ids:' crates/orrery-core/src/plan.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^plan::tests::(completed_table_ids|completed_table_absent_is_empty): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 113: Phase Queue

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 113: new orrery-core module phase.rs: PhaseQueue / QueueEntry read from .orrery/phase.toml, validated, and apply_queue builds the run plan (queued plan steps plus synthetic user steps, renumbered); load_run_plan wraps it

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/phase.rs (new)
  - crates/orrery-core/src/lib.rs (only `pub mod phase;`, in alphabetical order)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1610-1628 (§9.20.3; binding)
  - crates/orrery-core/src/plan.rs (`PlanStep`, `StepKind`, `is_step_id`, `step_by_id`, `sha256_hex`, `from_file`)
  - crates/orrery-core/src/lib.rs (`Error::Validation`, `Error::TomlDe`, `Error::Io`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Nothing calls `load_run_plan` yet (Steps 116-118). Orrery never writes phase.toml.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.3 ' $S && grep -q 'pub completed_ids:' crates/orrery-core/src/plan.rs && test ! -e crates/orrery-core/src/phase.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. phase.rs: `PHASE_FILE`, `PhaseQueue` and `QueueEntry` exactly as §9.20.3 (derives, `deny_unknown_fields`, field order, serde attributes, all fields `pub`).
2. phase.rs: `PhaseQueue::validate` with the seven checks and messages of §9.20.3, in that order per entry (the empty-queue check first). `PhaseQueue::load(orrery_dir: &Path) -> Result<Option<PhaseQueue>>` per §9.20.3.
3. phase.rs: `pub fn apply_queue(plan: &ImplementationPlan, queue: &PhaseQueue) -> Result<ImplementationPlan>` and `pub fn load_run_plan(plan_path: &Path, step_marker: &str, orrery_dir: &Path) -> Result<ImplementationPlan>` per §9.20.3.
4. lib.rs: `pub mod phase;` between `pub mod mcp;` and `pub mod plan;`.
5. Tests in phase.rs `#[cfg(test)] mod tests`:
   - `queue_selects_and_orders_steps`: plan `"## S 1: a\nA\n## S 2: b\nB\n## S 2A: c\nC\n## S 3: d\nD\n"` (marker `"## S "`); queue `[{step "3", item "TASK-1"}, {user "LOOP-1", title "Check"}, {step "1"}]` → ids `["3", "LOOP-1", "1"]`, numbers `[1, 2, 3]`, indexes `[0, 1, 2]`, kinds `[Agent, User, Agent]`, item_ids `[Some("TASK-1"), None, None]`; the user step's title is `"LOOP-1: Check"` and body `"Check"`; step `"3"`'s `sha256_hex` and body equal the plan's step 3; `step_marker` is copied. A user entry without `title` gets title `"U: U"` and body `""`.
   - `queue_rejects_bad_entries`: each case `validate()` → `Error::Validation` with the §9.20.3 message: empty queue (field `"phase.queue"`); both `step` and `user`; neither; `step "x1"`; `user "a b"`; `item "T 1"`; `title` on a step entry; `step "1"` twice (`"duplicate queue ID '1'"`). Separately, `apply_queue` with `step "9"` → `Validation { field: "phase.queue[0]", message }` with `message.contains("step '9' is not in the plan")`.
   - `load_run_plan_reads_phase_file`: `TempDir` with `plan.md` (the plan above) and an `.orrery/` dir. No `phase.toml` → 4 steps, ids `["1", "2", "2A", "3"]`. Write `.orrery/phase.toml` = `phase = "O"\n[[queue]]\nstep = "2A"\n[[queue]]\nuser = "U1"\ntitle = "Check"\n` → ids `["2A", "U1"]`. Write `phase.toml` = `[[queue]]\nstep = "1"\nbogus = 1\n` → `Err(Error::TomlDe { .. })`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^pub mod phase;' crates/orrery-core/src/lib.rs && grep -q 'pub fn load_run_plan(' crates/orrery-core/src/phase.rs && grep -q 'pub fn apply_queue(' crates/orrery-core/src/phase.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^phase::tests::(queue_selects_and_orders_steps|queue_rejects_bad_entries|load_run_plan_reads_phase_file): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 114: Checkpoints by Step ID

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 114: WorkflowCheckpoint records step IDs, seeds Passed from the plan's completed_ids, reconciles by ID (reorder, insert, remove) with a guard on the active step, keeps the positional path for old checkpoints, and gains mark_passed with an operator-pass record

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/checkpoint.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1629-1642 (§9.20.4; binding)
  - crates/orrery-core/src/checkpoint.rs:266-287 (`WorkflowCheckpoint`), 299-317 (`new`), 319-388 (`reconcile`), 390-413 (`reset_from`), 415-421 (`push_hook_result`, `MAX_HOOK_RESULTS`), 915-921 (`three_step_plan`), 1083-1228 (reconcile tests)
  - crates/orrery-core/src/plan.rs (`PlanStep::id`, `ImplementationPlan::completed_ids`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `ReconcileOutcome` keeps its variants and fields (engine.rs destructures it). Report paths stay `step_{number:03}`. `reset_from` is unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.4 ' $S && grep -q 'pub fn load_run_plan(' crates/orrery-core/src/phase.rs && ! grep -q 'pub fn mark_passed(' crates/orrery-core/src/checkpoint.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. checkpoint.rs: `OperatorPass` exactly as §9.20.4. `WorkflowCheckpoint` gains `step_ids` (after `step_hashes`) and `operator_passes` (last), both with the §9.20.4 serde attributes.
2. `new(plan)`: fill `step_ids` and seed statuses from `plan.completed_ids` per §9.20.4.
3. `reconcile(plan)`: keep today's body as a private `fn reconcile_positional(&mut self, plan) -> Result<ReconcileOutcome>`, used when `step_ids` is empty, after which `step_ids` is set from the plan. Add `fn reconcile_by_id(&mut self, plan) -> Result<ReconcileOutcome>` implementing §9.20.4 steps 1-5, with both error messages starting `step edited:` exactly as written. Seeding runs last in both paths. `plan_sha256` is updated in both paths as today.
4. `pub fn mark_passed(&mut self, index: usize, note: impl Into<String>) -> Result<()>` per §9.20.4.
5. Existing tests: `reconcile_removed_pending_ok_removed_passed_err` calls `cp.step_ids.clear()` right after each `WorkflowCheckpoint::new`, so it keeps testing the legacy positional path. Every other existing test is unchanged and passes.
6. New tests in checkpoint.rs `mod tests` (plans via `ImplementationPlan::parse(.., "## S ")`; a Completed section is `"### Completed\n| S 1 | done |\n"` before the first step, since the marker label is `S`):
   - `new_checkpoint_seeds_completed`: plan with that Completed section and steps `1`, `2` → statuses `[Passed, Pending]`, `step_ids == ["1", "2"]`.
   - `reconcile_by_id_reorders_and_appends`: from `"## S 1: a\n## S 2: b\n## S 3: c\n"`, mark index 0 `Passed`; reconcile with `"## S 3: c\n## S 1: a\n## S 4: d\n"` → `Updated { appended: 1, removed: 1, .. }`, `step_ids == ["3", "1", "4"]`, statuses `[Pending, Passed, Pending]`, hashes equal the new plan's.
   - `reconcile_by_id_guards_active_step`: same first plan, index 1 `InProgress` and `current_step_index = 1`; reconcile with `"## S 2: b\n## S 1: a\n## S 3: c\n"` (step 2 moved) → `Error::Engine { step_number: 2, message }` with `message.starts_with("step edited:")` and `message.contains("orrery reset --step 2")`; state unchanged afterwards (`step_ids` still `["1", "2", "3"]`).
   - `reconcile_by_id_accepts_completed_edit`: index 0 `Passed`; reconcile with the step-1 body edited and a Completed section listing `S 1` → `Ok`, status still `Passed`, hash updated. Without the Completed section the same edit → `Error::Engine { step_number: 1, message }` with `message.starts_with("step edited:")`.
   - `legacy_checkpoint_reconciles_positionally`: `toml::from_str` a checkpoint string with no `step_ids` key (serialize a fresh one, then remove its `step_ids` line) → loads with `step_ids` empty; reconcile against the same plan → `Unchanged` and `step_ids` filled.
   - `mark_passed_records_operator_pass`: index 1 `AwaitingOperator`, `current_step_index = 1`, `phase = AwaitingOperator`, `awaiting_reason = Some(..)`, `round = 3` → `mark_passed(1, "validated on host")` → status `Passed`, `phase == Idle`, `awaiting_reason == None`, `round == 0`, `operator_passes == [OperatorPass { step_id: "2", note: "validated on host", .. }]`; `mark_passed(9, "")` → `Error::Engine { step_number: 10, .. }`; a TOML round trip keeps `operator_passes`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub fn mark_passed(' crates/orrery-core/src/checkpoint.rs && grep -q 'fn reconcile_by_id(' crates/orrery-core/src/checkpoint.rs && grep -q 'pub struct OperatorPass' crates/orrery-core/src/checkpoint.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^checkpoint::tests::(new_checkpoint_seeds_completed|reconcile_by_id_reorders_and_appends|reconcile_by_id_guards_active_step|reconcile_by_id_accepts_completed_edit|legacy_checkpoint_reconciles_positionally|mark_passed_records_operator_pass): test$')" -eq 6

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 115: User Steps in the Engine

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 115: the engine pauses at a user step (AwaitingOperator, no agents, hooks or gate); approve passes it and the run continues to the next item, reject keeps it paused and ends the run

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1643-1648 (§9.20.5; binding)
  - crates/orrery-core/src/engine.rs:223-228 (`AwaitingContext`), 291-299 (`StepRunState`), 309-319 (`race_cancel!`), 410-428 (step pick in the run loop), 1109-1159 (`enter_awaiting_operator`), 1161-1220 (`apply_operator_decision`), 1222-1290 (`complete_step_pass`), 2201 (`test_context`), 2314 (`attach_mock_driver`), 2394 (`script_passing_step`), 5198-5260 (`start_step_must_be_pending`, a pattern to copy)
  - crates/orrery-core/src/phase.rs (`apply_queue`, `PhaseQueue`, `QueueEntry`), crates/orrery-core/src/plan.rs (`StepKind`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `RunOptions`, hook arguments and `build_engine` are unchanged (Step 116). Agent-step behavior is unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.5 ' $S && grep -q 'pub fn mark_passed(' crates/orrery-core/src/checkpoint.rs && ! grep -q 'fn run_user_step(' crates/orrery-core/src/engine.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. engine.rs: `AwaitingContext::UserStep`.
2. engine.rs run loop: right after `state.current_step_index = step_idx;`, the user-step branch of §9.20.5, wrapped in `race_cancel!(self, cancel, state, step_idx, step, ...)`.
3. engine.rs: `async fn run_user_step(&self, state: &mut WorkflowCheckpoint, step_idx: usize, wait_for_operator: bool) -> Result<Option<RunOutcome>>` per §9.20.5 (reason text `format!("user step {}", step.title)`).
4. engine.rs `enter_awaiting_operator`: run the halt hook only when the step's `kind == StepKind::Agent` (and, as today, only when it wasn't already `AwaitingOperator`).
5. engine.rs `apply_operator_decision`: the two `UserStep` arms of §9.20.5.
6. Tests in engine.rs `mod tests` (build the context with `test_context` and the three-stage setup of `start_step_must_be_pending`, then `ctx.plan = apply_queue(&ctx.plan, &PhaseQueue { phase: String::new(), queue: vec![QueueEntry { user: Some("U1".into()), title: Some("Check".into()), ..Default::default() }, QueueEntry { step: Some("1".into()), ..Default::default() }] }).unwrap();` before `WorkflowEngine::new`; script one passing step):
   - `user_step_pauses_then_approve_passes`: first `run(RunOptions::default())` → `RunOutcome::AwaitingOperator { step_number: 1, reason }` with `reason == "user step U1: Check"`; `mock.invocations()` is empty; saved statuses `[AwaitingOperator, Pending]`. Set `operator_decision = Some(OperatorDecision::Approve)` in the saved checkpoint and save it. Second `run(RunOptions::default())` → `RunOutcome::Completed { steps_passed: 1 }`; saved statuses `[Passed, Passed]`.
   - `user_step_reject_halts`: after the first pause, save `operator_decision = Some(OperatorDecision::Reject { feedback: "not yet".into() })`; the next run → `RunOutcome::AwaitingOperator { step_number: 1, reason: "user step rejected: not yet".into() }`; statuses `[AwaitingOperator, Pending]`; `mock.invocations()` still empty.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn run_user_step(' crates/orrery-core/src/engine.rs && grep -q 'AwaitingContext::UserStep' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(user_step_pauses_then_approve_passes|user_step_reject_halts): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 116: Step IDs in the Engine and run --step

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 116: RunOptions.start_step is a string resolved by ID then position, hooks and gates get orrery.step_id (and item_id when set), build_engine loads the run plan through load_run_plan, and orrery run --step takes an ID

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
  - crates/orrery-cli/src/args.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1649-1654 (§9.20.6; binding)
  - crates/orrery-core/src/engine.rs:70-76 (`RunOptions`), 1317-1324 (hook `orrery` object), 1412-1419 (gate `orrery` object), 1543-1588 (`pick_next_step_index`), 2007-2026 (`build_engine` plan load), 3906 (`hook_args_contain_orrery_object`), 5198-5260 (`start_step_must_be_pending`)
  - crates/orrery-cli/src/args.rs:94-101 (`Command::Run`), 493 (`every_spec_row_parses`); crates/orrery-cli/src/commands.rs:150 (passes `step` into `start_step`; compiles unchanged once both are `Option<String>`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `reset`, `status`, `ingest` and `mark` are Step 117; the TUI is Step 118. Existing `orrery` keys keep their names and values.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.6 ' $S && grep -q 'fn run_user_step(' crates/orrery-core/src/engine.rs && ! grep -q '"step_id": step.id' crates/orrery-core/src/engine.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. engine.rs `RunOptions.start_step: Option<String>`; `pick_next_step_index` takes `Option<String>` and resolves per §9.20.6 with both error shapes as written.
2. engine.rs: both `orrery` JSON objects (hook and gate) gain `"step_id": step.id`; when `step.item_id` is `Some(item)`, insert `"item_id": item` into that object.
3. engine.rs `build_engine`: `let plan = crate::phase::load_run_plan(&plan_path, &project.step_marker, &store.orrery_dir())?;`.
4. args.rs `Command::Run`: `step: Option<String>`. `every_spec_row_parses` gains `&["orrery", "run", "--step", "1A"]`.
5. Tests:
   - `start_step_must_be_pending` uses `Some("2".into())` and `Some("99".into())`; its expectations are unchanged (`step_number` 2 and 99). The test at 3117 uses `Some("1".into())`.
   - `hook_args_contain_orrery_object` also asserts `orrery.step_id == "1"` and that `item_id` is absent.
   - New `start_step_accepts_lettered_id` in engine.rs: `ctx.plan = ImplementationPlan::parse("## Step 1A: a\nbody\n## Step 1B: b\nbody\n", "## Step ").unwrap();` before `WorkflowEngine::new`; `run(RunOptions { start_step: Some("1B".into()), ..Default::default() })` with one scripted passing step → `Completed { steps_passed: 1 }`, statuses `[Pending, Passed]`; `start_step: Some("1C".into())` → `Error::Engine { step_number: 0, message }` with `message.contains("step '1C' not found")`.
   - New `hook_args_include_item_id` in engine.rs: copy `hook_args_contain_orrery_object`'s setup, set `ctx.plan.steps[0].item_id = Some("TASK-0001".into())`; the hook call's `orrery.item_id == "TASK-0001"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && test "$(grep -c '"step_id": step.id' crates/orrery-core/src/engine.rs)" -ge 2 && grep -q 'load_run_plan(' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(start_step_accepts_lettered_id|hook_args_include_item_id): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 117: CLI Step IDs, Queue and mark

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 117: orrery reset --step and the new orrery mark --step take step IDs; status, reset, mark and ingest load the run plan (phase.toml queue, Completed seeding); status and ingest show IDs and user steps

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1655-1659 (§9.20.7; binding)
  - crates/orrery-cli/src/args.rs:107-110 (`Command::Reset`), 493 (`every_spec_row_parses`)
  - crates/orrery-cli/src/commands.rs:114-127 (`Command::Ingest`), 976-1003 (`dispatch_operator_decision`), 1005-1021 (`dispatch_reset`), 1023-1110 (`dispatch_status`), 1151 (`mod tests`, `test_ctx`)
  - crates/orrery-core/src/phase.rs (`load_run_plan`), crates/orrery-core/src/checkpoint.rs (`mark_passed`, `step_ids`, `new`), crates/orrery-core/src/plan.rs (`StepKind`, `resolve_step`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `orrery-core` and the TUI are not touched. `approve` / `reject` are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.7 ' $S && grep -q '"step_id": step.id' crates/orrery-core/src/engine.rs && ! grep -q 'Marked step' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. args.rs: `Command::Reset { #[arg(long)] step: String }`; new `Command::Mark { #[arg(long)] step: String, #[arg(long, default_value = "")] note: String }` right after `Reset`. `every_spec_row_parses` gains `&["orrery", "reset", "--step", "2A"]` and `&["orrery", "mark", "--step", "1A", "--note", "validated on host"]`.
2. commands.rs: a private `fn load_cli_plan(store: &ConfigStore, cfg: &ProjectConfig) -> Result<ImplementationPlan>` (resolve `cfg.plan_path`, then `load_run_plan(&resolved, &cfg.step_marker, &store.orrery_dir())`). `dispatch_status`, `dispatch_reset` and the new `dispatch_mark` use it; `Command::Ingest` calls `load_run_plan` with its own `resolved` and `step_marker`.
3. commands.rs: a private `fn resolve_checkpoint_step(state: &WorkflowCheckpoint, arg: &str) -> Result<usize>` returning a 0-based index: the position of `arg` in `state.step_ids`, else `arg` as a 1-based position within `1..=state.step_statuses.len()`, else the §9.20.7 `Validation` error.
4. commands.rs `dispatch_reset(step: String, ..)` and new `dispatch_mark(step: String, note: String, ..)`: load the checkpoint, or `WorkflowCheckpoint::new(&plan)` when there isn't one, resolve with `resolve_checkpoint_step`, then `reset_from(index + 1)` / `mark_passed(index, note)`, save, and print the §9.20.7 lines using the step's ID (`state.step_ids[index]`, or the position when `step_ids` is empty).
5. commands.rs `dispatch_status` and `Command::Ingest`: output per §9.20.7. With no checkpoint, status uses `WorkflowCheckpoint::new(&plan).step_statuses`.
6. Existing tests: `Command::Reset` literals use `step: "<n>".to_string()`; nothing else changes.
7. New tests in commands.rs `mod tests` (each `init`s a `TempDir`, writes its own plan file there and `ingest`s it with `marker: Some("### STEP ".into())`):
   - `status_seeds_completed_steps`: plan `"### Completed\n| STEP 1A | done |\n### STEP 1A: a\nA\n### STEP 1B: b\nB\n"`; `status --json` with no checkpoint → steps `[{"id": "1A", "kind": "agent", "status": "Passed"}, {"id": "1B", "kind": "agent", "status": "Pending"}]` (compare those three keys).
   - `mark_and_reset_take_step_ids`: same plan without the Completed section; `Mark { step: "1B", note: "host ok" }` → 0, stdout contains `Marked step 1B Passed`, the saved checkpoint's statuses are `[Pending, Passed]` and `operator_passes[0].note == "host ok"`; `Reset { step: "1A" }` → 0, stdout contains `Reset steps from step 1A to Pending`, statuses `[Pending, Pending]`; `Mark { step: "9Z", .. }` → `Err(Error::Validation { field, .. })` with `field == "step"`.
   - `ingest_and_status_follow_phase_queue`: plan with `1A`, `1B`, `2`; write `.orrery/phase.toml` = `[[queue]]\nstep = "2"\nitem = "TASK-0001"\n[[queue]]\nuser = "U1"\ntitle = "Check"\n[[queue]]\nstep = "1A"\n`; `ingest` stdout lines are exactly `2: …`, `[USER] U1: Check`, `1A: …` (the plan's titles); `status --json` steps have ids `["2", "U1", "1A"]`, kinds `["agent", "user", "agent"]`, and the first has `"item_id": "TASK-0001"`; text `status` contains `[Pending] [USER] U1: Check`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'Marked step' crates/orrery-cli/src/commands.rs && grep -q 'fn resolve_checkpoint_step(' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(status_seeds_completed_steps|mark_and_reset_take_step_ids|ingest_and_status_follow_phase_queue): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 118: TUI Loads the Run Plan

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 118: the TUI loads the plan through load_run_plan (phase.toml queue) and, with no checkpoint or a failed reconcile, seeds the task list from WorkflowCheckpoint::new so completed steps show Passed

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1660-1662 (§9.20.8; binding)
  - crates/orrery-tui/src/bridge.rs:378-400 (ingest plan load), 632-661 (`load_step_statuses`), 663-686 (`load_initial_app`), 800 (`mod tests`)
  - crates/orrery-core/src/phase.rs (`load_run_plan`), crates/orrery-core/src/checkpoint.rs (`WorkflowCheckpoint::new`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. app.rs, widgets.rs and the keymap are not touched. A failed reconcile still sets `status_message` as today.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.8 ' $S && grep -q 'Marked step' crates/orrery-cli/src/commands.rs && ! grep -q 'load_run_plan' crates/orrery-tui/src/bridge.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. bridge.rs: the two non-test `ImplementationPlan::from_file` calls (ingest at 385, `load_initial_app` at 673) become `orrery_core::phase::load_run_plan(<path>, &app.config.step_marker, &<store>.orrery_dir())`.
2. bridge.rs `load_step_statuses`: the three `vec![StepStatus::Pending; plan.steps.len()]` fallbacks become `WorkflowCheckpoint::new(plan).step_statuses`.
3. Tests in bridge.rs `mod tests`:
   - `initial_statuses_seed_completed_steps`: a `TempDir` project (`init_project`), plan file `"### Completed\n| STEP 1 | done |\n### STEP 1: a\nA\n### STEP 2: b\nB\n"`, `plan_path` and `step_marker = "### STEP "` saved, no checkpoint → `load_initial_app(..)` gives `step_statuses == [Passed, Pending]`.
   - `tui_plan_follows_phase_queue`: same project plus `.orrery/phase.toml` = `[[queue]]\nstep = "2"\n[[queue]]\nuser = "U1"\n` → `app.plan` step ids `["2", "U1"]` and `step_statuses == [Pending, Pending]`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && test "$(grep -c 'load_run_plan(' crates/orrery-tui/src/bridge.rs)" -ge 2 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^bridge::tests::(initial_statuses_seed_completed_steps|tui_plan_follows_phase_queue): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 119: Secrets in Hook and Gate Args

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 119: validate_tool_args rejects embedded secret patterns in any string of a hook's or gate's configured args, matching only at a token start so ordinary words like --task-id pass

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1663-1665 (§9.20.9; binding)
  - crates/orrery-core/src/config.rs:21 (`EMBEDDED_SECRET_PATTERNS`), 60-80 (`HookConfig::validate`), 1551-1568 (`validate_tool_args`), 1695-1706 (`check_no_embedded_secret`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `check_no_embedded_secret` and its callers are unchanged. Object keys are not scanned.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.9 ' $S && grep -q 'load_run_plan' crates/orrery-tui/src/bridge.rs && ! grep -q 'fn check_args_no_embedded_secret(' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs: private `fn secret_token_match(value: &str) -> Option<&'static str>`: the first pattern in `EMBEDDED_SECRET_PATTERNS` that occurs in `value` at byte index 0 or right after a byte that isn't ASCII alphanumeric.
2. config.rs: private `fn check_args_no_embedded_secret(field: &str, value: &serde_json::Value) -> Result<()>`: strings use `secret_token_match` (a hit → the §9.20.9 `Error::Security`); arrays recurse with `<field>[<i>]`; objects recurse with `<field>.<key>`; other values pass.
3. config.rs `validate_tool_args`: after the existing checks, call `check_args_no_embedded_secret(&format!("{field}.{key}"), value)?` for each entry.
4. Tests in config.rs `mod tests`:
   - `tool_args_reject_embedded_secrets`: `validate_tool_args` on `{"token": "sk-abc123"}` (field `"hooks.on_step_start.args"`) → `Error::Security { message }` with `message.contains("hooks.on_step_start.args.token")` and `message.contains("'sk-'")`; `{"headers": {"auth": "Bearer abc"}}` → Security naming `headers.auth`; `{"list": ["ok", "ghp_123"]}` → Security naming `list[1]`. A `HookConfig { tool: "neb:git_commit_documented".into(), on_failure: HookFailure::Halt, args: {"summary": "xoxb-1"} }.validate("hooks.on_step_pass.tool")` → `Error::Security`.
   - `tool_args_allow_secret_lookalikes`: `{"script": "validate-task-step.sh", "flag": "--disk-check", "note": "risk-free", "n": 3, "dry_run": false}` → `Ok(())`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn check_args_no_embedded_secret(' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(tool_args_reject_embedded_secrets|tool_args_allow_secret_lookalikes): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 120: Profiles Keep Default-Role Skills Only

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 120: ProjectProfile::from_project records role_skills only for the default roles (orchestrator, coder, validator), so every saved profile applies with init --profile

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1666-1668 (§9.20.10; binding), 1578-1581 (§9.19.9)
  - crates/orrery-core/src/config.rs:746 (`from_project`), `init_project_with_profile`, 2839 (`default_roles_with_rules`), 5282 (`profile_round_trip_and_apply`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `init_project_with_profile` and its unknown-role error are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.10 ' $S && grep -q 'fn check_args_no_embedded_secret(' crates/orrery-core/src/config.rs && ! grep -q 'DEFAULT_ROLE_IDS' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs: `const DEFAULT_ROLE_IDS: [&str; 3] = ["orchestrator", "coder", "validator"];`. `init_project_with_profile`'s unknown-role check uses it instead of scanning `default_roles_with_rules()` (same error, same message).
2. config.rs `from_project`: the `role_skills` filter also requires `DEFAULT_ROLE_IDS.contains(&r.role_id.as_str())`.
3. Test in config.rs `mod tests`, `profile_skips_custom_role_skills`: default roles with `coder.skills = ["repo-rules"]` plus `RoleConfig { role_id: "reviewer", display_name: "Reviewer", kind: RoleKind::Validator, rules_file: "roles/reviewer.md", allowed_mcp_tools: vec![], skills: vec!["house-style"] }` → `from_project` gives `role_skills == {"coder": ["repo-rules"]}`; `init_project_with_profile("p", Some(&profile))` in a fresh `TempDir` → `Ok`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'DEFAULT_ROLE_IDS' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::profile_skips_custom_role_skills: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 121: Effective Limits in config show

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 121: orrery config show prints the effective [limits] (text: a "limits (effective):" block; JSON: a "limits" key) even when project.toml leaves them out at their defaults

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1669-1671 (§9.20.11; binding), 1563-1567 (§9.19.7)
  - crates/orrery-cli/src/commands.rs:383 (`dispatch_config`), `config_show_text_and_json`
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `ProjectConfig` serialization is unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.11 ' $S && grep -q 'DEFAULT_ROLE_IDS' crates/orrery-core/src/config.rs && ! grep -q 'limits (effective):' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. commands.rs `dispatch_config`, text `show`: after printing the project TOML and before `catalog:`, print `limits (effective):` and then `toml::to_string_pretty(&cfg.limits)?`.
2. commands.rs `dispatch_config`, JSON `show`: the payload gains `"limits": cfg.limits`.
3. Test in commands.rs `mod tests`, `config_show_prints_effective_limits`: `init`; text `show` stdout contains `limits (effective):` and `mcp_call_timeout_secs = `; JSON `show` has `["limits"]["mcp_call_timeout_secs"]` as a number.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'limits (effective):' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::config_show_prints_effective_limits: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 122: README Phase Queue, Step IDs and mark

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 122: README documents phase.toml, step IDs, the Completed table rule, orrery mark, the step_id/item_id hook args, the args secret check and the effective limits in config show

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1592-1674 (§9.20; binding)
  - README.md (Quickstart, "Project layout", "Hook and gate arguments", "Project settings", "Security")
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Placeholder names and paths only.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.20.12 ' $S && grep -q 'limits (effective):' crates/orrery-cli/src/commands.rs && ! grep -q '^### Phase queue' README.md && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. "Project layout" tree, project `.orrery/` block: add `├── phase.toml` with the comment `# optional: this phase's run queue`.
2. New `### Phase queue` section after "Project settings": what `phase.toml` holds (the §9.20.3 fields), that the queue order is the run order and every other plan step is ignored, that a `user` entry pauses the run until `orrery approve` (or `reject`), that `item` reaches hooks as `orrery.item_id`, and that with no `phase.toml` the whole plan runs in file order. A `toml` block with this example, exactly:
   phase = "O"
   [[queue]]
   step = "12A"
   item = "TASK-0042"
   [[queue]]
   user = "VM-1"
   title = "Boot test on the VM"
   [[queue]]
   step = "12B"
3. Same section: one paragraph on step IDs (`12`, `12A`; gaps and letters allowed; `--step` takes an ID and falls back to position) and the Completed table (a `### Completed` table row whose first cell is the marker's label plus an ID, such as `STEP 12A`, starts that step `Passed`). A `bash` block: `orrery status`, `orrery run --step 12A`, `orrery mark --step 12A --note "validated on the host"`, `orrery reset --step 12A`.
4. "Hook and gate arguments": one sentence that the `orrery` object also carries `step_id`, and `item_id` when the queue sets one; one sentence that configured args are rejected if a string starts a token with a secret pattern (`sk-`, `Bearer `, `AIza`, `ghp_`, `xox`).
5. "Project settings": one sentence that `config show` ends its project section with `limits (effective):`, the limits in force even when `project.toml` leaves them out.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q '^### Phase queue' README.md && grep -q 'phase.toml' README.md && grep -q 'orrery mark --step 12A' README.md && grep -q 'user = "VM-1"' README.md && grep -q 'item_id' README.md && grep -q 'limits (effective):' README.md

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### User Step: LOOP-2

After Step 122 is committed. Proves the Phase O goal on a throwaway repo with the real binary. No agent time: the queue has only user items, and agent steps are checked through `status`, `mark` and `reset`.

1. Reinstall Orrery:

   ```bash
   cargo install --path /srv/devshare/Orrery/crates/orrery-cli --locked
   ```

2. Scratch repo with a lettered plan and one completed step:

   ```bash
   mkdir -p ~/scratch/orrery-loop2 && cd ~/scratch/orrery-loop2 && git init && orrery init --name loop2 --profile cloud-cli && orrery gate clear && orrery hook clear start
   ```

   ```bash
   printf '# Plan\n### Completed\n| Step | Status |\n| :--- | :--- |\n| **STEP 1A** | **COMPLETED** |\n---\n### STEP 1A: First\nA\n### STEP 1B: Second\nB\n### STEP 2: Third\nC\n' > PLAN.md && orrery ingest PLAN.md --marker "### STEP " && orrery status
   ```

   Expect: `ingest` lists `1A: First`, `1B: Second`, `2: Third`; `status` shows `[Passed] 1A: First` and the other two `[Pending]`.

3. Queue with user items:

   ```bash
   printf 'phase = "T"\n[[queue]]\nuser = "U1"\ntitle = "First check"\n[[queue]]\nstep = "1B"\n[[queue]]\nuser = "U2"\ntitle = "Second check"\n' > .orrery/phase.toml && orrery ingest PLAN.md --marker "### STEP " && orrery status
   ```

   Expect: three lines, in order: `[USER] U1: First check`, `1B: Second`, `[USER] U2: Second check`; `2: Third` is gone.

4. Pause and approve:

   ```bash
   orrery run; echo "exit $?"; orrery approve && orrery mark --step 1B --note "host check" && orrery run; echo "exit $?"; orrery status
   ```

   Expect: the first `run` exits 3 with `Awaiting operator for step 1: user step U1: First check`; after `approve`, `mark` prints `Marked step 1B Passed`; the second `run` passes U1, skips 1B (Passed) and exits 3 at `user step U2: Second check`; `status` shows U1 and 1B `[Passed]`, U2 `[AwaitingOperator]`.

5. Reset by ID:

   ```bash
   orrery reset --step 1B && orrery status
   ```

   Expect: `Reset steps from step 1B to Pending`; 1B and U2 `[Pending]`, U1 still `[Passed]`.

Report back: pass/fail for 2–5, and the `orrery status` output from step 4.

## Phase P — Phase O follow-ups (Steps 123–124)

**Phase goal (frozen until the phase ends):** fix the two findings Phase O turned up. A checkpoint whose step lists differ in length fails with a clear error instead of panicking (BUG-0019). `profile save` warns when a profile names skills that exist only in the source project, and the README says so (BUG-0020). Done when both steps pass; no user step. Design: spec §9.21 (`ORRERY_TECHNICAL_SPECIFICATION.md:1676-1685`).

Written 2026-11-20 against `9f6bde6`. Facts checked while planning:
- `reconcile_by_id` indexes `self.step_ids[cur]` and zips the three lists (`checkpoint.rs`), so mismatched lengths panic or silently drop steps. `load_state` is at `checkpoint.rs:606`, `reconcile` at `:345`.
- `orrery reset` and `orrery mark` load the checkpoint through `load_state`, so the new error must not tell the user to run `reset`.
- `profile save` is `commands.rs:440-449`. The CLI writes stderr with `writeln!(ctx.err, ..)` mapped to `Error::Io { path: "<stderr>" }` (`commands.rs:957`). `catalog_entries` already labels a skill `project`, `global` or `project_overrides_global`.
- BUG-0004 (gate-failure counters on resume) stays pending: it needs a spec decision before code.

### STEP 123: Checkpoint List Lengths

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 123: a checkpoint whose step_ids, step_hashes and step_statuses differ in length is rejected with a Validation error by load_state and reconcile, instead of panicking

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/checkpoint.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1679-1681 (§9.21.1; binding)
  - crates/orrery-core/src/checkpoint.rs:345 (`reconcile`), `reconcile_by_id`, 606 (`load_state`), `three_step_plan`
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `reset_from`, `mark_passed` and the reconcile algorithms are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.21.1 ' $S && grep -q '^### Phase queue' README.md && ! grep -q 'fn check_lengths(' crates/orrery-core/src/checkpoint.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. checkpoint.rs: private `fn check_lengths(&self) -> Result<()>` on `WorkflowCheckpoint`, with the condition and message of §9.21.1 exactly.
2. checkpoint.rs: `CheckpointManager::load_state` calls `state.check_lengths()?` right after `toml::from_str` succeeds; `WorkflowCheckpoint::reconcile` calls `self.check_lengths()?` as its first line.
3. Test in checkpoint.rs `mod tests`, `mismatched_checkpoint_lengths_rejected`:
   - `cp = WorkflowCheckpoint::new(&three_step_plan())`; `cp.step_ids.pop()`; `cp.reconcile(&three_step_plan())` → `Error::Validation { field, message }` with `field == "checkpoint"`, `message.contains("step_ids 2, step_hashes 3, step_statuses 3")` and `message.contains("workflow_state.toml aside")`.
   - Save that `cp` with `CheckpointManager::save_state` in a `TempDir`; `load_state()` → `Error::Validation { field: "checkpoint", .. }`.
   - A legacy checkpoint (`step_ids` cleared) with one `step_hashes` entry popped → `reconcile` → `Error::Validation { field: "checkpoint", .. }`. A legacy checkpoint with matching lengths and empty `step_ids` still reconciles `Ok`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'fn check_lengths(' crates/orrery-core/src/checkpoint.rs && test "$(grep -c 'check_lengths()?' crates/orrery-core/src/checkpoint.rs)" -ge 2 && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^checkpoint::tests::mismatched_checkpoint_lengths_rejected: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 124: Profiles Warn on Project-Only Skills

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 124: orrery profile save warns on stderr when the profile names skills found only in this project, and the README says profile skills must be global or copied into the new project

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/commands.rs
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1683-1685 (§9.21.2; binding)
  - crates/orrery-cli/src/commands.rs:440-449 (`ProfileCmd::Save`), 957 (stderr write pattern), 1277 (`test_ctx`), 4465 (`profile_save_then_init_with_profile`)
  - crates/orrery-core/src/config.rs (`catalog_entries`, `CatalogKind`, `CatalogSource`)
  - README.md "Global profiles"
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `orrery-core` is not touched. `profile save` still saves and exits 0 when it warns.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.21.2 ' $S && grep -q 'fn check_lengths(' crates/orrery-core/src/checkpoint.rs && ! grep -q 'names skills found only in this project' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. commands.rs `ProfileCmd::Save`: after the `Saved profile` line, build the sorted, de-duplicated list of §9.21.2 and, when non-empty, write the warning line to `ctx.err` with `writeln!`, mapping a write error to `Error::Io { path: PathBuf::from("<stderr>"), source }` as at 957.
2. README.md "Global profiles": the one sentence of §9.21.2, after the existing MCP servers sentence.
3. Test in commands.rs `mod tests`, `profile_save_warns_on_project_only_skills`: `test_ctx()` with `ctx.config_home = Some(<TempDir>/xdg)`; `init`; write `.orrery/skills/repo-rules.md`; `RoleCmd::Skills { id: "coder", names: ["repo-rules"] }`; `ProfileCmd::Save { name: "p" }` → 0, `err` contains `warning: profile 'p' names skills found only in this project: repo-rules`, and the profile file exists. Then `err.clear()`, write `<xdg>/orrery/skills/repo-rules.md` (now `project_overrides_global`), save again → 0 and `err` does not contain `warning:`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'names skills found only in this project' crates/orrery-cli/src/commands.rs && grep -q 'profile save` warns' README.md && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::profile_save_warns_on_project_only_skills: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

---

## Phase Q — parked Lows, first phased-workflow phase (Steps 125–129)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.22 (`ORRERY_TECHNICAL_SPECIFICATION.md:1687-1708`).

- First phase run by Gemini Hydrogen (orchestrator, validator, commits) and Gemini Neon (coder) under the phased workflow. Claude reviews once at the end.
- Step 125 must land first: adding five headings breaks `acceptance_fixture_counts_plan_steps` until it does, so every later PRE_GATE checks for its change and runs the workspace tests. Steps 126–129 don't depend on each other.
- Every block meets the zero-judgment bar: literal before → after code, test bodies as code, POST_GATE greps the same literals.
- Line numbers in a block are HEAD's, before any item of that block is applied. Each item also names a unique anchor line; when an earlier item has shifted the lines, find the anchor.

### STEP 125: Step-Heading Count for Phase Q

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 125: acceptance_fixture_counts_plan_steps expects the 129 step headings this plan now has

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1690-1691 (§9.22.1; binding)
  - crates/orrery-core/src/plan.rs:525-535 (`acceptance_fixture_counts_plan_steps`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the two lines below change; every other assert in the test stays as it is.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.22.1 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 129 && grep -q 'assert_eq!(plan.steps.len(), 124);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 124);` → `        assert_eq!(plan.steps.len(), 129);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=124).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=129).collect::<Vec<_>>());`
3. No new tests. The existing test is the check.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 129);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=129).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -qE '\b124\)' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 126: README Documents the Global inference.toml

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 126: the README's global catalog tree lists inference.toml, and a bullet says what it holds and how project entries override it

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1693-1695 (§9.22.2; binding)
  - README.md:103-127 ("Project layout" tree and the `project.toml` bullet)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other README line changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.22.2 ' $S && grep -q 'assert_eq!(plan.steps.len(), 129);' crates/orrery-core/src/plan.rs && ! grep -q '^├── inference.toml ' README.md && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. README.md:110 — in the **global** tree (the first `~/.config/orrery/` block; the project tree's `├── agents/<agent_id>.toml` at README.md:118 is not touched), after the line `├── agents/<agent_id>.toml` and before `└── mcp/servers.toml`, insert:
   `├── inference.toml                # [[inference]] servers shared by every project`
2. README.md:127 — after the bullet that starts ``- `project.toml`: Workflow stages,``, insert this bullet as the next line:
   ``- `~/.config/orrery/inference.toml`: `[[inference]]` server entries shared by every project. A project's `[[inference]]` entry with the same `inference_id` overrides the global one.``

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -qE '^├── inference\.toml +# \[\[inference\]\] servers shared by every project$' README.md && grep -q '^- `~/.config/orrery/inference.toml`: `\[\[inference\]\]` server entries shared by every project\.' README.md && test "$(grep -n -A1 '^├── agents/<agent_id>.toml$' README.md | grep -c 'inference.toml')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 127: Reject Reserved Role Ids

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 127: RoleConfig::validate rejects role_id __orrery_hooks and __orrery_gate, so save_role and the role loader reject them too

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1697-1700 (§9.22.3; binding)
  - crates/orrery-core/src/config.rs:745 (`DEFAULT_ROLE_IDS`), 870-877 (`RoleConfig::validate`), 2238-2240 (`save_role`), 2731-2746 (`read_single_role`), 4783-4787 (test store setup), 5024-5038 (`role_skills_round_trip_and_validate`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `engine.rs` is not touched. `validate_config_file_id`, `save_role` and `read_single_role` are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.22.3 ' $S && grep -q 'assert_eq!(plan.steps.len(), 129);' crates/orrery-core/src/plan.rs && ! grep -q 'RESERVED_ROLE_IDS' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs:745 — after the line `const DEFAULT_ROLE_IDS: [&str; 3] = ["orchestrator", "coder", "validator"];` insert:
   const RESERVED_ROLE_IDS: [&str; 2] = ["__orrery_hooks", "__orrery_gate"];
2. config.rs `RoleConfig::validate` — directly after the block that returns `message: "role_id must not be empty".to_string(),` (ends config.rs:877, `        }`), insert:
        if RESERVED_ROLE_IDS.contains(&self.role_id.as_str()) {
            return Err(Error::Validation {
                field: "role_id".to_string(),
                message: format!("role_id '{}' is reserved for the engine", self.role_id),
            });
        }
3. Tests in config.rs `mod tests`, inserted directly before the `#[test]` line above `fn role_skills_round_trip_and_validate()`:
    #[test]
    fn role_validate_rejects_reserved_ids() {
        for id in ["__orrery_hooks", "__orrery_gate"] {
            let role = RoleConfig {
                role_id: id.to_string(),
                display_name: "Reserved".to_string(),
                kind: RoleKind::Implementer,
                rules_file: "reserved.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            };
            match role.validate() {
                Err(Error::Validation { field, message }) => {
                    assert_eq!(field, "role_id");
                    assert_eq!(message, format!("role_id '{id}' is reserved for the engine"));
                }
                other => panic!("expected reserved role_id Validation error, got {other:?}"),
            }
        }
    }

    #[test]
    fn save_and_load_reject_reserved_role_id() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("reserved-roles").unwrap();
        let role = RoleConfig {
            role_id: "__orrery_gate".to_string(),
            display_name: "Gate".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "gate.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        assert!(matches!(
            store.save_role(&role, "# Gate\n"),
            Err(Error::Validation { .. })
        ));
        let roles_dir = store.orrery_dir().join("roles");
        assert!(!roles_dir.join("__orrery_gate.toml").exists());

        std::fs::create_dir_all(&roles_dir).unwrap();
        std::fs::write(
            roles_dir.join("__orrery_gate.toml"),
            toml::to_string(&role).unwrap(),
        )
        .unwrap();
        match store.load_roles() {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "role_id");
                assert_eq!(message, "role_id '__orrery_gate' is reserved for the engine");
            }
            other => panic!("expected reserved role_id Validation error on load, got {other:?}"),
        }
    }

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q '^const RESERVED_ROLE_IDS: \[&str; 2\] = \["__orrery_hooks", "__orrery_gate"\];$' crates/orrery-core/src/config.rs && grep -q 'if RESERVED_ROLE_IDS.contains(&self.role_id.as_str()) {' crates/orrery-core/src/config.rs && grep -q "is reserved for the engine" crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(role_validate_rejects_reserved_ids|save_and_load_reject_reserved_role_id): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 128: Stage Header Resets the Slot Scroll

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 128: selecting the stage header row (slot_selected == 0) resets slot_scroll to 0, both on Up in the stage canvas and in keep_selection_visible

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1702-1704 (§9.22.4; binding)
  - crates/orrery-tui/src/app.rs:802-808 (`KeyCode::Up` arm of `handle_stage_canvas_key`), 1002-1012 (slot branch of `keep_selection_visible`), 1259 (`make_app`), 2084-2141 (`keep_selection_visible_scrolls_slots_and_stages`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The `Left`, `Right`, `Down` and `Delete` arms, and the `slot_selected > 0` branch of `keep_selection_visible`, are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.22.4 ' $S && grep -q 'assert_eq!(plan.steps.len(), 129);' crates/orrery-core/src/plan.rs && grep -q 'if self.slot_selected > 0 && self.slot_selected - 1 < self.slot_scroll {' crates/orrery-tui/src/app.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. app.rs:804-806 (`KeyCode::Up` arm) — before:
                if self.slot_selected > 0 && self.slot_selected - 1 < self.slot_scroll {
                    self.slot_scroll = self.slot_selected - 1;
                }
   after:
                if self.slot_selected == 0 {
                    self.slot_scroll = 0;
                } else if self.slot_selected - 1 < self.slot_scroll {
                    self.slot_scroll = self.slot_selected - 1;
                }
2. app.rs:1012 — the closing `        }` of `if self.slot_selected > 0 {` in `keep_selection_visible` (the line before the fn's closing `    }`) becomes:
        } else {
            self.slot_scroll = 0;
        }
3. Tests in app.rs `mod tests`, inserted directly before the `#[test]` line above `fn keep_selection_visible_scrolls_steps()`:
    #[test]
    fn keep_selection_visible_resets_slot_scroll_on_header() {
        let mut app = make_app();
        for i in 0..8 {
            app.config.assign_agent(1, format!("coder_{i}")).unwrap();
        }
        app.stage_selected = 1;
        app.slot_scroll = 5;
        app.slot_selected = 0;
        let regions = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        app.keep_selection_visible(&regions);
        assert_eq!(app.slot_scroll, 0);
    }

    #[test]
    fn stage_canvas_up_to_header_resets_slot_scroll() {
        let mut app = make_app();
        for i in 0..4 {
            app.config.assign_agent(1, format!("coder_{i}")).unwrap();
        }
        app.stage_selected = 1;
        app.slot_selected = 1;
        app.slot_scroll = 3;
        let actions = app.handle_stage_canvas_key(KeyCode::Up);
        assert!(actions.is_empty());
        assert_eq!(app.slot_selected, 0);
        assert_eq!(app.slot_scroll, 0);
    }

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'if self.slot_selected > 0 && self.slot_selected - 1 < self.slot_scroll {' crates/orrery-tui/src/app.rs && grep -q '} else if self.slot_selected - 1 < self.slot_scroll {' crates/orrery-tui/src/app.rs && test "$(grep -c 'self.slot_scroll = 0;' crates/orrery-tui/src/app.rs)" -ge 2 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^app::tests::(keep_selection_visible_resets_slot_scroll_on_header|stage_canvas_up_to_header_resets_slot_scroll): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 129: Operator Decisions Without unreachable!()

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 129: EngineController::handle sends Approve and Reject through a new private apply_operator_decision, with separate match arms, so bridge.rs non-test code has no unreachable!()

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1706-1708 (§9.22.5; binding)
  - crates/orrery-tui/src/bridge.rs:244-246 (`has_running_task`), 369 (`handle`), 431-473 (the combined `Approve | Reject` arm), 1253-1254 (`approve_reaches_operator_channel`), 1356-1363 (controller test setup), 1403-1435 (full-channel Approve/Reject tests)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Every other `handle` arm is unchanged. The moved body keeps its statements, messages and order exactly.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.22.5 ' $S && grep -q 'assert_eq!(plan.steps.len(), 129);' crates/orrery-core/src/plan.rs && grep -q 'AppAction::Approve | AppAction::Reject(_) => {' crates/orrery-tui/src/bridge.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. bridge.rs — new private method in `impl EngineController`, inserted directly before `    pub async fn handle(&mut self, action: &AppAction, app: &mut App) -> Result<()> {` (bridge.rs:369):
    fn apply_operator_decision(&mut self, decision: OperatorDecision, app: &mut App) -> Result<()> {
        <bridge.rs:439-472 moved here unchanged: from `if self.has_running_task() {` through the closing `}` of its `else` branch, de-indented by 8 spaces>
        Ok(())
    }
   The moved `return Ok(());` lines stay as they are.
2. bridge.rs:431-473 — the whole `AppAction::Approve | AppAction::Reject(_) => { ... }` arm is replaced by:
            AppAction::Approve => {
                self.apply_operator_decision(OperatorDecision::Approve, app)?;
            }
            AppAction::Reject(feedback) => {
                self.apply_operator_decision(
                    OperatorDecision::Reject {
                        feedback: feedback.clone(),
                    },
                    app,
                )?;
            }
3. Test in bridge.rs `mod tests`, inserted directly before the `#[tokio::test]` line above `async fn approve_reaches_operator_channel()`:
    #[tokio::test]
    async fn reject_reaches_operator_channel_with_feedback() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );
        let (op_tx, mut op_rx) = mpsc::channel(1);
        controller.operator_tx = Some(op_tx);
        controller.task = Some(tokio::spawn(std::future::pending::<
            std::result::Result<RunOutcome, String>,
        >()));
        app.awaiting_operator = true;
        controller
            .handle(&AppAction::Reject("needs work".into()), &mut app)
            .await
            .expect("reject while running");
        assert_eq!(
            op_rx.try_recv().expect("decision sent"),
            OperatorDecision::Reject {
                feedback: "needs work".into()
            }
        );
        assert!(!app.awaiting_operator);
        if let Some(t) = controller.task.take() {
            t.abort();
        }
    }

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && ! grep -q 'unreachable!' crates/orrery-tui/src/bridge.rs && ! grep -q 'AppAction::Approve | AppAction::Reject(_)' crates/orrery-tui/src/bridge.rs && grep -q 'fn apply_operator_decision(&mut self, decision: OperatorDecision, app: &mut App) -> Result<()> {' crates/orrery-tui/src/bridge.rs && test "$(grep -c 'self.apply_operator_decision(' crates/orrery-tui/src/bridge.rs)" -eq 2 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^bridge::tests::reject_reaches_operator_channel_with_feedback: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

---

## Phase R — native defer (Steps 130–138)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.23 (`ORRERY_TECHNICAL_SPECIFICATION.md:1710-1761`).

- Runs on the **desktop path** (Hydrogen in agy), not through Orrery: it changes the engine Orrery would run itself with.
- Step 130 must land first (nine new headings break `acceptance_fixture_counts_plan_steps` until it does). 131, 132 and 133 are independent. 134 needs all three; 135 and 136 need 134; 137 needs 134 and 136 (the TUI/CLI parity test); 138 needs 135–137. Each PRE_GATE checks exactly that.
- Line numbers are as of this plan's commit. Earlier Phase R steps shift them, so every item also names a unique anchor line: when the lines have moved, find the anchor.
- `BASE` below is the plan header's Base gate. Code steps add `cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80`, as Steps 123–129 did.

### STEP 130: Step-Heading Count for Phase R

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 130: acceptance_fixture_counts_plan_steps expects the 138 step headings this plan now has

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1713-1714 (§9.23.1; binding)
  - crates/orrery-core/src/plan.rs:525-535 (`acceptance_fixture_counts_plan_steps`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the two lines below change.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.1 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 138 && grep -q 'assert_eq!(plan.steps.len(), 129);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 129);` → `        assert_eq!(plan.steps.len(), 138);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=129).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=138).collect::<Vec<_>>());`
3. No new tests. The existing test is the check.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=138).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -qE '\b129\)' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 131: Deferred Step Status

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 131: StepStatus::Deferred and WorkflowCheckpoint.steps_deferred_this_run exist; an edited Deferred step reconciles to Pending; the TUI shows [»] and clears awaiting on a Deferred status

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/checkpoint.rs
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1716-1721 (§9.23.2; binding)
  - crates/orrery-core/src/checkpoint.rs:229-235 (`StepStatus`), 277-300 (`WorkflowCheckpoint`), 312-350 (`new`), 379-448 (`reconcile_positional`), 450-535 (`reconcile_by_id`), 539-600 (`mark_passed`, `reset_from`), 1101-1107 (`three_step_plan`), 1269 (`reconcile_unchanged`)
  - crates/orrery-tui/src/app.rs:273-293 (`StepStatusChanged` arm), 1687 (`approve_visible_whenever_awaiting`)
  - crates/orrery-tui/src/widgets.rs:262-285 (`step_status_badge`, `step_status_style`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `mark_passed`, `reset_from` and the engine are unchanged (they already handle any status). An edited `Passed` step still errors in both reconcile paths.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.2 ' $S && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && ! grep -q 'StepStatus::Deferred' crates/orrery-core/src/checkpoint.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. checkpoint.rs:234 `pub enum StepStatus` — after the line `    Failed,` insert `    Deferred,` (the enum becomes Pending, InProgress, Passed, AwaitingOperator, Failed, Deferred).
2. checkpoint.rs:289 — after `    pub steps_passed_this_run: usize,` insert:
    #[serde(default)]
    pub steps_deferred_this_run: usize,
3. checkpoint.rs:336 `WorkflowCheckpoint::new` — after `            steps_passed_this_run: 0,` insert `            steps_deferred_this_run: 0,`
4. checkpoint.rs:400 `reconcile_positional` — directly after `                changed_steps.push(i);` (the one inside `if self.step_hashes[i] != plan.steps[i].sha256_hex {`) insert:
                if status == StepStatus::Deferred {
                    self.step_statuses[i] = StepStatus::Pending;
                }
5. checkpoint.rs:501 `reconcile_by_id` — `                new_statuses.push(status);` (the line right after the `if old_hash != step.sha256_hex { ... }` block) becomes:
                if old_hash != step.sha256_hex && status == StepStatus::Deferred {
                    new_statuses.push(StepStatus::Pending);
                } else {
                    new_statuses.push(status);
                }
6. app.rs:290 `EngineEvent::StepStatusChanged` match — between the `StepStatus::Passed => { ... }` arm and `StepStatus::Pending => {}` insert:
                    StepStatus::Deferred => {
                        self.awaiting_operator = false;
                    }
7. widgets.rs:268 `step_status_badge` — after `        StepStatus::Failed => "[!]",` insert `        StepStatus::Deferred => "[»]",`
8. widgets.rs:274 `step_status_style` — `        StepStatus::Pending => muted().bg(bg),` → `        StepStatus::Pending | StepStatus::Deferred => muted().bg(bg),`
9. Tests in checkpoint.rs `mod tests`, inserted directly before the `#[test]` line above `fn reconcile_unchanged()`:
    #[test]
    fn deferred_step_round_trips_and_old_checkpoints_default_counter() {
        let plan = three_step_plan();
        let mut cp = WorkflowCheckpoint::new(&plan);
        assert_eq!(cp.steps_deferred_this_run, 0);
        cp.step_statuses[1] = StepStatus::Deferred;
        cp.steps_deferred_this_run = 1;
        let text = toml::to_string(&cp).unwrap();
        let back: WorkflowCheckpoint = toml::from_str(&text).unwrap();
        assert_eq!(back.step_statuses[1], StepStatus::Deferred);
        assert_eq!(back.steps_deferred_this_run, 1);
        let without_counter: String = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("steps_deferred_this_run"))
            .collect::<Vec<_>>()
            .join("\n");
        let old: WorkflowCheckpoint = toml::from_str(&without_counter).unwrap();
        assert_eq!(old.steps_deferred_this_run, 0);
    }

    #[test]
    fn edited_deferred_step_becomes_pending() {
        let plan = three_step_plan();
        let edited = ImplementationPlan::parse(
            "## Step 1: alpha\nbody one\n## Step 2: beta\nedited body two\n## Step 3: gamma\nbody three\n",
            "## Step ",
        )
        .unwrap();

        let mut by_id = WorkflowCheckpoint::new(&plan);
        by_id.step_statuses[1] = StepStatus::Deferred;
        by_id.step_statuses[2] = StepStatus::Deferred;
        by_id.reconcile(&edited).unwrap();
        assert_eq!(
            by_id.step_statuses,
            vec![StepStatus::Pending, StepStatus::Pending, StepStatus::Deferred]
        );

        let mut legacy = WorkflowCheckpoint::new(&plan);
        legacy.step_ids.clear();
        legacy.step_statuses[1] = StepStatus::Deferred;
        legacy.step_statuses[2] = StepStatus::Deferred;
        legacy.reconcile(&edited).unwrap();
        assert_eq!(
            legacy.step_statuses,
            vec![StepStatus::Pending, StepStatus::Pending, StepStatus::Deferred]
        );
    }

    #[test]
    fn deferred_step_resets_and_marks_passed() {
        let plan = three_step_plan();
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[1] = StepStatus::Deferred;
        cp.reset_from(2).unwrap();
        assert_eq!(cp.step_statuses[1], StepStatus::Pending);
        cp.step_statuses[2] = StepStatus::Deferred;
        cp.mark_passed(2, "validated on the host").unwrap();
        assert_eq!(cp.step_statuses[2], StepStatus::Passed);
    }
10. Test in app.rs `mod tests`, inserted directly before the `#[test]` line above `fn approve_visible_whenever_awaiting()`:
    #[test]
    fn deferred_status_change_clears_awaiting() {
        let mut app = make_app();
        app.awaiting_operator = true;
        app.apply_engine_event(&EngineEvent::StepStatusChanged {
            step_number: 1,
            status: StepStatus::Deferred,
        });
        assert!(!app.awaiting_operator);
    }

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -qE '^    Deferred,$' crates/orrery-core/src/checkpoint.rs && grep -q 'pub steps_deferred_this_run: usize,' crates/orrery-core/src/checkpoint.rs && grep -q 'if old_hash != step.sha256_hex && status == StepStatus::Deferred {' crates/orrery-core/src/checkpoint.rs && grep -q 'StepStatus::Deferred => "\[»\]",' crates/orrery-tui/src/widgets.rs && grep -q 'StepStatus::Pending | StepStatus::Deferred => muted().bg(bg),' crates/orrery-tui/src/widgets.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^checkpoint::tests::(deferred_step_round_trips_and_old_checkpoints_default_counter|edited_deferred_step_becomes_pending|deferred_step_resets_and_marks_passed): test$')" -eq 3 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^app::tests::deferred_status_change_clears_awaiting: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 132: Defer Hook Event, Retries Policy and Defer Limit

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 132: hooks.on_step_defer (HookEvent::StepDefer), ProjectConfig.on_retries_exhausted (RetriesExhausted) and limits.max_deferred_steps exist, are settable, round-trip through TOML and profiles, and the hook role allows the defer tool

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
  - crates/orrery-core/src/engine.rs
  - crates/orrery-cli/src/args.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1723-1726 (§9.23.3; binding)
  - crates/orrery-core/src/config.rs:46-52 (`HookEvent`), 80-142 (`HooksConfig`), 157-179 (`RuntimeLimits`), 226-261 (`ProjectConfig`, `SETTABLE_KEYS`), 264-295 (`default_template`), 651-712 (`set_field`), 718-805 (`ProjectProfile`), 5095 (`role_skills_round_trip_and_validate`), 5218-5222 (`set_field_known_keys`)
  - crates/orrery-core/src/engine.rs:250-268 (`hook_event_name`, `build_hook_role`), 1393-1398 (hook field names), 2084-2089 (hook server list)
  - crates/orrery-cli/src/args.rs:419-436 (`HookEventArg`), 975-986 (enum conversion asserts)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `HookFailure` and `HookOutcome` are unchanged here (Step 135 adds Defer to both). No engine behavior changes: the new hook is never run until Step 134.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.3 ' $S && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && ! grep -q 'StepDefer' crates/orrery-core/src/config.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs:51 `pub enum HookEvent` — after `    Halt,` (inside `HookEvent`, not `HookFailure`) insert `    StepDefer,`
2. config.rs:90 `HooksConfig` — after `    pub on_halt: Option<HookConfig>,` insert:
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_step_defer: Option<HookConfig>,
3. config.rs:98 `HooksConfig::is_empty` — `            && self.on_halt.is_none()` → two lines:
            && self.on_halt.is_none()
            && self.on_step_defer.is_none()
4. config.rs `HooksConfig::get` / `set` / `clear` — add one arm after each `HookEvent::Halt => ...` arm:
   get: `            HookEvent::StepDefer => self.on_step_defer.as_ref(),`
   set: `            HookEvent::StepDefer => self.on_step_defer = Some(hook),`
   clear: `            HookEvent::StepDefer => self.on_step_defer = None,`
5. config.rs:138-140 `HooksConfig::validate` — after the block `if let Some(hook) = &self.on_halt { hook.validate("hooks.on_halt.tool")?; }` insert:
        if let Some(hook) = &self.on_step_defer {
            hook.validate("hooks.on_step_defer.tool")?;
        }
6. config.rs — directly before the `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]` line above `pub struct ProjectConfig {`, insert:
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetriesExhausted {
    #[default]
    AwaitOperator,
    Defer,
}

fn is_default_retries_exhausted(value: &RetriesExhausted) -> bool {
    *value == RetriesExhausted::AwaitOperator
}

7. config.rs:237 `ProjectConfig` — after `    pub validation_mode: ValidationMode,` (the `ProjectConfig` field, not the `ProjectProfile` `Option`) insert:
    #[serde(default, skip_serializing_if = "is_default_retries_exhausted")]
    pub on_retries_exhausted: RetriesExhausted,
8. config.rs:274 `ProjectConfig::default_template` — after `            validation_mode: ValidationMode::Auto,` insert `            on_retries_exhausted: RetriesExhausted::AwaitOperator,`
9. config.rs `RuntimeLimits` — after `    pub live_stream_max_files: usize,` insert `    pub max_deferred_steps: usize,`; in `impl Default for RuntimeLimits`, after `            live_stream_max_files: 3,` insert `            max_deferred_steps: 0,`. No validation (0 means no limit).
10. config.rs:251 — `pub const SETTABLE_KEYS: [&str; 9] = [` → `pub const SETTABLE_KEYS: [&str; 11] = [`; after `    "max_concurrent_agents",` insert `    "on_retries_exhausted",`; after `    "limits.live_stream_max_files",` insert `    "limits.max_deferred_steps",`
11. config.rs `set_field` — after the `"max_concurrent_agents" => { ... }` arm insert:
            "on_retries_exhausted" => {
                self.on_retries_exhausted = match value {
                    "await-operator" | "AwaitOperator" => RetriesExhausted::AwaitOperator,
                    "defer" | "Defer" => RetriesExhausted::Defer,
                    _ => {
                        return Err(Error::Validation {
                            field: "on_retries_exhausted".to_string(),
                            message: format!("expected await-operator or defer, got '{value}'"),
                        });
                    }
                };
            }
   and after the `"limits.live_stream_max_files" => { ... }` arm insert:
            "limits.max_deferred_steps" => {
                self.limits.max_deferred_steps =
                    value.parse::<usize>().map_err(|_| bad_int(key))?;
            }
12. config.rs `ProjectProfile` — after `    pub validation_mode: Option<ValidationMode>,` insert:
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_retries_exhausted: Option<RetriesExhausted>,
   `ProjectProfile::from_project`: after `            validation_mode: Some(cfg.validation_mode),` insert `            on_retries_exhausted: Some(cfg.on_retries_exhausted),`
   `ProjectProfile::apply`: after the block `if let Some(v) = self.validation_mode { cfg.validation_mode = v; }` insert:
        if let Some(v) = self.on_retries_exhausted {
            cfg.on_retries_exhausted = v;
        }
13. engine.rs:254 `hook_event_name` — after `        HookEvent::Halt => "halt",` insert `        HookEvent::StepDefer => "step_defer",`
14. engine.rs:1397 `run_hook` field names — after `            HookEvent::Halt => "hooks.on_halt.tool",` insert `            HookEvent::StepDefer => "hooks.on_step_defer.tool",`
15. engine.rs:263 `build_hook_role` — after `        &hooks.on_halt,` insert `        &hooks.on_step_defer,`. engine.rs:2088 (hook server list) — after `        &project.hooks.on_halt,` insert `        &project.hooks.on_step_defer,`
16. args.rs:424 `pub enum HookEventArg` — after `    Halt,` insert `    Defer,`; in `impl From<HookEventArg> for HookEvent`, after `            HookEventArg::Halt => Self::Halt,` insert `            HookEventArg::Defer => Self::StepDefer,`
17. Tests:
   - config.rs `set_field_known_keys`: `        assert_eq!(SETTABLE_KEYS.len(), 9);` → `        assert_eq!(SETTABLE_KEYS.len(), 11);`
   - args.rs: after `        assert_eq!(HookEvent::from(HookEventArg::Halt), HookEvent::Halt);` insert `        assert_eq!(HookEvent::from(HookEventArg::Defer), HookEvent::StepDefer);`
   - config.rs `mod tests`, inserted directly before the `#[test]` line above `fn role_skills_round_trip_and_validate()`:
    #[test]
    fn defer_hook_policy_and_limit_round_trip() {
        let mut cfg = ProjectConfig::default_template("t");
        assert_eq!(cfg.on_retries_exhausted, RetriesExhausted::AwaitOperator);
        assert_eq!(cfg.limits.max_deferred_steps, 0);
        assert!(!toml::to_string(&cfg).unwrap().contains("on_retries_exhausted"));

        cfg.set_field("on_retries_exhausted", "defer").unwrap();
        cfg.set_field("limits.max_deferred_steps", "2").unwrap();
        cfg.hooks.set(
            HookEvent::StepDefer,
            HookConfig {
                tool: "phased:step_defer".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            },
        );
        let text = toml::to_string(&cfg).unwrap();
        let back: ProjectConfig = toml::from_str(&text).unwrap();
        assert_eq!(back.on_retries_exhausted, RetriesExhausted::Defer);
        assert_eq!(back.limits.max_deferred_steps, 2);
        assert_eq!(
            back.hooks.get(HookEvent::StepDefer).map(|h| h.tool.as_str()),
            Some("phased:step_defer")
        );
        assert!(back.hooks.validate().is_ok());

        assert!(matches!(
            cfg.set_field("on_retries_exhausted", "skip"),
            Err(Error::Validation { .. })
        ));
        let profile = ProjectProfile::from_project(&cfg, &[]);
        assert_eq!(profile.on_retries_exhausted, Some(RetriesExhausted::Defer));
        let mut fresh = ProjectConfig::default_template("u");
        profile.apply(&mut fresh);
        assert_eq!(fresh.on_retries_exhausted, RetriesExhausted::Defer);
    }

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -qE '^    StepDefer,$' crates/orrery-core/src/config.rs && grep -q 'pub on_step_defer: Option<HookConfig>,' crates/orrery-core/src/config.rs && grep -q 'pub enum RetriesExhausted {' crates/orrery-core/src/config.rs && grep -q 'pub on_retries_exhausted: RetriesExhausted,' crates/orrery-core/src/config.rs && grep -q 'pub max_deferred_steps: usize,' crates/orrery-core/src/config.rs && grep -q '"limits.max_deferred_steps",' crates/orrery-core/src/config.rs && grep -q 'HookEvent::StepDefer => "step_defer",' crates/orrery-core/src/engine.rs && grep -q '&hooks.on_step_defer,' crates/orrery-core/src/engine.rs && grep -q '&project.hooks.on_step_defer,' crates/orrery-core/src/engine.rs && grep -q 'HookEventArg::Defer => Self::StepDefer,' crates/orrery-cli/src/args.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::defer_hook_policy_and_limit_round_trip: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 133: Deferred and DeferLimitReached Run Outcomes

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 133: RunOutcome gains Deferred and DeferLimitReached; the CLI maps them to exit codes 4 and 3 with one-line messages, and the TUI shows them as idle with a status message

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
  - crates/orrery-cli/src/commands.rs
  - crates/orrery-tui/src/app.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1728-1732 (§9.23.4; binding)
  - crates/orrery-core/src/engine.rs:78-84 (`RunOutcome`)
  - crates/orrery-cli/src/commands.rs:991-1012 (run outcome → exit code)
  - crates/orrery-tui/src/app.rs:310-328 (`EngineEvent::RunFinished` arm), 1687 (`approve_visible_whenever_awaiting`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The engine never returns the new outcomes yet (Steps 134–135 do). Existing outcomes' exit codes and messages are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.4 ' $S && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && ! grep -q 'DeferLimitReached' crates/orrery-core/src/engine.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. engine.rs:83 `pub enum RunOutcome` — after `    Interrupted,` insert:
    Deferred { step_number: usize, reason: String },
    DeferLimitReached { deferred: usize, limit: usize },
2. commands.rs:1011 — after `        RunOutcome::Interrupted => Ok(130),` insert:
        RunOutcome::Deferred {
            step_number,
            reason,
        } => {
            write_stdout_line(
                ctx,
                &format!("Step {step_number} deferred: {}", engine.redact(&reason)),
            )?;
            Ok(4)
        }
        RunOutcome::DeferLimitReached { deferred, limit } => {
            write_stdout_line(
                ctx,
                &format!("Stopped: {deferred} steps deferred (limit {limit})."),
            )?;
            Ok(3)
        }
3. app.rs:324 `EngineEvent::RunFinished(outcome) => match outcome {` — after the `RunOutcome::Interrupted => { ... }` arm insert:
                RunOutcome::Deferred {
                    step_number,
                    reason,
                } => {
                    self.status = RunStatus::Idle;
                    self.awaiting_operator = false;
                    self.status_message = Some(format!("Step {step_number} deferred: {reason}"));
                }
                RunOutcome::DeferLimitReached { deferred, limit } => {
                    self.status = RunStatus::Idle;
                    self.awaiting_operator = false;
                    self.status_message =
                        Some(format!("Stopped: {deferred} steps deferred (limit {limit})."));
                }
4. Test in app.rs `mod tests`, inserted directly before the `#[test]` line above `fn approve_visible_whenever_awaiting()`:
    #[test]
    fn run_finished_deferred_sets_message() {
        let mut app = make_app();
        app.awaiting_operator = true;
        app.apply_engine_event(&EngineEvent::RunFinished(RunOutcome::Deferred {
            step_number: 2,
            reason: "park it".to_string(),
        }));
        assert_eq!(app.status, RunStatus::Idle);
        assert!(!app.awaiting_operator);
        assert_eq!(
            app.status_message.as_deref(),
            Some("Step 2 deferred: park it")
        );

        app.apply_engine_event(&EngineEvent::RunFinished(RunOutcome::DeferLimitReached {
            deferred: 3,
            limit: 2,
        }));
        assert_eq!(
            app.status_message.as_deref(),
            Some("Stopped: 3 steps deferred (limit 2).")
        );
    }
   (The CLI arms are exercised end to end in Step 136.)

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'Deferred { step_number: usize, reason: String },' crates/orrery-core/src/engine.rs && grep -q 'DeferLimitReached { deferred: usize, limit: usize },' crates/orrery-core/src/engine.rs && grep -q '"Step {step_number} deferred: {}"' crates/orrery-cli/src/commands.rs && grep -q 'Ok(4)' crates/orrery-cli/src/commands.rs && grep -q 'Stopped: {deferred} steps deferred (limit {limit}).' crates/orrery-tui/src/app.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^app::tests::run_finished_deferred_sets_message: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 134: The Defer Decision and defer_step

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 134: OperatorDecision::Defer { reason } sets the awaiting step aside through a new defer_step: it runs on_step_defer with orrery.defer_reason, marks the step Deferred and returns RunOutcome::Deferred, or awaits the operator if that hook halts

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/checkpoint.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1734-1741 (§9.23.5; binding)
  - crates/orrery-core/src/checkpoint.rs:248-252 (`OperatorDecision`)
  - crates/orrery-core/src/engine.rs:231-241 (`AwaitResolution`, `HookOutcome`), 310-320 (`race_cancel!`), 360-368 (`run`), 449-576 (step loop: AwaitingOperator resume, InProgress restart, fresh start), 1118-1176 (`run_user_step` decision), 1177-1230 (`enter_awaiting_operator`), 1232-1304 (`apply_operator_decision`), 1379-1481 (`run_hook`), 5853-5945 (`step_pass_hook_halt_approve_reruns_hook_only`: the test pattern)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No change to the Approve and Reject behavior in any context. No Loop-mode continuation or policies (Step 135). `enter_awaiting_operator` keeps its signature.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.5 ' $S && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && grep -qE '^    Deferred,$' crates/orrery-core/src/checkpoint.rs && grep -q 'HookEvent::StepDefer => "step_defer",' crates/orrery-core/src/engine.rs && grep -q 'DeferLimitReached { deferred: usize, limit: usize },' crates/orrery-core/src/engine.rs && ! grep -q 'fn defer_step(' crates/orrery-core/src/engine.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. checkpoint.rs:251 `pub enum OperatorDecision` — after `    Reject { feedback: String },` insert `    Defer { reason: String },`
2. engine.rs:235 — directly after the closing `}` of `enum AwaitResolution { PassStep, ContinueOrchestrator, HaltRun(RunOutcome) }` insert a blank line and:
enum Applied {
    Resolved(AwaitResolution),
    Defer(String),
}
3. engine.rs:1232-1304 `apply_operator_decision`:
   a. Its return type `) -> Result<AwaitResolution> {` (the one closing `apply_operator_decision`'s parameter list, after `decision: OperatorDecision,`) → `) -> Result<Applied> {`.
   b. Directly after `        match (context, decision) {` insert the first arm:
            (_, OperatorDecision::Defer { reason }) => Ok(Applied::Defer(reason)),
   c. Rule: every other `Ok(AwaitResolution::<X>)` in this function becomes `Ok(Applied::Resolved(AwaitResolution::<X>))`. There are exactly 5: `PassStep`, `HaltRun(outcome)`, and `ContinueOrchestrator` three times. Nothing else in the function changes.
4. engine.rs:1379-1384 — `run_hook` becomes a wrapper and the body moves to `run_hook_with`. Replace the signature block
    async fn run_hook(
        &self,
        state: &mut WorkflowCheckpoint,
        step: &PlanStep,
        event: HookEvent,
    ) -> Result<HookOutcome> {
   with
    async fn run_hook(
        &self,
        state: &mut WorkflowCheckpoint,
        step: &PlanStep,
        event: HookEvent,
    ) -> Result<HookOutcome> {
        self.run_hook_with(state, step, event, serde_json::Map::new())
            .await
    }

    async fn run_hook_with(
        &self,
        state: &mut WorkflowCheckpoint,
        step: &PlanStep,
        event: HookEvent,
        extra: serde_json::Map<String, serde_json::Value>,
    ) -> Result<HookOutcome> {
   and in the (now `run_hook_with`) body, directly after the `if let Some(item) = &step.item_id && let Some(obj) = orrery.as_object_mut() { obj.insert("item_id"...); }` block, insert:
        if let Some(obj) = orrery.as_object_mut() {
            obj.extend(extra);
        }
5. engine.rs — new private method, inserted directly before `    fn apply_operator_decision(`:
    async fn defer_step(
        &self,
        state: &mut WorkflowCheckpoint,
        step_state: &mut StepRunState,
        reason: String,
    ) -> Result<RunOutcome> {
        let step = &self.ctx.plan.steps[step_state.step_idx];
        if step.kind == StepKind::Agent {
            let mut extra = serde_json::Map::new();
            extra.insert("defer_reason".to_string(), serde_json::json!(reason));
            if let HookOutcome::Halt(hook_reason) = self
                .run_hook_with(state, step, HookEvent::StepDefer, extra)
                .await?
            {
                state.phase = EnginePhase::AwaitingOperator;
                state.step_statuses[step_state.step_idx] = StepStatus::AwaitingOperator;
                state.active_stage_index = None;
                state.awaiting_reason = Some(hook_reason.clone());
                self.ctx.checkpoints.save_state(state)?;
                self.emit_event(EngineEvent::StepStatusChanged {
                    step_number: step_state.step_number,
                    status: StepStatus::AwaitingOperator,
                });
                self.emit_event(EngineEvent::AwaitingOperator {
                    step_number: step_state.step_number,
                    reason: hook_reason.clone(),
                });
                let outcome = RunOutcome::AwaitingOperator {
                    step_number: step_state.step_number,
                    reason: hook_reason,
                };
                self.emit_event(EngineEvent::RunFinished(outcome.clone()));
                return Ok(outcome);
            }
        }

        state.step_statuses[step_state.step_idx] = StepStatus::Deferred;
        state.steps_deferred_this_run += 1;
        state.phase = EnginePhase::Idle;
        state.active_stage_index = None;
        state.awaiting_reason = None;
        state.operator_decision = None;
        state.retry_count = 0;
        state.round = 0;
        self.ctx.checkpoints.save_state(state)?;
        self.emit_event(EngineEvent::StepStatusChanged {
            step_number: step_state.step_number,
            status: StepStatus::Deferred,
        });
        self.ctx.stream.emit(StreamEvent {
            timestamp: Timestamp::now(),
            step_number: Some(step_state.step_number),
            stage_index: None,
            agent_id: None,
            kind: StreamEventKind::SystemNotice,
            text: format!("STEP {} deferred: {reason}", step.id),
        })?;
        Ok(RunOutcome::Deferred {
            step_number: step_state.step_number,
            reason,
        })
    }
6. The five `apply_operator_decision` callers (literal replacements):
   a. engine.rs:472-476 (AwaitingOperator resume) — the arm
                    Some(decision) => {
                        self.apply_operator_decision(&mut state, &mut resumed, context, decision)?
                    }
      becomes
                    Some(decision) => {
                        match self.apply_operator_decision(&mut state, &mut resumed, context, decision)? {
                            Applied::Resolved(resolution) => resolution,
                            Applied::Defer(reason) => {
                                return race_cancel!(
                                    self,
                                    cancel,
                                    state,
                                    step_idx,
                                    step,
                                    self.defer_step(&mut state, &mut resumed, reason)
                                );
                            }
                        }
                    }
   b. engine.rs:539-546 (InProgress restart) — the block
                if let Some(decision) = state.operator_decision.take() {
                    let _ = self.apply_operator_decision(
                        &mut state,
                        &mut resumed,
                        AwaitingContext::HaltOrEscalation,
                        decision,
                    )?;
                }
      becomes
                if let Some(decision) = state.operator_decision.take()
                    && let Applied::Defer(reason) = self.apply_operator_decision(
                        &mut state,
                        &mut resumed,
                        AwaitingContext::HaltOrEscalation,
                        decision,
                    )?
                {
                    return race_cancel!(
                        self,
                        cancel,
                        state,
                        step_idx,
                        step,
                        self.defer_step(&mut state, &mut resumed, reason)
                    );
                }
   c. engine.rs:568-575 (fresh start) — the same replacement as 6b with `fresh` in place of `resumed` (both in the `apply_operator_decision` call and the `defer_step` call).
   d. engine.rs:1139-1147 (`run_user_step`) — the expression
            self.apply_operator_decision(
                state,
                &mut step_state,
                AwaitingContext::UserStep,
                decision,
            )?
      becomes
            match self.apply_operator_decision(
                state,
                &mut step_state,
                AwaitingContext::UserStep,
                decision,
            )? {
                Applied::Resolved(resolution) => resolution,
                Applied::Defer(reason) => {
                    return Ok(Some(self.defer_step(state, &mut step_state, reason).await?));
                }
            }
   e. engine.rs:1229 (`enter_awaiting_operator`, last line) — `        self.apply_operator_decision(state, step_state, context, decision)` becomes
        match self.apply_operator_decision(state, step_state, context, decision)? {
            Applied::Resolved(resolution) => Ok(resolution),
            Applied::Defer(reason) => Ok(AwaitResolution::HaltRun(
                self.defer_step(state, step_state, reason).await?,
            )),
        }
7. engine.rs:361 `run` — directly after `        let result = self.run_steps(opts, cancel).await;` insert:
        if let Ok(outcome @ RunOutcome::Deferred { .. }) = &result {
            self.emit_event(EngineEvent::RunFinished(outcome.clone()));
        }
8. Tests in engine.rs `mod tests`, inserted directly before the `#[tokio::test]` line above `async fn step_pass_hook_halt_approve_reruns_hook_only()`. Both start with the same Run 1 as that test (on_step_pass `git:commit` failing with `isError: true`, `script_passing_step(&mock1, "orch", "imp", "val")`, `wait_for_operator: false` → `AwaitingOperator { step_number: 1, .. }`), then store `OperatorDecision::Defer { reason: "park it".to_string() }` in the checkpoint exactly as that test stores `Approve`, and run again with a fresh `test_context` and `attach_mock_driver` and no scripts:
   - `defer_decision_defers_step_and_runs_defer_hook`: Run 2 sets `ctx2.project.hooks.on_step_defer = Some(HookConfig { tool: "git:park".to_string(), on_failure: HookFailure::Halt, args: Default::default() })` and registers `MockMcpTransport::new("git").with_tool("park", serde_json::json!({ "content": [{ "type": "text", "text": "parked" }] }))` as `transport2`. Asserts:
        assert_eq!(
            outcome2,
            RunOutcome::Deferred {
                step_number: 1,
                reason: "park it".to_string(),
            }
        );
        assert!(mock2.invocations().is_empty());
        let calls = transport2.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "park");
        assert_eq!(calls[0].1["orrery"]["defer_reason"], "park it");
        assert_eq!(calls[0].1["orrery"]["event"], "step_defer");
        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.step_statuses[0], StepStatus::Deferred);
        assert_eq!(final_state.steps_deferred_this_run, 1);
        assert!(final_state.operator_decision.is_none());
        assert!(final_state.awaiting_reason.is_none());
   - `defer_hook_halt_awaits_operator`: the same, but the `park` tool returns `serde_json::json!({ "isError": true, "content": [{ "type": "text", "text": "restore failed" }] })`. Asserts:
        assert_eq!(
            outcome2,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "hook step_defer failed".to_string(),
            }
        );
        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(final_state.steps_deferred_this_run, 0);
        assert_eq!(
            final_state.awaiting_reason.as_deref(),
            Some("hook step_defer failed")
        );

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'Defer { reason: String },' crates/orrery-core/src/checkpoint.rs && grep -q 'async fn defer_step(' crates/orrery-core/src/engine.rs && grep -q 'async fn run_hook_with(' crates/orrery-core/src/engine.rs && grep -q 'obj.extend(extra);' crates/orrery-core/src/engine.rs && grep -q '(_, OperatorDecision::Defer { reason }) => Ok(Applied::Defer(reason)),' crates/orrery-core/src/engine.rs && test "$(grep -c 'Ok(Applied::Resolved(AwaitResolution::' crates/orrery-core/src/engine.rs)" -eq 5 && test "$(grep -c 'Applied::Defer(reason)' crates/orrery-core/src/engine.rs)" -ge 6 && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(defer_decision_defers_step_and_runs_defer_hook|defer_hook_halt_awaits_operator): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 135: Defer Without an Operator, Loop Continuation and the Limit

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 135: on_retries_exhausted = Defer and a start hook with on_failure = Defer defer the step; Loop mode keeps running after a deferral and stops with DeferLimitReached past limits.max_deferred_steps

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
  - crates/orrery-core/src/engine.rs
  - crates/orrery-cli/src/args.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1743-1749 (§9.23.6; binding)
  - crates/orrery-core/src/config.rs:54-59 (`HookFailure`), 128-142 (`HooksConfig::validate`)
  - crates/orrery-core/src/engine.rs:14-18 (`use crate::config`), 237-241 (`HookOutcome`), 360-430 (`run`, `run_steps` start), 576-601 (start hook), 716-741 (retries exhausted), 1462-1480 (`run_hook_with` failure match), 3300-3344 (`retries_exhausted_awaits_operator`)
  - crates/orrery-cli/src/args.rs:438-452 (`HookFailureArg`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Run mode behavior is unchanged apart from the new policies. Escalations and protocol violations still await the operator. Pass, retry, halt and defer hook calls (`if let HookOutcome::Halt`) are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.6 ' $S && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && grep -q 'async fn defer_step(' crates/orrery-core/src/engine.rs && grep -q 'pub enum RetriesExhausted {' crates/orrery-core/src/config.rs && ! grep -q 'HookOutcome::Defer' crates/orrery-core/src/engine.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. config.rs:58 `pub enum HookFailure` — after `    Warn,` insert `    Defer,`
2. config.rs `HooksConfig::validate` — directly before its final `        Ok(())`, insert:
        for (field, hook) in [
            ("hooks.on_step_pass.on_failure", &self.on_step_pass),
            ("hooks.on_step_retry.on_failure", &self.on_step_retry),
            ("hooks.on_halt.on_failure", &self.on_halt),
            ("hooks.on_step_defer.on_failure", &self.on_step_defer),
        ] {
            if let Some(hook) = hook
                && hook.on_failure == HookFailure::Defer
            {
                return Err(Error::Validation {
                    field: field.to_string(),
                    message: "Defer is only valid for on_step_start".to_string(),
                });
            }
        }
3. args.rs:442 `pub enum HookFailureArg` — after `    Warn,` insert `    Defer,`; in `impl From<HookFailureArg> for HookFailure`, after `            HookFailureArg::Warn => Self::Warn,` insert `            HookFailureArg::Defer => Self::Defer,`
4. engine.rs:15-16 `use crate::config::{ ... }` — add `RetriesExhausted` to the list (rustfmt orders it).
5. engine.rs:240 `enum HookOutcome` — after `    Halt(String),` insert `    Defer(String),`
6. engine.rs `run_hook_with`, the `match hook_cfg.on_failure {` — after the `HookFailure::Warn => { ... }` arm insert:
            HookFailure::Defer => Ok(HookOutcome::Defer(if output.is_empty() {
                format!("hook {event_str} failed")
            } else {
                format!("hook {event_str} failed: {output}")
            })),
7. engine.rs:576-601 (start hook) — replace the whole `if let HookOutcome::Halt(reason) = race_cancel!( ... self.run_hook(&mut state, step, HookEvent::StepStart) )? { match race_cancel!( ... enter_awaiting_operator ... )? { ... } }` statement with:
                match race_cancel!(
                    self,
                    cancel,
                    state,
                    step_idx,
                    step,
                    self.run_hook(&mut state, step, HookEvent::StepStart)
                )? {
                    HookOutcome::Halt(reason) => {
                        match race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.enter_awaiting_operator(
                                &mut state,
                                &mut fresh,
                                reason,
                                AwaitingContext::HaltOrEscalation,
                                opts.wait_for_operator,
                            )
                        )? {
                            AwaitResolution::ContinueOrchestrator | AwaitResolution::PassStep => {}
                            AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                        }
                    }
                    HookOutcome::Defer(reason) => {
                        return race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.defer_step(&mut state, &mut fresh, reason)
                        );
                    }
                    HookOutcome::Skipped | HookOutcome::Completed => {}
                }
8. engine.rs:718-722 (retries exhausted) — directly after the statement `let reason = format!("max step retries ({}) exhausted", self.ctx.project.max_step_retries);` and before its `match race_cancel!(`, insert:
                                if self.ctx.project.on_retries_exhausted == RetriesExhausted::Defer {
                                    return race_cancel!(
                                        self,
                                        cancel,
                                        state,
                                        step_idx,
                                        step,
                                        self.defer_step(&mut state, &mut step_state, reason)
                                    );
                                }
9. engine.rs:360-368 — replace the whole `pub async fn run(...)` (including the Step 134 `RunFinished` lines) with:
    pub async fn run(&self, opts: RunOptions, cancel: CancellationToken) -> Result<RunOutcome> {
        let result = self.run_with_deferrals(opts, cancel).await;
        if let Ok(
            outcome @ (RunOutcome::Deferred { .. } | RunOutcome::DeferLimitReached { .. }),
        ) = &result
        {
            self.emit_event(EngineEvent::RunFinished(outcome.clone()));
        }
        if let Err(err) = self.ctx.resources.shutdown().await {
            self.ctx.stream.emit(StreamEvent::notice(format!(
                "inference shutdown failed: {err}"
            )))?;
        }
        result
    }

    async fn run_with_deferrals(
        &self,
        opts: RunOptions,
        cancel: CancellationToken,
    ) -> Result<RunOutcome> {
        let mode = opts.mode.unwrap_or(self.ctx.project.execution_mode);
        let limit = self.ctx.project.limits.max_deferred_steps;
        let mut opts = opts;
        let mut first_pass = true;
        loop {
            let outcome = self
                .run_steps(opts.clone(), cancel.clone(), first_pass)
                .await?;
            if !matches!(outcome, RunOutcome::Deferred { .. }) || mode != ExecutionMode::Loop {
                return Ok(outcome);
            }
            let deferred = self
                .ctx
                .checkpoints
                .load_state()?
                .map_or(0, |s| s.steps_deferred_this_run);
            if limit > 0 && deferred > limit {
                return Ok(RunOutcome::DeferLimitReached { deferred, limit });
            }
            opts.start_step = None;
            first_pass = false;
        }
    }
10. engine.rs:370 — `    async fn run_steps(&self, opts: RunOptions, cancel: CancellationToken) -> Result<RunOutcome> {` becomes:
    async fn run_steps(
        &self,
        opts: RunOptions,
        cancel: CancellationToken,
        first_pass: bool,
    ) -> Result<RunOutcome> {
11. engine.rs:405-411 — the block `if !state.step_statuses.iter().any(|s| matches!(s, StepStatus::InProgress | StepStatus::AwaitingOperator)) { state.steps_passed_this_run = 0; }` becomes:
        if first_pass
            && !state
                .step_statuses
                .iter()
                .any(|s| matches!(s, StepStatus::InProgress | StepStatus::AwaitingOperator))
        {
            state.steps_passed_this_run = 0;
            state.steps_deferred_this_run = 0;
        }
12. engine.rs:418 — `                let outcome = if state.steps_passed_this_run == 0 {` → `                let outcome = if state.steps_passed_this_run == 0 && state.steps_deferred_this_run == 0 {`
13. Tests:
   - args.rs: after `        assert_eq!(HookFailure::from(HookFailureArg::Warn), HookFailure::Warn);` insert `        assert_eq!(HookFailure::from(HookFailureArg::Defer), HookFailure::Defer);`
   - config.rs `mod tests`, directly before the `#[test]` line above `fn role_skills_round_trip_and_validate()`:
    #[test]
    fn defer_on_failure_only_valid_for_step_start() {
        let hook = |on_failure| HookConfig {
            tool: "phased:step_start".to_string(),
            on_failure,
            args: Default::default(),
        };
        let mut hooks = HooksConfig::default();
        hooks.set(HookEvent::StepStart, hook(HookFailure::Defer));
        assert!(hooks.validate().is_ok());
        hooks.set(HookEvent::StepPass, hook(HookFailure::Defer));
        match hooks.validate() {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "hooks.on_step_pass.on_failure");
                assert_eq!(message, "Defer is only valid for on_step_start");
            }
            other => panic!("expected Validation error, got {other:?}"),
        }
    }
   - engine.rs `mod tests`, directly before the `#[tokio::test]` line above `async fn retries_exhausted_awaits_operator()`:
     a. `retries_exhausted_defer_policy_defers_step`: exactly `retries_exhausted_awaits_operator`'s setup and scripts, plus `ctx.project.on_retries_exhausted = RetriesExhausted::Defer;` after `ctx.project.max_step_retries = 1;`. Asserts:
        assert_eq!(
            outcome,
            RunOutcome::Deferred {
                step_number: 1,
                reason: "max step retries (1) exhausted".to_string(),
            }
        );
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Deferred);
        assert_eq!(state.steps_deferred_this_run, 1);
     b. `start_hook_defer_failure_defers_step`: `test_context` with the same three stages; `ctx.project.hooks.on_step_start = Some(HookConfig { tool: "git:check".to_string(), on_failure: HookFailure::Defer, args: Default::default() })`; a `McpGatekeeper` registering `MockMcpTransport::new("git").with_tool("check", serde_json::json!({ "isError": true, "content": [{ "type": "text", "text": "PRE_GATE failed" }] }))`; `attach_mock_driver` with no scripts; `run(RunOptions::default(), CancellationToken::new())`. Asserts:
        assert_eq!(
            outcome,
            RunOutcome::Deferred {
                step_number: 1,
                reason: "hook step_start failed: PRE_GATE failed".to_string(),
            }
        );
        assert!(mock.invocations().is_empty());
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Deferred);
     c. `loop_mode_defers_each_step_and_completes`: as (b), but `run(RunOptions { mode: Some(ExecutionMode::Loop), ..Default::default() }, CancellationToken::new())`. Asserts:
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 0 });
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Deferred, StepStatus::Deferred, StepStatus::Deferred]
        );
        assert_eq!(state.steps_deferred_this_run, 3);
     d. `loop_mode_stops_at_defer_limit`: as (c), plus `ctx.project.limits.max_deferred_steps = 1;`. Asserts:
        assert_eq!(
            outcome,
            RunOutcome::DeferLimitReached {
                deferred: 2,
                limit: 1,
            }
        );
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Deferred, StepStatus::Deferred, StepStatus::Pending]
        );

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'HookFailureArg::Defer => Self::Defer,' crates/orrery-cli/src/args.rs && grep -q 'Defer is only valid for on_step_start' crates/orrery-core/src/config.rs && grep -q 'HookOutcome::Defer(reason) => {' crates/orrery-core/src/engine.rs && grep -q 'on_retries_exhausted == RetriesExhausted::Defer' crates/orrery-core/src/engine.rs && grep -q 'async fn run_with_deferrals(' crates/orrery-core/src/engine.rs && grep -q 'state.steps_deferred_this_run = 0;' crates/orrery-core/src/engine.rs && grep -q 'return Ok(RunOutcome::DeferLimitReached { deferred, limit });' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(engine::tests::(retries_exhausted_defer_policy_defers_step|start_hook_defer_failure_defers_step|loop_mode_defers_each_step_and_completes|loop_mode_stops_at_defer_limit)|config::tests::defer_on_failure_only_valid_for_step_start): test$')" -eq 5

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 136: orrery defer --reason

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 136: orrery defer --reason <TEXT> records OperatorDecision::Defer for the step awaiting the operator (empty reason rejected), and orrery resume then defers it with exit code 4

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1751-1752 (§9.23.7; binding)
  - crates/orrery-cli/src/args.rs:101-107 (`Command::Approve`, `Reject`, `Resume`)
  - crates/orrery-cli/src/commands.rs:158-170 (dispatch), 1003-1009 (awaiting hint), 1015-1042 (`dispatch_operator_decision`), 3475-3530 (`reject_records_feedback`), 4170-4182 (hint assertion)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `dispatch_operator_decision` is unchanged and reused as is.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.7 ' $S && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && grep -q 'Defer { reason: String },' crates/orrery-core/src/checkpoint.rs && grep -q 'Ok(4)' crates/orrery-cli/src/commands.rs && ! grep -q 'Command::Defer' crates/orrery-cli/src/commands.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. args.rs:106 `Command` — directly after the `Reject { #[arg(long)] feedback: String, },` variant insert:
    Defer {
        #[arg(long)]
        reason: String,
    },
2. commands.rs:162-164 — directly after the `Command::Reject { feedback } => { ... }` arm insert:
        Command::Defer { reason } => {
            if reason.trim().is_empty() {
                return Err(Error::Validation {
                    field: "reason".into(),
                    message: "--reason must not be empty".into(),
                });
            }
            dispatch_operator_decision(OperatorDecision::Defer { reason }, project, ctx)
        }
3. commands.rs:1007 and the assertion at commands.rs:4178 — the string `Run 'orrery approve' or 'orrery reject --feedback <TEXT>', then 'orrery resume'.` becomes `Run 'orrery approve', 'orrery reject --feedback <TEXT>' or 'orrery defer --reason <TEXT>', then 'orrery resume'.` in both places.
4. Test in commands.rs `mod tests`, inserted directly before the `#[tokio::test]` line above `async fn reject_records_feedback()`:
    #[tokio::test]
    async fn defer_records_reason_and_resume_defers_step() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        driver.push("orch-1", Ok(escalate_report("need guidance")));
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n",
            driver.clone(),
            secrets,
        )
        .await;

        let code_esc = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run escalates");
        assert_eq!(code_esc, 3);

        let err_empty = dispatch(
            Command::Defer {
                reason: "  ".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("empty reason must fail");
        assert_eq!(exit_code_for(&err_empty), 1);

        let defer_code = dispatch(
            Command::Defer {
                reason: "re-plan at phase review".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("defer");
        assert_eq!(defer_code, 0);

        let resume_code = dispatch(Command::Resume, dir.path(), &mut ctx)
            .await
            .expect("resume");
        assert_eq!(resume_code, 4);
        let printed = out.as_string();
        assert!(
            printed.contains("Step 1 deferred: re-plan at phase review"),
            "got: {printed}"
        );
        let state = CheckpointManager::new(dir.path().join(".orrery").join("checkpoints"))
            .load_state()
            .unwrap()
            .unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Deferred);
    }

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'Command::Defer { reason } => {' crates/orrery-cli/src/commands.rs && grep -q '"--reason must not be empty"' crates/orrery-cli/src/commands.rs && test "$(grep -c "or 'orrery defer --reason <TEXT>', then 'orrery resume'." crates/orrery-cli/src/commands.rs)" -eq 2 && test "$(cargo test -p orrery-cli --bin orrery --locked -- --list 2>/dev/null | grep -cE '^commands::tests::defer_records_reason_and_resume_defers_step: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 137: TUI Defer Action

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 137: in the TUI, d while a step awaits the operator opens a Defer Step modal; Enter with a reason sends AppAction::Defer, which the bridge forwards as OperatorDecision::Defer

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/widgets.rs
  - crates/orrery-tui/src/bridge.rs
  - crates/orrery-cli/src/commands.rs (test helper `cli_equivalent` and `tui_action_parity` only)
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1754-1757 (§9.23.8; binding)
  - crates/orrery-tui/src/app.rs:80-99 (`Modal`), 101-116 (`AppAction`), 224-226 (`approve_visible`), 437-458 (`Modal::RejectFeedback` key arm), 547-557 (global keys), 1687 (`approve_visible_whenever_awaiting`)
  - crates/orrery-tui/src/widgets.rs:644-663 (`Modal::RejectFeedback` render arm)
  - crates/orrery-tui/src/bridge.rs:461-475 (`Approve` / `Reject` arms), 1255-1282 (`reject_reaches_operator_channel_with_feedback`)
  - crates/orrery-cli/src/commands.rs:3771-3888 (`cli_equivalent`, `tui_action_parity`: every TUI action needs a CLI equivalent that parses)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The footer buttons and their indexes are unchanged. Reject, Approve and every other modal behave as before. In commands.rs only the two test items below change.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.8 ' $S && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && grep -q 'Defer { reason: String },' crates/orrery-core/src/checkpoint.rs && grep -q 'StepStatus::Deferred => "\[»\]",' crates/orrery-tui/src/widgets.rs && grep -q 'Command::Defer { reason } => {' crates/orrery-cli/src/commands.rs && ! grep -q 'DeferReason' crates/orrery-tui/src/app.rs && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. app.rs:96 `pub enum Modal` — after the `RejectFeedback { input: String, },` variant insert:
    DeferReason {
        input: String,
    },
2. app.rs:105 `pub enum AppAction` — after `    Reject(String),` insert `    Defer(String),`
3. app.rs:458 — directly after the whole `Modal::RejectFeedback { input } => { return match key.code { ... }; }` arm (before the `// Row 3: Selector` comment) insert:
            Modal::DeferReason { input } => {
                return match key.code {
                    KeyCode::Char(c) if !c.is_control() => {
                        input.push(c);
                        Vec::new()
                    }
                    KeyCode::Backspace => {
                        input.pop();
                        Vec::new()
                    }
                    KeyCode::Enter => {
                        if input.trim().is_empty() {
                            Vec::new()
                        } else {
                            let text = std::mem::take(input);
                            self.modal = Modal::None;
                            vec![AppAction::Defer(text)]
                        }
                    }
                    KeyCode::Esc => {
                        self.modal = Modal::None;
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
            }
4. app.rs:554-556 global keys — directly after the `KeyCode::Char('m') => { return self.toggle_mouse_capture(); }` arm insert:
            KeyCode::Char('d') if self.approve_visible() => {
                self.modal = Modal::DeferReason {
                    input: String::new(),
                };
                return Vec::new();
            }
5. widgets.rs:663 `render_modal` — directly after the whole `Modal::RejectFeedback { input } => { ... }` arm insert the same arm for `Modal::DeferReason { input }`, with `.title(" Defer Step ")` in place of `.title(" Reject Step ")` and the prompt `"Enter the reason to defer (Enter to submit, Esc to cancel):"` in place of `"Enter rejection feedback (Enter to submit, Esc to cancel):"`. Every other line is identical.
6. bridge.rs:475 `handle` — directly after the `AppAction::Reject(feedback) => { ... }` arm insert:
            AppAction::Defer(reason) => {
                self.apply_operator_decision(
                    OperatorDecision::Defer {
                        reason: reason.clone(),
                    },
                    app,
                )?;
            }
7. commands.rs test helper `cli_equivalent` — directly after its `AppAction::Reject(f) => Some(vec![ ... ]),` arm insert:
            AppAction::Defer(r) => Some(vec![
                "orrery".into(),
                "defer".into(),
                "--reason".into(),
                r.clone(),
            ]),
   and in `tui_action_parity`'s `actions` array, after `            AppAction::Reject("needs tests".to_string()),` insert `            AppAction::Defer("re-plan".to_string()),`
8. Tests:
   - app.rs `mod tests`, directly before the `#[test]` line above `fn approve_visible_whenever_awaiting()`:
    #[test]
    fn d_key_opens_defer_modal_and_enter_defers() {
        let mut app = make_app();
        app.handle_key_event(key(KeyCode::Char('d')));
        assert_eq!(app.modal, Modal::None);

        app.awaiting_operator = true;
        assert!(app.handle_key_event(key(KeyCode::Char('d'))).is_empty());
        assert!(matches!(app.modal, Modal::DeferReason { .. }));
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert!(matches!(app.modal, Modal::DeferReason { .. }));
        for c in "park".chars() {
            app.handle_key_event(key(KeyCode::Char(c)));
        }
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Defer("park".to_string())]
        );
        assert_eq!(app.modal, Modal::None);
    }
   - bridge.rs `mod tests`, directly before the `#[tokio::test]` line above `async fn reject_reaches_operator_channel_with_feedback()`: `defer_reaches_operator_channel_with_reason`, identical to that test except it sends `AppAction::Defer("re-plan".into())` and asserts
        assert_eq!(
            op_rx.try_recv().expect("decision sent"),
            OperatorDecision::Defer {
                reason: "re-plan".into()
            }
        );

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'Modal::DeferReason { input } =>' crates/orrery-tui/src/app.rs && grep -q 'Modal::DeferReason { input } =>' crates/orrery-tui/src/widgets.rs && grep -q '" Defer Step "' crates/orrery-tui/src/widgets.rs && grep -q "KeyCode::Char('d') if self.approve_visible() =>" crates/orrery-tui/src/app.rs && grep -q 'AppAction::Defer(reason) => {' crates/orrery-tui/src/bridge.rs && grep -Fq 'AppAction::Defer(r) => Some(vec![' crates/orrery-cli/src/commands.rs && grep -q 'AppAction::Defer("re-plan".to_string()),' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(app::tests::d_key_opens_defer_modal_and_enter_defers|bridge::tests::defer_reaches_operator_channel_with_reason): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 138: README Documents Defer

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 138: the README documents orrery defer, the d key, on_step_defer, on_failure = "Defer", on_retries_exhausted, limits.max_deferred_steps, exit code 4, and the commit-hook rule from BUG-0021

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1759-1761 (§9.23.9; binding)
  - README.md:62-68 (quickstart step 8), 76-97 (TUI keys), 136-156 (Hook and gate arguments), 177-184 (Project settings)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other README line changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.23.9 ' $S && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs && grep -q 'Command::Defer { reason } => {' crates/orrery-cli/src/commands.rs && grep -q 'Modal::DeferReason' crates/orrery-tui/src/app.rs && grep -q 'async fn run_with_deferrals(' crates/orrery-core/src/engine.rs && ! grep -q 'orrery defer --reason' README.md && cargo test --workspace --locked >/dev/null 2>&1

[MUTATION_SPEC]
1. README.md:64 — `# 8. When a step is awaiting an operator decision, approve or reject and resume` → `# 8. When a step is awaiting an operator decision, approve, reject or defer it, then resume`
2. README.md:66 — after `orrery reject --feedback "needs test coverage"` insert `orrery defer --reason "re-plan at phase review"`
3. README.md:94 TUI keys table — after the row that starts ``| `m` |`` insert:
| `d` | While a step awaits the operator: open the `Defer Step` modal; type a reason and press `Enter` to defer the step (an empty reason is ignored), or `Esc` to cancel |
4. README.md:155 "Hook and gate arguments" — after the paragraph that starts ``` `orrery gate args <tool> '{}'` removes a gate's args``` insert these two paragraphs (a blank line before each):
Defer sets a step aside and moves on. The operator decides it (`orrery defer --reason <TEXT>`, or `d` in the TUI); `on_retries_exhausted = "Defer"` decides it when retries run out; a start hook with `on_failure = "Defer"` decides it when the hook fails. Before the step becomes `Deferred` (`[»]` in the TUI), the `on_step_defer` hook runs with the reason in `orrery.defer_reason`; if that hook fails with `on_failure = "Halt"`, the step awaits the operator instead. `on_failure = "Defer"` is valid only on `on_step_start`. In `Run` mode a deferred step ends the run with exit code 4. In `Loop` mode the run moves on to the next pending step, and stops with exit code 3 once more than `limits.max_deferred_steps` steps were deferred in the run (`0`, the default, means no limit). `orrery reset --step <ID>` makes a deferred step pending again, and so does editing its block.

A commit hook on `on_step_pass` must treat "nothing new to commit" as success: a rerun after `orrery reset` can pass a step without new changes, and Orrery does not special-case it (BUG-0021).
5. README.md:179 "Project settings", first paragraph — three edits in that one paragraph:
   a. `one of the nine settable project fields` → `one of the eleven settable project fields`
   b. after `` `max_concurrent_agents`, `` (inside the parenthesised list) insert `` `on_retries_exhausted` (`await-operator` or `defer`), ``
   c. `` `limits.live_stream_max_files`) `` → `` `limits.live_stream_max_files`, `limits.max_deferred_steps`) ``

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q '^orrery defer --reason "re-plan at phase review"$' README.md && grep -q '^| `d` | While a step awaits the operator' README.md && grep -q 'the `on_step_defer` hook runs with the reason in `orrery.defer_reason`' README.md && grep -q 'must treat "nothing new to commit" as success' README.md && grep -q 'one of the eleven settable project fields' README.md && grep -q '`limits.live_stream_max_files`, `limits.max_deferred_steps`)' README.md && ! grep -q 'one of the nine settable' README.md

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

---

## Phase S — readable Live Stream (Steps 139–144) (FEAT-0005)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.24 (`ORRERY_TECHNICAL_SPECIFICATION.md:1763-1863`).

- Runs **through Orrery** (`gemini-phased`, Loop mode): `orrery run` uses the installed binary, so editing the tree under it is safe. Amendments aren't available on that path; a gate defect defers the step for the review.
- Step 139 must land first (six new headings break `acceptance_fixture_counts_plan_steps` until it does). 140, 141 and 142 are independent. 143 needs 140 and 141; 144 needs 142 and 143. Each PRE_GATE checks exactly that.
- PRE_GATEs no longer end with `cargo test`: the previous step's `check` already proved the tree green, and the extra suite run cost minutes per step.
- Line numbers are as of this plan's commit. Earlier steps shift them, so every item also names a unique anchor line: when the lines have moved, find the anchor.
- Code steps' POST_GATE is the Base gate plus `cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80`.

### STEP 139: Step-Heading Count for Phase S

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 139: acceptance_fixture_counts_plan_steps expects the 144 step headings this plan now has

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1766-1767 (§9.24.1; binding)
  - crates/orrery-core/src/plan.rs:525-536 (`acceptance_fixture_counts_plan_steps`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the two lines below change.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.24.1 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 144 && grep -q 'assert_eq!(plan.steps.len(), 138);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 138);` → `        assert_eq!(plan.steps.len(), 144);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=138).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=144).collect::<Vec<_>>());`
3. No new tests. The existing test is the check.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 144);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=144).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -qE '\b138\)' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 140: Stream-json Decoder

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 140: new module orrery_core::cli_stream decodes agy and Claude Code stream-json lines into short Output / ToolCall / SystemNotice lines; non-JSON and unknown lines pass through

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/cli_stream.rs (NEW)
  - crates/orrery-core/src/lib.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1769-1812 (§9.24.2; binding: every rule, string and constant)
  - crates/orrery-core/src/lib.rs:1-10 (module list)
  - crates/orrery-core/src/stream_log.rs:18-27 (`StreamEventKind`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No new dependency (`serde_json` is already a dependency of orrery-core). lib.rs gains one line only.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.24.2 ' $S && grep -q 'assert_eq!(plan.steps.len(), 144);' crates/orrery-core/src/plan.rs && ! test -e crates/orrery-core/src/cli_stream.rs

[MUTATION_SPEC]
1. lib.rs:1 — directly after `pub mod checkpoint;` insert `pub mod cli_stream;`
2. cli_stream.rs (NEW): the constants, `DecodedLine`, `CliStreamDecoder` (`#[derive(Debug, Default)]`, one private field `pending: String`), `new`, `decode`, `finish` and `summarize_args`, exactly as §9.24.2 states. `use serde_json::Value;` and `use crate::stream_log::StreamEventKind;`. Private helpers are a free choice.
3. Tests in `#[cfg(test)] mod tests` at the bottom of cli_stream.rs (`use super::*;`, `use serde_json::json;`). Each input below is one line of JSON text, passed to `decode` as a `&str`. Write it with `r#"..."#`, exactly as shown:
   a. `plain_lines_pass_through`: `decode("compiling crate")` == `[DecodedLine { kind: Output, text: "compiling crate" }]`; `decode("   ")` is empty; `decode("[1,2]")` == `[Output "[1,2]"]`.
   b. `agy_text_deltas_join_until_done`: on one decoder,
      `{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":"Validated STEP 1"}}` → empty;
      `{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":" against the plan"}}` → empty;
      `{"event":"step_update","step_update":{"step_type":"agent_response","state":"DONE","text_delta":".\nReport written.\n"}}` → `[Output "Validated STEP 1 against the plan.", Output "Report written."]`.
   c. `agy_tool_call_is_one_line`: `{"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"git -C /workspace diff -- src/lib.rs"}}}}` → `[ToolCall "run_command git -C /workspace diff -- src/lib.rs"]`; the same line with `"state":"DONE"` → empty; `{"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE","tool_name":"finish"}}` → `[ToolCall "finish"]`.
   d. `agy_init_and_result_notices`: `{"event":"init","conversation_id":"c-1","init":{"model":"gemini-4-neon-medium","tools":["run_command","view_file"]}}` → `[SystemNotice "session started (model gemini-4-neon-medium)"]`; `{"event":"init","init":{}}` → `[SystemNotice "session started"]`; `{"event":"result","result":{"status":"SUCCESS","duration_seconds":16.46,"usage":{"total_tokens":26836}}}` → `[SystemNotice "result: SUCCESS in 16.5s, 26836 tokens"]`; `{"event":"result","result":{}}` → `[SystemNotice "result"]`.
   e. `claude_code_blocks_decode`: `{"type":"system","subtype":"init","model":"claude-haiku"}` → `[SystemNotice "session started (model claude-haiku)"]`; `{"type":"assistant","message":{"content":[{"type":"text","text":"Reading the plan.\n\nThen the diff."},{"type":"tool_use","name":"Bash","input":{"command":"git status"}},{"type":"thinking","thinking":"hidden"}]}}` → `[Output "Reading the plan.", Output "Then the diff.", ToolCall "Bash git status"]`; `{"type":"user","message":{"content":[]}}` → empty; `{"type":"result","subtype":"success","duration_ms":12340,"num_turns":3}` → `[SystemNotice "result: success in 12.3s, 3 turns"]`.
   f. `summarize_args_picks_truncates_and_collapses`: `summarize_args(&json!({"Path":"/workspace/a.rs","CommandLine":"ls"}), &AGY_ARG_KEYS)` == `"ls"`; `summarize_args(&json!({"a":1}), &AGY_ARG_KEYS)` == `"{\"a\":1}"`; `summarize_args(&json!({}), &AGY_ARG_KEYS)` == `""`; `summarize_args(&Value::Null, &AGY_ARG_KEYS)` == `""`; `summarize_args(&json!("a\n   b"), &AGY_ARG_KEYS)` == `"a b"`; for `json!({"command": "x".repeat(300)})` with `&CLAUDE_ARG_KEYS` the result has `SUMMARY_MAX_CHARS` chars and ends with `'…'`.
   g. `pending_text_flushes_before_tool_and_on_finish`: on one decoder, the agent_response ACTIVE line with `"text_delta":"half "` → empty; then the tool ACTIVE line from (c) → `[Output "half", ToolCall "run_command git -C /workspace diff -- src/lib.rs"]`; then an agent_response ACTIVE line with `"text_delta":"tail"` → empty; then `finish()` == `[Output "tail"]`; then `finish()` again is empty.
   h. `unknown_json_passes_through_or_drops`: `{"foo":1}` → `[Output "{\"foo\":1}"]`; `{"event":"heartbeat"}` → empty; `{"type":"stream_event","event":{}}` → empty (its `event` is an object, not a string, so the Claude Code `type` rule applies).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -qx 'pub mod cli_stream;' crates/orrery-core/src/lib.rs && grep -Fq 'pub struct CliStreamDecoder {' crates/orrery-core/src/cli_stream.rs && grep -Fq 'pub fn summarize_args(value: &Value, keys: &[&str]) -> String' crates/orrery-core/src/cli_stream.rs && grep -Fq 'pub const SUMMARY_MAX_CHARS: usize = 160;' crates/orrery-core/src/cli_stream.rs && grep -Fq '"session started (model ' crates/orrery-core/src/cli_stream.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^cli_stream::tests::(plain_lines_pass_through|agy_text_deltas_join_until_done|agy_tool_call_is_one_line|agy_init_and_result_notices|claude_code_blocks_decode|summarize_args_picks_truncates_and_collapses|pending_text_flushes_before_tool_and_on_finish|unknown_json_passes_through_or_drops): test$')" -eq 8

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 141: Raw Stream Files

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 141: LiveStreamHub::emit_raw sends redacted raw lines to the writer thread, which appends them to logs/raw/<run_id>/<agent_id>.jsonl, rotates each file once at max_file_bytes and keeps the newest RAW_RUNS_KEPT run dirs

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/stream_log.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1814-1831 (§9.24.3; binding)
  - crates/orrery-core/src/stream_log.rs:69-72 (`WriterMsg`), 74-82 (`LogWriter`), 85-94 (`record_error`), 168-188 (writer thread loop), 209-240 (`emit`: redact + send pattern), 316-318 (`redactor`), 555-581 (`mod tests`, `test_config`, `make_hub`), 760-778 (`subscriber_receives_redacted_event`: secret-registration pattern)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `emit`, `flush`, rotation of `live_stream.log`, `tail_log` and `LogFollower` behave as before. No new dependency (`uuid` is already a dependency of orrery-core).

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.24.3 ' $S && grep -q 'assert_eq!(plan.steps.len(), 144);' crates/orrery-core/src/plan.rs && ! grep -q 'pub fn emit_raw' crates/orrery-core/src/stream_log.rs

[MUTATION_SPEC]
1. stream_log.rs:16 — directly after `pub const LOG_FILE: &str = "live_stream.log";` insert:
pub const RAW_DIR: &str = "raw";
pub const RAW_RUNS_KEPT: usize = 5;
2. stream_log.rs:69 `enum WriterMsg` — add the variant `Raw { path: PathBuf, line: String },` after `Line(String),`.
3. stream_log.rs:74 `struct LogWriter` — add the field `raw_sizes: HashMap<PathBuf, u64>,` (and `raw_sizes: HashMap::new(),` where the thread builds it, stream_log.rs:171-179). Change `use std::collections::VecDeque;` to `use std::collections::{HashMap, VecDeque};`.
4. `impl LogWriter` — add `fn write_raw(&mut self, path: &Path, line: &str)` implementing the writer steps 1–3 of §9.24.3 (run-dir creation + prune, rotation to `<agent_id>.jsonl.1`, append), with every IO error sent through `self.record_error(..)`. The prune helper is a free choice (a private fn is fine).
5. Writer thread loop (stream_log.rs:181-186) — add the arm `WriterMsg::Raw { path, line } => writer.write_raw(&path, &line),`.
6. `impl LiveStreamHub` — directly before `pub fn subscribe(` add `pub fn raw_path(..)` and `pub fn emit_raw(..)` exactly as §9.24.3 states (the send error message is `"LiveStreamHub writer stopped"`, as in `emit`).
7. Tests in `stream_log::tests` (add `RAW_DIR`, `RAW_RUNS_KEPT` to the `use super::{..}` list):
   a. `raw_lines_append_per_agent_redacted`: hub on a TempDir with `test_config()` and a redactor with `secret-token-abcdef` registered. `emit_raw(&Uuid::from_u128(1), "agy-a", r#"{"t":"secret-token-abcdef"}"#)`, then `emit_raw(&Uuid::from_u128(1), "agy-b", "two")`, then `flush()`. `raw_path(.., "agy-a")` reads exactly `{"t":"[REDACTED]"}` + `"\n"`; `raw_path(.., "agy-b")` reads `"two\n"`; `raw_path` ends with `raw/00000000-0000-0000-0000-000000000001/agy-a.jsonl`; `hub.recent(10)` is empty.
   b. `raw_file_rotates_at_max_file_bytes`: `test_config()` (`max_file_bytes: 512`). Six `emit_raw` calls for one run and agent, each with `"a".repeat(100)`, then `flush()`. `<agent>.jsonl.1` holds 5 lines and `<agent>.jsonl` holds 1 line.
   c. `raw_runs_pruned_to_kept`: for `i in 1..=7`: `emit_raw(&Uuid::from_u128(i), "agy-a", "x")`, `flush()`, then `std::thread::sleep(Duration::from_millis(20))`. `<log_dir>/raw` then has exactly `RAW_RUNS_KEPT` entries; the run dirs for 1 and 2 are gone and the dirs for 3..=7 exist.
   d. `raw_disabled_when_max_files_zero`: config `LiveStreamConfig { ring_capacity: 4, max_file_bytes: 512, max_files: 0 }`. `emit_raw(..)` is `Ok(())`; after `flush()`, `<log_dir>/raw` does not exist.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'pub const RAW_RUNS_KEPT: usize = 5;' crates/orrery-core/src/stream_log.rs && grep -Fq 'pub fn emit_raw(&self, run_id: &uuid::Uuid, agent_id: &str, line: &str) -> Result<()>' crates/orrery-core/src/stream_log.rs && grep -Fq 'WriterMsg::Raw { path, line } => writer.write_raw(&path, &line),' crates/orrery-core/src/stream_log.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^stream_log::tests::(raw_lines_append_per_agent_redacted|raw_file_rotates_at_max_file_bytes|raw_runs_pruned_to_kept|raw_disabled_when_max_files_zero): test$')" -eq 4

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 142: Wrapped Live Stream

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 142: the TUI Live Stream wraps each event to the panel width (continuation rows indented two spaces) and scrolls by wrapped row

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1842-1858 (§9.24.5; binding)
  - crates/orrery-tui/src/widgets.rs:443-465 (`stream_event_style`, `format_stream_event`), 467-495 (`render_live_stream`), 1007-1020 (`rect_text`, `buffer_text`), 1191-1236 (`denial_text_uses_amber_alert`: push events, `draw_app`, `inner_rect`)
  - crates/orrery-tui/src/app.rs:140-141 (`stream`, `stream_scroll`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. app.rs is unchanged (keys, mouse wheel and `End` keep their behavior). `stream_event_style` and `format_stream_event` are unchanged. No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.24.5 ' $S && grep -q 'assert_eq!(plan.steps.len(), 144);' crates/orrery-core/src/plan.rs && ! grep -q 'fn wrap_stream_text' crates/orrery-tui/src/widgets.rs

[MUTATION_SPEC]
1. widgets.rs:459 — directly before `fn format_stream_event(` add `const WRAP_INDENT: &str = "  ";` and `fn wrap_stream_text(text: &str, width: usize) -> Vec<String>` implementing §9.24.5 exactly.
2. widgets.rs:467-495 `render_live_stream` — replace the body after the `inner.width == 0 || inner.height == 0` early return with the newest-first wrapped-row walk of §9.24.5. Each visible row is one `Line::from(Span::styled(row, style))`, rendered with the same `Paragraph::new(lines).style(Style::default().fg(AMBER_PRIMARY).bg(bg))` call as today (no `Wrap`).
3. Tests in `widgets::tests`:
   a. `wrap_stream_text_breaks_at_spaces`: `wrap_stream_text("alpha beta gamma", 11)` == `["alpha beta", "  gamma"]`; `wrap_stream_text("short", 20)` == `["short"]`; `wrap_stream_text("anything", 0)` is empty.
   b. `wrap_stream_text_hard_breaks_and_newlines`: `wrap_stream_text("abcdefghij", 4)` == `["abcd", "  ef", "  gh", "  ij"]`; `wrap_stream_text("one\ntwo", 20)` == `["one", "  two"]`; `wrap_stream_text("abc", 2)` == `["ab", "c"]`.
   c. `live_stream_wraps_long_lines`: `test_app()`, push one `StreamEvent::notice(words)` where `words = (0..400).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ")` (longer than the panel), then `draw_app(&app, 60, 30)`. Read `rect_text(&buf, inner_rect(regions.live_stream))`: it contains `w399`, and at least two of its rows start with `  w` (continuation rows). Then set `app.stream_scroll = 1` and draw again: the text no longer contains `w399` (scrolled up one wrapped row).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'fn wrap_stream_text(text: &str, width: usize) -> Vec<String>' crates/orrery-tui/src/widgets.rs && grep -Fq 'const WRAP_INDENT: &str = "  ";' crates/orrery-tui/src/widgets.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^widgets::tests::(wrap_stream_text_breaks_at_spaces|wrap_stream_text_hard_breaks_and_newlines|live_stream_wraps_long_lines): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 143: Decoding in the AgentCli Driver

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 143: CliContainerDriver keeps every raw output line with emit_raw and emits the decoded lines (kind and text from CliStreamDecoder) instead of one raw Output event per line

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1833-1840 (§9.24.4; binding)
  - crates/orrery-core/src/llm.rs:26 (`use crate::stream_log::..`), 1270-1289 (`on_output`, `run_to_completion` call), 2929-2970 (`sample_cli_invocation`), 3052-3098 (`output_lines_streamed`: hub, `set_run_script`, report write)
  - crates/orrery-core/src/cli_stream.rs (`CliStreamDecoder`, `DecodedLine`)
  - crates/orrery-core/src/stream_log.rs (`emit_raw`, `raw_path`, `flush`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Report reading, retries, timeouts and container removal are unchanged. `output_lines_streamed` is unchanged and must still pass.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.24.4 ' $S && grep -q 'assert_eq!(plan.steps.len(), 144);' crates/orrery-core/src/plan.rs && grep -q 'pub struct CliStreamDecoder' crates/orrery-core/src/cli_stream.rs && grep -q 'pub fn emit_raw(' crates/orrery-core/src/stream_log.rs && ! grep -q 'CliStreamDecoder' crates/orrery-core/src/llm.rs

[MUTATION_SPEC]
1. llm.rs imports — add `use crate::cli_stream::{CliStreamDecoder, DecodedLine};` next to `use crate::stream_log::{LiveStreamHub, StreamEvent, StreamEventKind};`.
2. llm.rs:1270-1279 — replace the `on_output` closure:
   - First a `let decoder = Mutex::new(CliStreamDecoder::new());`.
   - Then a closure `emit_decoded = |lines: Vec<DecodedLine>| { .. }` that emits one `StreamEvent` per line, with `timestamp: Timestamp::now()`, `step_number: Some(inv.step_number)`, `stage_index: Some(inv.stage_index)`, `agent_id: Some(inv.agent.agent_id.clone())`, `kind: line.kind`, `text: line.text`, ignoring each emit result with `let _ =`.
   - Then the new `on_output = |line: String| { .. }`: `let _ = stream.emit_raw(&inv.run_id, &inv.agent.agent_id, &line);` and then `emit_decoded(..)` of `decoder.lock()`'s `decode(&line)`. When the lock is poisoned it emits `vec![DecodedLine { kind: StreamEventKind::Output, text: line }]`.
3. llm.rs:1289 — directly after the `.await;` that ends `let run_res = ...`, insert `if let Ok(mut d) = decoder.lock() { emit_decoded(d.finish()); }`.
4. Test in `llm::tests`, directly after `output_lines_streamed`:
   - `cli_stream_json_decoded_and_raw_kept`, set up like `output_lines_streamed` (same hub, report write and invocation `sample_cli_invocation("cli-coder", WorkspaceMount::None, 30, None)`). The run script's output lines are these five, in order:
     `{"event":"init","init":{"model":"gemini-4-neon-medium","tools":["run_command"]}}`
     `{"event":"step_update","step_update":{"step_type":"agent_response","state":"ACTIVE","text_delta":"Reading "}}`
     `{"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE","tool_name":"run_command","tool_info":{"parameters":{"CommandLine":"git status"}}}}`
     `{"event":"step_update","step_update":{"step_type":"agent_response","state":"DONE","text_delta":"done."}}`
     `{"event":"result","result":{"status":"SUCCESS","duration_seconds":2.0,"usage":{"total_tokens":42}}}`
   - After `run_turn`, take `hub.recent(50)` filtered to `agent_id == Some("cli-coder")`, mapped to `(kind, text)`. It equals `[(SystemNotice, "session started (model gemini-4-neon-medium)"), (Output, "Reading"), (ToolCall, "run_command git status"), (Output, "done."), (SystemNotice, "result: SUCCESS in 2.0s, 42 tokens")]`.
   - Then `hub.flush()`. `hub.raw_path(&inv.run_id, "cli-coder")` holds exactly those five lines, each followed by `'\n'`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'use crate::cli_stream::{CliStreamDecoder, DecodedLine};' crates/orrery-core/src/llm.rs && grep -Fq 'let decoder = Mutex::new(CliStreamDecoder::new());' crates/orrery-core/src/llm.rs && grep -Fq 'stream.emit_raw(&inv.run_id, &inv.agent.agent_id, &line)' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::(output_lines_streamed|cli_stream_json_decoded_and_raw_kept): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 144: README Documents the Readable Live Stream

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 144: the README documents the raw stream files, stream-json decoding and the wrapped Live Stream

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1860-1863 (§9.24.6; binding)
  - README.md:88 (`LiveStream` keys row), 127 (`logs/` tree line), 136 (`logs/` bullet)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other README line changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.24.6 ' $S && grep -q 'assert_eq!(plan.steps.len(), 144);' crates/orrery-core/src/plan.rs && grep -q 'fn wrap_stream_text' crates/orrery-tui/src/widgets.rs && grep -q 'CliStreamDecoder::new()' crates/orrery-core/src/llm.rs && ! grep -Fq 'raw/<run_id>/<agent_id>.jsonl' README.md

[MUTATION_SPEC]
1. README.md:88 — in the `LiveStream` row: `` `Up` / `Down` scroll one line, `PageUp` / `PageDown` scroll 10 lines (`STREAM_PAGE_STEP`) `` → `` `Up` / `Down` scroll one row, `PageUp` / `PageDown` scroll 10 rows (`STREAM_PAGE_STEP`); long events wrap to the panel width ``
2. README.md:127 — `└── logs/live_stream.log, .log.1, .log.2` → `└── logs/live_stream.log, .log.1, .log.2, raw/<run_id>/<agent_id>.jsonl`
3. README.md:136 — at the end of the `logs/` bullet append: `` `logs/raw/<run_id>/<agent_id>.jsonl` keeps each AgentCli agent's raw, redacted output lines; each file is rotated once to `.jsonl.1` at `limits.live_stream_max_file_bytes`, and the newest 5 run dirs are kept. ``
4. README.md — directly after the `logs/` bullet (before the `### Hook and gate arguments` heading), with a blank line before it, insert this paragraph:
AgentCli agents that print `--output-format stream-json` (agy and Claude Code) are decoded for the Live Stream: assistant text as plain lines, one tool-call line per tool call (the tool and its main argument, cut at 160 characters) and a one-line result. Any other line passes through unchanged. The raw lines stay in `logs/raw/`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -Fq '`Up` / `Down` scroll one row, `PageUp` / `PageDown` scroll 10 rows (`STREAM_PAGE_STEP`); long events wrap to the panel width' README.md && grep -Fq '└── logs/live_stream.log, .log.1, .log.2, raw/<run_id>/<agent_id>.jsonl' README.md && grep -Fq 'the newest 5 run dirs are kept.' README.md && grep -Fq 'AgentCli agents that print `--output-format stream-json` (agy and Claude Code) are decoded for the Live Stream' README.md && ! grep -Fq 'scroll one line, `PageUp`' README.md

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

## Phase T — keyring test in the live-backend tier (Step 145) (BUG-0022)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.25 (`ORRERY_TECHNICAL_SPECIFICATION.md:1865-1877`).

- Runs **through Orrery** (`gemini-phased`, Loop mode). One step: the heading count has to land in the same change, because the new heading breaks `acceptance_fixture_counts_plan_steps` until it does.
- Line numbers are as of this plan's commit; every item also names a unique anchor.

### STEP 145: Keyutils Test Behind live-backends

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 145: the keyutils keyring unit test runs only under the live-backends feature; acceptance_fixture_counts_plan_steps expects 145 headings; the README live_keyring bullet says so

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
  - crates/orrery-core/src/security.rs
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1865-1877 (§9.25; binding)
  - crates/orrery-core/src/plan.rs:525-536 (`acceptance_fixture_counts_plan_steps`)
  - crates/orrery-core/src/security.rs:341-374 (`os_keyring_store_constructed_from_keyutils_exercises_store_ops`)
  - crates/orrery-core/Cargo.toml:8-9 (`[features]`, `live-backends = []`)
  - README.md:275 (`live_keyring` bullet)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Cargo.toml is unchanged (the feature already exists). The test's name and body are unchanged; only the one attribute line is added, plus the `mod tests` import change in item 3. No other test, README line or plan.rs line changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.25.2 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 145 && grep -q 'assert_eq!(plan.steps.len(), 144);' crates/orrery-core/src/plan.rs && ! grep -Fq 'cfg(feature = "live-backends")' crates/orrery-core/src/security.rs && grep -q '^live-backends = \[\]' crates/orrery-core/Cargo.toml

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 144);` → `        assert_eq!(plan.steps.len(), 145);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=144).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=145).collect::<Vec<_>>());`
3. security.rs:341 — directly above the `    #[test]` line that precedes `    fn os_keyring_store_constructed_from_keyutils_exercises_store_ops() {`, insert the line `    #[cfg(feature = "live-backends")]` (four-space indent, as the `#[test]` line). In the same file's `mod tests`, replace the `use super::{ .. };` list with `use super::*;` (ratified at the Phase T review: with the test compiled out, `KeyringBackend` and `OsKeyringStore` are unused imports and `-D warnings` fails).
4. README.md:275 — at the end of the `` - `live_keyring`: `` bullet (after `or kernel `keyutils`.`), append one space and: `` The unit test `security::tests::os_keyring_store_constructed_from_keyutils_exercises_store_ops` runs under the same feature and needs kernel `keyutils`, which Docker's default seccomp profile blocks. ``
5. No new tests. The test lists in POST_GATE are the check.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'assert_eq!(plan.steps.len(), 145);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=145).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -qE '\b144\)' crates/orrery-core/src/plan.rs && test "$(grep -B2 'fn os_keyring_store_constructed_from_keyutils_exercises_store_ops' crates/orrery-core/src/security.rs | head -1)" = '    #[cfg(feature = "live-backends")]' && test "$(grep -c 'cfg(feature = "live-backends")' crates/orrery-core/src/security.rs)" -eq 1 && grep -Fq 'runs under the same feature and needs kernel `keyutils`, which Docker'"'"'s default seccomp profile blocks.' README.md && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -c '^security::tests::os_keyring_store_constructed_from_keyutils_exercises_store_ops: test$')" -eq 0 && test "$(cargo test -p orrery-core --lib --locked --features live-backends -- --list 2>/dev/null | grep -c '^security::tests::os_keyring_store_constructed_from_keyutils_exercises_store_ops: test$')" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

## Phase U — Live Stream scroll bound (Step 146) (BUG-0023)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.26 (`ORRERY_TECHNICAL_SPECIFICATION.md:1879-1894`).

- Runs **through Orrery** (`gemini-phased`, Loop mode), with `.orrery/phase.toml` listing STEP 146 only. One step: the heading count lands in the same change.
- Line numbers are as of this plan's commit; every item also names a unique anchor.

### STEP 146: Live Stream Scroll Upper Bound

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 146: keep_selection_visible clamps stream_scroll to the Live Stream's wrapped rows (live_stream_rows in widgets.rs); acceptance_fixture_counts_plan_steps expects 146 headings

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
  - crates/orrery-tui/src/widgets.rs
  - crates/orrery-tui/src/app.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1879-1894 (§9.26; binding)
  - crates/orrery-core/src/plan.rs:525-536 (`acceptance_fixture_counts_plan_steps`)
  - crates/orrery-tui/src/widgets.rs:1-3 (imports), 459-515 (`WRAP_INDENT`, `wrap_stream_text`, `format_stream_event`), 517-560 (`render_live_stream`)
  - crates/orrery-tui/src/app.rs:945-969 (`handle_live_stream_key`), 1038-1071 (`keep_selection_visible`), 1317 (`make_app`), 1713-1738 (`live_stream_scroll_and_end_follows`)
  - crates/orrery-tui/src/bridge.rs:626-645 (`compute_regions_with_selection`: calls `keep_selection_visible` before every draw)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `render_live_stream`, `wrap_stream_text`, `format_stream_event` and `handle_live_stream_key` are unchanged. No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.26.3 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 146 && grep -q 'assert_eq!(plan.steps.len(), 145);' crates/orrery-core/src/plan.rs && grep -q 'fn wrap_stream_text' crates/orrery-tui/src/widgets.rs && ! grep -q 'fn live_stream_rows' crates/orrery-tui/src/widgets.rs

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 145);` → `        assert_eq!(plan.steps.len(), 146);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=145).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=146).collect::<Vec<_>>());`
3. widgets.rs:1 — insert `use std::collections::VecDeque;` and a blank line above `use orrery_core::checkpoint::StepStatus;`.
4. widgets.rs — directly after the closing `}` of `fn format_stream_event(`, insert a blank line and:
/// Wrapped Live Stream rows, newest event first, counted up to `limit`.
pub(crate) fn live_stream_rows(stream: &VecDeque<StreamEvent>, width: usize, limit: usize) -> usize {
    let mut rows = 0;
    for event in stream.iter().rev() {
        if rows >= limit {
            break;
        }
        rows += wrap_stream_text(&format_stream_event(event), width).len();
    }
    rows.min(limit)
}
   (rustfmt may wrap the signature; keep whatever `cargo fmt` produces.)
5. app.rs `keep_selection_visible` — insert as its first lines, before `if regions.too_small || regions.stage_columns.is_empty() {`:
        if !regions.too_small {
            let height = usize::from(regions.live_stream.height.saturating_sub(2));
            let width = usize::from(regions.live_stream.width.saturating_sub(2));
            let limit = self.stream_scroll.saturating_add(height);
            let rows = crate::widgets::live_stream_rows(&self.stream, width, limit);
            self.stream_scroll = self.stream_scroll.min(rows.saturating_sub(height));
        }

6. Tests:
   a. widgets.rs `mod tests`, after `live_stream_wraps_long_lines`: `live_stream_rows_counts_wrapped_rows_up_to_limit`. `let mut stream = std::collections::VecDeque::new();`, push `StreamEvent::notice("alpha beta gamma")` then `StreamEvent::notice("short")`. `live_stream_rows(&stream, 11, 100)` == 3; `live_stream_rows(&stream, 11, 1)` == 1; `live_stream_rows(&stream, 0, 100)` == 0; `live_stream_rows(&std::collections::VecDeque::new(), 11, 100)` == 0.
   b. app.rs `mod tests`, directly after `live_stream_scroll_and_end_follows`: `live_stream_scroll_clamps_to_wrapped_rows`. `let mut app = make_app();`, `let regions = UiLayoutRegions::compute(ratatui::layout::Rect::new(0, 0, 120, 40), app.config.stages.len(), 0, 0);`, `let height = usize::from(regions.live_stream.height - 2);`. Push `StreamEvent::notice(format!("event {i}"))` for `i in 0..3`; set `app.stream_scroll = 500`; `app.keep_selection_visible(&regions)`; `app.stream_scroll` == 0. Push the same for `i in 3..height + 10`; set `app.stream_scroll = 500`; `app.keep_selection_visible(&regions)`; `app.stream_scroll` == 10. Then `app.handle_live_stream_key(KeyCode::Down)`; `app.stream_scroll` == 9.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'assert_eq!(plan.steps.len(), 146);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=146).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -qE '\b145\)' crates/orrery-core/src/plan.rs && grep -qx 'use std::collections::VecDeque;' crates/orrery-tui/src/widgets.rs && grep -Fq 'pub(crate) fn live_stream_rows(' crates/orrery-tui/src/widgets.rs && grep -Fq 'let rows = crate::widgets::live_stream_rows(&self.stream, width, limit);' crates/orrery-tui/src/app.rs && grep -Fq 'self.stream_scroll = self.stream_scroll.min(rows.saturating_sub(height));' crates/orrery-tui/src/app.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(widgets::tests::live_stream_rows_counts_wrapped_rows_up_to_limit|app::tests::live_stream_scroll_clamps_to_wrapped_rows|app::tests::live_stream_scroll_and_end_follows): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

## Phase V — whole stream-json lines (Step 147) (BUG-0024)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.27 (`ORRERY_TECHNICAL_SPECIFICATION.md:1896-1915`).

- Runs **through Orrery** (`gemini-phased`, Loop mode), with `.orrery/phase.toml` listing STEP 147 only. One step: the heading count lands in the same change.
- Line numbers are as of this plan's commit; every item also names a unique anchor.

### STEP 147: Per-splitter Line Cap

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 147: LineSplitter takes a per-splitter cap (default 4096); BollardContainerBackend::run_to_completion splits AgentCli output at AGENT_CLI_MAX_LINE_BYTES (1 MiB); acceptance_fixture_counts_plan_steps expects 147 headings

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
  - crates/orrery-core/src/docker.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1896-1915 (§9.27; binding)
  - crates/orrery-core/src/plan.rs:525-536 (`acceptance_fixture_counts_plan_steps`)
  - crates/orrery-core/src/docker.rs:1052-1105 (`MAX_OUTPUT_LINE_BYTES` through the end of `impl LineSplitter`), 1216-1275 (`run_to_completion`: the two `LineSplitter::default()` lines), 2597-2646 (`line_splitter_*` tests)
  - crates/orrery-core/src/mcp.rs:676 (`LineSplitter::default()`; unchanged)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. mcp.rs is unchanged and keeps the 4096 default. The existing `line_splitter_*` tests are unchanged and must still pass. No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.27.2 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 147 && grep -q 'assert_eq!(plan.steps.len(), 146);' crates/orrery-core/src/plan.rs && test "$(grep -c 'let mut \(out\|err\)_lines = LineSplitter::default();' crates/orrery-core/src/docker.rs)" -eq 2 && ! grep -q 'AGENT_CLI_MAX_LINE_BYTES' crates/orrery-core/src/docker.rs

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 146);` → `        assert_eq!(plan.steps.len(), 147);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=146).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=147).collect::<Vec<_>>());`
3. docker.rs:1052-1105 — replace everything from `const MAX_OUTPUT_LINE_BYTES: usize = 4096;` through the closing `}` of `impl LineSplitter` (the `}` directly above the blank line before `pub struct BollardContainerBackend {`) with exactly:
const MAX_OUTPUT_LINE_BYTES: usize = 4096;
/// Line cap for AgentCli output: stream-json events carry whole tool outputs.
pub(crate) const AGENT_CLI_MAX_LINE_BYTES: usize = 1024 * 1024;
/// The smallest cap: one UTF-8 char is at most 4 bytes.
const MIN_LINE_CAP_BYTES: usize = 4;

fn char_cut(bytes: &[u8], cap: usize) -> usize {
    match std::str::from_utf8(&bytes[..cap]) {
        Ok(_) => cap,
        Err(e) if e.valid_up_to() > 0 => e.valid_up_to(),
        Err(_) => cap,
    }
}

fn push_capped(lines: &mut Vec<String>, raw: &[u8], cap: usize) {
    let mut rest = raw;
    while rest.len() > cap {
        let cut = char_cut(rest, cap);
        lines.push(String::from_utf8_lossy(&rest[..cut]).into_owned());
        rest = &rest[cut..];
    }
    lines.push(String::from_utf8_lossy(rest).into_owned());
}

pub(crate) struct LineSplitter {
    pending: Vec<u8>,
    cap: usize,
}

impl Default for LineSplitter {
    fn default() -> Self {
        Self::with_cap(MAX_OUTPUT_LINE_BYTES)
    }
}

impl LineSplitter {
    pub(crate) fn with_cap(cap: usize) -> Self {
        Self {
            pending: Vec::new(),
            cap: cap.max(MIN_LINE_CAP_BYTES),
        }
    }

    pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(bytes);
        let mut lines = Vec::new();
        while let Some(pos) = self.pending.iter().position(|&b| b == b'\n') {
            let mut raw: Vec<u8> = self.pending.drain(..=pos).collect();
            raw.pop();
            if raw.last() == Some(&b'\r') {
                raw.pop();
            }
            push_capped(&mut lines, &raw, self.cap);
        }
        while self.pending.len() >= self.cap {
            let cut = char_cut(&self.pending, self.cap);
            let raw: Vec<u8> = self.pending.drain(..cut).collect();
            lines.push(String::from_utf8_lossy(&raw).into_owned());
        }
        lines
    }

    pub(crate) fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            None
        } else {
            let raw = std::mem::take(&mut self.pending);
            Some(String::from_utf8_lossy(&raw).into_owned())
        }
    }
}
4. docker.rs `run_to_completion` (in `impl ContainerBackend for BollardContainerBackend`) — `            let mut out_lines = LineSplitter::default();` → `            let mut out_lines = LineSplitter::with_cap(AGENT_CLI_MAX_LINE_BYTES);` and `            let mut err_lines = LineSplitter::default();` → `            let mut err_lines = LineSplitter::with_cap(AGENT_CLI_MAX_LINE_BYTES);`
5. Tests in `docker::tests`, directly after `line_splitter_exact_multiple_has_no_empty_piece`:
   a. `line_splitter_with_cap_keeps_long_json_line_whole`: `let mut s = LineSplitter::with_cap(AGENT_CLI_MAX_LINE_BYTES);`, `let line = format!("{{\"event\":\"step_update\",\"output\":\"{}\"}}", "a".repeat(100_000));`, `let mut input = line.clone().into_bytes(); input.push(b'\n');`. Push `input.chunks(4096)` one chunk at a time, collecting every returned line into `got: Vec<String>`. `got` == `vec![line]`; `s.finish()` == `None`.
   b. `line_splitter_with_cap_caps_at_the_cap`: `LineSplitter::with_cap(8).push(b"abcdefghij\n")` == `vec!["abcdefgh".to_string(), "ij".to_string()]`; `LineSplitter::with_cap(1).push(b"abcdefg\n")` == `vec!["abcd".to_string(), "efg".to_string()]` (the cap is raised to `MIN_LINE_CAP_BYTES`).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'assert_eq!(plan.steps.len(), 147);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=147).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -qE '\b146\)' crates/orrery-core/src/plan.rs && grep -Fq 'pub(crate) const AGENT_CLI_MAX_LINE_BYTES: usize = 1024 * 1024;' crates/orrery-core/src/docker.rs && grep -Fq 'cap: cap.max(MIN_LINE_CAP_BYTES),' crates/orrery-core/src/docker.rs && test "$(grep -c 'LineSplitter::with_cap(AGENT_CLI_MAX_LINE_BYTES);' crates/orrery-core/src/docker.rs)" -eq 3 && ! grep -B1 'pub(crate) struct LineSplitter {' crates/orrery-core/src/docker.rs | grep -q 'derive(Default)' && grep -q 'crate::docker::LineSplitter::default()' crates/orrery-core/src/mcp.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^docker::tests::(line_splitter_with_cap_keeps_long_json_line_whole|line_splitter_with_cap_caps_at_the_cap|line_splitter_caps_long_lines|line_splitter_exact_multiple_has_no_empty_piece): test$')" -eq 4

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

## Phase W — operator escape from failing gates, and parked bugs (Steps 148–157)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.28 (`ORRERY_TECHNICAL_SPECIFICATION.md:1917-1965`).

- Runs **through Orrery** (`gemini-phased`, Loop mode), with `.orrery/phase.toml` listing Steps 148–157. Deferral limit `max(2, ⌈10/3⌉) = 4`.
- Step 148 must land first (ten new headings break `acceptance_fixture_counts_plan_steps` until it does). 153 needs 152; 157 needs 149 and 150. The rest depend only on 148. Each PRE_GATE checks exactly that.
- Line numbers are as of this plan's commit. Earlier steps shift them, so every item also names a unique anchor: when the lines have moved, find the anchor.
- Code steps' POST_GATE is the Base gate plus `cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80`.

### STEP 148: Step-Heading Count for Phase W

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 148: acceptance_fixture_counts_plan_steps expects the 157 step headings this plan now has

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1920-1921 (§9.28.1; binding)
  - crates/orrery-core/src/plan.rs:525-536 (`acceptance_fixture_counts_plan_steps`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the two lines below change.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.1 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 157 && grep -q 'assert_eq!(plan.steps.len(), 147);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 147);` → `        assert_eq!(plan.steps.len(), 157);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=147).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=157).collect::<Vec<_>>());`
3. No new tests. The existing test is the check.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=157).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -qE '\b147\)' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 149: TUI Defer Footer Button

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 149: the TUI footer gains [Defer] (UiRegion::DeferButton, footer index 3) next to [Approve]/[Reject]; it opens the Defer Step modal; Help lists d

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/layout.rs
  - crates/orrery-tui/src/widgets.rs
  - crates/orrery-tui/src/app.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1923-1927 (§9.28.2; binding)
  - crates/orrery-tui/src/layout.rs:9-27 (`UiRegion`), 64-72 (`FOOTER_MENU_SPEC`), 420-432 (`hit_test_corners`)
  - crates/orrery-tui/src/widgets.rs:585-620 (footer drawing), 919-940 (`render_help_modal`), 1320-1356 (footer Approve/Reject test)
  - crates/orrery-tui/src/app.rs:228-230 (`approve_visible`), 605-610 (`d` key opening `Modal::DeferReason`), 972-1036 (`handle_footer_menu_key`), 1165-1212 (mouse footer arms), 1955-1990 (footer test block), 2504-2510 (`settings_scroll_keys`), 2549-2570 (`footer_nav_skips_hidden_buttons`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The `d` key, `Modal::DeferReason` and its key handling are unchanged. Only the footer-index literals named below change in existing tests.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.2 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && ! grep -q 'DeferButton' crates/orrery-tui/src/layout.rs

[MUTATION_SPEC]
1. layout.rs `enum UiRegion` — directly after `    RejectButton,` insert `    DeferButton,`.
2. layout.rs `FOOTER_MENU_SPEC` — directly after `    (UiRegion::RejectButton, "[Reject]"),` insert `    (UiRegion::DeferButton, "[Defer]"),`.
3. layout.rs `hit_test_corners` — `        assert_eq!(r.footer_items.len(), 7);` → `        assert_eq!(r.footer_items.len(), 8);`
4. widgets.rs footer drawing — directly after the `UiRegion::RejectButton => { .. "[Reject]" }` arm, insert:
            UiRegion::DeferButton => {
                if !approve_visible {
                    continue;
                }
                "[Defer]"
            }
5. widgets.rs `render_help_modal` — directly after the line `        Line::from(Span::styled("?               : Open help", primary)),` insert `        Line::from(Span::styled("d               : Defer the awaiting step", primary)),` (rustfmt may wrap it; keep what `cargo fmt` produces).
6. app.rs `handle_footer_menu_key`:
   - every `(1..=2).contains(&self.footer_index)` (3 places) → `(1..=3).contains(&self.footer_index)`;
   - `if self.footer_index < 6 {` → `if self.footer_index < 7 {` and `&& self.footer_index < 6` → `&& self.footer_index < 7`;
   - in the `KeyCode::Enter | KeyCode::Char(' ') => match self.footer_index {` arms, directly after the `2 => { .. RejectFeedback .. }` arm insert:
                3 => {
                    if self.approve_visible() {
                        self.modal = Modal::DeferReason {
                            input: String::new(),
                        };
                    }
                    Vec::new()
                }
     and renumber the arms after it: `3 => {` (Settings) → `4 => {`, `4 => {` (Help) → `5 => {`, `5 => self.toggle_mouse_capture(),` → `6 => self.toggle_mouse_capture(),`, `6 => self.activate_quit(),` → `7 => self.activate_quit(),`.
7. app.rs mouse footer arms — directly after the `UiRegion::RejectButton => { .. }` arm insert:
                UiRegion::DeferButton => {
                    if self.approve_visible() {
                        self.focus = Focus::FooterMenu;
                        self.footer_index = 3;
                        self.handle_footer_menu_key(KeyCode::Enter)
                    } else {
                        Vec::new()
                    }
                }
   and in the arms after it: `UiRegion::SettingsButton` `self.footer_index = 3;` → `4`, `UiRegion::HelpButton` `= 4;` → `5`, `UiRegion::MouseToggle` `= 5;` → `6`, `UiRegion::QuitButton` `= 6;` → `7`.
8. Existing tests in `app::tests` (these index Settings/Help/Mouse/Quit, which move up by one):
   - the `// FooterMenu navigation & actions.` block: `app.footer_index = 3;` → `4`, `app.footer_index = 4;` → `5`, `app.footer_index = 5;` → `6`, `assert_eq!(app.footer_index, 6);` → `7`;
   - `settings_scroll_keys`: `app.footer_index = 3;` → `4`;
   - `footer_nav_skips_hidden_buttons`: both `assert_eq!(app.footer_index, 3);` → `assert_eq!(app.footer_index, 4);` (the start values `0` and `2` and the final `assert_eq!(app.footer_index, 1);` are unchanged).
9. New tests:
   a. widgets.rs `widgets::tests`, after `live_stream_rows_counts_wrapped_rows_up_to_limit`: `footer_defer_shown_only_while_awaiting`. `let mut app = test_app(); app.mouse_capture = false;` The footer text of `draw_app(&app, 100, 30)` (`rect_text(&buf, regions.footer_menu)`) does not contain `[Defer]`. Set `app.awaiting_operator = true; app.status = RunStatus::AwaitingOperator;` and draw again: the footer text contains `[Approve]`, `[Reject]` and `[Defer]`.
   b. app.rs `app::tests`, directly after `approve_visible_whenever_awaiting`: `footer_defer_opens_reason_modal`. `let mut app = make_app(); app.awaiting_operator = true; app.focus = Focus::FooterMenu; app.footer_index = 3;` `app.handle_key_event(key(KeyCode::Enter))` is empty and `app.modal == Modal::DeferReason { input: String::new() }`. Then `app.modal = Modal::None; app.awaiting_operator = false; app.footer_index = 3;` `app.handle_key_event(key(KeyCode::Enter))` is empty and `app.modal == Modal::None`. Then `let regions = layout_120x40(app.config.stages.len()); let rect = find_region_rect(&regions, UiRegion::DeferButton);` `app.handle_mouse_event(left_click(rect.x, rect.y), &regions)` is empty and `app.modal == Modal::None` (hidden). Set `app.awaiting_operator = true` and click again: `app.modal == Modal::DeferReason { input: String::new() }`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq '    (UiRegion::DeferButton, "[Defer]"),' crates/orrery-tui/src/layout.rs && grep -q 'assert_eq!(r.footer_items.len(), 8);' crates/orrery-tui/src/layout.rs && grep -Fq '"[Defer]"' crates/orrery-tui/src/widgets.rs && grep -Fq 'd               : Defer the awaiting step' crates/orrery-tui/src/widgets.rs && test "$(grep -c '(1..=3).contains(&self.footer_index)' crates/orrery-tui/src/app.rs)" -eq 3 && ! grep -q '(1..=2).contains(&self.footer_index)' crates/orrery-tui/src/app.rs && grep -q '7 => self.activate_quit(),' crates/orrery-tui/src/app.rs && grep -q 'UiRegion::DeferButton => {' crates/orrery-tui/src/app.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(widgets::tests::footer_defer_shown_only_while_awaiting|app::tests::footer_defer_opens_reason_modal|app::tests::footer_nav_skips_hidden_buttons|app::tests::settings_scroll_keys|layout::tests::hit_test_corners): test$')" -eq 5

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 150: Escalation Reason Names the Last Failure

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 150: a retries-exhausted escalation's reason ends with "; last failure: <last note>" (retries_exhausted_reason in engine.rs); the Defer path keeps the bare reason

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1929-1942 (§9.28.3; binding)
  - crates/orrery-core/src/engine.rs:35-39 (module consts), 300-310 (`StepRunState::notes`), 816-853 (retry limit: `let reason = format!("max step retries ({}) exhausted", ..)`, the Defer branch and the `enter_awaiting_operator(.., reason, AwaitingContext::HaltOrEscalation, ..)` call), 1026-1034 and 1070-1073 (gate notes pushed), 3507-3545 (`retries_exhausted_defer_policy_defers_step`: bare reason, must still pass), 3708-3745 (`retries_exhausted_awaits_operator`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `apply_operator_decision`, the retry counting and the Defer path's reason are unchanged. No existing test changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.3 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && ! grep -q 'fn retries_exhausted_reason' crates/orrery-core/src/engine.rs

[MUTATION_SPEC]
1. engine.rs — directly after `const MAX_HOOK_OUTPUT_BYTES: usize = 4096;` insert a blank line and:
const ESCALATION_NOTE_MAX_CHARS: usize = 300;

/// The reason for a retries-exhausted escalation: the bare limit message, plus
/// the last failure note (whitespace-collapsed, cut at `ESCALATION_NOTE_MAX_CHARS`).
fn retries_exhausted_reason(max_step_retries: usize, notes: &[String]) -> String {
    let base = format!("max step retries ({max_step_retries}) exhausted");
    let Some(last) = notes.last() else {
        return base;
    };
    let collapsed = last.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return base;
    }
    let note = if collapsed.chars().count() > ESCALATION_NOTE_MAX_CHARS {
        let mut cut: String = collapsed
            .chars()
            .take(ESCALATION_NOTE_MAX_CHARS - 1)
            .collect();
        cut.push('…');
        cut
    } else {
        collapsed
    };
    format!("{base}; last failure: {note}")
}
2. engine.rs retry limit (the `if state.retry_count > self.ctx.project.max_step_retries {` block) — directly after the `let reason = format!( "max step retries ({}) exhausted", self.ctx.project.max_step_retries );` statement insert:
                                let escalation_reason = retries_exhausted_reason(
                                    self.ctx.project.max_step_retries,
                                    &step_state.notes,
                                );
   and in that block's `self.enter_awaiting_operator(` call, replace the argument line `reason,` (the one before `AwaitingContext::HaltOrEscalation,`) with `escalation_reason,`. The Defer branch keeps `reason`.
3. Test in `engine::tests`, directly after `retries_exhausted_awaits_operator`: `retries_exhausted_reason_names_last_failure` (a plain `#[test]`):
   - `retries_exhausted_reason(2, &[])` == `"max step retries (2) exhausted"`;
   - `retries_exhausted_reason(2, &["   ".to_string()])` == `"max step retries (2) exhausted"`;
   - `retries_exhausted_reason(2, &["first".to_string(), "gate failed:\n  phased:step_check\tFAIL".to_string()])` == `"max step retries (2) exhausted; last failure: gate failed: phased:step_check FAIL"`;
   - for `retries_exhausted_reason(1, &["x".repeat(400)])`: it starts with `"max step retries (1) exhausted; last failure: "`, ends with `'…'`, and the part after `"; last failure: "` has `ESCALATION_NOTE_MAX_CHARS` chars.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'const ESCALATION_NOTE_MAX_CHARS: usize = 300;' crates/orrery-core/src/engine.rs && grep -Fq 'fn retries_exhausted_reason(max_step_retries: usize, notes: &[String]) -> String {' crates/orrery-core/src/engine.rs && grep -Fq 'format!("{base}; last failure: {note}")' crates/orrery-core/src/engine.rs && grep -q 'let escalation_reason = retries_exhausted_reason(' crates/orrery-core/src/engine.rs && grep -q '^ *escalation_reason,$' crates/orrery-core/src/engine.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^engine::tests::(retries_exhausted_reason_names_last_failure|retries_exhausted_defer_policy_defers_step|retries_exhausted_awaits_operator): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 151: Notice for Tool Calls After submit_report

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 151: when a valid submit_report ends a batch, HttpChatDriver emits a SystemNotice naming the later tool calls it didn't run

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1944-1945 (§9.28.4; binding)
  - crates/orrery-core/src/llm.rs:30 (`SUBMIT_REPORT_TOOL`), 916-1076 (`finish_response`: `for call in calls {`, `Ok(report) => return Ok(Some(report)),`, the `stream.emit(StreamEvent { .. })?` pattern), 2177-2197 (`tool_call_chunk`), 2200-2234 (`submit_report_ends_turn`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Calls before submit_report, the invalid-report reprompt and the tool-call limit behave as before. `submit_report_ends_turn` is unchanged and must still pass.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.4 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && test "$(grep -c 'for call in calls {' crates/orrery-core/src/llm.rs)" -eq 1 && grep -q 'Ok(report) => return Ok(Some(report)),' crates/orrery-core/src/llm.rs

[MUTATION_SPEC]
1. llm.rs `finish_response` — directly before `        for call in calls {` insert `        let call_names: Vec<String> = calls.iter().map(|c| c.name.clone()).collect();`, and change that loop header to `        for (idx, call) in calls.into_iter().enumerate() {`.
2. Same loop — replace `                    Ok(report) => return Ok(Some(report)),` with:
                    Ok(report) => {
                        let skipped: Vec<&str> = call_names[idx + 1..]
                            .iter()
                            .map(String::as_str)
                            .filter(|name| *name != SUBMIT_REPORT_TOOL)
                            .collect();
                        if !skipped.is_empty() {
                            stream.emit(StreamEvent {
                                timestamp: Timestamp::now(),
                                step_number: Some(inv.step_number),
                                stage_index: Some(inv.stage_index),
                                agent_id: Some(inv.agent.agent_id.clone()),
                                kind: StreamEventKind::SystemNotice,
                                text: format!(
                                    "submit_report ended the turn; {} later tool call(s) not run: {}",
                                    skipped.len(),
                                    skipped.join(", ")
                                ),
                            })?;
                        }
                        return Ok(Some(report));
                    }
3. Test in `llm::tests`, directly after `submit_report_ends_turn`: `submit_report_reports_later_calls_not_run`, set up exactly like `submit_report_ends_turn` (hub, mcp, driver, `sample_invocation("coder-1")`, `new_turn_state`). Items: `tool_call_chunk(0, Some("call_rep_1"), SUBMIT_REPORT_TOOL, <the same report JSON as submit_report_ends_turn>)`, `tool_call_chunk(1, Some("call_fs_1"), "fs__read_file", "{}")`, `tool_call_chunk(2, Some("call_git_1"), "git__status", "{}")`, `SseItem::Done`. `handle_sse_response(..)` returns `Some(report)` with `report.status == ReportStatus::Complete`. `hub.recent(50).unwrap()` filtered to `kind == StreamEventKind::SystemNotice`, mapped to `text`, equals `vec!["submit_report ended the turn; 2 later tool call(s) not run: fs__read_file, git__status".to_string()]`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'let call_names: Vec<String> = calls.iter().map(|c| c.name.clone()).collect();' crates/orrery-core/src/llm.rs && grep -Fq 'for (idx, call) in calls.into_iter().enumerate() {' crates/orrery-core/src/llm.rs && grep -Fq '"submit_report ended the turn; {} later tool call(s) not run: {}",' crates/orrery-core/src/llm.rs && ! grep -q 'Ok(report) => return Ok(Some(report)),' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::(submit_report_ends_turn|submit_report_reports_later_calls_not_run): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 152: render_error Moves to orrery_core

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 152: orrery_core::render_error(&dyn std::error::Error) renders the whole source chain; the CLI re-exports it instead of defining its own

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/lib.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1947-1950 (§9.28.5; binding)
  - crates/orrery-core/src/lib.rs:14-63 (`Error`, `Result`), 65-75 (`mod tests`)
  - crates/orrery-cli/src/commands.rs:43-51 (`pub fn render_error`), 992 (`render_error(&err)`), 3989-3998 (`render_error_includes_source`)
  - crates/orrery-cli/src/main.rs:15 (`use crate::commands::{.., render_error};`; unchanged)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. main.rs is unchanged. `render_error_includes_source` is unchanged and must still pass.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.5 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && grep -q '^pub fn render_error(err: &Error) -> String {' crates/orrery-cli/src/commands.rs && ! grep -q 'pub fn render_error' crates/orrery-core/src/lib.rs

[MUTATION_SPEC]
1. lib.rs — directly after `pub type Result<T> = std::result::Result<T, Error>;` insert a blank line and:
/// The error and its whole `source()` chain, joined with `": "`.
pub fn render_error(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut current = std::error::Error::source(err);
    while let Some(source) = current {
        out.push_str(&format!(": {source}"));
        current = source.source();
    }
    out
}
2. lib.rs `mod tests` — add `render_error_joins_source_chain`: `let err = Error::Io { path: PathBuf::from("plan.md"), source: io::Error::new(io::ErrorKind::NotFound, "missing") };` `let rendered = super::render_error(&err);` `rendered` starts with `err.to_string()` and ends with `": missing"`.
3. commands.rs:43-51 — replace the whole `pub fn render_error(err: &Error) -> String { .. }` function with the single line `pub use orrery_core::render_error;`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'pub fn render_error(err: &dyn std::error::Error) -> String {' crates/orrery-core/src/lib.rs && grep -qx 'pub use orrery_core::render_error;' crates/orrery-cli/src/commands.rs && ! grep -q 'fn render_error(' crates/orrery-cli/src/commands.rs && test "$(cargo test --workspace --locked -- --list 2>/dev/null | grep -cE '^(tests::render_error_joins_source_chain|commands::tests::render_error_includes_source): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 153: TUI Status Messages Keep the Error Chain

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 153: every TUI status_message built from an orrery_core::Error uses orrery_core::render_error, so the source chain is kept

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1947-1950 (§9.28.5; binding)
  - crates/orrery-tui/src/app.rs:658, 680, 704, 739, 898 (`self.status_message = Some(err.to_string());`)
  - crates/orrery-tui/src/bridge.rs:666, 672 (`app.status_message = Some(e.to_string());`), 798 (`app.status_message = Some(err.to_string());`)
  - crates/orrery-core/src/lib.rs (`render_error`, added by STEP 152)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only those eight lines change. Other status messages (plain strings) are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.5 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && grep -q 'pub fn render_error(err: &dyn std::error::Error) -> String' crates/orrery-core/src/lib.rs && test "$(grep -c 'self.status_message = Some(err.to_string());' crates/orrery-tui/src/app.rs)" -eq 5

[MUTATION_SPEC]
1. app.rs — every `self.status_message = Some(err.to_string());` (5 lines) → `self.status_message = Some(orrery_core::render_error(&err));`
2. bridge.rs — both `app.status_message = Some(e.to_string());` → `app.status_message = Some(orrery_core::render_error(&e));`, and `app.status_message = Some(err.to_string());` → `app.status_message = Some(orrery_core::render_error(&err));`
3. No new tests: the renderer is tested in STEP 152, and these are call-site swaps checked by POST_GATE.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && test "$(grep -c 'self.status_message = Some(orrery_core::render_error(&err));' crates/orrery-tui/src/app.rs)" -eq 5 && ! grep -qE 'status_message = Some\((err|e)\.to_string\(\)\);' crates/orrery-tui/src/app.rs crates/orrery-tui/src/bridge.rs && test "$(grep -cE 'app\.status_message = Some\(orrery_core::render_error\(&(e|err)\)\);' crates/orrery-tui/src/bridge.rs)" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 154: Keyutils Note Asks the Store in Use

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 154: SecretStore::keyring_backend() (default None; OsKeyringStore returns its backend); orrery secret set prints the keyutils note from ctx.secrets instead of opening a second OsKeyringStore

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/security.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1952-1954 (§9.28.6; binding)
  - crates/orrery-core/src/security.rs:44-48 (`trait SecretStore`), 50-54 (`KeyringBackend`), 81-106 (`impl SecretStore for OsKeyringStore`), 122-150 (`InMemorySecretStore`), 297-305 (`in_memory_missing_is_keychain_no_entry`)
  - crates/orrery-cli/src/commands.rs:18 (`use orrery_core::security::{..}`), 895-922 (`SecretCmd::Set`), 1330-1345 (`test_ctx`), 3138-3175 (`secret_set_and_delete`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The note's text and `secret_set_and_delete` are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.6 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && grep -q 'if let Ok(os_store) = OsKeyringStore::new()' crates/orrery-cli/src/commands.rs && ! grep -q 'fn keyring_backend' crates/orrery-core/src/security.rs

[MUTATION_SPEC]
1. security.rs `trait SecretStore` — directly after `    fn delete(&self, service: &str, account: &str) -> Result<()>;` insert:
    /// The OS keyring backend behind this store, when there is one.
    fn keyring_backend(&self) -> Option<KeyringBackend> {
        None
    }
2. security.rs `impl SecretStore for OsKeyringStore` — after the closing `}` of its `fn delete(`, insert a blank line and:
    fn keyring_backend(&self) -> Option<KeyringBackend> {
        Some(self.backend)
    }
3. security.rs `mod tests`, after `in_memory_missing_is_keychain_no_entry`: `in_memory_store_has_no_keyring_backend`: `assert_eq!(InMemorySecretStore::new().keyring_backend(), None);`
4. commands.rs `SecretCmd::Set` — replace
            if let Ok(os_store) = OsKeyringStore::new()
                && os_store.backend() == KeyringBackend::Keyutils
            {
   with `            if ctx.secrets.keyring_backend() == Some(KeyringBackend::Keyutils) {` (the body is unchanged).
5. commands.rs:18 — `use orrery_core::security::{KeyringBackend, OsKeyringStore, SecretStore, SecretValue};` → `use orrery_core::security::{KeyringBackend, SecretStore, SecretValue};`
6. commands.rs `mod tests`, directly after `secret_set_and_delete`:
   - a test-only `struct KeyutilsStore(InMemorySecretStore);` with `impl SecretStore for KeyutilsStore` delegating `set`, `get` and `delete` to `self.0`, and `fn keyring_backend(&self) -> Option<KeyringBackend> { Some(KeyringBackend::Keyutils) }`;
   - `#[tokio::test] async fn secret_set_keyutils_note_follows_ctx_store()`: `let dir = TempDir::new().expect("tempdir");` `let (mut ctx, out, _err) = test_ctx();` `ctx.read_secret = Box::new(|| Ok("top-secret-token-value-11111".to_string()));`. Dispatch `Command::Secret { command: SecretCmd::Set { service: "orrery.cloud".to_string(), account: "testuser".to_string() } }` as in `secret_set_and_delete`: exit 0, and `out.as_string()` does not contain `does not survive reboot`. Then `ctx.secrets = Arc::new(KeyutilsStore(InMemorySecretStore::new()));` and dispatch the same command again: exit 0, and `out.as_string()` contains `does not survive reboot`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'fn keyring_backend(&self) -> Option<KeyringBackend> {' crates/orrery-core/src/security.rs && grep -Fq 'Some(self.backend)' crates/orrery-core/src/security.rs && grep -Fq 'if ctx.secrets.keyring_backend() == Some(KeyringBackend::Keyutils) {' crates/orrery-cli/src/commands.rs && ! grep -q 'OsKeyringStore' crates/orrery-cli/src/commands.rs && test "$(cargo test --workspace --locked -- --list 2>/dev/null | grep -cE '^(security::tests::in_memory_store_has_no_keyring_backend|commands::tests::secret_set_keyutils_note_follows_ctx_store|commands::tests::secret_set_and_delete): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 155: Compose Paths Resolve After Layering

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 155: ConfigStore::load_inference layers inference entries by id first and resolves Compose files after, so an overridden machine entry's missing Compose file no longer fails the load

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1956-1958 (§9.28.7; binding)
  - crates/orrery-core/src/config.rs:1226-1240 (`ConfigScope`, `resolve_compose_file`), 2504-2556 (`load_inference`), 2558-2575 (`save_inference`), 2942-2955 (`upsert_by_key`), 3937-3950 and 4112-4192 (`config_store_layering_global_first_project_replaces_by_id`: store setup, global `inference.toml`, `save_inference` override; must still pass)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `resolve_compose_file`, `read_inference_file`, `upsert_by_key` and `save_inference` are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.7 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && grep -q 'pub fn load_inference(&self) -> Result<Vec<InferenceConfig>> {' crates/orrery-core/src/config.rs && ! grep -q 'let mut layered: Vec<(InferenceConfig, ConfigScope)>' crates/orrery-core/src/config.rs

[MUTATION_SPEC]
1. config.rs — replace the whole `pub fn load_inference(&self) -> Result<Vec<InferenceConfig>> { .. }` function (through its closing `}`, directly above `pub fn save_inference(`) with:
    pub fn load_inference(&self) -> Result<Vec<InferenceConfig>> {
        // Layer first, resolve Compose paths after: an entry a later layer
        // overrides is never resolved, so its missing file can't fail the load.
        let mut layered: Vec<(InferenceConfig, ConfigScope)> = Vec::new();
        let global_dir = self.global_dir();

        if let Some(ref gdir) = global_dir {
            let global_inf_path = gdir.join("inference.toml");
            for inf in Self::read_inference_file(gdir, &global_inf_path)? {
                upsert_by_key(&mut layered, (inf, ConfigScope::Machine), |entry| {
                    &entry.0.inference_id
                });
            }
        }

        let project_orrery = self.orrery_dir();
        let project_inf_path = project_orrery.join("inference.toml");
        for inf in Self::read_inference_file(&project_orrery, &project_inf_path)? {
            inf.validate_project_scope()?;
            upsert_by_key(&mut layered, (inf, ConfigScope::Project), |entry| {
                &entry.0.inference_id
            });
        }

        let project_toml_path = project_orrery.join("project.toml");
        if project_toml_path.exists() {
            let project = self.load_project()?;
            for inf in project.inference {
                inf.validate_project_scope()?;
                upsert_by_key(&mut layered, (inf, ConfigScope::Project), |entry| {
                    &entry.0.inference_id
                });
            }
        }

        let mut resolved = Vec::with_capacity(layered.len());
        for (mut inf, scope) in layered {
            if let InferenceLifecycle::Compose { ref mut file, .. } = inf.lifecycle {
                *file = resolve_compose_file(
                    file,
                    scope,
                    &self.project_root,
                    global_dir.as_deref(),
                )?;
            }
            resolved.push(inf);
        }
        Ok(resolved)
    }
   (Keep whatever `cargo fmt` produces for the closure lines.)
2. Test in `config::tests`, directly after `config_store_layering_global_first_project_replaces_by_id`: `overridden_machine_compose_file_is_not_resolved`.
   - Store setup as in that test: `proj_tmp`, `xdg_tmp`, `ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf()))`, `let global_dir = store.global_dir().unwrap();`.
   - Write the global `inference.toml` with `atomic_write(&global_dir.join("inference.toml"), toml::to_string_pretty(&InferenceFile { inference: vec![<router>] }).unwrap().as_bytes())`. `<router>` is an `InferenceConfig` with `inference_id: "router"`, `endpoint_url: "http://127.0.0.1:8081"`, `mode: InferenceMode::Router`, `lifecycle: InferenceLifecycle::Compose { file: PathBuf::from("missing/compose.yaml"), service: None }`, `unload_after_stage: true`, `startup_timeout_secs: 300`. The Compose file is never created.
   - Then `store.save_inference(&<project_router>)`, where `<project_router>` has the same `inference_id: "router"`, `endpoint_url: "http://127.0.0.1:18081"`, `mode: InferenceMode::Single`, `lifecycle: InferenceLifecycle::External`, `unload_after_stage: false`, `startup_timeout_secs: 120`.
   - `store.load_inference().unwrap()` == `vec![<project_router>]`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'let mut layered: Vec<(InferenceConfig, ConfigScope)> = Vec::new();' crates/orrery-core/src/config.rs && grep -Fq 'for (mut inf, scope) in layered {' crates/orrery-core/src/config.rs && test "$(sed -n '/pub fn load_inference(&self)/,/pub fn save_inference(/p' crates/orrery-core/src/config.rs | grep -c 'resolve_compose_file(')" -eq 1 && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^config::tests::(overridden_machine_compose_file_is_not_resolved|config_store_layering_global_first_project_replaces_by_id): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 156: CLI Test: Reset Without a Checkpoint

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 156: commands::tests::reset_without_checkpoint_creates_one proves orrery reset --step with no checkpoint builds one from the plan and resets from that step

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1960-1961 (§9.28.8; binding)
  - crates/orrery-cli/src/commands.rs:1090-1110 (`dispatch_reset`: no checkpoint → `WorkflowCheckpoint::new(&plan)`, prints `Reset steps from step <id> to Pending`), 3274-3360 (`setup_runnable_project`: no checkpoint written), 3669-3716 (`reset_step_one_marks_pending`: dispatch and checkpoint-read pattern)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Test code only: `dispatch_reset` and every other non-test line are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.8 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && grep -q 'fn reset_step_one_marks_pending' crates/orrery-cli/src/commands.rs && ! grep -q 'fn reset_without_checkpoint_creates_one' crates/orrery-cli/src/commands.rs

[MUTATION_SPEC]
1. commands.rs `mod tests`, directly after `reset_step_one_marks_pending`:
    #[tokio::test]
    async fn reset_without_checkpoint_creates_one() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n## Step 2: Second\nb2\n",
            driver,
            secrets,
        )
        .await;

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        assert!(checkpoints.load_state().expect("load_state").is_none());

        let code = dispatch(
            Command::Reset {
                step: "2".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("reset --step 2");
        assert_eq!(code, 0);
        assert!(out.as_string().contains("Reset steps from step 2 to Pending"));
        (rustfmt wraps this assert across lines; keep what `cargo fmt` produces.)

        let state = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Pending, StepStatus::Pending]
        );
    }

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'async fn reset_without_checkpoint_creates_one() {' crates/orrery-cli/src/commands.rs && grep -Fq '.contains("Reset steps from step 2 to Pending")' crates/orrery-cli/src/commands.rs && test "$(cargo test -p orrery-cli --locked -- --list 2>/dev/null | grep -cE '^commands::tests::(reset_without_checkpoint_creates_one|reset_step_one_marks_pending): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 157: README Documents the Defer Button and the Escalation Reason

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 157: the README names the [Defer] footer button and says a retries-exhausted escalation's reason carries the last failure

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1963-1965 (§9.28.9; binding)
  - README.md:96 (the `d` row), 161 (the defer paragraph)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other README line changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.28.9 ' $S && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs && grep -q 'UiRegion::DeferButton' crates/orrery-tui/src/layout.rs && grep -q 'fn retries_exhausted_reason' crates/orrery-core/src/engine.rs && ! grep -Fq '[Defer]' README.md

[MUTATION_SPEC]
1. README.md:96 — in the `` | `d` | `` row, `` While a step awaits the operator: open the `Defer Step` modal; `` → `` While a step awaits the operator (or the `[Defer]` footer button, shown next to `[Approve]` / `[Reject]`): open the `Defer Step` modal; ``
2. README.md:161 — at the end of the defer paragraph (after `and so does editing its block.`), append one space and: `` When retries run out and the step awaits the operator instead, the reason ends with `; last failure: <note>` (the last gate or protocol failure, cut at 300 characters); `Approve` or `Reject` there grants a fresh round of retries, so a step whose gate can never pass needs `Defer`. ``

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -Fq 'While a step awaits the operator (or the `[Defer]` footer button, shown next to `[Approve]` / `[Reject]`): open the `Defer Step` modal;' README.md && grep -Fq 'the reason ends with `; last failure: <note>`' README.md && grep -Fq 'so a step whose gate can never pass needs `Defer`.' README.md

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

## Phase X — TUI refresh and keyboard-first controls (Steps 158–163)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.29 (`ORRERY_TECHNICAL_SPECIFICATION.md:1967-2005`).

- Runs **through Orrery** (`gemini-phased`, Loop mode), with `.orrery/phase.toml` listing Steps 158–163. Deferral limit `max(2, ⌈6/3⌉) = 2`.
- Step 158 must land first (six new headings break `acceptance_fixture_counts_plan_steps` until it does). 160 needs 159; 162 needs 161; 163 needs 160 and 162. Each PRE_GATE checks exactly that.
- Line numbers are as of this plan's commit. Earlier steps shift them, so every item also names a unique anchor: when the lines have moved, find the anchor.
- Code steps' POST_GATE is the Base gate plus `cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80`. Marker greps avoid lines rustfmt may wrap.

### STEP 158: Step-Heading Count for Phase X

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 158: acceptance_fixture_counts_plan_steps expects the 163 step headings this plan now has

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1970-1971 (§9.29.1; binding)
  - crates/orrery-core/src/plan.rs:525-536 (`acceptance_fixture_counts_plan_steps`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the two lines below change.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.29.1 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 163 && grep -q 'assert_eq!(plan.steps.len(), 157);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 157);` → `        assert_eq!(plan.steps.len(), 163);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=157).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=163).collect::<Vec<_>>());`
3. No new tests. The existing test is the check.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 163);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=163).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -qE '\b157\)' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 159: Hard Refresh on F5

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 159: F5 sends AppAction::Refresh; the controller reloads config, plan, phase queue and checkpoint from disk (reload_app_from_disk); run_tui clears the terminal at startup and on each Refresh so every cell is repainted; orrery-cli's tui_action_parity lists Refresh as a TUI-only action

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/bridge.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1973-1977 (§9.29.2; binding), 28 (CLI + TUI parity: UI-only actions such as `Quit` have no CLI equivalent)
  - crates/orrery-cli/src/commands.rs:3952-4023 (`fn cli_equivalent`: its `match a {` is exhaustive; the `None` arm is at 4021), 4025-4075 (`fn tui_action_parity`: the `let actions = [` list ending `AppAction::Quit,` at 4054, and the `matches!` list of actions allowed to return `None` at 4070)
  - crates/orrery-tui/src/app.rs:104-119 (`enum AppAction`), 123-150 (`App` fields), 192 (`refresh_warnings`), 584-611 (no-modal global keys: `Tab`, `q`, `?`, `m`, `d`)
  - crates/orrery-tui/src/bridge.rs:110-130 (`merge_action_into`: `_ => {}`), 244 (`has_running_task`), 400-485 (`EngineController::handle`), 646-706 (`load_step_statuses`, `load_initial_app`), 720-810 (`run_tui`: `Terminal::new`, the action loop with `if let AppAction::SetMouseCapture(enable) = action {`), 2316-2380 (`tui_plan_follows_phase_queue`: project setup), 1063-1086 (controller test setup with `make_mock_backends`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. `load_initial_app` and `load_step_statuses` are unchanged. No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.29.2 ' $S && grep -q 'assert_eq!(plan.steps.len(), 163);' crates/orrery-core/src/plan.rs && ! grep -q 'fn reload_app_from_disk' crates/orrery-tui/src/bridge.rs && ! grep -q 'Refresh' crates/orrery-tui/src/app.rs

[MUTATION_SPEC]
1. app.rs `enum AppAction` — directly after `    Quit,` insert `    Refresh,`.
2. app.rs no-modal global keys (the `match key.code {` after `// Row 6: No modal global keys.`) — directly after the `KeyCode::Char('d') if self.approve_visible() => { .. }` arm insert:
            KeyCode::F(5) => {
                return vec![AppAction::Refresh];
            }
3. app.rs `app::tests` — add `f5_sends_refresh`: `let mut app = make_app();` `app.handle_key_event(key(KeyCode::F(5)))` == `vec![AppAction::Refresh]`; then `app.modal = Modal::Help;` and `app.handle_key_event(key(KeyCode::F(5)))` is empty (modals keep their keys).
4. bridge.rs — directly before `fn load_initial_app(` insert:
/// Re-reads what `load_initial_app` reads and copies it into `app`, keeping
/// focus, modal, the Live Stream and mouse capture. Returns the message to
/// show (a load note, the awaiting reason, or the load error), if any.
fn reload_app_from_disk(store: &ConfigStore, app: &mut App) -> Option<String> {
    let fresh = match load_initial_app(store, store.project_root()) {
        Ok(fresh) => fresh,
        Err(err) => return Some(orrery_core::render_error(&err)),
    };
    app.config = fresh.config;
    app.roles = fresh.roles;
    app.agents = fresh.agents;
    app.mcp_servers = fresh.mcp_servers;
    app.plan = fresh.plan;
    app.step_statuses = fresh.step_statuses;
    if fresh.awaiting_operator {
        app.status = RunStatus::AwaitingOperator;
        app.awaiting_operator = true;
    } else if app.awaiting_operator {
        app.status = RunStatus::Idle;
        app.awaiting_operator = false;
    }
    let last = app.step_statuses.len().saturating_sub(1);
    app.step_selected = app.step_selected.min(last);
    app.step_scroll = app.step_scroll.min(last);
    app.refresh_warnings();
    fresh.status_message
}

   (If `RunStatus` isn't imported in bridge.rs yet, add it to the existing `use crate::app::{..}` line.)
5. bridge.rs `EngineController::handle` — directly before the `AppAction::SetMouseCapture(_) | AppAction::Quit => {}` arm insert:
            AppAction::Refresh => {
                if self.has_running_task() {
                    app.status_message = Some("refresh skipped: a run is in progress".into());
                    return Ok(());
                }
                app.status_message = Some(
                    reload_app_from_disk(&self.store, app)
                        .unwrap_or_else(|| "Reloaded from disk".to_string()),
                );
            }
6. bridge.rs `run_tui`:
   - directly after the `let mut terminal = Terminal::new(backend).map_err(..)?;` statement insert:
    terminal.clear().map_err(|source| Error::Io {
        path: PathBuf::from("<terminal>"),
        source,
    })?;
   - in the action loop, directly after the `if let AppAction::SetMouseCapture(enable) = action { .. }` block insert:
                if *action == AppAction::Refresh {
                    terminal.clear().map_err(|source| Error::Io {
                        path: PathBuf::from("<terminal>"),
                        source,
                    })?;
                }
7. bridge.rs `tests` — add `#[tokio::test] async fn refresh_reloads_phase_queue_from_disk()`:
   - Project setup exactly as `tui_plan_follows_phase_queue` (TempDir with `global` and `project`, `init_project("demo")`, `PLAN.md` = `"### Completed\n| STEP 1 | done |\n### STEP 1: a\nA\n### STEP 2: b\nB\n"`, `plan_path = "PLAN.md"`, `step_marker = "### STEP "`), but with **no** `phase.toml` yet.
   - `let mut app = load_initial_app(&store, &project_dir).expect("load initial app");` → step IDs `["1", "2"]`.
   - Write `store.orrery_dir().join("phase.toml")` = `"[[queue]]\nstep = \"2\"\n"`.
   - `let mut controller = EngineController::new(ConfigStore::new(&project_dir, Some(global_dir.clone())).expect("store"), Box::new(move || Ok(make_mock_backends(Arc::new(MockAgentDriver::new()) as _))));` (clone `global_dir` before the first `ConfigStore::new` uses it).
   - `controller.handle(&AppAction::Refresh, &mut app).await.expect("refresh")`: step IDs are `["2"]`, `app.step_statuses == vec![StepStatus::Pending]`, `app.status_message == Some("Reloaded from disk".to_string())`.
8. commands.rs (orrery-cli `tests`; Refresh is TUI-only, like `Quit`, so it maps to `None`). Three edits, nothing else in the file changes:
   a. `fn cli_equivalent` — replace the arm
            AppAction::Interrupt | AppAction::SetMouseCapture(_) | AppAction::Quit => None,
      with
            AppAction::Interrupt
            | AppAction::SetMouseCapture(_)
            | AppAction::Quit
            | AppAction::Refresh => None,
   b. `fn tui_action_parity` `let actions = [` — directly after `            AppAction::Quit,` insert `            AppAction::Refresh,`.
   c. `fn tui_action_parity` `None =>` branch — in the `matches!` pattern, after `AppAction::Quit` add ` | AppAction::Refresh` (let `cargo fmt` lay it out).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -qx '            | AppAction::Refresh => None,' crates/orrery-cli/src/commands.rs && grep -qx '            AppAction::Refresh,' crates/orrery-cli/src/commands.rs && test "$(grep -c 'AppAction::Refresh' crates/orrery-cli/src/commands.rs)" -eq 3 && grep -qx '    Refresh,' crates/orrery-tui/src/app.rs && grep -q 'KeyCode::F(5) => {' crates/orrery-tui/src/app.rs && grep -Fq 'fn reload_app_from_disk(store: &ConfigStore, app: &mut App) -> Option<String> {' crates/orrery-tui/src/bridge.rs && grep -Fq '"refresh skipped: a run is in progress"' crates/orrery-tui/src/bridge.rs && grep -Fq '"Reloaded from disk"' crates/orrery-tui/src/bridge.rs && test "$(grep -c 'terminal.clear()' crates/orrery-tui/src/bridge.rs)" -eq 2 && grep -q 'if \*action == AppAction::Refresh {' crates/orrery-tui/src/bridge.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(app::tests::f5_sends_refresh|bridge::tests::refresh_reloads_phase_queue_from_disk|bridge::tests::tui_plan_follows_phase_queue): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 160: Reload Before Run and While Idle

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 160: Run reloads from disk before starting; run_tui polls the modified times of project.toml, phase.toml, the checkpoint and the plan every 2 s while idle and reloads when they change

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1979-1982 (§9.29.3; binding)
  - crates/orrery-tui/src/bridge.rs:1-3 (`use std::path::{Path, PathBuf};`, `use std::time::Duration;`), 33 (`TICK_INTERVAL_MS`), 244 (`has_running_task`), 443-448 (`AppAction::Run`), `reload_app_from_disk` (added by STEP 159), 726-810 (`run_tui` loop: `let mut regions = compute_regions_with_selection(area, &mut app);`, `if controller.poll_finished(&mut app).await {`)
  - crates/orrery-core/src/phase.rs:10 (`PHASE_FILE`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Polling never runs while a run is in progress and never clears the terminal. No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.29.3 ' $S && grep -q 'assert_eq!(plan.steps.len(), 163);' crates/orrery-core/src/plan.rs && grep -q 'fn reload_app_from_disk' crates/orrery-tui/src/bridge.rs && ! grep -q 'fn disk_stamp' crates/orrery-tui/src/bridge.rs

[MUTATION_SPEC]
1. bridge.rs imports — `use std::time::Duration;` → `use std::time::{Duration, Instant, SystemTime};`
2. bridge.rs — directly after `const TICK_INTERVAL_MS: u64 = 250;` insert:
const DISK_POLL_INTERVAL: Duration = Duration::from_secs(2);
3. bridge.rs — directly before `fn reload_app_from_disk(` insert:
/// Modified times (None when missing) of the files a reload reads:
/// project.toml, phase.toml, the checkpoint and the plan, in that order.
fn disk_stamp(store: &ConfigStore, plan_path: &Path) -> Vec<Option<SystemTime>> {
    let orrery = store.orrery_dir();
    [
        orrery.join("project.toml"),
        orrery.join(orrery_core::phase::PHASE_FILE),
        orrery.join("checkpoints").join("workflow_state.toml"),
        store.project_root().join(plan_path),
    ]
    .iter()
    .map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
    .collect()
}

4. bridge.rs `EngineController::handle` `AppAction::Run` arm — directly after its `if self.has_running_task() { return Ok(()); }` and before `self.start_run(app);` insert:
                if let Some(msg) = reload_app_from_disk(&self.store, app) {
                    app.status_message = Some(msg);
                }
5. bridge.rs `run_tui` — directly after `let mut regions = compute_regions_with_selection(area, &mut app);` insert:
    let mut stamp = disk_stamp(&controller.store, &app.config.plan_path);
    let mut last_poll = Instant::now();
   and inside the loop, directly after the `if controller.poll_finished(&mut app).await { needs_redraw = true; }` block insert:
            if !controller.has_running_task() && last_poll.elapsed() >= DISK_POLL_INTERVAL {
                last_poll = Instant::now();
                let now = disk_stamp(&controller.store, &app.config.plan_path);
                if now != stamp {
                    stamp = now;
                    if let Some(msg) = reload_app_from_disk(&controller.store, &mut app) {
                        app.status_message = Some(msg);
                    }
                    needs_redraw = true;
                }
            }
6. bridge.rs `tests`:
   a. `disk_stamp_changes_when_phase_file_appears` (plain `#[test]`): project setup as in `refresh_reloads_phase_queue_from_disk`. `let before = disk_stamp(&store, Path::new("PLAN.md"));` has 4 entries and `before[1]` is `None`. Write `phase.toml` as in that test. `let after = disk_stamp(&store, Path::new("PLAN.md"));` → `after[1].is_some()` and `after != before`.
   b. `run_reloads_plan_before_starting` (`#[tokio::test]`): setup as `refresh_reloads_phase_queue_from_disk` up to writing `phase.toml` (the app still shows steps `["1", "2"]`). Controller with a `MockAgentDriver` given `set_delay(Duration::from_secs(60))` and one `StepPassed` report for `"orch"` as in `run_action_starts_engine_status_running`. `controller.handle(&AppAction::Run, &mut app).await.expect("run")`: the app's step IDs are `["2"]`. Then `controller.handle(&AppAction::Interrupt, &mut app).await.expect("stop")`, and finish as `run_action_starts_engine_status_running` does.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'const DISK_POLL_INTERVAL: Duration = Duration::from_secs(2);' crates/orrery-tui/src/bridge.rs && grep -Fq 'fn disk_stamp(store: &ConfigStore, plan_path: &Path) -> Vec<Option<SystemTime>> {' crates/orrery-tui/src/bridge.rs && grep -Fq 'last_poll.elapsed() >= DISK_POLL_INTERVAL' crates/orrery-tui/src/bridge.rs && test "$(grep -c 'reload_app_from_disk(&' crates/orrery-tui/src/bridge.rs)" -ge 3 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^bridge::tests::(disk_stamp_changes_when_phase_file_appears|run_reloads_plan_before_starting|run_action_starts_engine_status_running): test$')" -eq 3

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 161: Direct Keys for Every Control

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 161: App::activate_top_item / activate_footer_item hold the menu actions; r, a, x, s, i, l, c, [, ] and 1-5 call them (or move focus) directly

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1984-2002 (§9.29.4; binding)
  - crates/orrery-tui/src/app.rs:22-45 (`Focus`), 199-204 (`is_running`), 228-230 (`approve_visible`), 584-611 (no-modal global keys), 745-815 (`handle_top_menu_key`), 972-1046 (`handle_footer_menu_key`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Every existing key, click and test keeps its behavior; existing tests are unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.29.4 ' $S && grep -q 'assert_eq!(plan.steps.len(), 163);' crates/orrery-core/src/plan.rs && grep -q 'KeyCode::F(5) => {' crates/orrery-tui/src/app.rs && ! grep -q 'fn activate_top_item' crates/orrery-tui/src/app.rs

[MUTATION_SPEC]
1. app.rs `handle_top_menu_key` — move the body of its `KeyCode::Enter | KeyCode::Char(' ') => match self.top_index { .. },` arm (every `0 => ..` to `_ => Vec::new(),` arm, unchanged) into a new method placed directly before `fn handle_top_menu_key(`:
    /// What Enter / Space on top-menu item `index` does. Direct keys call it too.
    fn activate_top_item(&mut self, index: usize) -> Vec<AppAction> {
        match index {
            <the moved arms>
        }
    }
   and make that arm `KeyCode::Enter | KeyCode::Char(' ') => self.activate_top_item(self.top_index),`.
2. app.rs `handle_footer_menu_key` — the same for its `KeyCode::Enter | KeyCode::Char(' ') => match self.footer_index { .. },` arm: a new method directly before `fn handle_footer_menu_key(`:
    /// What Enter / Space on footer item `index` does. Direct keys call it too.
    fn activate_footer_item(&mut self, index: usize) -> Vec<AppAction> {
        match index {
            <the moved arms>
        }
    }
   and make that arm `KeyCode::Enter | KeyCode::Char(' ') => self.activate_footer_item(self.footer_index),`. The hidden-button guard at the top of `handle_footer_menu_key` stays where it is.
3. app.rs no-modal global keys — directly after the `KeyCode::F(5) => { .. }` arm insert:
            KeyCode::Char('r') if !self.is_running() => {
                return self.activate_footer_item(0);
            }
            KeyCode::Char('a') => {
                return self.activate_footer_item(1);
            }
            KeyCode::Char('x') => {
                return self.activate_footer_item(2);
            }
            KeyCode::Char('s') => {
                return self.activate_footer_item(4);
            }
            KeyCode::Char('i') => {
                return self.activate_top_item(0);
            }
            KeyCode::Char('l') => {
                return self.activate_top_item(1);
            }
            KeyCode::Char('c') => {
                return self.activate_top_item(2);
            }
            KeyCode::Char('[') => {
                return self.activate_top_item(4);
            }
            KeyCode::Char(']') => {
                return self.activate_top_item(5);
            }
            KeyCode::Char(digit @ '1'..='5') => {
                self.focus = match digit {
                    '1' => Focus::TopMenu,
                    '2' => Focus::StepsPanel,
                    '3' => Focus::StageCanvas,
                    '4' => Focus::LiveStream,
                    _ => Focus::FooterMenu,
                };
                return Vec::new();
            }
   (`activate_footer_item(1)` / `(2)` already do nothing unless `approve_visible()`.)
4. Tests in `app::tests`, directly after `f5_sends_refresh`:
   a. `direct_keys_match_their_controls`: `let mut app = make_app();`
      - `r` → `vec![AppAction::Run]`; then `app.status = RunStatus::Running;` and `r` → empty; `app.status = RunStatus::Idle;`.
      - `a` → empty and `x` → empty with `app.modal == Modal::None` (not awaiting). Set `app.awaiting_operator = true;`: `a` → `vec![AppAction::Approve]`; `x` → empty and `app.modal == Modal::RejectFeedback { input: String::new() }`; `app.modal = Modal::None; app.awaiting_operator = false;`.
      - `s` → `app.modal == Modal::Settings`; `app.modal = Modal::None;`.
      - `i` → `matches!(app.modal, Modal::Ingest { .. })`; `app.modal = Modal::None;`.
      - with `let mode = app.config.execution_mode;`, `l` returns one `AppAction::SetMode(_)` and `app.config.execution_mode != mode`; `l` again restores `mode`.
      - `]` returns the same actions as `app.clone().activate_top_item(5)` would (compare against a clone taken before the press), and `[` likewise against `activate_top_item(4)`.
   b. `digit_keys_move_focus`: `make_app()`; `'4'` → `app.focus == Focus::LiveStream`; `'2'` → `Focus::StepsPanel`; `'5'` → `Focus::FooterMenu`; `'3'` → `Focus::StageCanvas`; `'1'` → `Focus::TopMenu`; each returns empty.
   c. `direct_keys_ignored_in_text_modals`: `make_app()`; `app.modal = Modal::RejectFeedback { input: String::new() };` press `r`, `a`, `s`: `app.modal == Modal::RejectFeedback { input: "ras".to_string() }` (the letters are typed, not run).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'fn activate_top_item(&mut self, index: usize) -> Vec<AppAction> {' crates/orrery-tui/src/app.rs && grep -Fq 'fn activate_footer_item(&mut self, index: usize) -> Vec<AppAction> {' crates/orrery-tui/src/app.rs && grep -Fq "KeyCode::Char('r') if !self.is_running() => {" crates/orrery-tui/src/app.rs && grep -Fq "KeyCode::Char(digit @ '1'..='5') => {" crates/orrery-tui/src/app.rs && test "$(grep -cE "KeyCode::Char\('(a|x|s|i|l|c|\[|\])'\) => \{" crates/orrery-tui/src/app.rs)" -eq 8 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^app::tests::(direct_keys_match_their_controls|digit_keys_move_focus|direct_keys_ignored_in_text_modals|footer_nav_skips_hidden_buttons|footer_defer_opens_reason_modal): test$')" -eq 5

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 162: Help Lists Every Key and Scrolls

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 162: the Help modal lists every key binding and scrolls with Up/Down (App::help_scroll), as Settings does

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:1984-2002 (§9.29.4, the Help sentence; binding)
  - crates/orrery-tui/src/app.rs:148 (`settings_scroll` field), 186 (`settings_scroll: 0,` in `App::new`), 553-582 (`Modal::Help` and `Modal::Settings` key handling)
  - crates/orrery-tui/src/widgets.rs:638-646 (`centered_modal_rect`), 704-712 (`Modal::Help => { render_help_modal(frame, modal_rect); }`), 905-945 (`render_settings_modal` `.scroll((app.settings_scroll, 0))`, `render_help_modal`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Esc, Enter and q still close Help. The Settings modal is unchanged.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.29.4 ' $S && grep -q 'assert_eq!(plan.steps.len(), 163);' crates/orrery-core/src/plan.rs && grep -q 'fn activate_top_item' crates/orrery-tui/src/app.rs && ! grep -q 'help_scroll' crates/orrery-tui/src/app.rs

[MUTATION_SPEC]
1. app.rs `App` — directly after the `pub settings_scroll: u16,` field insert `    pub help_scroll: u16,`, and in `App::new` directly after `            settings_scroll: 0,` insert `            help_scroll: 0,`.
2. app.rs `Modal::Help` key handling — replace its `return match key.code { .. };` with the same shape as `Modal::Settings`:
                return match key.code {
                    KeyCode::Up => {
                        self.help_scroll = self.help_scroll.saturating_sub(1);
                        Vec::new()
                    }
                    KeyCode::Down => {
                        self.help_scroll = self.help_scroll.saturating_add(1).min(500);
                        Vec::new()
                    }
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {
                        self.modal = Modal::None;
                        self.help_scroll = 0;
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
3. widgets.rs — `render_help_modal(frame, modal_rect);` → `render_help_modal(frame, app, modal_rect);`, and `fn render_help_modal(frame: &mut Frame, modal_rect: Rect) {` → `fn render_help_modal(frame: &mut Frame, app: &App, modal_rect: Rect) {`.
4. widgets.rs `render_help_modal` — replace the whole `let lines = vec![ .. ];` with these lines, in order, each `Line::from(Span::styled("<text>", primary))` except the last two, which use `dim`:
   "Tab / Shift+Tab : Cycle panel focus"
   "1-5             : Focus top, steps, stages, stream, footer"
   "Arrows          : Navigate / scroll"
   "Enter / Space   : Activate / select"
   "r               : Run"
   "Ctrl+C          : Stop the run"
   "a / x / d       : Approve / Reject / Defer the awaiting step"
   "i               : Ingest plan"
   "l               : Toggle mode (Loop / Run)"
   "c               : Cycles (Loop mode)"
   "[ / ]           : Stages - / +"
   "+ / -           : Adjust the focused count"
   "Delete          : Unassign agent"
   "s               : Settings"
   "F5              : Refresh from disk"
   "m               : Toggle mouse capture"
   "?               : Open help"
   "q               : Quit"
   "Up / Down       : Scroll this help"   (dim)
   "Esc             : Close modal"        (dim)
   and make the widget `Paragraph::new(lines).block(block).style(primary).scroll((app.help_scroll, 0))`.
5. Tests:
   a. app.rs `app::tests`, after `direct_keys_ignored_in_text_modals`: `help_scrolls_and_resets`. `make_app()`; `?` → `Modal::Help`; `Down` ×3 → `app.help_scroll == 3`; `Up` → `2`; `Esc` → `app.modal == Modal::None` and `app.help_scroll == 0`.
   b. widgets.rs `widgets::tests`, after `footer_defer_shown_only_while_awaiting`: `help_lists_new_keys`. `test_app()`, `app.modal = Modal::Help;`, `draw_app(&app, 120, 60)`; the whole buffer text (`buffer_text(&buf)`) contains `F5              : Refresh from disk` and `1-5             : Focus top, steps, stages, stream, footer`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -q 'pub help_scroll: u16,' crates/orrery-tui/src/app.rs && grep -q 'self.help_scroll = 0;' crates/orrery-tui/src/app.rs && grep -Fq 'fn render_help_modal(frame: &mut Frame, app: &App, modal_rect: Rect) {' crates/orrery-tui/src/widgets.rs && grep -Fq '.scroll((app.help_scroll, 0))' crates/orrery-tui/src/widgets.rs && grep -Fq '"F5              : Refresh from disk"' crates/orrery-tui/src/widgets.rs && grep -Fq '"a / x / d       : Approve / Reject / Defer the awaiting step"' crates/orrery-tui/src/widgets.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(app::tests::help_scrolls_and_resets|widgets::tests::help_lists_new_keys): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 163: README Documents Refresh and the Direct Keys

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 163: the README TUI keys table lists r, a, x, s, i, l, c, [ / ], 1-5 and F5, says Help scrolls, and says the TUI reloads from disk while idle and before each Run

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:2004-2005 (§9.29.5; binding)
  - README.md:81-99 (TUI keys table: the `Up` / `Down` Selector row at 89, the `q` row at 97, the `?` row at 98)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. No other README line changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.29.5 ' $S && grep -q 'assert_eq!(plan.steps.len(), 163);' crates/orrery-core/src/plan.rs && grep -q 'fn disk_stamp' crates/orrery-tui/src/bridge.rs && grep -q 'help_scroll' crates/orrery-tui/src/app.rs && ! grep -Fq '| `F5` |' README.md

[MUTATION_SPEC]
1. README.md:89 — `` `Settings` modal: scroll (`Help` does not scroll) `` → `` `Settings` and `Help` modals: scroll ``
2. README.md — directly after the `` | `?` | Open the Help modal | `` row insert these rows, in order:
| `r` | Run (when no run is in progress) |
| `a` / `x` | While a step awaits the operator: Approve, or open the `Reject Step` feedback modal |
| `s` | Open the `Settings` modal |
| `i` | Open the `Ingest` modal |
| `l` | Toggle `Mode` between `Loop` and `Run` |
| `c` | Open the `Cycles` modal (`Loop` mode) |
| `[` / `]` | Stages − / + |
| `1`–`5` | Focus `TopMenu`, `StepsPanel`, `StageCanvas`, `LiveStream`, `FooterMenu` |
| `F5` | Hard refresh: reload `project.toml`, the plan, `phase.toml` and the checkpoint from disk, and repaint the whole screen (skipped while a run is in progress) |
3. README.md — directly after the table's last row, `` | Mouse left-click / wheel | Focus and activate controls via hit-testing; … | ``, insert a blank line and this paragraph:
The TUI also reloads from disk on its own: before each Run, and every 2 seconds while no run is in progress when `project.toml`, `phase.toml`, the checkpoint or the plan file has changed. A phase started or a step reset from the CLI shows up without restarting the TUI.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -Fq '`Settings` and `Help` modals: scroll' README.md && ! grep -Fq '(`Help` does not scroll)' README.md && grep -Fq '| `F5` | Hard refresh:' README.md && grep -Fq '| `1`–`5` | Focus `TopMenu`' README.md && grep -Fq '| `r` | Run (when no run is in progress) |' README.md && grep -Fq 'every 2 seconds while no run is in progress' README.md

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

## Phase Y — modal text that fits (Steps 164–167) (BUG-0025, BUG-0027, BUG-0026)

**Phase goal (frozen until the phase review):** see the roadmap header. Design: spec §9.30 (`ORRERY_TECHNICAL_SPECIFICATION.md:2007-2026`).

- Runs **through Orrery** (`gemini-phased`, Loop mode), with `.orrery/phase.toml` listing Steps 164–167. Deferral limit `max(2, ⌈4/3⌉) = 2`.
- Step 164 must land first (four new headings break `acceptance_fixture_counts_plan_steps` until it does). 166 needs 165 (`tail_scroll`). 167 needs only 164. Each PRE_GATE checks exactly that.
- Line numbers are as of this plan's commit. Earlier steps shift them, so every item also names a unique anchor: when the lines have moved, find the anchor.
- Code steps' POST_GATE is the Base gate plus `cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80`. Marker greps avoid lines rustfmt may wrap.

### STEP 164: Step-Heading Count for Phase Y

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 164: acceptance_fixture_counts_plan_steps expects the 167 step headings this plan now has

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:2012-2013 (§9.30.1; binding)
  - crates/orrery-core/src/plan.rs:525-536 (`acceptance_fixture_counts_plan_steps`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the two lines below change.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.30.1 ' $S && test "$(grep -c '^### STEP ' STEPPED_IMPLEMENTATION_PLAN.md)" -eq 167 && grep -q 'assert_eq!(plan.steps.len(), 163);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
1. plan.rs:532 — `        assert_eq!(plan.steps.len(), 163);` → `        assert_eq!(plan.steps.len(), 167);`
2. plan.rs:534 — `        assert_eq!(numbers, (1..=163).collect::<Vec<_>>());` → `        assert_eq!(numbers, (1..=167).collect::<Vec<_>>());`
3. No new tests. The existing test is the check.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 167);' crates/orrery-core/src/plan.rs && grep -Fq 'assert_eq!(numbers, (1..=167).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs && ! grep -q '163' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 165: Reason Modals Wrap and Keep the Cursor Row

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 165: the Reject and Defer reason modals wrap the typed text and scroll to its tail (tail_scroll, from ratatui's Paragraph::line_count), so the `_` cursor row stays visible however long the reason is (BUG-0025)

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.toml
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:2007-2019 (§9.30, §9.30.2; binding)
  - Cargo.toml:24 (`ratatui = "0.30.2"`)
  - crates/orrery-tui/src/widgets.rs:10 (`use ratatui::widgets::{Block, Clear, Paragraph, Wrap};`), 14-18 (`use crate::theme::{..}`: `focused_block`), 638-647 (`centered_modal_rect`), 724-731 (`Modal::QuitConfirm`: same four `Paragraph::new(lines)` lines; NOT changed), 733-772 (`Modal::RejectFeedback { input } =>`, `Modal::DeferReason { input } =>`), 1107-1136 (test helpers `draw_app`, `buffer_text`), 1038 (`test_app`), 1676 (`help_lists_new_keys`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Cargo.lock does not change (the feature pulls in nothing new). The Ingest, CyclesEntry and QuitConfirm modals are unchanged. No other dependency line changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.30.2 ' $S && grep -q 'assert_eq!(plan.steps.len(), 167);' crates/orrery-core/src/plan.rs && ! grep -q 'fn tail_scroll' crates/orrery-tui/src/widgets.rs && ! grep -q 'unstable-rendered-line-info' Cargo.toml

[MUTATION_SPEC]
1. Cargo.toml:24 — `ratatui = "0.30.2"` → `ratatui = { version = "0.30.2", features = ["unstable-rendered-line-info"] }`
2. widgets.rs — directly before `fn centered_modal_rect(area: Rect) -> Rect {` insert:
/// Rows `paragraph` must scroll so its last wrapped row sits on the bottom
/// row of `rect` (0 when it fits). `paragraph` carries the modal's bordered
/// block, and `line_count` counts that block's two border rows too.
fn tail_scroll(paragraph: &Paragraph, rect: Rect) -> u16 {
    let rows = paragraph.line_count(rect.width.saturating_sub(2));
    u16::try_from(rows.saturating_sub(usize::from(rect.height))).unwrap_or(u16::MAX)
}

3. widgets.rs `render_modal` — in the `Modal::RejectFeedback { input } =>` arm and again in the `Modal::DeferReason { input } =>` arm (NOT in `Modal::QuitConfirm`, which has the same lines), replace
            let widget = Paragraph::new(lines)
                .block(block)
                .style(Style::default().fg(AMBER_ALERT).bg(PANEL_BG));
            frame.render_widget(widget, modal_rect);
   with
            let widget = Paragraph::new(lines)
                .block(block)
                .style(Style::default().fg(AMBER_ALERT).bg(PANEL_BG))
                .wrap(Wrap { trim: false });
            let scroll = tail_scroll(&widget, modal_rect);
            let widget = widget.scroll((scroll, 0));
            frame.render_widget(widget, modal_rect);
4. widgets.rs `widgets::tests` — directly after `help_lists_new_keys` add:
    #[test]
    fn tail_scroll_is_zero_until_text_overflows() {
        let short = Paragraph::new("short")
            .block(focused_block())
            .wrap(Wrap { trim: false });
        assert_eq!(tail_scroll(&short, Rect::new(0, 0, 40, 8)), 0);
        let long = Paragraph::new("a".repeat(380))
            .block(focused_block())
            .wrap(Wrap { trim: false });
        assert_eq!(tail_scroll(&long, Rect::new(0, 0, 40, 8)), 4);
    }

    #[test]
    fn reason_modals_wrap_and_keep_the_cursor_row() {
        let mut app = test_app();
        let long = format!("{}END", "word ".repeat(80));
        app.modal = Modal::RejectFeedback {
            input: long.clone(),
        };
        let (buf, _) = draw_app(&app, 80, 24);
        let text = buffer_text(&buf);
        assert!(text.contains("END_"), "cursor row hidden in Reject:\n{text}");
        app.modal = Modal::DeferReason { input: long };
        let (buf, _) = draw_app(&app, 80, 24);
        let text = buffer_text(&buf);
        assert!(text.contains("END_"), "cursor row hidden in Defer:\n{text}");
    }
   (380 `a`s at text width 38 wrap to 10 rows; with 2 border rows that is 12, and an 8-row rect scrolls 4.)

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fqx 'ratatui = { version = "0.30.2", features = ["unstable-rendered-line-info"] }' Cargo.toml && git diff --quiet HEAD -- Cargo.lock && grep -Fq 'fn tail_scroll(paragraph: &Paragraph, rect: Rect) -> u16 {' crates/orrery-tui/src/widgets.rs && test "$(grep -c 'let scroll = tail_scroll(&widget, modal_rect);' crates/orrery-tui/src/widgets.rs)" -eq 2 && test "$(grep -c '\.wrap(Wrap { trim: false })' crates/orrery-tui/src/widgets.rs)" -eq 5 && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^widgets::tests::(tail_scroll_is_zero_until_text_overflows|reason_modals_wrap_and_keep_the_cursor_row): test$')" -eq 2

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 166: Help and Settings Stop at Their Last Row

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 166: Help and Settings text move into help_paragraph / settings_paragraph (Help now wraps); modal_scroll_max gives their last useful scroll, and App::clamp_modal_scroll, called before every draw, caps help_scroll / settings_scroll there, so Up moves the text right after any number of Down presses (BUG-0027)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/widgets.rs
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:2020-2024 (§9.30.3; binding)
  - crates/orrery-tui/src/widgets.rs:`fn tail_scroll` (added by STEP 165), `fn centered_modal_rect`, 779-923 (`fn render_settings_modal`: from `let title = if app.warnings.is_empty() {` to the final `let widget = Paragraph::new(lines)` … `.scroll((app.settings_scroll, 0));`), 925-975 (`fn render_help_modal`: `let block = focused_block().title(" Help ");` … `.scroll((app.help_scroll, 0));`), 1107-1136 (`draw_app`, `buffer_text`), 1038 (`test_app`)
  - crates/orrery-tui/src/app.rs:150-151 (`settings_scroll`, `help_scroll`), 557-600 (`Modal::Help` / `Modal::Settings` key handling with `.min(500)`), 1108 (`pub fn keep_selection_visible(`), 1331 (`fn key`), 1403 (`make_app`), 2793 (`help_scrolls_and_resets`)
  - crates/orrery-tui/src/bridge.rs:640 (`fn compute_regions_with_selection(area: Rect, app: &mut App) -> UiLayoutRegions {`), 803-805 (it runs before every `terminal.draw`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. The Help and Settings text (every line, style and title) is unchanged; only where it is built moves. The `.min(500)` caps in app.rs stay. Existing tests are unchanged. No new dependency.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.30.3 ' $S && grep -q 'assert_eq!(plan.steps.len(), 167);' crates/orrery-core/src/plan.rs && grep -q 'fn tail_scroll(paragraph: &Paragraph, rect: Rect) -> u16 {' crates/orrery-tui/src/widgets.rs && ! grep -q 'fn modal_scroll_max' crates/orrery-tui/src/widgets.rs

[MUTATION_SPEC]
1. widgets.rs `render_settings_modal` — split it in two. Move every line of its body except the last two statements, unchanged, into a new function placed directly before it:
/// The Settings modal's text in its bordered, wrapped block, without scroll.
fn settings_paragraph(app: &App) -> Paragraph<'static> {
    <the moved lines, from `let title = if app.warnings.is_empty() {` through the last `lines.push(..)`>
    Paragraph::new(lines)
        .block(block)
        .style(primary)
        .wrap(Wrap { trim: false })
}
   and make the body of `render_settings_modal` exactly:
    let widget = settings_paragraph(app).scroll((app.settings_scroll, 0));
    frame.render_widget(widget, modal_rect);
   (Every `Span` there holds an owned `String` or a `&'static str`, so `Paragraph<'static>` holds.)
2. widgets.rs `render_help_modal` — the same split. New function directly before it:
/// The Help modal's key list in its bordered, wrapped block, without scroll.
fn help_paragraph() -> Paragraph<'static> {
    <the moved lines: `let block = focused_block().title(" Help ");`, `let primary = ..`, `let dim = ..`, and the whole `let lines = vec![ .. ];`, unchanged>
    Paragraph::new(lines)
        .block(block)
        .style(primary)
        .wrap(Wrap { trim: false })
}
   and make the body of `render_help_modal` exactly:
    let widget = help_paragraph().scroll((app.help_scroll, 0));
    frame.render_widget(widget, modal_rect);
3. widgets.rs — directly after `fn tail_scroll(..) { .. }` insert:

/// Largest useful scroll for the open Help or Settings modal in a terminal of
/// size `area`: its wrapped rows minus the rows the modal shows. 0 for any
/// other modal.
pub(crate) fn modal_scroll_max(app: &App, area: Rect) -> u16 {
    let paragraph = match app.modal {
        Modal::Help => help_paragraph(),
        Modal::Settings => settings_paragraph(app),
        _ => return 0,
    };
    tail_scroll(&paragraph, centered_modal_rect(area))
}
4. app.rs `impl App` — directly before `    pub fn keep_selection_visible(&mut self, regions: &UiLayoutRegions) {` insert:
    /// Caps the Help / Settings scroll at the last row of their text for a
    /// terminal of size `area`, so Up moves the text right after a long Down.
    pub fn clamp_modal_scroll(&mut self, area: ratatui::layout::Rect) {
        let max = crate::widgets::modal_scroll_max(self, area);
        match self.modal {
            Modal::Help => self.help_scroll = self.help_scroll.min(max),
            Modal::Settings => self.settings_scroll = self.settings_scroll.min(max),
            _ => {}
        }
    }

5. bridge.rs `compute_regions_with_selection` — as its first statement, directly after `fn compute_regions_with_selection(area: Rect, app: &mut App) -> UiLayoutRegions {`, insert:
    app.clamp_modal_scroll(area);
6. Tests:
   a. widgets.rs `widgets::tests`, at the end of the module:
    #[test]
    fn modal_scroll_max_stops_at_last_row() {
        let mut app = test_app();
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(modal_scroll_max(&app, area), 0);
        app.modal = Modal::Help;
        let max = modal_scroll_max(&app, area);
        assert!(max > 0, "Help should overflow a 12-row modal");
        assert_eq!(modal_scroll_max(&app, Rect::new(0, 0, 200, 60)), 0);
        app.help_scroll = max;
        let (buf, _) = draw_app(&app, 80, 24);
        let text = buffer_text(&buf);
        assert!(
            text.contains("Esc             : Close modal"),
            "last Help row not shown at max scroll:\n{text}"
        );
    }
   b. app.rs `app::tests`, directly after `help_scrolls_and_resets`:
    #[test]
    fn help_scroll_clamps_to_text() {
        let mut app = make_app();
        let area = ratatui::layout::Rect::new(0, 0, 80, 24);
        assert!(app.handle_key_event(key(KeyCode::Char('?'))).is_empty());
        for _ in 0..100 {
            app.handle_key_event(key(KeyCode::Down));
        }
        assert_eq!(app.help_scroll, 100);
        app.clamp_modal_scroll(area);
        let max = crate::widgets::modal_scroll_max(&app, area);
        assert!(max > 0);
        assert_eq!(app.help_scroll, max);
        app.handle_key_event(key(KeyCode::Up));
        assert_eq!(app.help_scroll, max - 1);

        app.modal = Modal::Settings;
        app.settings_scroll = 500;
        app.clamp_modal_scroll(area);
        assert_eq!(
            app.settings_scroll,
            crate::widgets::modal_scroll_max(&app, area)
        );
    }

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny check && cargo llvm-cov --workspace --locked --fail-under-lines 80 && grep -Fq 'fn settings_paragraph(app: &App) -> Paragraph<' crates/orrery-tui/src/widgets.rs && grep -Fq 'fn help_paragraph() -> Paragraph<' crates/orrery-tui/src/widgets.rs && grep -Fq 'pub(crate) fn modal_scroll_max(app: &App, area: Rect) -> u16 {' crates/orrery-tui/src/widgets.rs && grep -Fq 'let widget = help_paragraph().scroll((app.help_scroll, 0));' crates/orrery-tui/src/widgets.rs && grep -Fq 'let widget = settings_paragraph(app).scroll((app.settings_scroll, 0));' crates/orrery-tui/src/widgets.rs && test "$(grep -c '\.wrap(Wrap { trim: false })' crates/orrery-tui/src/widgets.rs)" -eq 6 && grep -Fq 'pub fn clamp_modal_scroll(&mut self, area: ratatui::layout::Rect) {' crates/orrery-tui/src/app.rs && grep -qx '    app.clamp_modal_scroll(area);' crates/orrery-tui/src/bridge.rs && test "$(cargo test -p orrery-tui --lib --locked -- --list 2>/dev/null | grep -cE '^(widgets::tests::modal_scroll_max_stops_at_last_row|app::tests::help_scroll_clamps_to_text|widgets::tests::help_lists_new_keys|widgets::tests::settings_lists_mcp_servers): test$')" -eq 4

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```

### STEP 167: README F5 Row Says Only the Reload Is Skipped

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 167: the README `F5` row says that mid-run F5 only repaints and skips the reload, matching spec §9.29.2 (BUG-0026)

[SCOPE_LOCK]
ALLOWED_FILES:
  - README.md
READ_ONLY_REFS:
  - ORRERY_TECHNICAL_SPECIFICATION.md:2025-2026 (§9.30.4; binding), 1973-1977 (§9.29.2)
  - README.md:107 (the `| `F5` | Hard refresh: …` row)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Only the one phrase below changes; no other README line changes.

[PRE_GATE]
S=ORRERY_TECHNICAL_SPECIFICATION.md && grep -q '^#### 9.30.4 ' $S && grep -q 'assert_eq!(plan.steps.len(), 167);' crates/orrery-core/src/plan.rs && grep -Fq 'repaint the whole screen (skipped while a run is in progress) |' README.md

[MUTATION_SPEC]
1. README.md:107 — in the `F5` row, `(skipped while a run is in progress)` → `(while a run is in progress it only repaints; the reload is skipped)`. The rest of the row is unchanged.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -Fq 'repaint the whole screen (while a run is in progress it only repaints; the reload is skipped) |' README.md && ! grep -Fq '(skipped while a run is in progress)' README.md && test "$(git diff HEAD --numstat -- README.md | cut -f1)" -eq 1

[HALT_INVARIANT]
Halt and report if any POST_GATE command fails after two fix attempts, if a change is needed outside ALLOWED_FILES, or if this block contradicts the spec. Never commit; never edit the spec or this plan.
```


---

## Phase Z — P0 Release Blockers, Packaging & CI Regression Gates

### STEP 168: Step-Heading Count for Phase Z

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 168: update `acceptance_fixture_counts_plan_steps` from 167 to 175 so Phase Z step headings pass workspace tests

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/plan.rs:525-540 (`acceptance_fixture_counts_plan_steps`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not alter parser logic or any other test in `plan.rs`.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 167);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: `acceptance_fixture_counts_plan_steps` passes with the 175 `### STEP ` headings now present in `STEPPED_IMPLEMENTATION_PLAN.md`.

Contract & Behavior:
  1. `crates/orrery-core/src/plan.rs` (`acceptance_fixture_counts_plan_steps`): update the expected step count from `167` to `175` and the expected step number range from `1..=167` to `1..=175`.

Must still work:
  - All other `plan.rs` tests and `completed_ids` assertions in `acceptance_fixture_counts_plan_steps`.

Drops: none

Tests:
  - `acceptance_fixture_counts_plan_steps`: parses `STEPPED_IMPLEMENTATION_PLAN.md` with marker `"### STEP "` -> `plan.steps.len() == 175` and sequential numbers `1..=175`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 175);' crates/orrery-core/src/plan.rs && grep -q 'assert_eq!(numbers, (1..=175).collect::<Vec<_>>());' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 169: Update `url` to `>=2.5.9` in `Cargo.lock` (`BUG-0030`)

* **Recommended Command:** `/goal`
* **Restaged:** 2

```text
[STEP_ID]
STEP 169: update `url` from 2.5.8 to >=2.5.9 in `Cargo.lock` to resolve RUSTSEC-2026-0592 (`BUG-0030`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - Cargo.lock
READ_ONLY_REFS:
  - deny.toml:1-38 (advisory, license, and ban policy)
  - Cargo.toml:1-45 (workspace dependencies)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Never hand-edit `Cargo.lock`; update only the `url` package via Cargo.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 175);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: `Cargo.lock` resolves `url` to version `>=2.5.9` and `cargo deny --offline --locked check` passes with zero advisory failures.

Contract & Behavior:
  1. `Cargo.lock`: update the `url` dependency using `cargo update --offline -p url` (or `cargo update -p url` if online) so `url` resolves to `>=2.5.9` (resolving `RUSTSEC-2026-0592`).
  2. Do not modify `Cargo.toml` or any crate manifests, and do not upgrade unrelated packages.

Must still work:
  - All workspace crates compile and pass tests with `--locked` and `cargo deny --offline --locked check` exits 0.

Drops: none

Tests:
  - `cargo deny --offline --locked check`: validates `Cargo.lock` against `deny.toml` -> exits 0 with no `RUSTSEC-2026-0592` advisory.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny --offline --locked check && ! grep -A2 'name = "url"' Cargo.lock | grep -q 'version = "2\.5\.8"'

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 170: Shared Loopback-Safe `reqwest` Client Builder (`BUG-0031`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 170: route inference, HTTP chat, and StreamableHttp MCP clients through a shared loopback-safe `reqwest::Client` builder (`BUG-0031`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/docker.rs
  - crates/orrery-core/src/llm.rs
  - crates/orrery-core/src/mcp.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/docker.rs:199-213 (`DockerInferenceControl::new`)
  - crates/orrery-core/src/llm.rs:678-695 (`HttpChatDriver::new`)
  - crates/orrery-core/src/mcp.rs:604-642 (`RmcpTransport::connect` `StreamableHttp` arm)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not introduce `unsafe` code (including `std::env::set_var` in tests) or `.unwrap()`/`.expect()` in non-test code.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 175);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Loopback HTTP traffic (`localhost`, `*.localhost`, `127.0.0.0/8`, `::1`) bypasses `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY` across inference control, HTTP chat, and StreamableHttp MCP transport, while non-loopback endpoints continue to respect proxy environment variables.

Contract & Behavior:
  1. `crates/orrery-core/src/lib.rs`: add:
     - `pub(crate) fn is_loopback_host(host: &str) -> bool`: returns `true` for `localhost`, `*.localhost` (case-insensitive, stripping optional trailing dot), IPv4 loopback (`127.0.0.0/8`), and IPv6 loopback (`::1` / `[::1]`); returns `false` for all other hosts.
     - `pub(crate) fn build_http_client_with_env(http_proxy: Option<&str>, https_proxy: Option<&str>, all_proxy: Option<&str>, no_proxy: Option<&str>) -> reqwest::Client`: builds a `reqwest::Client` that bypasses proxies for loopback hosts (using `is_loopback_host`) while applying `http_proxy` / `https_proxy` / `all_proxy` (respecting `no_proxy` if set) for non-loopback hosts. Falls back safely to `reqwest::Client::new()` if builder construction fails, with no `.unwrap()`/`.expect()`.
     - `pub(crate) fn build_http_client() -> reqwest::Client`: reads standard proxy env vars (`HTTP_PROXY`/`http_proxy`, `HTTPS_PROXY`/`https_proxy`, `ALL_PROXY`/`all_proxy`, `NO_PROXY`/`no_proxy`) and delegates to `build_http_client_with_env`.
  2. `crates/orrery-core/src/docker.rs`: `DockerInferenceControl::new` constructs `self.client` via `crate::build_http_client()` instead of `reqwest::Client::new()`.
  3. `crates/orrery-core/src/llm.rs`: `HttpChatDriver::new` constructs `self.client` via `crate::build_http_client()` instead of `reqwest::Client::new()`.
  4. `crates/orrery-core/src/mcp.rs`: `RmcpTransport::connect` (`StreamableHttp` arm) constructs the transport with `rmcp::transport::StreamableHttpClientTransport::with_client(crate::build_http_client(), cfg)` instead of `from_config(cfg)`.

Must still work:
  - `DockerInferenceControl::new` and `HttpChatDriver::new` public signatures remain unchanged (`-> Self`).
  - Existing HTTP unit tests (`send_timeout_is_agent_error`, `stalled_stream_is_agent_error`, `external_server_never_started`) and `RmcpTransport` bearer-header wiring continue to pass.

Drops: none

Tests:
  - `loopback_host_detection` (`crates/orrery-core/src/lib.rs`): calls `is_loopback_host` on `"localhost"`, `"LOCALHOST"`, `"api.localhost"`, `"127.0.0.1"`, `"127.0.0.2"`, `"::1"`, `"[::1]"` -> `true`; and on `"example.com"`, `"192.0.2.1"`, `"10.0.0.1"`, `""` -> `false`.
  - `http_client_bypasses_proxy_for_loopback` (`crates/orrery-core/src/lib.rs`): binds a `tokio::net::TcpListener` on `127.0.0.1:0` responding `HTTP/1.1 200 OK`, constructs a client via `build_http_client_with_env(Some("http://192.0.2.1:9"), Some("http://192.0.2.1:9"), Some("http://192.0.2.1:9"), None)`, sends `GET http://127.0.0.1:<port>/health` -> receives `200 OK` directly without hitting the unreachable proxy.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'pub(crate) fn build_http_client()' crates/orrery-core/src/lib.rs && grep -q 'crate::build_http_client()' crates/orrery-core/src/docker.rs && grep -q 'crate::build_http_client()' crates/orrery-core/src/llm.rs && grep -q 'StreamableHttpClientTransport::with_client(crate::build_http_client()' crates/orrery-core/src/mcp.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^tests::(loopback_host_detection|http_client_bypasses_proxy_for_loopback): test$')" -eq 2

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 171: Harden `CliContainerDriver` `report.toml` Read and Exit Status (`BUG-0032`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 171: harden `CliContainerDriver::run_turn` against symlink/non-regular/oversized `report.toml` and reject non-zero container exit status (`BUG-0032`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/llm.rs:1248-1380 (`CliContainerDriver::run_turn`)
  - crates/orrery-core/src/docker.rs:715-719 (`mounts_for` `/orrery/out` RW mount)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not add external crates (e.g. `libc`) or `unsafe` code.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 175);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Untrusted `AgentCli` containers cannot read arbitrary host files via symlinks, hang/OOM the host via special files or oversized `report.toml`, leak host paths in retry prompts, or succeed after exiting with a non-zero status code.

Contract & Behavior:
  1. `crates/orrery-core/src/llm.rs`: define `const MAX_CLI_REPORT_BYTES: u64 = 1024 * 1024;` (1 MiB).
  2. Exit status check in `CliContainerDriver::run_turn`: inspect `let exit_status = exit_res?;`. If `exit_status != 0`, remove any leftover `report_path` (best-effort) and immediately return `Err(Error::Agent { agent_id: inv.agent.agent_id.clone(), message: format!("container exited with status {exit_status}") })` without reading `report.toml` or retrying.
  3. Bounded, symlink-safe `report.toml` reader helper in `llm.rs`:
     - Inspect `std::fs::symlink_metadata(&report_path)`.
     - If `NotFound`, return `Error::Report` referencing only `CLI_REPORT_PATH` (never the host path).
     - If `meta.file_type().is_symlink()` or `!meta.file_type().is_file()`, return `Error::Report` referencing `CLI_REPORT_PATH` and stating it must be a regular file (never opening the path or following symlinks).
     - If `meta.len() > MAX_CLI_REPORT_BYTES`, return `Error::Report` referencing `CLI_REPORT_PATH` and stating it exceeds the size limit.
     - Open the file, re-check `file.metadata()` is a regular file, read at most `MAX_CLI_REPORT_BYTES + 1` bytes via `Read::take`, reject if read length exceeds `MAX_CLI_REPORT_BYTES`, and convert to UTF-8 returning `Error::Report` on invalid UTF-8.
  4. TOML parse errors: return `Error::Report` referencing `CLI_REPORT_PATH` without including the host filesystem path or echoing raw secret/file contents into the retry prompt.

Must still work:
  - Existing `CliContainerDriver` tests: normal exit-0 report return, missing-report retry (2 attempts max), invalid-TOML retry, timeout removal, `.orrery` mask directory, and streamed output decoding.

Drops: none

Tests:
  - `cli_container_rejects_symlink_report`: mock container creates a symlink at `out/report.toml` pointing to a separate file containing a sentinel string -> `run_turn` returns `Err(Error::Report { .. })` and neither the error nor any retry prompt contains the sentinel string or the host path.
  - `cli_container_rejects_non_regular_report`: mock container creates a directory at `out/report.toml` -> `run_turn` returns `Err(Error::Report { .. })` stating it must be a regular file.
  - `cli_container_rejects_oversized_report`: mock container writes `MAX_CLI_REPORT_BYTES as usize + 1` bytes to `out/report.toml` -> `run_turn` returns `Err(Error::Report { .. })` mentioning size limit.
  - `cli_container_rejects_nonzero_exit_status`: mock container writes a valid `report.toml` but returns exit status `1` -> `run_turn` returns `Err(Error::Agent { .. })` mentioning status `1` after a single container run (no retry).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'MAX_CLI_REPORT_BYTES' crates/orrery-core/src/llm.rs && grep -q 'symlink_metadata' crates/orrery-core/src/llm.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^llm::tests::(cli_container_rejects_symlink_report|cli_container_rejects_non_regular_report|cli_container_rejects_oversized_report|cli_container_rejects_nonzero_exit_status): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 172: Add `xox` Slack Redaction and Pre-Prefix Boundary Checks (`BUG-0033`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 172: add `xox` Slack token redaction, pre-prefix alphanumeric boundary checks, and `SecretRedactor::register` deduplication (`BUG-0033`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/security.rs
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/security.rs:161-240 (`SecretRedactor`, `redact_prefixed`)
  - crates/orrery-core/src/config.rs:21 (`EMBEDDED_SECRET_PATTERNS`), 1626-1636 (`secret_token_match`), 1813-1824 (`check_no_embedded_secret`)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not weaken any existing secret pattern or length threshold.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 175);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: `SecretRedactor` redacts Slack `xox` tokens, avoids corrupting ordinary words containing `sk-`/`xox` mid-word, deduplicates registered secrets, and `config::check_no_embedded_secret` uses the same pre-prefix boundary check so valid IDs like `task-1`, `disk-check`, and `flask-api` are accepted.

Contract & Behavior:
  1. `crates/orrery-core/src/security.rs`:
     - `SecretRedactor::register`: skip pushing if an identical secret (`s.expose() == secret.expose()`) is already stored in `self.secrets`.
     - `SecretRedactor::redact`: add `"xox"` redaction via `redact_prefixed(&out, "xox", 8, |c| c.is_ascii_alphanumeric() || c == '-')`.
     - `redact_prefixed`: only treat a prefix match at byte index `idx` as a secret candidate if `idx == 0` or the character immediately preceding `idx` is NOT ASCII alphanumeric (`!prev.is_ascii_alphanumeric()`). When a match is skipped due to a preceding alphanumeric character, keep the prefix verbatim and continue scanning the remainder of the string so subsequent valid tokens in the same string are still redacted.
  2. `crates/orrery-core/src/config.rs`:
     - `check_no_embedded_secret(field, value)`: use `secret_token_match(value)` (which enforces `idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric()`) instead of raw `value.contains(pattern)`.

Must still work:
  - All existing `security::tests::*` (`redacts_bearer_token`, `redacts_sk_key_at_min_length`, `redacts_google_key`, `redacts_github_token`, `multiple_matches_in_one_line`, `plain_text_unchanged`) and existing `config::tests::*` embedded-secret rejections.

Drops: none

Tests:
  - `redacts_slack_xox_token` (`crates/orrery-core/src/security.rs`): `SecretRedactor::new().redact("token=xoxb-1234567890-abc")` -> `"token=[REDACTED]"`; `"xox-1234"` (below 8 chars after `xox`) -> unchanged.
  - `prefixed_redaction_respects_alphanumeric_boundary` (`crates/orrery-core/src/security.rs`): `"task-completed disk-check flask-api risk-analysis"` -> unchanged; `"task-completed key=sk-12345678 and xoxb-1234567890"` -> `"task-completed key=[REDACTED] and [REDACTED]"`; `"prefixxoxb-1234567890"` -> unchanged.
  - `register_deduplicates_identical_secrets` (`crates/orrery-core/src/security.rs`): registering `"s3cr3t-value-xyz"` three times keeps only one entry in `redactor.secrets` and still redacts `"s3cr3t-value-xyz"`.
  - `embedded_secret_check_allows_alphanumeric_prefix_words` (`crates/orrery-core/src/config.rs`): `check_no_embedded_secret` accepts `"task-1"`, `"disk-check"`, `"flask-api"` and rejects `"sk-12345678"`, `"key=sk-12345678"`, `"xoxb-1234567890"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q '"xox"' crates/orrery-core/src/security.rs && grep -q 'secret_token_match(value)' crates/orrery-core/src/config.rs && test "$(cargo test -p orrery-core --lib --locked -- --list 2>/dev/null | grep -cE '^(security::tests::(redacts_slack_xox_token|prefixed_redaction_respects_alphanumeric_boundary|register_deduplicates_identical_secrets)|config::tests::embedded_secret_check_allows_alphanumeric_prefix_words): test$')" -eq 4

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 173: Root License Files, Crate Metadata, Release Profile, Toolchain & `.gitignore` (`TASK-0085`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 173: add `LICENSE-MIT`, `LICENSE-APACHE`, workspace/crate package metadata, `[profile.release]`, `rust-toolchain.toml`, and `.agents/` in `.gitignore` (`TASK-0085`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - LICENSE-MIT (NEW)
  - LICENSE-APACHE (NEW)
  - rust-toolchain.toml (NEW)
  - .gitignore
  - Cargo.toml
  - crates/orrery-core/Cargo.toml
  - crates/orrery-tui/Cargo.toml
  - crates/orrery-cli/Cargo.toml
READ_ONLY_REFS:
  - Cargo.toml:1-45 (workspace package and lints)
  - .gitignore:1-11
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not add, remove, or change any dependency versions or touch `Cargo.lock`.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 175);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Repository and workspace manifests carry complete MIT/Apache-2.0 license files, package metadata, release build profile, pinned Rust toolchain file, and `.agents/` gitignore rule.

Contract & Behavior:
  1. `LICENSE-MIT` (NEW) and `LICENSE-APACHE` (NEW): add standard MIT License and Apache License, Version 2.0 texts at repository root matching `license = "MIT OR Apache-2.0"`.
  2. `rust-toolchain.toml` (NEW): pin `channel = "1.99.1"` with `components = ["rustfmt", "clippy"]`.
  3. `.gitignore`: add `.agents/` entry.
  4. Root `Cargo.toml`:
     - Under `[workspace.package]`, add `authors = ["Orrery Contributors"]`, `repository = "https://github.com/TheInfoMoose/Orrery"`, `homepage = "https://github.com/TheInfoMoose/Orrery"`, `documentation = "https://github.com/TheInfoMoose/Orrery"`, `readme = "README.md"`, `keywords = ["llm", "agents", "workflow", "tui", "mcp"]`, `categories = ["command-line-utilities", "development-tools"]`.
     - Add `[profile.release]` with `strip = true` and `lto = "thin"`.
  5. `crates/orrery-core/Cargo.toml`, `crates/orrery-tui/Cargo.toml`, `crates/orrery-cli/Cargo.toml`: inherit `authors.workspace = true`, `repository.workspace = true`, `homepage.workspace = true`, `documentation.workspace = true`, `readme.workspace = true`, `keywords.workspace = true`, `categories.workspace = true`, and add a concise plain-technical `description = "..."` to each crate.

Must still work:
  - All `--locked` cargo commands and `cargo build --release --workspace --locked` succeed without modifying `Cargo.lock`.

Drops: none

Tests:
  - `cargo build --release --workspace --locked`: compiles all workspace crates with the new `[profile.release]` and metadata -> exits 0.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo build --release --workspace --locked && test -f LICENSE-MIT && test -f LICENSE-APACHE && test -f rust-toolchain.toml && grep -qx '\.agents/' .gitignore && grep -q '^\[profile\.release\]' Cargo.toml && grep -q '^description = ' crates/orrery-core/Cargo.toml && grep -q '^description = ' crates/orrery-tui/Cargo.toml && grep -q '^description = ' crates/orrery-cli/Cargo.toml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 174: Add `#[command(version)]` and `about` to CLI Parser (`TASK-0086`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 174: enable `#[command(version, about)]` on `Cli` so `orrery --version` and `orrery --help` report package metadata (`TASK-0086`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/args.rs
  - crates/orrery-cli/tests/cli_smoke.rs
READ_ONLY_REFS:
  - crates/orrery-cli/src/args.rs:8-17 (`Cli` parser definition)
  - crates/orrery-cli/Cargo.toml:1-12 (`description`, `version`)
  - crates/orrery-cli/tests/cli_smoke.rs:1-77
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not alter any subcommand flags or argument parsing semantics.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 175);' crates/orrery-core/src/plan.rs && grep -q '^description = ' crates/orrery-cli/Cargo.toml

[MUTATION_SPEC]
Goal: Running `orrery --version` or `orrery -V` prints `orrery <version>` and exits 0, and `orrery --help` includes the crate's `about` description.

Contract & Behavior:
  1. `crates/orrery-cli/src/args.rs`: update the `Cli` attribute from `#[command(name = "orrery")]` to `#[command(name = "orrery", version, about)]`.

Must still work:
  - All existing CLI argument parsing tests in `crates/orrery-cli/src/args.rs` and `init_ingest_show_status_exit_zero` in `crates/orrery-cli/tests/cli_smoke.rs`.

Drops: none

Tests:
  - `version_flag_prints_package_version` (`crates/orrery-cli/tests/cli_smoke.rs`): executes `orrery --version` -> exits 0 and stdout contains `"orrery"` and `env!("CARGO_PKG_VERSION")`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'command(name = "orrery", version, about)' crates/orrery-cli/src/args.rs && test "$(cargo test -p orrery-cli --test cli_smoke --locked -- --list 2>/dev/null | grep -cE '^version_flag_prints_package_version: test$')" -eq 1

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 175: Upgrade CI Workflow with `cargo deny`, `llvm-cov`, `live-backends`, and `--release` (`TASK-0087`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 175: add `cargo deny`, `live-backends` compile check, `cargo llvm-cov` 80% floor, and `--release` build to `.github/workflows/ci.yml` (`TASK-0087`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - .github/workflows/ci.yml
READ_ONLY_REFS:
  - .github/workflows/ci.yml:1-33
  - deny.toml:1-38
  - rust-toolchain.toml
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not weaken existing `fmt`, `clippy`, or `test` steps or lower the 80% line-coverage floor.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 175);' crates/orrery-core/src/plan.rs && ! grep -A2 'name = "url"' Cargo.lock | grep -q 'version = "2\.5\.8"' && grep -q '^\[profile\.release\]' Cargo.toml

[MUTATION_SPEC]
Goal: GitHub Actions CI continuously enforces advisory/license checks, `live-backends` compilation, the 80% workspace line-coverage floor, and release-mode compilation on every push and pull request.

Contract & Behavior:
  1. `.github/workflows/ci.yml`:
     - Ensure the Rust toolchain installation includes `llvm-tools-preview` alongside `rustfmt` and `clippy`.
     - Install `cargo-deny` and `cargo-llvm-cov` (`cargo install --locked cargo-deny cargo-llvm-cov`).
     - Keep existing `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked` steps.
     - Add steps running:
       - `cargo deny --locked check`
       - `cargo check -p orrery-core --all-targets --features live-backends --locked`
       - `cargo llvm-cov --workspace --locked --fail-under-lines 80`
       - `cargo build --release --workspace --locked`

Must still work:
  - Existing workflow triggers (`push` to `main`, `pull_request`), `permissions: contents: read`, and `concurrency` settings remain intact.

Drops: none

Tests:
  - Local verification in `POST_GATE` runs `cargo deny --offline --locked check`, `cargo check -p orrery-core --all-targets --features live-backends --locked`, `cargo llvm-cov --workspace --locked --fail-under-lines 80`, and `cargo build --release --workspace --locked` -> all exit 0.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny --offline --locked check && cargo check -p orrery-core --all-targets --features live-backends --locked && cargo llvm-cov --workspace --locked --fail-under-lines 80 && cargo build --release --workspace --locked && grep -Fq 'cargo deny --locked check' .github/workflows/ci.yml && grep -Fq 'cargo check -p orrery-core --all-targets --features live-backends --locked' .github/workflows/ci.yml && grep -Fq 'cargo llvm-cov --workspace --locked --fail-under-lines 80' .github/workflows/ci.yml && grep -Fq 'cargo build --release --workspace --locked' .github/workflows/ci.yml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase AA — Core Config Security, Engine Loading Boundaries, Deferred CI Gates & Review Test Gaps

### STEP 176: Step-Heading Count for Phase AA

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 176: update `acceptance_fixture_counts_plan_steps` for Phase AA's 181 step headings

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/plan.rs:525-545 (acceptance_fixture_counts_plan_steps)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change plan parsing logic.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: `acceptance_fixture_counts_plan_steps` reflects the 181 `### STEP ` headings in `STEPPED_IMPLEMENTATION_PLAN.md` after appending Phase AA.

Contract & Behavior:
  1. `crates/orrery-core/src/plan.rs`: update the expected step count in `acceptance_fixture_counts_plan_steps` from `175` to `181` and the expected step number range from `1..=175` to `1..=181`.

Must still work:
  - All other plan parser unit tests in `crates/orrery-core/src/plan.rs`.

Drops: none

Tests:
  - `acceptance_fixture_counts_plan_steps` (`crates/orrery-core/src/plan.rs`): parses workspace `STEPPED_IMPLEMENTATION_PLAN.md` -> `plan.steps.len() == 181` and step numbers equal `1..=181`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 181);' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 177: Upgrade CI Workflow with `cargo deny`, `llvm-cov`, `live-backends`, and `--release` (`TASK-0087`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 177: add `cargo deny`, `live-backends` compile check, `cargo llvm-cov` 80% floor, and `--release` build to `.github/workflows/ci.yml` (`TASK-0087`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - .github/workflows/ci.yml
READ_ONLY_REFS:
  - .github/workflows/ci.yml:1-33
  - deny.toml:1-38
  - rust-toolchain.toml
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not weaken existing `fmt`, `clippy`, or `test` steps or lower the 80% line-coverage floor.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 181);' crates/orrery-core/src/plan.rs && ! grep -A2 'name = "url"' Cargo.lock | grep -q 'version = "2\.5\.8"' && grep -q '^\[profile\.release\]' Cargo.toml

[MUTATION_SPEC]
Goal: GitHub Actions CI continuously enforces advisory/license checks, `live-backends` compilation, the 80% workspace line-coverage floor, and release-mode compilation on every push and pull request.

Contract & Behavior:
  1. `.github/workflows/ci.yml`:
     - Ensure the Rust toolchain installation includes `llvm-tools-preview` alongside `rustfmt` and `clippy`.
     - Install `cargo-deny` and `cargo-llvm-cov` (`cargo install --locked cargo-deny cargo-llvm-cov`).
     - Keep existing `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo test --workspace --locked` steps.
     - Add steps running:
       - `cargo deny --locked check`
       - `cargo check -p orrery-core --all-targets --features live-backends --locked`
       - `cargo llvm-cov --workspace --locked --fail-under-lines 80`
       - `cargo build --release --workspace --locked`

Must still work:
  - Existing workflow triggers (`push` to `main`, `pull_request`), `permissions: contents: read`, and `concurrency` settings remain intact.

Drops: none

Tests:
  - Local verification in `POST_GATE` runs `cargo deny --offline --locked check`, `cargo check -p orrery-core --all-targets --features live-backends --locked`, `cargo llvm-cov --workspace --locked --fail-under-lines 80`, and `cargo build --release --workspace --locked` -> all exit 0.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo deny --offline --locked check && cargo check -p orrery-core --all-targets --features live-backends --locked && cargo llvm-cov --workspace --locked --fail-under-lines 80 && cargo build --release --workspace --locked && grep -Fq 'cargo deny --locked check' .github/workflows/ci.yml && grep -Fq 'cargo check -p orrery-core --all-targets --features live-backends --locked' .github/workflows/ci.yml && grep -Fq 'cargo llvm-cov --workspace --locked --fail-under-lines 80' .github/workflows/ci.yml && grep -Fq 'cargo build --release --workspace --locked' .github/workflows/ci.yml

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 178: Non-Loopback Proxy Routing / `no_proxy` and Invalid `report.toml` Non-Leakage Tests (`TASK-0100`, `TASK-0101`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 178: add regression tests for non-loopback proxy routing / `no_proxy` (`TASK-0100`) and invalid regular-file `report.toml` non-leakage (`TASK-0101`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/lib.rs
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/lib.rs:93-128 (build_http_client_with_env)
  - crates/orrery-core/src/lib.rs:322-356 (http_client_bypasses_proxy_for_loopback)
  - crates/orrery-core/src/llm.rs:1349-1376 (CliContainerDriver::run_turn report parsing and retry prompt)
  - crates/orrery-core/src/llm.rs:3470-3510 (invalid_report_retries_with_feedback)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change production behavior in `build_http_client_with_env` or `CliContainerDriver::run_turn` unless a bug is exposed by the new tests.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 181);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Automated tests prove `build_http_client_with_env` routes non-loopback HTTP requests through the configured proxy while honoring `no_proxy`, and `CliContainerDriver::run_turn` never echoes raw contents of an invalid regular-file `report.toml` into retry prompts, `in/prompt.md`, or `Error::Report`.

Contract & Behavior:
  1. `crates/orrery-core/src/lib.rs` (`mod tests`):
     - Add `http_client_routes_non_loopback_via_proxy_and_honors_no_proxy` using a local mock HTTP proxy listener bound to `127.0.0.1:0` and reserved domain `api.example.test`.
     - With `http_proxy = Some("http://<proxy_addr>")` and `no_proxy = None`, requesting `http://api.example.test/health` hits the mock proxy and returns `200 OK` with the mock proxy's body.
     - With `http_proxy = Some("http://<proxy_addr>")` and `no_proxy = Some("api.example.test")`, requesting `http://api.example.test/health` (wrapped in a short `tokio::time::timeout` so it never hangs offline or online) does not contact the mock proxy listener.
  2. `crates/orrery-core/src/llm.rs` (`mod tests`):
     - Add `invalid_regular_report_toml_does_not_leak_raw_contents` where a mock CLI container writes an invalid regular-file `report.toml` containing a sentinel token (`RAW_SENTINEL_DO_NOT_LEAK_94821`) across attempts so both retry prompt generation and final `Error::Report` are exercised.
     - Assert `run_turn` returns `Err(Error::Report { message })`, that retry prompts contain `"Previous report was invalid"`, and that none of `message`, the recorded retry prompts, or the on-disk `in/prompt.md` contains `RAW_SENTINEL_DO_NOT_LEAK_94821`.

Must still work:
  - `http_client_bypasses_proxy_for_loopback`, `loopback_host_detection`, `invalid_report_retries_with_feedback`, and all existing tests in `lib.rs` and `llm.rs`.

Drops: none

Tests:
  - `http_client_routes_non_loopback_via_proxy_and_honors_no_proxy` (`crates/orrery-core/src/lib.rs`): local mock proxy on `127.0.0.1:0`, `GET http://api.example.test/health` without `no_proxy` -> 200 OK via proxy; with `no_proxy = Some("api.example.test")` -> proxy connection count remains unchanged.
  - `invalid_regular_report_toml_does_not_leak_raw_contents` (`crates/orrery-core/src/llm.rs`): mock CLI writes invalid TOML containing `RAW_SENTINEL_DO_NOT_LEAK_94821` -> `Err(Error::Report { message })`, retry prompt has `"Previous report was invalid"`, and sentinel is absent from `message`, retry prompts, and `in/prompt.md`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn http_client_routes_non_loopback_via_proxy_and_honors_no_proxy' crates/orrery-core/src/lib.rs && grep -q 'fn invalid_regular_report_toml_does_not_leak_raw_contents' crates/orrery-core/src/llm.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 179: Enforce Symlink Containment in `ConfigStore` (`BUG-0038`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 179: enforce symlink containment anchored to `.orrery/` and `global_dir` in `load_skill`, profiles, roles, and `sorted_toml_entries` (`BUG-0038`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/config.rs:1911-1960 (resolve_safe_within_dir)
  - crates/orrery-core/src/config.rs:2140-2372 (load_roles, load_role_rules, load_skill, load_profile, save_profile, list_profiles, save_role, remove_role)
  - crates/orrery-core/src/config.rs:2373-2425 (load_agents, save_agent, remove_agent)
  - crates/orrery-core/src/config.rs:2743-2875 (sorted_toml_entries, read_single_role, read_roles_from_dir, read_agents_from_dir)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change public method signatures of `ConfigStore`.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 181);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Every `ConfigStore` read, write, and directory listing for skills, profiles, roles, and agents rejects symlink escapes and broken symlinks with `Error::PathTraversal`, anchored to `.orrery/` (project) or `global_dir` (global) rather than subdirectories.

Contract & Behavior:
  1. `ConfigStore::load_skill`:
     - Anchor containment checks to `self.orrery_dir()` (for `skills/<name>.md`) and `global_dir` (for `skills/<name>.md`) using `resolve_safe_within_dir` whenever the base directory exists.
     - If `.orrery/skills` or `.orrery/skills/<name>.md` is a symlink escaping `.orrery/` or a broken symlink, return `Err(Error::PathTraversal { .. })` immediately (never silently fall back to global). Same for `global_dir/skills` and `global_dir/skills/<name>.md`.
     - Missing regular skill files still fall back from project to global and otherwise return `Error::Validation { field: "skills", .. }`.
  2. `ConfigStore::load_profile`, `save_profile`, `list_profiles`:
     - Anchor containment to `global_dir` for `profiles` and `profiles/<name>.toml` using `resolve_safe_within_dir`.
     - Reject symlinked `profiles/` escaping `global_dir`, escaping or broken `<name>.toml` symlinks on load/save/list with `Err(Error::PathTraversal { .. })`.
     - Missing `global_dir` or missing non-symlink `<name>.toml` preserves existing `Error::Validation { field: "profile", .. }` on `load_profile` and `Ok(Vec::new())` on `list_profiles`.
  3. `ConfigStore::sorted_toml_entries`, `read_single_role`, `read_roles_from_dir`, `read_agents_from_dir`:
     - Anchor directory and entry containment to the parent config root (`base_dir`: `.orrery/` or `global_dir`), not to `roles/` or `agents/` alone.
     - If `roles/` or `agents/` itself is a symlink escaping `base_dir` or a broken symlink, return `Err(Error::PathTraversal { .. })`. If `roles/` or `agents/` does not exist (and is not a symlink), return `Ok(Vec::new())`.
     - `read_single_role` validates both the role `.toml` and its `rules_file` remain contained within `roles_dir` AND `base_dir`.
  4. `ConfigStore::load_role_rules`:
     - Stop using bare `Path::exists()` to decide whether a project or global role file exists.
     - Check `.orrery/roles/<role_id>.toml` anchored to `.orrery/` (and `global_dir/roles/<role_id>.toml` anchored to `global_dir`) so a broken or escaping symlink on `roles/`, `<role_id>.toml`, or `rules_file` fails immediately with `Err(Error::PathTraversal { .. })` instead of silently falling back to global or returning `NotFound`.
  5. `ConfigStore::save_role`, `remove_role`, `save_agent`, `remove_agent`:
     - Anchor `roles/` and `agents/` resolution to `self.orrery_dir()` so symlinked `roles/` or `agents/` directories escaping `.orrery/` are rejected with `Err(Error::PathTraversal { .. })`.

Must still work:
  - Normal project/global layering for roles, agents, skills, and profiles when `.orrery/` or `global_dir` or their subdirectories do not yet exist.
  - All existing `ConfigStore` tests including `config_store_rejects_parent_traversal_and_symlink_escapes`.

Drops: none

Tests:
  - `load_skill_rejects_symlink_escape_and_broken_symlink` (`crates/orrery-core/src/config.rs`, `#[cfg(unix)]`): symlinked `.orrery/skills/<name>.md` pointing outside `.orrery/`, symlinked `.orrery/skills/` dir pointing outside, and broken project skill symlink (even when a valid global skill of the same name exists) -> all return `Err(Error::PathTraversal { .. })`.
  - `profiles_reject_symlink_escapes` (`crates/orrery-core/src/config.rs`, `#[cfg(unix)]`): symlinked `profiles/<name>.toml` and symlinked `profiles/` directory escaping `global_dir` -> `load_profile`, `save_profile`, and `list_profiles` return `Err(Error::PathTraversal { .. })`.
  - `symlinked_roles_and_agents_dirs_rejected` (`crates/orrery-core/src/config.rs`, `#[cfg(unix)]`): `.orrery/roles` and `.orrery/agents` symlinked to a directory outside `.orrery/` containing valid `.toml` files -> `load_roles` and `load_agents` return `Err(Error::PathTraversal { .. })`.
  - `load_role_rules_rejects_broken_project_symlink_without_fallback` (`crates/orrery-core/src/config.rs`, `#[cfg(unix)]`): valid global role exists and `.orrery/roles/<role_id>.toml` is a broken symlink -> `load_role_rules` returns `Err(Error::PathTraversal { .. })` rather than falling back to the global role.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn load_skill_rejects_symlink_escape_and_broken_symlink' crates/orrery-core/src/config.rs && grep -q 'fn profiles_reject_symlink_escapes' crates/orrery-core/src/config.rs && grep -q 'fn symlinked_roles_and_agents_dirs_rejected' crates/orrery-core/src/config.rs && grep -q 'fn load_role_rules_rejects_broken_project_symlink_without_fallback' crates/orrery-core/src/config.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 180: Tighten `AgentConfig` and `McpServerConfig` Validation (`BUG-0039`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 180: enforce HTTP/HTTPS URL schemes, finite temperatures, safe `secret_env` characters, and MCP embedded-secret checks in `AgentConfig::validate` and `McpServerConfig::validate` (`BUG-0039`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/config.rs:983-1215 (AgentBackend, AgentConfig::validate_no_embedded_secrets, AgentConfig::validate)
  - crates/orrery-core/src/config.rs:1359-1381 (InferenceConfig::validate URL scheme check)
  - crates/orrery-core/src/config.rs:1495-1577 (McpServerConfig::validate, McpServersFile::validate)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change serialized TOML field names or relax existing validation rules.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 181);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Invalid URL schemes, non-finite temperatures, unsafe `secret_env` names, and embedded secrets in MCP server configs are rejected at config validation time with `Error::Validation` or `Error::Security`.

Contract & Behavior:
  1. `AgentConfig::validate` (`crates/orrery-core/src/config.rs`):
     - `AgentBackend::LocalModel` and `AgentBackend::CloudApi`: require `temperature.is_finite()`, returning `Err(Error::Validation { field: "backend.temperature", .. })` for `NaN`, `+inf`, or `-inf`.
     - `AgentBackend::CloudApi`: require `endpoint_url` to start with `http://` or `https://` with a non-empty remainder after the scheme, returning `Err(Error::Validation { field: "backend.endpoint_url", .. })` otherwise (matching `InferenceConfig::validate`).
     - `AgentBackend::AgentCli`: when `secret_env` is `Some(env_name)` (with all 3 secret fields present), reject any `env_name` containing `'='`, `'\0'`, or any whitespace character (`c.is_whitespace()`), returning `Err(Error::Validation { field: "backend.secret_env", .. })`.
  2. `McpServerConfig::validate` (`crates/orrery-core/src/config.rs`):
     - Check all string fields for embedded secrets via `check_no_embedded_secret`: `server_id`, `Stdio { command, args }`, `StreamableHttp { endpoint_url, keychain_service, keychain_account }`, and `write_tools[i].tool` / `write_tools[i].path_args[j]` (returning `Err(Error::Security { .. })` when an embedded secret is detected).
     - `McpTransportConfig::StreamableHttp`: require `endpoint_url` to start with `http://` or `https://` with a non-empty remainder after the scheme, returning `Err(Error::Validation { field: "transport.endpoint_url", .. })` otherwise.

Must still work:
  - All valid `LocalModel`, `AgentCli`, `CloudApi`, `Stdio`, and `StreamableHttp` configurations across the workspace test suite.

Drops: none

Tests:
  - `agent_config_rejects_bad_url_scheme_non_finite_temp_and_bad_secret_env` (`crates/orrery-core/src/config.rs`): tests `CloudApi` with `file:///etc/passwd` / `ftp://example.com` / `http://`, `LocalModel` and `CloudApi` with `f64::NAN`, `f64::INFINITY`, `f64::NEG_INFINITY`, and `AgentCli` with `secret_env` containing `=`, `\0`, or space -> each returns `Err(Error::Validation { .. })` with the expected field name.
  - `mcp_server_config_rejects_bad_url_scheme_and_embedded_secrets` (`crates/orrery-core/src/config.rs`): tests `StreamableHttp` with `file:///tmp/mcp` / `ftp://example.com` -> `Err(Error::Validation { field: "transport.endpoint_url", .. })`; tests `Stdio` args and `StreamableHttp` `endpoint_url` containing `sk-ABCDEFGH12345678` -> `Err(Error::Security { .. })`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn agent_config_rejects_bad_url_scheme_non_finite_temp_and_bad_secret_env' crates/orrery-core/src/config.rs && grep -q 'fn mcp_server_config_rejects_bad_url_scheme_and_embedded_secrets' crates/orrery-core/src/config.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 181: Scope `build_engine` Loading to Active Stages & Validate `gate_tools`/`hooks` Server IDs (`BUG-0050`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 181: scope `build_engine` role-rule/skill, MCP-tool, and keychain loading to active `project.stages` and validate `gate_tools`/`hooks` MCP server IDs (`BUG-0050`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/engine.rs:2303-2493 (referenced_mcp_servers, build_engine)
  - crates/orrery-core/src/engine.rs:6058-6225 (build_engine tests)
  - crates/orrery-core/src/engine.rs:7065-7098 (build_engine_warns_on_unreadable_keychain)
  - crates/orrery-core/src/engine.rs:7395-7437 (build_engine_includes_role_skills)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change `build_engine`'s signature or `WorkflowEngine::new`.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 181);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: `build_engine` loads role rules, skills, keychain entries, and validates `allowed_mcp_tools` only for roles and agents referenced in `project.stages`, and rejects unknown MCP server IDs referenced in `project.gate_tools` or `project.hooks` with `Error::Validation`.

Contract & Behavior:
  1. Active role scoping in `build_engine` (`crates/orrery-core/src/engine.rs`):
     - Collect the set of role IDs referenced by `project.stages`.
     - Only load `store.load_role_rules(&role.role_id)` and `store.load_skill(name)` into `role_rules` for roles in that active set. An unreferenced global/project role with a missing skill or broken rules file must not block `build_engine`.
     - Only validate `role.allowed_mcp_tools` server existence against `servers` for roles in that active set.
  2. Active agent keychain scoping in `build_engine`:
     - Only call `backends.secrets.get(service, account)` for agents that are assigned to at least one stage in `project.stages` (`on_stage`). Do not query `backends.secrets` at all for unreferenced global/project agents.
  3. `project.gate_tools` and `project.hooks` server validation in `build_engine`:
     - For every entry in `project.gate_tools` with `<server_id>:<tool>`, if `server_id` is not present in `servers`, return `Err(Error::Validation { field: "gate_tools", message: ... })` naming `server_id`.
     - For every configured hook in `project.hooks` (`on_step_start`, `on_step_pass`, `on_step_retry`, `on_halt`, `on_step_defer`) whose `tool` has `<server_id>:<tool>`, if `server_id` is not present in `servers`, return `Err(Error::Validation { field: "hooks", message: ... })` naming `server_id`.

Must still work:
  - `build_engine_from_initialized_project`, `build_engine_registers_secrets_with_redactor`, `build_engine_warns_on_unreadable_keychain`, `build_engine_includes_role_skills`, `build_engine_unknown_mcp_server_errors`, and `referenced_servers_from_stages_gates_hooks`.

Drops: none

Tests:
  - `build_engine_ignores_unreferenced_roles_and_agents` (`crates/orrery-core/src/engine.rs`): configures an unreferenced role with a missing skill and an unknown MCP server in `allowed_mcp_tools`, plus an unreferenced `CloudApi` agent backed by a spy `SecretStore` that records/fails on `get()` for its `(service, account)` -> `build_engine` succeeds and never queries the unreferenced agent's keychain entry.
  - `build_engine_rejects_unknown_gate_and_hook_mcp_servers` (`crates/orrery-core/src/engine.rs`): sets `project.gate_tools` to `["missing_gate_srv:check"]` -> `build_engine` returns `Err(Error::Validation { field: "gate_tools", .. })`; clears `gate_tools` and sets `project.hooks.on_step_pass` to `missing_hook_srv:notify` -> `build_engine` returns `Err(Error::Validation { field: "hooks", .. })`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn build_engine_ignores_unreferenced_roles_and_agents' crates/orrery-core/src/engine.rs && grep -q 'fn build_engine_rejects_unknown_gate_and_hook_mcp_servers' crates/orrery-core/src/engine.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 182: Step-Heading Count for Phase AB

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 182: update `acceptance_fixture_counts_plan_steps` in `crates/orrery-core/src/plan.rs` to match the 187 step headings in `STEPPED_IMPLEMENTATION_PLAN.md`

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/plan.rs:525-540 (acceptance_fixture_counts_plan_steps)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change plan parsing logic.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: `acceptance_fixture_counts_plan_steps` passes against the updated `STEPPED_IMPLEMENTATION_PLAN.md` containing 187 `### STEP ` headings (Steps 1..=187).

Contract & Behavior:
  1. `crates/orrery-core/src/plan.rs` (`acceptance_fixture_counts_plan_steps`):
     - Update the expected step count from `181` to `187`.
     - Update the expected sequential numbers range from `1..=181` to `1..=187`.

Must still work:
  - All other assertions in `acceptance_fixture_counts_plan_steps` (`step.id == step.number.to_string()`, `plan.steps[5].title.starts_with("6: ")`, `completed_ids` checks) and all other `plan.rs` tests.

Drops: none

Tests:
  - `acceptance_fixture_counts_plan_steps` (`crates/orrery-core/src/plan.rs`): parses `STEPPED_IMPLEMENTATION_PLAN.md` with `"### STEP "` -> `plan.steps.len() == 187` and `numbers == (1..=187).collect::<Vec<_>>()`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 187);' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 183: Scope `build_engine` Loading to Active Stages & Validate `gate_tools`/`hooks` Server IDs (`BUG-0050`, `TASK-0108`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 183: scope `build_engine` role-rule/skill, MCP-tool, and keychain loading to active `project.stages`, validate `gate_tools`/`hooks` MCP server IDs (`BUG-0050`), and assign `cloud-helper` to a stage in `logs_tail_shows_redacted_lines` (`TASK-0108`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/engine.rs:2303-2493 (referenced_mcp_servers, build_engine)
  - crates/orrery-core/src/engine.rs:6058-6225 (build_engine tests)
  - crates/orrery-core/src/engine.rs:7065-7098 (build_engine_warns_on_unreadable_keychain)
  - crates/orrery-core/src/engine.rs:7395-7437 (build_engine_includes_role_skills)
  - crates/orrery-cli/src/commands.rs:3885-3950 (logs_tail_shows_redacted_lines)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change `build_engine`'s signature or `WorkflowEngine::new`.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 187);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: `build_engine` loads role rules, skills, keychain entries, and validates `allowed_mcp_tools` only for roles and agents referenced in `project.stages`, rejects unknown MCP server IDs referenced in `project.gate_tools` or `project.hooks` with `Error::Validation`, and CLI redaction test `logs_tail_shows_redacted_lines` assigns its `cloud-helper` agent to an active stage.

Contract & Behavior:
  1. Active role scoping in `build_engine` (`crates/orrery-core/src/engine.rs`):
     - Collect the set of role IDs referenced by `project.stages`.
     - Only load `store.load_role_rules(&role.role_id)` and `store.load_skill(name)` into `role_rules` for roles in that active set. An unreferenced global/project role with a missing skill or broken rules file must not block `build_engine`.
     - Only validate `role.allowed_mcp_tools` server existence against `servers` for roles in that active set.
  2. Active agent keychain scoping in `build_engine` (`crates/orrery-core/src/engine.rs`):
     - Only call `backends.secrets.get(service, account)` for agents that are assigned to at least one stage in `project.stages` (`on_stage`). Do not query `backends.secrets` at all for unreferenced global/project agents.
  3. `project.gate_tools` and `project.hooks` server validation in `build_engine` (`crates/orrery-core/src/engine.rs`):
     - For every entry in `project.gate_tools` with `<server_id>:<tool>`, if `server_id` is not present in `servers`, return `Err(Error::Validation { field: "gate_tools", message: ... })` naming `server_id`.
     - For every configured hook in `project.hooks` (`on_step_start`, `on_step_pass`, `on_step_retry`, `on_halt`, `on_step_defer`) whose `tool` has `<server_id>:<tool>`, if `server_id` is not present in `servers`, return `Err(Error::Validation { field: "hooks", message: ... })` naming `server_id`.
  4. CLI test fixture update (`crates/orrery-cli/src/commands.rs`, `logs_tail_shows_redacted_lines`):
     - After registering `"cloud-helper"` via `AgentCmd::AddCloud`, assign `"cloud-helper"` to an active stage in `project.stages` (e.g., via `Command::Stage` assign on stage 1) so `build_engine` queries its keychain entry and registers `raw_secret` with `SecretRedactor`.

Must still work:
  - `build_engine_from_initialized_project`, `build_engine_registers_secrets_with_redactor`, `build_engine_warns_on_unreadable_keychain`, `build_engine_includes_role_skills`, `build_engine_unknown_mcp_server_errors`, `referenced_servers_from_stages_gates_hooks`, and `commands::tests::logs_tail_shows_redacted_lines`.

Drops: none

Tests:
  - `build_engine_ignores_unreferenced_roles_and_agents` (`crates/orrery-core/src/engine.rs`): configures an unreferenced role with a missing skill and an unknown MCP server in `allowed_mcp_tools`, plus an unreferenced `CloudApi` agent backed by a spy `SecretStore` that records/fails on `get()` for its `(service, account)` -> `build_engine` succeeds and never queries the unreferenced agent's keychain entry.
  - `build_engine_rejects_unknown_gate_and_hook_mcp_servers` (`crates/orrery-core/src/engine.rs`): sets `project.gate_tools` to `["missing_gate_srv:check"]` -> `build_engine` returns `Err(Error::Validation { field: "gate_tools", .. })`; clears `gate_tools` and sets `project.hooks.on_step_pass` to `missing_hook_srv:notify` -> `build_engine` returns `Err(Error::Validation { field: "hooks", .. })`.
  - `logs_tail_shows_redacted_lines` (`crates/orrery-cli/src/commands.rs`): assigns `"cloud-helper"` to an active stage, runs, and asserts `orrery logs --tail 5` redacts `raw_secret` as `[REDACTED]`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn build_engine_ignores_unreferenced_roles_and_agents' crates/orrery-core/src/engine.rs && grep -q 'fn build_engine_rejects_unknown_gate_and_hook_mcp_servers' crates/orrery-core/src/engine.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 184: Persist `EnginePhase::Done` on Queue Completion & Fix Sole/Trailing User and Loop Deferral Outcomes (`BUG-0034`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 184: persist `EnginePhase::Done` on queue completion and return accurate `RunOutcome` values for sole/trailing `StepKind::User` approval and all-deferred `ExecutionMode::Loop` runs (`BUG-0034`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/engine.rs:390-530 (run, run_with_deferrals, run_steps)
  - crates/orrery-core/src/engine.rs:1264-1321 (run_user_step)
  - crates/orrery-core/src/engine.rs:1383-1444 (defer_step)
  - crates/orrery-core/src/engine.rs:3626-3678 (loop_mode_defers_each_step_and_completes)
  - crates/orrery-core/src/engine.rs:7438-7507 (user_step_pauses_then_approve_passes)
  - ORRERY_TECHNICAL_SPECIFICATION.md:1643-1648 (§9.20.5 User steps)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not add or change `RunOutcome` enum variants. Do not violate §9.20.5 (`StepKind::User` must not increment `steps_passed_this_run`, must not stop `ExecutionMode::Run` by itself, and must not count toward `Loop` `cycles`).

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 187);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: When the engine finishes a queue (`pick_next_step_index` returns `None`), `EnginePhase::Done` is persisted to `workflow_state.toml`; approving a sole or trailing `StepKind::User` returns `RunOutcome::Completed { steps_passed: 0 }` instead of `NoPendingSteps`; and an `ExecutionMode::Loop` run where every remaining step defers (zero steps passed) returns `RunOutcome::Deferred { step_number, reason }` for the last deferred step instead of `Completed { steps_passed: 0 }`.

Contract & Behavior:
  1. Persist `EnginePhase::Done` (`crates/orrery-core/src/engine.rs`, `run_steps` when `pick_next_step_index` returns `None`):
     - Set `state.phase = EnginePhase::Done` and `state.active_stage_index = None`.
     - Persist with `self.ctx.checkpoints.save_state(&state)?` before emitting `EngineEvent::PhaseChanged(EnginePhase::Done)` and returning.
  2. Sole/trailing `StepKind::User` approval outcome (`crates/orrery-core/src/engine.rs`, preserving §9.20.5):
     - Track whether at least one `StepKind::User` step transitioned to `StepStatus::Passed` during the run (without incrementing `state.steps_passed_this_run`).
     - When `pick_next_step_index` returns `None`: if no agent step passed (`state.steps_passed_this_run == 0`) and no step deferred (`state.steps_deferred_this_run == 0`), return `RunOutcome::Completed { steps_passed: 0 }` when a `StepKind::User` step passed in this run, and `RunOutcome::NoPendingSteps` only when nothing passed or deferred in this run.
     - Approving a `StepKind::User` step followed by an agent step in `ExecutionMode::Run` must still continue to the agent step and return `RunOutcome::Completed { steps_passed: 1 }`.
  3. All-deferred `ExecutionMode::Loop` outcome (`crates/orrery-core/src/engine.rs`, `run_with_deferrals` & `run_steps`):
     - In `run_with_deferrals`, record the last `(step_number, reason)` from `RunOutcome::Deferred { step_number, reason }`.
     - When the loop ends because `pick_next_step_index` returns `None` and `state.steps_passed_this_run == 0` and no `StepKind::User` step passed and `state.steps_deferred_this_run > 0`: persist `state.phase = EnginePhase::Done`, emit `EngineEvent::PhaseChanged(EnginePhase::Done)`, and return `RunOutcome::Deferred { step_number, reason }` for the last deferred step (ensure `EngineEvent::RunFinished(RunOutcome::Deferred { .. })` is emitted exactly once via `WorkflowEngine::run`, not duplicated).
     - If at least one step passed in the same `Loop` run (`state.steps_passed_this_run > 0` or a `User` step passed), returning `RunOutcome::Completed { steps_passed: state.steps_passed_this_run }` is unchanged.
     - Update existing test `loop_mode_defers_each_step_and_completes` to assert `RunOutcome::Deferred { step_number: 3, .. }` and `state.phase == EnginePhase::Done`.

Must still work:
  - `user_step_pauses_then_approve_passes` (§9.20.5), `user_step_reject_halts`, `loop_mode_stops_at_defer_limit`, `run_mode_defers_single_step`, and `NoPendingSteps` when re-running an already completed plan.

Drops:
  - `ExecutionMode::Loop` when all remaining steps defer and zero steps pass now returns `RunOutcome::Deferred { step_number, reason }` (last deferred step) instead of `RunOutcome::Completed { steps_passed: 0 }` (overrides spec §9.23.6 line 1749; `loop_mode_defers_each_step_and_completes` updated accordingly).

Tests:
  - `trailing_user_step_approve_completes_and_persists_done` (`crates/orrery-core/src/engine.rs`): queue with a sole `StepKind::User` step -> first run returns `AwaitingOperator`; after recording `OperatorDecision::Approve` and resuming, returns `RunOutcome::Completed { steps_passed: 0 }`, and `checkpoints.load_state()` has `phase == EnginePhase::Done` and `step_statuses == [StepStatus::Passed]`.
  - `loop_mode_all_deferred_returns_deferred_and_persists_done` (`crates/orrery-core/src/engine.rs`): `ExecutionMode::Loop` with 3 steps all deferring via `on_step_start` hook (`HookFailure::Defer`) -> returns `RunOutcome::Deferred { step_number: 3, .. }`, emits `EngineEvent::RunFinished(RunOutcome::Deferred { .. })` exactly once, and `checkpoints.load_state()` has `phase == EnginePhase::Done` and `steps_deferred_this_run == 3`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn trailing_user_step_approve_completes_and_persists_done' crates/orrery-core/src/engine.rs && grep -q 'fn loop_mode_all_deferred_returns_deferred_and_persists_done' crates/orrery-core/src/engine.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 185: Preserve `StepStatus::Passed` on Cancel During `StepPass` or Halt Hooks (`BUG-0035`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 185: prevent `handle_cancel` from overwriting `StepStatus::Passed` back to `StepStatus::InProgress` when cancelled during `HookEvent::StepPass` or `run_halt_hook` (`BUG-0035`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/engine.rs:1173-1229 (handle_cancel)
  - crates/orrery-core/src/engine.rs:1323-1381 (enter_awaiting_operator)
  - crates/orrery-core/src/engine.rs:1521-1587 (complete_step_pass)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change `RunOutcome`, `EngineEvent`, or `StepStatus` enum definitions.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 187);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Cancelling a run while `HookEvent::StepPass` is running (in `complete_step_pass`) or while `run_halt_hook` is running (in `enter_awaiting_operator` after a `StepPass` hook failure) never regresses `state.step_statuses[step_idx]` from `StepStatus::Passed` back to `StepStatus::InProgress`.

Contract & Behavior:
  1. `handle_cancel` (`crates/orrery-core/src/engine.rs`):
     - After releasing any active stage lease / cleaning up CLI containers as today, check `state.step_statuses[step_idx]`:
       - If `StepStatus::AwaitingOperator`: preserve existing behavior (set `phase = EnginePhase::AwaitingOperator`, `active_stage_index = None`, save, emit `RunFinished(Interrupted)`, return `Ok(RunOutcome::Interrupted)`).
       - If `StepStatus::Passed`: do **not** overwrite `step_statuses[step_idx]` to `StepStatus::InProgress`. Keep `step_statuses[step_idx] == StepStatus::Passed`, set `state.phase = EnginePhase::Idle`, `state.active_stage_index = None`, save `self.ctx.checkpoints.save_state(state)?`, emit `EngineEvent::RunFinished(RunOutcome::Interrupted)`, and return `Ok(RunOutcome::Interrupted)`.
       - Otherwise (`InProgress` / `Pending` / etc.): preserve existing behavior (set `InProgress`, `OrchestratorTurn`, save, run `run_halt_hook`, emit `RunFinished(Interrupted)`, return `Ok(RunOutcome::Interrupted)`).

Must still work:
  - All existing cancellation tests (`cancel_during_orchestrator_turn`, `cancel_during_stage_turn`, `cancel_while_awaiting_operator`, `cancel_without_lease_removes_cli_orchestrator`, and `StepPass` hook halt/approve retry tests).

Drops: none

Tests:
  - `cancel_during_step_pass_hook_preserves_passed_status` (`crates/orrery-core/src/engine.rs`): configure `hooks.on_step_pass` backed by a mock MCP transport that blocks until cancelled; run a passing step and trigger `CancellationToken::cancel()` while the `StepPass` hook is in flight -> `engine.run` returns `Ok(RunOutcome::Interrupted)` and `checkpoints.load_state()` has `step_statuses[0] == StepStatus::Passed`.
  - `cancel_during_halt_hook_after_step_pass_failure_preserves_passed_status` (`crates/orrery-core/src/engine.rs`): configure `hooks.on_step_pass` to fail with `HookFailure::Halt` and `hooks.on_halt` backed by a mock MCP transport that blocks until cancelled; trigger `CancellationToken::cancel()` while `on_halt` is in flight -> `engine.run` returns `Ok(RunOutcome::Interrupted)` and `checkpoints.load_state()` has `step_statuses[0] == StepStatus::Passed` (never `StepStatus::InProgress`).

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn cancel_during_step_pass_hook_preserves_passed_status' crates/orrery-core/src/engine.rs && grep -q 'fn cancel_during_halt_hook_after_step_pass_failure_preserves_passed_status' crates/orrery-core/src/engine.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 186: Preserve `StepRunState::notes` for `retries_exhausted_reason` & Persist `PassCheck` Rejection State Across Restarts (`BUG-0036`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 186: pass the active round's failure notes to `retries_exhausted_reason` and persist pending notes and `PassCheck` stage-order reset state in `WorkflowCheckpoint` across interrupts and restarts (`BUG-0036`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/checkpoint.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/checkpoint.rs:277-350 (WorkflowCheckpoint fields and new)
  - crates/orrery-core/src/checkpoint.rs:557-616 (mark_passed, reset_from)
  - crates/orrery-core/src/engine.rs:41-66 (retries_exhausted_reason)
  - crates/orrery-core/src/engine.rs:527-688 (AwaitingOperator / InProgress / Pending step resume)
  - crates/orrery-core/src/engine.rs:731-885 (orchestrator loop and retry exhaustion)
  - crates/orrery-core/src/engine.rs:1446-1519 (apply_operator_decision)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not break deserialization of existing `workflow_state.toml` files that omit the new checkpoint fields.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 187);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Retry-exhaustion escalations include the last failure note (`"; last failure: ..."`), and pending failure/rejection notes plus `PassCheck` rejection stage-order resets (`last_stage_run = None`) survive interrupts and engine restarts via `WorkflowCheckpoint`.

Contract & Behavior:
  1. Backward-compatible checkpoint fields (`crates/orrery-core/src/checkpoint.rs`, `WorkflowCheckpoint`):
     - Add `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub pending_notes: Vec<String>` and `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub reset_last_stage_run: bool` to `WorkflowCheckpoint`.
     - Initialize `pending_notes: Vec::new()` and `reset_last_stage_run: false` in `WorkflowCheckpoint::new`.
     - Clear both fields (`pending_notes.clear()`, `reset_last_stage_run = false`) in `mark_passed` (when `index == self.current_step_index`) and `reset_from`.
  2. Live failure notes for `retries_exhausted_reason` (`crates/orrery-core/src/engine.rs`):
     - In `run_steps`, do not lose the notes passed to `run_orchestrator_turn` (`turn_notes`) before the `dispatch_kind == DispatchKind::Retry` / `state.retry_count > self.ctx.project.max_step_retries` check in the same round.
     - Pass the non-empty failure notes for that round (`&turn_notes`, or retained notes when `step_state.notes` was drained for the orchestrator call) into `retries_exhausted_reason(self.ctx.project.max_step_retries, ...)` so the escalation reason includes `"; last failure: <note>"` whenever a failure note preceded the exhausted retry.
  3. Durable pending notes and `PassCheck` rejection state (`crates/orrery-core/src/engine.rs`):
     - Whenever notes are pushed to `step_state.notes` (gate failures, protocol violations, operator rejections), mirror them into `state.pending_notes` and persist on `save_state` (including immediately on `apply_operator_decision`).
     - In `apply_operator_decision` for `(AwaitingContext::PassCheck, OperatorDecision::Reject { feedback })`: in addition to setting `step_state.last_stage_run = None` and pushing `"operator rejected: {feedback}"`, set `state.reset_last_stage_run = true` and mirror the note into `state.pending_notes` before `self.ctx.checkpoints.save_state(state)?`.
     - Only clear `state.pending_notes` and `state.reset_last_stage_run` **after** `run_orchestrator_turn` succeeds (not before awaiting it), so an interrupt during `run_orchestrator_turn` preserves both on disk. Also clear both in `defer_step`, `complete_step_pass`, and fresh `Pending` step start.
     - On `StepStatus::InProgress` resume (`engine.rs:617-633`): initialize `resumed.notes` from `state.pending_notes.clone()`, and if `state.reset_last_stage_run` is `true`, set `resumed.last_stage_run = None` instead of the disk-reconstructed stage index.

Must still work:
  - Existing `workflow_state.toml` deserialization without `pending_notes` or `reset_last_stage_run` (`#[serde(default)]`), all existing `retries_exhausted_*` unit tests, `PassCheck` approve/reject tests, and `InProgress` interrupt/resume tests.

Drops: none

Tests:
  - `retries_exhausted_escalation_includes_last_failure_note` (`crates/orrery-core/src/engine.rs`): step with `max_step_retries = 0` fails a gate with `"cargo test failed: assertion error"`, orchestrator then dispatches a retry -> `RunOutcome::AwaitingOperator { reason, .. }` contains `"max step retries (0) exhausted; last failure: "` and `"cargo test failed: assertion error"`.
  - `pass_check_reject_survives_interrupt_and_restart` (`crates/orrery-core/src/engine.rs`): in `ValidationMode::GateAndOperator`, step reaches `PassCheck`; operator records `OperatorDecision::Reject { feedback: "fix edge case".into() }`; resume is cancelled while the next orchestrator turn is in flight; a fresh `WorkflowEngine` resumes -> the orchestrator prompt contains `"operator rejected: fix edge case"` and its dispatch to stage 1 is treated as `DispatchKind::Forward` (`retry_count` stays `1`, not incremented to `2`).
  - `checkpoint_deserializes_without_pending_notes_or_reset_flag` (`crates/orrery-core/src/checkpoint.rs`): parses a legacy `workflow_state.toml` omitting `pending_notes` and `reset_last_stage_run` -> defaults to empty `Vec` and `false`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn retries_exhausted_escalation_includes_last_failure_note' crates/orrery-core/src/engine.rs && grep -q 'fn pass_check_reject_survives_interrupt_and_restart' crates/orrery-core/src/engine.rs && grep -q 'fn checkpoint_deserializes_without_pending_notes_or_reset_flag' crates/orrery-core/src/checkpoint.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 187: Key Checkpoint Report Directories by `step_id`, Persist All Parallel `Ok` Reports, and Reconcile Edited `Failed` Steps (`BUG-0051`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 187: isolate `CheckpointManager` report directories by `step_id`, persist all parallel `Ok` reports in `run_stage_turn` even when another agent fails, and reset edited `StepStatus::Failed` steps to `Pending` during reconciliation (`BUG-0051`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/checkpoint.rs
  - crates/orrery-core/src/engine.rs
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/checkpoint.rs:215-226 (StampedReport)
  - crates/orrery-core/src/checkpoint.rs:384-555 (reconcile_positional, reconcile_by_id)
  - crates/orrery-core/src/checkpoint.rs:626-763 (CheckpointManager)
  - crates/orrery-core/src/engine.rs:617-668 (delete_reports, clear_step)
  - crates/orrery-core/src/engine.rs:1825-1873 (reconstruct_step_history)
  - crates/orrery-core/src/engine.rs:2000-2236 (orchestrator/stage turns, run_stage_turn, stamp_and_save_report)
  - crates/orrery-core/src/phase.rs:120-168 (apply_queue renumbering step.number)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not remove existing `CheckpointManager::load_reports`, `delete_reports`, or `clear_step` methods; keep them working for legacy `step_{:03}` callers.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 187);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Reports from different phases or reordered queues never collide or overwrite each other under `step_001`, parallel stage runs save every `Ok` agent report even if a sibling agent returns `Err`, and editing a `StepStatus::Failed` step resets it to `StepStatus::Pending` on reconciliation.

Contract & Behavior:
  1. `step_id`-keyed report storage (`crates/orrery-core/src/checkpoint.rs`):
     - Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub step_id: Option<String>` to `StampedReport` (and add `step_id: None` to the `StampedReport` test literal in `crates/orrery-core/src/llm.rs` `sample_stamped_report`).
     - Validate `step_id` before constructing a directory path: reject empty strings, `"."`, `".."`, `'/'`, `'\\'`, or `'\0'` with `Error::Validation { field: "step_id", .. }`.
     - Directory layout: `step_id_<step_id>` under `self.dir` when keyed by `step_id`.
     - In `CheckpointManager::save_report(&self, report: &StampedReport)`: when `report.step_id` is `Some(ref id)`, validate `id` and write to `step_id_<id>`; when `None`, preserve existing `step_{:03}` directory behavior.
     - Add public methods on `CheckpointManager`:
       - `pub fn load_reports_for_id(&self, step_id: &str, round: Option<usize>) -> Result<Vec<StampedReport>>`
       - `pub fn delete_reports_for_id(&self, step_id: &str, round: usize) -> Result<()>`
       - `pub fn clear_step_by_id(&self, step_id: &str) -> Result<()>`
       Each validates `step_id` and operates strictly on `step_id_<step_id>` (never falling back to positional `step_{:03}` so a new phase at position 1 cannot read or wipe a prior phase's reports).
  2. Engine `step_id` wiring (`crates/orrery-core/src/engine.rs`):
     - Populate `step_id: Some(step.id.clone())` in `stamp_and_save_report`.
     - Update `reconstruct_step_history`, `delete_reports`, `clear_step`, and `load_reports` call sites in `WorkflowEngine` (and affected `engine::tests` assertions/fixtures such as `fresh_step_start_clears_old_reports`) to pass `&step.id` and use `load_reports_for_id`, `delete_reports_for_id`, and `clear_step_by_id`.
  3. Parallel `Ok` report persistence (`crates/orrery-core/src/engine.rs`, `run_stage_turn`):
     - Do not `break` on the first `Err` in the `for res in turn_results` loop. Process every result in `turn_results`, calling `stamp_and_save_report` for every `Ok((agent_id, report))`, and record the first `Err` encountered in `turn_error` (`if turn_error.is_none() { turn_error = Some(err); }`).
  4. Reconcile edited `Failed` steps (`crates/orrery-core/src/checkpoint.rs`):
     - In both `reconcile_positional` and `reconcile_by_id`: when a step's hash changed (`old_hash != step.sha256_hex`) and its prior status is `StepStatus::Deferred | StepStatus::Failed`, reset its status to `StepStatus::Pending` (keep `StepStatus::Failed` if its hash did not change).

Must still work:
  - All existing `CheckpointManager` tests (`load_reports_filters_and_sorts`, `delete_reports_removes_round_only`, `clear_step_removes_reports`), `reconcile_by_id_*` tests, `fresh_step_start_clears_old_reports`, and parallel stage tests in `engine.rs`.

Drops: none

Tests:
  - `checkpoint_reports_isolated_by_step_id_across_phases` (`crates/orrery-core/src/checkpoint.rs`): saves reports for `step_id: Some("10")` and `step_id: Some("20")` both with `step_number: 1`, then calls `clear_step_by_id("20")` -> `load_reports_for_id("20", None)` is empty while `load_reports_for_id("10", None)` still returns step `"10"`'s report; also asserts invalid `step_id` `"../escape"` returns `Err(Error::Validation { field: "step_id", .. })`.
  - `reconcile_resets_edited_failed_step_to_pending` (`crates/orrery-core/src/checkpoint.rs`): verifies both positional (`step_ids` empty) and by-ID reconciliation reset a `StepStatus::Failed` step to `StepStatus::Pending` when its text changes, and preserve `StepStatus::Failed` when unchanged.
  - `run_stage_turn_persists_all_parallel_ok_reports_when_one_fails` (`crates/orrery-core/src/engine.rs`): 2-agent parallel stage where the first agent returns `Err(Error::Report { .. })` and the second agent returns `Ok(report)` -> the second agent's report is still persisted and returned by `checkpoints.load_reports_for_id(&step.id, None)`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn checkpoint_reports_isolated_by_step_id_across_phases' crates/orrery-core/src/checkpoint.rs && grep -q 'fn reconcile_resets_edited_failed_step_to_pending' crates/orrery-core/src/checkpoint.rs && grep -q 'fn run_stage_turn_persists_all_parallel_ok_reports_when_one_fails' crates/orrery-core/src/engine.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


### STEP 188: Step-heading count for Phase AC

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 188: update `acceptance_fixture_counts_plan_steps` in `crates/orrery-core/src/plan.rs` for the 4 Phase AC step blocks (187 -> 191)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/plan.rs:525-540 (acceptance_fixture_counts_plan_steps)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change `plan.rs` production parser logic.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 187);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Keep `acceptance_fixture_counts_plan_steps` passing with the 191 `### STEP ` headings in `STEPPED_IMPLEMENTATION_PLAN.md` after staging Phase AC.

Contract & Behavior:
  1. `crates/orrery-core/src/plan.rs`: Update `acceptance_fixture_counts_plan_steps` so `plan.steps.len()` is asserted equal to `191` and `numbers` equals `(1..=191).collect::<Vec<_>>()`.

Must still work:
  - All existing `plan.rs` parsing and completed-ID tests.

Drops: none

Tests:
  - `acceptance_fixture_counts_plan_steps` (`crates/orrery-core/src/plan.rs`): parses `STEPPED_IMPLEMENTATION_PLAN.md` -> finds 191 steps numbered `1..=191`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 191);' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 189: Add Unload HTTP Timeout, Best-Effort `end_stage`/`shutdown` Cleanup, and `Created` Container Cleanup (`BUG-0037`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 189: add an HTTP timeout to `DockerInferenceControl::unload`, make `ResourceManager::end_stage` and `shutdown` run best-effort cleanup across all resources, and remove `Created` containers when `BollardContainerBackend::run_to_completion` fails during attach or start (`BUG-0037`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/docker.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/docker.rs:199-287 (DockerInferenceControl, wait_ready, unload)
  - crates/orrery-core/src/docker.rs:921-991 (ResourceManager::end_stage, ResourceManager::shutdown)
  - crates/orrery-core/src/docker.rs:1215-1328 (BollardContainerBackend::remove, run_to_completion)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change `ContainerBackend` or `InferenceControl` trait signatures.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 191);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Eliminate stalled inference unload requests, partial cleanup leaks in `ResourceManager::end_stage`/`shutdown`, and orphaned `Created` containers when `BollardContainerBackend::run_to_completion` fails during attach or start.

Contract & Behavior:
  1. `DockerInferenceControl::unload` timeout (`crates/orrery-core/src/docker.rs`):
     - Define `pub const INFERENCE_UNLOAD_TIMEOUT: Duration = Duration::from_secs(30);`.
     - Store `unload_timeout: Duration` on `DockerInferenceControl`, initialized to `INFERENCE_UNLOAD_TIMEOUT` in `DockerInferenceControl::new`, and expose `pub fn with_unload_timeout(mut self, timeout: Duration) -> Self`.
     - Apply `.timeout(self.unload_timeout)` to the HTTP POST request in `DockerInferenceControl::unload`.
  2. Best-effort `ResourceManager::end_stage` and `ResourceManager::shutdown` (`crates/orrery-core/src/docker.rs`):
     - In `end_stage`: attempt `self.backend.remove(&name).await` for every `agent_id` in `lease.cli_agents` even if an earlier removal returns `Err`; then attempt `fs::remove_dir_all(&run_io_dir)` if `run_io_dir.exists()` even if a container removal failed; always clear `lease.open.store(false, Ordering::SeqCst)`; return the first `Error` encountered (if any) after all cleanup attempts complete.
     - In `shutdown`: attempt `self.inference_control.unload(inf, model).await` for every eligible `(inf_id, model)` in `held` even if an earlier unload fails; then attempt `self.inference_control.stop(inf).await` for every started server in `self.inference` even if an unload or earlier stop failed; return the first `Error` encountered (if any) after all cleanup attempts complete.
  3. `BollardContainerBackend::run_to_completion` `Created` container cleanup (`crates/orrery-core/src/docker.rs`):
     - After `create_container` succeeds, if `attach_container` or `start_container` returns `Err(err)`, perform best-effort `let _ = self.remove(&spec.name).await;` before returning `Err(Error::Docker(err))`.
     - Keep `BollardContainerBackend::connect` unchanged; a private or `#[cfg(test)]` helper constructor (e.g., via `bollard::Docker::connect_with_http`) may be added for local mock-HTTP unit tests.

Must still work:
  - All existing `DockerInferenceControl`, `ResourceManager`, `StageLease`, and `BollardContainerBackend` unit tests, plus `tests/live_docker.rs` compilation under `--features live-backends`.

Drops: none

Tests:
  - `inference_unload_times_out_on_stalled_server` (`crates/orrery-core/src/docker.rs`): binds a local `TcpListener` that accepts the POST and never responds, configures `DockerInferenceControl::new(...).with_unload_timeout(Duration::from_millis(100))`, calls `unload(...)` -> returns `Err(Error::Http(err))` with `err.is_timeout() == true`.
  - `end_stage_cleans_remaining_containers_and_io_dir_after_remove_error` (`crates/orrery-core/src/docker.rs`): stage with two CLI agents and an existing `run_io_dir` where removing the first container fails -> second container is still removed, `run_io_dir` is deleted, lease is released, and `end_stage` returns `Err`.
  - `shutdown_attempts_all_unloads_and_stops_after_first_error` (`crates/orrery-core/src/docker.rs`): two router inference servers both held and started where the first `unload` fails and the first `stop` fails -> both `unload` calls and both `stop` calls are attempted, and `shutdown` returns `Err`.
  - `run_to_completion_removes_created_container_on_start_failure` (`crates/orrery-core/src/docker.rs`): drives `BollardContainerBackend::run_to_completion` against a local mock Docker HTTP server where `POST /containers/create` returns `201 Created` and `POST /containers/<name>/start` (or `/attach`) fails with `500` -> asserts `DELETE /containers/<name>` with `force=true` is issued before returning `Err(Error::Docker(_))`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'pub const INFERENCE_UNLOAD_TIMEOUT' crates/orrery-core/src/docker.rs && grep -q 'fn inference_unload_times_out_on_stalled_server' crates/orrery-core/src/docker.rs && grep -q 'fn end_stage_cleans_remaining_containers_and_io_dir_after_remove_error' crates/orrery-core/src/docker.rs && grep -q 'fn shutdown_attempts_all_unloads_and_stops_after_first_error' crates/orrery-core/src/docker.rs && grep -q 'fn run_to_completion_removes_created_container_on_start_failure' crates/orrery-core/src/docker.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 190: Fix `HttpChatDriver` Reprompt Alternation, SSE Error Payloads, Non-2xx Bodies/Retries, and MCP `isError` Handling (`BUG-0040`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 190: preserve `assistant`/`user` role alternation on no-tool-call reprompts, surface SSE `{"error": ...}` payloads, include bounded non-2xx HTTP bodies with transient retry on `429`/`502`/`503`/`504`, and handle MCP `tool_result_is_error` in `HttpChatDriver` (`BUG-0040`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/llm.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/llm.rs:504-634 (SseItem, RawSsePayload, SseParser::push)
  - crates/orrery-core/src/llm.rs:829-882 (ResponseStreamProcessor)
  - crates/orrery-core/src/llm.rs:919-1175 (TurnState::finish_response, HttpChatDriver::run_turn)
  - crates/orrery-core/src/mcp.rs:139-158 (tool_result_is_error, tool_result_text)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change `AgentDriver` trait signature or `mcp.rs`.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 191);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Make `HttpChatDriver` resilient to strict chat templates, mid-stream SSE errors, transient HTTP outages, informative non-2xx error bodies, and MCP tools returning `isError: true`.

Contract & Behavior:
  1. Reprompt role alternation (`TurnState::finish_response`, `crates/orrery-core/src/llm.rs`):
     - When `calls.is_empty()` and `!self.no_tool_call_reprompted`: push `{"role": "assistant", "content": assistant_content}` onto `self.messages` before pushing `{"role": "user", "content": "You must call submit_report."}`, so consecutive `user` messages never occur and the model's assistant content is retained in history.
  2. SSE `{"error": ...}` payload handling (`RawSsePayload`, `SseParser::push`, `ResponseStreamProcessor`, `crates/orrery-core/src/llm.rs`):
     - Extend `RawSsePayload` with `#[serde(default)] error: Option<serde_json::Value>`.
     - When `parsed.error` is `Some(err_val)` and `!err_val.is_null()`: extract a readable message (preferring `err_val.get("message").and_then(Value::as_str)` if object, else `err_val.as_str()`, else `err_val.to_string()`), and abort the stream/turn with `Err(Error::Agent { agent_id: inv.agent.agent_id.clone(), message })` containing that server error message rather than silently emitting an empty `ChatChunk`.
  3. MCP `isError: true` handling (`TurnState::finish_response`, `crates/orrery-core/src/llm.rs`):
     - Check `crate::mcp::tool_result_is_error(&val)` on `Ok(val)` returned by `mcp.execute_for_role(...)`.
     - When `true`: let `text = tool_result_text(&val)` (falling back to `"tool returned an error"` if `text.trim().is_empty()`); emit `StreamEventKind::ToolCall` with `text: format!("{server_id}:{tool_name} error: {text}")`; push the `tool` message with `"content": format!("error: {text}")`.
     - When `false`: preserve existing `"{server_id}:{tool_name} ok"` stream event and `tool_result_text(&val)` message content.
  4. Non-2xx HTTP response bodies and transient retry (`HttpChatDriver`, `crates/orrery-core/src/llm.rs`):
     - Add configurable retry backoff on `HttpChatDriver` (`pub fn with_retry_backoff(mut self, backoff: Duration) -> Self`, defaulting to `Duration::from_millis(500)`).
     - On non-2xx responses: read at most 4096 bytes of the response body (bounded by `self.idle_timeout`, falling back to empty string on read failure) and trim whitespace.
     - For transient HTTP statuses (`429`, `502`, `503`, `504`): retry up to 2 times (3 total attempts per request), sleeping `self.retry_backoff * attempt` between retries. If a retry returns 2xx, continue the turn normally; if all attempts fail, return `Err(Error::Agent { agent_id, message })` containing `HTTP <status>` and the bounded body (when non-empty).
     - For non-transient non-2xx statuses (e.g., `400`, `401`, `403`, `404`, `500`): fail immediately without retrying, returning `Err(Error::Agent { agent_id, message })` with `format!("HTTP {status}: {body}")` when `body` is non-empty (or `format!("HTTP {status}")` when empty).

Must still work:
  - All existing `SseParser`, `ResponseStreamProcessor`, `TurnState`, and `HttpChatDriver` tests (including `no_tool_call_reprompted_once_then_error`, `invalid_report_reprompted_once_then_error`, `disallowed_tool_returns_error_to_model_and_emits_event`, and loopback proxy bypass tests).

Drops: none

Tests:
  - `no_tool_call_reprompt_preserves_assistant_turn_for_role_alternation` (`crates/orrery-core/src/llm.rs`): sends content `"I am done.\n"` with no tool call -> `state.messages()` ends with `assistant` (`"I am done.\n"`) followed by `user` (`"You must call submit_report."`), with no consecutive `user` messages.
  - `sse_error_payload_aborts_turn_with_server_message` (`crates/orrery-core/src/llm.rs`): local mock HTTP server returns `200 OK` with `data: {"error":{"message":"context length exceeded"}}\n\n` -> `HttpChatDriver::run_turn` returns `Err(Error::Agent { message, .. })` containing `"context length exceeded"`.
  - `mcp_tool_result_is_error_emits_error_and_prefixes_tool_message` (`crates/orrery-core/src/llm.rs`): mock MCP tool returns `{"isError": true, "content": [{"type": "text", "text": "permission denied"}]}` -> live stream `ToolCall` event contains `"error: permission denied"` (not `" ok"`) and the pushed `tool` message content is `"error: permission denied"`.
  - `http_non_2xx_surfaces_bounded_body_and_retries_transient_statuses` (`crates/orrery-core/src/llm.rs`): local mock HTTP server verifies both: (a) `400 Bad Request` with body `"invalid model"` fails in 1 attempt with `Error::Agent` containing `"HTTP 400"` and `"invalid model"`, and (b) `503 Service Unavailable` followed by `200 OK` SSE `submit_report` succeeds on retry with `with_retry_backoff(Duration::from_millis(1))`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn no_tool_call_reprompt_preserves_assistant_turn_for_role_alternation' crates/orrery-core/src/llm.rs && grep -q 'fn sse_error_payload_aborts_turn_with_server_message' crates/orrery-core/src/llm.rs && grep -q 'fn mcp_tool_result_is_error_emits_error_and_prefixes_tool_message' crates/orrery-core/src/llm.rs && grep -q 'fn http_non_2xx_surfaces_bounded_body_and_retries_transient_statuses' crates/orrery-core/src/llm.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 191: Pass Active `SecretRedactor` to `DockerComposeCli` and Add Explicit Shutdown/Handle Tracking to `RmcpTransport` (`BUG-0041`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 191: wire the engine's active `SecretRedactor` into `DockerComposeCli::run_compose` and add tracked stderr forwarder handles plus explicit idempotent `shutdown()` to `RmcpTransport`, `McpGatekeeper`, and `WorkflowEngine::run` (`BUG-0041`)

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/docker.rs
  - crates/orrery-core/src/mcp.rs
  - crates/orrery-core/src/engine.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/docker.rs:141-214 (DockerComposeCli, ComposeRunner, InferenceControl, DockerInferenceControl)
  - crates/orrery-core/src/mcp.rs:27-37 (McpTransport, McpConnector)
  - crates/orrery-core/src/mcp.rs:160-216 (McpGatekeeper)
  - crates/orrery-core/src/mcp.rs:540-755 (RmcpTransport, spawn_stderr_forwarder)
  - crates/orrery-core/src/engine.rs:408-421 (WorkflowEngine::run)
  - crates/orrery-core/src/engine.rs:2318-2355 (Backends::real)
  - crates/orrery-core/src/engine.rs:2431-2505 (build_engine redactor & connector wiring)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not break existing `McpTransport`, `InferenceControl`, or `ComposeRunner` mock implementations (new trait methods must provide default no-op implementations).

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 191);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Ensure `DockerComposeCli` redacts stderr using the engine's active `SecretRedactor` (scrubbing registered session secrets as well as built-in prefixes), and `RmcpTransport`/`McpGatekeeper` track stderr forwarder `JoinHandle`s and expose explicit idempotent `shutdown()` invoked on `WorkflowEngine::run` exit.

Contract & Behavior:
  1. Active `SecretRedactor` wiring (`crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/engine.rs`):
     - Add default no-op `fn attach_redactor(&self, _redactor: Arc<SecretRedactor>) {}` to `ComposeRunner` and `InferenceControl`.
     - Implement `InferenceControl::attach_redactor` on `DockerInferenceControl` by forwarding to `self.compose.attach_redactor(redactor)`.
     - Change `DockerComposeCli` from a unit struct to a struct holding `redactor: std::sync::OnceLock<Arc<SecretRedactor>>` with `pub fn new() -> Self`, `pub fn with_redactor(redactor: Arc<SecretRedactor>) -> Self`, and `Default`, implementing `ComposeRunner::attach_redactor` via `let _ = self.redactor.set(redactor);`.
     - In `DockerComposeCli::run_compose` (via a testable helper such as `pub fn redact_stderr(&self, raw_stderr: &[u8]) -> Result<String>`), redact stderr with the attached `SecretRedactor` when present (falling back to `SecretRedactor::new()` only when none was attached).
     - In `crates/orrery-core/src/engine.rs`: update `Backends::real` to construct `DockerComposeCli::new()`, and in `build_engine` call `backends.inference_control.attach_redactor(Arc::clone(&redactor));` after registering all secrets on `redactor` and before moving `redactor` into `LiveStreamHub::new`.
  2. `RmcpTransport` stderr task tracking & explicit shutdown (`crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/engine.rs`):
     - Add default no-op `async fn shutdown(&self) -> Result<()> { Ok(()) }` to `McpTransport`.
     - In `RmcpTransport`: store the `JoinHandle<()>` returned by `spawn_stderr_forwarder` instead of dropping it, and hold `service` in a `tokio::sync::Mutex<Option<rmcp::service::RunningService<rmcp::RoleClient, ()>>>` (keeping `peer: rmcp::Peer<rmcp::RoleClient>` so `list_tools`/`call_tool` do not hold the mutex across awaits).
     - Add `pub async fn shutdown(&self) -> Result<()>` on `RmcpTransport` and delegate `McpTransport::shutdown` to it: take `service` and call `svc.cancel().await` (mapping errors to `Error::Mcp`), then take the tracked `stderr_task` `JoinHandle` and await it with a bounded timeout (e.g., 2s), calling `handle.abort()` if the timeout elapses. Calling `shutdown()` a second time is an idempotent no-op returning `Ok(())`.
     - Implement `Drop` for `RmcpTransport` to abort any still-stored `stderr_task` handle (via `try_lock`).
     - Add `pub async fn shutdown(&self) -> Result<()>` on `McpGatekeeper`: iterate all registered transports in sorted `server_id` order, calling `transport.shutdown().await` on every transport (best-effort: attempt all transports and return the first error if any).
     - In `WorkflowEngine::run` (`crates/orrery-core/src/engine.rs`): after `self.ctx.resources.shutdown().await`, call `self.ctx.mcp.shutdown().await`; if it returns `Err(err)`, emit `StreamEvent::notice(format!("MCP shutdown failed: {err}"))` without masking `result`.

Must still work:
  - All existing `DockerComposeCli`, `DockerInferenceControl`, `McpGatekeeper`, `RmcpTransport`, `build_engine`, and `WorkflowEngine::run` unit tests, plus `tests/live_mcp.rs` and `tests/live_engine.rs` compilation under `--features live-backends`.

Drops: none

Tests:
  - `compose_cli_redacts_registered_session_secrets` (`crates/orrery-core/src/docker.rs`): registers a non-prefix session secret `"custom-session-token-98765"` in a `SecretRedactor`, attaches it via `DockerInferenceControl::attach_redactor` -> `DockerComposeCli::redact_stderr` scrubs `"custom-session-token-98765"` from simulated compose stderr.
  - `build_engine_attaches_redactor_to_inference_control` (`crates/orrery-core/src/engine.rs`): calls `build_engine` with an agent secret in `InMemorySecretStore` and a mock `InferenceControl` capturing `attach_redactor` -> captured redactor scrubs that registered agent secret.
  - `gatekeeper_shutdown_calls_all_transports_best_effort` (`crates/orrery-core/src/mcp.rs`): registers two mock transports on `McpGatekeeper` where the first `shutdown()` returns `Err` and the second returns `Ok(())` -> both transports' `shutdown()` are invoked and `McpGatekeeper::shutdown()` returns `Err`.
  - `workflow_engine_run_shuts_down_mcp_transports` (`crates/orrery-core/src/engine.rs`): runs a 1-step `WorkflowEngine::run` with a mock `McpTransport` recording `shutdown()` calls -> `shutdown()` is invoked when `run` exits.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn compose_cli_redacts_registered_session_secrets' crates/orrery-core/src/docker.rs && grep -q 'fn build_engine_attaches_redactor_to_inference_control' crates/orrery-core/src/engine.rs && grep -q 'fn gatekeeper_shutdown_calls_all_transports_best_effort' crates/orrery-core/src/mcp.rs && grep -q 'fn workflow_engine_run_shuts_down_mcp_transports' crates/orrery-core/src/engine.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


---

## Phase AD — TUI Stability, Sanitization & Deferred UI Fixes

### STEP 192: Step-heading count for Phase AD

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 192: Update the plan-step acceptance test count in `crates/orrery-core/src/plan.rs` from 191 to 198 for Phase AD.

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - STEPPED_IMPLEMENTATION_PLAN.md:1-60 (Up Next table, Phase AD step count 198)
  - crates/orrery-core/src/plan.rs:525-545 (acceptance_fixture_counts_plan_steps)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify parser logic or other tests.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Keep `acceptance_fixture_counts_plan_steps` green with the 7 new Phase AD step headings (191 -> 198).

Contract & Behavior:
  1. `crates/orrery-core/src/plan.rs` (`acceptance_fixture_counts_plan_steps`):
     - Update the expected step count from `191` to `198` (`assert_eq!(plan.steps.len(), 198);`) and the expected sequence range from `1..=191` to `1..=198`.

Must still work:
  - All existing `plan.rs` parser tests and workspace tests.

Drops: none

Tests:
  - `acceptance_fixture_counts_plan_steps`: parses `STEPPED_IMPLEMENTATION_PLAN.md` with `"### STEP "` -> returns 198 steps numbered `1..=198`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 198);' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 193: Settings `step_defer` hook (`BUG-0028`) and wrapped Ingest modal (`BUG-0029`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 193: Display configured `step_defer` hook in the Settings modal (`BUG-0028`) and wrap/scroll the Ingest modal to keep the focused field's tail visible (`BUG-0029`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - crates/orrery-tui/src/widgets.rs:640-707 (tail_scroll, centered_modal_rect, Modal::Ingest)
  - crates/orrery-tui/src/widgets.rs:753-860 (Modal::RejectFeedback, Modal::DeferReason, settings_paragraph)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change key handling or modal rect dimensions.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 198);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Show `step_defer=<tool>` on the Settings modal `Hooks:` line when configured, and wrap `Modal::Ingest` lines while scrolling so the end of the focused field (`Path:` or `Marker:`) remains visible even at 80x24.

Contract & Behavior:
  1. Settings modal `Hooks:` line (`crates/orrery-tui/src/widgets.rs`, `settings_paragraph`):
     - Include `("step_defer", HookEvent::StepDefer)` in the hook event list rendered into `Hooks:` (preserving existing `step_start`, `step_pass`, `step_retry`, and `halt` entries and `"(none)"` when no hooks are configured).
  2. Ingest modal wrapping and focused-field scroll (`crates/orrery-tui/src/widgets.rs`, `render_modal`, `Modal::Ingest` arm):
     - Apply `.wrap(Wrap { trim: false })` to the `Modal::Ingest` `Paragraph`.
     - Compute the vertical scroll offset for `modal_rect` (inner width `modal_rect.width.saturating_sub(2)`, inner height `modal_rect.height.saturating_sub(2)`) so that:
       - When `!marker_focused`, the last wrapped row of the `Path: {input}` line is visible inside `modal_rect` (scroll = `0` when it fits; otherwise scroll just enough that its last wrapped row sits on the bottom inner row).
       - When `*marker_focused`, the last wrapped row of the `Marker: {marker}` line is visible inside `modal_rect` (scroll = `0` when it fits; otherwise scroll just enough that its last wrapped row sits on the bottom inner row).
     - Short inputs (both fields fitting inside `modal_rect`) render with scroll `0` so `Path:`, `Marker:`, and the Tab/Enter/Esc hint line all remain visible.

Must still work:
  - All existing `widgets.rs` modal rendering tests (`RejectFeedback`, `DeferReason`, `Settings`, `Help`, `Ingest`), `modal_scroll_max`, and `tail_scroll_is_zero_until_text_overflows`.

Drops: none

Tests:
  - `settings_modal_lists_step_defer_hook`: configures `hooks.on_step_defer` with tool `"phased:step_defer"` and renders `Modal::Settings` at `80x24` -> rendered buffer inside `centered_modal_rect` contains `"step_defer=phased:step_defer"`.
  - `ingest_modal_wraps_and_follows_focused_field`: renders `Modal::Ingest` at `80x24` with a 60-char path (`marker_focused: false`), then a 500-char path ending in `"END_PATH"` (`marker_focused: false`), then a 500-char marker ending in `"END_MARK"` (`marker_focused: true`) -> rendered buffer inside `centered_modal_rect` contains the complete 60-char path, `"END_PATH"`, and `"END_MARK"` respectively.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'HookEvent::StepDefer' crates/orrery-tui/src/widgets.rs && grep -q 'fn settings_modal_lists_step_defer_hook' crates/orrery-tui/src/widgets.rs && grep -q 'fn ingest_modal_wraps_and_follows_focused_field' crates/orrery-tui/src/widgets.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 194: Fix 4 Hz idle redraw loop (`BUG-0042`) and stage-shrink clamping (`BUG-0043`)

* **Recommended Command:** `/goal`
* **Restaged:** 1

```text
[STEP_ID]
STEP 194: Remove the unconditional `needs_redraw = true` in `run_tui` (`BUG-0042`), report drained events from `drain_channels`/`poll_finished`, and clamp stage/slot indices in `reload_app_from_disk` when stages shrink (`BUG-0043`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - crates/orrery-tui/src/bridge.rs:53-98 (step, BridgeInput::Tick)
  - crates/orrery-tui/src/bridge.rs:161-206 (drain_channels, apply_task_result, poll_finished)
  - crates/orrery-tui/src/bridge.rs:711-735 (reload_app_from_disk)
  - crates/orrery-tui/src/bridge.rs:845-895 (run_tui loop)
  - crates/orrery-tui/src/app.rs:1119-1159 (keep_selection_visible)
  - crates/orrery-tui/src/layout.rs:135-175 (compute_stage_columns)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change `App` key/mouse behavior or `poll_finished` return semantics when a task finishes cleanly with zero remaining events to drain.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 198);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Stop `run_tui` from redrawing at 4 Hz on idle ticks while guaranteeing redraws whenever channels or `poll_finished` drain events, and keep Stage Canvas populated after `reload_app_from_disk` shrinks `stages.len()`.

Contract & Behavior:
  1. Channel/task redraw signaling (`crates/orrery-tui/src/bridge.rs`):
     - Change `EngineController::drain_channels(&mut self, app: &mut App, regions: &UiLayoutRegions) -> bool` to return `true` if at least one engine or stream event was drained and `false` otherwise.
     - In `EngineController::poll_finished(&mut self, app: &mut App) -> bool`: track whether any engine or stream event was drained from `self.engine_rx` / `self.stream_rx` before awaiting the task handle; return `true` if either any event was drained OR `Self::apply_task_result(...)` returned `true`. When the task finished cleanly (`Ok(Ok(_))`) and no events were drained inside `poll_finished`, return `false`.
     - In `run_tui`: remove the unconditional `needs_redraw = true;` line after `drain_channels`. Set `needs_redraw = true` only when `effects.redraw`, `drain_channels(...)` returned `true`, an action execution errored or required redraw, `poll_finished(...)` returned `true`, or disk-stamp reload ran.
  2. Stage/slot clamping on reload (`crates/orrery-tui/src/bridge.rs`, `reload_app_from_disk`):
     - After copying `fresh.config` into `app.config`, clamp:
       - `let last_stage = app.config.stages.len().saturating_sub(1);`
       - `app.stage_selected = app.stage_selected.min(last_stage);`
       - `app.stage_scroll = app.stage_scroll.min(last_stage);`
       - `let max_slot = app.unlocked_slots(app.stage_selected);`
       - `app.slot_selected = app.slot_selected.min(max_slot);`
       - `app.slot_scroll = if app.slot_selected == 0 { 0 } else { app.slot_scroll.min(app.slot_selected - 1) };`

Must still work:
  - All existing `bridge.rs` tests, including `approve_reaches_operator_channel` (which calls `drain_channels` after `RunFinished` and asserts `!poll_finished(&mut app).await`), `refresh_reloads_phase_queue_from_disk`, and `run_reloads_plan_before_starting`.

Drops: none

Tests:
  - `tick_without_events_does_not_request_redraw`: calls `step(&mut app, &regions, BridgeInput::Tick)` and `controller.drain_channels(&mut app, &regions)` on an idle controller -> `effects.redraw == false` and `drain_channels` returns `false`.
  - `poll_finished_returns_true_when_draining_final_events`: runs a mock engine task to completion without calling `drain_channels` beforehand -> `controller.poll_finished(&mut app).await` returns `true` and updates `app` with the drained events.
  - `reload_app_from_disk_clamps_stage_and_slot_indices_on_shrink`: starts with a 4-stage `App` (`stage_selected = 3`, `stage_scroll = 2`, `slot_selected = 2`, `slot_scroll = 1`), saves a 2-stage (`MIN_STAGES`) `ProjectConfig` with stage 1's agents cleared to disk, calls `reload_app_from_disk` -> `stage_selected == 1`, `stage_scroll == 1`, `slot_selected <= app.unlocked_slots(1)`, `slot_scroll == 0`, and `compute_regions_with_selection(Rect::new(0, 0, 100, 30), &mut app).stage_columns` is non-empty.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn tick_without_events_does_not_request_redraw' crates/orrery-tui/src/bridge.rs && grep -q 'fn poll_finished_returns_true_when_draining_final_events' crates/orrery-tui/src/bridge.rs && grep -q 'fn reload_app_from_disk_clamps_stage_and_slot_indices_on_shrink' crates/orrery-tui/src/bridge.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 195: Handle `SIGTERM` gracefully in `run_tui` (`BUG-0044`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 195: Await `SIGTERM` in `run_tui` so termination breaks the event loop cleanly, shuts down running containers/engine, and runs `TerminalGuard::drop` (`BUG-0044`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - crates/orrery-tui/src/bridge.rs:583-639 (TerminalGuard)
  - crates/orrery-tui/src/bridge.rs:765-899 (run_tui)
  - Cargo.toml:40-43 (tokio signal feature)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not add external crates or call `std::process::exit` inside `run_tui`.

[PRE_GATE]
grep -q 'fn tick_without_events_does_not_request_redraw' crates/orrery-tui/src/bridge.rs

[MUTATION_SPEC]
Goal: Ensure receiving `SIGTERM` while `run_tui` is active exits the event loop cleanly, executes `controller.shutdown(&mut app).await`, and drops `TerminalGuard` to restore raw mode, alternate screen, and mouse capture.

Contract & Behavior:
  1. Platform termination signal (`crates/orrery-tui/src/bridge.rs`):
     - Register a `SIGTERM` handler before the `run_tui` event loop:
       - On `#[cfg(unix)]`: use `tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())` (mapping registration failure to `Error::Io` with path `"<signal>"`).
       - On `#[cfg(not(unix))]`: use `std::future::pending::<()>()` so non-Unix targets compile cleanly.
     - Add a branch in `run_tui`'s `tokio::select!` that awaits the termination signal; when it fires, break cleanly out of `loop_result` with `Ok(())` so `controller.shutdown(&mut app).await` runs and `guard` drops on return.
  2. Testable shutdown-signal wait helper (`crates/orrery-tui/src/bridge.rs`):
     - Factor the select/wait decision (or a small async helper accepting a `shutdown_signal: impl Future<Output = ()>`) so unit tests can drive the exact termination-signal exit path against a running `EngineController` without requiring a TTY.

Must still work:
  - All existing `bridge.rs` tests, `TerminalGuard::drop`, `controller.shutdown`, and normal `q` / `QuitConfirm` exit.

Drops: none

Tests:
  - `shutdown_signal_breaks_event_wait_and_shuts_down_controller`: starts a mock engine run on `EngineController`, invokes the termination-signal wait helper with a `tokio::sync::oneshot` / `Notify` signal that fires while the run is active -> the wait helper signals termination cleanly and `controller.shutdown(&mut app).await` cancels and joins the running task cleanly without hanging.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'SignalKind::terminate' crates/orrery-tui/src/bridge.rs && grep -q 'fn shutdown_signal_breaks_event_wait_and_shuts_down_controller' crates/orrery-tui/src/bridge.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 196: Sanitize ANSI escape and C0/C1 control sequences in rendered TUI strings (`BUG-0045`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 196: Strip ANSI/VT escape sequences and C0/C1 control characters from rendered TUI strings in `crates/orrery-tui/src/widgets.rs` (`BUG-0045`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/widgets.rs
READ_ONLY_REFS:
  - crates/orrery-tui/src/widgets.rs:103-151 (render_header)
  - crates/orrery-tui/src/widgets.rs:290-434 (render_steps_panel, render_stage_column)
  - crates/orrery-tui/src/widgets.rs:511-578 (format_stream_event, live_stream_rows, render_live_stream)
  - crates/orrery-tui/src/widgets.rs:668-953 (render_modal, settings_paragraph)
  - crates/orrery-tui/src/widgets.rs:1011-1056 (render_selector_modal)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not alter layout geometry, wrap indentation, or multi-line `\n` splitting in `LiveStream`.

[PRE_GATE]
grep -q 'fn ingest_modal_wraps_and_follows_focused_field' crates/orrery-tui/src/widgets.rs

[MUTATION_SPEC]
Goal: Prevent terminal escape injection or layout corruption by sanitizing all untrusted/external strings before rendering them in ratatui widgets.

Contract & Behavior:
  1. Sanitization helpers (`crates/orrery-tui/src/widgets.rs`):
     - Implement `sanitize_single_line(s: &str) -> String` and `sanitize_multiline(s: &str) -> String`:
       - Strip ANSI/VT escape sequences starting with ESC (`\x1b`):
         - CSI sequences: `\x1b[` followed by parameter/intermediate bytes (`0x20..=0x3F`) through the final byte (`0x40..=0x7E`).
         - OSC sequences: `\x1b]` through BEL (`\x07`) or ST (`\x1b\\`) (or end of string if unterminated).
         - Other 2-char ESC sequences: `\x1b` plus the immediately following char (if any).
       - Replace `\t` with `' '` (single ASCII space).
       - Strip `\r`, all other C0 control characters (`\u{0000}..=\u{001F}`), DEL (`\u{007F}`), and C1 control characters (`\u{0080}..=\u{009F}`).
       - Preserve `\n` in `sanitize_multiline` so `wrap_stream_text` continues to split multi-line stream events on `\n`; in `sanitize_single_line`, replace `\n` with `' '` (or strip it).
  2. Call sites (`crates/orrery-tui/src/widgets.rs`):
     - `render_header`: sanitize `app.project_root.display().to_string()` and `app.status_message` with `sanitize_single_line`.
     - `render_steps_panel`: sanitize `step.title` with `sanitize_single_line`.
     - `render_stage_column`: sanitize `role_label` and `agent_id` with `sanitize_single_line`.
     - `format_stream_event`: sanitize `agent_id` with `sanitize_single_line` and `event.text` with `sanitize_multiline` (automatically covering both `render_live_stream` and `live_stream_rows` so scroll clamping matches rendered rows).
     - `settings_paragraph`: sanitize all interpolated config/catalog values (`role_id`, warnings, `agent_id`, `display_name`, `inference_id`, `model`, `endpoint_url`, `image`, `mcp_list`, `gates`, `hooks_str`) with `sanitize_single_line`.
     - `render_modal` and `render_selector_modal`: sanitize modal text fields (`input`, `marker`, selector options) with `sanitize_single_line`.

Must still work:
  - All existing `widgets.rs` rendering, wrapping, and scrolling tests, including multi-line `StreamEvent` wrapping and `live_stream_rows` scroll clamping.

Drops: none

Tests:
  - `sanitize_strips_ansi_c0_c1_and_preserves_multiline_newlines`: feeds CSI (`"\x1b[31mred\x1b[0m"`), OSC (`"\x1b]0;evil\x07ok"`), `\r`, `\t`, `\x07`, `\x7f`, C1 `"\u{009b}2J"`, and `'\n'` into both helpers -> all escape/C0/DEL/C1 sequences are removed, `\t` becomes `' '`, `sanitize_single_line` contains no `'\n'`, and `sanitize_multiline` preserves `'\n'`.
  - `rendered_widgets_strip_escape_and_control_sequences`: renders the TUI at `80x24` with ANSI/C0/C1 payloads in `project_root`, `status_message`, `step.title`, `LiveStream` event, and `Modal::Settings` -> rendered `Buffer` cells contain no `\x1b`, `\r`, `\t`, C0 (`< 0x20`), DEL (`0x7F`), or C1 (`0x80..=0x9F`) characters while retaining visible text.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn sanitize_strips_ansi_c0_c1_and_preserves_multiline_newlines' crates/orrery-tui/src/widgets.rs && grep -q 'fn rendered_widgets_strip_escape_and_control_sequences' crates/orrery-tui/src/widgets.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 197: Surface `recent_stream`, handle `Ok(Ok(outcome))`, fix `run_passed`, and make `build_engine` cancellable (`BUG-0046`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 197: Forward `engine.recent_stream` startup notices, handle `Ok(Ok(outcome))` in `apply_task_result`, fix `run_passed` accounting, and make `build_engine` cancellable with `render_error` (`BUG-0046`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/bridge.rs
  - crates/orrery-tui/src/app.rs
READ_ONLY_REFS:
  - crates/orrery-tui/src/bridge.rs:170-290 (apply_task_result, start_run)
  - crates/orrery-tui/src/app.rs:242-355 (set_step_status, apply_engine_event)
  - crates/orrery-core/src/engine.rs:390-410 (WorkflowEngine::recent_stream)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `orrery-core` or break `approve_reaches_operator_channel` or `run_passed_counts_passed_events`.

[PRE_GATE]
grep -q 'fn shutdown_signal_breaks_event_wait_and_shuts_down_controller' crates/orrery-tui/src/bridge.rs

[MUTATION_SPEC]
Goal: Ensure TUI startup notices are never silently dropped, a lagged `eng_sub` cannot strand the TUI in `RunStatus::Running`, `run_passed` neither double-counts nor ignores `RunOutcome::Completed`, and cancelling during `build_engine` exits promptly with full error-chain formatting on failure.

Contract & Behavior:
  1. Cancellable `build_engine` and `render_error` (`crates/orrery-tui/src/bridge.rs`, `start_run`):
     - Format `make_backends` and `build_engine` errors with `orrery_core::render_error(&e)` instead of `e.to_string()`.
     - Race `build_engine(&store, backends)` against `child_token.cancelled()` in `tokio::select!`; if `child_token` cancels before `build_engine` finishes, return `Ok(RunOutcome::Interrupted)`.
  2. Startup `recent_stream` forwarding (`crates/orrery-tui/src/bridge.rs`, `start_run`):
     - After `build_engine` succeeds and `engine.subscribe_stream()` is created, call `engine.recent_stream(CHANNEL_CAPACITY)` and forward every returned `StreamEvent` to `stream_tx` via `forward_stream_event(&stream_tx, &mut dropped, sev)` before entering the main event loop.
  3. `apply_task_result` fallback on `Ok(Ok(outcome))` (`crates/orrery-tui/src/bridge.rs`):
     - When `res` is `Ok(Ok(outcome))`: if `app.status == RunStatus::Running`, apply `app.apply_engine_event(&EngineEvent::RunFinished(outcome))` and return `true`; if `app.status` is already non-`Running` (i.e., `RunFinished` was already received and applied), leave `app` unchanged and return `false`.
  4. `run_passed` accounting (`crates/orrery-tui/src/app.rs`, `apply_engine_event`):
     - On `EngineEvent::StepStatusChanged { step_number, status: StepStatus::Passed }`: check the step's previous status in `self.step_statuses` before updating it; increment `self.run_passed` only when the previous status was not `Some(StepStatus::Passed)`.
     - On `EngineEvent::RunFinished(RunOutcome::Completed { steps_passed })`: set `self.run_passed = *steps_passed;` (in addition to setting `self.status = RunStatus::Passed` and `self.awaiting_operator = false`).

Must still work:
  - All existing `app.rs` and `bridge.rs` tests, including `run_passed_counts_passed_events`, `approve_reaches_operator_channel`, `run_build_failure_reported_via_poll`, and `run_error_is_redacted_in_tui`.

Drops: none

Tests:
  - `apply_task_result_applies_outcome_when_still_running` (`crates/orrery-tui/src/bridge.rs`): calls `EngineController::apply_task_result` with `app.status == RunStatus::Running` and `Ok(Ok(RunOutcome::Completed { steps_passed: 2 }))` -> returns `true`, `app.status == RunStatus::Passed`, and `app.run_passed == 2`; calling again while already `RunStatus::Passed` returns `false`.
  - `start_run_forwards_recent_stream_startup_notices` (`crates/orrery-tui/src/bridge.rs`): starts a run whose `build_engine` emits a startup notice (e.g., via a mock MCP server reporting a hidden tool or a secret store notice) -> after draining stream events, `app.stream` contains that startup notice.
  - `cancel_during_build_engine_returns_interrupted` (`crates/orrery-tui/src/bridge.rs`): starts a run whose `Backends` has an MCP transport that blocks during connect/list_tools, dispatches `AppAction::Interrupt`, and polls `poll_finished` -> task exits promptly and `app.status == RunStatus::Idle`.
  - `run_passed_does_not_double_count_and_uses_completed_outcome` (`crates/orrery-tui/src/app.rs`): with `step_statuses = vec![StepStatus::Pending, StepStatus::Pending]`, applies `StepStatusChanged { step_number: 1, status: StepStatus::Passed }` twice -> `app.run_passed == 1`; then applies `EngineEvent::RunFinished(RunOutcome::Completed { steps_passed: 3 })` -> `app.run_passed == 3`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'recent_stream' crates/orrery-tui/src/bridge.rs && grep -q 'fn apply_task_result_applies_outcome_when_still_running' crates/orrery-tui/src/bridge.rs && grep -q 'fn start_run_forwards_recent_stream_startup_notices' crates/orrery-tui/src/bridge.rs && grep -q 'fn cancel_during_build_engine_returns_interrupted' crates/orrery-tui/src/bridge.rs && grep -q 'fn run_passed_does_not_double_count_and_uses_completed_outcome' crates/orrery-tui/src/app.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 198: Block edits while running, reconcile offline operator decisions, and roll back failed disk saves (`BUG-0047`)

* **Recommended Command:** `/boost`
* **Restaged:** 1

```text
[STEP_ID]
STEP 198: Block config/stage/ingest edits while running, reconcile offline operator decisions against disk, and roll back `app.config` on failed disk saves (`BUG-0047`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-tui/src/app.rs
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - crates/orrery-tui/src/app.rs:620-665 (direct keys)
  - crates/orrery-tui/src/app.rs:765-999 (change_stage_count, activate_top_item, handle_top_menu_key, handle_stage_canvas_key, open_stage_canvas_selector)
  - crates/orrery-tui/src/bridge.rs:361-445 (save_merged, apply_operator_decision, handle)
  - crates/orrery-tui/src/bridge.rs:711-735 (reload_app_from_disk)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not block read-only navigation, scrolling, Help, Settings, Mouse toggle, Quit confirm, Refresh, Stop, Approve, Reject, or Defer while running.

[PRE_GATE]
grep -q 'fn apply_task_result_applies_outcome_when_still_running' crates/orrery-tui/src/bridge.rs

[MUTATION_SPEC]
Goal: Prevent mid-run config/plan mutations from racing an active engine, prevent stale offline operator decisions from bypassing plan reconciliation, and ensure failed disk saves never leave `app.config` diverged from disk.

Contract & Behavior:
  1. Block config/stage/ingest edits while running (`crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs`):
     - In `app.rs`: whenever `self.is_running()` (`RunStatus::Running | RunStatus::AwaitingOperator`), block every config/stage/ingest edit entry point:
       - Direct keys (`i`, `l`, `c`, `[`, `]`)
       - `activate_top_item` (Ingest, ModeToggle, CyclesEntry, StagesMinus, StagesPlus) and `handle_top_menu_key` (`+`/`-` on Cycles or Stages)
       - `handle_stage_canvas_key` (`Enter`/`Space` opening role/agent selector, `Delete` removing an agent)
       - Mouse clicks that delegate to these handlers
       When blocked: do not mutate `self.config`, do not open `Modal::Ingest`/`Modal::CyclesEntry`/`Modal::Selector`, return `Vec::new()`, and set `self.status_message = Some("cannot edit configuration while a run is in progress".to_string())`.
     - In `bridge.rs` (`EngineController::handle`): as defense in depth, when `self.has_running_task()` is true for `SetMode | SetCycles | SetStageCount | SetStageRole | AssignAgent | UnassignAgent | IngestPlan`, do not read/write disk or mutate `app.config`, set `app.status_message = Some("cannot edit configuration while a run is in progress".into())`, and return `Ok(())`.
  2. Reconcile offline operator decisions (`crates/orrery-tui/src/bridge.rs`, `apply_operator_decision`):
     - In the `!self.has_running_task()` branch, call `reload_app_from_disk(&self.store, app)` first so `app.config`, `app.plan`, and `app.step_statuses` reflect current disk state.
     - After loading the checkpoint `cp`, if `let Some(ref plan) = app.plan`, call `cp.reconcile(plan)?` BEFORE checking `cp.step_statuses.get(cp.current_step_index) == Some(&StepStatus::AwaitingOperator)`.
     - If `cp.reconcile(plan)?` returns `Err` (e.g., the active `AwaitingOperator` step was edited on disk), propagate the error without persisting `cp.operator_decision` or calling `self.start_run(app)`. If reconciliation succeeds and `cp.step_statuses.get(cp.current_step_index) != Some(&StepStatus::AwaitingOperator)`, set `app.status_message = Some("no step awaiting operator".into())` and return `Ok(())` without persisting `cp.operator_decision` or calling `self.start_run(app)`.
  3. Roll back failed disk saves (`crates/orrery-tui/src/bridge.rs`, `save_merged`, `handle(AppAction::IngestPlan)`):
     - In `save_merged`: load `original = self.store.load_project()?`, clone `let mut disk = original.clone()`, apply `merge_action_into(&mut disk, &app.config, action)`, and call `self.store.save_project(&disk)`. If `save_project` fails, restore `app.config = original`, clamp `stage_selected`/`stage_scroll`/`slot_selected`/`slot_scroll` to the restored stages, call `app.refresh_warnings()`, and return `Err(err)`.
     - In `handle(AppAction::IngestPlan)`: on failure in `resolve_safe_path`, `load_run_plan`, or `save_merged`, restore `app.config` from `self.store.load_project()` (when readable) and call `app.refresh_warnings()` before returning `Err(err)`.

Must still work:
  - All existing `app.rs`, `bridge.rs`, and `tui_action_parity` tests, including `approve_without_running_engine_resumes`, `failed_ingest_restores_marker`, `tui_save_keeps_disk_changes`, and non-edit controls while running (`?`, `s`, `m`, `q`, `F5`, Stop/Approve/Reject/Defer).

Drops: none

Tests:
  - `edits_blocked_while_running` (`crates/orrery-tui/src/app.rs`): sets `app.status = RunStatus::Running`, sends `i`, `l`, `c`, `[`, `]`, and StageCanvas `Enter`/`Delete` -> `app.config` is unchanged, `app.modal == Modal::None`, all return empty actions, and `app.status_message` is `Some("cannot edit configuration while a run is in progress".to_string())`.
  - `controller_blocks_edits_while_running` (`crates/orrery-tui/src/bridge.rs`): while a mock engine task is running, calls `controller.handle(&AppAction::SetMode(ExecutionMode::Loop), &mut app).await` -> returns `Ok(())`, on-disk `project.toml` keeps `ExecutionMode::Run`, and `app.status_message` reports the edit block.
  - `offline_operator_decision_reconciles_edited_plan` (`crates/orrery-tui/src/bridge.rs`): saves a checkpoint with step 1 `AwaitingOperator`, edits step 1 in the plan file on disk so `cp.reconcile(plan)` rejects the edited in-progress step, calls `controller.handle(&AppAction::Approve, &mut app).await` -> returns `Err(Error::Engine { .. })`, no run starts, and `checkpoints.load_state()` still has `operator_decision == None`.
  - `failed_disk_save_rolls_back_app_config` (`crates/orrery-tui/src/bridge.rs`): mutates `app.config.execution_mode` to `ExecutionMode::Loop`, makes `.orrery/` read-only (`0o555` on Unix, restored to `0o755` before TempDir drop), calls `controller.handle(&AppAction::SetMode(ExecutionMode::Loop), &mut app).await` -> returns `Err` and `app.config.execution_mode` is rolled back to `ExecutionMode::Run`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn edits_blocked_while_running' crates/orrery-tui/src/app.rs && grep -q 'fn controller_blocks_edits_while_running' crates/orrery-tui/src/bridge.rs && grep -q 'fn offline_operator_decision_reconciles_edited_plan' crates/orrery-tui/src/bridge.rs && grep -q 'fn failed_disk_save_rolls_back_app_config' crates/orrery-tui/src/bridge.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

---

## Phase AE — CLI Decoupling, Signals & Lifecycle Safety

### STEP 199: Step-heading count for Phase AE

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 199: Update `acceptance_fixture_counts_plan_steps` for Phase AE's 4 new step headings (`198 -> 202`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/plan.rs:520-540 (acceptance_fixture_counts_plan_steps)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change parser logic or other tests.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 198);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Keep the plan-step acceptance test in sync with the 202 `### STEP ` headings now in `STEPPED_IMPLEMENTATION_PLAN.md`.

Contract & Behavior:
  1. `crates/orrery-core/src/plan.rs` (`acceptance_fixture_counts_plan_steps`):
     - Update the expected step count from `198` to `202` and the expected step number sequence from `1..=198` to `1..=202`.

Must still work:
  - All `orrery-core`, `orrery-tui`, and `orrery-cli` tests pass with the updated heading count.

Drops: none

Tests:
  - `acceptance_fixture_counts_plan_steps`: parses `STEPPED_IMPLEMENTATION_PLAN.md` -> `plan.steps.len() == 202` and step numbers equal `1..=202`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 202);' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 200: Add `LazySecretStore`, `Backends::real_with_config_home`, and `run_tui_with_config_home` (`BUG-0048`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 200: Add `LazySecretStore` in `security.rs`, `Backends::real_with_config_home` in `engine.rs`, and `run_tui_with_config_home` in `bridge.rs` (`BUG-0048`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/security.rs
  - crates/orrery-core/src/engine.rs
  - crates/orrery-tui/src/bridge.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/security.rs:44-140 (SecretStore, OsKeyringStore, InMemorySecretStore)
  - crates/orrery-core/src/engine.rs:2316-2361 (Backends::real)
  - crates/orrery-tui/src/bridge.rs:815-905 (load_initial_app, run_tui)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not remove or break `Backends::real(&Path)` or `run_tui(PathBuf)`.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 202);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Provide a thread-safe lazy `SecretStore` wrapper so OS keyring initialization only occurs on first secret operation, and allow `Backends` and `orrery_tui` to receive explicit `config_home` and a shared `Arc<dyn SecretStore>`.

Contract & Behavior:
  1. `LazySecretStore` (`crates/orrery-core/src/security.rs`):
     - Export `pub struct LazySecretStore` implementing `SecretStore`.
     - Constructors:
       - `pub fn new(init: impl Fn() -> Result<Arc<dyn SecretStore>> + Send + Sync + 'static) -> Self`
       - `pub fn os_keyring() -> Self` (defers `OsKeyringStore::new()` until first use).
     - Neither `new` nor `os_keyring` invokes the initializer during construction.
     - On `set`, `get`, or `delete`: initialize once on first call via `init()`, cache the `Arc<dyn SecretStore>` on `Ok` so subsequent calls reuse it without re-invoking `init()`, and release any internal lock before delegating to the inner store. On `Err`, propagate the error without caching a failed state. Map a poisoned mutex to `Error::Security`.
     - `keyring_backend(&self) -> Option<KeyringBackend>`: if already initialized, return the inner store's `keyring_backend()`; if not yet initialized, return `None` without invoking `init()`.
  2. `Backends::real_with_config_home` (`crates/orrery-core/src/engine.rs`):
     - Add `pub fn real_with_config_home(project_root: &Path, config_home: Option<PathBuf>, secrets: Arc<dyn SecretStore>) -> Result<Self>`.
     - Construct `ConfigStore::new(project_root, config_home)?` and reuse the passed `secrets` across `Backends.secrets`, `RmcpConnector`, `HttpChatDriver`, and `CliContainerDriver` (never calling `OsKeyringStore::new()` inside `real_with_config_home`).
     - Keep `pub fn real(project_root: &Path) -> Result<Self>` delegating to `Self::real_with_config_home(project_root, None, Arc::new(LazySecretStore::os_keyring()))`.
  3. `run_tui_with_config_home` (`crates/orrery-tui/src/bridge.rs`):
     - Add `pub async fn run_tui_with_config_home(project_root: PathBuf, config_home: Option<PathBuf>) -> Result<()>`.
     - Extract a helper `fn build_tui_controller(project_root: &Path, config_home: Option<PathBuf>) -> Result<(App, EngineController)>` used by `run_tui_with_config_home` that constructs `ConfigStore::new(project_root, config_home.clone())?`, loads the initial `App`, creates one shared `Arc<dyn SecretStore>` via `LazySecretStore::os_keyring()`, and wires `EngineController` to call `Backends::real_with_config_home(&root_for_backends, config_home_for_backends.clone(), Arc::clone(&secrets))`.
     - Keep `pub async fn run_tui(project_root: PathBuf) -> Result<()>` delegating to `run_tui_with_config_home(project_root, None).await`.

Must still work:
  - All existing `security.rs`, `engine.rs`, `bridge.rs`, and `tests/live_engine.rs` callers (`Backends::real`, `run_tui`, `OsKeyringStore`).

Drops: none

Tests:
  - `lazy_secret_store_defers_init_and_caches_store` (`crates/orrery-core/src/security.rs`): constructs `LazySecretStore::new(...)` with an `AtomicUsize` counter wrapping `InMemorySecretStore` -> counter is `0` after construction and after `keyring_backend()`; after `set`, `get`, and `delete`, counter is `1` and values round-trip; also verifies an initializer returning `Err(Error::Security { .. })` does not fail on construction, returns `Err` on `get`, and keeps `keyring_backend() == None`.
  - `backends_real_with_config_home_uses_custom_config_home` (`crates/orrery-core/src/engine.rs`): initializes a project in `TempDir`, writes invalid TOML to `<custom_config_home>/orrery/inference.toml`, and calls `Backends::real_with_config_home(dir.path(), Some(custom_config_home), lazy_secrets)` -> returns `Err(Error::TomlDe { .. })` from loading the custom global `inference.toml` (before touching Docker) and `lazy_secrets` init counter stays `0`.
  - `build_tui_controller_propagates_config_home` (`crates/orrery-tui/src/bridge.rs`): initializes a project in `TempDir`, writes a valid agent config to `<custom_config_home>/orrery/agents/custom-global.toml`, and calls `build_tui_controller(dir.path(), Some(custom_config_home))` -> returns `Ok((app, _controller))` where `app.agents` contains `"custom-global"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'pub struct LazySecretStore' crates/orrery-core/src/security.rs && grep -q 'pub fn real_with_config_home' crates/orrery-core/src/engine.rs && grep -q 'pub async fn run_tui_with_config_home' crates/orrery-tui/src/bridge.rs && grep -q 'fn lazy_secret_store_defers_init_and_caches_store' crates/orrery-core/src/security.rs && grep -q 'fn backends_real_with_config_home_uses_custom_config_home' crates/orrery-core/src/engine.rs && grep -q 'fn build_tui_controller_propagates_config_home' crates/orrery-tui/src/bridge.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 201: Wire lazy keyring, decouple `orrery mcp`, and propagate `CliContext.config_home` (`BUG-0048`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 201: Lazily initialize keyring in `main.rs`, decouple `orrery mcp` from Docker/`project.toml`, and propagate `CliContext.config_home` (`BUG-0048`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/main.rs
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - crates/orrery-cli/src/main.rs:46-80 (main)
  - crates/orrery-cli/src/commands.rs:28-72 (CliContext, Command::Tui)
  - crates/orrery-cli/src/commands.rs:796-887 (validate_connect_and_save_mcp, dispatch_mcp)
  - crates/orrery-cli/src/commands.rs:929-936 (dispatch_run)
  - crates/orrery-core/src/mcp.rs:837-855 (RmcpConnector)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `orrery-core` or `orrery-tui`.

[PRE_GATE]
grep -q 'pub fn real_with_config_home' crates/orrery-core/src/engine.rs && grep -q 'pub async fn run_tui_with_config_home' crates/orrery-tui/src/bridge.rs

[MUTATION_SPEC]
Goal: Allow non-secret CLI commands and TUI launch to work on keyring-less hosts, allow `orrery mcp` to run without `.orrery/project.toml` or Docker, and propagate `CliContext.config_home` consistently to `Backends` and `run_tui`.

Contract & Behavior:
  1. Lazy keyring and shared factories (`crates/orrery-cli/src/main.rs`):
     - Remove the eager `OsKeyringStore::new()` call from `main()`.
     - Construct one `secrets: Arc<dyn SecretStore> = Arc::new(LazySecretStore::os_keyring())` and share clones across `CliContext.secrets`, `CliContext.make_backends`, and `CliContext.make_mcp_connector`.
     - Wire `make_backends` to call `Backends::real_with_config_home(project, config_home.map(Path::to_path_buf), Arc::clone(&secrets_for_backends))`.
     - Wire `make_mcp_connector` to return `Ok(Arc::new(RmcpConnector { secrets: Arc::clone(&secrets_for_mcp), project_root: project.to_path_buf(), search_path: std::env::var_os("PATH"), stream: std::sync::OnceLock::new() }) as Arc<dyn McpConnector>)`.
  2. `CliContext`, decoupled `dispatch_mcp`, and `config_home` propagation (`crates/orrery-cli/src/commands.rs`):
     - Change `MakeBackendsFn` to `pub type MakeBackendsFn = Box<dyn Fn(&Path, Option<&Path>) -> Result<Backends> + Send + Sync>;`.
     - Add `pub type MakeMcpConnectorFn = Box<dyn Fn(&Path) -> Result<Arc<dyn McpConnector>> + Send + Sync>;` and field `pub make_mcp_connector: MakeMcpConnectorFn` to `CliContext`.
     - In `Command::Tui { path }`: call `orrery_tui::bridge::run_tui_with_config_home(root, ctx.config_home.clone()).await?`.
     - In `dispatch_run`: call `(ctx.make_backends)(project, ctx.config_home.as_deref())?`.
     - In `validate_connect_and_save_mcp` and `McpCmd::Tools`: connect via `(ctx.make_mcp_connector)(store.project_root())?` instead of `(ctx.make_backends)(project)?`, list tools, and call `let _ = transport.shutdown().await;` after listing tools.
     - Update `test_ctx`, `mock_backends_with_transports`, and existing test closures in `commands.rs` to match the updated `CliContext` and `MakeBackendsFn`.

Must still work:
  - All existing `orrery-cli` unit tests and `tests/cli_smoke.rs` (including `mcp_add_stdio_http_list_remove`, `mcp_add_unreachable_server_not_saved`, `mcp_tools_lists_mock_tools`, `secret_set_keyutils_prints_reboot_note`, and `tui_action_parity`).

Drops: none

Tests:
  - `non_secret_commands_do_not_initialize_keyring` (`crates/orrery-cli/src/commands.rs`): builds `CliContext` with `LazySecretStore::new(...)` incrementing an `AtomicUsize` counter and runs `init`, `config show`, `mcp list`, and `workflow show` -> all return `Ok(0)` and the keyring initializer counter remains `0`.
  - `mcp_add_and_tools_work_without_project_toml_or_backends` (`crates/orrery-cli/src/commands.rs`): in a fresh `TempDir` with no `.orrery/project.toml`, `make_backends` returning `Err` (proving Docker/`Backends` are never invoked), and `make_mcp_connector` returning a `MockMcpConnector` -> `mcp add-stdio` and `mcp tools` both return `Ok(0)` and print the mock tools.
  - `dispatch_run_propagates_config_home_to_make_backends` (`crates/orrery-cli/src/commands.rs`): sets `ctx.config_home = Some(custom_home)`, captures the `Option<PathBuf>` passed to `make_backends`, and runs `Command::Run` -> captured `config_home` equals `Some(custom_home)`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'LazySecretStore::os_keyring' crates/orrery-cli/src/main.rs && grep -q 'pub type MakeMcpConnectorFn' crates/orrery-cli/src/commands.rs && grep -q 'run_tui_with_config_home' crates/orrery-cli/src/commands.rs && grep -q 'fn non_secret_commands_do_not_initialize_keyring' crates/orrery-cli/src/commands.rs && grep -q 'fn mcp_add_and_tools_work_without_project_toml_or_backends' crates/orrery-cli/src/commands.rs && grep -q 'fn dispatch_run_propagates_config_home_to_make_backends' crates/orrery-cli/src/commands.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 202: Handle `SIGTERM` in `dispatch_run` and `logs --follow`, clean up on stdout write error, and redact pre-engine errors (`BUG-0049`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 202: Handle `SIGTERM` in `dispatch_run` and `logs --follow`, run engine cleanup on stdout write errors, and redact pre-engine `dispatch_run` errors (`BUG-0049`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-cli/src/commands.rs
READ_ONLY_REFS:
  - crates/orrery-cli/src/commands.rs:929-1035 (dispatch_run)
  - crates/orrery-cli/src/commands.rs:1240-1272 (dispatch_logs)
  - crates/orrery-tui/src/bridge.rs:888-904 (Unix SIGTERM pattern)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `orrery-core` or `orrery-tui`.

[PRE_GATE]
grep -q 'fn dispatch_run_propagates_config_home_to_make_backends' crates/orrery-cli/src/commands.rs

[MUTATION_SPEC]
Goal: Ensure `orrery run` and `orrery logs --follow` exit cleanly on `SIGTERM` as well as `SIGINT`, `dispatch_run` never drops an active `run_fut` or leaks `signal_task` on stdout write failure (e.g., `BrokenPipe`), and pre-engine `dispatch_run` errors never leak secret patterns to stderr.

Contract & Behavior:
  1. `SIGTERM` handling (`crates/orrery-cli/src/commands.rs`):
     - Add a helper `async fn wait_for_shutdown_signal()` that awaits `tokio::signal::ctrl_c()` or, on `#[cfg(unix)]`, `tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())` (installing the Unix `SIGTERM` stream before awaiting so signals are not missed; on `#[cfg(not(unix))]`, awaits `ctrl_c()`).
     - In `dispatch_run`, use `wait_for_shutdown_signal()` inside `signal_task` to cancel `signal_cancel`.
     - In `dispatch_logs`, extract `async fn follow_logs_until<F>(follower: &mut LogFollower, ctx: &mut CliContext, poll_interval: Duration, shutdown: F) -> Result<u8> where F: std::future::Future<Output = ()>` and call it from `dispatch_logs` with `Duration::from_millis(500)` and `wait_for_shutdown_signal()`. When `shutdown` resolves, return `Ok(130)`.
  2. Stdout write-error cleanup in `dispatch_run` (`crates/orrery-cli/src/commands.rs`):
     - While `run_fut` is active in the `tokio::select!` loop, if `write_stdout_line` returns `Err(write_err)` (for either a `StreamEvent` or a `Lagged` notice): cancel the `CancellationToken`, await `run_fut.as_mut().await` to completion so `WorkflowEngine::run` completes its container/inference/MCP shutdown cleanup, call `signal_task.abort()`, and return `Err(write_err)`.
     - Guarantee `signal_task.abort()` executes on every exit path after `signal_task` is spawned (including post-loop `try_recv` stdout write errors).
  3. Pre-engine error redaction in `dispatch_run` (`crates/orrery-cli/src/commands.rs`):
     - If `ConfigStore::new(project, ctx.config_home.clone())`, `(ctx.make_backends)(project, ctx.config_home.as_deref())`, or `build_engine(&store, backends).await` returns `Err(err)`: redact `render_error(&err)` using `SecretRedactor::new().redact(&render_error(&err))`, write the redacted text to `ctx.err` (mapping write failure to `Error::Io` on `<stderr>`), and return `Ok(exit_code_for(&err))`.

Must still work:
  - All existing `commands.rs` tests, including `run_error_is_redacted`, `awaiting_operator_run_prints_reason_and_next_steps`, `logs_tail_shows_redacted_lines`, and `tui_action_parity`.

Drops: none

Tests:
  - `logs_follow_exits_130_on_shutdown_signal` (`crates/orrery-cli/src/commands.rs`): appends a log line to a temp log dir and drives `follow_logs_until` with a `tokio::sync::oneshot` shutdown future -> outputs the appended line and returns `Ok(130)`.
  - `dispatch_run_stdout_write_error_cancels_and_cleans_up` (`crates/orrery-cli/src/commands.rs`): configures `ctx.out` with a writer returning `io::ErrorKind::BrokenPipe` on the first stream write during an active run with a mock MCP transport tracking `shutdown()` (and a driver that waits on cancellation) -> `dispatch(Command::Run { .. })` returns `Err(Error::Io { .. })` with `BrokenPipe`, and the transport's `shutdown()` was invoked before `dispatch` returned.
  - `dispatch_run_redacts_pre_engine_errors` (`crates/orrery-cli/src/commands.rs`): sets `ctx.make_backends` to return `Err(Error::Agent { agent_id: "setup".into(), message: "failed with sk-preengine-secret-999 and xoxb-1234567890-abcdef".into() })`, calls `dispatch(Command::Run { .. })` -> returns `Ok(1)`, stderr contains `"[REDACTED]"`, and stderr contains neither `"sk-preengine-secret-999"` nor `"xoxb-1234567890-abcdef"`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'SignalKind::terminate' crates/orrery-cli/src/commands.rs && grep -q 'fn logs_follow_exits_130_on_shutdown_signal' crates/orrery-cli/src/commands.rs && grep -q 'fn dispatch_run_stdout_write_error_cancels_and_cleans_up' crates/orrery-cli/src/commands.rs && grep -q 'fn dispatch_run_redacts_pre_engine_errors' crates/orrery-cli/src/commands.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```


### STEP 203: Step-heading count for Phase AF

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 203: Update `acceptance_fixture_counts_plan_steps` in `crates/orrery-core/src/plan.rs` to expect 208 step headings (`1..=208`) for Phase AF.

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/plan.rs:525-540 (acceptance_fixture_counts_plan_steps)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change plan parsing behavior in this step.

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Keep `acceptance_fixture_counts_plan_steps` green with the 6 Phase AF step headings (`STEP 203`–`STEP 208`) added to `STEPPED_IMPLEMENTATION_PLAN.md`.

Contract & Behavior:
  1. `acceptance_fixture_counts_plan_steps` (`crates/orrery-core/src/plan.rs`):
     - Update the expected step count from `202` to `208` and the expected number range from `1..=202` to `1..=208`.

Must still work:
  - All other `plan.rs` unit tests and all workspace tests.

Drops: none

Tests:
  - `acceptance_fixture_counts_plan_steps` (`crates/orrery-core/src/plan.rs`): parses `STEPPED_IMPLEMENTATION_PLAN.md` with marker `"### STEP "` -> `plan.steps.len() == 208` and `numbers == (1..=208)`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'assert_eq!(plan.steps.len(), 208);' crates/orrery-core/src/plan.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 204: Add Docker container hardening options (`cap_drop`, `no-new-privileges`, `pids_limit`, `network_mode`) for `AgentCli` (`TASK-0088`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 204: Add `ContainerHardening` to `ContainerSpec`, wire `cap_drop`, `security_opt` (`no-new-privileges:true`), `pids_limit`, and `network_mode` in `create_body`, and apply defaults in `CliContainerDriver` (`TASK-0088`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/docker.rs
  - crates/orrery-core/src/llm.rs
  - crates/orrery-core/tests/live_docker.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/docker.rs:57-66 (ContainerSpec)
  - crates/orrery-core/src/docker.rs:1205-1253 (create_body)
  - crates/orrery-core/src/llm.rs:1389-1398 (CliContainerDriver ContainerSpec literal)
  - crates/orrery-core/tests/live_docker.rs:72-80 (live_run_to_completion_echoes_stdin)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not modify `AgentBackend::AgentCli` TOML schema in `config.rs`.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 208);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Harden `AgentCli` Docker containers by default with dropped Linux capabilities, `no-new-privileges:true`, a bounded PID limit, and configurable `network_mode` on `ContainerSpec`.

Contract & Behavior:
  1. `ContainerHardening` & `ContainerSpec` (`crates/orrery-core/src/docker.rs`):
     - Export `pub struct ContainerHardening` (`#[derive(Debug, Clone, PartialEq, Eq)]`) with public fields:
       - `pub cap_drop: Vec<String>`
       - `pub no_new_privileges: bool`
       - `pub pids_limit: Option<i64>`
       - `pub network_mode: Option<String>`
     - Implement `Default` for `ContainerHardening`:
       - `cap_drop`: `vec!["ALL".to_string()]`
       - `no_new_privileges`: `true`
       - `pids_limit`: `Some(256)`
       - `network_mode`: `None`
     - Add `pub hardening: ContainerHardening` to `ContainerSpec` (and update `ContainerSpec`'s custom `Debug` impl if any to include `hardening` without leaking secrets).
  2. `create_body` (`crates/orrery-core/src/docker.rs`):
     - Populate `HostConfig`:
       - `cap_drop`: `Some(spec.hardening.cap_drop.clone())` when non-empty, `None` when empty.
       - `security_opt`: `Some(vec!["no-new-privileges:true".to_string()])` when `spec.hardening.no_new_privileges` is `true`, `None` when `false`.
       - `pids_limit`: `spec.hardening.pids_limit`.
       - `network_mode`: `spec.hardening.network_mode.clone()`.
  3. Call sites (`crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/llm.rs`, `crates/orrery-core/tests/live_docker.rs`):
     - Populate `hardening: ContainerHardening::default()` in `CliContainerDriver::run_turn`, `tests/live_docker.rs`, and existing `docker.rs` test `ContainerSpec` literals.

Must still work:
  - All existing `docker.rs` and `llm.rs` tests, including `create_body_maps_image_cmd_env_memory`, `create_body_binds_readonly_with_ro_suffix`, `create_body_sets_no_gpu_or_ports`, and `ContainerSpec` secret-free `Debug` output; `live-backends` compilation (`cargo check -p orrery-core --all-targets --features live-backends --locked`).

Drops: none

Tests:
  - `create_body_applies_default_container_hardening` (`crates/orrery-core/src/docker.rs`): constructs `ContainerSpec` with `ContainerHardening::default()` and calls `create_body(&spec)` -> `host_config.cap_drop == Some(vec!["ALL"])`, `host_config.security_opt == Some(vec!["no-new-privileges:true"])`, `host_config.pids_limit == Some(256)`, and `host_config.network_mode == None`.
  - `create_body_maps_custom_network_mode_and_hardening` (`crates/orrery-core/src/docker.rs`): constructs `ContainerSpec` with `network_mode: Some("none".into())`, `pids_limit: Some(64)`, `no_new_privileges: false`, `cap_drop: Vec::new()` -> `host_config.network_mode == Some("none")`, `host_config.pids_limit == Some(64)`, `host_config.security_opt == None`, and `host_config.cap_drop == None`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo check -p orrery-core --all-targets --features live-backends --locked && grep -q 'pub struct ContainerHardening' crates/orrery-core/src/docker.rs && grep -q 'fn create_body_applies_default_container_hardening' crates/orrery-core/src/docker.rs && grep -q 'fn create_body_maps_custom_network_mode_and_hardening' crates/orrery-core/src/docker.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 205: Tighten `live-backends` integration tests (`TASK-0089`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 205: Tighten assertions, config isolation, StreamableHttp/read-only-mount coverage, and panic/error cleanup across all five `tests/live_*.rs` files (`TASK-0089`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/tests/live_engine.rs
  - crates/orrery-core/tests/live_llm.rs
  - crates/orrery-core/tests/live_mcp.rs
  - crates/orrery-core/tests/live_docker.rs
  - crates/orrery-core/tests/live_keyring.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/engine.rs:2316-2361 (Backends::real_with_config_home, RunOutcome)
  - crates/orrery-core/src/security.rs:120-165 (LazySecretStore)
  - crates/orrery-core/src/mcp.rs:780-835 (RmcpTransport::connect, shutdown)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not execute live tests (compile and clippy-check only). Do not use real host paths or credentials.

[PRE_GATE]
grep -q 'pub struct ContainerHardening' crates/orrery-core/src/docker.rs

[MUTATION_SPEC]
Goal: Eliminate permissive assertions, host config leakage, and missing cleanup on failure/panic across all five `live-backends` integration test files.

Contract & Behavior:
  1. `crates/orrery-core/tests/live_engine.rs`:
     - Isolate global config by passing `Some(tmp.path().join("config_home"))` to both `ConfigStore::new` and `Backends::real_with_config_home` (with `Arc::new(LazySecretStore::os_keyring())`), never reading host `~/.config/orrery/`.
     - Require `Ok(Ok(RunOutcome::Completed { steps_passed: 1 }))` (rejecting any other `RunOutcome` via `panic!`).
  2. `crates/orrery-core/tests/live_llm.rs`:
     - In both `live_single_turn` and `live_cloud_api_turn`, require `Ok(report)` with `!report.summary.trim().is_empty()` and fail on any `Err` (including `Error::Report { .. }`).
     - In `live_cloud_api_turn`, read optional `ORRERY_LIVE_CLOUD_KEYCHAIN_SERVICE` (default `"orrery.test.cloud"`) and `ORRERY_LIVE_CLOUD_KEYCHAIN_ACCOUNT` (default `"testuser"`).
  3. `crates/orrery-core/tests/live_mcp.rs`:
     - In `live_stdio_list_and_call`: assert `!tool_result_is_error(&val)` and call `let _ = transport.shutdown().await;` before returning.
     - In `live_stdio_call_with_merged_args`: include `"step_id": "1"` in the `orrery` JSON payload and call `let _ = transport.shutdown().await;`.
     - Add `#[tokio::test] async fn live_streamable_http_list_tools()` reading `ORRERY_LIVE_MCP_HTTP_URL` (plus optional `ORRERY_LIVE_MCP_HTTP_KEYCHAIN_SERVICE` and `ORRERY_LIVE_MCP_HTTP_KEYCHAIN_ACCOUNT`), connecting via `McpTransportConfig::StreamableHttp`, asserting `!tools.is_empty()`, and calling `let _ = transport.shutdown().await;`.
  4. `crates/orrery-core/tests/live_docker.rs`:
     - In `live_run_to_completion_echoes_stdin`: capture `run_res`, always run `backend.remove(&name).await` even if `run_to_completion` returns `Err`, then assert `run_res` succeeded with `status.code == 0` and output containing `"hello"`.
     - Add `#[tokio::test] async fn live_cli_driver_reads_workspace_readonly()` using `WorkspaceMount::ReadOnly` with a marker file in the temp workspace and a secret sentinel inside `.orrery/project.toml`, verifying the container can read `/workspace/<marker>`, cannot see `.orrery/project.toml` content (masked), writes a valid `report.toml`, and leaves the container removed (`ContainerState::Missing`, with cleanup on error).
  5. `crates/orrery-core/tests/live_keyring.rs`:
     - Use a unique account name per run (e.g., `format!("testuser-{}", uuid::Uuid::new_v4())` or process ID) and a `Drop` cleanup guard (`KeyringCleanupGuard`) that calls `store.delete(service, account)` on drop so panics between `set` and `delete` never leave stale keyring entries.

Must still work:
  - Default workspace test suite and `--features live-backends` clippy/compilation with `-D warnings`.

Drops: none

Tests:
  - `live_streamable_http_list_tools` (`crates/orrery-core/tests/live_mcp.rs`): compiles cleanly under `--features live-backends` and tests `McpTransportConfig::StreamableHttp` list + shutdown.
  - `live_cli_driver_reads_workspace_readonly` (`crates/orrery-core/tests/live_docker.rs`): compiles cleanly under `--features live-backends` and tests `WorkspaceMount::ReadOnly` + `.orrery` mask + cleanup.
  - All 5 `tests/live_*.rs` targets compile with zero clippy warnings under `--features live-backends -- -D warnings`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo clippy -p orrery-core --all-targets --features live-backends --locked -- -D warnings && grep -q 'Backends::real_with_config_home' crates/orrery-core/tests/live_engine.rs && grep -q 'RunOutcome::Completed' crates/orrery-core/tests/live_engine.rs && grep -q 'fn live_streamable_http_list_tools' crates/orrery-core/tests/live_mcp.rs && grep -q 'fn live_cli_driver_reads_workspace_readonly' crates/orrery-core/tests/live_docker.rs && grep -q 'impl.*Drop for' crates/orrery-core/tests/live_keyring.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 206: Emit live-stream writer errors from the writer thread (`BUG-0009`) and close the `LogFollower` rotation gap (`BUG-0010`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 206: Emit `StreamEventKind::Error` directly from the `orrery-log-writer` thread on write failure (`BUG-0009`), close old-inode and multi-rotation gaps in `LogFollower::poll` (`BUG-0010`), and add a test-only writer-stop helper for `TASK-0003`.

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/stream_log.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/stream_log.rs:78-135 (LogWriter)
  - crates/orrery-core/src/stream_log.rs:237-390 (LiveStreamHub::new, emit, flush)
  - crates/orrery-core/src/stream_log.rs:516-625 (LogFollower)
  - crates/orrery-core/src/stream_log.rs:1188-1215 (write_error_broadcasts_once)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not change public `LiveStreamHub` or `LogFollower` method signatures.

[PRE_GATE]
grep -q 'assert_eq!(plan.steps.len(), 208);' crates/orrery-core/src/plan.rs

[MUTATION_SPEC]
Goal: Deliver live-stream log write errors to subscribers and the ring buffer immediately from the writer thread even on the final event of a run, and ensure `LogFollower::poll` never drops lines written to a rotated inode or across multiple rotations between polls.

Contract & Behavior:
  1. Writer-thread error emission (`BUG-0009`, `crates/orrery-core/src/stream_log.rs`):
     - Share `ring: Arc<Mutex<VecDeque<StreamEvent>>>`, `ring_capacity: usize`, `redactor: Arc<SecretRedactor>`, and `sender: broadcast::Sender<StreamEvent>` with `LogWriter` on the writer thread.
     - In `LogWriter::record_error`: on the first error (`self.kept_error.is_none()`), record `kept_error`, redact `"live stream log write failed: {msg}"` (falling back to `"live stream log write failed"` if redaction fails — never panicking), construct a `StreamEvent` with `kind: StreamEventKind::Error`, push it to `ring` (respecting `ring_capacity`), and broadcast it via `self.sender.send(err_event)`.
     - Remove the deferred `write_error` polling path from `LiveStreamHub::emit`.
     - Preserve `LiveStreamHub::flush()` returning `Err(Error::Io { .. })` when `kept_error` was set and broadcasting the error event at most once per hub.
  2. Test helper for downstream `TASK-0003` (`crates/orrery-core/src/stream_log.rs`):
     - Add `#[cfg(test)] pub(crate) fn close_writer_for_test(&self)` on `LiveStreamHub` that takes and drops the `writer_tx` sender under the mutex so subsequent `emit` / `emit_raw` calls deterministically return `Err(Error::Security { .. })`.
  3. `LogFollower::poll` rotation gap closure (`BUG-0010`, `crates/orrery-core/src/stream_log.rs`):
     - When `self.file` is `Some` and `fs::metadata(&self.path)` reports a different inode (`meta.ino() != self.ino`):
       1. Drain any remaining bytes from the still-open old `self.file` handle (`seek(SeekFrom::Start(self.offset))` + `read_to_end(&mut self.partial)`) before reopening, closing the read-to-stat race window on the old inode.
       2. Scan rotated files (`rotated_log_path(log_dir, 1..=9)`) for `self.ino`:
          - If `self.ino` is found at rotation index `k` (`k > 1`), read intermediate rotated files `(1..k).rev()` in chronological order into `self.partial` before opening the new `self.path`.
          - If `self.ino` is not found among `1..=9` (more than 9 rotations elapsed), read any existing rotated files `(1..=9).rev()` in chronological order into `self.partial` before opening the new `self.path`.
       3. Open the new `self.path`, update `self.ino` and `self.offset`, and read its contents into `self.partial`.
     - When `meta.ino() == self.ino && meta.len() < self.offset` (in-place truncation), reopen `self.path` from offset `0` as before.

Must still work:
  - All existing `stream_log.rs` tests, including `write_error_broadcasts_once`, `tail_log_reads_high_rotations`, `tail_log_tolerates_invalid_utf8`, and existing `LogFollower` tests.

Drops: none

Tests:
  - `writer_error_emits_on_final_event_without_second_emit` (`crates/orrery-core/src/stream_log.rs`): creates a `LiveStreamHub`, subscribes via `hub.subscribe()`, blocks `live_stream.log` with a directory, calls `hub.emit(StreamEvent::notice("final"))` **once**, calls `hub.flush()` (returns `Err(Error::Io { .. })`) -> without a second `emit`, `hub.recent(10)` and the subscriber both contain the `StreamEventKind::Error` event starting with `"live stream log write failed: "`.
  - `log_follower_captures_old_inode_tail_and_multi_rotation` (`crates/orrery-core/src/stream_log.rs`): writes `"initial\n"` to `live_stream.log`, constructs `LogFollower::new`, appends `"old-tail\n"` to the original file, rotates it to `.1` then `.2` while writing `"mid-1\n"` to `.1` and `"current-2\n"` to a new `live_stream.log` -> a single `follower.poll()` returns `vec!["old-tail", "mid-1", "current-2"]` in exact order with no duplicates.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn close_writer_for_test' crates/orrery-core/src/stream_log.rs && grep -q 'fn writer_error_emits_on_final_event_without_second_emit' crates/orrery-core/src/stream_log.rs && grep -q 'fn log_follower_captures_old_inode_tail_and_multi_rotation' crates/orrery-core/src/stream_log.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 207: Surface `LiveStreamHub` emit errors from CLI container output (`TASK-0003`) and add `PATHEXT` helper for stdio MCP resolution (`TASK-0001`)

* **Recommended Command:** `/boost`

```text
[STEP_ID]
STEP 207: Change `ContainerBackend::run_to_completion`'s `on_output` callback to return `Result<()>` so `CliContainerDriver` propagates `LiveStreamHub` emit errors (`TASK-0003`), and add `resolve_stdio_command_with_pathext` for Windows `PATHEXT` resolution (`TASK-0001`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/docker.rs
  - crates/orrery-core/src/llm.rs
  - crates/orrery-core/src/mcp.rs
  - crates/orrery-core/tests/live_docker.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/docker.rs:73-79 (ContainerBackend::run_to_completion)
  - crates/orrery-core/src/docker.rs:589-617 (MockContainerBackend::run_to_completion)
  - crates/orrery-core/src/docker.rs:1303-1380 (BollardContainerBackend::run_to_completion)
  - crates/orrery-core/src/llm.rs:1399-1455 (CliContainerDriver::run_turn)
  - crates/orrery-core/src/mcp.rs:478-555 (resolve_stdio_command)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not relax workspace containment in `resolve_stdio_command`.

[PRE_GATE]
grep -q 'fn close_writer_for_test' crates/orrery-core/src/stream_log.rs && grep -q 'pub struct ContainerHardening' crates/orrery-core/src/docker.rs

[MUTATION_SPEC]
Goal: Propagate `LiveStreamHub::emit` and `emit_raw` errors from `CliContainerDriver` instead of discarding them, and support Windows `PATHEXT` resolution in stdio MCP command lookup via a cross-platform-tested helper.

Contract & Behavior:
  1. Fallible `on_output` callback (`TASK-0003`, `crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/llm.rs`, `crates/orrery-core/tests/live_docker.rs`):
     - Change `ContainerBackend::run_to_completion` parameter `on_output` from `&(dyn Fn(String) + Send + Sync)` to `&(dyn Fn(String) -> Result<()> + Send + Sync)`.
     - In `MockContainerBackend::run_to_completion`: propagate `on_output(line)?;`.
     - In `BollardContainerBackend::run_to_completion`: propagate `on_output(line)?;` inside the reader future (for chunk lines and `out_lines.finish()` / `err_lines.finish()`). If `read_res` returns `Err(err)`, run `let _ = self.remove(&spec.name).await;` before returning `Err(err)` so the container is not leaked.
     - In `CliContainerDriver::run_turn` (`crates/orrery-core/src/llm.rs`):
       - Return `Result<()>` from `emit_decoded` and `on_output`, propagating `stream.emit_raw(&inv.run_id, &inv.agent.agent_id, &line)?;` and `stream.emit(...)?;`.
       - After `run_res` completes (and after `self.backend.remove(&name).await?` cleans up the container), propagate `exit_res?` and propagate `emit_decoded(d.finish())?;`.
     - Update existing `run_to_completion` call sites in `docker.rs` tests and `tests/live_docker.rs` to return `Ok(())`.
  2. `PATHEXT` stdio MCP resolution (`TASK-0001`, `crates/orrery-core/src/mcp.rs`):
     - Export `pub fn resolve_stdio_command_with_pathext(command: &str, project_root: &Path, search_path: Option<&OsStr>, pathext: Option<&OsStr>) -> Result<PathBuf>`.
     - For a bare command (no `/` or `\`), when `pathext` is `Some(exts)`:
       - Split `exts` on `';'`, trimming whitespace and keeping non-empty entries that start with `'.'`.
       - In each absolute `search_path` directory, try the exact `command` first, then each `ext` in `PATHEXT` order (skipping `ext` if `command` already ends with `ext` ASCII case-insensitively), accepting the first executable regular file and canonicalizing it.
     - Keep all existing validation (empty command, relative path rejection, workspace containment rejecting binaries inside `project_root` unless under `.orrery/`).
     - Update `pub fn resolve_stdio_command(command: &str, project_root: &Path, search_path: Option<&OsStr>) -> Result<PathBuf>` to delegate to `resolve_stdio_command_with_pathext`:
       - On `#[cfg(windows)]`: pass `std::env::var_os("PATHEXT").or_else(|| Some(std::ffi::OsString::from(".COM;.EXE;.BAT;.CMD")))`.
       - On `#[cfg(not(windows))]`: pass `None`.

Must still work:
  - All existing `docker.rs`, `llm.rs`, and `mcp.rs` tests, plus `--features live-backends` compilation.

Drops: none

Tests:
  - `cli_driver_surfaces_stream_emit_error` (`crates/orrery-core/src/llm.rs`): configures `CliContainerDriver` with a `MockContainerBackend` emitting one output line and a `LiveStreamHub` after `hub.close_writer_for_test()` -> `run_turn` returns `Err(Error::Security { .. })` and the mock container is removed (`ContainerState::Missing`).
  - `resolve_stdio_command_with_pathext_resolves_in_order_and_enforces_workspace_boundary` (`crates/orrery-core/src/mcp.rs`): creates executable `tool.EXE` and `tool.CMD` in a temp dir outside `project_root` and calls `resolve_stdio_command_with_pathext("tool", &project_root, Some(&search_path), Some(OsStr::new(".COM;.EXE;.CMD")))` -> resolves `tool.EXE`; calling with `".CMD;.EXE"` resolves `tool.CMD`; placing `ws-tool.EXE` inside `project_root` (outside `.orrery/`) returns `Err(Error::Validation { .. })`.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo check -p orrery-core --all-targets --features live-backends --locked && grep -q 'pub fn resolve_stdio_command_with_pathext' crates/orrery-core/src/mcp.rs && grep -q 'fn cli_driver_surfaces_stream_emit_error' crates/orrery-core/src/llm.rs && grep -q 'fn resolve_stdio_command_with_pathext_resolves_in_order_and_enforces_workspace_boundary' crates/orrery-core/src/mcp.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```

### STEP 208: Fix P2 core edge cases in `plan.rs`, `stream_log.rs`, and `config.rs` (`BUG-0052`)

* **Recommended Command:** `/goal`

```text
[STEP_ID]
STEP 208: Fix inline backtick fence parsing in `plan.rs`, saturating byte addition and monotonic raw-run tie-breaking in `stream_log.rs`, and remove the non-test `unreachable!()` in `config.rs` (`BUG-0052`).

[SCOPE_LOCK]
ALLOWED_FILES:
  - crates/orrery-core/src/plan.rs
  - crates/orrery-core/src/stream_log.rs
  - crates/orrery-core/src/config.rs
READ_ONLY_REFS:
  - crates/orrery-core/src/plan.rs:41-58 (parse_fence_open)
  - crates/orrery-core/src/stream_log.rs:100-130 (LogWriter::write_line)
  - crates/orrery-core/src/stream_log.rs:180-235 (LogWriter::write_raw, prune_raw_runs)
  - crates/orrery-core/src/config.rs:2810-2833 (ConfigStore::catalog_entries)
FORBIDDEN_SCOPE:
  - Any file not listed in ALLOWED_FILES. Do not alter `RAW_RUNS_KEPT` or `CatalogEntry` public types.

[PRE_GATE]
grep -q 'fn writer_error_emits_on_final_event_without_second_emit' crates/orrery-core/src/stream_log.rs

[MUTATION_SPEC]
Goal: Eliminate three P2 edge-case defects in `orrery-core`: inline triple-backtick spans falsely opening code fences, unchecked `u64` size additions and random UUIDv4 tie-breaking in `LogWriter`, and the sole non-test `unreachable!()` in `ConfigStore::catalog_entries`.

Contract & Behavior:
  1. `parse_fence_open` (`crates/orrery-core/src/plan.rs`):
     - Per CommonMark §4.5, when the opening fence character is `` ` `` (`b'`'`), return `None` if the remainder of the line after the opening backtick run (`&rest[run_len..]`) contains another `` ` `` character (so inline code spans such as ```` ```inline``` ```` at line start are not treated as fenced code blocks).
     - Tilde (`~`) fences remain unaffected.
  2. `LogWriter` (`crates/orrery-core/src/stream_log.rs`):
     - Replace unchecked `+` / `+=` on byte sizes in `write_line` and `write_raw` with `saturating_add`.
     - Track a monotonically increasing sequence counter (`raw_run_seq: HashMap<PathBuf, u64>` + `next_raw_seq: u64`) on `LogWriter`, assigning a new sequence number when a raw run directory is created in `write_raw` and pruning its entry when `prune_raw_runs` removes that directory.
     - In `prune_raw_runs`, sort directories newest-first by `(modified, seq, file_name)` (where `seq` defaults to `0` for pre-existing directories from prior processes) so equal-`mtime` runs created in the same process keep the `RAW_RUNS_KEPT` most recently created runs deterministically regardless of UUIDv4 sort order.
  3. `ConfigStore::catalog_entries` (`crates/orrery-core/src/config.rs`):
     - Replace `BTreeMap<String, (bool, bool)>` and `(false, false) => unreachable!()` with `BTreeMap<String, CatalogSource>` (inserting `CatalogSource::Global` for global IDs, then upgrading to `CatalogSource::ProjectOverridesGlobal` or inserting `CatalogSource::Project` for project IDs) so no non-test `unreachable!()` remains in `config.rs`.

Must still work:
  - All existing `plan.rs`, `stream_log.rs`, and `config.rs` tests, including `acceptance_fixture_counts_plan_steps` and existing `catalog_entries` tests.

Drops: none

Tests:
  - `inline_triple_backticks_at_line_start_not_a_fence` (`crates/orrery-core/src/plan.rs`): parses a plan whose step body starts a line with ```` ```inline``` ```` and has no closing fence -> returns `Ok` and preserves the inline code span in the step body.
  - `prune_raw_runs_keeps_newest_by_seq_on_equal_mtime` (`crates/orrery-core/src/stream_log.rs`): creates a `LiveStreamHub` and calls `emit_raw` for 7 distinct UUIDs where the first 2 are lexicographically larger (`ffffffff-...`, `fffffffe-...`) than the last 5 (`00000001-...`..`00000005-...`), then calls `flush()` -> the 5 most recently created run directories exist and the 2 earliest were pruned.
  - `catalog_entries_classifies_global_project_and_override` (`crates/orrery-core/src/config.rs`): writes a global-only agent, a project-only agent, and an agent present in both global and project dirs -> `catalog_entries()` returns `Global`, `Project`, and `ProjectOverridesGlobal` respectively.

[POST_GATE]
cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && grep -q 'fn inline_triple_backticks_at_line_start_not_a_fence' crates/orrery-core/src/plan.rs && grep -q 'fn prune_raw_runs_keeps_newest_by_seq_on_equal_mtime' crates/orrery-core/src/stream_log.rs && grep -q 'fn catalog_entries_classifies_global_project_and_override' crates/orrery-core/src/config.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0 and report verification status.
```
