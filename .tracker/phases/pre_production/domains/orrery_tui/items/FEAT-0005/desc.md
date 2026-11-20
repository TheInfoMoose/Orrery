## Problem Description
The Live Stream panel is unreadable for AgentCli agents. Who needs it: the operator watching a run in the TUI. Done when: an agy or Claude Code stage shows its assistant text as plain lines, tool calls as one short line each, and a one-line result, all wrapped to the panel width.
- `crates/orrery-core/src/llm.rs:1270` (`CliContainerDriver`, `on_output`) emits every raw container stdout line as one `StreamEventKind::Output` event. With `--output-format stream-json` that is one JSON object per line.
- agy (observed in the V3 smoke run, 2026-11-20): `init` (dumps the full tool list), many `step_update` events (`agent_response` with `text_delta`; `tool` ACTIVE/DONE with `tool_name` + `tool_info.parameters`; `user_input`; `system_message`), and a closing `result` (`status`, `response`, `duration_seconds`, `usage`). Claude Code's stream-json uses a different shape (`type` + `message.content` blocks).
- `crates/orrery-tui/src/widgets.rs` (live stream panel) renders each event as one `Paragraph` line with no `Wrap`, so long lines are cut at the panel edge.
Spec/plan ref: to be designed (Orrery spec §9.x).

## Reproduction Steps
1. `cd ~/scratch/phased-v3 && orrery` (gemini-phased profile), Run.
2. Observe: the Live Stream shows `[S1:agy-hydrogen-orch] {"event":"step_update","step_update":{...` cut at the right edge.

## Fix Log & Agent Notes
