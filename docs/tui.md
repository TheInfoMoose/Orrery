# Terminal UI (TUI)

This guide covers launching the Orrery TUI, keyboard and mouse controls, automatic disk reload and `F5` refresh behavior, the `Ingest`, `Settings`, `Gate 1`, `Gate 2`, and `Lifecycle Status` modals, and merge-on-save config persistence.

## Launching the TUI

Launch the TUI for the project in the current working directory:

```bash
orrery
```

Launch the TUI for a project at another directory path:

```bash
orrery <PATH>
```

## Keybindings and Mouse Controls

| Key / Input | Action |
| :--- | :--- |
| `Tab` / `BackTab` | Cycle focus: `TopMenu` → `StepsPanel` → `StageCanvas` → `LiveStream` → `FooterMenu` |
| `Left` / `Right` | `TopMenu` and `FooterMenu`: move between items |
| `Up` / `Down` | `StepsPanel`: move the step selection |
| `Left` / `Right`, `Up` / `Down` | `StageCanvas`: `Left` / `Right` move between stages; `Up` / `Down` move between the stage header and agent slots |
| `Delete` | `StageCanvas`: unassign the agent in the selected slot (not the header) |
| `Up` / `Down`, `PageUp` / `PageDown`, `End` | `LiveStream`: `Up` / `Down` scroll one row, `PageUp` / `PageDown` scroll 10 rows (`STREAM_PAGE_STEP`); long events wrap to the panel width; `End` returns to follow mode |
| `Up` / `Down` | Selector modal: move the choice; `Settings` and `Help` modals: scroll |
| `y` / `Enter`, `n` / `Esc` | Quit confirmation (shown by `q` while a workflow runs): `y` / `Enter` quits; `n` / `Esc` cancels |
| `Enter` / `Space` | Activate the focused control, open a role/agent selector, open the `Cycles` modal in `Loop` mode, or confirm a modal |
| `+` / `-` | Adjust the focused numeric control (`Cycles` in `Loop` mode, `Stages`) |
| `Esc` | Close the active modal or cancel text entry (in `Help` and `Settings`, `Esc`, `Enter`, or `q` close the modal) |
| `Ctrl+C` | Interrupt the running workflow cleanly (does nothing when idle; does not quit) |
| `m` | Toggle mouse capture (`[Mouse: ON\|OFF]`); turn off to use native terminal text selection in the live stream |
| `d` | While a step awaits the operator (or via the `[Defer]` footer button next to `[Approve]` / `[Reject]`): open the `Defer Step` modal; type a reason and press `Enter` to defer (an empty reason is ignored), or `Esc` to cancel |
| `q` | Quit when not editing text (prompts for confirmation while a workflow is running) |
| `?` | Open the Help modal |
| `r` | Run (when no run is in progress) |
| `a` / `x` | While a step awaits the operator: Approve, or open the `Reject Step` feedback modal |
| `s` | Open the `Settings` modal |
| `g` | Open the `Gate 1` Plan Approval modal |
| `t` | Open the `Gate 2` Finding Triage modal |
| `p` | Open the `Lifecycle Status` modal |
| `i` | Open the `Ingest` modal |
| `l` | Toggle `Mode` between `Loop` and `Run` |
| `c` | Open the `Cycles` modal (`Loop` mode) |
| `[` / `]` | Stages − / + |
| `1`–`5` | Focus `TopMenu`, `StepsPanel`, `StageCanvas`, `LiveStream`, `FooterMenu` |
| `F5` | Hard refresh: reload `project.toml`, the plan, `phase.toml`, and the checkpoint from disk, and repaint the whole screen (while a run is in progress it only repaints and skips the reload) |
| Mouse left-click / wheel | Focus and activate controls via hit-testing; scroll the panel under the cursor (when mouse capture is on) |

## Automatic Reload and `F5` Behavior

The TUI reloads project state from disk automatically before each Run and every 2 seconds while no run is in progress whenever `project.toml`, `phase.toml`, `lifecycle_state.toml`, the checkpoint, or the plan file changes. A phase staged or a step reset from the CLI appears without restarting the TUI.

Pressing `F5` forces an immediate reload and full repaint while idle. While a run is in progress, `F5` repaints the terminal without reloading disk files so in-flight state is not disrupted.

## Modals

### `Ingest` Modal

Open the `Ingest` modal with `i`. Press `Tab` or `BackTab` to switch between the plan path input and the step marker input.

### `Settings` Modal

Open the `Settings` modal with `s`:
- **Theme picker:** press `t` to open the theme picker and switch among the built-in `default` theme and discovered RON themes (see [Themes](themes.md)).
- **Catalog browser and editor:** press `r` (Roles), `a` (Agents), `m` (MCP servers), or `i` (Inference servers) to open the catalog browser. Inside the browser:
  - `Up` / `Down`: select an entry
  - `a` (`[+ Add]`): open the editor modal to add a new entry
  - `e` (`[Edit]`): open the editor modal for the selected entry
  - `d` (`[Remove]`): remove a project-scoped entry
  - `Esc` (`[Back]`): return to `Settings`

Catalog entries that require credentials take OS keychain `(service, account)` secret references (stored beforehand via `orrery secret set`) rather than plaintext keys. Editing an existing `AgentCli` agent in the TUI editor preserves its configured `cargo_cache_dir` field.

### `Gate 1` Plan Approval Modal

Open the `Gate 1` modal with `g`. It displays the current `phase_id`, lifecycle `stage`, `gate1_approved` status, every `Drops:` line verbatim, and footer buttons `[Approve]`, `[Reject]`, `[Lint]`, and `[Close]`.
- `a` / `Enter` (when not rejecting): approve Gate 1 (`orrery lifecycle gate1-approve`)
- `x`: toggle inline rejection reason input; press `Enter` with non-empty text to reject Gate 1 (`orrery lifecycle gate1-reject --reason <TEXT>`)
- `l`: run plan contract lint and prepare Gate 1 (`orrery lifecycle gate1-prepare`)
- `Up` / `Down`: scroll content
- `Esc`: close the modal

### `Gate 2` Finding Triage Modal

Open the `Gate 2` modal with `t`. It lists parsed Finding Triage Cards with explicit text badges (`[next-phase]`, `[backlog]`, or `[drop]`) and footer buttons `[Apply]`, `[Cycle]`, and `[Close]`. Card rows and footer buttons can also be clicked with the mouse.
- `Up` / `Down`: select a finding card
- `Left` / `Right` / `Space`: cycle the selected card's disposition (`[next-phase]` → `[backlog]` → `[drop]` → `[next-phase]`; safe no-op when no cards are present)
- `Enter`: apply the selected dispositions (`orrery lifecycle triage`) and close the modal
- `Esc`: close the modal

### `Lifecycle Status` Modal

Open the `Lifecycle Status` modal with `p`. It displays `phase_id`, lifecycle `stage`, blind-seal status (`review_path`, `seal_sha256`, and `[VERIFIED]` / `[UNVERIFIED]` / `[NONE]` badge), `.tracker/` digest presence, `last_issue_reason`, and footer buttons `[Blind Review]`, `[Contract]`, `[Phase-Issue]`, and `[Close]`.
- `b`: run the blind review pass (`orrery lifecycle review-blind`)
- `c`: run the contract review pass (`orrery lifecycle review-contract`)
- `i`: resume from `NeedsPhaseIssue` via `phase-issue` (`orrery lifecycle phase-issue`)
- `Up` / `Down`: scroll content
- `Esc`: close the modal

### Edit-Lock While a Run Is Active

All lifecycle actions dispatched from the `Gate 1`, `Gate 2`, and `Lifecycle Status` modals (`Approve`, `Reject`, `Lint`, `Apply`, `Blind Review`, `Contract`, and `Phase-Issue`) are edit-locked while a workflow run is in progress. Triggering one during an active run is rejected without mutating `.orrery/lifecycle_state.toml` or `.tracker/`.

## Merge-on-Save Config Persistence

When a setting is changed in the TUI, Orrery reloads `.orrery/project.toml` from disk and writes back only the modified setting. CLI changes or manual edits made to `project.toml` while the TUI is open are preserved.
