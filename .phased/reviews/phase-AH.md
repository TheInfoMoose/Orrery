# Phase AH review

Range: `28729d22c9488cd0f9b14e11314e78bf3d088b45..b9ef0136889ae820994b19c116b195f22bad1119`

## Independent pass

### Findings

1. **`crates/orrery-tui/src/bridge.rs:1072-1084` — `AppAction::SetTheme` omitted from `run_event_loop` disk-stamp refresh (`new defect`, also `test defect`)**
   - **Trigger:** Changing the theme through the TUI (`Settings` -> `t` -> `Enter`), which dispatches `AppAction::SetTheme(name)` inside `run_event_loop`.
   - **Effect:** `EngineController::handle` writes `project.toml` (bumping its mtime) and sets `app.status_message = Some("Theme set to <name>")`, but `run_event_loop` does not include `AppAction::SetTheme(_)` in the `matches!(action, ...)` arm that updates `stamp = disk_stamp(...)`. Within `DISK_POLL_INTERVAL` (2 s) while idle, `disk_stamp(...) != stamp` triggers a spurious `reload_app_from_disk`, redundantly reloading all config/plan/checkpoint/theme files and overwriting the `"Theme set to <name>"` status banner whenever `reload_app_from_disk` returns a message (such as `"plan not loaded: ..."` on an uningested project, an awaiting-operator reason, or a `list_themes()` error).
   - **Test gap:** `bridge::tests::set_theme_persists_reloads_rolls_back_and_blocks_while_running` calls `controller.handle` directly and never exercises `AppAction::SetTheme` through `run_event_loop`.

2. **`crates/orrery-core/src/config.rs:3106-3133`, `crates/orrery-core/src/config.rs:2450-2481` — `list_themes()` advertises directories named `*.ron` that `load_theme()` rejects (`new defect`; pre-existing sibling in `list_profiles` at `config.rs:2378-2392`)**
   - **Trigger:** Creating a directory whose name ends with `.ron` inside `.orrery/themes/` or `<config>/orrery/themes/` (e.g., `.orrery/themes/dir_theme.ron/`), then running `ConfigStore::list_themes()`, `orrery theme list`, or opening the TUI theme selector.
   - **Effect:** `sorted_entries_with_ext` checks extension, leading dot, and canonical path containment, but does not verify that the entry is a regular file (`is_file()`). `list_themes()` therefore includes `dir_theme` in CLI listings and the TUI theme picker, even though `read_theme_file` (`config.rs:3016`) rejects non-regular files with `Error::Validation` (`theme path '...' is not a regular file`). Sibling: `list_profiles()` calls `sorted_toml_entries` -> `sorted_entries_with_ext` and has the same behavior for `*.toml` directories.

3. **`crates/orrery-core/src/config.rs:3009-3010` — `read_theme_file` checks containment only against `.orrery/` rather than `.orrery/themes/` (`new defect`)**
   - **Trigger:** Placing a symlink `.orrery/themes/alias.ron -> ../other.ron` (target inside `.orrery/` or `<config>/orrery/`, outside `themes/`), then calling `ConfigStore::load_theme("alias")` vs `ConfigStore::list_themes()`.
   - **Effect:** `sorted_entries_with_ext` (`config.rs:3127-3131`) rejects the symlink with `Error::PathTraversal` because it requires `canonical_file.starts_with(&canonical_dir)` (`themes/`). `read_theme_file` calls `resolve_safe_within_dir(base_dir, rel, "themes")`, which only checks containment within `base_dir` (`.orrery/`), so `load_theme("alias")` follows and parses files outside `themes/` (inconsistent with `list_themes()` and `read_single_role` at `config.rs:3144-3146`).

4. **`crates/orrery-core/src/theme.rs:127-132`, `crates/orrery-tui/src/theme.rs:231` — ANSI/control-only `compact_header` bypasses non-empty validation (`new defect`)**
   - **Trigger:** Providing a theme RON file whose `chrome.compact_header` contains only ANSI escape sequences or C0/C1 control characters (e.g., `"\x1b[31m\x1b[0m"` or `"\x07"`), then validating via `ThemeConfig::parse_ron` / `orrery config set theme <name>` and rendering in the TUI.
   - **Effect:** `ThemeConfig::validate()` checks `self.chrome.compact_header.trim().is_empty()`, which returns `false` because control/escape bytes are not whitespace. `Theme::from_config()` then applies `sanitize_single_line`, stripping all escapes/controls and yielding an empty `""` compact header in the TUI despite the non-empty validation rule.

5. **`crates/orrery-tui/src/widgets.rs:958-960`, `crates/orrery-tui/src/widgets.rs:1118-1121` — Settings modal title still claims `(read-only — edit via CLI)` (`new defect`)**
   - **Trigger:** Opening the Settings modal (`s`) when `app.warnings` is empty.
   - **Effect:** The border title displays `" Settings (read-only — edit via CLI) "`, directly contradicting the new prompt at the bottom of the same modal (`"Press t to change theme; Esc, Enter, or q to close"`) and the fact that Settings now modifies and persists `theme` in `project.toml`.

6. **`crates/orrery-tui/src/bridge.rs:909-924`, `crates/orrery-tui/src/bridge.rs:495-499` — Selecting `default` clears an active `list_themes()` directory warning (`new defect`)**
   - **Trigger:** Launching the TUI while `.orrery/themes/` (or global `themes/`) contains an invalid/escaping symlink so `store.list_themes()` fails (recording `list_warn` into `app.theme_warning` via `theme_warn.or(list_warn)`), then opening Settings -> `t` -> pressing `Enter` on `default`.
   - **Effect:** `AppAction::SetTheme("default")` succeeds and unconditionally sets `app.theme_warning = None` (`bridge.rs:497`), clearing the `list_themes()` error from `app.warnings` even though the underlying themes directory error still exists (currently masked until Finding 1's spurious disk reload is fixed).

### What was traced and verified clean
- All 12 changed code files (`Cargo.toml`, `Cargo.lock`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/{lib,config,theme}.rs`, `crates/orrery-cli/src/{args,commands}.rs`, `crates/orrery-tui/src/{theme,app,bridge,widgets}.rs`) read in full diff.
- No leftover hardcoded `AMBER_*`, `BG_BLACK`, `PANEL_BG`, `base_block`, `focused_block`, `alert_block`, `COMPACT_HEADER`, or `BANNER` references remain in non-test `orrery-tui` rendering paths.
- Layout and truncation checked across `<80x24` (`too_small`), `80x24` (compact header with wide-char `truncate_to_display_width`, theme selector modal with long ANSI-tainted names), `80x40`, and `120x40` (custom 1..=9 row banners up to 120 chars clipped cleanly without wrapping).
- File-size cap (`MAX_THEME_FILE_BYTES = 64 KiB` checked via both `metadata().len()` and `take(MAX_THEME_FILE_BYTES + 1)`), invalid UTF-8 rejection, symlink escape outside `.orrery/` / global config dir, and rollback on malformed/unwritable theme saves verified.
- `ProjectConfig` TOML serialization (`skip_serializing_if = "Option::is_none"`), `set_field("theme", ...)`, `ProjectProfile` roundtrip/apply, CLI `theme list` (plain & JSON without `project.toml`), `config set theme`, and `tui_action_parity` verified.
- Sensitive-data scan across all changed files: clean.
- Static & test gates: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all exited `0`.

### What was not checked
- Live interactive TTY rendering in a real terminal emulator (verified via `ratatui::backend::TestBackend` tests and code inspection only).
- Non-Unix / Windows filesystem and symlink behavior (verified on Linux only).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step contract audit
- **STEP 227 (`TASK-0160`, commit `4e3ee5d`):** Met all `Contract & Behavior`, `Must still work`, `Tests`, and `ALLOWED_FILES` requirements (`cargo deny --offline --locked check` and `cargo check -p orrery-core --all-targets --features live-backends --locked` pass).
  - *Benign deviation:* `crates/orrery-core/src/lib.rs:34` boxes `source: Box<ron::error::SpannedError>` instead of unboxed `ron::error::SpannedError` (avoids `clippy::result_large_err` while preserving `#[source]` and `"RON parse error in {path}"`). Recommend **ratify**.
- **STEP 228 (`TASK-0161`, commit `d0f9df5`):** Met all `Contract & Behavior`, `Must still work`, `Tests`, and `ALLOWED_FILES` requirements.
- **STEP 229 (`TASK-0162`, commit `f8deb9c`):** Met all `Contract & Behavior`, `Must still work`, `Tests`, and `ALLOWED_FILES` requirements.
- **STEP 230 (`TASK-0163`, commit `e4c6a68`):** Met all `Contract & Behavior`, `Must still work`, `Tests`, and `ALLOWED_FILES` requirements.
- **STEP 231 (`TASK-0164`, commit `2ef83eb`):** Met all explicit `Contract & Behavior`, `Must still work`, `Tests`, and `ALLOWED_FILES` requirements (`tui_action_parity` passes), except `run_event_loop` (`crates/orrery-tui/src/bridge.rs:1072-1084`) omitted `AppAction::SetTheme(_)` from the `disk_stamp` refresh arm (Finding 1).
- **Deferrals / Amendments:** None (0 deferred steps, 0 amendments). All 5 phase tasks (`TASK-0160`..`TASK-0164`) are closed.
- **`Advances:` items:** Phase AH has no backlog `Advances:` items to close.

### Origins of independent findings
| # | Location | Origin | Filed ID | Severity |
| :-: | :--- | :---: | :--- | :---: |
| 1 | `crates/orrery-tui/src/bridge.rs:1072-1084` | `coder` (not called out in STEP 231) | `BUG-0084` | medium |
| 2 | `crates/orrery-core/src/config.rs:3106-3133` | `plan` (extended pre-existing `sorted_toml_entries`) | `BUG-0085` | low |
| 3 | `crates/orrery-core/src/config.rs:3009-3010` | `plan` (STEP 228 specified `resolve_safe_within_dir` on `base_dir`) | `BUG-0086` | low |
| 4 | `crates/orrery-core/src/theme.rs:127-132` | `plan` (STEP 227 specified `trim().is_empty()` pre-sanitization) | `BUG-0087` | low |
| 5 | `crates/orrery-tui/src/widgets.rs:958-960` | `plan` (STEP 231 updated hint line only, not title) | `BUG-0088` | low |
| 6 | `crates/orrery-tui/src/bridge.rs:909-924,495-499` | `plan` (STEP 231 merged `list_warn` into `theme_warning`) | `BUG-0089` | low |

## Handoff

- **Verdict:** PASS (0 regressions, 0 deferrals, 0 amendments; 1 benign deviation ratified: `Box<ron::error::SpannedError>` in `Error::RonDe`).
- **Medium follow-up:** `BUG-0084` (`orrery_tui`: refresh `disk_stamp` after `AppAction::SetTheme` in `run_event_loop` — natural pair with pending `BUG-0073`).
- **Low follow-ups:**
  - `BUG-0085` (`orrery_core`: skip non-regular `*.ron`/`*.toml` dirs in `sorted_entries_with_ext`)
  - `BUG-0086` (`orrery_core`: anchor `read_theme_file` symlink containment to `themes/`)
  - `BUG-0087` (`orrery_core`: reject ANSI/control-only `compact_header` in `ThemeConfig::validate`)
  - `BUG-0088` (`orrery_tui`: update Settings modal `(read-only — edit via CLI)` title)
  - `BUG-0089` (`orrery_tui`: preserve `list_themes` directory warning when `AppAction::SetTheme` succeeds)
- **Deferred steps to re-split:** none (STEP 227–231 all completed and closed as `TASK-0160`..`TASK-0164`).
- **`Advances:` items to close:** none.
- **Decisions for user / next `phase-plan`:** Fold `BUG-0084`–`BUG-0089` (and `BUG-0073`) into Phase AI (`FEAT-0001` TUI catalog editing) or run a small remediation batch first; move STEP 227–231 to `### Completed` when staging the next phase.
