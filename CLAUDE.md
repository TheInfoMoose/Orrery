# Orrery — agent notes

- **Workflow:** phased (since 2026-11-20). Use the `phased-workflow` skill. Steps 1–124 ran under the hybrid workflow.
  - Claude plans phases and reviews them; it never builds or tests code here. A PreToolUse hook enforces this. Override: `touch .git/phased-unlock`.
  - Gemini Hydrogen orchestrates and commits; Gemini Neon codes.
- **neb tracking:** yes (`.tracker/`, `neb-tracking` skill).
- **Orrery orchestration:** yes. `.orrery/` uses the `gemini-phased` profile (since 2026-11-21: Loop mode, defer hooks; `orrery-setup` → `references/phased-profile.md`). Phases run with `orrery run` or the desktop Hydrogen path; use desktop for phases likely to need amendments.
- **Gates:** every cargo command except `cargo fmt` takes `--locked` (plan → "Rules for every step").
- **Step headings are permanent:** Step 6's acceptance test counts the `### STEP ` headings in the plan.
- **Forbidden to Gemini:** `ORRERY_TECHNICAL_SPECIFICATION.md` and `STEPPED_IMPLEMENTATION_PLAN.pre-2026-11-13.md`.
