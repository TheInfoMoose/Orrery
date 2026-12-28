# Phase AK2 review

Range: `0002c866adcf0a09335e374d3e248b8a59e95be3..1592907b5a61116be6a504a3ace4d31edddc1091`

## Independent pass

### Findings

1. **`crates/orrery-core/src/lifecycle.rs:1868-1900` (`parse_disposition_token`) — `regression`**
   - **Trigger:** A triage card's `**Recommended disposition:**` line wraps the leading disposition token in Markdown bold (`**[next-phase]** — ...`, `**drop** — ...`) or appends trailing punctuation to an unbracketed token (`next-phase: ...`, `drop, ...`, `next-phase.`).
   - **Effect:** `parse_disposition_token` only strips leading/trailing backticks and splits on whitespace/`—`/` - `, so bold markers (`**`) or trailing punctuation (`:`, `,`, `.`) cause it to return `None`. At `crates/orrery-core/src/lifecycle.rs:1961,1977-1983`, a `None` return silently leaves `card.recommended` at the default `FindingDisposition::Backlog` instead of `NextPhase` or `Drop`. At launch (`0002c866`), substring matching recognized these forms.

2. **`crates/orrery-core/src/lifecycle.rs:317-325,824-848` (`extract_header_value` in `lint_plan_contract`) — `regression`**
   - **Trigger:** An unquoted `**Base gate:**` or `**Forbidden paths:**` header line contains a later backticked span in trailing prose (e.g. ``**Base gate:** cargo test --workspace (see `README.md`)`` or ``**Forbidden paths:** none (except `foo`)``), OR a `**Forbidden paths:**` line individually backticks multiple colon-separated paths (e.g. ``**Forbidden paths:** `Cargo.lock`:`src/secret.rs` ``).
   - **Effect:** Because `extract_header_value` calls `trimmed.split_once('`')` instead of requiring a leading backtick (`trimmed.strip_prefix('`')`), an unquoted `**Base gate:**` with trailing backticked prose extracts the prose token (`README.md`) as the entire `base_gate` instead of the command (a regression from launch, where `strip_wrapping_backticks` kept the unquoted command). For individually backticked `**Forbidden paths:**`, stopping at the first closing backtick silently drops every path after the first colon (and renders the downstream `.map(strip_wrapping_backticks)` at line 843 unreachable for the first segment).

3. **`crates/orrery-core/src/lifecycle.rs:2225-2282,2367-2398` (`run_neb_triage_bug` / `apply_gate2_triage`) — `new defect`**
   - **Trigger:** During `apply_gate2_triage`, `neb --root <root> bug [--phase backlog] --json -- <title>` succeeds and creates a new tracker item (e.g., `BUG-0101`), and then either `parse_neb_created_id` fails or the follow-up `neb --root <root> status <ID> pending` command fails (non-zero exit or I/O error).
   - **Effect:** Because `state.triage_findings[idx].decision` is persisted only after both commands succeed (line 2395-2397) and the created item ID is not recorded, retrying `apply_gate2_triage` re-runs `neb bug` for the same card, creating a duplicate bug item in `.tracker/` while leaving the first item orphaned in its default status.

4. **`crates/orrery-core/src/lifecycle.rs:644-654` (`validate_allowed_files`) — `old bug`**
   - **Trigger:** A plan declares `**Forbidden paths:** `Cargo.lock`` (or `secrets/*.toml`) and a step's `ALLOWED_FILES` lists `./Cargo.lock` or `secrets\a.toml`.
   - **Effect:** `matches_forbidden(path, forbidden_paths)` runs on the raw `path` before `normalize_relative_path(path)` is computed on line 653, so `./`-prefixed or backslash-separated entries bypass the forbidden-path lint check while still being normalized for `created_paths`.

5. **`crates/orrery-core/src/lifecycle.rs:2103-2106,2149-2152` (`execute_review_contract`) — `old bug`**
   - **Trigger:** Sibling of the `ReviewBlind` symlink containment check added at `crates/orrery-tui/src/bridge.rs:962-963`: `seal.review_path` stored in `.orrery/lifecycle_state.toml` is replaced with (or pre-populated as) a symlink escaping `repo_root` before `execute_review_contract` runs.
   - **Effect:** `execute_review_contract` reads `seal.review_path` directly via `fs::read_to_string` without re-verifying containment inside `repo_root`.

6. **`crates/orrery-tui/src/widgets.rs:123-138` (`fit_styled_spans`) — `new defect`**
   - **Trigger:** Any span with empty text (`""`) precedes non-empty spans in `fit_styled_spans` while `remaining > 0` (e.g., a hand-crafted `TriageFinding` with empty `card_id`, or any future caller passing an optional empty span).
   - **Effect:** `truncate_to_display_width("", remaining)` returns `""`, hitting `if fit.is_empty() { break; }` and silently dropping all remaining spans on the line even though horizontal budget remains.

### Traced & verified clean
- All 5 changed code files read in full diff (`crates/orrery-core/src/lifecycle.rs`, `crates/orrery-cli/src/commands.rs`, `crates/orrery-cli/tests/cli_smoke.rs`, `crates/orrery-tui/src/bridge.rs`, `crates/orrery-tui/src/widgets.rs`).
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all exited `0`.
- `stage_phase` Gate 1 SHA-256 binding, stage guard, post-stage/post-triage `gate1_approved` + `gate1_plan_sha256` reset, relative plan path propagation (including `scripts/phased-step.sh new-phase --plan <rel>`), and `resolve_lifecycle_marker` default override (`"## Step "` → `"### STEP "`) traced cleanly.
- `execute_review_blind` and `execute_review_contract` rollback to prior stage / `ReviewBlindSealed` on transient command/I/O failures traced cleanly.
- `bridge.rs` background `spawn_blocking` lifecycle task dispatch, `has_running_task()` concurrency lock, `Interrupt` status message, `next_event()` wake, `poll_finished()` reap + disk stamp refresh, bounded 5s `shutdown()` timeout, and `ReviewBlind` `resolve_safe_path` symlink containment traced cleanly.
- `widgets.rs` Gate 1 pinned 2-row reject input (`gate1_body_height`, `tail_to_display_width`, `modal_scroll_max` parity) and Gate 2 single-line detail rows (`Selected`, `Location`, `Title` without wrap) traced across 80x24 minimum viewport and long/wide strings.
- Existing test assertions were tightened rather than weakened; no sensitive data found in changed files.

### Not checked
- Live end-to-end execution against real `neb` and `rktb` binaries on a real terminal (only unit/integration tests and compiled-binary `cli_smoke.rs` with stubbed `neb`/`phased-step.sh` were run).
- Windows path edge cases at runtime (host is Linux).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract verification (`STEP 256`–`STEP 260` vs `.phased/interfaces/phase-AK2.md`)
- **STEP 256 (`TASK-0195`, `orrery_core`):** Met all `Contract & Behavior` items, `Must still work` invariants, and named tests (`lint_allows_cumulative_new_files_parses_first_backtick_and_rejects_empty_up_next`, `parse_triage_cards_uses_leading_disposition_token_and_respects_code_fences`, `review_blind_and_contract_rollback_stage_on_transient_errors`) inside `ALLOWED_FILES`. Independent findings #1 and #2 trace to underspecified edge cases in `.phased/interfaces/phase-AK2.md` §2.1/§2.2 (`origin: plan`); findings #4 and #5 are pre-existing siblings (`origin: pre-existing`).
- **STEP 257 (`TASK-0196`, `orrery_core`/`orrery_cli`/`orrery_tui`):** Met all `Contract & Behavior` items (`gate1_plan_sha256` binding, `Gate1AwaitingApproval` guard, relative-path staging + `--plan <rel>`, `resolve_lifecycle_marker` `"## Step "` → `"### STEP "` override, `neb bug --json -- <title>` + `neb status <ID> pending`, per-card persistence, legacy TOML compatibility) and named tests inside `ALLOWED_FILES`. Independent finding #3 traces to `.phased/interfaces/phase-AK2.md` §2.5 specifying persistence only after both per-card commands complete (`origin: plan`).
- **STEP 258 (`TASK-0197`, `orrery_cli`):** Met all `Contract & Behavior` items (`lifecycle_stage_executes_real_orrery_ingest_and_config_set`, `lifecycle_triage_verifies_neb_bug_json_and_status_arg_contract`, `smoke_lifecycle_stage_executes_real_orrery_ingest_and_config_set`) with real `orrery ingest`/`config set` execution, POSIX `#!/bin/sh` stubs (no Python), and zero host-path leaks inside `ALLOWED_FILES`.
- **STEP 259 (`TASK-0198`, `orrery_tui`):** Met all `Contract & Behavior` items (`gate1_body_height`, pinned 2-row reject strip above footer with tail-fitted input, `modal_scroll_max` parity, single-line truncated `Gate2Triage` detail pane) and named 80×24 tests inside `ALLOWED_FILES`. Independent finding #6 is a minor empty-span edge case in the new `fit_styled_spans` helper (`origin: coder`).
- **STEP 260 (`TASK-0199`, `orrery_tui`):** Met all `Contract & Behavior` items (`ReviewBlind` `resolve_safe_path` symlink containment, `spawn_blocking` background lifecycle task, `has_running_task()` concurrency lock, `Interrupt` status message, `next_event()` wake, `poll_finished()` reap + error disk reload + `disk_stamp` refresh, 5s bounded `shutdown()`) and named tests inside `ALLOWED_FILES`.
- **Deferrals / Amendments / Scope lapses:** None (5/5 steps closed cleanly; zero deferrals, zero amendments, zero unrequested changes, zero uncommitted deliverables in working tree).

### Independent finding origins
- Finding #1 (`parse_disposition_token` bold/punctuation regression): `plan` (`.phased/interfaces/phase-AK2.md` §2.2 did not account for bold-wrapped or punctuation-suffixed tokens).
- Finding #2 (`extract_header_value` non-leading backtick / multi-backtick `Forbidden paths` regression): `plan` (`.phased/interfaces/phase-AK2.md` §2.1 specified first backtick pair without requiring a leading backtick).
- Finding #3 (`run_neb_triage_bug` intra-card duplicate if `neb status` fails after `neb bug`): `plan` (`.phased/interfaces/phase-AK2.md` §2.5 persisted `finding.decision` only after both commands succeed).
- Finding #4 (`validate_allowed_files` checks `matches_forbidden` before `normalize_relative_path`): `pre-existing`.
- Finding #5 (`execute_review_contract` reads `seal.review_path` without re-verifying `repo_root` containment): `pre-existing`.
- Finding #6 (`fit_styled_spans` breaks early on empty text span): `coder`.

### Nebulous lifecycle stage & Rocket Bench checks
- **Nebulous stage:** `neb stage --json` reports `active_phase = "production"` (11/23 completed; remaining 12 items are strictly Phase AK2's 9 `Advances:` bugs/tasks `BUG-0105`–`BUG-0112`, `TASK-0193` and the 3 Phase AK features `FEAT-0008`, `FEAT-0009`, `FEAT-0010`). Matches plan header (`**Nebulous stage:** production`). Closing those 12 items brings `production` to 23/23 complete (0 carryover items) and satisfies the `production -> post_production` transition criterion (only the `v0.2.0` git tag remains; current latest tag is `v0.1.0`).
- **Duplicate check (`neb list --json`):** Zero existing pending/backlog items duplicate Findings #1–#6.
- **Rocket Bench (`.rocket/`):** Unchanged during Phase AK2; `rktb --path /srv/devshare/Orrery audit --strict` exited `0` with `No audit findings.` (zero `[ERROR]`, zero `[WARN] HierarchyDrift`).

## Finding Triage Cards

### Card 1 — `parse_disposition_token` fails on bold-wrapped or punctuation-suffixed disposition tokens
- **Class:** `regression`
- **Origin:** `plan`
- **Location:** `orrery_core` — `crates/orrery-core/src/lifecycle.rs:1868-1900`
- **Impact:** Runtime — if a review card formats `**Recommended disposition:**` with Markdown bold (`**[next-phase]** — ...`, `**drop** — ...`) or trailing punctuation (`next-phase: ...`, `drop.`), `parse_disposition_token` returns `None` and `parse_finding_triage_cards` silently falls back to `FindingDisposition::Backlog`. Canonical `[next-phase] — ...` and `next-phase — ...` syntax is unaffected.
- **Fix sketch:** Strip symmetric wrapping `*`/`_` emphasis before bracket/word parsing and trim trailing `:`, `,`, `.`, `;` on unbracketed leading tokens; add unit cases in `crates/orrery-core/src/lifecycle.rs` (1 file).
- **Recommended disposition:** `[backlog]` — narrow formatting edge case outside canonical card syntax; Phase AK2 is already the fix sub-phase, so parking in `backlog` avoids AK3 churn before `v0.2.0`.

### Card 2 — `extract_header_value` hijacks non-leading backticks on unquoted headers and drops secondary backticked `Forbidden paths`
- **Class:** `regression`
- **Origin:** `plan`
- **Location:** `orrery_core` — `crates/orrery-core/src/lifecycle.rs:317-325,824-848`
- **Impact:** Runtime — an unquoted `**Base gate:**` line containing a backticked token later in prose (e.g. ``cargo test (see `README.md`)``) extracts the prose token as `base_gate`, and `**Forbidden paths:**` with individually backticked colon-separated paths (`` `a`:`b` ``) silently drops every path after the first closing backtick. Canonical single-backticked headers (`**Base gate:** \`cmd\` (note)`) are unaffected.
- **Fix sketch:** Require a leading backtick (`trimmed.strip_prefix('\`')`) in `extract_header_value` (matching `scripts/phased-step.sh:118`) and parse colon-separated individually backticked segments for `Forbidden paths`; add unit cases in `crates/orrery-core/src/lifecycle.rs` (1 file).
- **Recommended disposition:** `[backlog]` — canonical phased plan headers quote the value in one leading backtick span; park for post-`v0.2.0` hardening.

### Card 3 — `apply_gate2_triage` creates duplicate tracker item on retry if `neb status` fails after `neb bug` succeeds
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `orrery_core` — `crates/orrery-core/src/lifecycle.rs:2225-2282,2367-2398`
- **Impact:** Runtime (narrow failure window) — if `neb bug --json` creates an item in `.tracker/` and the immediate follow-up `neb status <ID> pending` fails, `finding.decision` stays `None` and retrying `apply_gate2_triage` invokes `neb bug` a second time, creating a duplicate item while leaving the first orphaned.
- **Fix sketch:** Persist an optional `created_item_id: Option<String>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`) on `TriageFinding` immediately after `neb bug --json` succeeds and resume directly at `neb status <ID> pending` on retry (1 file: `crates/orrery-core/src/lifecycle.rs`).
- **Recommended disposition:** `[backlog]` — narrow local intra-card failure window; inter-card idempotency and conflict guards already work.

### Card 4 — `validate_allowed_files` checks `matches_forbidden` before `normalize_relative_path`
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `orrery_core` — `crates/orrery-core/src/lifecycle.rs:644-654`
- **Impact:** Runtime — `ALLOWED_FILES` entries written as `./Cargo.lock` or `secrets\a.toml` bypass `**Forbidden paths:** \`Cargo.lock\`` because `matches_forbidden` evaluates raw `path` one line before `normalize_relative_path(path)`.
- **Fix sketch:** Compute `let normalized = normalize_relative_path(path);` first and pass `&normalized` to `matches_forbidden` (1 file: `crates/orrery-core/src/lifecycle.rs`).
- **Recommended disposition:** `[backlog]` — pre-existing low-severity lint bypass.

### Card 5 — `execute_review_contract` reads `seal.review_path` without re-verifying `repo_root` symlink containment
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `orrery_core` — `crates/orrery-core/src/lifecycle.rs:2103-2106,2149-2152`
- **Impact:** Runtime (local symlink swap / crafted state file) — sibling of the `ReviewBlind` containment fix; if `seal.review_path` is replaced with an escaping symlink after `ReviewBlind` (or hand-edited in `lifecycle_state.toml`), `execute_review_contract` reads it via `fs::read_to_string` without re-checking containment under `repo_root`.
- **Fix sketch:** Canonicalize `seal.review_path` and verify `starts_with(canonical_root)` (returning `Error::PathTraversal` otherwise) before reading in `execute_review_contract` (1 file: `crates/orrery-core/src/lifecycle.rs`).
- **Recommended disposition:** `[backlog]` — pre-existing defense-in-depth sibling; `ReviewBlind` already validates containment on creation.

### Card 6 — `fit_styled_spans` breaks early when an empty text span precedes non-empty spans
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `orrery_tui` — `crates/orrery-tui/src/widgets.rs:123-138`
- **Impact:** `synthetic/test-only` — unreachable for parser-generated triage cards (`parse_card_heading` always emits non-empty `card-<digits>`); only triggers if a hand-crafted `TriageFinding` has `card_id == ""` or a future caller passes an empty middle span.
- **Fix sketch:** Skip empty inputs (`if text.is_empty() { continue; }`) before `truncate_to_display_width` in `fit_styled_spans` (1 file: `crates/orrery-tui/src/widgets.rs`).
- **Recommended disposition:** `[drop]` — `synthetic/test-only`, zero runtime impact on valid cards.

## Handoff

- **Verdict:** PASS (`STEP 256`–`STEP 260` complete, 0 deferrals, 0 amendments; `fmt`, `clippy -D warnings`, `test --workspace`, and `rktb audit --strict` all green).
- **Nebulous stage:** `post_production` (transitioned `production -> post_production` after closing all 12 remaining `production` items; 23/23 `production` items closed, 0 carryover).
- **Closed items:** `BUG-0105`, `BUG-0106`, `BUG-0107`, `BUG-0108`, `BUG-0109`, `BUG-0110`, `BUG-0111`, `BUG-0112`, `TASK-0193`, `FEAT-0008`, `FEAT-0009`, `FEAT-0010`.
- **Filed `next-phase` items:** None.
- **Filed `backlog` items (`orrery_core`, all `pending`):**
  - **Medium:** `BUG-0114` (`parse_disposition_token` bold/punctuation tokens), `BUG-0115` (`extract_header_value` non-leading backticks & multi-backtick `Forbidden paths`).
  - **Low:** `BUG-0116` (`apply_gate2_triage` intra-card duplicate if `neb status` fails after `neb bug`), `BUG-0117` (`validate_allowed_files` raw vs normalized `matches_forbidden`), `BUG-0118` (`execute_review_contract` `seal.review_path` containment check).
- **Deferred steps to re-split:** None.
- **Operator next actions:** Cut `v0.2.0` git tag when ready (after live `neb`/`rktb` sanity check if desired), and update `STEPPED_IMPLEMENTATION_PLAN.md` header/roadmap in the next `project-plan` or `phase-plan` session.
