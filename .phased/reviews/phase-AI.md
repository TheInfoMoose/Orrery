# Phase AI review

Range: `b8399afbbb07e3ae5253c85195c1e34460fa2bc0..4b4778a430c01a3884a79f7847a0de2c93c32e54`

## Independent pass

Changed code files reviewed in full:
- `crates/orrery-cli/src/commands.rs`
- `crates/orrery-core/src/config.rs`
- `crates/orrery-tui/src/app.rs`
- `crates/orrery-tui/src/bridge.rs`
- `crates/orrery-tui/src/layout.rs`
- `crates/orrery-tui/src/widgets.rs`

Static verification run (read-only): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all exited `0`.

### Findings

1. **`new defect` — `crates/orrery-tui/src/widgets.rs:1880-1890`, `crates/orrery-tui/src/app.rs:2132-2152`**
   - **Trigger:** Open a `CatalogForm` whose wrapped rows (fields + optional `AGENT_CLI_GUARDRAIL_NOTE` + `Error: ...`) exceed `middle_rect.height` (at 80×24, `middle_rect.height == 15`; `AgentCli` has 11 fields + 3-row guardrail = 14 rows, so any >= 2-row error — such as the 137-char partial-keychain validation error — or any wrapped field value pushes total rows to >= 16), trigger a validation error, and then navigate to top fields via `Tab`/`BackTab`/`Up`/`Down`/wheel or try to click them.
   - **Effect:** `catalog_form_lines_and_scroll` forces `target_lines = lines.clone()` whenever `form.error.is_some()`, pinning `scroll` to the bottom and scrolling field 0 (and any other top fields) off-screen. Because field navigation does not clear `form.error`, the focused top field stays invisible while navigating and is omitted from `catalog_form_geometry().fields`, making it unclickable until the user blindly edits a field.

2. **`new defect` — `crates/orrery-tui/src/bridge.rs:426-457,513-518`, `crates/orrery-tui/src/app.rs:2514-2536,2642-2664`**
   - **Trigger:** In the TUI, add a new `Role` or `Agent` whose ID sorts alphabetically before the last existing project role/agent (e.g., adding `"alpha"` when `"coder"`, `"orchestrator"`, and `"validator"` exist) and save it.
   - **Effect:** `submit_catalog_form` appends the new item to `self.roles`/`self.agents` and sets `CatalogListState.selected = len - 1`. Immediately after, `EngineController::handle_catalog_action` calls `restore_catalog_from_disk`, which reloads `app.roles`/`app.agents` in sorted filename order (`sorted_toml_entries`) without updating `CatalogListState.selected` to the saved item's new index. Selection silently lands on a different role/agent (e.g., `"validator"`), so pressing `e` or `d` next edits or deletes the wrong item.

3. **`new defect` — `crates/orrery-tui/src/app.rs:2678-2688`**
   - **Trigger:** In the `CatalogFormKind::McpServer` form, enter a `Write tools` spec with whitespace after a comma or colon (e.g., `write_file:path, dest` or `write_file: path`), matching the spacing accepted in Role comma-separated fields and by `orrery_core::config::parse_write_tool_spec`.
   - **Effect:** `write_tools.split(|c: char| c == ';' || c.is_whitespace())` splits on the internal space into `write_file:path,` and `dest`, causing `parse_write_tool_spec` to reject valid input with `expected '<tool>:<arg>[,<arg>]'`.

4. **`new defect` — `crates/orrery-tui/src/app.rs:2532-2540,2659-2665,2741-2747,2823-2828`, `crates/orrery-tui/src/bridge.rs:494-523`**
   - **Trigger:** Submit a `CatalogForm` that passes `App`-side `validate()` / `validate_project_scope()` but fails in `EngineController::handle_catalog_action` — e.g., `SaveInference` with `Lifecycle::Compose` pointing to a mistyped, missing, or `..`-traversing relative compose path (only validated by `resolve_compose_file` in `bridge.rs`), or any disk I/O / permission error during `save_*`.
   - **Effect:** `submit_catalog_form` replaces `self.modal` with `Modal::CatalogList` before the bridge runs. When `handle_catalog_action` fails and rolls back catalog state via `restore_catalog_from_disk`, the form is already closed and all typed form fields are lost instead of keeping `CatalogForm` open with `form.error = Some(...)`.

5. **`test defect` — `crates/orrery-tui/src/bridge.rs:4355-4765`, `crates/orrery-tui/src/widgets.rs:3324-3460`**
   - **Trigger:** Review of the new Phase AI tests in `bridge.rs` and `widgets.rs`.
   - **Effect:**
     - `bridge.rs` catalog tests invoke `controller.handle(&AppAction::Save..., &mut app)` directly rather than going through `app.handle_key_event` -> `controller.handle_action`, so neither the post-save selection-shift bug (Finding 2) nor the form-discard-on-bridge-error bug (Finding 4) was exercised.
     - `widgets.rs::agent_cli_and_mcp_forms_render_guardrail_and_errors_at_80x24` uses a 36-char error string on `AgentCli` (`11 + 3 + 1 = 15 == middle_rect.height`), leaving `scroll == 0` and never exercising scrolled error-state rendering or top-field visibility/clickability when `target_rows > middle_rect.height` (Finding 1).

### Traced & Verified Clean
- Subdir symlink anchoring in `crates/orrery-core/src/config.rs` (`try_load_skill_from_base`, `load_profile`, `save_profile`, `remove_role`, `remove_agent`, `save_mcp_server`, `remove_mcp_server`, `read_mcp_servers_file`, `load_role_rules_from_dir`, `catalog_entries` via `sorted_entries_with_ext`) and `read_theme_file` directory fallback to global themes.
- `RoleConfig::validate` and `validate_role_rules` embedded-secret checks, plus `load_inference_catalog` preserving un-canonicalized relative Compose paths for TUI editing while `load_inference` continues resolving them.
- `parse_command_tokens` / `format_command_tokens` quoting/escaping round-trip behavior (empty tokens, spaces, quotes, backslashes, unclosed-quote errors).
- Running-state edit blocking (`block_edit_while_running` in `app.rs` and `has_running_task` in `bridge.rs`), disk-stamp refresh for catalog mutations (`skills`, `inference.toml`), and no deleted/weakened existing tests in `app.rs`.
- Terminal layout at 80×24 (`MIN_WIDTH = 80`, `MIN_HEIGHT = 24`): Settings footer (`42 <= 46` inner cols), CatalogList tabs (`34 <= 66`) and buttons (`30 <= 66`), CatalogForm buttons (`22 <= 66`), and ANSI/control sanitization.
- Sensitive data scan across all 6 changed files (test fixtures use RFC 5737 `192.0.2.0/24` / `127.0.0.1`, `example.com`, and synthetic secret-detector tokens only).

### Not Checked
- Interactive live-terminal rendering and real mouse/keyboard event streams (only unit/integration tests and static code tracing were run).
- Windows-specific path/permission behavior (sandbox host is Linux).

<!-- SEALED: Independent pass locked -->

## Contract pass

Checked Phase AI step blocks (`STEP 234`–`STEP 238`) in `STEPPED_IMPLEMENTATION_PLAN.md`, `.rocket/components/{orrery_core,orrery_tui,orrery_cli}.toml`, and `.tracker/` (read-only).

### Step-by-step Compliance
- **STEP 234 (`TASK-0167`, `orrery_core`):** All 3 contract items (`BUG-0090` subdirectory symlink anchoring, `BUG-0091` `read_theme_file` non-regular directory skip, `FEAT-0001` `RoleConfig::validate` secret checks + `validate_role_rules` + `parse_write_tool_spec` + `load_inference_catalog`) and all 3 named tests are satisfied with zero contract gaps.
- **STEP 235 (`TASK-0168`, `orrery_tui` + `orrery_cli`):** All 8 `AppAction` variants, `App` catalog fields, `EngineController` persistence/rollback/edit-lock/`disk_stamp` refresh, `parse_write_tool_specs` delegation, and `tui_action_parity` are implemented and pass. However, the split between STEP 235 (`bridge.rs` `resolve_compose_file` / disk save) and STEP 236–237 (`app.rs` closing `CatalogForm` before bridge execution and appending new roles/agents to the end) produces Findings 2, 4, and 5 below.
- **STEP 236 (`TASK-0169`, `orrery_tui`):** `Modal::CatalogList` and `Modal::CatalogForm` (Role + Inference) implemented.
  - **Contract gap (Finding 1):** STEP 236 required middle rows auto-scrolled "so the focused field's tail and any `form.error` alert line remain visible"; the implementation pinned scroll to the bottom on `form.error.is_some()`, hiding top focused fields when total rows > `middle_rect.height`.
  - **Contract gap (Finding 2):** STEP 236 required returning to `Modal::CatalogList` "selecting the saved item"; after `bridge.rs` reloads sorted `roles`/`agents`, `selected` points at the wrong item when a newly added ID sorts earlier.
  - **Contract gap (Finding 4):** STEP 236 `FORBIDDEN_SCOPE` forbade closing `Modal::CatalogForm` or losing typed text on validation failure; bridge-side failures (`resolve_compose_file` for missing/`..` compose paths, disk I/O errors) still lose the form because `app.rs` closed it eagerly.
  - **Benign deviation (ratify):** STEP 236's test spec named `reserved role_id = "user"`, whereas `RESERVED_ROLE_IDS` in `config.rs:829` is `["__orrery_hooks", "__orrery_gate"]`. The coder properly tested `"__orrery_hooks"`. Recommend **ratify**.
- **STEP 237 (`TASK-0170`, `orrery_tui`):** `Agent` (`LocalModel`, `AgentCli`, `CloudApi`) and `McpServer` (`Stdio`, `StreamableHttp`) forms, quote-aware token round-tripping, keychain reference fields, and guardrail rendering are implemented. Finding 3 (`write_tools` splitting on whitespace) matches the plan's own wording (`"';'- or whitespace-separated"`) and is retained per blind-review rules (`origin: plan`).
- **STEP 238 (`TASK-0171`, `orrery_tui`):** `UiLayoutRegions::viewport`, fixed Settings footer (`42 <= 46` inner cols at 80×24), modal mouse click/wheel hit-testing, Help entry (`modal_scroll_max == 0` at 200×60), and ANSI/C0/C1 sanitization tests are implemented. Finding 1 also prevents mouse-clicking top fields in `CatalogForm` when scrolled off-screen under an error.
- **Deferrals & Amendments:** None in Phase AI (all 5 steps `STEP 234`–`STEP 238` completed without deferral or amendment).

### Origin Assignment for Independent Findings
- **Finding 1 (`CatalogForm` error scroll hides top focused/clickable fields):** `coder`
- **Finding 2 (`CatalogList.selected` shifts onto wrong Role/Agent after sorted disk reload):** `coder`
- **Finding 3 (MCP `write_tools` splits on whitespace inside `"tool:arg1, arg2"` / `"tool: arg1"`):** `plan`
- **Finding 4 (Bridge `Save*` / `resolve_compose_file` failure discards `CatalogForm` and typed inputs):** `plan`
- **Finding 5 (Test gaps: direct `AppAction` bridge tests & `scroll == 0` `AgentCli` error render test):** `coder`

### `Advances:` Items Proposed to Close
- `BUG-0090` (`orrery_core`) — fixed and verified in STEP 234.
- `BUG-0091` (`orrery_core`) — fixed and verified in STEP 234.
- `FEAT-0001` (`orrery_tui`) — core TUI catalog editing delivered across all 4 catalog kinds + mouse + bridge persistence + CLI parity; propose closing `FEAT-0001` and tracking follow-up fixes as `BUG-*` items (or keeping `FEAT-0001` open until Phase AI2 completes — operator choice).

## Finding Triage Cards

### Card 1 — Post-save `CatalogList.selected` shifts onto wrong Role/Agent after sorted disk reload
- **Class:** `new defect` (also `contract gap`: STEP 236/237 "selecting the saved item")
- **Origin:** `coder`
- **Location:** `orrery_tui` — `crates/orrery-tui/src/bridge.rs:426-457,513-518`, `crates/orrery-tui/src/app.rs:2514-2536,2642-2664`
- **Impact:** Concrete runtime data-hazard: adding any Role or Agent whose ID sorts before the last existing item leaves `CatalogList.selected` pointing at a different Role/Agent after `restore_catalog_from_disk` reloads sorted filenames; pressing `d` or `e` next deletes or edits the wrong item.
- **Fix sketch:** After `restore_catalog_from_disk` succeeds on `SaveRole`/`SaveAgent`/`SaveMcpServer`/`SaveInference`, update `CatalogListState.selected` to the saved ID's index in the reloaded collection. Blast radius: `crates/orrery-tui/src/bridge.rs` (1 file).
- **Recommended disposition:** `[next-phase]` — silent wrong-target delete/edit hazard in normal Add flow; tiny localized fix.

### Card 2 — `CatalogForm` error scroll locks out top focused fields and mouse clicks at 80×24
- **Class:** `new defect` (also `contract gap`: STEP 236/238 focused field + error visibility & clickability)
- **Origin:** `coder`
- **Location:** `orrery_tui` — `crates/orrery-tui/src/widgets.rs:1880-1890`, `crates/orrery-tui/src/app.rs:2132-2152`
- **Impact:** Concrete runtime UX breakage at 80×24 (`AgentCli` with any >= 2-row error, e.g. 137-char partial-keychain error, or any form with wrapped field text + error): top fields (including `focused_field = 0`) scroll off-screen, remain invisible during `Tab`/`BackTab`/`Up`/`Down` navigation, and are omitted from clickable geometry until blindly edited.
- **Fix sketch:** Render `form.error` in a pinned alert block above `[Save] [Next] [Cancel]` (subtracting its wrapped height from `middle_rect`) so `middle_rect` always scrolls to follow `form.focused_field`. Blast radius: `crates/orrery-tui/src/widgets.rs` (1 file, plus `app.rs` if clearing error on navigation is also desired).
- **Recommended disposition:** `[next-phase]` — hits the minimum `80×24` viewport on standard `AgentCli` validation errors.

### Card 3 — Bridge-side `Save*` / `resolve_compose_file` failure closes `CatalogForm` and loses typed inputs
- **Class:** `new defect` (also `contract gap`: STEP 236 `FORBIDDEN_SCOPE` never lose user-typed text on validation failure)
- **Origin:** `plan`
- **Location:** `orrery_tui` — `crates/orrery-tui/src/app.rs:2532-2540,2659-2665,2741-2747,2823-2828`, `crates/orrery-tui/src/bridge.rs:494-523`
- **Impact:** Concrete runtime UX defect: submitting a Compose inference with a mistyped, missing, or `..`-traversing compose path (or hitting any disk write failure on `Save*`) closes `Modal::CatalogForm` before `bridge.rs` validates/saves, wiping all user-typed form fields on error.
- **Fix sketch:** Keep `Modal::CatalogForm` open (or preserve a pending form snapshot) until `handle_catalog_action` returns `Ok(true)`, reopening/updating `form.error = Some(render_error(&err))` on `Err(err)` and only transitioning to `Modal::CatalogList` on `Ok(true)`. Blast radius: `crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs` (2 files).
- **Recommended disposition:** `[next-phase]` — common Compose path typos lose an entire multi-field form.

### Card 4 — MCP `Write tools` splits on whitespace, rejecting valid `"tool:arg1, arg2"` and `"tool: arg1"`
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `orrery_tui` — `crates/orrery-tui/src/app.rs:2678-2688`
- **Impact:** Concrete runtime UX friction: typing `"write_file:path, dest"` or `"write_file: path"` (matching Role's comma+space fields and `parse_write_tool_spec`'s own trimming) fails validation with `expected '<tool>:<arg>[,<arg>]'`.
- **Fix sketch:** Parse `write_tools` by splitting on `';'` (or treating whitespace as a separator only when not adjacent to `':'` or `','`, preserving both `"a:x, y; b:z"` and `"a:x,y b:z"`). Blast radius: `crates/orrery-tui/src/app.rs` (1 file).
- **Recommended disposition:** `[backlog]` — clean workaround exists (`write_file:path,dest`), though trivial to include in a Phase AI2 polish sub-phase if running one for Cards 1–3.

### Card 5 — Missing end-to-end form-to-bridge and scrolled-error-state tests
- **Class:** `test defect`
- **Origin:** `coder`
- **Location:** `orrery_tui` — `crates/orrery-tui/src/bridge.rs:4355-4765`, `crates/orrery-tui/src/widgets.rs:3324-3460`
- **Impact:** `synthetic/test-only` — `bridge.rs` catalog tests construct `AppAction::Save*` directly rather than driving `app.handle_key_event` -> `controller.handle_action`, and `widgets.rs` `AgentCli` 80×24 error test stops at `15 == middle_rect.height` (`scroll == 0`).
- **Fix sketch:** Add regression tests alongside Cards 1, 2, and 3 exercising `app.handle_key_event` -> `controller.handle_action` and scrolled `AgentCli` error rendering/clicking at 80×24. Blast radius: test modules in `bridge.rs`, `widgets.rs`, `app.rs`.
- **Recommended disposition:** `[drop]` — redundant as a standalone tracker item if Cards 1–3 are filed to `[next-phase]`, because `**Regression catches:**` requires each bug fix to add its exact regression test.

## Handoff

- **Verdict:** PASS WITH FOLLOW-UP (Phase AI: STEPs 234–238, `b8399af..4b4778a`, zero deferrals/amendments).
- **Closed `Advances:` items:** `BUG-0090`, `BUG-0091`, `FEAT-0001`.
- **Ratified deviation:** STEP 236 test used `"__orrery_hooks"` (`RESERVED_ROLE_IDS`) instead of plan's `"user"` slip.
- **Filed `[next-phase]` (`pre_production/orrery_tui`, pending):**
  - `BUG-0092` [high] — Reconcile `CatalogList.selected` to saved item ID after `restore_catalog_from_disk` sorted reload (`bridge.rs`).
  - `BUG-0093` [medium] — Pin `CatalogForm` error banner so focused top fields stay visible and clickable at 80×24 (`widgets.rs`, `app.rs`).
  - `BUG-0094` [medium] — Keep `CatalogForm` open with `form.error` when bridge `Save*` or `resolve_compose_file` fails (`app.rs`, `bridge.rs`).
- **Filed `[backlog]` (`backlog/orrery_tui`, pending):**
  - `BUG-0095` [low] — Allow whitespace after colon or comma in TUI MCP `write_tools` field (`app.rs`).
- **Deferred steps to re-split:** None.
- **Operator decisions:** Resolved (Card 4 → `backlog`, `FEAT-0001` → closed).
- **Next session:** Open a fresh `Neon High` session with `phase-plan` for Phase AI2 (`BUG-0092`, `BUG-0093`, `BUG-0094`).
