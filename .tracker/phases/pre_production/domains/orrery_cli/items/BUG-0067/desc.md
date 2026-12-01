## Problem Description
Phase AE review (Finding 3, pre-existing sibling): crates/orrery-cli/src/main.rs:86-89 writes render_error(&err) directly to ctx.err without SecretRedactor. If a non-run command (such as orrery mcp add-http or orrery mcp tools) returns an error containing Bearer/sk-/AIza/ghp_/xox tokens, they are printed unredacted to stderr.

## Reproduction Steps
1. Inspect `crates/orrery-cli`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `crates/orrery-cli`
