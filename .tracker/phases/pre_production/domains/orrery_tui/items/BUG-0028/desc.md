## Problem Description
`crates/orrery-tui/src/widgets.rs:844-849` (`settings_paragraph`): the hook event list has step_start, step_pass, step_retry and halt, but no `HookEvent::StepDefer`, so a configured `hooks.on_step_defer` never shows on the Settings `Hooks:` line. Suggested fix: add `("step_defer", HookEvent::StepDefer)` to the list and a test that renders it.
Kind: bug
Found during: Phase Y review (Claude)

## Reproduction Steps
1. `orrery hook set defer phased:step_defer --on-failure halt`
2. Open the TUI and press `s`.
3. Observe: `Hooks:` has no `step_defer=` entry.

## Fix Log & Agent Notes
