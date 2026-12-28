# Phase AK2 Authoritative Interface Reference

**Phase goal:** Resolve all high- and medium-priority defects from the Phase AK review (`BUG-0105`–`BUG-0112`, `TASK-0193`) across `orrery-core`, `orrery-cli`, and `orrery-tui` so native phased staging, Gate 1 plan binding, contract linting, blind/contract review rollback, Gate 2 `neb` triage, 80×24 TUI modals, and non-blocking TUI lifecycle execution work end-to-end against real `orrery` and `neb` binaries before closing `FEAT-0008`/`FEAT-0009`/`FEAT-0010` and tagging `v0.2.0`.

**Scope:** `orrery_core` (`crates/orrery-core/src/lifecycle.rs`), `orrery_cli` (`crates/orrery-cli/src/commands.rs`, `crates/orrery-cli/tests/cli_smoke.rs`), and `orrery_tui` (`crates/orrery-tui/src/{app.rs,widgets.rs,bridge.rs}`). Supersedes `.phased/interfaces/phase-AK.md` where updated below.

---

## §1 Shared Types & Data Structures

### §1.1 `LifecycleState` (`crates/orrery-core/src/lifecycle.rs`)
Add one optional, backward-compatible field to `LifecycleState` (preserving `#[serde(deny_unknown_fields)]` and all existing fields from `.phased/interfaces/phase-AK.md` §1.5):
- `#[serde(default, skip_serializing_if = "Option::is_none")] pub gate1_plan_sha256: Option<String>`
- Existing `.orrery/lifecycle_state.toml` files omitting `gate1_plan_sha256` deserialize cleanly with `gate1_plan_sha256: None`.
- Any exhaustive `LifecycleState { ... }` struct literal in tests (e.g., `crates/orrery-tui/src/bridge.rs:5580`) must include `gate1_plan_sha256: None` or `..LifecycleState::default()`.

### §1.2 `EngineController` Background Lifecycle Task (`crates/orrery-tui/src/bridge.rs`)
Extend `EngineController` with private fields for race-free tracked non-blocking lifecycle subprocess execution (with `type LifecycleTaskResult = std::result::Result<(LifecycleState, String), String>;`):
- `lifecycle_task: Option<JoinHandle<()>>`
- `lifecycle_result_tx: mpsc::Sender<LifecycleTaskResult>` and `lifecycle_result_rx: mpsc::Receiver<LifecycleTaskResult>` (capacity 4, initialized in `EngineController::new`)
- `pending_lifecycle_result: Option<LifecycleTaskResult>` (populated by `next_event()` upon `lifecycle_result_rx.recv()`, consumed by `poll_finished()`).

---

## §2 Core Lifecycle Contracts (`crates/orrery-core/src/lifecycle.rs`)

Error variants remain those in `crates/orrery-core/src/lib.rs:17-68`: `Error::Io`, `Error::PathTraversal`, `Error::Validation`, `Error::Security`, `Error::Engine`.

### §2.1 Argon Contract Linter Fixes (`lint_plan_contract` — `BUG-0109`)
1. **Header backtick & `none` parsing:**
   - For `**Base gate:**` and `**Forbidden paths:**`, extract the **first** `` `...` `` span when a backtick pair is present (ignoring any trailing prose after the closing backtick, such as `` `cargo test` (sandbox)``); fall back to trimmed raw text only when no backtick pair exists.
   - For `**Forbidden paths:**`, treat `"none"` (case-insensitive) or a placeholder starting with `<` as an empty forbidden list (matching `scripts/phased-step.sh:118-122`), never as a literal forbidden path `"none"`.
2. **Non-empty `Up Next` requirement:**
   - If `agent_steps + user_steps == 0` (missing `### Up Next` section or zero valid numeric step/user rows), emit `LintDiagnostic { step_id: None, code: "up_next.empty".into(), message: ... }`.
3. **Cumulative `(NEW)` file tracking across steps:**
   - Iterate `up_next_steps` in table order while maintaining a `BTreeSet<String>` of normalized relative paths declared with `(NEW)` by earlier steps in the same phase.
   - A non-glob `ALLOWED_FILES` entry not marked `(NEW)` passes existence validation if `repo_root.join(path).exists()` **or** `created_paths` contains its normalized relative path (stripping leading `./`).
   - Any valid non-glob, non-traversal entry marked `(NEW)` is inserted into `created_paths` after validating the step so subsequent steps in `up_next_steps` can reference it without `(NEW)`.

### §2.2 Triage Card Parsing Fixes (`parse_finding_triage_cards` & `parse_disposition_token` — `BUG-0110`)
1. **Markdown code-fence tracking:**
   - Track fenced code blocks (`parse_fence_open` / `is_fence_close`, matching `lint_plan_contract`) throughout `parse_finding_triage_cards`.
   - Lines inside fenced code blocks must never exit `in_triage_section`, open a new `### Card ` entry, or overwrite card metadata fields (`Class`, `Location`, `Recommended disposition`).
2. **Leading-token disposition parsing (`parse_disposition_token`):**
   - Inspect **only** the leading disposition token after `**Recommended disposition:**` (after trimming leading whitespace and optional wrapping backticks):
     - If the trimmed text begins with `[`, slice up to the first `]` (inclusive) and match strictly case-insensitively: `[next-phase]` / `[next_phase]` -> `Some(FindingDisposition::NextPhase)`, `[backlog]` -> `Some(FindingDisposition::Backlog)`, `[drop]` -> `Some(FindingDisposition::Drop)`. Ignore all trailing rationale text after `]`.
     - Otherwise, take only the leading token before `—`, ` - `, or ASCII whitespace (stripping optional wrapping backticks) and match strictly case-insensitively: `next-phase` / `next_phase` -> `Some(FindingDisposition::NextPhase)`, `backlog` -> `Some(FindingDisposition::Backlog)`, `drop` -> `Some(FindingDisposition::Drop)`. Ignore all trailing rationale text.
     - Return `None` for unrecognized leading tokens.

### §2.3 Blind & Contract Review Stage Rollback (`execute_review_blind` & `execute_review_contract` — `BUG-0107`)
1. **`execute_review_blind`:**
   - Capture `prior_stage = state.stage` before persisting `LifecycleStage::ReviewBlindRunning`.
   - If any subsequent operation fails before `ReviewBlindSealed` is saved (`runner.run` I/O error, non-zero exit code, `.tracker/` `Error::Security` mutation, `fs::read_to_string` error, `compute_blind_seal` error, or `snapshot_tracker_tree` error), restore `state.stage = prior_stage`, stamp `state.updated_at`, call `save_lifecycle_state(orrery_dir, &state)` (best-effort without masking the original error), and return the original `Err`.
2. **`execute_review_contract`:**
   - After persisting `LifecycleStage::ReviewContractRunning`:
     - On any **non-security** error (`runner.run` I/O error, non-zero exit code, `fs::read_to_string` error, `compute_blind_seal` error, or `snapshot_tracker_tree` error), restore `state.stage = LifecycleStage::ReviewBlindSealed`, stamp `state.updated_at`, persist via `save_lifecycle_state` (best-effort without masking the original error), and return the original `Err` so a retry is immediately possible without re-running `ReviewBlind`.
     - On **security** errors (blind-seal SHA-256 mismatch or `.tracker/` hash mismatch before or after `contract_cmd`), set `seal.verified = false`, restore `state.stage = LifecycleStage::ReviewBlindSealed`, stamp `state.updated_at`, save atomically, and return `Err(Error::Security { .. })` (retrying `ReviewContract` will still abort at the pre-check with `Error::Security`).

### §2.4 Gate 1 Plan SHA-256 Binding & Relative-Path Staging (`prepare_gate1`, `reject_gate1`, `stage_phase` — `BUG-0108`, `BUG-0105`)
1. **`prepare_gate1`:**
   - Reads raw plan bytes (`Error::Io` on read error), computes `plan_sha256 = crate::plan::sha256_hex(&bytes)`, and persists `state.gate1_plan_sha256 = Some(plan_sha256)` along with `stage = LifecycleStage::Gate1AwaitingApproval`, `gate1_approved = false`, `gate1_rejection = None`.
2. **`reject_gate1`:**
   - Sets `state.gate1_approved = false`, `state.gate1_plan_sha256 = None`, `state.gate1_rejection = Some(trimmed)`, `state.stage = LifecycleStage::PlanDrafted`, and saves atomically.
3. **`stage_phase`:**
   - Stage & approval guard (before any lint or subprocess runs):
     - Require `state.stage == LifecycleStage::Gate1AwaitingApproval` (`Error::Validation { field: "lifecycle.stage", .. }` otherwise).
     - Require `state.gate1_approved == true` (`Error::Validation { field: "lifecycle.gate1_approved", .. }` otherwise).
     - Read raw bytes of `plan_path`, compute `current_sha = crate::plan::sha256_hex(&bytes)`, and require `state.gate1_plan_sha256.as_deref() == Some(current_sha.as_str())` (`Error::Validation { field: "lifecycle.gate1_plan_sha256", .. }` if missing or mismatched — blocks post-approval plan edits).
   - Re-run `lint_plan_contract` and `run_rktb_audit` and validate both.
   - Relativize `plan_path` against `repo_root`:
     - If `plan_path` is relative, validate with `crate::config::validate_safe_relative_path(plan_path, "lifecycle.plan_path")?` and verify containment within `repo_root`.
     - If `plan_path` is absolute, derive the relative path by stripping canonical `repo_root` (or raw `repo_root`, canonicalizing `plan_path` if needed), rejecting any path outside `repo_root` with `Error::PathTraversal { path: plan_path.to_path_buf() }`, and validating the resulting relative path.
     - Format `rel_plan_str` as a clean relative path string (no leading `/`, no `..`, normalized `/` separators).
   - Run the 4 deterministic staging commands in strict order via `runner`:
     1. `neb --root <repo_root> plan import <rel_plan_str> --write`
     2. `scripts/phased-step.sh new-phase --plan <rel_plan_str>`
     3. `orrery ingest <rel_plan_str> --marker <step_marker>`
     4. `orrery config set limits.max_deferred_steps <max_deferred_limit>`
   - On full success, set `state.stage = LifecycleStage::Staged`, `state.gate1_approved = false`, `state.gate1_plan_sha256 = None`, stamp `updated_at`, save atomically, and return `StageReport`.

### §2.5 Real `neb bug` + `neb status` Gate 2 Triage & Incremental Persistence (`apply_gate2_triage` — `BUG-0106`, `BUG-0108`)
1. Pre-flight validation (zero subprocesses run on failure):
   - Require `state.stage == LifecycleStage::Gate2AwaitingTriage`.
   - Validate every finding has a unique matching `FindingDecision` and no unknown `card_id` exists.
   - If any finding already has `finding.decision == Some(prev)` from an earlier partial run and `prev != requested_disposition`, return `Err(Error::Validation { field: "lifecycle.triage_decisions", .. })`.
2. Per-finding execution & incremental persistence (`0..state.triage_findings.len()`):
   - If `finding.decision == Some(disposition)` (already applied in an earlier partial failure), increment the corresponding report counter (`next_phase_count` / `backlog_count` / `dropped_count`) and skip invoking `neb` (idempotent retry — zero duplicate items).
   - Otherwise:
     - `FindingDisposition::NextPhase`:
       1. Invoke `neb --root <repo_root> bug --json -- <title>` (never pass `--status`; always pass `--` immediately before `<title>`).
       2. Parse created item ID from stdout JSON (`{"id": "..."}` or `{"item": {"id": "..."}}`; must be non-empty, contain no whitespace, and not start with `-`; return `Error::Engine { step_number: 0, message }` on invalid JSON or missing/invalid ID).
       3. Invoke `neb --root <repo_root> status <id> pending`.
       4. Append both formatted command strings to `commands_run` and increment `next_phase_count`.
     - `FindingDisposition::Backlog`:
       1. Invoke `neb --root <repo_root> bug --phase backlog --json -- <title>` (never pass `--status`; always pass `--` immediately before `<title>`).
       2. Parse created item ID from stdout JSON (same rules).
       3. Invoke `neb --root <repo_root> status <id> pending`.
       4. Append both formatted command strings to `commands_run` and increment `backlog_count`.
     - `FindingDisposition::Drop`:
       1. Invoke no `neb` command; increment `dropped_count`.
   - Immediately after each finding completes, record `state.triage_findings[idx].decision = Some(disposition)`, stamp `state.updated_at`, and call `save_lifecycle_state(orrery_dir, &state)?` (keeping `state.stage == LifecycleStage::Gate2AwaitingTriage` until the entire triage finishes).
3. Finalization:
   - If `repo_root.join(".rocket").is_dir()`, invoke `rktb --path <repo_root> pull` and append to `commands_run`.
   - Set `state.stage = LifecycleStage::Complete`, `state.gate1_approved = false`, `state.gate1_plan_sha256 = None`, stamp `state.updated_at`, save atomically, and return `TriageApplyReport`.

---

## §3 CLI & TUI Contracts

### §3.1 CLI Phased Marker Defaulting (`crates/orrery-cli/src/commands.rs` — `BUG-0105`)
- `resolve_lifecycle_marker(store: &ConfigStore, marker: Option<String>) -> String`:
  - If `marker` is `Some(m)`, return `m`.
  - Else if `store.load_project()` succeeds and `cfg.step_marker` is non-empty AND `cfg.step_marker != "## Step "` (the non-phased `ProjectConfig::default_template` default), return `cfg.step_marker`.
  - Otherwise return `"### STEP ".to_string()`.
- Existing mock `CommandRunner` tests in `commands.rs` (`lifecycle_cli_end_to_end_mock_runner_flow`) and `bridge.rs` (`RecordingCommandRunner`) must return valid JSON (`{"id":"BUG-0001"}`) when `program == "neb"` and `args` contains `"bug"`, and assert the updated `--plan <rel>` and `gate1_approved == false` post-completion invariants.

### §3.2 Non-Mock CLI Staging & Triage Integration Tests (`crates/orrery-cli/src/commands.rs`, `crates/orrery-cli/tests/cli_smoke.rs` — `TASK-0193`)
- `commands.rs`:
  - Add an in-process integration test running `Gate1Prepare` -> `Gate1Approve` -> `Stage` where `"orrery"` invocations inside `stage_phase` dispatch through real `Cli::try_parse_from` + `dispatch(...)` (`Command::Ingest` and `Command::Config(ConfigCmd::Set)`), covering both a freshly initialized repo (`cfg.step_marker == "## Step "`) and a custom `--plan docs/custom-plan.md` path, verifying `.orrery/project.toml` (`plan_path`, `step_marker`, `limits.max_deferred_steps`) is updated on disk without `Error::PathTraversal`.
  - Add a triage arg-contract test asserting `neb bug --json -- <title>` / `neb bug --phase backlog --json -- <title>` (including a title starting with `-`), zero `--status` flag on `neb bug`, and follow-up `neb status <ID> pending`.
- `tests/cli_smoke.rs`:
  - Add a compiled-binary smoke test running `CARGO_BIN_EXE_orrery` (`init` -> `lifecycle gate1-prepare` -> `lifecycle gate1-approve` -> `lifecycle stage`) with `PATH` prepended by the binary's parent directory plus a POSIX shell `neb` stub and a `scripts/phased-step.sh` in the `TempDir`, exercising real `orrery ingest` and `orrery config set` subprocesses end-to-end and verifying persisted `.orrery/project.toml` and `.orrery/lifecycle_state.toml`.

### §3.3 TUI 80×24 Modal Layout Fixes (`crates/orrery-tui/src/{widgets.rs,app.rs}` — `BUG-0111`)
1. **`Gate1Approval` pinned reject input:**
   - Add `gate1_body_height(inner: Rect, rejecting: bool) -> u16`: returns `inner.height.saturating_sub(3)` when `rejecting && inner.height >= 4`, else `inner.height.saturating_sub(1)`.
   - Remove the inline `if rejecting { ... }` lines from `gate1_paragraph(...)`.
   - In `render_gate1_modal`, when `rejecting && inner.height >= 4`, render a pinned 2-row reject strip at `Rect::new(inner.x, inner.y + inner.height - 3, inner.width, 2)` directly above `footer_rect` (Row 0: `"Reject reason (Enter to submit, Esc to close):"` truncated to `inner.width` in `alert` style; Row 1: `> <input>_` tail-fitted to `inner.width` in `bright` style so the cursor `_` and newest typed characters remain visible regardless of input length or `Drops:` count). Both rows use `.bg(theme.panel_bg())`.
   - Update `modal_scroll_max` (`widgets.rs:947-960`) to use `gate1_body_height(inner, *rejecting)`.
2. **`Gate2Triage` 3-row detail pane single-line truncation:**
   - In `render_gate2_modal`'s `detail_rect` (`height == 3`), truncate each of the 3 detail lines (`Selected: ...`, `Location: ...`, `Title: ...`) to `usize::from(inner.width)` display columns using `truncate_to_display_width` so long `Location:` (>56 cols at `80×24`) or long `class` values never wrap onto row 2 and `Title:` always renders visibly on row 2.

### §3.4 TUI Non-Blocking Lifecycle Execution & Symlink Containment (`crates/orrery-tui/src/bridge.rs` — `BUG-0112`)
1. **Symlink containment on `ReviewBlind`:**
   - Build the relative review path `default_review_path(Path::new(""), &app.lifecycle.phase_id)` (`.phased/reviews/phase-<slug>.md`) and resolve/validate it synchronously via `self.store.resolve_safe_path(&rel_review_path)?` before spawning; any symlink escaping `project_root` fails immediately with `Error::PathTraversal`.
2. **Tracked non-blocking background execution for subprocess lifecycle actions:**
   - Subprocess-executing lifecycle actions (`AppAction::LifecycleLint`, `AppAction::ReviewBlind`, `AppAction::ReviewContract`, `AppAction::Gate2ApplyTriage`):
     - Check `self.has_running_task()` -> set `app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into())` and return `Ok(false)`.
     - Validate safe paths synchronously (`plan_path` for `LifecycleLint`, `review_path` for `ReviewBlind`).
     - Spawn `self.lifecycle_task = Some(tokio::spawn(async move { let res = ... tokio::task::spawn_blocking(move || ...).await ...; let _ = result_tx.send(res).await; }))`, set an in-progress `app.status_message`, and return `Ok(true)` immediately so `run_event_loop_with_poll_interval` stays responsive to redraws, key events, and `SIGTERM`.
   - Local TOML-only lifecycle actions (`Gate1Approve`, `Gate1Reject`, `ResumePhaseIssue`) remain fast synchronous checks/writes inside `handle_action` (still guarded by `self.has_running_task()`).
   - `has_running_task(&self) -> bool` returns `true` whenever `self.task.as_ref().is_some_and(|t| !t.is_finished())` or `self.lifecycle_task.is_some()` (blocking concurrent edits, `AppAction::Run`, and `disk_poll_interval` reloads until `poll_finished` reaps the result).
   - `AppAction::Interrupt`: when `self.task` is absent/finished and `self.lifecycle_task.is_some()`, sets `app.status_message = Some("Lifecycle command in progress; wait for completion or quit".into())` and returns `Ok(false)`.
   - `EngineController::next_event()` selects on `Some(res) = self.lifecycle_result_rx.recv() => { self.pending_lifecycle_result = Some(res); BridgeInput::Tick }` so completion wakes the event loop immediately without racing against `JoinHandle::is_finished()` and without causing idle redraws (`BUG-0042` preserved).
   - `EngineController::poll_finished(app)` checks `self.pending_lifecycle_result.take().or_else(|| self.lifecycle_result_rx.try_recv().ok())` (falling back to reaping `self.lifecycle_task` if `is_finished()` after an abort/panic without a channel message):
     - Clears `self.lifecycle_task = None` (awaiting the already-completing handle).
     - On `Ok((state, msg))`: updates `app.lifecycle = state` and `app.status_message = Some(msg)`.
     - On `Err(err_text)` (or unexpected join error): sets `app.status_message = Some(err_text)` AND performs a best-effort `if let Ok(disk_state) = load_lifecycle_state(&self.store.orrery_dir()) { app.lifecycle = disk_state; }` so disk-persisted failure state (such as `seal.verified = false` on `Error::Security` or incremental `finding.decision` writes on partial triage failure) never stays stale in memory.
     - Returns `true` for redraw.
   - `run_event_loop_with_poll_interval` refreshes `stamp = disk_stamp(&controller.store, &app.config.plan_path)` whenever `controller.poll_finished(app).await` returns `true` (so self-written `lifecycle_state.toml` updates do not trigger spurious external-reload banners).
   - `EngineController::shutdown(app)` awaits any in-flight `self.lifecycle_task` with a bounded timeout (`Duration::from_secs(5)`) and aborts on timeout so `SIGTERM`/quit exits cleanly.

---

## §4 Cross-Step Invariants & Ownership Boundaries

1. **Backward compatibility:** Existing `.orrery/project.toml`, `.orrery/phase.toml`, `.orrery/lifecycle_state.toml` (without `gate1_plan_sha256`), `.tracker/`, and `.rocket/` files remain 100% valid.
2. **No Python & no host-path leaks:** Pure Rust implementation (`language-priority.md`); `cli_smoke.rs` uses only POSIX `#!/bin/sh` stubs inside `TempDir`, with reserved placeholders (`example.com`, `192.0.2.0/24`, `testuser`) and zero host paths.
3. **Permanent regression invariants preserved:** `acceptance_fixture_counts_plan_steps`, `docs_use_plain_technical_wording`, `tui_action_parity`, `every_cell_has_black_or_panel_background`, `hit_test_corners`, `direct_keys_match_their_controls`, `BUG-0042` (zero idle 4 Hz redraws), `BUG-0048` (lazy keyring/Docker decoupling), and §9.20.5 `User`-step continuation.
4. **Workspace green at every step boundary:** Every step keeps `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked` green across all crates.

---

## §5 Nebulous Traceability

| Nebulous ID | Covered By Section(s) | Planned Step(s) |
| :--- | :--- | :--- |
| `BUG-0109` | `§2.1` | `STEP 256` |
| `BUG-0110` | `§2.2` | `STEP 256` |
| `BUG-0107` | `§2.3` | `STEP 256` |
| `BUG-0105` | `§2.4`, `§3.1` | `STEP 257` |
| `BUG-0106` | `§2.5`, `§3.1` | `STEP 257` |
| `BUG-0108` | `§1.1`, `§2.4`, `§2.5`, `§3.1` | `STEP 257` |
| `TASK-0193` | `§3.2` | `STEP 258` |
| `BUG-0111` | `§3.3` | `STEP 259` |
| `BUG-0112` | `§1.2`, `§3.4` | `STEP 260` |
| `FEAT-0009` | `§1.1`, `§2.1`–`§2.5` | `STEP 256`, `STEP 257` |
| `FEAT-0008` | `§2.4`, `§3.1`, `§3.2` | `STEP 257`, `STEP 258` |
| `FEAT-0010` | `§1.2`, `§3.3`, `§3.4` | `STEP 259`, `STEP 260` |
