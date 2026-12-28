# Phase AK Authoritative Interface Reference

**Phase goal:** Integrate the end-to-end phased development lifecycle (`project-plan`, `phase-plan`, HITL Gate 1 plan approval, deterministic staging, exit-code disambiguation + `phase-issue` routing, segregated two-process blind/contract `phase-review` with SHA-256 blind-seal and pre-Gate-2 `.tracker/` mutation checks, and HITL Gate 2 Finding Triage Cards) natively into `orrery-core`, `orrery-cli`, and `orrery-tui` while preserving `.orrery/phase.toml`, `.tracker/`, and `.rocket/` compatibility.

**Scope:** `orrery_core` (`crates/orrery-core/src/{lib.rs,lifecycle.rs}`, `.rocket/components/orrery_core.toml`), `orrery_cli` (`crates/orrery-cli/src/{args.rs,commands.rs}`, `crates/orrery-cli/tests/cli_smoke.rs`), `orrery_tui` (`crates/orrery-tui/src/{app.rs,bridge.rs,widgets.rs}`), and `docs` (`docs/cli-and-config.md`, `docs/tui.md`).

---

## §1 Shared Types & Data Structures (`crates/orrery-core/src/lifecycle.rs`)

Module export in `crates/orrery-core/src/lib.rs`: `pub mod lifecycle;`.

### §1.1 Constants & Subprocess Runner Abstraction
- `pub const LIFECYCLE_STATE_FILE: &str = "lifecycle_state.toml";`
- `pub const BLIND_SEAL_MARKER: &str = "<!-- SEALED: Independent pass locked -->";`
- `pub const DEFAULT_PLAN_REVIEW_MODEL: &str = "gemini-4-neon-high";`
- `#[derive(Debug, Clone, PartialEq, Eq)] pub struct CommandOutput { pub status_code: i32, pub stdout: String, pub stderr: String }`
- `pub trait CommandRunner: Send + Sync { fn run(&self, program: &str, args: &[String], cwd: &Path) -> Result<CommandOutput>; }`
- `#[derive(Debug, Default, Clone, Copy)] pub struct StdCommandRunner;` (implements `CommandRunner` via `std::process::Command`).

### §1.2 Argon Contract Linter Types
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct LintDiagnostic { pub step_id: Option<String>, pub code: String, pub message: String }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct StepDrops { pub step_id: String, pub drops: Vec<String> }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct LintReport { pub phase_id: Option<String>, pub base_gate: Option<String>, pub agent_steps: usize, pub user_steps: usize, pub drops: Vec<StepDrops>, pub diagnostics: Vec<LintDiagnostic> }`
  - `impl LintReport`:
    - `pub fn is_ok(&self) -> bool` (`self.diagnostics.is_empty()`)
    - `pub fn max_deferred_limit(&self) -> usize` (`2.max(self.agent_steps.div_ceil(3))`)

### §1.3 AGY Role-Tier Policy Types
- `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum LifecycleRole { ProjectPlan, PhasePlan, PhaseReview, PhaseIssue, StepExecute, Orchestrator }`
- `#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)] pub enum ModelTier { Unknown, Weak, Hydrogen, NeonMedium, NeonHigh, CarbonMedium, CarbonHigh }`
- `#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)] pub struct RoleTierPolicy { pub allow_weak_override: bool }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct RoleTierCheck { pub role: LifecycleRole, pub model: String, pub tier: ModelTier, pub allowed: bool, pub overridden: bool, pub reason: String }`

### §1.4 Rocket Bench Audit Types
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct RktbAuditReport { pub skipped: bool, pub passed: bool, pub exit_code: i32, pub has_errors: bool, pub has_hierarchy_drift: bool, pub output: String }`

### §1.5 Lifecycle State Machine, Blind-Seal & Triage Types
All TOML-persisted structs derive `Serialize, Deserialize` and carry `#[serde(deny_unknown_fields)]`:
- `#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)] pub enum LifecycleStage { #[default] Idle, PlanDrafted, Gate1AwaitingApproval, Staged, Running, NeedsPhaseIssue, ReviewBlindRunning, ReviewBlindSealed, ReviewContractRunning, Gate2AwaitingTriage, Complete }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] #[serde(deny_unknown_fields)] pub struct BlindSealRecord { pub review_path: PathBuf, pub seal_sha256: String, pub tracker_sha256: String, pub sealed_at: String, pub verified: bool }`
- `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum FindingDisposition { NextPhase, Backlog, Drop }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] #[serde(deny_unknown_fields)] pub struct TriageFinding { pub card_id: String, pub title: String, pub class: String, pub location: String, pub recommended: FindingDisposition, #[serde(default, skip_serializing_if = "Option::is_none")] pub decision: Option<FindingDisposition> }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct FindingDecision { pub card_id: String, pub disposition: FindingDisposition }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub enum LifecycleRoute { ProceedToReview, OperatorDecision { step_number: usize, reason: String }, PhaseIssue { exit_code: u8, recommended_model: String, reason: String }, Interrupted }`
- `#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)] #[serde(deny_unknown_fields)] pub struct LifecycleState { #[serde(default)] pub phase_id: String, #[serde(default)] pub stage: LifecycleStage, #[serde(default)] pub gate1_approved: bool, #[serde(default, skip_serializing_if = "Option::is_none")] pub gate1_rejection: Option<String>, #[serde(default)] pub drops: Vec<StepDrops>, #[serde(default, skip_serializing_if = "Option::is_none")] pub blind_seal: Option<BlindSealRecord>, #[serde(default)] pub triage_findings: Vec<TriageFinding>, #[serde(default, skip_serializing_if = "Option::is_none")] pub last_issue_reason: Option<String>, #[serde(default)] pub updated_at: String }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct StageReport { pub phase_id: String, pub commands_run: Vec<String>, pub max_deferred_steps: usize }`
- `#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub struct TriageApplyReport { pub next_phase_count: usize, pub backlog_count: usize, pub dropped_count: usize, pub commands_run: Vec<String> }`

---

## §2 Public Signatures & Error Contracts (`crates/orrery-core/src/lifecycle.rs`)

Error variants follow `crates/orrery-core/src/lib.rs:17-68` exactly: `Error::Io { path, source }`, `Error::PathTraversal { path }`, `Error::Validation { field, message }`, `Error::Security { message }`, `Error::Engine { step_number, message }`.

### §2.1 Argon Contract Linter, AGY Role-Tier Validator & `rktb` Gate (STEP 250)
- `pub fn lint_plan_contract(repo_root: &Path, plan_path: &Path) -> Result<LintReport>`:
  - Reads `plan_path` (`Error::Io` if missing/unreadable) and validates every rule from the phased plan contract:
    1. Header: `**Phase goal (Phase <ID>):**` present (`ID` matches `[A-Za-z0-9._-]+`); `**Base gate:**` present and non-placeholder (must not start with `<`); parses optional `**Forbidden paths:**` colon-separated patterns.
    2. `### Up Next` table: rows with numeric `#` must have `**STEP <ID>**` (`plan::is_step_id`) or `**[USER] <ID>**` (`^[A-Za-z0-9_-]+$`); rejects invalid step cells, duplicate `STEP` or `[USER]` IDs, and any `STEP <ID>` also appearing in `### Completed`.
    3. For every `STEP <ID>` in `### Up Next`:
       - Exactly one `### STEP <ID>:` heading at column 0 outside Markdown fenced code blocks (ignoring ` ``` ` / ` ~~~ ` fences, matching `plan.rs` fence parsing); flags missing or duplicate headings.
       - All 6 Argon tags (`[STEP_ID]`, `[SCOPE_LOCK]`, `[PRE_GATE]`, `[MUTATION_SPEC]`, `[POST_GATE]`, `[HALT_INVARIANT]`) present in strict order.
       - `[PRE_GATE]` has exactly 1 non-empty line.
       - `[POST_GATE]` has exactly 1 non-empty line containing `**Base gate:**` verbatim.
       - `[MUTATION_SPEC]` contains all 5 labels (`Goal:`, `Contract & Behavior:`, `Must still work:`, `Drops:`, `Tests:`) and `Drops:` is non-empty (`none` or one or more drop lines). Collects `StepDrops { step_id, drops }` for every step.
       - `ALLOWED_FILES:` has ≥ 1 bullet entry (`- <path>`), none matching `**Forbidden paths:**` or containing `..` parent traversal, and every non-glob entry not marked `(NEW)` exists under `repo_root`.
  - Returns `Ok(LintReport)` with all discovered violations in `diagnostics`.
- `pub fn classify_model_tier(model: &str) -> ModelTier`:
  - Case-insensitive classification: `carbon-high`/`carbon_high` -> `CarbonHigh`; `carbon-medium`/`carbon_medium`/`carbon` -> `CarbonMedium`; `neon-high`/`neon_high` -> `NeonHigh`; `neon-medium`/`neon_medium` -> `NeonMedium`; `hydrogen` -> `Hydrogen`; `flash`/`flash-lite`/`flash_lite`/`mini`/`nano`/`haiku` -> `Weak`; otherwise `Unknown`.
- `pub fn extract_agent_model(agent: &AgentConfig) -> Option<String>`:
  - Returns `Some(model)` for `CloudApi`/`LocalModel` when non-empty; for `AgentCli`, extracts the value of `--model <M>`, `-m <M>`, or `--model=<M>` from `command`.
- `pub fn validate_role_tier(role: LifecycleRole, model: &str, policy: RoleTierPolicy) -> RoleTierCheck`:
  - Required minimum tier: `ProjectPlan | PhasePlan | PhaseReview | PhaseIssue` -> `ModelTier::NeonHigh` (accepts `NeonHigh`, `CarbonMedium`, `CarbonHigh`); `StepExecute` -> `ModelTier::NeonMedium`; `Orchestrator` -> `ModelTier::Hydrogen`.
  - Rejects any tier below minimum (`allowed: false`, explanatory `reason`) unless `policy.allow_weak_override == true` (`allowed: true, overridden: true`).
- `pub fn validate_agent_role_tier(role: LifecycleRole, agent: &AgentConfig, policy: RoleTierPolicy) -> Result<RoleTierCheck>`:
  - Extracts model via `extract_agent_model` (missing -> `""` -> `ModelTier::Unknown`), delegates to `validate_role_tier`, and returns `Err(Error::Validation { field: "lifecycle.role_tier".into(), message: check.reason })` when `!check.allowed`.
- `pub fn run_rktb_audit(repo_root: &Path, runner: &dyn CommandRunner) -> Result<RktbAuditReport>`:
  - If `!repo_root.join(".rocket").is_dir()`, returns `RktbAuditReport { skipped: true, passed: true, exit_code: 0, has_errors: false, has_hierarchy_drift: false, output: String::new() }`.
  - Otherwise runs `rktb --path <repo_root> audit --strict` via `runner`.
  - Sets `has_errors = output.contains("[ERROR]") || exit_code != 0`, `has_hierarchy_drift = output.contains("HierarchyDrift")`, and `passed = !has_errors && !has_hierarchy_drift`.

### §2.2 State Machine, Deterministic Staging, Exit-Code Routing, Blind-Seal & Gate 2 Triage (STEP 251)
- `pub fn default_review_path(repo_root: &Path, phase_id: &str) -> PathBuf`:
  - Returns `repo_root.join(".phased/reviews").join(format!("phase-{}.md", slug))`, where `slug` is `phase_id.trim()` if non-empty (and free of path separators / `..`), else `"current"`.
- `pub fn load_lifecycle_state(orrery_dir: &Path) -> Result<LifecycleState>` and `pub fn save_lifecycle_state(orrery_dir: &Path, state: &LifecycleState) -> Result<()>`:
  - Persists `.orrery/lifecycle_state.toml`. `load_lifecycle_state` returns `LifecycleState::default()` on `NotFound`. Both reject symlink targets escaping `orrery_dir` (`Error::PathTraversal { path }`). `save_lifecycle_state` writes via temp file + atomic rename inside `orrery_dir`.
- `pub fn exit_code_for_outcome(outcome: &RunOutcome) -> u8`:
  - `RunOutcome::Completed { .. } | RunOutcome::NoPendingSteps` -> `0`
  - `RunOutcome::AwaitingOperator { .. }` -> `3`
  - `RunOutcome::Deferred { .. }` -> `4`
  - `RunOutcome::DeferLimitReached { .. }` -> `5`
  - `RunOutcome::Interrupted` -> `130`
- `pub fn route_run_outcome(outcome: &RunOutcome) -> LifecycleRoute`:
  - `Completed { .. } | NoPendingSteps` -> `LifecycleRoute::ProceedToReview`
  - `AwaitingOperator { step_number, reason }` -> `LifecycleRoute::OperatorDecision { step_number: *step_number, reason: reason.clone() }`
  - `Deferred { step_number, reason }` -> `LifecycleRoute::PhaseIssue { exit_code: 4, recommended_model: DEFAULT_PLAN_REVIEW_MODEL.into(), reason: format!("step {step_number} deferred: {reason}") }`
  - `DeferLimitReached { deferred, limit }` -> `LifecycleRoute::PhaseIssue { exit_code: 5, recommended_model: DEFAULT_PLAN_REVIEW_MODEL.into(), reason: format!("{deferred} steps deferred (limit {limit})") }`
  - `Interrupted` -> `LifecycleRoute::Interrupted`
- `pub fn record_phase_issue_route(orrery_dir: &Path, outcome: &RunOutcome) -> Result<(LifecycleRoute, LifecycleState)>`:
  - Routes `outcome`; for `LifecycleRoute::PhaseIssue { reason, .. }`, updates `state.stage = LifecycleStage::NeedsPhaseIssue` and `state.last_issue_reason = Some(reason.clone())`, stamps `updated_at`, and saves atomically.
- `pub fn resume_phase_issue(orrery_dir: &Path, model: &str, policy: RoleTierPolicy) -> Result<LifecycleState>`:
  - Validates `validate_role_tier(LifecycleRole::PhaseIssue, model, policy)` (`Error::Validation { field: "lifecycle.role_tier".into(), message }` if disallowed).
  - Loads `.orrery/lifecycle_state.toml`; requires `state.stage == LifecycleStage::NeedsPhaseIssue` (`Error::Validation { field: "lifecycle.stage".into(), message }` otherwise).
  - Transitions `state.stage = LifecycleStage::Staged`, clears `state.last_issue_reason = None`, stamps `updated_at`, saves atomically, and returns updated `LifecycleState`.
- `pub fn prepare_gate1(repo_root: &Path, orrery_dir: &Path, plan_path: &Path, runner: &dyn CommandRunner) -> Result<(LintReport, RktbAuditReport, LifecycleState)>`:
  - Runs `lint_plan_contract` and `run_rktb_audit`; returns `Err(Error::Validation { .. })` without mutating state if either fails.
  - Otherwise sets `phase_id`, `drops = lint.drops.clone()`, `stage = LifecycleStage::Gate1AwaitingApproval`, `gate1_approved = false`, `gate1_rejection = None`, saves atomically, and returns `(lint, audit, state)`.
- `pub fn approve_gate1(orrery_dir: &Path) -> Result<LifecycleState>` and `pub fn reject_gate1(orrery_dir: &Path, reason: &str) -> Result<LifecycleState>`:
  - `approve_gate1` requires `stage == Gate1AwaitingApproval`; sets `gate1_approved = true`, `gate1_rejection = None`, saves atomically.
  - `reject_gate1` requires non-empty trimmed `reason`; sets `gate1_approved = false`, `gate1_rejection = Some(...)`, `stage = LifecycleStage::PlanDrafted`, saves atomically.
- `pub fn stage_phase(repo_root: &Path, orrery_dir: &Path, plan_path: &Path, step_marker: &str, runner: &dyn CommandRunner) -> Result<StageReport>`:
  - Requires `state.gate1_approved == true` (`Error::Validation` otherwise). Re-runs `lint_plan_contract` and `run_rktb_audit` and aborts on any failure.
  - Runs deterministic staging commands in strict order via `runner`:
    1. `neb --root <repo_root> plan import <plan_path> --write`
    2. `scripts/phased-step.sh new-phase`
    3. `orrery ingest <plan_path> --marker <step_marker>`
    4. `orrery config set limits.max_deferred_steps <max_deferred_limit>`
  - Fails fast with `Error::Engine { step_number: 0, message }` on any non-zero exit code without advancing `stage`.
  - On full success, sets `state.stage = LifecycleStage::Staged`, saves atomically, and returns `StageReport`.
- `pub fn compute_blind_seal(review_markdown: &str) -> Result<String>`:
  - Locates exact trimmed lines equal to `BLIND_SEAL_MARKER`; errors (`Error::Validation`) if 0 or >1 occurrences.
  - Returns `crate::plan::sha256_hex` over the exact byte slice strictly preceding the marker line.
- `pub fn snapshot_tracker_tree(repo_root: &Path) -> Result<String>`:
  - Returns `crate::plan::sha256_hex(b"")` when `.tracker/` does not exist.
  - Recursively walks `.tracker/` in sorted relative-path order, skipping `.tracker/.lock`, rejecting any symlink escaping `.tracker/` (`Error::PathTraversal { path }`), and hashing `<rel_path>\0<byte_len>\0<bytes>\n` for every regular file with `Sha256`.
- `pub fn parse_finding_triage_cards(review_markdown: &str) -> Vec<TriageFinding>`:
  - Parses `## Finding Triage Cards` entries headed by `### Card <N> — <title>` (also accepting ` - ` separator, where `<N>` is 1+ ASCII digits).
  - Canonical `card_id` format: **`format!("card-{n}")`** (strictly lowercase and whitespace-free, e.g. `"card-1"`, `"card-2"`), matched verbatim by `apply_gate2_triage`, CLI `--decision <card_id>=<disposition>`, and TUI `FindingDecision`.
  - Reads `- **Class:**`, `- **Location:**`, and `- **Recommended disposition:**` (`[next-phase]` -> `NextPhase`, `[backlog]` -> `Backlog`, `[drop]` -> `Drop`).
- `pub fn execute_review_blind(repo_root: &Path, orrery_dir: &Path, review_path: &Path, reviewer_model: &str, policy: RoleTierPolicy, review_cmd: (&str, &[String]), runner: &dyn CommandRunner) -> Result<BlindSealRecord>`:
  - Validates `validate_role_tier(LifecycleRole::PhaseReview, reviewer_model, policy)` (`Error::Validation` on rejection).
  - Snapshots `tracker_before = snapshot_tracker_tree(repo_root)?`, persists `ReviewBlindRunning`, invokes `review_cmd` via `runner`, checks exit 0 (`Error::Engine { step_number: 0, message }` on failure).
  - Verifies `snapshot_tracker_tree(repo_root)? == tracker_before` (`Error::Security { message }` if `.tracker/` changed).
  - Reads `review_path`, computes `seal_sha256 = compute_blind_seal(&raw)?`, stores `BlindSealRecord { review_path, seal_sha256, tracker_sha256: tracker_before, sealed_at, verified: true }`, sets `stage = LifecycleStage::ReviewBlindSealed`, saves atomically.
- `pub fn execute_review_contract(repo_root: &Path, orrery_dir: &Path, reviewer_model: &str, policy: RoleTierPolicy, contract_cmd: (&str, &[String]), runner: &dyn CommandRunner) -> Result<LifecycleState>`:
  - Requires `stage == LifecycleStage::ReviewBlindSealed` and `blind_seal.is_some()` (enforces two-process separation).
  - Validates `validate_role_tier(LifecycleRole::PhaseReview, reviewer_model, policy)`.
  - Pre-check: verifies `compute_blind_seal(&before_md)? == seal.seal_sha256` and `snapshot_tracker_tree(repo_root)? == seal.tracker_sha256` (aborts with `Error::Security { message }` on mismatch).
  - Persists `ReviewContractRunning`, invokes `contract_cmd` via `runner`, checks exit 0 (`Error::Engine { step_number: 0, message }` on failure).
  - Post-check: re-reads `seal.review_path`, verifies `compute_blind_seal(&after_md)? == seal.seal_sha256` and `snapshot_tracker_tree(repo_root)? == seal.tracker_sha256`; on mismatch marks `seal.verified = false`, saves atomically, and returns `Err(Error::Security { message })`.
  - Parses `state.triage_findings = parse_finding_triage_cards(&after_md)`, sets `stage = LifecycleStage::Gate2AwaitingTriage`, saves atomically.
- `pub fn apply_gate2_triage(repo_root: &Path, orrery_dir: &Path, decisions: &[FindingDecision], runner: &dyn CommandRunner) -> Result<TriageApplyReport>`:
  - Requires `stage == LifecycleStage::Gate2AwaitingTriage`.
  - Validates every `TriageFinding` has a unique matching `FindingDecision` (verbatim `card_id`, e.g. `"card-1"`) and no unknown `card_id` exists (`Error::Validation` otherwise).
  - Zero `.tracker/` mutations occur before this function is called. For each finding:
    - `NextPhase`: runs `neb --root <repo_root> bug <title> --status pending`
    - `Backlog`: runs `neb --root <repo_root> bug <title> --phase backlog --status pending`
    - `Drop`: runs no `neb` command
  - If `repo_root.join(".rocket").is_dir()`, runs `rktb --path <repo_root> pull`.
  - Updates `finding.decision = Some(...)`, sets `stage = LifecycleStage::Complete`, saves atomically, and returns `TriageApplyReport`.

---

## §3 CLI Subcommands, Exit Codes & TUI Contracts

### §3.1 Disambiguated Run Exit Codes & Phase-Issue Recording (`crates/orrery-cli/src/commands.rs`, STEP 252)
`dispatch_run_with_cancel` delegates exit-code mapping to `orrery_core::lifecycle::exit_code_for_outcome`:
- `0`: `RunOutcome::Completed` / `RunOutcome::NoPendingSteps`
- `1`: General runtime / validation error
- `2`: Clap CLI usage error
- `3`: `RunOutcome::AwaitingOperator`
- `4`: `RunOutcome::Deferred` (single-step deferral in `Run` mode -> calls `record_phase_issue_route(&store.orrery_dir(), &outcome)` to persist `NeedsPhaseIssue` + `last_issue_reason` before exiting `4`)
- `5`: `RunOutcome::DeferLimitReached` (deferral limit reached in `Loop` mode -> calls `record_phase_issue_route(&store.orrery_dir(), &outcome)` to persist `NeedsPhaseIssue` + `last_issue_reason` before exiting `5`)
- `130`: `RunOutcome::Interrupted`

### §3.2 Native Phased Lifecycle CLI Subcommands (`crates/orrery-cli/src/{args.rs,commands.rs}`, STEP 252)
Add `Command::Lifecycle(LifecycleCmd)` (`orrery lifecycle <SUBCOMMAND>`), keeping `CliContext` unchanged (using internal `dispatch_lifecycle_with_runner(..., runner: &dyn CommandRunner)` called with `&StdCommandRunner` from `dispatch`):
- Path/marker default resolution:
  - `--plan: Option<PathBuf>` (`Lint`, `Gate1Prepare`, `Stage`): if `Some(p)` use `p`; else if `.orrery/project.toml` loads use `cfg.plan_path`; else fall back to `PathBuf::from("STEPPED_IMPLEMENTATION_PLAN.md")`.
  - `--marker: Option<String>` (`Stage`): if `Some(m)` use `m`; else if `.orrery/project.toml` loads use `cfg.step_marker`; else fall back to `"### STEP "`.
  - `--cmd: Vec<String>` (`ReviewBlind`, `ReviewContract`): `#[arg(long, num_args = 1.., allow_hyphen_values = true)]`. When empty, defaults to `("true", &[])`; when non-empty, `cmd[0]` is program and `&cmd[1..]` are args.
- Subcommands:
  - `orrery lifecycle lint [--plan <PATH>] [--json]` — lints Argon contract + runs `rktb audit --strict`; exits `0` when both pass, `1` with diagnostics on failure. Must NOT touch keyring, Docker, or require `.orrery/project.toml` (`BUG-0048`).
  - `orrery lifecycle gate1-prepare [--plan <PATH>]` — runs `prepare_gate1`, prints phase ID and every `Drops:` line verbatim.
  - `orrery lifecycle gate1-approve` — runs `approve_gate1`.
  - `orrery lifecycle gate1-reject --reason <TEXT>` — runs `reject_gate1`.
  - `orrery lifecycle stage [--plan <PATH>] [--marker <STR>]` — runs `stage_phase` (`neb plan import --write` -> `scripts/phased-step.sh new-phase` -> `orrery ingest` -> `orrery config set limits.max_deferred_steps`).
  - `orrery lifecycle status [--json]` — displays `LifecycleState` (`stage`, `phase_id`, `gate1_approved`, blind-seal `seal_sha256` & `verified`, triage card counts, `last_issue_reason`). Works even without `.orrery/project.toml`.
  - `orrery lifecycle review-blind --review-file <PATH> [--model <MODEL>] [--allow-weak-override] [--cmd <ARG>...]` — runs `execute_review_blind` (default `--model gemini-4-neon-high`).
  - `orrery lifecycle review-contract [--model <MODEL>] [--allow-weak-override] [--cmd <ARG>...]` — runs `execute_review_contract` (default `--model gemini-4-neon-high`; verifies `seal_sha256` and `.tracker/` integrity before and after).
  - `orrery lifecycle triage [--decision <CARD_ID=next-phase|backlog|drop>]...` — parses each `<card_id>=<disposition>` pair (e.g. `card-1=backlog`) and runs `apply_gate2_triage`.
  - `orrery lifecycle phase-issue [--model <MODEL>] [--allow-weak-override]` — calls `resume_phase_issue(&store.orrery_dir(), &model, policy)` (default `--model gemini-4-neon-high`), printing the prior `last_issue_reason` and any `StepStatus::Deferred` step IDs from checkpoint, and transitioning `NeedsPhaseIssue` -> `Staged`.

### §3.3 TUI Lifecycle State, Actions & Bridge Wiring (`crates/orrery-tui/src/{app.rs,bridge.rs}`, `crates/orrery-cli/src/commands.rs`, STEP 253)
- `App` gains `pub lifecycle: LifecycleState` (initialized via `LifecycleState::default()` in `App::new`, loaded from `.orrery/lifecycle_state.toml` in `load_initial_app` and `reload_app_from_disk`; `disk_stamp` includes `.orrery/lifecycle_state.toml`).
- `EngineController` gains private `command_runner: Arc<dyn CommandRunner>` (default `Arc::new(StdCommandRunner)` in `EngineController::new`, overridable via `pub fn with_command_runner(mut self, runner: Arc<dyn CommandRunner>) -> Self`).
- 7 new `AppAction` variants in `crates/orrery-tui/src/app.rs` with exact bridge calls and 100% `cli_equivalent` parity in `crates/orrery-cli/src/commands.rs` (zero new `None` exemptions):
  1. `AppAction::LifecycleLint`:
     - Bridge call: resolves `plan_path = self.store.resolve_safe_path(&app.config.plan_path)?` and invokes `prepare_gate1(self.store.project_root(), &self.store.orrery_dir(), &plan_path, self.command_runner.as_ref())?`, updating `app.lifecycle = state`.
     - `cli_equivalent`: `["orrery", "lifecycle", "gate1-prepare"]`
  2. `AppAction::Gate1Approve`:
     - Bridge call: `approve_gate1(&self.store.orrery_dir())?`, updating `app.lifecycle`.
     - `cli_equivalent`: `["orrery", "lifecycle", "gate1-approve"]`
  3. `AppAction::Gate1Reject(String)`:
     - Bridge call: `reject_gate1(&self.store.orrery_dir(), reason)?`, updating `app.lifecycle`.
     - `cli_equivalent`: `["orrery", "lifecycle", "gate1-reject", "--reason", reason]`
  4. `AppAction::ReviewBlind`:
     - Bridge call: derives `review_path = default_review_path(self.store.project_root(), &app.lifecycle.phase_id)`, invokes `execute_review_blind(self.store.project_root(), &self.store.orrery_dir(), &review_path, DEFAULT_PLAN_REVIEW_MODEL, RoleTierPolicy::default(), ("true", &[]), self.command_runner.as_ref())?`, and reloads `app.lifecycle = load_lifecycle_state(&self.store.orrery_dir())?`.
     - `cli_equivalent`: `["orrery", "lifecycle", "review-blind", "--review-file", ".phased/reviews/phase-current.md", "--model", "gemini-4-neon-high"]`
  5. `AppAction::ReviewContract`:
     - Bridge call: invokes `execute_review_contract(self.store.project_root(), &self.store.orrery_dir(), DEFAULT_PLAN_REVIEW_MODEL, RoleTierPolicy::default(), ("true", &[]), self.command_runner.as_ref())?`, updating `app.lifecycle`.
     - `cli_equivalent`: `["orrery", "lifecycle", "review-contract", "--model", "gemini-4-neon-high"]`
  6. `AppAction::Gate2ApplyTriage(Vec<FindingDecision>)`:
     - Bridge call: invokes `apply_gate2_triage(self.store.project_root(), &self.store.orrery_dir(), decisions, self.command_runner.as_ref())?` and reloads `app.lifecycle = load_lifecycle_state(&self.store.orrery_dir())?`.
     - `cli_equivalent`: `["orrery", "lifecycle", "triage", "--decision", "<card_id>=<disposition>", ...]` (e.g. `"card-1=backlog"`).
  7. `AppAction::ResumePhaseIssue`:
     - Bridge call: invokes `resume_phase_issue(&self.store.orrery_dir(), DEFAULT_PLAN_REVIEW_MODEL, RoleTierPolicy::default())?`, updating `app.lifecycle`.
     - `cli_equivalent`: `["orrery", "lifecycle", "phase-issue", "--model", "gemini-4-neon-high"]`
- Bridge invariants:
  - All 7 lifecycle actions respect `self.has_running_task()` edit-lock (`EDIT_BLOCKED_WHILE_RUNNING`, returning `Ok(false)` without mutating disk or state).
  - All 7 actions are included in `action_refreshes_disk_stamp` so disk stamps stay in sync after TUI-initiated lifecycle changes.
  - In `EngineController::poll_finished`, directly on `Ok(Ok(outcome))` (outside `apply_task_result`'s `Running | AwaitingOperator` guard, since `drain_pending_events` may already have processed `EngineEvent::RunFinished`), when `outcome` is `RunOutcome::Deferred { .. }` or `RunOutcome::DeferLimitReached { .. }`, call `record_phase_issue_route(&self.store.orrery_dir(), &outcome)` and update `app.lifecycle`.

### §3.4 TUI Lifecycle Modals, Keybindings & Rendering (`crates/orrery-tui/src/{app.rs,widgets.rs}`, STEP 254)
- 3 new `Modal` variants in `crates/orrery-tui/src/app.rs`:
  1. `Modal::Gate1Approval { reject_input: String, rejecting: bool, scroll: u16 }` — global key **`g`**. Shows `phase_id`, `stage`, `gate1_approved`, every `Drops:` line verbatim, inline reject input when `rejecting == true`, and footer buttons `[Approve] [Reject] [Lint] [Close]`. Keys: `a`/`Enter` (when not rejecting) -> `Gate1Approve`; `x` -> toggles `rejecting` (`Enter` with non-empty text -> `Gate1Reject`); `l` -> `LifecycleLint`; `Up`/`Down` -> scroll; `Esc` -> close.
  2. `Modal::Gate2Triage { selected: usize, decisions: Vec<FindingDecision>, scroll: u16 }` — global key **`t`**. Shows Finding Triage Cards with explicit text badges `[next-phase]` / `[backlog]` / `[drop]` per card and footer buttons `[Apply] [Cycle] [Close]`. Keys: `Up`/`Down` -> select card; `Left`/`Right`/`Space` -> no-op safely when `decisions.is_empty()`, otherwise cycle `decisions[selected].disposition` (`NextPhase -> Backlog -> Drop -> NextPhase`); `Enter` -> emit `Gate2ApplyTriage(decisions)` and close (safe for empty list too); `Esc` -> close.
  3. `Modal::LifecycleStatus { scroll: u16 }` — global key **`p`**. Shows `phase_id`, `stage`, blind-seal status (`review_path`, `seal_sha256`, text+luminance badge `[VERIFIED]` / `[UNVERIFIED]` / `[NONE]`), `.tracker/` digest presence, `last_issue_reason`, and footer buttons `[Blind Review] [Contract] [Phase-Issue] [Close]`. Keys: `b` -> `ReviewBlind`; `c` -> `ReviewContract`; `i` -> `ResumePhaseIssue`; `Up`/`Down` -> scroll; `Esc` -> close.
- Layout & Accessibility:
  - All 3 modals render inside `catalog_modal_rect(area)` (`68×18` at `80×24`). `FOOTER_MENU_SPEC` stays unchanged at 8 items (zero `80×24` clipping).
  - Mouse hit-testing in `widgets.rs` / `app.rs` supports clicking footer buttons inside all 3 modals (and card rows in `Gate2Triage`) via `layout_button_row`.
  - All rendered strings pass through `sanitize_single_line` / `sanitize_multiline` and wrap with `Wrap { trim: false }`.
  - `help_paragraph` documents `g / t / p : Gate 1 / Gate 2 triage / Lifecycle status` while keeping `"Esc             : Close modal"` last.
  - `every_cell_has_black_or_panel_background` tests all 3 new `Modal` variants.

---

## §4 Cross-Step Invariants & Ownership Boundaries

1. **Backward compatibility:** Existing `.orrery/project.toml`, `.orrery/phase.toml`, `.orrery/checkpoints/workflow_state.toml`, `.orrery/agents/*.toml`, `.tracker/`, and `.rocket/` files remain 100% valid with zero schema-breaking changes.
2. **No Python & no host-path leaks:** All native lifecycle logic is pure Rust (`language-priority.md`). Unit and integration tests use `TempDir` + mock `CommandRunner` + reserved placeholders (`example.com`, `192.0.2.0/24`, `testuser`) with zero host paths or live network calls.
3. **Permanent regression invariants preserved:** `acceptance_fixture_counts_plan_steps`, `docs_use_plain_technical_wording`, `tui_action_parity`, `every_cell_has_black_or_panel_background`, `hit_test_corners`, `direct_keys_match_their_controls`, `BUG-0048` lazy keyring/Docker decoupling, and §9.20.5 `User`-step continuation.
4. **Rocket Bench ownership:** `.rocket/components/orrery_core.toml` registers `crates/orrery-core/src/lifecycle.rs` with zero `[ERROR]` and zero `[WARN] HierarchyDrift` under `rktb --path . audit --strict`.

---

## §5 Nebulous Traceability

| Nebulous ID | Covered By Section(s) | Planned Step(s) |
| :--- | :--- | :--- |
| `FEAT-0009` | `§1`, `§2.1`, `§2.2`, `§4` | `STEP 250`, `STEP 251` |
| `FEAT-0008` | `§3.1`, `§3.2`, `§3.3`, `§4` | `STEP 252`, `STEP 253`, `STEP 255` |
| `FEAT-0010` | `§3.3`, `§3.4`, `§4` | `STEP 253`, `STEP 254`, `STEP 255` |
