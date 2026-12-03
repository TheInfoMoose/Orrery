# Phase AH2 review

Range: `e066c4a87e372dabe053006cc285e3aa4459857a..e7162f32da136a65e808f15063e7e9e507ca0896`

## Independent pass

### Findings

1. **`crates/orrery-core/src/config.rs:2401-2413,2453,3035-3040,3148`** — `new defect`
   - **Trigger:** A valid global theme exists at `<global>/orrery/themes/solar.ron` while the project contains a non-regular directory at `.orrery/themes/solar.ron/`.
   - **Effect:** `list_themes()` skips `.orrery/themes/solar.ron/` via `sorted_entries_with_ext`'s `!canonical_file.is_file()` check (`:3148`) and reports `ThemeEntry { name: "solar", source: Global }`. Selecting or loading `"solar"` via `load_theme("solar")` still inspects the project path first in `read_theme_file()`, which does not skip directories (`:3035`) and fails with `Error::Validation` (`"theme path '...' is not a regular file"`) rather than loading the global theme that `list_themes()` advertised.

2. **`crates/orrery-core/src/config.rs:2287,2303,2339,2372,2637,2944-2970`** — `old bug`
   - **Trigger:** A relative symlink inside `.orrery/skills/`, `<global>/orrery/skills/`, `<global>/orrery/profiles/`, or `.orrery/agents/` pointing to a file in the parent config directory (e.g. `../project.toml` or `../inference.toml`), or a directory/symlink matching `*.md` inside `skills/`.
   - **Effect:** Siblings of `read_theme_file` — `load_skill` (`:2287`, `:2303`), `load_profile` (`:2339`), `save_profile` (`:2372`), and `remove_agent` (`:2637`) — call `resolve_safe_within_dir` only against `base_dir` (`.orrery` / `<global>/orrery`) rather than the subdirectory (`skills` / `profiles` / `agents`). This allows `load_skill`/`load_profile` to read sibling config files outside their subdirectory, `save_profile` to overwrite files in `<global>/orrery/`, and `remove_agent` to delete files in `.orrery/` (e.g. `project.toml`). Additionally, `skill_ids_in` (`:2944-2970`) neither checks symlink containment nor skips non-regular directories.

### Traced and clean
- `crates/orrery-core/src/config.rs`: `read_theme_file` containment inside `themes_dir` (missing `themes/` dir falls through to global; escaping symlinks and broken symlinks return `PathTraversal`; intra-`themes/` symlink alias loads cleanly); `sorted_entries_with_ext` checks symlink traversal before skipping non-regular entries.
- `crates/orrery-core/src/theme.rs`: `strip_ansi_and_controls` / `skip_csi` matches `orrery-tui/src/widgets.rs::sanitize(s, false)` across CSI, 8-bit CSI (`0x9b`), OSC (BEL / ST / unterminated), 2-byte ESC, C0/DEL/C1 controls, and whitespace.
- `crates/orrery-tui/src/app.rs` & `crates/orrery-tui/src/bridge.rs`: Every writer/reader of `theme_warning`, `theme_list_warning`, `available_themes`, and `refresh_warnings` (`App::new`, `load_initial_app`, `reload_app_from_disk`, `SetTheme`, `restore_config_from_disk`, `save_merged`); `handle_action` `Ok(false)` guarding `disk_stamp` refresh during active runs; `SetTheme` refreshing `disk_stamp` on `Ok(true)` without masking external edits on blocked actions.
- `crates/orrery-tui/src/widgets.rs`: Settings modal title (`" Settings "` / `" Settings — N warning(s) "`) fits well within the 48-col modal at 80×24 (`TOO_SMALL_NOTICE` guards below 80×24); no stale `"read-only"` UI strings remain.
- Tests & static checks: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all passed; all 6 new tests exercise real code paths and fail if the corresponding fix is reverted; no sensitive data found in the diff.

### Not checked
- Non-Unix (Windows) symlink behavior (`#[cfg(unix)]` tests).
- Interactive terminal rendering in a live TTY (only `TestBackend` rendering and unit/integration tests were run).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step verification
- **STEP 232 (`TASK-0165`, commit `be3c7e00`):** All `Contract & Behavior` items (`BUG-0085`, `BUG-0086`, `BUG-0087`), `Must still work` invariants, `ALLOWED_FILES`, all 3 named tests, and `POST_GATE` met.
- **STEP 233 (`TASK-0166`, commit `485709d0`):** All `Contract & Behavior` items (`BUG-0084`, `BUG-0073`, `BUG-0088`, `BUG-0089`), `Must still work` invariants, `ALLOWED_FILES`, public `EngineController::handle` signature, all 4 named tests, and `POST_GATE` met.
- **Deferrals & amendments:** None in Phase AH2 (`.phased/deferred/` contains only prior-phase steps `175`, `181`, `187`, `219`; `.phased/amendments/` is empty).
- **Unrequested changes / validator deviations:** None.
- **Locked base gate:** `cargo fmt --all -- --check && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked` passed (`0` failures).

### Independent finding origins & filed items
1. Finding #1 (`crates/orrery-core/src/config.rs:2401-2413,2453,3035-3040,3148`, `new defect`) — origin: `plan` (STEP 232 required `sorted_entries_with_ext` to skip non-regular directories while `Must still work` kept `read_theme_file` rejecting project directories directly with `Error::Validation`, exposing the shadowed global theme mismatch). Not withdrawn. Filed as **`BUG-0091`** (`low`, `orrery_core`, `pending`).
2. Finding #2 (`crates/orrery-core/src/config.rs:2287,2303,2339,2372,2637,2944-2970`, `old bug`) — origin: `pre-existing` (distinct from `BUG-0038`, which tracked missing `base_dir` checks rather than subdirectory-anchored containment in `load_skill`/`load_profile`/`save_profile`/`remove_agent` and `skill_ids_in`). Filed as **`BUG-0090`** (`medium`, `orrery_core`, `pending`).

### Advances items ready to close (awaiting `approved`)
- `BUG-0085`, `BUG-0086`, `BUG-0087` (STEP 232)
- `BUG-0073`, `BUG-0084`, `BUG-0088`, `BUG-0089` (STEP 233)

## Handoff

- **Verdict:** PASS (both steps met contract and locked base gate; 1 pre-existing sibling bug + 1 low plan-origin boundary defect filed).
- **New pending items by priority:**
  - `medium`: `BUG-0090` (`orrery_core`) — anchor `load_skill`, `load_profile`, `save_profile`, `remove_agent`, and `skill_ids_in` to their subdirectories.
  - `low`: `BUG-0091` (`orrery_core`) — reconcile `list_themes` skipping project `*.ron` directories with `load_theme` rejecting shadowed global themes.
- **Advances items ready to close on approval:** `BUG-0073`, `BUG-0084`, `BUG-0085`, `BUG-0086`, `BUG-0087`, `BUG-0088`, `BUG-0089`.
- **Deferred steps to re-split:** None from Phase AH2.
- **Decisions for user:** Confirm `approved` to close `BUG-0073`, `BUG-0084`–`BUG-0089` and commit `.phased/reviews/phase-AH2.md` + `.tracker/`.
