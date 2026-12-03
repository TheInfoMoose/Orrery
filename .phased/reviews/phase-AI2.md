# Phase AI2 review

Range: `fc3acaaa2bd99868f5768eb5cc56d255fbc380a8..365dc10864747cd55e8efc2fb4ea17d859154c70`

## Independent pass

Findings: **0** (no regressions, new defects, old bugs in the touched paths, or test defects found).

### What was traced
- **Changed code files inspected in full:**
  - `crates/orrery-tui/src/app.rs` (`pending_catalog_form` field, initialization, `snapshot_pending_catalog_form`, all 4 `submit_catalog_form` save branches, and clearing across keyboard/mouse modal transitions)
  - `crates/orrery-tui/src/bridge.rs` (`restore_catalog_from_disk` `CatalogList` selection/scroll clamping, `handle_catalog_action` `pending_catalog_form.take()` reopening on `has_running_task()` and `Err(err)`, sorted index reconciliation on `Ok` for all 4 `Save*` actions, and both new key-to-bridge tests)
  - `crates/orrery-tui/src/widgets.rs` (`CatalogFormLayout`, `catalog_form_layout`, `catalog_form_lines_and_scroll`, `catalog_form_geometry`, `render_catalog_form_modal`, and the new 80x24 pinned-error/mouse-hit-test test)
- **State and writer analysis:** Verified every `self.modal =` assignment and mouse/keyboard modal transition in `app.rs` so `pending_catalog_form` cannot leak stale form state across navigation, cancellation, tab switching, or remove actions. Verified `snapshot_pending_catalog_form` clears any prior client-side `error` before saving. Verified `restore_catalog_from_disk` rolls back optimistic in-memory edits before reopening `CatalogForm` on save error or running-task block, and clamps `CatalogList` `selected`/`scroll` for empty and shortened lists. Verified event-loop interaction in `run_event_loop_with_poll_interval` (`needs_redraw`, `disk_stamp`, `reload_app_from_disk` preserving `app.modal`, and `clamp_modal_scroll` on next draw).
- **Layout and geometry analysis:** Traced `catalog_form_layout` across `inner.height` values `0, 1, 2, 3, ..., 16` (80x24 modal `68x18` -> `inner` `66x16`), verifying non-overlapping `fields_rect`, `error_banner` (capped at `(avail / 2).max(1).min(avail.saturating_sub(1))` when `avail >= 2`), and `bottom_rect`, plus parity between `render_catalog_form_modal` and `catalog_form_geometry` hit rects, ANSI/control sanitization via `sanitize_single_line`, and `AgentCli` guardrail visibility under 0–1 line errors vs. graceful scroll under tall errors.
- **Test and hygiene audit:** Verified zero existing assertions were loosened or deleted; verified all 3 new tests exercise real `handle_key_event` / `handle_mouse_event` / `draw_app` / `controller.handle_action` paths and would fail without the respective fixes; verified test IPs use RFC 5737 TEST-NET-1 (`192.0.2.30`, `192.0.2.31`) with no sensitive data.
- **Verification gates executed:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` all exited `0`.

### Not checked
- Interactive live terminal rendering (TTY raw mode / real terminal emulators outside `TestBackend`).
- `SaveMcpServer` and `SaveInference` sorted selection reconciliation in unit tests (traced by code inspection in `bridge.rs:552-565`, where they share the same match block as the tested `SaveRole` and `SaveAgent` paths).
- Pre-existing `ConfigStore::save_role` two-file write order in `crates/orrery-core/src/config.rs` (outside this phase's diff).

<!-- SEALED: Independent pass locked -->

## Contract pass

- **Steps reviewed:**
  - **STEP 239 (`TASK-0172`, commit `07aa2a93`)** — Advances `BUG-0092`, `BUG-0094`:
    - `ALLOWED_FILES` (`crates/orrery-tui/src/app.rs`, `crates/orrery-tui/src/bridge.rs`) and `.rocket/components/orrery_tui.toml` boundary respected; zero `FORBIDDEN_SCOPE` violations.
    - All `Contract & Behavior`, `Must still work`, and named `Tests` items met (`pending_catalog_form` snapshot/clear lifecycle, `restore_catalog_from_disk` `CatalogList` clamping, `handle_catalog_action` sorted post-save selection reconciliation and `CatalogForm` reopen on `has_running_task()` / `Err(err)`, `catalog_save_reconciles_sorted_selection_across_key_to_bridge_flow`, `catalog_save_bridge_failure_reopens_form_preserving_inputs`).
  - **STEP 240 (`TASK-0173`, commit `5d250be2`)** — Advances `BUG-0093`:
    - `ALLOWED_FILES` (`crates/orrery-tui/src/widgets.rs`) and `.rocket/components/orrery_tui.toml` boundary respected; zero `FORBIDDEN_SCOPE` violations.
    - All `Contract & Behavior`, `Must still work`, and named `Tests` items met (`catalog_form_layout` vertical split with `max_err_h = (avail / 2).max(1).min(avail.saturating_sub(1))`, `catalog_form_lines_and_scroll` tracking `focused_field` strictly, parity between `render_catalog_form_modal` and `catalog_form_geometry`, `catalog_form_pinned_error_keeps_top_fields_visible_and_clickable_at_80x24`).
- **Deferrals / Amendments:** None (both steps passed on first execution; zero amendments).
- **Locked gates:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, and both steps' `POST_GATE` grep assertions exited `0`.
- **Independent findings origin mapping:** None (0 findings).
- **Proposed `Advances:` closures (pending operator approval):** `BUG-0092`, `BUG-0093`, `BUG-0094`.

## Handoff

- **Verdict:** PASS (`fc3acaaa..365dc108`, Phase AI2: STEP 239 `TASK-0172` + STEP 240 `TASK-0173`).
- **Closed items:** `BUG-0092`, `BUG-0093`, `BUG-0094` (all `orrery_tui`).
- **Filed items (`next-phase`):** None.
- **Filed items (`backlog`):** None.
- **Deferred steps to re-split:** None.
- **Decisions for user:** None — Phase AI2 closed all three Phase AI TUI catalog review bugs with zero new findings; ready for the next planned phase.
