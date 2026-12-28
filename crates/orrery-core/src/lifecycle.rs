use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::config::{AgentBackend, AgentConfig};
use crate::plan::is_step_id;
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
        if matches_forbidden(path, forbidden_paths) {
            push_diag(
                diagnostics,
                Some(step_id),
                "step.allowed_file_forbidden",
                format!("ALLOWED_FILES entry matches Forbidden paths: {path}"),
            );
        }
        if !is_new && !is_glob_pattern(path) && !repo_root.join(path).exists() {
            push_diag(
                diagnostics,
                Some(step_id),
                "step.allowed_file_missing",
                format!("ALLOWED_FILES entry does not exist and is not marked (NEW): {path}"),
            );
        }
    }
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
            let val = strip_wrapping_backticks(rest);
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
            let val = strip_wrapping_backticks(rest);
            forbidden_paths = val
                .split(':')
                .map(strip_wrapping_backticks)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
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

    let mut drops: Vec<StepDrops> = Vec::new();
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
}
