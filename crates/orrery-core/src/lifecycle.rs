use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::{AgentBackend, AgentConfig, atomic_write};
use crate::engine::RunOutcome;
use crate::plan::{is_step_id, sha256_hex};
use crate::{Error, Result};

pub const LIFECYCLE_STATE_FILE: &str = "lifecycle_state.toml";
pub const BLIND_SEAL_MARKER: &str = "<!-- SEALED: Independent pass locked -->";
pub const DEFAULT_PLAN_REVIEW_MODEL: &str = "gemini-4-neon-high";

const ARGON_TAGS: [&str; 6] = [
    "[STEP_ID]",
    "[SCOPE_LOCK]",
    "[PRE_GATE]",
    "[MUTATION_SPEC]",
    "[POST_GATE]",
    "[HALT_INVARIANT]",
];

const MUTATION_SPEC_LABELS: [&str; 5] = [
    "Goal:",
    "Contract & Behavior:",
    "Must still work:",
    "Drops:",
    "Tests:",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    pub status_code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub trait CommandRunner: Send + Sync {
    fn run(&self, program: &str, args: &[String], cwd: &Path) -> Result<CommandOutput>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct StdCommandRunner;

impl CommandRunner for StdCommandRunner {
    fn run(&self, program: &str, args: &[String], cwd: &Path) -> Result<CommandOutput> {
        let output = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .output()
            .map_err(|source| Error::Io {
                path: PathBuf::from(program),
                source,
            })?;

        Ok(CommandOutput {
            status_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintDiagnostic {
    pub step_id: Option<String>,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepDrops {
    pub step_id: String,
    pub drops: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintReport {
    pub phase_id: Option<String>,
    pub base_gate: Option<String>,
    pub agent_steps: usize,
    pub user_steps: usize,
    pub drops: Vec<StepDrops>,
    pub diagnostics: Vec<LintDiagnostic>,
}

impl LintReport {
    pub fn is_ok(&self) -> bool {
        self.diagnostics.is_empty()
    }

    pub fn max_deferred_limit(&self) -> usize {
        2.max(self.agent_steps.div_ceil(3))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LifecycleRole {
    ProjectPlan,
    PhasePlan,
    PhaseReview,
    PhaseIssue,
    StepExecute,
    Orchestrator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ModelTier {
    Unknown,
    Weak,
    Hydrogen,
    NeonMedium,
    NeonHigh,
    CarbonMedium,
    CarbonHigh,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleTierPolicy {
    pub allow_weak_override: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleTierCheck {
    pub role: LifecycleRole,
    pub model: String,
    pub tier: ModelTier,
    pub allowed: bool,
    pub overridden: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RktbAuditReport {
    pub skipped: bool,
    pub passed: bool,
    pub exit_code: i32,
    pub has_errors: bool,
    pub has_hierarchy_drift: bool,
    pub output: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LifecycleStage {
    #[default]
    Idle,
    PlanDrafted,
    Gate1AwaitingApproval,
    Staged,
    Running,
    NeedsPhaseIssue,
    ReviewBlindRunning,
    ReviewBlindSealed,
    ReviewContractRunning,
    Gate2AwaitingTriage,
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlindSealRecord {
    pub review_path: PathBuf,
    pub seal_sha256: String,
    pub tracker_sha256: String,
    pub sealed_at: String,
    pub verified: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FindingDisposition {
    NextPhase,
    Backlog,
    Drop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriageFinding {
    pub card_id: String,
    pub title: String,
    pub class: String,
    pub location: String,
    pub recommended: FindingDisposition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<FindingDisposition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingDecision {
    pub card_id: String,
    pub disposition: FindingDisposition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LifecycleRoute {
    ProceedToReview,
    OperatorDecision {
        step_number: usize,
        reason: String,
    },
    PhaseIssue {
        exit_code: u8,
        recommended_model: String,
        reason: String,
    },
    Interrupted,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifecycleState {
    #[serde(default)]
    pub phase_id: String,
    #[serde(default)]
    pub stage: LifecycleStage,
    #[serde(default)]
    pub gate1_approved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate1_plan_sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate1_rejection: Option<String>,
    #[serde(default)]
    pub drops: Vec<StepDrops>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blind_seal: Option<BlindSealRecord>,
    #[serde(default)]
    pub triage_findings: Vec<TriageFinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_issue_reason: Option<String>,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageReport {
    pub phase_id: String,
    pub commands_run: Vec<String>,
    pub max_deferred_steps: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriageApplyReport {
    pub next_phase_count: usize,
    pub backlog_count: usize,
    pub dropped_count: usize,
    pub commands_run: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableSection {
    Other,
    UpNext,
    Completed,
}

fn parse_fence_open(line: &str) -> Option<(u8, usize)> {
    let bytes = line.as_bytes();
    let indent = bytes.iter().take_while(|&&b| b == b' ').count();
    if indent > 3 {
        return None;
    }
    let rest = &bytes[indent..];
    let ch = *rest.first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let run_len = rest.iter().take_while(|&&b| b == ch).count();
    if run_len < 3 {
        return None;
    }
    if ch == b'`' && rest[run_len..].contains(&b'`') {
        return None;
    }
    Some((ch, run_len))
}

fn is_fence_close(line: &str, fence_char: u8, open_len: usize) -> bool {
    let bytes = line.as_bytes();
    let indent = bytes.iter().take_while(|&&b| b == b' ').count();
    if indent > 3 {
        return false;
    }
    let rest = &bytes[indent..];
    let run_len = rest.iter().take_while(|&&b| b == fence_char).count();
    if run_len < open_len {
        return false;
    }
    line[indent + run_len..].chars().all(char::is_whitespace)
}

fn is_valid_phase_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn is_valid_user_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn strip_wrapping_backticks(s: &str) -> &str {
    let trimmed = s.trim();
    trimmed
        .strip_prefix('`')
        .and_then(|inner| inner.strip_suffix('`'))
        .map(str::trim)
        .unwrap_or(trimmed)
}

fn extract_header_value(s: &str) -> &str {
    let trimmed = s.trim();
    if let Some((_, after_open)) = trimmed.split_once('`')
        && let Some((inner, _)) = after_open.split_once('`')
    {
        return inner.trim();
    }
    trimmed
}

fn normalize_relative_path(path: &str) -> String {
    let mut normalized = path.trim().replace('\\', "/");
    while let Some(stripped) = normalized.strip_prefix("./") {
        normalized = stripped.to_string();
    }
    normalized
}

fn parse_completed_step_id(line: &str) -> Option<String> {
    let after_first = line.trim_start().strip_prefix('|')?;
    let (raw_cell, _) = after_first.split_once('|')?;
    let cleaned: String = raw_cell.chars().filter(|&c| c != '*' && c != '`').collect();
    let rest = cleaned.trim().strip_prefix("STEP")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let id = rest.trim();
    if is_step_id(id) {
        Some(id.to_string())
    } else {
        None
    }
}

fn split_table_cells(line: &str) -> Option<Vec<&str>> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(str::trim).collect())
}

fn is_glob_pattern(path: &str) -> bool {
    path.contains('*') || path.contains('?') || path.contains('[')
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;
    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
    }
    for i in 1..=p.len() {
        for j in 1..=t.len() {
            if p[i - 1] == '*' {
                dp[i][j] = dp[i - 1][j] || dp[i][j - 1];
            } else if p[i - 1] == '?' || p[i - 1] == t[j - 1] {
                dp[i][j] = dp[i - 1][j - 1];
            }
        }
    }
    dp[p.len()][t.len()]
}

fn matches_forbidden(path: &str, forbidden_patterns: &[String]) -> bool {
    forbidden_patterns
        .iter()
        .any(|pat| pat == path || glob_match(pat, path))
}

fn has_parent_traversal(path: &str) -> bool {
    let p = Path::new(path);
    p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir))
}

fn parse_allowed_file_entry(entry: &str) -> (&str, bool) {
    let trimmed = entry.trim();
    let (raw_path, is_new) = if let Some(stripped) = trimmed.strip_suffix("(NEW)") {
        (stripped.trim(), true)
    } else if let Some((head, tail)) = trimmed.split_once(" (") {
        (head.trim(), tail.contains("NEW"))
    } else {
        (trimmed, false)
    };
    (strip_wrapping_backticks(raw_path), is_new)
}

fn push_diag(
    diagnostics: &mut Vec<LintDiagnostic>,
    step_id: Option<&str>,
    code: &str,
    message: impl Into<String>,
) {
    diagnostics.push(LintDiagnostic {
        step_id: step_id.map(str::to_string),
        code: code.to_string(),
        message: message.into(),
    });
}

fn strip_outer_fences<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let mut out = Vec::with_capacity(lines.len());
    let mut active_fence: Option<(u8, usize)> = None;
    for &line in lines {
        if let Some((fc, len)) = active_fence {
            if is_fence_close(line, fc, len) {
                active_fence = None;
                continue;
            }
            out.push(line);
        } else if let Some((fc, len)) = parse_fence_open(line) {
            active_fence = Some((fc, len));
        } else {
            out.push(line);
        }
    }
    out
}

fn validate_step_block(
    step_id: &str,
    body_lines: &[&str],
    repo_root: &Path,
    base_gate: Option<&str>,
    forbidden_paths: &[String],
    created_paths: &mut BTreeSet<String>,
    diagnostics: &mut Vec<LintDiagnostic>,
) -> StepDrops {
    let content_lines = strip_outer_fences(body_lines);
    let mut tag_positions: Vec<(usize, usize)> = Vec::new();
    let mut seen_tags: [Option<usize>; 6] = [None; 6];

    for (line_idx, line) in content_lines.iter().enumerate() {
        let trimmed = line.trim();
        if let Some(tag_idx) = ARGON_TAGS.iter().position(|&t| t == trimmed) {
            if seen_tags[tag_idx].is_some() {
                push_diag(
                    diagnostics,
                    Some(step_id),
                    "step.duplicate_tag",
                    format!("duplicate Argon tag {}", ARGON_TAGS[tag_idx]),
                );
            } else {
                seen_tags[tag_idx] = Some(line_idx);
            }
            tag_positions.push((tag_idx, line_idx));
        }
    }

    let mut all_present = true;
    for (tag_idx, tag) in ARGON_TAGS.iter().enumerate() {
        if seen_tags[tag_idx].is_none() {
            all_present = false;
            push_diag(
                diagnostics,
                Some(step_id),
                "step.missing_tag",
                format!("missing required Argon tag {tag}"),
            );
        }
    }

    let mut order_ok = true;
    for window in tag_positions.windows(2) {
        if window[0].0 >= window[1].0 {
            order_ok = false;
            push_diag(
                diagnostics,
                Some(step_id),
                "step.tag_order",
                format!(
                    "Argon tags out of order: {} appears after {}",
                    ARGON_TAGS[window[1].0], ARGON_TAGS[window[0].0]
                ),
            );
            break;
        }
    }

    if !all_present || !order_ok {
        return StepDrops {
            step_id: step_id.to_string(),
            drops: Vec::new(),
        };
    }

    let section_slice = |tag_idx: usize| -> &[&str] {
        let Some(start) = seen_tags[tag_idx] else {
            return &[];
        };
        let end = tag_positions
            .iter()
            .find(|&&(_, pos)| pos > start)
            .map(|&(_, pos)| pos)
            .unwrap_or(content_lines.len());
        &content_lines[start + 1..end]
    };

    // [SCOPE_LOCK] -> ALLOWED_FILES
    let scope_lines = section_slice(1);
    validate_allowed_files(
        step_id,
        scope_lines,
        repo_root,
        forbidden_paths,
        created_paths,
        diagnostics,
    );

    // [PRE_GATE]
    let pre_gate_lines: Vec<&str> = section_slice(2)
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if pre_gate_lines.len() != 1 {
        push_diag(
            diagnostics,
            Some(step_id),
            "step.pre_gate",
            format!(
                "[PRE_GATE] must have exactly 1 non-empty line, found {}",
                pre_gate_lines.len()
            ),
        );
    }

    // [MUTATION_SPEC]
    let mutation_lines = section_slice(3);
    let drops = validate_mutation_spec(step_id, mutation_lines, diagnostics);

    // [POST_GATE]
    let post_gate_lines: Vec<&str> = section_slice(4)
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if post_gate_lines.len() != 1 {
        push_diag(
            diagnostics,
            Some(step_id),
            "step.post_gate",
            format!(
                "[POST_GATE] must have exactly 1 non-empty line, found {}",
                post_gate_lines.len()
            ),
        );
    } else if let Some(bg) = base_gate
        && !post_gate_lines[0].contains(bg)
    {
        push_diag(
            diagnostics,
            Some(step_id),
            "step.post_gate_base_gate",
            "[POST_GATE] must contain Base gate verbatim",
        );
    }

    StepDrops {
        step_id: step_id.to_string(),
        drops,
    }
}

fn validate_allowed_files(
    step_id: &str,
    scope_lines: &[&str],
    repo_root: &Path,
    forbidden_paths: &[String],
    created_paths: &mut BTreeSet<String>,
    diagnostics: &mut Vec<LintDiagnostic>,
) {
    let mut in_allowed = false;
    let mut entries: Vec<&str> = Vec::new();

    for line in scope_lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "ALLOWED_FILES:" {
            in_allowed = true;
            continue;
        }
        if in_allowed {
            if let Some(item) = trimmed.strip_prefix("- ") {
                entries.push(item.trim());
            } else if trimmed.ends_with(':') {
                break;
            }
        }
    }

    if entries.is_empty() {
        push_diag(
            diagnostics,
            Some(step_id),
            "step.allowed_files_empty",
            "ALLOWED_FILES must contain at least one bullet entry",
        );
        return;
    }

    let mut step_created: Vec<String> = Vec::new();
    for entry in entries {
        let (path, is_new) = parse_allowed_file_entry(entry);
        if path.is_empty() {
            push_diag(
                diagnostics,
                Some(step_id),
                "step.allowed_file_empty",
                "empty path entry in ALLOWED_FILES",
            );
            continue;
        }
        if has_parent_traversal(path) {
            push_diag(
                diagnostics,
                Some(step_id),
                "step.allowed_file_traversal",
                format!("ALLOWED_FILES entry escapes workspace: {path}"),
            );
            continue;
        }
        let is_forbidden = matches_forbidden(path, forbidden_paths);
        if is_forbidden {
            push_diag(
                diagnostics,
                Some(step_id),
                "step.allowed_file_forbidden",
                format!("ALLOWED_FILES entry matches Forbidden paths: {path}"),
            );
        }
        let normalized = normalize_relative_path(path);
        if !is_new
            && !is_glob_pattern(path)
            && !repo_root.join(path).exists()
            && !created_paths.contains(&normalized)
        {
            push_diag(
                diagnostics,
                Some(step_id),
                "step.allowed_file_missing",
                format!("ALLOWED_FILES entry does not exist and is not marked (NEW): {path}"),
            );
        }
        if is_new && !is_glob_pattern(path) && !is_forbidden {
            step_created.push(normalized);
        }
    }
    created_paths.extend(step_created);
}

fn validate_mutation_spec(
    step_id: &str,
    mutation_lines: &[&str],
    diagnostics: &mut Vec<LintDiagnostic>,
) -> Vec<String> {
    let mut found_labels = [false; 5];
    let mut in_drops = false;
    let mut drops: Vec<String> = Vec::new();

    for line in mutation_lines {
        let trimmed = line.trim();
        let matched_label = MUTATION_SPEC_LABELS
            .iter()
            .position(|&label| trimmed.starts_with(label));

        if let Some(idx) = matched_label {
            found_labels[idx] = true;
            if idx == 3 {
                in_drops = true;
                let rest = trimmed["Drops:".len()..].trim();
                if !rest.is_empty() {
                    drops.push(rest.to_string());
                }
            } else {
                in_drops = false;
            }
            continue;
        }

        if in_drops && !trimmed.is_empty() {
            drops.push(trimmed.to_string());
        }
    }

    for (idx, label) in MUTATION_SPEC_LABELS.iter().enumerate() {
        if !found_labels[idx] {
            push_diag(
                diagnostics,
                Some(step_id),
                "step.mutation_spec_label",
                format!("[MUTATION_SPEC] missing required label {label}"),
            );
        }
    }

    if found_labels[3] && drops.is_empty() {
        push_diag(
            diagnostics,
            Some(step_id),
            "step.empty_drops",
            "[MUTATION_SPEC] Drops: must be non-empty ('none' or one or more drop lines)",
        );
    }

    drops
}

pub fn lint_plan_contract(repo_root: &Path, plan_path: &Path) -> Result<LintReport> {
    let raw = std::fs::read_to_string(plan_path).map_err(|source| Error::Io {
        path: plan_path.to_path_buf(),
        source,
    })?;
    let normalized = raw.replace("\r\n", "\n");

    let mut phase_id: Option<String> = None;
    let mut base_gate: Option<String> = None;
    let mut forbidden_paths: Vec<String> = Vec::new();
    let mut diagnostics: Vec<LintDiagnostic> = Vec::new();

    let mut section = TableSection::Other;
    let mut up_next_steps: Vec<String> = Vec::new();
    let mut seen_agent_ids: BTreeSet<String> = BTreeSet::new();
    let mut seen_user_ids: BTreeSet<String> = BTreeSet::new();
    let mut completed_ids: BTreeSet<String> = BTreeSet::new();
    let mut agent_steps: usize = 0;
    let mut user_steps: usize = 0;

    let mut step_blocks: HashMap<String, Vec<Vec<&str>>> = HashMap::new();
    let mut active_step: Option<(String, Vec<&str>)> = None;
    let mut active_fence: Option<(u8, usize)> = None;

    for line in normalized.split('\n') {
        if let Some((fc, len)) = active_fence {
            if is_fence_close(line, fc, len) {
                active_fence = None;
            }
            if let Some((_, ref mut body)) = active_step {
                body.push(line);
            }
            continue;
        }

        if let Some((fc, len)) = parse_fence_open(line) {
            active_fence = Some((fc, len));
            if let Some((_, ref mut body)) = active_step {
                body.push(line);
            }
            continue;
        }

        // Heading handling at column 0 outside fences.
        if let Some(after_step) = line.strip_prefix("### STEP ") {
            if let Some((id, body)) = active_step.take() {
                step_blocks.entry(id).or_default().push(body);
            }
            section = TableSection::Other;
            if let Some((raw_id, _)) = after_step.split_once(':') {
                let id = raw_id.trim();
                if is_step_id(id) {
                    active_step = Some((id.to_string(), Vec::new()));
                }
            }
            continue;
        }

        if line.starts_with("## ") || line.starts_with("### ") {
            if let Some((id, body)) = active_step.take() {
                step_blocks.entry(id).or_default().push(body);
            }
            let heading_text = line.trim_start_matches('#').trim();
            section = if heading_text.eq_ignore_ascii_case("Up Next") {
                TableSection::UpNext
            } else if heading_text.eq_ignore_ascii_case("Completed") {
                TableSection::Completed
            } else {
                TableSection::Other
            };
            continue;
        }

        if let Some((_, ref mut body)) = active_step {
            body.push(line);
            continue;
        }

        // Header field checks outside step blocks and fences.
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("**Phase goal (Phase ")
            && let Some((id_part, _)) = rest.split_once("):**")
        {
            let candidate = id_part.trim();
            if is_valid_phase_id(candidate) {
                phase_id = Some(candidate.to_string());
            } else {
                push_diag(
                    &mut diagnostics,
                    None,
                    "header.phase_goal_invalid",
                    format!("invalid Phase ID in Phase goal header: '{candidate}'"),
                );
            }
        } else if let Some(rest) = trimmed.strip_prefix("**Base gate:**") {
            let val = extract_header_value(rest);
            if val.is_empty() || val.starts_with('<') {
                push_diag(
                    &mut diagnostics,
                    None,
                    "header.base_gate_placeholder",
                    "Base gate header must be non-empty and not a placeholder",
                );
            } else {
                base_gate = Some(val.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("**Forbidden paths:**") {
            let val = extract_header_value(rest);
            if val.eq_ignore_ascii_case("none") || val.starts_with('<') {
                forbidden_paths.clear();
            } else {
                forbidden_paths = val
                    .split(':')
                    .map(strip_wrapping_backticks)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
        }

        match section {
            TableSection::UpNext => {
                if let Some(cells) = split_table_cells(line)
                    && cells.len() >= 2
                {
                    let row_num = cells[0];
                    if !row_num.is_empty() && row_num.bytes().all(|b| b.is_ascii_digit()) {
                        let step_cell = cells[1].trim();
                        if let Some(inner) = step_cell
                            .strip_prefix("**STEP ")
                            .and_then(|s| s.strip_suffix("**"))
                        {
                            let id = inner.trim();
                            if is_step_id(id) {
                                agent_steps += 1;
                                if !seen_agent_ids.insert(id.to_string()) {
                                    push_diag(
                                        &mut diagnostics,
                                        Some(id),
                                        "up_next.duplicate_step_id",
                                        format!("duplicate STEP ID '{id}' in Up Next"),
                                    );
                                } else {
                                    up_next_steps.push(id.to_string());
                                }
                            } else {
                                push_diag(
                                    &mut diagnostics,
                                    None,
                                    "up_next.invalid_step_cell",
                                    format!("invalid STEP ID in Up Next cell: '{step_cell}'"),
                                );
                            }
                        } else if let Some(inner) = step_cell
                            .strip_prefix("**[USER] ")
                            .and_then(|s| s.strip_suffix("**"))
                        {
                            let id = inner.trim();
                            if is_valid_user_id(id) {
                                user_steps += 1;
                                if !seen_user_ids.insert(id.to_string()) {
                                    push_diag(
                                        &mut diagnostics,
                                        Some(id),
                                        "up_next.duplicate_user_id",
                                        format!("duplicate [USER] ID '{id}' in Up Next"),
                                    );
                                }
                            } else {
                                push_diag(
                                    &mut diagnostics,
                                    None,
                                    "up_next.invalid_step_cell",
                                    format!("invalid [USER] ID in Up Next cell: '{step_cell}'"),
                                );
                            }
                        } else {
                            push_diag(
                                &mut diagnostics,
                                None,
                                "up_next.invalid_step_cell",
                                format!("invalid Up Next step cell: '{step_cell}'"),
                            );
                        }
                    }
                }
            }
            TableSection::Completed => {
                if let Some(id) = parse_completed_step_id(line) {
                    completed_ids.insert(id);
                }
            }
            TableSection::Other => {}
        }
    }

    if let Some((id, body)) = active_step.take() {
        step_blocks.entry(id).or_default().push(body);
    }

    if phase_id.is_none()
        && !diagnostics
            .iter()
            .any(|d| d.code == "header.phase_goal_invalid")
    {
        push_diag(
            &mut diagnostics,
            None,
            "header.phase_goal_missing",
            "missing required header '**Phase goal (Phase <ID>):**'",
        );
    }

    if base_gate.is_none()
        && !diagnostics
            .iter()
            .any(|d| d.code == "header.base_gate_placeholder")
    {
        push_diag(
            &mut diagnostics,
            None,
            "header.base_gate_missing",
            "missing required header '**Base gate:**'",
        );
    }

    if agent_steps + user_steps == 0 {
        push_diag(
            &mut diagnostics,
            None,
            "up_next.empty",
            "Up Next table must contain at least one STEP or [USER] row",
        );
    }

    let mut drops: Vec<StepDrops> = Vec::new();
    let mut created_paths: BTreeSet<String> = BTreeSet::new();
    for step_id in &up_next_steps {
        if completed_ids.contains(step_id) {
            push_diag(
                &mut diagnostics,
                Some(step_id),
                "up_next.completed_collision",
                format!("STEP {step_id} appears in both Up Next and Completed"),
            );
        }

        match step_blocks.get(step_id) {
            None => {
                push_diag(
                    &mut diagnostics,
                    Some(step_id),
                    "step.missing_heading",
                    format!("missing '### STEP {step_id}:' heading for Up Next step"),
                );
            }
            Some(bodies) => {
                if bodies.len() > 1 {
                    push_diag(
                        &mut diagnostics,
                        Some(step_id),
                        "step.duplicate_heading",
                        format!(
                            "duplicate '### STEP {step_id}:' headings ({})",
                            bodies.len()
                        ),
                    );
                }
                if let Some(first_body) = bodies.first() {
                    let step_drops = validate_step_block(
                        step_id,
                        first_body,
                        repo_root,
                        base_gate.as_deref(),
                        &forbidden_paths,
                        &mut created_paths,
                        &mut diagnostics,
                    );
                    drops.push(step_drops);
                }
            }
        }
    }

    Ok(LintReport {
        phase_id,
        base_gate,
        agent_steps,
        user_steps,
        drops,
        diagnostics,
    })
}

pub fn classify_model_tier(model: &str) -> ModelTier {
    let lower = model.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return ModelTier::Unknown;
    }
    if lower.contains("carbon-high") || lower.contains("carbon_high") {
        ModelTier::CarbonHigh
    } else if lower.contains("carbon-medium")
        || lower.contains("carbon_medium")
        || lower.contains("carbon")
    {
        ModelTier::CarbonMedium
    } else if lower.contains("neon-high") || lower.contains("neon_high") {
        ModelTier::NeonHigh
    } else if lower.contains("neon-medium") || lower.contains("neon_medium") {
        ModelTier::NeonMedium
    } else if lower.contains("hydrogen") {
        ModelTier::Hydrogen
    } else if lower.contains("flash-lite")
        || lower.contains("flash_lite")
        || lower.contains("flash")
        || lower.contains("mini")
        || lower.contains("nano")
        || lower.contains("haiku")
    {
        ModelTier::Weak
    } else {
        ModelTier::Unknown
    }
}

pub fn extract_agent_model(agent: &AgentConfig) -> Option<String> {
    match &agent.backend {
        AgentBackend::CloudApi { model, .. } | AgentBackend::LocalModel { model, .. } => {
            let trimmed = model.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        AgentBackend::AgentCli { command, .. } => {
            let mut idx = 0;
            while idx < command.len() {
                let arg = command[idx].as_str();
                if arg == "--model" || arg == "-m" {
                    if let Some(val) = command.get(idx + 1) {
                        let trimmed = val.trim();
                        if !trimmed.is_empty() {
                            return Some(trimmed.to_string());
                        }
                    }
                    idx += 2;
                    continue;
                }
                if let Some(val) = arg.strip_prefix("--model=") {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
                idx += 1;
            }
            None
        }
    }
}

fn min_tier_for_role(role: LifecycleRole) -> ModelTier {
    match role {
        LifecycleRole::ProjectPlan
        | LifecycleRole::PhasePlan
        | LifecycleRole::PhaseReview
        | LifecycleRole::PhaseIssue => ModelTier::NeonHigh,
        LifecycleRole::StepExecute => ModelTier::NeonMedium,
        LifecycleRole::Orchestrator => ModelTier::Hydrogen,
    }
}

pub fn validate_role_tier(
    role: LifecycleRole,
    model: &str,
    policy: RoleTierPolicy,
) -> RoleTierCheck {
    let tier = classify_model_tier(model);
    let required = min_tier_for_role(role);

    if tier >= required {
        RoleTierCheck {
            role,
            model: model.to_string(),
            tier,
            allowed: true,
            overridden: false,
            reason: format!(
                "model '{model}' ({tier:?}) meets minimum tier {required:?} for {role:?}"
            ),
        }
    } else if policy.allow_weak_override {
        RoleTierCheck {
            role,
            model: model.to_string(),
            tier,
            allowed: true,
            overridden: true,
            reason: format!(
                "model '{model}' ({tier:?}) is below minimum tier {required:?} for {role:?}, permitted by allow_weak_override"
            ),
        }
    } else {
        RoleTierCheck {
            role,
            model: model.to_string(),
            tier,
            allowed: false,
            overridden: false,
            reason: format!(
                "model '{model}' ({tier:?}) is below minimum tier {required:?} for {role:?}"
            ),
        }
    }
}

pub fn validate_agent_role_tier(
    role: LifecycleRole,
    agent: &AgentConfig,
    policy: RoleTierPolicy,
) -> Result<RoleTierCheck> {
    let model = extract_agent_model(agent).unwrap_or_default();
    let check = validate_role_tier(role, &model, policy);
    if check.allowed {
        Ok(check)
    } else {
        Err(Error::Validation {
            field: "lifecycle.role_tier".into(),
            message: check.reason,
        })
    }
}

pub fn run_rktb_audit(repo_root: &Path, runner: &dyn CommandRunner) -> Result<RktbAuditReport> {
    if !repo_root.join(".rocket").is_dir() {
        return Ok(RktbAuditReport {
            skipped: true,
            passed: true,
            exit_code: 0,
            has_errors: false,
            has_hierarchy_drift: false,
            output: String::new(),
        });
    }

    let args = vec![
        "--path".to_string(),
        repo_root.to_string_lossy().into_owned(),
        "audit".to_string(),
        "--strict".to_string(),
    ];
    let out = runner.run("rktb", &args, repo_root)?;
    let combined = match (out.stdout.is_empty(), out.stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => out.stdout,
        (true, false) => out.stderr,
        (false, false) => format!("{}\n{}", out.stdout, out.stderr),
    };
    let has_errors = combined.contains("[ERROR]") || out.status_code != 0;
    let has_hierarchy_drift = combined.contains("HierarchyDrift");
    let passed = !has_errors && !has_hierarchy_drift;

    Ok(RktbAuditReport {
        skipped: false,
        passed,
        exit_code: out.status_code,
        has_errors,
        has_hierarchy_drift,
        output: combined,
    })
}

fn now_rfc3339() -> String {
    jiff::Timestamp::now().to_string()
}

fn format_command(program: &str, args: &[String]) -> String {
    if args.is_empty() {
        program.to_string()
    } else {
        format!("{program} {}", args.join(" "))
    }
}

fn command_error_detail(out: &CommandOutput) -> String {
    let stderr = out.stderr.trim();
    let stdout = out.stdout.trim();
    match (stderr.is_empty(), stdout.is_empty()) {
        (false, _) => stderr.to_string(),
        (true, false) => stdout.to_string(),
        (true, true) => "no output".to_string(),
    }
}

pub fn default_review_path(repo_root: &Path, phase_id: &str) -> PathBuf {
    let trimmed = phase_id.trim();
    let slug = if !trimmed.is_empty()
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains("..")
        && trimmed != "."
    {
        trimmed
    } else {
        "current"
    };
    repo_root
        .join(".phased/reviews")
        .join(format!("phase-{slug}.md"))
}

fn resolve_lifecycle_state_path(orrery_dir: &Path, create_dir: bool) -> Result<Option<PathBuf>> {
    match fs::symlink_metadata(orrery_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() && fs::canonicalize(orrery_dir).is_err() {
                return Err(Error::PathTraversal {
                    path: orrery_dir.to_path_buf(),
                });
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            if !create_dir {
                return Ok(None);
            }
            fs::create_dir_all(orrery_dir).map_err(|source| Error::Io {
                path: orrery_dir.to_path_buf(),
                source,
            })?;
        }
        Err(source) => {
            return Err(Error::Io {
                path: orrery_dir.to_path_buf(),
                source,
            });
        }
    }

    let canonical_dir = fs::canonicalize(orrery_dir).map_err(|source| Error::Io {
        path: orrery_dir.to_path_buf(),
        source,
    })?;
    let target = canonical_dir.join(LIFECYCLE_STATE_FILE);

    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            let canonical_target = match fs::canonicalize(&target) {
                Ok(c) => c,
                Err(source) => {
                    if meta.file_type().is_symlink() {
                        return Err(Error::PathTraversal { path: target });
                    }
                    return Err(Error::Io {
                        path: target,
                        source,
                    });
                }
            };
            if !canonical_target.starts_with(&canonical_dir) {
                return Err(Error::PathTraversal { path: target });
            }
            Ok(Some(canonical_target))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            if create_dir {
                Ok(Some(target))
            } else {
                Ok(None)
            }
        }
        Err(source) => Err(Error::Io {
            path: target,
            source,
        }),
    }
}

pub fn load_lifecycle_state(orrery_dir: &Path) -> Result<LifecycleState> {
    let Some(path) = resolve_lifecycle_state_path(orrery_dir, false)? else {
        return Ok(LifecycleState::default());
    };
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(LifecycleState::default()),
        Err(source) => return Err(Error::Io { path, source }),
    };
    toml::from_str(&raw).map_err(|source| Error::TomlDe { path, source })
}

pub fn save_lifecycle_state(orrery_dir: &Path, state: &LifecycleState) -> Result<()> {
    let path =
        resolve_lifecycle_state_path(orrery_dir, true)?.ok_or_else(|| Error::Validation {
            field: "lifecycle.state_path".into(),
            message: "unable to resolve lifecycle state path".into(),
        })?;
    let serialized = toml::to_string_pretty(state)?;
    atomic_write(&path, serialized.as_bytes())
}

pub fn exit_code_for_outcome(outcome: &RunOutcome) -> u8 {
    match outcome {
        RunOutcome::Completed { .. } | RunOutcome::NoPendingSteps => 0,
        RunOutcome::AwaitingOperator { .. } => 3,
        RunOutcome::Deferred { .. } => 4,
        RunOutcome::DeferLimitReached { .. } => 5,
        RunOutcome::Interrupted => 130,
    }
}

pub fn route_run_outcome(outcome: &RunOutcome) -> LifecycleRoute {
    match outcome {
        RunOutcome::Completed { .. } | RunOutcome::NoPendingSteps => {
            LifecycleRoute::ProceedToReview
        }
        RunOutcome::AwaitingOperator {
            step_number,
            reason,
        } => LifecycleRoute::OperatorDecision {
            step_number: *step_number,
            reason: reason.clone(),
        },
        RunOutcome::Deferred {
            step_number,
            reason,
        } => LifecycleRoute::PhaseIssue {
            exit_code: 4,
            recommended_model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
            reason: format!("step {step_number} deferred: {reason}"),
        },
        RunOutcome::DeferLimitReached { deferred, limit } => LifecycleRoute::PhaseIssue {
            exit_code: 5,
            recommended_model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
            reason: format!("{deferred} steps deferred (limit {limit})"),
        },
        RunOutcome::Interrupted => LifecycleRoute::Interrupted,
    }
}

pub fn record_phase_issue_route(
    orrery_dir: &Path,
    outcome: &RunOutcome,
) -> Result<(LifecycleRoute, LifecycleState)> {
    let route = route_run_outcome(outcome);
    let mut state = load_lifecycle_state(orrery_dir)?;
    if let LifecycleRoute::PhaseIssue { ref reason, .. } = route {
        state.stage = LifecycleStage::NeedsPhaseIssue;
        state.last_issue_reason = Some(reason.clone());
        state.updated_at = now_rfc3339();
        save_lifecycle_state(orrery_dir, &state)?;
    }
    Ok((route, state))
}

pub fn resume_phase_issue(
    orrery_dir: &Path,
    model: &str,
    policy: RoleTierPolicy,
) -> Result<LifecycleState> {
    let check = validate_role_tier(LifecycleRole::PhaseIssue, model, policy);
    if !check.allowed {
        return Err(Error::Validation {
            field: "lifecycle.role_tier".into(),
            message: check.reason,
        });
    }

    let mut state = load_lifecycle_state(orrery_dir)?;
    if state.stage != LifecycleStage::NeedsPhaseIssue {
        return Err(Error::Validation {
            field: "lifecycle.stage".into(),
            message: format!(
                "cannot resume phase-issue in stage {:?}; expected NeedsPhaseIssue",
                state.stage
            ),
        });
    }

    state.stage = LifecycleStage::Staged;
    state.last_issue_reason = None;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;
    Ok(state)
}

fn validate_lint_and_audit(lint: &LintReport, audit: &RktbAuditReport) -> Result<()> {
    if !lint.is_ok() {
        let summary = lint
            .diagnostics
            .iter()
            .take(5)
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(Error::Validation {
            field: "lifecycle.lint".into(),
            message: format!(
                "plan contract lint failed with {} diagnostic(s): {summary}",
                lint.diagnostics.len()
            ),
        });
    }
    if !audit.passed {
        return Err(Error::Validation {
            field: "lifecycle.rktb_audit".into(),
            message: format!(
                "rktb audit failed (exit {}, errors={}, hierarchy_drift={})",
                audit.exit_code, audit.has_errors, audit.has_hierarchy_drift
            ),
        });
    }
    Ok(())
}

fn relativize_plan_path(repo_root: &Path, plan_path: &Path) -> Result<String> {
    let canonical_root = fs::canonicalize(repo_root).map_err(|source| Error::Io {
        path: repo_root.to_path_buf(),
        source,
    })?;

    let rel_path: PathBuf = if plan_path.is_relative() {
        crate::config::validate_safe_relative_path(plan_path, "lifecycle.plan_path")?;
        let joined = repo_root.join(plan_path);
        let canonical_plan = fs::canonicalize(&joined).map_err(|source| Error::Io {
            path: joined,
            source,
        })?;
        if !canonical_plan.starts_with(&canonical_root) {
            return Err(Error::PathTraversal {
                path: plan_path.to_path_buf(),
            });
        }
        plan_path.to_path_buf()
    } else {
        let canonical_plan = fs::canonicalize(plan_path).map_err(|source| Error::Io {
            path: plan_path.to_path_buf(),
            source,
        })?;
        if !canonical_plan.starts_with(&canonical_root) {
            return Err(Error::PathTraversal {
                path: plan_path.to_path_buf(),
            });
        }
        let stripped = canonical_plan
            .strip_prefix(&canonical_root)
            .or_else(|_| plan_path.strip_prefix(repo_root))
            .map_err(|_| Error::PathTraversal {
                path: plan_path.to_path_buf(),
            })?;
        crate::config::validate_safe_relative_path(stripped, "lifecycle.plan_path")?;
        stripped.to_path_buf()
    };

    let parts: Vec<String> = rel_path
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        return Err(Error::Validation {
            field: "lifecycle.plan_path".into(),
            message: "lifecycle.plan_path must name a file inside the project".into(),
        });
    }
    Ok(parts.join("/"))
}

pub fn prepare_gate1(
    repo_root: &Path,
    orrery_dir: &Path,
    plan_path: &Path,
    runner: &dyn CommandRunner,
) -> Result<(LintReport, RktbAuditReport, LifecycleState)> {
    let resolved_plan = if plan_path.is_relative() {
        repo_root.join(plan_path)
    } else {
        plan_path.to_path_buf()
    };
    let plan_bytes = fs::read(&resolved_plan).map_err(|source| Error::Io {
        path: resolved_plan.clone(),
        source,
    })?;
    let plan_sha256 = sha256_hex(&plan_bytes);

    let lint = lint_plan_contract(repo_root, &resolved_plan)?;
    let audit = run_rktb_audit(repo_root, runner)?;
    validate_lint_and_audit(&lint, &audit)?;

    let mut state = load_lifecycle_state(orrery_dir)?;
    state.phase_id = lint.phase_id.clone().unwrap_or_default();
    state.drops = lint.drops.clone();
    state.stage = LifecycleStage::Gate1AwaitingApproval;
    state.gate1_approved = false;
    state.gate1_plan_sha256 = Some(plan_sha256);
    state.gate1_rejection = None;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;
    Ok((lint, audit, state))
}

pub fn approve_gate1(orrery_dir: &Path) -> Result<LifecycleState> {
    let mut state = load_lifecycle_state(orrery_dir)?;
    if state.stage != LifecycleStage::Gate1AwaitingApproval {
        return Err(Error::Validation {
            field: "lifecycle.stage".into(),
            message: format!(
                "cannot approve Gate 1 in stage {:?}; expected Gate1AwaitingApproval",
                state.stage
            ),
        });
    }
    state.gate1_approved = true;
    state.gate1_rejection = None;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;
    Ok(state)
}

pub fn reject_gate1(orrery_dir: &Path, reason: &str) -> Result<LifecycleState> {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err(Error::Validation {
            field: "lifecycle.gate1_rejection".into(),
            message: "Gate 1 rejection reason must not be empty".into(),
        });
    }
    let mut state = load_lifecycle_state(orrery_dir)?;
    state.gate1_approved = false;
    state.gate1_plan_sha256 = None;
    state.gate1_rejection = Some(trimmed.to_string());
    state.stage = LifecycleStage::PlanDrafted;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;
    Ok(state)
}

pub fn stage_phase(
    repo_root: &Path,
    orrery_dir: &Path,
    plan_path: &Path,
    step_marker: &str,
    runner: &dyn CommandRunner,
) -> Result<StageReport> {
    let mut state = load_lifecycle_state(orrery_dir)?;
    if state.stage != LifecycleStage::Gate1AwaitingApproval {
        return Err(Error::Validation {
            field: "lifecycle.stage".into(),
            message: format!(
                "cannot stage phase in stage {:?}; expected Gate1AwaitingApproval",
                state.stage
            ),
        });
    }
    if !state.gate1_approved {
        return Err(Error::Validation {
            field: "lifecycle.gate1_approved".into(),
            message: "Gate 1 approval is required before staging a phase".into(),
        });
    }

    let resolved_plan = if plan_path.is_relative() {
        repo_root.join(plan_path)
    } else {
        plan_path.to_path_buf()
    };
    let plan_bytes = fs::read(&resolved_plan).map_err(|source| Error::Io {
        path: resolved_plan.clone(),
        source,
    })?;
    let current_sha = sha256_hex(&plan_bytes);
    if state.gate1_plan_sha256.as_deref() != Some(current_sha.as_str()) {
        return Err(Error::Validation {
            field: "lifecycle.gate1_plan_sha256".into(),
            message: "plan file changed or is unbound since Gate 1 approval; re-run gate1-prepare and gate1-approve".into(),
        });
    }

    let lint = lint_plan_contract(repo_root, &resolved_plan)?;
    let audit = run_rktb_audit(repo_root, runner)?;
    validate_lint_and_audit(&lint, &audit)?;

    let rel_plan_str = relativize_plan_path(repo_root, plan_path)?;
    let max_deferred_steps = lint.max_deferred_limit();
    let repo_root_str = repo_root.to_string_lossy().into_owned();

    let staging_commands: [(&str, Vec<String>); 4] = [
        (
            "neb",
            vec![
                "--root".to_string(),
                repo_root_str,
                "plan".to_string(),
                "import".to_string(),
                rel_plan_str.clone(),
                "--write".to_string(),
            ],
        ),
        (
            "scripts/phased-step.sh",
            vec![
                "new-phase".to_string(),
                "--plan".to_string(),
                rel_plan_str.clone(),
            ],
        ),
        (
            "orrery",
            vec![
                "ingest".to_string(),
                rel_plan_str,
                "--marker".to_string(),
                step_marker.to_string(),
            ],
        ),
        (
            "orrery",
            vec![
                "config".to_string(),
                "set".to_string(),
                "limits.max_deferred_steps".to_string(),
                max_deferred_steps.to_string(),
            ],
        ),
    ];

    let mut commands_run = Vec::with_capacity(staging_commands.len());
    for (program, args) in &staging_commands {
        let cmd_str = format_command(program, args);
        let out = runner.run(program, args, repo_root)?;
        if out.status_code != 0 {
            return Err(Error::Engine {
                step_number: 0,
                message: format!(
                    "staging command `{cmd_str}` failed with exit code {}: {}",
                    out.status_code,
                    command_error_detail(&out)
                ),
            });
        }
        commands_run.push(cmd_str);
    }

    let phase_id = lint.phase_id.unwrap_or_else(|| state.phase_id.clone());
    state.phase_id = phase_id.clone();
    state.stage = LifecycleStage::Staged;
    state.gate1_approved = false;
    state.gate1_plan_sha256 = None;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;

    Ok(StageReport {
        phase_id,
        commands_run,
        max_deferred_steps,
    })
}

pub fn compute_blind_seal(review_markdown: &str) -> Result<String> {
    let bytes = review_markdown.as_bytes();
    let mut offset = 0usize;
    let mut marker_offsets = Vec::new();

    while offset <= bytes.len() {
        let line_end = bytes[offset..]
            .iter()
            .position(|&b| b == b'\n')
            .map(|rel| offset + rel)
            .unwrap_or(bytes.len());
        let line = &review_markdown[offset..line_end];
        if line.trim() == BLIND_SEAL_MARKER {
            marker_offsets.push(offset);
        }
        if line_end == bytes.len() {
            break;
        }
        offset = line_end + 1;
    }

    match marker_offsets.as_slice() {
        [] => Err(Error::Validation {
            field: "lifecycle.blind_seal".into(),
            message: format!("review markdown is missing required marker '{BLIND_SEAL_MARKER}'"),
        }),
        [pos] => Ok(sha256_hex(&bytes[..*pos])),
        many => Err(Error::Validation {
            field: "lifecycle.blind_seal".into(),
            message: format!(
                "review markdown contains {} occurrences of '{BLIND_SEAL_MARKER}'; expected exactly 1",
                many.len()
            ),
        }),
    }
}

fn collect_tracker_files(
    dir: &Path,
    rel_prefix: &str,
    canonical_tracker: &Path,
    visited_dirs: &mut BTreeSet<PathBuf>,
    out_files: &mut Vec<(String, PathBuf)>,
) -> Result<()> {
    let entries = fs::read_dir(dir).map_err(|source| Error::Io {
        path: dir.to_path_buf(),
        source,
    })?;

    for entry_res in entries {
        let entry = entry_res.map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        let rel_path = if rel_prefix.is_empty() {
            name_str.into_owned()
        } else {
            format!("{rel_prefix}/{name_str}")
        };

        if rel_path == ".lock" {
            continue;
        }

        let entry_path = entry.path();
        let meta = fs::symlink_metadata(&entry_path).map_err(|source| Error::Io {
            path: entry_path.clone(),
            source,
        })?;

        let resolved_path = if meta.file_type().is_symlink() {
            let canonical = fs::canonicalize(&entry_path).map_err(|_| Error::PathTraversal {
                path: entry_path.clone(),
            })?;
            if !canonical.starts_with(canonical_tracker) {
                return Err(Error::PathTraversal { path: entry_path });
            }
            canonical
        } else {
            entry_path.clone()
        };

        let target_meta = fs::metadata(&resolved_path).map_err(|source| Error::Io {
            path: resolved_path.clone(),
            source,
        })?;

        if target_meta.is_dir() {
            let canonical_dir = fs::canonicalize(&resolved_path).map_err(|source| Error::Io {
                path: resolved_path.clone(),
                source,
            })?;
            if !canonical_dir.starts_with(canonical_tracker) {
                return Err(Error::PathTraversal { path: entry_path });
            }
            if visited_dirs.insert(canonical_dir) {
                collect_tracker_files(
                    &resolved_path,
                    &rel_path,
                    canonical_tracker,
                    visited_dirs,
                    out_files,
                )?;
            }
        } else if target_meta.is_file() {
            out_files.push((rel_path, resolved_path));
        }
    }

    Ok(())
}

pub fn snapshot_tracker_tree(repo_root: &Path) -> Result<String> {
    let tracker_dir = repo_root.join(".tracker");
    match fs::symlink_metadata(&tracker_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                let canonical_tracker =
                    fs::canonicalize(&tracker_dir).map_err(|_| Error::PathTraversal {
                        path: tracker_dir.clone(),
                    })?;
                if let Ok(canonical_root) = fs::canonicalize(repo_root)
                    && !canonical_tracker.starts_with(&canonical_root)
                {
                    return Err(Error::PathTraversal { path: tracker_dir });
                }
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(sha256_hex(b""));
        }
        Err(source) => {
            return Err(Error::Io {
                path: tracker_dir,
                source,
            });
        }
    }

    if !tracker_dir.is_dir() {
        return Ok(sha256_hex(b""));
    }

    let canonical_tracker = fs::canonicalize(&tracker_dir).map_err(|source| Error::Io {
        path: tracker_dir.clone(),
        source,
    })?;

    let mut visited_dirs = BTreeSet::new();
    visited_dirs.insert(canonical_tracker.clone());
    let mut files = Vec::new();
    collect_tracker_files(
        &canonical_tracker,
        "",
        &canonical_tracker,
        &mut visited_dirs,
        &mut files,
    )?;
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    for (rel_path, full_path) in files {
        let bytes = fs::read(&full_path).map_err(|source| Error::Io {
            path: full_path,
            source,
        })?;
        hasher.update(rel_path.as_bytes());
        hasher.update(b"\0");
        hasher.update(bytes.len().to_string().as_bytes());
        hasher.update(b"\0");
        hasher.update(&bytes);
        hasher.update(b"\n");
    }

    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn parse_disposition_token(raw: &str) -> Option<FindingDisposition> {
    let trimmed = raw.trim();
    let candidate = if let Some(after_tick) = trimmed.strip_prefix('`') {
        after_tick
            .split_once('`')
            .map(|(inside, _)| inside.trim())
            .unwrap_or(trimmed)
    } else {
        trimmed
    };

    if candidate.starts_with('[') {
        let close_idx = candidate.find(']')?;
        let token = candidate[..=close_idx].to_ascii_lowercase();
        return match token.as_str() {
            "[next-phase]" | "[next_phase]" => Some(FindingDisposition::NextPhase),
            "[backlog]" => Some(FindingDisposition::Backlog),
            "[drop]" => Some(FindingDisposition::Drop),
            _ => None,
        };
    }

    let before_em_dash = candidate.split('—').next().unwrap_or(candidate);
    let before_hyphen = before_em_dash.split(" - ").next().unwrap_or(before_em_dash);
    let leading = before_hyphen.split_ascii_whitespace().next().unwrap_or("");
    let token = strip_wrapping_backticks(leading).to_ascii_lowercase();
    match token.as_str() {
        "next-phase" | "next_phase" => Some(FindingDisposition::NextPhase),
        "backlog" => Some(FindingDisposition::Backlog),
        "drop" => Some(FindingDisposition::Drop),
        _ => None,
    }
}

fn parse_card_heading(line: &str) -> Option<(String, String)> {
    let rest = line.trim().strip_prefix("### Card ")?;
    let (num_part, title_part) = rest
        .split_once(" — ")
        .or_else(|| rest.split_once(" - "))
        .or_else(|| rest.split_once('—'))?;
    let digits = num_part.trim();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let title = title_part.trim();
    if title.is_empty() {
        return None;
    }
    Some((format!("card-{digits}"), title.to_string()))
}

pub fn parse_finding_triage_cards(review_markdown: &str) -> Vec<TriageFinding> {
    let normalized = review_markdown.replace("\r\n", "\n");
    let mut in_triage_section = false;
    let mut findings: Vec<TriageFinding> = Vec::new();
    let mut current: Option<TriageFinding> = None;
    let mut active_fence: Option<(u8, usize)> = None;

    for line in normalized.split('\n') {
        if let Some((fc, len)) = active_fence {
            if is_fence_close(line, fc, len) {
                active_fence = None;
            }
            continue;
        }
        if let Some((fc, len)) = parse_fence_open(line) {
            active_fence = Some((fc, len));
            continue;
        }

        let trimmed = line.trim();
        if trimmed.starts_with("## ") && !trimmed.starts_with("### ") {
            if let Some(card) = current.take() {
                findings.push(card);
            }
            let heading = trimmed.trim_start_matches('#').trim();
            in_triage_section = heading.eq_ignore_ascii_case("Finding Triage Cards");
            continue;
        }

        if !in_triage_section {
            continue;
        }

        if let Some((card_id, title)) = parse_card_heading(trimmed) {
            if let Some(card) = current.take() {
                findings.push(card);
            }
            current = Some(TriageFinding {
                card_id,
                title,
                class: String::new(),
                location: String::new(),
                recommended: FindingDisposition::Backlog,
                decision: None,
            });
            continue;
        }

        if let Some(ref mut card) = current {
            let bullet = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
                .unwrap_or(trimmed)
                .trim();
            if let Some(rest) = bullet.strip_prefix("**Class:**") {
                card.class = strip_wrapping_backticks(rest).to_string();
            } else if let Some(rest) = bullet.strip_prefix("**Location:**") {
                card.location = strip_wrapping_backticks(rest).to_string();
            } else if let Some(rest) = bullet
                .strip_prefix("**Recommended disposition:**")
                .or_else(|| bullet.strip_prefix("**Recommended Disposition:**"))
                && let Some(disp) = parse_disposition_token(rest)
            {
                card.recommended = disp;
            }
        }
    }

    if let Some(card) = current.take() {
        findings.push(card);
    }

    findings
}

pub fn execute_review_blind(
    repo_root: &Path,
    orrery_dir: &Path,
    review_path: &Path,
    reviewer_model: &str,
    policy: RoleTierPolicy,
    review_cmd: (&str, &[String]),
    runner: &dyn CommandRunner,
) -> Result<BlindSealRecord> {
    let check = validate_role_tier(LifecycleRole::PhaseReview, reviewer_model, policy);
    if !check.allowed {
        return Err(Error::Validation {
            field: "lifecycle.role_tier".into(),
            message: check.reason,
        });
    }

    let tracker_before = snapshot_tracker_tree(repo_root)?;
    let mut state = load_lifecycle_state(orrery_dir)?;
    let prior_stage = state.stage;
    state.stage = LifecycleStage::ReviewBlindRunning;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;

    let record = match (|| -> Result<BlindSealRecord> {
        let out = runner.run(review_cmd.0, review_cmd.1, repo_root)?;
        if out.status_code != 0 {
            return Err(Error::Engine {
                step_number: 0,
                message: format!(
                    "blind review command `{}` failed with exit code {}: {}",
                    format_command(review_cmd.0, review_cmd.1),
                    out.status_code,
                    command_error_detail(&out)
                ),
            });
        }

        let tracker_after = snapshot_tracker_tree(repo_root)?;
        if tracker_after != tracker_before {
            return Err(Error::Security {
                message: "pre-Gate-2 .tracker/ mutation detected during ReviewBlind".into(),
            });
        }

        let raw = fs::read_to_string(review_path).map_err(|source| Error::Io {
            path: review_path.to_path_buf(),
            source,
        })?;
        let seal_sha256 = compute_blind_seal(&raw)?;

        Ok(BlindSealRecord {
            review_path: review_path.to_path_buf(),
            seal_sha256,
            tracker_sha256: tracker_before,
            sealed_at: now_rfc3339(),
            verified: true,
        })
    })() {
        Ok(record) => record,
        Err(err) => {
            state.stage = prior_stage;
            state.updated_at = now_rfc3339();
            let _ = save_lifecycle_state(orrery_dir, &state);
            return Err(err);
        }
    };

    state.blind_seal = Some(record.clone());
    state.stage = LifecycleStage::ReviewBlindSealed;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;

    Ok(record)
}

pub fn execute_review_contract(
    repo_root: &Path,
    orrery_dir: &Path,
    reviewer_model: &str,
    policy: RoleTierPolicy,
    contract_cmd: (&str, &[String]),
    runner: &dyn CommandRunner,
) -> Result<LifecycleState> {
    let mut state = load_lifecycle_state(orrery_dir)?;
    let Some(seal) = state.blind_seal.clone() else {
        return Err(Error::Validation {
            field: "lifecycle.blind_seal".into(),
            message: "ReviewContract requires an existing blind seal from ReviewBlind".into(),
        });
    };
    if state.stage != LifecycleStage::ReviewBlindSealed {
        return Err(Error::Validation {
            field: "lifecycle.stage".into(),
            message: format!(
                "ReviewContract requires ReviewBlindSealed stage, found {:?}",
                state.stage
            ),
        });
    }

    let check = validate_role_tier(LifecycleRole::PhaseReview, reviewer_model, policy);
    if !check.allowed {
        return Err(Error::Validation {
            field: "lifecycle.role_tier".into(),
            message: check.reason,
        });
    }

    let before_md = fs::read_to_string(&seal.review_path).map_err(|source| Error::Io {
        path: seal.review_path.clone(),
        source,
    })?;
    let before_seal = compute_blind_seal(&before_md)?;
    if before_seal != seal.seal_sha256 {
        if let Some(ref mut s) = state.blind_seal {
            s.verified = false;
        }
        state.updated_at = now_rfc3339();
        save_lifecycle_state(orrery_dir, &state)?;
        return Err(Error::Security {
            message: "blind seal SHA-256 mismatch before ReviewContract".into(),
        });
    }

    let tracker_before = snapshot_tracker_tree(repo_root)?;
    if tracker_before != seal.tracker_sha256 {
        if let Some(ref mut s) = state.blind_seal {
            s.verified = false;
        }
        state.updated_at = now_rfc3339();
        save_lifecycle_state(orrery_dir, &state)?;
        return Err(Error::Security {
            message: "pre-Gate-2 .tracker/ mutation detected before ReviewContract".into(),
        });
    }

    state.stage = LifecycleStage::ReviewContractRunning;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;

    let after_md = match (|| -> Result<String> {
        let out = runner.run(contract_cmd.0, contract_cmd.1, repo_root)?;
        if out.status_code != 0 {
            return Err(Error::Engine {
                step_number: 0,
                message: format!(
                    "contract review command `{}` failed with exit code {}: {}",
                    format_command(contract_cmd.0, contract_cmd.1),
                    out.status_code,
                    command_error_detail(&out)
                ),
            });
        }

        let after_md = fs::read_to_string(&seal.review_path).map_err(|source| Error::Io {
            path: seal.review_path.clone(),
            source,
        })?;
        let after_seal = compute_blind_seal(&after_md)?;
        if after_seal != seal.seal_sha256 {
            return Err(Error::Security {
                message: "blind seal SHA-256 mismatch after ReviewContract".into(),
            });
        }

        let tracker_after = snapshot_tracker_tree(repo_root)?;
        if tracker_after != seal.tracker_sha256 {
            return Err(Error::Security {
                message: "pre-Gate-2 .tracker/ mutation detected during ReviewContract".into(),
            });
        }

        Ok(after_md)
    })() {
        Ok(md) => md,
        Err(err) => {
            if matches!(err, Error::Security { .. }) {
                if let Some(ref mut s) = state.blind_seal {
                    s.verified = false;
                }
                state.stage = LifecycleStage::ReviewBlindSealed;
                state.updated_at = now_rfc3339();
                save_lifecycle_state(orrery_dir, &state)?;
            } else {
                state.stage = LifecycleStage::ReviewBlindSealed;
                state.updated_at = now_rfc3339();
                let _ = save_lifecycle_state(orrery_dir, &state);
            }
            return Err(err);
        }
    };

    state.triage_findings = parse_finding_triage_cards(&after_md);
    if let Some(ref mut s) = state.blind_seal {
        s.verified = true;
    }
    state.stage = LifecycleStage::Gate2AwaitingTriage;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;

    Ok(state)
}

fn parse_neb_created_id(stdout: &str, cmd_str: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(stdout).map_err(|err| Error::Engine {
        step_number: 0,
        message: format!("triage command `{cmd_str}` returned invalid JSON stdout: {err}"),
    })?;
    let id = value
        .get("id")
        .and_then(serde_json::Value::as_str)
        .or_else(|| {
            value
                .get("item")
                .and_then(|item| item.get("id"))
                .and_then(serde_json::Value::as_str)
        })
        .ok_or_else(|| Error::Engine {
            step_number: 0,
            message: format!("triage command `{cmd_str}` JSON stdout missing string `id` field"),
        })?;
    if id.is_empty() || id.chars().any(char::is_whitespace) || id.starts_with('-') {
        return Err(Error::Engine {
            step_number: 0,
            message: format!("triage command `{cmd_str}` returned invalid item id '{id}'"),
        });
    }
    Ok(id.to_string())
}

fn run_neb_triage_bug(
    runner: &dyn CommandRunner,
    repo_root: &Path,
    repo_root_str: &str,
    title: &str,
    backlog: bool,
    commands_run: &mut Vec<String>,
) -> Result<()> {
    let mut bug_args = vec![
        "--root".to_string(),
        repo_root_str.to_string(),
        "bug".to_string(),
    ];
    if backlog {
        bug_args.push("--phase".to_string());
        bug_args.push("backlog".to_string());
    }
    bug_args.push("--json".to_string());
    bug_args.push("--".to_string());
    bug_args.push(title.to_string());

    let bug_cmd_str = format_command("neb", &bug_args);
    let bug_out = runner.run("neb", &bug_args, repo_root)?;
    if bug_out.status_code != 0 {
        return Err(Error::Engine {
            step_number: 0,
            message: format!(
                "triage command `{bug_cmd_str}` failed with exit code {}: {}",
                bug_out.status_code,
                command_error_detail(&bug_out)
            ),
        });
    }
    let created_id = parse_neb_created_id(&bug_out.stdout, &bug_cmd_str)?;
    commands_run.push(bug_cmd_str);

    let status_args = vec![
        "--root".to_string(),
        repo_root_str.to_string(),
        "status".to_string(),
        created_id,
        "pending".to_string(),
    ];
    let status_cmd_str = format_command("neb", &status_args);
    let status_out = runner.run("neb", &status_args, repo_root)?;
    if status_out.status_code != 0 {
        return Err(Error::Engine {
            step_number: 0,
            message: format!(
                "triage command `{status_cmd_str}` failed with exit code {}: {}",
                status_out.status_code,
                command_error_detail(&status_out)
            ),
        });
    }
    commands_run.push(status_cmd_str);
    Ok(())
}

pub fn apply_gate2_triage(
    repo_root: &Path,
    orrery_dir: &Path,
    decisions: &[FindingDecision],
    runner: &dyn CommandRunner,
) -> Result<TriageApplyReport> {
    let mut state = load_lifecycle_state(orrery_dir)?;
    if state.stage != LifecycleStage::Gate2AwaitingTriage {
        return Err(Error::Validation {
            field: "lifecycle.stage".into(),
            message: format!(
                "apply_gate2_triage requires Gate2AwaitingTriage stage, found {:?}",
                state.stage
            ),
        });
    }

    let known_ids: BTreeSet<&str> = state
        .triage_findings
        .iter()
        .map(|f| f.card_id.as_str())
        .collect();

    let mut decision_map: HashMap<&str, FindingDisposition> = HashMap::new();
    for decision in decisions {
        if !known_ids.contains(decision.card_id.as_str()) {
            return Err(Error::Validation {
                field: "lifecycle.triage_decisions".into(),
                message: format!("unknown triage card_id '{}'", decision.card_id),
            });
        }
        if decision_map
            .insert(decision.card_id.as_str(), decision.disposition)
            .is_some()
        {
            return Err(Error::Validation {
                field: "lifecycle.triage_decisions".into(),
                message: format!("duplicate triage decision for '{}'", decision.card_id),
            });
        }
    }

    for finding in &state.triage_findings {
        let Some(&requested) = decision_map.get(finding.card_id.as_str()) else {
            return Err(Error::Validation {
                field: "lifecycle.triage_decisions".into(),
                message: format!("missing triage decision for '{}'", finding.card_id),
            });
        };
        if let Some(prev) = finding.decision
            && prev != requested
        {
            return Err(Error::Validation {
                field: "lifecycle.triage_decisions".into(),
                message: format!(
                    "conflicting triage decision for '{}': already applied {:?}, cannot change to {:?}",
                    finding.card_id, prev, requested
                ),
            });
        }
    }

    let repo_root_str = repo_root.to_string_lossy().into_owned();
    let mut next_phase_count = 0usize;
    let mut backlog_count = 0usize;
    let mut dropped_count = 0usize;
    let mut commands_run = Vec::new();

    for idx in 0..state.triage_findings.len() {
        let card_id = state.triage_findings[idx].card_id.clone();
        let title = state.triage_findings[idx].title.clone();
        let existing_decision = state.triage_findings[idx].decision;
        let disposition = decision_map[card_id.as_str()];

        if existing_decision == Some(disposition) {
            match disposition {
                FindingDisposition::NextPhase => next_phase_count += 1,
                FindingDisposition::Backlog => backlog_count += 1,
                FindingDisposition::Drop => dropped_count += 1,
            }
            continue;
        }

        match disposition {
            FindingDisposition::NextPhase => {
                run_neb_triage_bug(
                    runner,
                    repo_root,
                    &repo_root_str,
                    &title,
                    false,
                    &mut commands_run,
                )?;
                next_phase_count += 1;
            }
            FindingDisposition::Backlog => {
                run_neb_triage_bug(
                    runner,
                    repo_root,
                    &repo_root_str,
                    &title,
                    true,
                    &mut commands_run,
                )?;
                backlog_count += 1;
            }
            FindingDisposition::Drop => {
                dropped_count += 1;
            }
        }

        state.triage_findings[idx].decision = Some(disposition);
        state.updated_at = now_rfc3339();
        save_lifecycle_state(orrery_dir, &state)?;
    }

    if repo_root.join(".rocket").is_dir() {
        let args = vec!["--path".to_string(), repo_root_str, "pull".to_string()];
        let cmd_str = format_command("rktb", &args);
        let out = runner.run("rktb", &args, repo_root)?;
        if out.status_code != 0 {
            return Err(Error::Engine {
                step_number: 0,
                message: format!(
                    "triage command `{cmd_str}` failed with exit code {}: {}",
                    out.status_code,
                    command_error_detail(&out)
                ),
            });
        }
        commands_run.push(cmd_str);
    }

    state.stage = LifecycleStage::Complete;
    state.gate1_approved = false;
    state.gate1_plan_sha256 = None;
    state.updated_at = now_rfc3339();
    save_lifecycle_state(orrery_dir, &state)?;

    Ok(TriageApplyReport {
        next_phase_count,
        backlog_count,
        dropped_count,
        commands_run,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WorkspaceMount;
    use std::sync::Mutex;
    use tempfile::TempDir;

    struct MockRunner {
        output: CommandOutput,
        calls: Mutex<Vec<(String, Vec<String>)>>,
    }

    impl MockRunner {
        fn new(status_code: i32, stdout: &str, stderr: &str) -> Self {
            Self {
                output: CommandOutput {
                    status_code,
                    stdout: stdout.to_string(),
                    stderr: stderr.to_string(),
                },
                calls: Mutex::new(Vec::new()),
            }
        }

        fn recorded_calls(&self) -> Vec<(String, Vec<String>)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl CommandRunner for MockRunner {
        fn run(&self, program: &str, args: &[String], _cwd: &Path) -> Result<CommandOutput> {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_string(), args.to_vec()));
            Ok(self.output.clone())
        }
    }

    fn write_file(root: &Path, rel: &str, content: &str) {
        let full = root.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, content).unwrap();
    }

    fn valid_plan_markdown() -> String {
        r#"# Demo Plan

**Workflow:** phased

**Base gate:** `cargo test --workspace`

**Forbidden paths:** `SPEC.md:secrets/*.toml`

**Phase goal (Phase AK):** Build native lifecycle support.

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
| :---: | :--- | :---: | :--- | :--- | :--- |
| 1 | **STEP 10** | `/goal` | First step | `src/lib.rs`, `src/new_mod.rs` (NEW) | — |
| 2 | **[USER] U1** | `manual` | Operator check | `—` | STEP 10 |
| 3 | **STEP 11** | `/goal` | Second step | `src/lib.rs` | U1 |

### Completed

| Step | Status | Command | Scope | Target Files |
| :--- | :---: | :---: | :--- | :--- |
| **STEP 1** | **COMPLETED** | `/goal` | Initial | `src/lib.rs` |

---

### STEP 10: First step

```text
[STEP_ID]
STEP 10: First step.

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/lib.rs
  - src/new_mod.rs (NEW)
READ_ONLY_REFS:
  - SPEC.md
FORBIDDEN_SCOPE:
  - Any other file.

[PRE_GATE]
test -f src/lib.rs

[MUTATION_SPEC]
Goal: Add new module.

Contract & Behavior:
  1. Export module.

Must still work:
  - Existing tests pass.

Drops: none

Tests:
  - `test_one`

[POST_GATE]
cargo test --workspace && grep -Fq 'new_mod' src/lib.rs

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0.
```

### STEP 11: Second step

```text
[STEP_ID]
STEP 11: Second step.

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/lib.rs
FORBIDDEN_SCOPE:
  - Any other file.

[PRE_GATE]
test -f src/lib.rs

[MUTATION_SPEC]
Goal: Update lib.

Contract & Behavior:
  1. Remove legacy helper.

Must still work:
  - Existing tests pass.

Drops:
  - legacy helper `old_fn`

Tests:
  - `test_two`

[POST_GATE]
cargo test --workspace

[HALT_INVARIANT]
Halt immediately after POST_GATE exits 0.
```
"#
        .to_string()
    }

    #[test]
    fn lint_plan_contract_accepts_valid_phase_and_extracts_drops() {
        let dir = TempDir::new().unwrap();
        write_file(dir.path(), "src/lib.rs", "// existing\n");
        let plan_path = dir.path().join("STEPPED_IMPLEMENTATION_PLAN.md");
        std::fs::write(&plan_path, valid_plan_markdown()).unwrap();

        let report = lint_plan_contract(dir.path(), &plan_path).unwrap();
        assert!(
            report.is_ok(),
            "expected valid plan, got diagnostics: {:?}",
            report.diagnostics
        );
        assert_eq!(report.phase_id.as_deref(), Some("AK"));
        assert_eq!(report.base_gate.as_deref(), Some("cargo test --workspace"));
        assert_eq!(report.agent_steps, 2);
        assert_eq!(report.user_steps, 1);
        assert_eq!(report.max_deferred_limit(), 2);
        assert_eq!(
            report.drops,
            vec![
                StepDrops {
                    step_id: "10".to_string(),
                    drops: vec!["none".to_string()],
                },
                StepDrops {
                    step_id: "11".to_string(),
                    drops: vec!["- legacy helper `old_fn`".to_string()],
                },
            ]
        );
    }

    #[test]
    fn lint_plan_contract_rejects_malformed_argon_contracts() {
        let dir = TempDir::new().unwrap();
        write_file(dir.path(), "src/lib.rs", "// existing\n");

        // 1. Missing tag & out-of-order tags
        let bad_tags = valid_plan_markdown()
            .replace("[PRE_GATE]\ntest -f src/lib.rs\n", "")
            .replace(
                "[POST_GATE]\ncargo test --workspace\n\n[HALT_INVARIANT]",
                "[HALT_INVARIANT]\nHalt.\n\n[POST_GATE]\ncargo test --workspace",
            );
        let p1 = dir.path().join("bad_tags.md");
        std::fs::write(&p1, bad_tags).unwrap();
        let r1 = lint_plan_contract(dir.path(), &p1).unwrap();
        assert!(!r1.is_ok());
        assert!(r1.diagnostics.iter().any(|d| d.code == "step.missing_tag"));
        assert!(r1.diagnostics.iter().any(|d| d.code == "step.tag_order"));

        // 2. Empty Drops:
        let empty_drops = valid_plan_markdown().replace("Drops: none", "Drops:");
        let p2 = dir.path().join("empty_drops.md");
        std::fs::write(&p2, empty_drops).unwrap();
        let r2 = lint_plan_contract(dir.path(), &p2).unwrap();
        assert!(!r2.is_ok());
        assert!(r2.diagnostics.iter().any(|d| d.code == "step.empty_drops"));

        // 3. Multi-line POST_GATE
        let multi_post = valid_plan_markdown().replace(
            "[POST_GATE]\ncargo test --workspace\n",
            "[POST_GATE]\ncargo test --workspace\necho extra\n",
        );
        let p3 = dir.path().join("multi_post.md");
        std::fs::write(&p3, multi_post).unwrap();
        let r3 = lint_plan_contract(dir.path(), &p3).unwrap();
        assert!(!r3.is_ok());
        assert!(r3.diagnostics.iter().any(|d| d.code == "step.post_gate"));

        // 4. Missing verbatim Base gate in POST_GATE
        let no_base = valid_plan_markdown().replace(
            "[POST_GATE]\ncargo test --workspace\n",
            "[POST_GATE]\ncargo check\n",
        );
        let p4 = dir.path().join("no_base.md");
        std::fs::write(&p4, no_base).unwrap();
        let r4 = lint_plan_contract(dir.path(), &p4).unwrap();
        assert!(!r4.is_ok());
        assert!(
            r4.diagnostics
                .iter()
                .any(|d| d.code == "step.post_gate_base_gate")
        );

        // 5. Up Next / Completed collision
        let collision = valid_plan_markdown().replace(
            "| **STEP 1** | **COMPLETED** | `/goal` | Initial | `src/lib.rs` |",
            "| **STEP 10** | **COMPLETED** | `/goal` | Initial | `src/lib.rs` |",
        );
        let p5 = dir.path().join("collision.md");
        std::fs::write(&p5, collision).unwrap();
        let r5 = lint_plan_contract(dir.path(), &p5).unwrap();
        assert!(!r5.is_ok());
        assert!(
            r5.diagnostics
                .iter()
                .any(|d| d.code == "up_next.completed_collision")
        );

        // 6. Forbidden path & missing non-(NEW) file
        write_file(dir.path(), "SPEC.md", "spec");
        let bad_files = valid_plan_markdown().replace(
            "ALLOWED_FILES:\n  - src/lib.rs\n  - src/new_mod.rs (NEW)",
            "ALLOWED_FILES:\n  - SPEC.md\n  - src/does_not_exist.rs",
        );
        let p6 = dir.path().join("bad_files.md");
        std::fs::write(&p6, bad_files).unwrap();
        let r6 = lint_plan_contract(dir.path(), &p6).unwrap();
        assert!(!r6.is_ok());
        assert!(
            r6.diagnostics
                .iter()
                .any(|d| d.code == "step.allowed_file_forbidden")
        );
        assert!(
            r6.diagnostics
                .iter()
                .any(|d| d.code == "step.allowed_file_missing")
        );
    }

    fn make_cloud_agent(model: &str) -> AgentConfig {
        AgentConfig {
            agent_id: "cloud-1".into(),
            display_name: "Cloud Agent".into(),
            backend: AgentBackend::CloudApi {
                endpoint_url: "https://api.example.com/v1".into(),
                model: model.into(),
                temperature: 0.2,
                max_context_tokens: 128_000,
                keychain_service: "orrery-test".into(),
                keychain_account: "testuser".into(),
            },
        }
    }

    fn make_local_agent(model: &str) -> AgentConfig {
        AgentConfig {
            agent_id: "local-1".into(),
            display_name: "Local Agent".into(),
            backend: AgentBackend::LocalModel {
                inference_id: "inf-1".into(),
                model: model.into(),
                temperature: 0.2,
                max_context_tokens: 32_768,
            },
        }
    }

    fn make_cli_agent(command: Vec<&str>) -> AgentConfig {
        AgentConfig {
            agent_id: "cli-1".into(),
            display_name: "CLI Agent".into(),
            backend: AgentBackend::AgentCli {
                image: "example.com/agent:latest".into(),
                command: command.into_iter().map(str::to_string).collect(),
                workspace_mount: WorkspaceMount::ReadWrite,
                memory_limit_mb: 2048,
                timeout_secs: 600,
                keychain_service: None,
                keychain_account: None,
                secret_env: None,
                cargo_cache_dir: None,
            },
        }
    }

    #[test]
    fn role_tier_rejects_weak_models_unless_overridden() {
        let strict = RoleTierPolicy {
            allow_weak_override: false,
        };
        let override_policy = RoleTierPolicy {
            allow_weak_override: true,
        };

        let plan_review_roles = [
            LifecycleRole::ProjectPlan,
            LifecycleRole::PhasePlan,
            LifecycleRole::PhaseReview,
            LifecycleRole::PhaseIssue,
        ];

        for role in plan_review_roles {
            for strong in [
                "gemini-4-neon-high",
                "gemini-4-carbon-medium",
                "gemini-4-carbon-high",
            ] {
                let check = validate_role_tier(role, strong, strict);
                assert!(
                    check.allowed && !check.overridden,
                    "expected {strong} allowed for {role:?}"
                );
            }

            for weak in [
                "gemini-4-neon-medium",
                "gemini-4-hydrogen",
                "gemini-flash",
                "custom-unknown",
            ] {
                let agent = make_cloud_agent(weak);
                let err = validate_agent_role_tier(role, &agent, strict).unwrap_err();
                assert!(
                    matches!(err, Error::Validation { ref field, .. } if field == "lifecycle.role_tier"),
                    "expected Validation error for {weak} on {role:?}, got {err:?}"
                );

                let overridden = validate_agent_role_tier(role, &agent, override_policy).unwrap();
                assert!(overridden.allowed && overridden.overridden);
            }
        }

        // StepExecute accepts NeonMedium, Orchestrator accepts Hydrogen.
        assert!(
            validate_role_tier(LifecycleRole::StepExecute, "gemini-4-neon-medium", strict).allowed
        );
        assert!(
            !validate_role_tier(LifecycleRole::StepExecute, "gemini-4-hydrogen", strict).allowed
        );
        assert!(
            validate_role_tier(LifecycleRole::Orchestrator, "gemini-4-hydrogen", strict).allowed
        );
        assert!(!validate_role_tier(LifecycleRole::Orchestrator, "flash-lite", strict).allowed);

        // extract_agent_model across CloudApi, LocalModel, and AgentCli variants.
        assert_eq!(
            extract_agent_model(&make_cloud_agent("gemini-4-neon-high")).as_deref(),
            Some("gemini-4-neon-high")
        );
        assert_eq!(
            extract_agent_model(&make_local_agent("gemini-4-carbon-medium")).as_deref(),
            Some("gemini-4-carbon-medium")
        );
        assert_eq!(
            extract_agent_model(&make_cli_agent(vec![
                "agy",
                "--model",
                "gemini-4-neon-high",
                "run"
            ]))
            .as_deref(),
            Some("gemini-4-neon-high")
        );
        assert_eq!(
            extract_agent_model(&make_cli_agent(vec!["agy", "-m", "gemini-4-carbon-high"]))
                .as_deref(),
            Some("gemini-4-carbon-high")
        );
        assert_eq!(
            extract_agent_model(&make_cli_agent(vec!["agy", "--model=gemini-4-neon-medium"]))
                .as_deref(),
            Some("gemini-4-neon-medium")
        );
        assert_eq!(
            extract_agent_model(&make_cli_agent(vec!["agy", "run"])),
            None
        );
    }

    #[test]
    fn rktb_audit_gate_detects_errors_hierarchy_drift_and_skips_when_absent() {
        let dir = TempDir::new().unwrap();

        // 1. Skipped when .rocket/ is absent.
        let runner = MockRunner::new(1, "[ERROR] should not run", "");
        let skipped = run_rktb_audit(dir.path(), &runner).unwrap();
        assert!(skipped.skipped);
        assert!(skipped.passed);
        assert_eq!(skipped.exit_code, 0);
        assert!(runner.recorded_calls().is_empty());

        // Create .rocket/ directory for remaining checks.
        std::fs::create_dir_all(dir.path().join(".rocket")).unwrap();

        // 2. Clean pass.
        let ok_runner = MockRunner::new(0, "audit ok: 0 errors, 0 warnings", "");
        let ok_report = run_rktb_audit(dir.path(), &ok_runner).unwrap();
        assert!(!ok_report.skipped);
        assert!(ok_report.passed);
        assert!(!ok_report.has_errors);
        assert!(!ok_report.has_hierarchy_drift);
        assert_eq!(ok_report.exit_code, 0);
        assert_eq!(ok_runner.recorded_calls().len(), 1);
        assert_eq!(ok_runner.recorded_calls()[0].0, "rktb");

        // 3. [ERROR] failure.
        let err_runner = MockRunner::new(1, "[ERROR] BrokenEdge: missing target", "");
        let err_report = run_rktb_audit(dir.path(), &err_runner).unwrap();
        assert!(!err_report.skipped);
        assert!(!err_report.passed);
        assert!(err_report.has_errors);
        assert!(!err_report.has_hierarchy_drift);
        assert_eq!(err_report.exit_code, 1);

        // 4. [WARN] HierarchyDrift failure even on exit 0.
        let drift_runner = MockRunner::new(
            0,
            "[WARN] HierarchyDrift: component foo has parent_id without contains edge",
            "",
        );
        let drift_report = run_rktb_audit(dir.path(), &drift_runner).unwrap();
        assert!(!drift_report.skipped);
        assert!(!drift_report.passed);
        assert!(!drift_report.has_errors);
        assert!(drift_report.has_hierarchy_drift);
        assert_eq!(drift_report.exit_code, 0);
    }

    type RunnerCallback =
        Box<dyn Fn(&str, &[String], &Path) -> Result<CommandOutput> + Send + Sync>;

    struct FnRunner {
        calls: Mutex<Vec<(String, Vec<String>)>>,
        handler: RunnerCallback,
    }

    impl FnRunner {
        fn new(
            handler: impl Fn(&str, &[String], &Path) -> Result<CommandOutput> + Send + Sync + 'static,
        ) -> Self {
            Self {
                calls: Mutex::new(Vec::new()),
                handler: Box::new(handler),
            }
        }

        fn recorded_calls(&self) -> Vec<(String, Vec<String>)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl CommandRunner for FnRunner {
        fn run(&self, program: &str, args: &[String], cwd: &Path) -> Result<CommandOutput> {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_string(), args.to_vec()));
            (self.handler)(program, args, cwd)
        }
    }

    #[test]
    fn gate1_and_stage_phase_enforce_order_and_approval() {
        let dir = TempDir::new().unwrap();
        let repo_root = dir.path();
        let orrery_dir = repo_root.join(".orrery");
        write_file(repo_root, "src/lib.rs", "// existing\n");
        let plan_path = repo_root.join("STEPPED_IMPLEMENTATION_PLAN.md");
        std::fs::write(&plan_path, valid_plan_markdown()).unwrap();

        let runner = MockRunner::new(0, "ok", "");

        // 1. stage_phase rejects Idle stage with zero commands run.
        let err =
            stage_phase(repo_root, &orrery_dir, &plan_path, "### STEP ", &runner).unwrap_err();
        assert!(matches!(
            err,
            Error::Validation { ref field, .. } if field == "lifecycle.stage"
        ));
        assert!(runner.recorded_calls().is_empty());

        // 2. prepare_gate1 transitions to Gate1AwaitingApproval and records drops + plan hash.
        let (lint, audit, state) =
            prepare_gate1(repo_root, &orrery_dir, &plan_path, &runner).unwrap();
        assert!(lint.is_ok());
        assert!(audit.skipped && audit.passed);
        assert_eq!(state.stage, LifecycleStage::Gate1AwaitingApproval);
        assert!(!state.gate1_approved);
        assert!(state.gate1_plan_sha256.is_some());
        assert_eq!(state.phase_id, "AK");
        assert_eq!(state.drops.len(), 2);

        // 2b. stage_phase rejects unapproved Gate 1 in Gate1AwaitingApproval with zero commands run.
        let err_unapproved =
            stage_phase(repo_root, &orrery_dir, &plan_path, "### STEP ", &runner).unwrap_err();
        assert!(matches!(
            err_unapproved,
            Error::Validation { ref field, .. } if field == "lifecycle.gate1_approved"
        ));
        assert!(runner.recorded_calls().is_empty());

        // 3. reject_gate1 requires non-empty reason and returns to PlanDrafted.
        assert!(matches!(
            reject_gate1(&orrery_dir, "   ").unwrap_err(),
            Error::Validation { ref field, .. } if field == "lifecycle.gate1_rejection"
        ));
        let rejected = reject_gate1(&orrery_dir, "fix drops list").unwrap();
        assert_eq!(rejected.stage, LifecycleStage::PlanDrafted);
        assert!(!rejected.gate1_approved);
        assert!(rejected.gate1_plan_sha256.is_none());
        assert_eq!(rejected.gate1_rejection.as_deref(), Some("fix drops list"));

        // 4. Re-prepare -> approve_gate1 -> stage_phase runs exact 4-command sequence with relative plan path.
        prepare_gate1(repo_root, &orrery_dir, &plan_path, &runner).unwrap();
        let approved = approve_gate1(&orrery_dir).unwrap();
        assert!(approved.gate1_approved);
        assert_eq!(approved.stage, LifecycleStage::Gate1AwaitingApproval);

        let stage_runner = MockRunner::new(0, "ok", "");
        let report = stage_phase(
            repo_root,
            &orrery_dir,
            &plan_path,
            "### STEP ",
            &stage_runner,
        )
        .unwrap();
        assert_eq!(report.phase_id, "AK");
        assert_eq!(report.max_deferred_steps, 2);
        assert_eq!(report.commands_run.len(), 4);

        let calls = stage_runner.recorded_calls();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[0].0, "neb");
        assert_eq!(
            calls[0].1,
            vec![
                "--root".to_string(),
                repo_root.to_string_lossy().into_owned(),
                "plan".to_string(),
                "import".to_string(),
                "STEPPED_IMPLEMENTATION_PLAN.md".to_string(),
                "--write".to_string(),
            ]
        );
        assert_eq!(calls[1].0, "scripts/phased-step.sh");
        assert_eq!(
            calls[1].1,
            vec![
                "new-phase".to_string(),
                "--plan".to_string(),
                "STEPPED_IMPLEMENTATION_PLAN.md".to_string(),
            ]
        );
        assert_eq!(calls[2].0, "orrery");
        assert_eq!(
            calls[2].1,
            vec![
                "ingest".to_string(),
                "STEPPED_IMPLEMENTATION_PLAN.md".to_string(),
                "--marker".to_string(),
                "### STEP ".to_string(),
            ]
        );
        assert_eq!(calls[3].0, "orrery");
        assert_eq!(
            calls[3].1,
            vec![
                "config".to_string(),
                "set".to_string(),
                "limits.max_deferred_steps".to_string(),
                "2".to_string(),
            ]
        );

        let persisted = load_lifecycle_state(&orrery_dir).unwrap();
        assert_eq!(persisted.stage, LifecycleStage::Staged);
        assert!(!persisted.gate1_approved);
        assert!(persisted.gate1_plan_sha256.is_none());
        assert_eq!(persisted.phase_id, "AK");
    }

    #[test]
    fn exit_code_and_phase_issue_routing_disambiguates_outcomes() {
        let dir = TempDir::new().unwrap();
        let orrery_dir = dir.path().join(".orrery");

        // Completed & NoPendingSteps -> 0 / ProceedToReview
        let completed = RunOutcome::Completed { steps_passed: 3 };
        assert_eq!(exit_code_for_outcome(&completed), 0);
        assert_eq!(
            route_run_outcome(&completed),
            LifecycleRoute::ProceedToReview
        );

        let no_pending = RunOutcome::NoPendingSteps;
        assert_eq!(exit_code_for_outcome(&no_pending), 0);
        assert_eq!(
            route_run_outcome(&no_pending),
            LifecycleRoute::ProceedToReview
        );

        // AwaitingOperator -> 3 / OperatorDecision
        let awaiting = RunOutcome::AwaitingOperator {
            step_number: 2,
            reason: "needs sign-off".into(),
        };
        assert_eq!(exit_code_for_outcome(&awaiting), 3);
        assert_eq!(
            route_run_outcome(&awaiting),
            LifecycleRoute::OperatorDecision {
                step_number: 2,
                reason: "needs sign-off".into(),
            }
        );

        // Deferred -> 4 / PhaseIssue(gemini-4-neon-high)
        let deferred = RunOutcome::Deferred {
            step_number: 4,
            reason: "post_gate failed twice".into(),
        };
        assert_eq!(exit_code_for_outcome(&deferred), 4);
        assert_eq!(
            route_run_outcome(&deferred),
            LifecycleRoute::PhaseIssue {
                exit_code: 4,
                recommended_model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
                reason: "step 4 deferred: post_gate failed twice".into(),
            }
        );

        // DeferLimitReached -> 5 / PhaseIssue(gemini-4-neon-high)
        let defer_limit = RunOutcome::DeferLimitReached {
            deferred: 2,
            limit: 2,
        };
        assert_eq!(exit_code_for_outcome(&defer_limit), 5);
        assert_eq!(
            route_run_outcome(&defer_limit),
            LifecycleRoute::PhaseIssue {
                exit_code: 5,
                recommended_model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
                reason: "2 steps deferred (limit 2)".into(),
            }
        );

        // Interrupted -> 130 / Interrupted
        let interrupted = RunOutcome::Interrupted;
        assert_eq!(exit_code_for_outcome(&interrupted), 130);
        assert_eq!(route_run_outcome(&interrupted), LifecycleRoute::Interrupted);

        // record_phase_issue_route persists NeedsPhaseIssue and last_issue_reason.
        let (route, state) = record_phase_issue_route(&orrery_dir, &deferred).unwrap();
        assert!(matches!(
            route,
            LifecycleRoute::PhaseIssue { exit_code: 4, .. }
        ));
        assert_eq!(state.stage, LifecycleStage::NeedsPhaseIssue);
        assert_eq!(
            state.last_issue_reason.as_deref(),
            Some("step 4 deferred: post_gate failed twice")
        );

        let reloaded = load_lifecycle_state(&orrery_dir).unwrap();
        assert_eq!(reloaded.stage, LifecycleStage::NeedsPhaseIssue);
        assert_eq!(reloaded.last_issue_reason, state.last_issue_reason);

        // resume_phase_issue rejects weak model, succeeds on NeonHigh and clears last_issue_reason.
        assert!(matches!(
            resume_phase_issue(&orrery_dir, "gemini-flash", RoleTierPolicy::default()).unwrap_err(),
            Error::Validation { ref field, .. } if field == "lifecycle.role_tier"
        ));
        let resumed = resume_phase_issue(
            &orrery_dir,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
        )
        .unwrap();
        assert_eq!(resumed.stage, LifecycleStage::Staged);
        assert_eq!(resumed.last_issue_reason, None);
    }

    #[test]
    fn blind_seal_detects_tampering_and_pre_gate2_tracker_mutation() {
        let dir = TempDir::new().unwrap();
        let repo_root = dir.path();
        let orrery_dir = repo_root.join(".orrery");
        let review_path = default_review_path(repo_root, "AK");

        // Seed .tracker/ with a tracked file and a .lock file (ignored by snapshot).
        write_file(repo_root, ".tracker/item.toml", "id = \"TASK-1\"\n");
        write_file(repo_root, ".tracker/.lock", "pid=1\n");

        let blind_markdown = format!(
            "# Phase AK Review\n\n## Independent Findings\n- Finding 1: missing check\n\n{BLIND_SEAL_MARKER}\n"
        );
        let contract_appendix = "\n## Contract Pass\n- Verified STEP 251\n\n## Finding Triage Cards\n\n### Card 1 — Missing timeout check\n- **Class:** bug\n- **Location:** `crates/orrery-core/src/lifecycle.rs:42`\n- **Recommended disposition:** [next-phase]\n\n### Card 2 — Cleanup naming\n- **Class:** style\n- **Location:** `crates/orrery-core/src/lifecycle.rs:90`\n- **Recommended disposition:** [backlog]\n";

        // (a) Clean two-process ReviewBlind -> ReviewContract reaches Gate2AwaitingTriage with verified == true.
        let review_path_for_blind = review_path.clone();
        let blind_md_for_runner = blind_markdown.clone();
        let blind_runner = FnRunner::new(move |_prog, _args, _cwd| {
            if let Some(parent) = review_path_for_blind.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&review_path_for_blind, &blind_md_for_runner).unwrap();
            Ok(CommandOutput {
                status_code: 0,
                stdout: "blind ok".into(),
                stderr: String::new(),
            })
        });

        let seal = execute_review_blind(
            repo_root,
            &orrery_dir,
            &review_path,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-blind", &[]),
            &blind_runner,
        )
        .unwrap();
        assert_eq!(blind_runner.recorded_calls().len(), 1);
        assert!(seal.verified);
        assert_eq!(seal.review_path, review_path);
        assert_eq!(
            seal.seal_sha256,
            compute_blind_seal(&blind_markdown).unwrap()
        );

        // Touching .tracker/.lock must not break snapshot integrity.
        write_file(repo_root, ".tracker/.lock", "pid=999\n");

        let review_path_for_contract = review_path.clone();
        let appendix_for_runner = contract_appendix.to_string();
        let contract_runner = FnRunner::new(move |_prog, _args, _cwd| {
            let mut content = std::fs::read_to_string(&review_path_for_contract).unwrap();
            content.push_str(&appendix_for_runner);
            std::fs::write(&review_path_for_contract, content).unwrap();
            Ok(CommandOutput {
                status_code: 0,
                stdout: "contract ok".into(),
                stderr: String::new(),
            })
        });

        let state = execute_review_contract(
            repo_root,
            &orrery_dir,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-contract", &[]),
            &contract_runner,
        )
        .unwrap();
        assert_eq!(contract_runner.recorded_calls().len(), 1);
        assert_eq!(state.stage, LifecycleStage::Gate2AwaitingTriage);
        assert!(state.blind_seal.as_ref().unwrap().verified);
        assert_eq!(state.triage_findings.len(), 2);
        assert_eq!(state.triage_findings[0].card_id, "card-1");
        assert_eq!(
            state.triage_findings[0].recommended,
            FindingDisposition::NextPhase
        );
        assert_eq!(state.triage_findings[1].card_id, "card-2");
        assert_eq!(
            state.triage_findings[1].recommended,
            FindingDisposition::Backlog
        );

        // (b) Modifying a byte above BLIND_SEAL_MARKER during ReviewContract aborts with Error::Security and marks verified == false.
        let dir_tamper = TempDir::new().unwrap();
        let root_t = dir_tamper.path();
        let orrery_t = root_t.join(".orrery");
        let review_t = default_review_path(root_t, "AK");
        write_file(root_t, ".tracker/item.toml", "id = \"TASK-1\"\n");
        std::fs::create_dir_all(review_t.parent().unwrap()).unwrap();
        std::fs::write(&review_t, &blind_markdown).unwrap();

        let noop_runner = MockRunner::new(0, "ok", "");
        execute_review_blind(
            root_t,
            &orrery_t,
            &review_t,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-blind", &[]),
            &noop_runner,
        )
        .unwrap();

        let review_t_clone = review_t.clone();
        let tamper_runner = FnRunner::new(move |_prog, _args, _cwd| {
            let content = std::fs::read_to_string(&review_t_clone).unwrap();
            let tampered = content.replacen("Finding 1", "Finding X", 1);
            std::fs::write(&review_t_clone, tampered).unwrap();
            Ok(CommandOutput {
                status_code: 0,
                stdout: "tampered".into(),
                stderr: String::new(),
            })
        });

        let tamper_err = execute_review_contract(
            root_t,
            &orrery_t,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-contract", &[]),
            &tamper_runner,
        )
        .unwrap_err();
        assert!(matches!(tamper_err, Error::Security { .. }));
        let tampered_state = load_lifecycle_state(&orrery_t).unwrap();
        assert!(!tampered_state.blind_seal.as_ref().unwrap().verified);

        // (c1) Mutating .tracker/ during ReviewBlind aborts with Error::Security.
        let dir_mut_blind = TempDir::new().unwrap();
        let root_mb = dir_mut_blind.path();
        let orrery_mb = root_mb.join(".orrery");
        let review_mb = default_review_path(root_mb, "AK");
        write_file(root_mb, ".tracker/item.toml", "status = \"pending\"\n");
        std::fs::create_dir_all(review_mb.parent().unwrap()).unwrap();
        std::fs::write(&review_mb, &blind_markdown).unwrap();

        let tracker_file_mb = root_mb.join(".tracker/item.toml");
        let mutating_blind_runner = FnRunner::new(move |_prog, _args, _cwd| {
            std::fs::write(&tracker_file_mb, "status = \"closed\"\n").unwrap();
            Ok(CommandOutput {
                status_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        });
        let mb_err = execute_review_blind(
            root_mb,
            &orrery_mb,
            &review_mb,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-blind", &[]),
            &mutating_blind_runner,
        )
        .unwrap_err();
        assert!(matches!(mb_err, Error::Security { .. }));

        // (c2) Mutating .tracker/ during ReviewContract aborts with Error::Security.
        let dir_mut_contract = TempDir::new().unwrap();
        let root_mc = dir_mut_contract.path();
        let orrery_mc = root_mc.join(".orrery");
        let review_mc = default_review_path(root_mc, "AK");
        write_file(root_mc, ".tracker/item.toml", "status = \"pending\"\n");
        std::fs::create_dir_all(review_mc.parent().unwrap()).unwrap();
        std::fs::write(&review_mc, &blind_markdown).unwrap();

        execute_review_blind(
            root_mc,
            &orrery_mc,
            &review_mc,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-blind", &[]),
            &noop_runner,
        )
        .unwrap();

        let tracker_file_mc = root_mc.join(".tracker/item.toml");
        let mutating_contract_runner = FnRunner::new(move |_prog, _args, _cwd| {
            std::fs::write(&tracker_file_mc, "status = \"mutated\"\n").unwrap();
            Ok(CommandOutput {
                status_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        });
        let mc_err = execute_review_contract(
            root_mc,
            &orrery_mc,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-contract", &[]),
            &mutating_contract_runner,
        )
        .unwrap_err();
        assert!(matches!(mc_err, Error::Security { .. }));
        let mc_state = load_lifecycle_state(&orrery_mc).unwrap();
        assert!(!mc_state.blind_seal.as_ref().unwrap().verified);
    }

    #[test]
    fn gate2_triage_applies_approved_dispositions_and_rejects_incomplete() {
        let dir = TempDir::new().unwrap();
        let repo_root = dir.path();
        let orrery_dir = repo_root.join(".orrery");
        std::fs::create_dir_all(repo_root.join(".rocket")).unwrap();

        let state = LifecycleState {
            phase_id: "AK".into(),
            stage: LifecycleStage::Gate2AwaitingTriage,
            triage_findings: vec![
                TriageFinding {
                    card_id: "card-1".into(),
                    title: "Fix critical leak".into(),
                    class: "bug".into(),
                    location: "src/a.rs:10".into(),
                    recommended: FindingDisposition::NextPhase,
                    decision: None,
                },
                TriageFinding {
                    card_id: "card-2".into(),
                    title: "Tidy helper".into(),
                    class: "refactor".into(),
                    location: "src/b.rs:20".into(),
                    recommended: FindingDisposition::Backlog,
                    decision: None,
                },
                TriageFinding {
                    card_id: "card-3".into(),
                    title: "False positive".into(),
                    class: "nit".into(),
                    location: "src/c.rs:30".into(),
                    recommended: FindingDisposition::Drop,
                    decision: None,
                },
            ],
            ..LifecycleState::default()
        };
        save_lifecycle_state(&orrery_dir, &state).unwrap();

        // 1. Missing card decision -> Error::Validation with zero commands run.
        let runner = MockRunner::new(0, "ok", "");
        let incomplete = vec![
            FindingDecision {
                card_id: "card-1".into(),
                disposition: FindingDisposition::NextPhase,
            },
            FindingDecision {
                card_id: "card-2".into(),
                disposition: FindingDisposition::Backlog,
            },
        ];
        let err_missing =
            apply_gate2_triage(repo_root, &orrery_dir, &incomplete, &runner).unwrap_err();
        assert!(matches!(
            err_missing,
            Error::Validation { ref field, .. } if field == "lifecycle.triage_decisions"
        ));
        assert!(runner.recorded_calls().is_empty());

        // 2. Unknown card_id -> Error::Validation with zero commands run.
        let unknown = vec![
            FindingDecision {
                card_id: "card-1".into(),
                disposition: FindingDisposition::NextPhase,
            },
            FindingDecision {
                card_id: "card-2".into(),
                disposition: FindingDisposition::Backlog,
            },
            FindingDecision {
                card_id: "card-99".into(),
                disposition: FindingDisposition::Drop,
            },
        ];
        let err_unknown =
            apply_gate2_triage(repo_root, &orrery_dir, &unknown, &runner).unwrap_err();
        assert!(matches!(
            err_unknown,
            Error::Validation { ref field, .. } if field == "lifecycle.triage_decisions"
        ));
        assert!(runner.recorded_calls().is_empty());

        // 3. Complete decisions execute neb bug --json -- <title> + neb status <ID> pending for NextPhase & Backlog (--phase backlog), omit Drop, run rktb pull, and reach Complete.
        let bug_counter = std::sync::atomic::AtomicUsize::new(0);
        let triage_runner = FnRunner::new(move |prog, args, _cwd| {
            if prog == "neb" && args.iter().any(|a| a == "bug") {
                let n = bug_counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                return Ok(CommandOutput {
                    status_code: 0,
                    stdout: format!("{{\"id\":\"BUG-000{n}\"}}\n"),
                    stderr: String::new(),
                });
            }
            Ok(CommandOutput {
                status_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        });
        let complete = vec![
            FindingDecision {
                card_id: "card-1".into(),
                disposition: FindingDisposition::NextPhase,
            },
            FindingDecision {
                card_id: "card-2".into(),
                disposition: FindingDisposition::Backlog,
            },
            FindingDecision {
                card_id: "card-3".into(),
                disposition: FindingDisposition::Drop,
            },
        ];
        let report = apply_gate2_triage(repo_root, &orrery_dir, &complete, &triage_runner).unwrap();
        assert_eq!(report.next_phase_count, 1);
        assert_eq!(report.backlog_count, 1);
        assert_eq!(report.dropped_count, 1);
        assert_eq!(report.commands_run.len(), 5);

        let calls = triage_runner.recorded_calls();
        assert_eq!(calls.len(), 5);
        let root_str = repo_root.to_string_lossy().into_owned();
        assert_eq!(calls[0].0, "neb");
        assert_eq!(
            calls[0].1,
            vec![
                "--root".to_string(),
                root_str.clone(),
                "bug".to_string(),
                "--json".to_string(),
                "--".to_string(),
                "Fix critical leak".to_string(),
            ]
        );
        assert_eq!(calls[1].0, "neb");
        assert_eq!(
            calls[1].1,
            vec![
                "--root".to_string(),
                root_str.clone(),
                "status".to_string(),
                "BUG-0001".to_string(),
                "pending".to_string(),
            ]
        );
        assert_eq!(calls[2].0, "neb");
        assert_eq!(
            calls[2].1,
            vec![
                "--root".to_string(),
                root_str.clone(),
                "bug".to_string(),
                "--phase".to_string(),
                "backlog".to_string(),
                "--json".to_string(),
                "--".to_string(),
                "Tidy helper".to_string(),
            ]
        );
        assert_eq!(calls[3].0, "neb");
        assert_eq!(
            calls[3].1,
            vec![
                "--root".to_string(),
                root_str.clone(),
                "status".to_string(),
                "BUG-0002".to_string(),
                "pending".to_string(),
            ]
        );
        assert_eq!(calls[4].0, "rktb");
        assert_eq!(
            calls[4].1,
            vec!["--path".to_string(), root_str, "pull".to_string()]
        );

        let final_state = load_lifecycle_state(&orrery_dir).unwrap();
        assert_eq!(final_state.stage, LifecycleStage::Complete);
        assert!(!final_state.gate1_approved);
        assert!(final_state.gate1_plan_sha256.is_none());
        assert_eq!(
            final_state.triage_findings[0].decision,
            Some(FindingDisposition::NextPhase)
        );
        assert_eq!(
            final_state.triage_findings[1].decision,
            Some(FindingDisposition::Backlog)
        );
        assert_eq!(
            final_state.triage_findings[2].decision,
            Some(FindingDisposition::Drop)
        );
    }

    #[test]
    fn lint_allows_cumulative_new_files_parses_first_backtick_and_rejects_empty_up_next() {
        let dir = TempDir::new().unwrap();
        let root = dir.path();

        // (a) Two-step plan: STEP 1 declares src/new_mod.rs (NEW), STEP 2 edits src/new_mod.rs,
        // Base gate has trailing prose after backticks, Forbidden paths is `none`.
        let cumulative_plan = r#"# Plan

**Workflow:** phased
**Phase goal (Phase AK2):** Test cumulative NEW tracking and header parsing.
**Base gate:** `cargo test` (sandbox)
**Forbidden paths:** `none`

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
| :---: | :--- | :---: | :--- | :--- | :--- |
| 1 | **STEP 1** | `/goal` | Create module | `src/new_mod.rs` | — |
| 2 | **STEP 2** | `/goal` | Edit module | `src/new_mod.rs` | STEP 1 |

### STEP 1: Create module
```text
[STEP_ID]
STEP 1: Create module

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/new_mod.rs (NEW)

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Create new module.
Contract & Behavior:
  1. Add src/new_mod.rs.
Must still work: existing code.
Drops: none
Tests: unit test.

[POST_GATE]
cargo test

[HALT_INVARIANT]
Halt.
```

### STEP 2: Edit module
```text
[STEP_ID]
STEP 2: Edit module

[SCOPE_LOCK]
ALLOWED_FILES:
  - ./src/new_mod.rs

[PRE_GATE]
true

[MUTATION_SPEC]
Goal: Edit newly created module.
Contract & Behavior:
  1. Update src/new_mod.rs.
Must still work: STEP 1.
Drops: none
Tests: unit test.

[POST_GATE]
cargo test

[HALT_INVARIANT]
Halt.
```
"#;
        let p_ok = root.join("plan_ok.md");
        std::fs::write(&p_ok, cumulative_plan).unwrap();
        let r_ok = lint_plan_contract(root, &p_ok).unwrap();
        assert!(
            r_ok.is_ok(),
            "expected zero diagnostics, got: {:?}",
            r_ok.diagnostics
        );
        assert_eq!(r_ok.base_gate.as_deref(), Some("cargo test"));
        assert_eq!(r_ok.agent_steps, 2);

        // (b) Plan missing ### Up Next (and plan with 0 rows) -> fails with up_next.empty.
        let missing_up_next = r#"# Plan

**Workflow:** phased
**Phase goal (Phase AK2):** Missing Up Next.
**Base gate:** `cargo test`
**Forbidden paths:** `<none>`
"#;
        let p_missing = root.join("plan_missing_up_next.md");
        std::fs::write(&p_missing, missing_up_next).unwrap();
        let r_missing = lint_plan_contract(root, &p_missing).unwrap();
        assert!(!r_missing.is_ok());
        assert!(
            r_missing
                .diagnostics
                .iter()
                .any(|d| d.code == "up_next.empty" && d.step_id.is_none()),
            "expected up_next.empty, got: {:?}",
            r_missing.diagnostics
        );

        let empty_up_next = r#"# Plan

**Workflow:** phased
**Phase goal (Phase AK2):** Empty Up Next table.
**Base gate:** `cargo test`
**Forbidden paths:** `none`

### Up Next

| # | Step | Command | Scope | Target Files | Waits on |
| :---: | :--- | :---: | :--- | :--- | :--- |
"#;
        let p_empty = root.join("plan_empty_up_next.md");
        std::fs::write(&p_empty, empty_up_next).unwrap();
        let r_empty = lint_plan_contract(root, &p_empty).unwrap();
        assert!(!r_empty.is_ok());
        assert!(
            r_empty
                .diagnostics
                .iter()
                .any(|d| d.code == "up_next.empty" && d.step_id.is_none()),
            "expected up_next.empty, got: {:?}",
            r_empty.diagnostics
        );

        // (c) STEP 1 edits src/new_mod.rs before STEP 2 declares (NEW) -> step.allowed_file_missing.
        let reversed_order = cumulative_plan
            .replace("  - src/new_mod.rs (NEW)", "  - src/new_mod.rs")
            .replace("  - ./src/new_mod.rs", "  - src/new_mod.rs (NEW)");
        let p_rev = root.join("plan_reversed.md");
        std::fs::write(&p_rev, reversed_order).unwrap();
        let r_rev = lint_plan_contract(root, &p_rev).unwrap();
        assert!(!r_rev.is_ok());
        assert!(
            r_rev
                .diagnostics
                .iter()
                .any(|d| d.code == "step.allowed_file_missing"
                    && d.step_id.as_deref() == Some("1")),
            "expected step.allowed_file_missing on STEP 1, got: {:?}",
            r_rev.diagnostics
        );
    }

    #[test]
    fn parse_triage_cards_uses_leading_disposition_token_and_respects_code_fences() {
        let md = r#"# Phase AK2 Review

## Finding Triage Cards

### Card 1 — Defer minor cleanup
- **Class:** style
- **Location:** `crates/orrery-core/src/lifecycle.rs:10`
- **Recommended disposition:** [backlog] — defer instead of next-phase

### Card 2 — False positive
- **Class:** nit
- **Location:** `crates/orrery-core/src/lifecycle.rs:20`
- **Recommended disposition:** [drop] — skip backlog and next-phase

```markdown
## Fake Heading
### Card 99 — Fake
- **Class:** bug
- **Location:** `fake.rs:1`
- **Recommended disposition:** [next-phase]
```

### Card 3 — After fence
- **Class:** bug
- **Location:** `crates/orrery-core/src/lifecycle.rs:30`
- **Recommended disposition:** next-phase — fix before release, not backlog
"#;
        let cards = parse_finding_triage_cards(md);
        assert_eq!(cards.len(), 3, "expected 3 real cards, got: {cards:?}");
        assert_eq!(cards[0].card_id, "card-1");
        assert_eq!(cards[0].recommended, FindingDisposition::Backlog);
        assert_eq!(cards[1].card_id, "card-2");
        assert_eq!(cards[1].recommended, FindingDisposition::Drop);
        assert_eq!(cards[2].card_id, "card-3");
        assert_eq!(cards[2].title, "After fence");
        assert_eq!(cards[2].recommended, FindingDisposition::NextPhase);
    }

    #[test]
    fn review_blind_and_contract_rollback_stage_on_transient_errors() {
        let dir = TempDir::new().unwrap();
        let repo_root = dir.path();
        let orrery_dir = repo_root.join(".orrery");
        let review_path = default_review_path(repo_root, "AK2");
        write_file(repo_root, ".tracker/item.toml", "id = \"TASK-1\"\n");

        // Seed persisted stage = Staged.
        let initial = LifecycleState {
            phase_id: "AK2".into(),
            stage: LifecycleStage::Staged,
            ..LifecycleState::default()
        };
        save_lifecycle_state(&orrery_dir, &initial).unwrap();

        // 1. Failing blind review command rolls back to Staged (not ReviewBlindRunning).
        let failing_runner = MockRunner::new(1, "", "network timeout");
        let blind_err = execute_review_blind(
            repo_root,
            &orrery_dir,
            &review_path,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-blind", &[]),
            &failing_runner,
        )
        .unwrap_err();
        assert!(matches!(blind_err, Error::Engine { .. }));
        let after_failed_blind = load_lifecycle_state(&orrery_dir).unwrap();
        assert_eq!(after_failed_blind.stage, LifecycleStage::Staged);
        assert!(after_failed_blind.blind_seal.is_none());

        // 2. Seal blind review successfully -> ReviewBlindSealed.
        let blind_markdown = format!(
            "# Phase AK2 Review\n\n## Independent Findings\n- Finding 1\n\n{BLIND_SEAL_MARKER}\n"
        );
        let review_path_for_blind = review_path.clone();
        let blind_md_for_runner = blind_markdown.clone();
        let ok_blind_runner = FnRunner::new(move |_prog, _args, _cwd| {
            if let Some(parent) = review_path_for_blind.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&review_path_for_blind, &blind_md_for_runner).unwrap();
            Ok(CommandOutput {
                status_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        });
        let seal = execute_review_blind(
            repo_root,
            &orrery_dir,
            &review_path,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-blind", &[]),
            &ok_blind_runner,
        )
        .unwrap();
        assert!(seal.verified);
        assert_eq!(
            load_lifecycle_state(&orrery_dir).unwrap().stage,
            LifecycleStage::ReviewBlindSealed
        );

        // 3. Failing contract review command rolls back to ReviewBlindSealed.
        let contract_err = execute_review_contract(
            repo_root,
            &orrery_dir,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-contract", &[]),
            &failing_runner,
        )
        .unwrap_err();
        assert!(matches!(contract_err, Error::Engine { .. }));
        let after_failed_contract = load_lifecycle_state(&orrery_dir).unwrap();
        assert_eq!(
            after_failed_contract.stage,
            LifecycleStage::ReviewBlindSealed
        );
        assert!(after_failed_contract.blind_seal.as_ref().unwrap().verified);

        // 4. Retrying contract review with a succeeding command transitions to Gate2AwaitingTriage.
        let review_path_for_contract = review_path.clone();
        let ok_contract_runner = FnRunner::new(move |_prog, _args, _cwd| {
            let mut content = std::fs::read_to_string(&review_path_for_contract).unwrap();
            content.push_str(
                "\n## Finding Triage Cards\n\n### Card 1 — Retry succeeded\n- **Class:** bug\n- **Location:** `src/lib.rs:1`\n- **Recommended disposition:** [next-phase] — fix\n",
            );
            std::fs::write(&review_path_for_contract, content).unwrap();
            Ok(CommandOutput {
                status_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        });
        let final_state = execute_review_contract(
            repo_root,
            &orrery_dir,
            DEFAULT_PLAN_REVIEW_MODEL,
            RoleTierPolicy::default(),
            ("agy-contract", &[]),
            &ok_contract_runner,
        )
        .unwrap();
        assert_eq!(final_state.stage, LifecycleStage::Gate2AwaitingTriage);
        assert_eq!(final_state.triage_findings.len(), 1);
        assert_eq!(
            final_state.triage_findings[0].recommended,
            FindingDisposition::NextPhase
        );
    }

    #[test]
    fn stage_phase_enforces_gate1_sha256_and_passes_relative_plan_paths() {
        let dir = TempDir::new().unwrap();
        let repo_root = dir.path();
        let orrery_dir = repo_root.join(".orrery");
        write_file(repo_root, "src/lib.rs", "// existing\n");
        let custom_plan = repo_root.join("docs/custom.md");
        write_file(repo_root, "docs/custom.md", &valid_plan_markdown());

        let noop = MockRunner::new(0, "ok", "");
        let (_, _, prepared) = prepare_gate1(repo_root, &orrery_dir, &custom_plan, &noop).unwrap();
        assert_eq!(prepared.stage, LifecycleStage::Gate1AwaitingApproval);
        assert!(prepared.gate1_plan_sha256.is_some());
        approve_gate1(&orrery_dir).unwrap();

        // (a) Editing the plan after approve_gate1 fails with lifecycle.gate1_plan_sha256 and zero commands.
        let mut edited = valid_plan_markdown();
        edited.push_str("\n<!-- post-approval edit -->\n");
        std::fs::write(&custom_plan, edited).unwrap();

        let tampered_runner = MockRunner::new(0, "ok", "");
        let sha_err = stage_phase(
            repo_root,
            &orrery_dir,
            &custom_plan,
            "### STEP ",
            &tampered_runner,
        )
        .unwrap_err();
        assert!(matches!(
            sha_err,
            Error::Validation { ref field, .. } if field == "lifecycle.gate1_plan_sha256"
        ));
        assert!(tampered_runner.recorded_calls().is_empty());

        // (b) Re-prepare + approve -> valid stage_phase passes relative docs/custom.md and resets gate1 flags.
        prepare_gate1(repo_root, &orrery_dir, &custom_plan, &noop).unwrap();
        approve_gate1(&orrery_dir).unwrap();

        let stage_runner = MockRunner::new(0, "ok", "");
        let report = stage_phase(
            repo_root,
            &orrery_dir,
            &custom_plan,
            "### STEP ",
            &stage_runner,
        )
        .unwrap();
        assert_eq!(report.phase_id, "AK");
        assert_eq!(report.commands_run.len(), 4);

        let calls = stage_runner.recorded_calls();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[0].0, "neb");
        assert_eq!(calls[0].1[4], "docs/custom.md");
        assert_eq!(calls[1].0, "scripts/phased-step.sh");
        assert_eq!(
            calls[1].1,
            vec![
                "new-phase".to_string(),
                "--plan".to_string(),
                "docs/custom.md".to_string(),
            ]
        );
        assert_eq!(calls[2].0, "orrery");
        assert_eq!(
            calls[2].1,
            vec![
                "ingest".to_string(),
                "docs/custom.md".to_string(),
                "--marker".to_string(),
                "### STEP ".to_string(),
            ]
        );
        assert_eq!(calls[3].0, "orrery");
        for (_, args) in &calls[0..3] {
            assert!(
                !args
                    .iter()
                    .any(|a| a == &custom_plan.to_string_lossy().into_owned()),
                "staging commands must pass relative plan path, not absolute: {args:?}"
            );
        }

        let staged_state = load_lifecycle_state(&orrery_dir).unwrap();
        assert_eq!(staged_state.stage, LifecycleStage::Staged);
        assert!(!staged_state.gate1_approved);
        assert!(staged_state.gate1_plan_sha256.is_none());

        // (c) Calling stage_phase again from Staged or Complete fails with Error::Validation and zero commands.
        let restage_runner = MockRunner::new(0, "ok", "");
        let staged_err = stage_phase(
            repo_root,
            &orrery_dir,
            &custom_plan,
            "### STEP ",
            &restage_runner,
        )
        .unwrap_err();
        assert!(matches!(
            staged_err,
            Error::Validation { ref field, .. } if field == "lifecycle.stage"
        ));
        assert!(restage_runner.recorded_calls().is_empty());

        let complete_state = LifecycleState {
            stage: LifecycleStage::Complete,
            gate1_approved: true,
            ..LifecycleState::default()
        };
        save_lifecycle_state(&orrery_dir, &complete_state).unwrap();
        let complete_err = stage_phase(
            repo_root,
            &orrery_dir,
            &custom_plan,
            "### STEP ",
            &restage_runner,
        )
        .unwrap_err();
        assert!(matches!(
            complete_err,
            Error::Validation { ref field, .. } if field == "lifecycle.stage"
        ));
        assert!(restage_runner.recorded_calls().is_empty());

        // (d) Legacy TOML without gate1_plan_sha256 deserializes cleanly with None.
        let legacy_toml = r#"
phase_id = "AK"
stage = "Gate1AwaitingApproval"
gate1_approved = true
updated_at = "2026-01-01T00:00:00Z"
"#;
        let legacy: LifecycleState = toml::from_str(legacy_toml).unwrap();
        assert_eq!(legacy.phase_id, "AK");
        assert_eq!(legacy.stage, LifecycleStage::Gate1AwaitingApproval);
        assert!(legacy.gate1_approved);
        assert!(legacy.gate1_plan_sha256.is_none());
    }

    #[test]
    fn apply_gate2_triage_uses_neb_bug_json_plus_status_and_is_idempotent_on_retry() {
        let dir = TempDir::new().unwrap();
        let repo_root = dir.path();
        let orrery_dir = repo_root.join(".orrery");

        let state = LifecycleState {
            phase_id: "AK2".into(),
            stage: LifecycleStage::Gate2AwaitingTriage,
            gate1_approved: true,
            gate1_plan_sha256: Some("abc123".into()),
            triage_findings: vec![
                TriageFinding {
                    card_id: "card-1".into(),
                    title: "-m flag ignored".into(),
                    class: "bug".into(),
                    location: "src/cli.rs:12".into(),
                    recommended: FindingDisposition::NextPhase,
                    decision: None,
                },
                TriageFinding {
                    card_id: "card-2".into(),
                    title: "Clean up helper".into(),
                    class: "refactor".into(),
                    location: "src/lib.rs:44".into(),
                    recommended: FindingDisposition::Backlog,
                    decision: None,
                },
            ],
            ..LifecycleState::default()
        };
        save_lifecycle_state(&orrery_dir, &state).unwrap();

        let decisions = vec![
            FindingDecision {
                card_id: "card-1".into(),
                disposition: FindingDisposition::NextPhase,
            },
            FindingDecision {
                card_id: "card-2".into(),
                disposition: FindingDisposition::Backlog,
            },
        ];

        // (a) & (b) First attempt succeeds on card-1 (flat {"id": ...}) and fails on card-2.
        let attempt1_runner = FnRunner::new(move |prog, args, _cwd| {
            if prog == "neb" && args.iter().any(|a| a == "bug") {
                if args.iter().any(|a| a == "-m flag ignored") {
                    return Ok(CommandOutput {
                        status_code: 0,
                        stdout: r#"{"id":"BUG-0101"}"#.into(),
                        stderr: String::new(),
                    });
                }
                return Ok(CommandOutput {
                    status_code: 1,
                    stdout: String::new(),
                    stderr: "transient tracker lock".into(),
                });
            }
            Ok(CommandOutput {
                status_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        });

        let partial_err =
            apply_gate2_triage(repo_root, &orrery_dir, &decisions, &attempt1_runner).unwrap_err();
        assert!(matches!(partial_err, Error::Engine { .. }));

        let root_str = repo_root.to_string_lossy().into_owned();
        let calls1 = attempt1_runner.recorded_calls();
        assert_eq!(calls1.len(), 3);
        assert_eq!(calls1[0].0, "neb");
        assert_eq!(
            calls1[0].1,
            vec![
                "--root".to_string(),
                root_str.clone(),
                "bug".to_string(),
                "--json".to_string(),
                "--".to_string(),
                "-m flag ignored".to_string(),
            ]
        );
        assert!(!calls1[0].1.iter().any(|a| a == "--status"));
        assert_eq!(calls1[1].0, "neb");
        assert_eq!(
            calls1[1].1,
            vec![
                "--root".to_string(),
                root_str.clone(),
                "status".to_string(),
                "BUG-0101".to_string(),
                "pending".to_string(),
            ]
        );

        // Card 1 is persisted as Some(NextPhase), card 2 is still None, stage remains Gate2AwaitingTriage.
        let mid_state = load_lifecycle_state(&orrery_dir).unwrap();
        assert_eq!(mid_state.stage, LifecycleStage::Gate2AwaitingTriage);
        assert_eq!(
            mid_state.triage_findings[0].decision,
            Some(FindingDisposition::NextPhase)
        );
        assert_eq!(mid_state.triage_findings[1].decision, None);

        // Changing card-1's already-applied disposition on retry fails with Error::Validation and zero commands.
        let conflicting = vec![
            FindingDecision {
                card_id: "card-1".into(),
                disposition: FindingDisposition::Drop,
            },
            FindingDecision {
                card_id: "card-2".into(),
                disposition: FindingDisposition::Backlog,
            },
        ];
        let conflict_runner = MockRunner::new(0, "ok", "");
        let conflict_err =
            apply_gate2_triage(repo_root, &orrery_dir, &conflicting, &conflict_runner).unwrap_err();
        assert!(matches!(
            conflict_err,
            Error::Validation { ref field, .. } if field == "lifecycle.triage_decisions"
        ));
        assert!(conflict_runner.recorded_calls().is_empty());

        // Retry with same decisions executes only card-2 (nested {"item": {"id": ...}}) without duplicating card-1.
        let attempt2_runner = FnRunner::new(move |prog, args, _cwd| {
            if prog == "neb" && args.iter().any(|a| a == "bug") {
                return Ok(CommandOutput {
                    status_code: 0,
                    stdout: r#"{"item":{"id":"BUG-0102"}}"#.into(),
                    stderr: String::new(),
                });
            }
            Ok(CommandOutput {
                status_code: 0,
                stdout: "ok".into(),
                stderr: String::new(),
            })
        });

        let report =
            apply_gate2_triage(repo_root, &orrery_dir, &decisions, &attempt2_runner).unwrap();
        assert_eq!(report.next_phase_count, 1);
        assert_eq!(report.backlog_count, 1);
        assert_eq!(report.dropped_count, 0);
        assert_eq!(report.commands_run.len(), 2);

        let calls2 = attempt2_runner.recorded_calls();
        assert_eq!(calls2.len(), 2);
        assert_eq!(calls2[0].0, "neb");
        assert_eq!(
            calls2[0].1,
            vec![
                "--root".to_string(),
                root_str.clone(),
                "bug".to_string(),
                "--phase".to_string(),
                "backlog".to_string(),
                "--json".to_string(),
                "--".to_string(),
                "Clean up helper".to_string(),
            ]
        );
        assert!(!calls2[0].1.iter().any(|a| a == "--status"));
        assert_eq!(calls2[1].0, "neb");
        assert_eq!(
            calls2[1].1,
            vec![
                "--root".to_string(),
                root_str,
                "status".to_string(),
                "BUG-0102".to_string(),
                "pending".to_string(),
            ]
        );

        // (c) Completion resets gate1_approved == false and gate1_plan_sha256 == None.
        let final_state = load_lifecycle_state(&orrery_dir).unwrap();
        assert_eq!(final_state.stage, LifecycleStage::Complete);
        assert!(!final_state.gate1_approved);
        assert!(final_state.gate1_plan_sha256.is_none());
        assert_eq!(
            final_state.triage_findings[0].decision,
            Some(FindingDisposition::NextPhase)
        );
        assert_eq!(
            final_state.triage_findings[1].decision,
            Some(FindingDisposition::Backlog)
        );
    }
}
