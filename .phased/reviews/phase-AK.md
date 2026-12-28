# Phase AK review

Range: `86f0c793121918eee4c624b32a4361ffd8e891af..14f3fd490d7e90790883d58be5318127375d61b7`

## Independent pass

### What was traced
- Read full diffs of all 9 changed code/component files: `.rocket/components/orrery_core.toml`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/lifecycle.rs`, `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/src/commands.rs`, `crates/orrery-cli/tests/cli_smoke.rs`, `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs`, `crates/orrery-tui/src/widgets.rs`.
- Ran `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` (all passed).
- Checked deleted lines (no existing test assertions weakened or removed), keybinding collisions (`g`, `t`, `p`), 80×24 modal geometry/scroll math, symlink/path traversal containment, and sensitive data across the diff (none found).

### Findings

1. **`stage_phase` / `LifecycleCmd::Stage` passes an absolute `plan_path` to `orrery ingest`, which unconditionally rejects absolute paths (plus missing `--plan` on `phased-step.sh` and wrong default marker)** — `new defect`
   - **Location:** `crates/orrery-core/src/lifecycle.rs:1471, 1485-1494`; `crates/orrery-cli/src/commands.rs:1694-1703, 1886-1895` (invoking `Command::Ingest` at `crates/orrery-cli/src/commands.rs:264` → `crates/orrery-core/src/config.rs:2040`).
   - **Trigger:** Running `orrery lifecycle stage` (with or without `--plan`) against a real workspace with `StdCommandRunner`.
   - **Effect:** `resolve_lifecycle_plan_path` resolves via `ConfigStore::resolve_safe_path`, returning a canonical **absolute** path. `stage_phase` passes that absolute path directly to `orrery ingest <abs_path> --marker ...`. `Command::Ingest` calls `store.resolve_safe_path(&md_file)` → `validate_safe_relative_path`, which always rejects `Component::RootDir` with `Error::PathTraversal`. Because commands 1 (`neb plan import --write`) and 2 (`scripts/phased-step.sh new-phase`) already executed, `.tracker/` and `.orrery/phase.toml` are left mutated while staging always fails at command 3. Siblings: (a) `scripts/phased-step.sh new-phase` is invoked without `--plan <rel_path>`, so `--plan <custom.md>` runs `new-phase` against `STEPPED_IMPLEMENTATION_PLAN.md` instead; (b) `resolve_lifecycle_marker` falls back to `project.toml`'s `step_marker`, which defaults to `"## Step "` on a freshly initialized project (`crates/orrery-core/src/config.rs:317`), causing `orrery ingest` to fail/misparse phased `### STEP ` plans when `--marker` is omitted.

2. **`execute_review_contract` permanently wedges `LifecycleState` in `ReviewContractRunning` on command/I/O failure (sibling: `execute_review_blind` leaves stale `ReviewBlindRunning`)** — `new defect`
   - **Location:** `crates/orrery-core/src/lifecycle.rs:1892-1969` (sibling: `crates/orrery-core/src/lifecycle.rs:1831-1859`).
   - **Trigger:** `execute_review_contract` persists `stage = LifecycleStage::ReviewContractRunning` before invoking `contract_cmd` (line 1942), reading `seal.review_path` (line 1955), or computing the post-seal (line 1959). If `contract_cmd` fails to spawn, exits non-zero, or reading/sealing fails, it returns `Err` without restoring `stage = LifecycleStage::ReviewBlindSealed`.
   - **Effect:** Retrying `orrery lifecycle review-contract` (or TUI `[Contract]`) always fails at line 1892 (`ReviewContract requires ReviewBlindSealed stage, found ReviewContractRunning`). There is no recovery action short of re-running `review-blind` from scratch (overwriting the blind seal) or hand-editing `.orrery/lifecycle_state.toml`. Similarly, a failed `execute_review_blind` leaves `stage = ReviewBlindRunning` persisted on disk.

3. **`stage_phase` permits Gate 1 approval bypass across post-approval plan edits and across subsequent phases** — `new defect`
   - **Location:** `crates/orrery-core/src/lifecycle.rs:1450-1528` and `2135-2137`.
   - **Trigger:** (a) Run `gate1-prepare` and `gate1-approve`, then edit `STEPPED_IMPLEMENTATION_PLAN.md` (adding/altering `Drops:` or changing `Phase goal`) and run `stage_phase`; or (b) finish Phase N (`stage = Complete`, leaving `gate1_approved = true`), draft Phase N+1, and run `orrery lifecycle stage` without `gate1-prepare` or `gate1-approve`.
   - **Effect:** `stage_phase` checks only `if !state.gate1_approved` (line 1458). It does not require `state.stage == LifecycleStage::Gate1AwaitingApproval`, does not check a SHA-256 of the approved plan (or even `phase_id`/`drops` equality), and never resets `gate1_approved = false` on `Staged` or `Complete`. Unapproved plans and destructive drops can be staged directly.

4. **`lint_plan_contract` falsely rejects multi-step phases referencing a prior step's `(NEW)` file, fails on trailing prose after backticks, and accepts missing/empty `Up Next`** — `new defect`
   - **Location:** `crates/orrery-core/src/lifecycle.rs:628-635, 790-810, 892-972`.
   - **Trigger:**
     - (a) STEP 1 lists `- src/new_mod.rs (NEW)` and STEP 2 in the same phase edits `- src/new_mod.rs` (not `(NEW)` because STEP 1 creates it). `validate_allowed_files` checks only `repo_root.join(path).exists()` without accumulating `(NEW)` files from earlier steps, emitting a false-positive `step.allowed_file_missing` error.
     - (b) A header like ``**Base gate:** `cargo test` (sandbox)`` or ``**Forbidden paths:** `none` ``: `strip_wrapping_backticks` returns the raw line with backticks and trailing prose whenever anything follows the closing backtick (breaking every `[POST_GATE]` `step.post_gate_base_gate` check), and `none` is treated as a literal forbidden path `"none"` (unlike `scripts/phased-step.sh:118-122`).
     - (c) A plan with `**Phase goal**` and `**Base gate**` but no `### Up Next` section (or 0 rows) passes lint with 0 diagnostics (`agent_steps = 0, user_steps = 0`).

5. **`parse_disposition_token` misclassifies `[backlog]`/`[drop]` cards whose rationale mentions `next-phase` or `backlog`, and `parse_finding_triage_cards` ignores markdown code fences** — `new defect`
   - **Location:** `crates/orrery-core/src/lifecycle.rs:1716-1730, 1749-1810`.
   - **Trigger:**
     - (a) A card line `- **Recommended disposition:** [backlog] — defer rather than next-phase` or `[drop] — skip backlog`. `parse_disposition_token` scans the entire line via substring `.contains(...)` in fixed precedence order (`next-phase` > `backlog` > `drop`), silently misclassifying `[backlog]` as `NextPhase` and `[drop]` as `Backlog`/`NextPhase`.
     - (b) A fenced code block inside `## Finding Triage Cards` containing any `## ` heading line exits `in_triage_section` at lines 1757-1763 and silently drops all remaining cards.

6. **`apply_gate2_triage` partial failure causes duplicate `neb` filings on retry, and titles starting with `-` are passed as CLI flags** — `new defect`
   - **Location:** `crates/orrery-core/src/lifecycle.rs:2051-2137`.
   - **Trigger:** (a) Card 1 succeeds via `neb bug`, then Card 2 or `rktb pull` fails; `apply_gate2_triage` returns `Err` before `save_lifecycle_state`, leaving `card-1`'s `decision` unset so retrying files Card 1 a second time. (b) A finding title starting with `-` (e.g. `"-m flag ignored"`) is passed without `--`, causing `neb` to parse it as a CLI flag.

7. **TUI `Gate1Approval` reject prompt is off-screen with long `Drops:`, and `Gate2Triage` detail pane clips `Title:` when `Location:` wraps at 80×24** — `new defect`
   - **Location:** `crates/orrery-tui/src/widgets.rs:2334-2346, 2527-2570`; `crates/orrery-tui/src/app.rs:3153-3222`.
   - **Trigger:**
     - (a) At 80×24 (`body_h = 15`), when `Gate1Approval` has ≥12 lines of `Drops:` and the user presses `x`, the `"Reject reason ... > _"` prompt is appended at the bottom while `scroll` remains `0`, rendering the active text input off-screen; typing does not scroll to keep the input visible.
     - (b) In `Gate2Triage` at 80×24 (`inner.width = 66`), `detail_rect` is fixed at 3 rows for 3 wrapped lines (`Selected:`, `Location:`, `Title:`). Any `Location:` longer than 56 columns wraps onto row 3, pushing `Title:` completely outside `detail_rect`.

8. **TUI lifecycle actions run synchronous subprocesses on the Tokio event loop, hardcode `("true", &[])` for review passes, and skip symlink containment on `default_review_path`** — `new defect`
   - **Location:** `crates/orrery-tui/src/bridge.rs:815-907`.
   - **Trigger:**
     - (a) `LifecycleLint`, `ReviewBlind`, `ReviewContract`, and `Gate2ApplyTriage` call `StdCommandRunner` (`std::process::Command::output`) synchronously inside `async fn handle_action`, blocking TUI redraws, key input, and signal handling while `rktb`/`neb` run.
     - (b) `AppAction::ReviewBlind` (line 867) and `AppAction::ReviewContract` (line 883) hardcode `("true", &[])` instead of a configured review command, so the TUI can only seal/parse an externally created review file; and `default_review_path` (line 860) is passed to `execute_review_blind` without `store.resolve_safe_path`, allowing a symlink at `.phased/reviews/phase-<id>.md` to read outside `project_root`.

9. **`LifecycleStage::Running` is never transitioned to, and `orrery run` writes `.orrery/lifecycle_state.toml` on deferral without clearing `NeedsPhaseIssue` on `orrery resume`** — `new defect`
   - **Location:** `crates/orrery-core/src/lifecycle.rs:155`; `crates/orrery-cli/src/commands.rs:1338-1376`; `crates/orrery-tui/src/bridge.rs:244-264`.
   - **Trigger:** Starting or completing a run via `orrery run` or TUI `[Run]` never updates `LifecycleState.stage` to `Running` (dead enum variant). On deferral, `record_phase_issue_route` writes `.orrery/lifecycle_state.toml` (`NeedsPhaseIssue`) even in non-lifecycle projects, and subsequent recovery via `orrery resume` / `orrery mark` leaves `stage` stuck in `NeedsPhaseIssue`.

10. **`RunOutcome::DeferLimitReached` CLI exit code changed from `3` to `5`** — `regression`
    - **Location:** `crates/orrery-cli/src/commands.rs:1319-1378`; `crates/orrery-core/src/lifecycle.rs:1285`.
    - **Trigger:** `orrery run` hitting `limits.max_deferred_steps`.
    - **Effect:** At `<base>`, `DeferLimitReached` exited with status `3` (matching `AwaitingOperator`); at `HEAD`, it exits with `5`. Any existing caller checking exit code `3` for defer-limit stops will misclassify the exit status.

11. **Staging and triage tests mock all external commands, masking broken `orrery ingest <abs_path>` invocation** — `test defect`
    - **Location:** `crates/orrery-core/src/lifecycle.rs:2646-2744, 3055-3207`; `crates/orrery-cli/src/commands.rs:8373-8588`.
    - **Trigger:** Tests for `stage_phase`, `apply_gate2_triage`, and `LifecycleCmd::Stage` inject mock `CommandRunner` implementations that always return exit 0 without exercising real `orrery ingest` argument validation (or verifying relative `plan_path`).
    - **Effect:** Finding 1 fails 100% of real `orrery lifecycle stage` runs while the test suite passes green.

### What was not checked
- Live invocation of external CLIs (`neb`, `rktb`, `scripts/phased-step.sh new-phase`) against a real `.tracker/` and `.rocket/` workspace (deferred past blind seal; `neb` is outside the sandbox and `.tracker/` / plan files are off-limits during the blind pass).
- Interactive rendering in a real terminal emulator / TTY (checked via `TestBackend` tests and 80×24 coordinate arithmetic).
- Documentation files (`docs/`, `README.md`), which were excluded from the blind code diff pass.

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step & interface verification (`STEP 250`–`STEP 255` vs `.phased/interfaces/phase-AK.md`)
- **All 6 steps completed with zero deferrals and zero amendments** (`66c5a0c`..`14f3fd4`; `TASK-0187`..`TASK-0192` closed; no files in `.phased/amendments/` or new entries in `.phased/deferred/`).
- **Static & blueprint gates:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `docs_use_plain_technical_wording`, `tui_action_parity`, and `rktb --path /srv/devshare/Orrery audit --strict` (`No audit findings.`, 0 `[ERROR]`, 0 `[WARN] HierarchyDrift`) all pass. Running `orrery lifecycle lint` against Orrery's own `STEPPED_IMPLEMENTATION_PLAN.md` passes (`Phase: AK`, 6 agent steps, 0 user steps, `max_deferred_steps=2`).
- **Critical runtime/contract failures discovered on live CLI verification:**
  1. **Live `neb bug --help` proves `.phased/interfaces/phase-AK.md` §2.2 (lines 147–148) and `apply_gate2_triage` (`crates/orrery-core/src/lifecycle.rs:2060-2095`) pass an invalid `--status pending` flag.** `neb bug` accepts only `--root`, `-s/--scope`, `--json`, `-p/--phase`, `--severity`, and `-d/--desc` — there is no `--status` option. Every real `orrery lifecycle triage` / TUI `[Apply]` invocation with any `next-phase` or `backlog` finding fails 100% of the time against the real `neb` binary. Creating a pending bug requires `neb --root <root> bug [--phase backlog] --json -- <title>` followed by `neb --root <root> status <NEW-ID> pending`.
  2. **`stage_phase` + `LifecycleCmd::Stage` always fails against real `orrery ingest`** (Independent Finding 1): `resolve_lifecycle_plan_path` returns a canonical absolute path, which `Command::Ingest` rejects via `validate_safe_relative_path` (`Error::PathTraversal`) after `neb plan import --write` and `scripts/phased-step.sh new-phase` have already mutated `.tracker/` and `.orrery/phase.toml`.
- **Origin assignment for every Independent Pass finding:**
  - Finding 1 (`stage_phase` absolute path to `orrery ingest` + missing `--plan` on `phased-step.sh` + `"## Step "` fallback): `coder` (note: `.phased/interfaces/phase-AK.md` §3.2 also specified `cfg.step_marker` fallback, contributing to the `"## Step "` default on fresh repos).
  - Finding 2 (`execute_review_contract` wedged in `ReviewContractRunning`; `execute_review_blind` stale `ReviewBlindRunning`): `coder`.
  - Finding 3 (`stage_phase` Gate 1 approval bypass across plan edits / subsequent phases): `coder`.
  - Finding 4 (`lint_plan_contract` `(NEW)` multi-step false positive, trailing backtick prose / `none`, empty `Up Next`): `coder`.
  - Finding 5 (`parse_disposition_token` substring precedence on rationale text, `parse_finding_triage_cards` missing code-fence tracking): `coder`.
  - Finding 6 (`apply_gate2_triage` invalid `neb bug --status pending`, partial-failure duplicates, leading `-` titles): `plan` (`--status pending` specified in §2.2) + `coder` (partial failure & `--` separator).
  - Finding 7 (TUI `Gate1Approval` off-screen reject prompt, `Gate2Triage` `Title:` clipped when `Location:` wraps at 80×24): `coder`.
  - Finding 8 (TUI synchronous subprocess blocking on Tokio event loop, missing symlink check on `default_review_path`, hardcoded `("true", &[])` review commands): `coder` (event-loop blocking contradicts Phase D `STEP 46`, missing `resolve_safe_path`); `plan` (hardcoded `("true", &[])` explicitly specified in §3.3).
  - Finding 9 (`LifecycleStage::Running` dead variant, stale `NeedsPhaseIssue` after `orrery resume`): `plan` (§1.5 declared `Running` without defining transitions in §3.1/§3.3).
  - Finding 10 (`RunOutcome::DeferLimitReached` exit code `3` → `5`): `plan` (explicitly required by `STEP 252`, §3.1, and documented in `docs/cli-and-config.md:106`; not withdrawn, recommended `[drop]` in triage as intentional documented `v0.2.0` change).
  - Finding 11 (mock-only staging/triage tests masking broken real `orrery ingest` and `neb bug` invocations): `plan` / `coder`.
- **Nebulous lifecycle stage & `Advances:` check:**
  - `neb --root /srv/devshare/Orrery stage --json` reports `active_phase = "production"` (`total_items = 9`, `completed_items = 6`: `TASK-0187`..`TASK-0192` closed; `FEAT-0008`, `FEAT-0009`, `FEAT-0010` open).
  - `### Future phases` (`STEPPED_IMPLEMENTATION_PLAN.md:476`) specifies transitioning `production -> post_production` only **after** Phase AK review and the `v0.2.0` release tag (`git tag -l` currently stops at `v0.1.0`).
  - Because `orrery lifecycle stage` (Card 1) and `orrery lifecycle triage` (Card 2) fail 100% of the time against real `orrery` and `neb` binaries (plus Cards 3–4 break Gate 1 integrity and contract-review recovery), **do NOT close `FEAT-0008`, `FEAT-0009`, or `FEAT-0010` yet, and keep Nebulous in `production`** until a focused Phase AK2 fix sub-phase lands and passes review.
  - Duplicate check against `neb list --phase production --json` and `neb list --phase backlog --json`: zero duplicate items exist.

## Finding Triage Cards

### Card 1 — `stage_phase` passes absolute `plan_path` to `orrery ingest`, omits `--plan` on `phased-step.sh`, and inherits `"## Step "` marker
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` (`crates/orrery-core/src/lifecycle.rs:1471, 1485-1494`), `orrery_cli` (`crates/orrery-cli/src/commands.rs:1694-1703, 1886-1895`)
- **Impact:** Concrete runtime blocker — every real `orrery lifecycle stage` run fails at command 3 (`orrery ingest`) with `Error::PathTraversal` after mutating `.tracker/` and `.orrery/phase.toml`; `--plan <custom>` is ignored by `scripts/phased-step.sh new-phase`; freshly initialized repos pass `--marker "## Step "` instead of `"### STEP "`.
- **Fix sketch:** Relativize `plan_path` against canonical `repo_root` inside `stage_phase` before invoking `neb plan import`, `scripts/phased-step.sh new-phase --plan <rel>`, and `orrery ingest <rel>`; default phased staging marker to `"### STEP "` when `cfg.step_marker` is still the non-phased template default `"## Step "`. Blast radius: `crates/orrery-core/src/lifecycle.rs`, `crates/orrery-cli/src/commands.rs`.
- **Recommended disposition:** `[next-phase]` — core staging path fails 100% of real executions.

### Card 2 — `apply_gate2_triage` invokes nonexistent `neb bug --status pending` flag, duplicates filings on partial failure, and omits `--` before titles
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `orrery_core` (`crates/orrery-core/src/lifecycle.rs:2051-2137`)
- **Impact:** Concrete runtime blocker — live `neb bug --help` confirms `--status` does not exist on `neb bug`, so every real `orrery lifecycle triage` or TUI `[Apply]` call with any `next-phase`/`backlog` finding fails immediately; partial failures leave `decision` unpersisted (duplicating items on retry), and titles beginning with `-` fail option parsing.
- **Fix sketch:** Run `neb --root <root> bug [--phase backlog] --json -- <title>`, parse the created item ID from JSON, then run `neb --root <root> status <ID> pending`; persist each finding's `decision` incrementally and skip already-applied cards on retry. Blast radius: `crates/orrery-core/src/lifecycle.rs`, `crates/orrery-cli/src/commands.rs`, `crates/orrery-tui/src/bridge.rs`.
- **Recommended disposition:** `[next-phase]` — Gate 2 triage fails 100% of real executions against `neb`.

### Card 3 — `execute_review_contract` permanently wedges `LifecycleState` in `ReviewContractRunning` on error
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` (`crates/orrery-core/src/lifecycle.rs:1831-1859, 1892-1969`)
- **Impact:** Concrete runtime impact — any transient failure (command spawn error, non-zero exit, missing file) during `execute_review_contract` leaves `.orrery/lifecycle_state.toml` stuck at `ReviewContractRunning`, causing all subsequent retries to fail at the `ReviewBlindSealed` guard unless the blind seal is overwritten; failed `execute_review_blind` similarly leaves stale `ReviewBlindRunning`.
- **Fix sketch:** Restore `state.stage` to `ReviewBlindSealed` (and prior stage in `execute_review_blind`) and save atomically on non-security failures before returning `Err`. Blast radius: `crates/orrery-core/src/lifecycle.rs`.
- **Recommended disposition:** `[next-phase]` — common transient failure wedges the review state machine with no CLI/TUI recovery.

### Card 4 — `stage_phase` allows Gate 1 approval bypass across post-approval plan edits and subsequent phases
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` (`crates/orrery-core/src/lifecycle.rs:1404-1528, 2135-2137`)
- **Impact:** Concrete runtime integrity impact — `stage_phase` checks only `state.gate1_approved`, allowing plans edited after approval (including new `Drops:`) or a brand-new phase after `Complete` to be staged without re-approval.
- **Fix sketch:** Record `gate1_plan_sha256: Option<String>` (with `#[serde(default, skip_serializing_if = "Option::is_none")]`) in `prepare_gate1`, require `stage == Gate1AwaitingApproval` and matching plan SHA-256 in `stage_phase`, and clear `gate1_approved = false` on `Staged`/`Complete`. Blast radius: `crates/orrery-core/src/lifecycle.rs`.
- **Recommended disposition:** `[next-phase]` — protects the core HITL Gate 1 invariant.

### Card 5 — `lint_plan_contract` falsely rejects multi-step `(NEW)` files, misparses trailing backtick prose / `none`, and accepts empty `Up Next`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` (`crates/orrery-core/src/lifecycle.rs:628-635, 790-810, 892-972`)
- **Impact:** Concrete runtime impact — multi-step phases where Step 2 edits a file created with `(NEW)` in Step 1 fail Gate 1 lint; headers with trailing text after backticks or ``**Forbidden paths:** `none` `` misparse; plans missing `### Up Next` pass with 0 diagnostics.
- **Fix sketch:** Accumulate `(NEW)` paths across `up_next_steps` in order for existence checks; extract the first `` `...` `` span on `Base gate` / `Forbidden paths` (treating `none` / `<...>` as empty, matching `scripts/phased-step.sh:118-122`); emit a diagnostic when `agent_steps + user_steps == 0`. Blast radius: `crates/orrery-core/src/lifecycle.rs`.
- **Recommended disposition:** `[next-phase]` — breaks normal multi-step phased plans at Gate 1.

### Card 6 — `parse_disposition_token` misclassifies `[backlog]`/`[drop]` cards whose rationale mentions `next-phase`/`backlog`, and ignores markdown code fences
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_core` (`crates/orrery-core/src/lifecycle.rs:1716-1730, 1749-1810`)
- **Impact:** Concrete runtime impact — standard review cards like `- **Recommended disposition:** [backlog] — defer instead of next-phase` are silently misparsed as `NextPhase`, and fenced code blocks containing `## ` inside `## Finding Triage Cards` silently drop all subsequent cards.
- **Fix sketch:** Match only the leading disposition token (bracketed tag or first word before `—`/`-`) instead of scanning the rationale line; track markdown code fences in `parse_finding_triage_cards`. Blast radius: `crates/orrery-core/src/lifecycle.rs`.
- **Recommended disposition:** `[next-phase]` — silently corrupts Gate 2 triage defaults on real review files.

### Card 7 — TUI `Gate1Approval` reject prompt is off-screen on long `Drops:`, and `Gate2Triage` clips `Title:` when `Location:` wraps at 80×24
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_tui` (`crates/orrery-tui/src/widgets.rs:2334-2346, 2527-2570`; `crates/orrery-tui/src/app.rs:3153-3222`)
- **Impact:** Concrete 80×24 TUI usability impact — pressing `x` with ≥12 `Drops:` lines renders the active reject input off-screen without auto-scrolling, and any `Location:` > 56 chars wraps onto row 3 and hides `Title:` in `Gate2Triage`.
- **Fix sketch:** Pin the reject input row above the footer (or auto-scroll `Gate1Approval` to bottom when `rejecting == true`), and single-line truncate `Selected:` and `Location:` in `Gate2Triage`'s 3-row `detail_rect`. Blast radius: `crates/orrery-tui/src/widgets.rs`, `crates/orrery-tui/src/app.rs`.
- **Recommended disposition:** `[next-phase]` — directly impacts interactive Gate 1 / Gate 2 modals at 80×24.

### Card 8 — TUI lifecycle actions block the Tokio event loop with synchronous subprocesses and skip symlink containment on `default_review_path`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_tui` (`crates/orrery-tui/src/bridge.rs:815-907`)
- **Impact:** Concrete runtime impact — synchronous `StdCommandRunner` calls freeze TUI redraws, input, and signal handling while `rktb`/`neb` run (violating Phase D `STEP 46`), and `default_review_path` bypasses `store.resolve_safe_path`, allowing a symlink at `.phased/reviews/phase-<id>.md` to read outside `project_root`.
- **Fix sketch:** Resolve the relative `.phased/reviews/phase-<slug>.md` path via `self.store.resolve_safe_path(...)`, and offload subprocess-executing lifecycle calls via `tokio::task::spawn_blocking` (or background task) so the TUI render/signal loop remains responsive. Blast radius: `crates/orrery-tui/src/bridge.rs`.
- **Recommended disposition:** `[next-phase]` — closes symlink containment gap and restores non-blocking TUI guarantee.

### Card 9 — Staging and triage tests mock all external commands, masking broken `orrery ingest` and `neb bug` invocations
- **Class:** `test defect`
- **Origin:** `plan`
- **Location:** `orrery_cli` (`crates/orrery-cli/tests/cli_smoke.rs`, `crates/orrery-cli/src/commands.rs:8373-8588`), `orrery_core` (`crates/orrery-core/src/lifecycle.rs:2646-2744, 3055-3207`)
- **Impact:** `synthetic/test-only` — mocked `CommandRunner` tests passed green while both `orrery lifecycle stage` and `orrery lifecycle triage` failed 100% against real `orrery` and `neb` binaries.
- **Fix sketch:** Add an integration test in `commands.rs`/`cli_smoke.rs` whose `stage_phase` runner executes real `orrery ingest` / `orrery config set` against a `TempDir` project and verifies `neb bug` + `neb status` arg shapes (no `--status` on `neb bug`, `--` before title). Blast radius: `crates/orrery-cli/src/commands.rs`, `crates/orrery-cli/tests/cli_smoke.rs`.
- **Recommended disposition:** `[next-phase]` — permanent regression catch paired with Cards 1 and 2.

### Card 10 — TUI `ReviewBlind`/`ReviewContract` hardcode no-op `("true", &[])` instead of configurable review commands
- **Class:** `contract gap`
- **Origin:** `plan`
- **Location:** `orrery_tui` (`crates/orrery-tui/src/bridge.rs:859-885`), `docs` (`docs/tui.md:98-99`)
- **Impact:** Concrete UX gap — pressing `b`/`c` in the TUI Lifecycle Status modal only seals/parses an externally written review file rather than launching a review agent, while `docs/tui.md` describes them as running the review passes.
- **Fix sketch:** Add optional configurable review commands in `ProjectConfig` (or clarify TUI labels and `docs/tui.md` that TUI `b`/`c` seal/verify the review file). Blast radius: `crates/orrery-core/src/config.rs`, `crates/orrery-tui/src/bridge.rs`, `docs/tui.md`.
- **Recommended disposition:** `[backlog]` — explicitly specified as `("true", &[])` in `.phased/interfaces/phase-AK.md` §3.3; non-blocking enhancement.

### Card 11 — `LifecycleStage::Running` is unreachable, and `orrery run` leaves stale `NeedsPhaseIssue` after `orrery resume`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `orrery_core` (`crates/orrery-core/src/lifecycle.rs:155`), `orrery_cli` (`crates/orrery-cli/src/commands.rs:1338-1376`), `orrery_tui` (`crates/orrery-tui/src/bridge.rs:244-264`)
- **Impact:** Concrete minor state-drift impact — `LifecycleStage::Running` is never written, and recovering from a deferral via `orrery resume` leaves `lifecycle_state.toml` showing stale `NeedsPhaseIssue`.
- **Fix sketch:** When `.orrery/lifecycle_state.toml` exists in `Staged`, transition to `Running` on run start and clear `NeedsPhaseIssue` upon `Completed`/`NoPendingSteps`. Blast radius: `crates/orrery-core/src/lifecycle.rs`, `crates/orrery-cli/src/commands.rs`, `crates/orrery-tui/src/bridge.rs`.
- **Recommended disposition:** `[backlog]` — low-severity status fidelity polish; does not block core lifecycle flows.

### Card 12 — `RunOutcome::DeferLimitReached` CLI exit code changed from `3` to `5`
- **Class:** `regression`
- **Origin:** `plan`
- **Location:** `orrery_cli` (`crates/orrery-cli/src/commands.rs:1319-1378`), `orrery_core` (`crates/orrery-core/src/lifecycle.rs:1285`)
- **Impact:** External callers previously matching exit `3` for `DeferLimitReached` now receive `5` (disambiguating `AwaitingOperator` = `3`, `Deferred` = `4`, `DeferLimitReached` = `5`).
- **Fix sketch:** None — intentional `v0.2.0` interface improvement, tested by `dispatch_run_disambiguates_defer_limit_exit_5` and documented in `docs/cli-and-config.md:106`.
- **Recommended disposition:** `[drop]` — deliberate, tested, and documented `v0.2.0` exit-code disambiguation.

## Handoff

- **Verdict:** NEEDS FIX SUB-PHASE (**Phase AK2**) before closing `FEAT-0008`/`FEAT-0009`/`FEAT-0010` or tagging `v0.2.0`.
- **Nebulous stage:** `production` (no transition; transition `production -> post_production` after Phase AK2 review + `v0.2.0` tag).
- **Deferred steps:** none (`STEP 250`–`STEP 255` all completed cleanly).
- **Filed `next-phase` (`production`, pending) — High priority:**
  - `BUG-0105` (`orrery_core`/`orrery_cli`): relativize `plan_path` in `stage_phase` (fixes 100% `orrery ingest` `PathTraversal`), pass `--plan` to `phased-step.sh new-phase`, default phased marker to `"### STEP "`.
  - `BUG-0106` (`orrery_core`): fix `apply_gate2_triage` (`neb bug --status pending` does not exist → `neb bug [--phase backlog] --json -- <title>` + `neb status <ID> pending`), persist decisions incrementally.
  - `BUG-0107` (`orrery_core`): roll `ReviewContractRunning` back to `ReviewBlindSealed` (and `ReviewBlindRunning` to prior stage) on non-security error.
  - `BUG-0108` (`orrery_core`): bind `stage_phase` to `Gate1AwaitingApproval` + `gate1_plan_sha256` and reset `gate1_approved` on `Staged`/`Complete`.
- **Filed `next-phase` (`production`, pending) — Medium priority:**
  - `BUG-0109` (`orrery_core`): `lint_plan_contract` cumulative `(NEW)` tracking, first-backtick / `none` header parsing, reject empty `Up Next`.
  - `BUG-0110` (`orrery_core`): `parse_disposition_token` leading-token parsing + code-fence tracking in `parse_finding_triage_cards`.
  - `BUG-0111` (`orrery_tui`): keep `Gate1Approval` reject prompt visible on long `Drops:` and truncate `Gate2Triage` `Selected:`/`Location:` at 80×24.
  - `BUG-0112` (`orrery_tui`): `store.resolve_safe_path` on `default_review_path` + `spawn_blocking` / non-blocking subprocess execution in `bridge.rs`.
  - `TASK-0193` (`orrery_cli`): non-mock integration test dispatching real `orrery ingest`/`config set` in `stage_phase` and asserting real `neb bug` + `neb status` arg shapes.
- **Filed `backlog` (pending) — Low priority:** `TASK-0194` (`orrery_tui`, configurable TUI review commands / label clarity), `BUG-0113` (`orrery_core`, `LifecycleStage::Running` & stale `NeedsPhaseIssue` after `orrery resume`).
- **Decisions for operator:** Confirm `v0.2.0` release tag + `production -> post_production` transition after Phase AK2 review closes `FEAT-0008`/`FEAT-0009`/`FEAT-0010`.
