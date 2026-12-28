use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::theme::{
    BUILTIN_THEME_NAME, MAX_THEME_FILE_BYTES, ThemeConfig, ThemeEntry, ThemeSource,
};
use crate::{Error, Result};

static ATOMIC_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub const MIN_STAGES: usize = 2;
pub const MAX_STAGES: usize = 15;
pub const MAX_STAGE_AGENTS: usize = 15;
pub const MAX_MAPPED_TOOL_NAME_LEN: usize = 64;
pub const AGENT_CLI_GUARDRAIL_NOTE: &str = "Guardrails: The MCP gatekeeper does not see a CLI's built-in tools. Guardrails are: workspace_mount, container isolation, memory/time limits, and whatever tool config the image ships.";

const EMBEDDED_SECRET_PATTERNS: [&str; 5] = ["sk-", "Bearer ", "AIza", "ghp_", "xox"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionMode {
    #[default]
    Run,
    Loop,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationMode {
    #[default]
    Auto,
    Agents,
    GateAndOperator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageConfig {
    pub role_id: String,
    #[serde(default)]
    pub agent_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HookEvent {
    StepStart,
    StepPass,
    StepRetry,
    Halt,
    StepDefer,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HookFailure {
    #[default]
    Halt,
    Warn,
    Defer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookConfig {
    pub tool: String,
    #[serde(default)]
    pub on_failure: HookFailure,
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub args: serde_json::Map<String, serde_json::Value>,
}

impl HookConfig {
    pub fn validate(&self, field: &str) -> Result<()> {
        validate_concrete_tool_ref(&self.tool, field)?;
        let args_field = format!("{}.args", field.strip_suffix(".tool").unwrap_or(field));
        validate_tool_args(&self.args, &args_field)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HooksConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_step_start: Option<HookConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_step_pass: Option<HookConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_step_retry: Option<HookConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_halt: Option<HookConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_step_defer: Option<HookConfig>,
}

impl HooksConfig {
    pub fn is_empty(&self) -> bool {
        self.on_step_start.is_none()
            && self.on_step_pass.is_none()
            && self.on_step_retry.is_none()
            && self.on_halt.is_none()
            && self.on_step_defer.is_none()
    }

    pub fn get(&self, event: HookEvent) -> Option<&HookConfig> {
        match event {
            HookEvent::StepStart => self.on_step_start.as_ref(),
            HookEvent::StepPass => self.on_step_pass.as_ref(),
            HookEvent::StepRetry => self.on_step_retry.as_ref(),
            HookEvent::Halt => self.on_halt.as_ref(),
            HookEvent::StepDefer => self.on_step_defer.as_ref(),
        }
    }

    pub fn set(&mut self, event: HookEvent, hook: HookConfig) {
        match event {
            HookEvent::StepStart => self.on_step_start = Some(hook),
            HookEvent::StepPass => self.on_step_pass = Some(hook),
            HookEvent::StepRetry => self.on_step_retry = Some(hook),
            HookEvent::Halt => self.on_halt = Some(hook),
            HookEvent::StepDefer => self.on_step_defer = Some(hook),
        }
    }

    pub fn clear(&mut self, event: HookEvent) {
        match event {
            HookEvent::StepStart => self.on_step_start = None,
            HookEvent::StepPass => self.on_step_pass = None,
            HookEvent::StepRetry => self.on_step_retry = None,
            HookEvent::Halt => self.on_halt = None,
            HookEvent::StepDefer => self.on_step_defer = None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(hook) = &self.on_step_start {
            hook.validate("hooks.on_step_start.tool")?;
        }
        if let Some(hook) = &self.on_step_pass {
            hook.validate("hooks.on_step_pass.tool")?;
        }
        if let Some(hook) = &self.on_step_retry {
            hook.validate("hooks.on_step_retry.tool")?;
        }
        if let Some(hook) = &self.on_halt {
            hook.validate("hooks.on_halt.tool")?;
        }
        if let Some(hook) = &self.on_step_defer {
            hook.validate("hooks.on_step_defer.tool")?;
        }
        for (field, hook) in [
            ("hooks.on_step_pass.on_failure", &self.on_step_pass),
            ("hooks.on_step_retry.on_failure", &self.on_step_retry),
            ("hooks.on_halt.on_failure", &self.on_halt),
            ("hooks.on_step_defer.on_failure", &self.on_step_defer),
        ] {
            if let Some(hook) = hook
                && hook.on_failure == HookFailure::Defer
            {
                return Err(Error::Validation {
                    field: field.to_string(),
                    message: "Defer is only valid for on_step_start".to_string(),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warning {
    pub code: String,
    pub message: String,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RuntimeLimits {
    pub max_tool_calls: usize,
    pub model_idle_timeout_secs: u64,
    pub mcp_call_timeout_secs: u64,
    pub live_stream_ring_capacity: usize,
    pub live_stream_max_file_bytes: u64,
    pub live_stream_max_files: usize,
    pub max_deferred_steps: usize,
}

impl Default for RuntimeLimits {
    fn default() -> Self {
        Self {
            max_tool_calls: 50,
            model_idle_timeout_secs: 300,
            mcp_call_timeout_secs: 600,
            live_stream_ring_capacity: 2_000,
            live_stream_max_file_bytes: 10 * 1024 * 1024,
            live_stream_max_files: 3,
            max_deferred_steps: 0,
        }
    }
}

impl RuntimeLimits {
    pub fn validate(&self) -> Result<()> {
        if !(1..=1000).contains(&self.max_tool_calls) {
            return Err(Error::Validation {
                field: "limits.max_tool_calls".to_string(),
                message: "max_tool_calls must be in 1..=1000".to_string(),
            });
        }
        if !(1..=86_400).contains(&self.model_idle_timeout_secs) {
            return Err(Error::Validation {
                field: "limits.model_idle_timeout_secs".to_string(),
                message: "model_idle_timeout_secs must be in 1..=86_400".to_string(),
            });
        }
        if !(1..=86_400).contains(&self.mcp_call_timeout_secs) {
            return Err(Error::Validation {
                field: "limits.mcp_call_timeout_secs".to_string(),
                message: "mcp_call_timeout_secs must be in 1..=86_400".to_string(),
            });
        }
        if self.live_stream_ring_capacity < 1 {
            return Err(Error::Validation {
                field: "limits.live_stream_ring_capacity".to_string(),
                message: "live_stream_ring_capacity must be >= 1".to_string(),
            });
        }
        if self.live_stream_max_file_bytes < 4096 {
            return Err(Error::Validation {
                field: "limits.live_stream_max_file_bytes".to_string(),
                message: "live_stream_max_file_bytes must be >= 4096".to_string(),
            });
        }
        if !(1..=10).contains(&self.live_stream_max_files) {
            return Err(Error::Validation {
                field: "limits.live_stream_max_files".to_string(),
                message: "live_stream_max_files must be in 1..=10".to_string(),
            });
        }
        Ok(())
    }

    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetriesExhausted {
    #[default]
    AwaitOperator,
    Defer,
}

fn is_default_retries_exhausted(value: &RetriesExhausted) -> bool {
    *value == RetriesExhausted::AwaitOperator
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    pub project_name: String,
    pub plan_path: PathBuf,
    pub step_marker: String,
    pub execution_mode: ExecutionMode,
    pub cycle_count: usize,
    pub max_concurrent_agents: usize,
    pub max_step_retries: usize,
    pub validation_mode: ValidationMode,
    #[serde(default, skip_serializing_if = "is_default_retries_exhausted")]
    pub on_retries_exhausted: RetriesExhausted,
    #[serde(default)]
    pub gate_tools: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gate_args: BTreeMap<String, serde_json::Map<String, serde_json::Value>>,
    pub stages: Vec<StageConfig>,
    #[serde(default, skip_serializing_if = "HooksConfig::is_empty")]
    pub hooks: HooksConfig,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inference: Vec<InferenceConfig>,
    #[serde(default, skip_serializing_if = "RuntimeLimits::is_default")]
    pub limits: RuntimeLimits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
}

pub const SETTABLE_KEYS: [&str; 12] = [
    "validation_mode",
    "max_step_retries",
    "max_concurrent_agents",
    "on_retries_exhausted",
    "limits.max_tool_calls",
    "limits.model_idle_timeout_secs",
    "limits.mcp_call_timeout_secs",
    "limits.live_stream_ring_capacity",
    "limits.live_stream_max_file_bytes",
    "limits.live_stream_max_files",
    "limits.max_deferred_steps",
    "theme",
];

impl ProjectConfig {
    pub fn default_template(project_name: impl Into<String>) -> Self {
        Self {
            project_name: project_name.into(),
            plan_path: PathBuf::from("STEPPED_IMPLEMENTATION_PLAN.md"),
            step_marker: "## Step ".to_string(),
            execution_mode: ExecutionMode::Run,
            cycle_count: 0,
            max_concurrent_agents: 2,
            max_step_retries: 3,
            validation_mode: ValidationMode::Auto,
            on_retries_exhausted: RetriesExhausted::AwaitOperator,
            gate_tools: Vec::new(),
            gate_args: BTreeMap::new(),
            stages: vec![
                StageConfig {
                    role_id: "orchestrator".to_string(),
                    agent_ids: Vec::new(),
                },
                StageConfig {
                    role_id: "coder".to_string(),
                    agent_ids: Vec::new(),
                },
                StageConfig {
                    role_id: "validator".to_string(),
                    agent_ids: Vec::new(),
                },
            ],
            hooks: HooksConfig::default(),
            inference: Vec::new(),
            limits: RuntimeLimits::default(),
            theme: None,
        }
    }

    pub fn effective_validation_mode(&self, roles: &[RoleConfig]) -> ValidationMode {
        match self.validation_mode {
            ValidationMode::Auto => {
                let has_validator = self.stages.iter().any(|stage| {
                    roles
                        .iter()
                        .find(|r| r.role_id == stage.role_id)
                        .is_some_and(RoleConfig::is_validator)
                });
                if has_validator {
                    ValidationMode::Agents
                } else {
                    ValidationMode::GateAndOperator
                }
            }
            mode => mode,
        }
    }

    pub fn validate_staging(&self) -> Result<()> {
        if self.project_name.trim().is_empty() {
            return Err(Error::Validation {
                field: "project_name".to_string(),
                message: "project_name must not be empty".to_string(),
            });
        }

        if !(MIN_STAGES..=MAX_STAGES).contains(&self.stages.len()) {
            return Err(Error::Validation {
                field: "stages".to_string(),
                message: format!(
                    "stage count must be in {MIN_STAGES}..={MAX_STAGES}, got {}",
                    self.stages.len()
                ),
            });
        }

        if self.step_marker.trim().is_empty() {
            return Err(Error::Validation {
                field: "step_marker".to_string(),
                message: "step_marker must contain at least one non-whitespace character"
                    .to_string(),
            });
        }

        validate_safe_relative_path(&self.plan_path, "plan_path")?;

        if self.max_concurrent_agents < 1 {
            return Err(Error::Validation {
                field: "max_concurrent_agents".to_string(),
                message: "max_concurrent_agents must be >= 1".to_string(),
            });
        }

        for (idx, stage) in self.stages.iter().enumerate() {
            if stage.role_id.trim().is_empty() {
                return Err(Error::Validation {
                    field: format!("stages[{idx}].role_id"),
                    message: "role_id must not be empty".to_string(),
                });
            }
            if idx == 0 {
                if stage.agent_ids.len() > 1 {
                    return Err(Error::Validation {
                        field: "stages[0].agent_ids".to_string(),
                        message: format!(
                            "orchestrator stage 0 allows at most 1 agent, got {}",
                            stage.agent_ids.len()
                        ),
                    });
                }
            } else {
                if stage.role_id == "orchestrator" {
                    return Err(Error::Validation {
                        field: format!("stages[{idx}].role_id"),
                        message: "orchestrator role is only allowed at stage 0".to_string(),
                    });
                }
                if stage.agent_ids.len() > MAX_STAGE_AGENTS {
                    return Err(Error::Validation {
                        field: format!("stages[{idx}].agent_ids"),
                        message: format!(
                            "stage {idx} allows at most {MAX_STAGE_AGENTS} agents, got {}",
                            stage.agent_ids.len()
                        ),
                    });
                }
            }
            for agent_id in &stage.agent_ids {
                if agent_id.trim().is_empty() {
                    return Err(Error::Validation {
                        field: format!("stages[{idx}].agent_ids"),
                        message: "agent_id must not be empty".to_string(),
                    });
                }
            }
        }

        for (idx, tool_ref) in self.gate_tools.iter().enumerate() {
            validate_concrete_tool_ref(tool_ref, &format!("gate_tools[{idx}]"))?;
        }

        for (key, args) in &self.gate_args {
            let field = format!("gate_args.\"{key}\"");
            if !self.gate_tools.iter().any(|t| t == key) {
                return Err(Error::Validation {
                    field,
                    message: format!("no gate_tools entry '{key}'"),
                });
            }
            validate_tool_args(args, &field)?;
        }

        self.hooks.validate()?;
        self.limits.validate()?;

        for inf in &self.inference {
            inf.validate()?;
        }

        if let Some(ref theme) = self.theme {
            validate_config_file_id(theme, "theme")?;
        }

        Ok(())
    }

    pub fn validate(&self, roles: &[RoleConfig], agents: &[AgentConfig]) -> Result<Vec<Warning>> {
        self.validate_staging()?;

        for role in roles {
            role.validate()?;
        }
        for agent in agents {
            agent.validate()?;
        }

        let mut orchestrator_stages = Vec::new();
        let mut has_validator = false;

        for (idx, stage) in self.stages.iter().enumerate() {
            let role = roles
                .iter()
                .find(|r| r.role_id == stage.role_id)
                .ok_or_else(|| Error::Validation {
                    field: format!("stages[{idx}].role_id"),
                    message: format!("unknown role_id '{}'", stage.role_id),
                })?;

            if role.is_orchestrator() {
                orchestrator_stages.push(idx);
            }
            if role.is_validator() {
                has_validator = true;
            }

            for agent_id in &stage.agent_ids {
                if !agents.iter().any(|a| &a.agent_id == agent_id) {
                    return Err(Error::Validation {
                        field: format!("stages[{idx}].agent_ids"),
                        message: format!("unknown agent_id '{agent_id}'"),
                    });
                }
            }
        }

        if orchestrator_stages.as_slice() != [0] {
            return Err(Error::Validation {
                field: "stages".to_string(),
                message: format!(
                    "exactly one stage must have an orchestrator role and it must be stage 0 (found at {orchestrator_stages:?})"
                ),
            });
        }

        if self.validation_mode == ValidationMode::Agents && !has_validator {
            return Err(Error::Validation {
                field: "validation_mode".to_string(),
                message: "Agents validation mode requires at least one validator stage".to_string(),
            });
        }

        let mut warnings = Vec::new();
        let effective_mode = self.effective_validation_mode(roles);
        if effective_mode == ValidationMode::GateAndOperator && self.gate_tools.is_empty() {
            warnings.push(Warning {
                code: "EMPTY_GATE_TOOLS".to_string(),
                message:
                    "GateAndOperator validation mode has no gate_tools configured (operator-only validation)"
                        .to_string(),
            });
        }

        Ok(warnings)
    }

    pub fn validate_for_run(
        &self,
        roles: &[RoleConfig],
        agents: &[AgentConfig],
    ) -> Result<Vec<Warning>> {
        let warnings = self.validate(roles, agents)?;

        if self.stages[0].agent_ids.len() != 1 {
            return Err(Error::Validation {
                field: "stages[0].agent_ids".to_string(),
                message: "orchestrator stage 0 must have exactly 1 agent when running".to_string(),
            });
        }

        for (idx, stage) in self.stages.iter().enumerate().skip(1) {
            if stage.agent_ids.is_empty() || stage.agent_ids.len() > MAX_STAGE_AGENTS {
                return Err(Error::Validation {
                    field: format!("stages[{idx}].agent_ids"),
                    message: format!(
                        "stage {idx} must have 1..={MAX_STAGE_AGENTS} agents when running, got {}",
                        stage.agent_ids.len()
                    ),
                });
            }
        }

        Ok(warnings)
    }

    pub fn set_stage_count(&mut self, count: usize) -> Result<()> {
        if !(MIN_STAGES..=MAX_STAGES).contains(&count) {
            return Err(Error::Validation {
                field: "stages".to_string(),
                message: format!("stage count must be in {MIN_STAGES}..={MAX_STAGES}, got {count}"),
            });
        }

        let mut next = self.clone();
        if count > next.stages.len() {
            while next.stages.len() < count {
                next.stages.push(StageConfig {
                    role_id: "coder".to_string(),
                    agent_ids: Vec::new(),
                });
            }
        } else {
            next.stages.truncate(count);
        }

        next.validate_staging()?;
        *self = next;
        Ok(())
    }

    pub fn set_stage_role(&mut self, index: usize, role_id: impl Into<String>) -> Result<()> {
        if index >= self.stages.len() {
            return Err(Error::Validation {
                field: "stages".to_string(),
                message: format!(
                    "stage index {index} out of bounds (len {})",
                    self.stages.len()
                ),
            });
        }

        let mut next = self.clone();
        next.stages[index].role_id = role_id.into();
        next.validate_staging()?;
        *self = next;
        Ok(())
    }

    pub fn assign_agent(&mut self, index: usize, agent_id: impl Into<String>) -> Result<()> {
        if index >= self.stages.len() {
            return Err(Error::Validation {
                field: "stages".to_string(),
                message: format!(
                    "stage index {index} out of bounds (len {})",
                    self.stages.len()
                ),
            });
        }

        let mut next = self.clone();
        next.stages[index].agent_ids.push(agent_id.into());
        next.validate_staging()?;
        *self = next;
        Ok(())
    }

    pub fn replace_agent(
        &mut self,
        index: usize,
        slot: usize,
        agent_id: impl Into<String>,
    ) -> Result<()> {
        if index >= self.stages.len() {
            return Err(Error::Validation {
                field: "stages".to_string(),
                message: format!(
                    "stage index {index} out of bounds (len {})",
                    self.stages.len()
                ),
            });
        }
        let len = self.stages[index].agent_ids.len();
        if slot >= len {
            return Err(Error::Validation {
                field: format!("stages[{index}].agent_ids"),
                message: format!("slot {slot} out of bounds (len {len})"),
            });
        }

        let mut next = self.clone();
        next.stages[index].agent_ids[slot] = agent_id.into();
        next.validate_staging()?;
        *self = next;
        Ok(())
    }

    pub fn remove_agent(&mut self, index: usize, agent_id: &str) -> Result<()> {
        if index >= self.stages.len() {
            return Err(Error::Validation {
                field: "stages".to_string(),
                message: format!(
                    "stage index {index} out of bounds (len {})",
                    self.stages.len()
                ),
            });
        }

        let mut next = self.clone();
        let pos = next.stages[index]
            .agent_ids
            .iter()
            .position(|id| id == agent_id)
            .ok_or_else(|| Error::Validation {
                field: format!("stages[{index}].agent_ids"),
                message: format!("agent '{agent_id}' is not assigned to stage {index}"),
            })?;
        next.stages[index].agent_ids.remove(pos);
        next.validate_staging()?;
        *self = next;
        Ok(())
    }

    pub fn clear_stage(&mut self, index: usize) -> Result<()> {
        if index >= self.stages.len() {
            return Err(Error::Validation {
                field: "stages".to_string(),
                message: format!(
                    "stage index {index} out of bounds (len {})",
                    self.stages.len()
                ),
            });
        }

        let mut next = self.clone();
        next.stages[index].agent_ids.clear();
        next.validate_staging()?;
        *self = next;
        Ok(())
    }

    pub fn set_field(&mut self, key: &str, value: &str) -> Result<()> {
        let bad_int = |k: &str| Error::Validation {
            field: k.to_string(),
            message: format!("expected a non-negative integer, got '{value}'"),
        };
        match key {
            "validation_mode" => {
                self.validation_mode = match value {
                    "auto" | "Auto" => ValidationMode::Auto,
                    "agents" | "Agents" => ValidationMode::Agents,
                    "gate-and-operator" | "GateAndOperator" => ValidationMode::GateAndOperator,
                    _ => {
                        return Err(Error::Validation {
                            field: "validation_mode".to_string(),
                            message: format!(
                                "expected auto, agents or gate-and-operator, got '{value}'"
                            ),
                        });
                    }
                };
            }
            "max_step_retries" => {
                self.max_step_retries = value.parse::<usize>().map_err(|_| bad_int(key))?;
            }
            "max_concurrent_agents" => {
                self.max_concurrent_agents = value.parse::<usize>().map_err(|_| bad_int(key))?;
            }
            "on_retries_exhausted" => {
                self.on_retries_exhausted = match value {
                    "await-operator" | "AwaitOperator" => RetriesExhausted::AwaitOperator,
                    "defer" | "Defer" => RetriesExhausted::Defer,
                    _ => {
                        return Err(Error::Validation {
                            field: "on_retries_exhausted".to_string(),
                            message: format!("expected await-operator or defer, got '{value}'"),
                        });
                    }
                };
            }
            "limits.max_tool_calls" => {
                self.limits.max_tool_calls = value.parse::<usize>().map_err(|_| bad_int(key))?;
            }
            "limits.model_idle_timeout_secs" => {
                self.limits.model_idle_timeout_secs =
                    value.parse::<u64>().map_err(|_| bad_int(key))?;
            }
            "limits.mcp_call_timeout_secs" => {
                self.limits.mcp_call_timeout_secs =
                    value.parse::<u64>().map_err(|_| bad_int(key))?;
            }
            "limits.live_stream_ring_capacity" => {
                self.limits.live_stream_ring_capacity =
                    value.parse::<usize>().map_err(|_| bad_int(key))?;
            }
            "limits.live_stream_max_file_bytes" => {
                self.limits.live_stream_max_file_bytes =
                    value.parse::<u64>().map_err(|_| bad_int(key))?;
            }
            "limits.live_stream_max_files" => {
                self.limits.live_stream_max_files =
                    value.parse::<usize>().map_err(|_| bad_int(key))?;
            }
            "limits.max_deferred_steps" => {
                self.limits.max_deferred_steps =
                    value.parse::<usize>().map_err(|_| bad_int(key))?;
            }
            "theme" => {
                if value == BUILTIN_THEME_NAME {
                    self.theme = None;
                } else {
                    validate_config_file_id(value, "theme")?;
                    self.theme = Some(value.to_string());
                }
            }
            _ => {
                return Err(Error::Validation {
                    field: "config".to_string(),
                    message: format!(
                        "unknown key '{key}'; settable keys: {}",
                        SETTABLE_KEYS.join(", ")
                    ),
                });
            }
        }
        self.validate_staging()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_marker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_mode: Option<ExecutionMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycle_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrent_agents: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_step_retries: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation_mode: Option<ValidationMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_retries_exhausted: Option<RetriesExhausted>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_args: Option<BTreeMap<String, serde_json::Map<String, serde_json::Value>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stages: Option<Vec<StageConfig>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks: Option<HooksConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<RuntimeLimits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub role_skills: BTreeMap<String, Vec<String>>,
}

const DEFAULT_ROLE_IDS: [&str; 3] = ["orchestrator", "coder", "validator"];
const RESERVED_ROLE_IDS: [&str; 2] = ["__orrery_hooks", "__orrery_gate"];

impl ProjectProfile {
    pub fn from_project(cfg: &ProjectConfig, roles: &[RoleConfig]) -> Self {
        let role_skills = roles
            .iter()
            .filter(|r| !r.skills.is_empty() && DEFAULT_ROLE_IDS.contains(&r.role_id.as_str()))
            .map(|r| (r.role_id.clone(), r.skills.clone()))
            .collect();
        Self {
            step_marker: Some(cfg.step_marker.clone()),
            execution_mode: Some(cfg.execution_mode),
            cycle_count: Some(cfg.cycle_count),
            max_concurrent_agents: Some(cfg.max_concurrent_agents),
            max_step_retries: Some(cfg.max_step_retries),
            validation_mode: Some(cfg.validation_mode),
            on_retries_exhausted: Some(cfg.on_retries_exhausted),
            gate_tools: Some(cfg.gate_tools.clone()),
            gate_args: Some(cfg.gate_args.clone()),
            stages: Some(cfg.stages.clone()),
            hooks: Some(cfg.hooks.clone()),
            limits: Some(cfg.limits.clone()),
            theme: cfg.theme.clone(),
            role_skills,
        }
    }

    pub fn apply(&self, cfg: &mut ProjectConfig) {
        if let Some(v) = &self.step_marker {
            cfg.step_marker = v.clone();
        }
        if let Some(v) = self.execution_mode {
            cfg.execution_mode = v;
        }
        if let Some(v) = self.cycle_count {
            cfg.cycle_count = v;
        }
        if let Some(v) = self.max_concurrent_agents {
            cfg.max_concurrent_agents = v;
        }
        if let Some(v) = self.max_step_retries {
            cfg.max_step_retries = v;
        }
        if let Some(v) = self.validation_mode {
            cfg.validation_mode = v;
        }
        if let Some(v) = self.on_retries_exhausted {
            cfg.on_retries_exhausted = v;
        }
        if let Some(v) = &self.gate_tools {
            cfg.gate_tools = v.clone();
        }
        if let Some(v) = &self.gate_args {
            cfg.gate_args = v.clone();
        }
        if let Some(v) = &self.stages {
            cfg.stages = v.clone();
        }
        if let Some(v) = &self.hooks {
            cfg.hooks = v.clone();
        }
        if let Some(v) = &self.limits {
            cfg.limits = v.clone();
        }
        if let Some(v) = &self.theme {
            cfg.theme = if v == BUILTIN_THEME_NAME {
                None
            } else {
                Some(v.clone())
            };
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoleKind {
    Orchestrator,
    Implementer,
    Validator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleConfig {
    pub role_id: String,
    pub display_name: String,
    pub kind: RoleKind,
    pub rules_file: String,
    #[serde(default)]
    pub allowed_mcp_tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
}

impl RoleConfig {
    pub fn is_orchestrator(&self) -> bool {
        self.kind == RoleKind::Orchestrator
    }

    pub fn is_validator(&self) -> bool {
        self.kind == RoleKind::Validator
    }

    pub fn is_implementer(&self) -> bool {
        self.kind == RoleKind::Implementer
    }

    pub fn is_writer(&self, servers: &[McpServerConfig], stage_agents: &[AgentConfig]) -> bool {
        if stage_agents.iter().any(|agent| {
            matches!(
                agent.backend,
                AgentBackend::AgentCli {
                    workspace_mount: WorkspaceMount::ReadWrite,
                    ..
                }
            )
        }) {
            return true;
        }

        for server in servers {
            for write_tool in &server.write_tools {
                let exact = format!("{}:{}", server.server_id, write_tool.tool);
                let wildcard = format!("{}:*", server.server_id);
                if self
                    .allowed_mcp_tools
                    .iter()
                    .any(|allowed| allowed == &exact || allowed == &wildcard)
                {
                    return true;
                }
            }
        }

        false
    }

    pub fn validate(&self) -> Result<()> {
        check_no_embedded_secret("role_id", &self.role_id)?;
        validate_config_file_id(&self.role_id, "role_id")?;
        if self.role_id.trim().is_empty() {
            return Err(Error::Validation {
                field: "role_id".to_string(),
                message: "role_id must not be empty".to_string(),
            });
        }
        if RESERVED_ROLE_IDS.contains(&self.role_id.as_str()) {
            return Err(Error::Validation {
                field: "role_id".to_string(),
                message: format!("role_id '{}' is reserved for the engine", self.role_id),
            });
        }
        if self.display_name.trim().is_empty() {
            return Err(Error::Validation {
                field: "display_name".to_string(),
                message: "display_name must not be empty".to_string(),
            });
        }
        check_no_embedded_secret("display_name", &self.display_name)?;
        check_no_embedded_secret("rules_file", &self.rules_file)?;
        validate_safe_relative_path(Path::new(&self.rules_file), "rules_file")?;

        for (idx, pattern) in self.allowed_mcp_tools.iter().enumerate() {
            let field = format!("allowed_mcp_tools[{idx}]");
            check_no_embedded_secret(&field, pattern)?;
            validate_role_tool_pattern(pattern, &field)?;
        }
        for (idx, name) in self.skills.iter().enumerate() {
            let field = format!("skills[{idx}]");
            check_no_embedded_secret(&field, name)?;
            validate_config_file_id(name, &field)?;
            if self.skills[..idx].contains(name) {
                return Err(Error::Validation {
                    field,
                    message: format!("duplicate skill '{name}'"),
                });
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceMount {
    #[default]
    None,
    ReadOnly,
    ReadWrite,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum AgentBackend {
    LocalModel {
        inference_id: String,
        model: String,
        temperature: f64,
        max_context_tokens: usize,
    },
    AgentCli {
        image: String,
        command: Vec<String>,
        workspace_mount: WorkspaceMount,
        memory_limit_mb: u64,
        timeout_secs: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keychain_service: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keychain_account: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        secret_env: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cargo_cache_dir: Option<PathBuf>,
    },
    CloudApi {
        endpoint_url: String,
        model: String,
        temperature: f64,
        max_context_tokens: usize,
        keychain_service: String,
        keychain_account: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentConfig {
    pub agent_id: String,
    pub display_name: String,
    pub backend: AgentBackend,
}

impl AgentConfig {
    pub fn validate_no_embedded_secrets(&self) -> Result<()> {
        check_no_embedded_secret("agent_id", &self.agent_id)?;
        check_no_embedded_secret("display_name", &self.display_name)?;

        match &self.backend {
            AgentBackend::LocalModel {
                inference_id,
                model,
                ..
            } => {
                check_no_embedded_secret("backend.inference_id", inference_id)?;
                check_no_embedded_secret("backend.model", model)?;
            }
            AgentBackend::AgentCli {
                image,
                command,
                keychain_service,
                keychain_account,
                secret_env,
                cargo_cache_dir,
                ..
            } => {
                check_no_embedded_secret("backend.image", image)?;
                for (idx, arg) in command.iter().enumerate() {
                    check_no_embedded_secret(&format!("backend.command[{idx}]"), arg)?;
                }
                if let Some(val) = keychain_service {
                    check_no_embedded_secret("backend.keychain_service", val)?;
                }
                if let Some(val) = keychain_account {
                    check_no_embedded_secret("backend.keychain_account", val)?;
                }
                if let Some(val) = secret_env {
                    check_no_embedded_secret("backend.secret_env", val)?;
                }
                if let Some(path) = cargo_cache_dir {
                    check_no_embedded_secret("backend.cargo_cache_dir", &path.to_string_lossy())?;
                }
            }
            AgentBackend::CloudApi {
                endpoint_url,
                model,
                keychain_service,
                keychain_account,
                ..
            } => {
                check_no_embedded_secret("backend.endpoint_url", endpoint_url)?;
                check_no_embedded_secret("backend.model", model)?;
                check_no_embedded_secret("backend.keychain_service", keychain_service)?;
                check_no_embedded_secret("backend.keychain_account", keychain_account)?;
            }
        }

        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        validate_config_file_id(&self.agent_id, "agent_id")?;
        self.validate_no_embedded_secrets()?;

        if self.agent_id.trim().is_empty() {
            return Err(Error::Validation {
                field: "agent_id".to_string(),
                message: "agent_id must not be empty".to_string(),
            });
        }
        if self.display_name.trim().is_empty() {
            return Err(Error::Validation {
                field: "display_name".to_string(),
                message: "display_name must not be empty".to_string(),
            });
        }

        match &self.backend {
            AgentBackend::LocalModel {
                inference_id,
                model,
                temperature,
                max_context_tokens,
            } => {
                if inference_id.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "backend.inference_id".to_string(),
                        message: "inference_id must not be empty".to_string(),
                    });
                }
                if model.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "backend.model".to_string(),
                        message: "model must not be empty".to_string(),
                    });
                }
                if !temperature.is_finite() {
                    return Err(Error::Validation {
                        field: "backend.temperature".to_string(),
                        message: "temperature must be finite".to_string(),
                    });
                }
                if *max_context_tokens == 0 {
                    return Err(Error::Validation {
                        field: "backend.max_context_tokens".to_string(),
                        message: "max_context_tokens must be > 0".to_string(),
                    });
                }
            }
            AgentBackend::AgentCli {
                image,
                command,
                memory_limit_mb,
                timeout_secs,
                keychain_service,
                keychain_account,
                secret_env,
                cargo_cache_dir,
                ..
            } => {
                validate_container_image(image, "backend.image")?;
                if command.is_empty() || command.iter().any(|c| c.trim().is_empty()) {
                    return Err(Error::Validation {
                        field: "backend.command".to_string(),
                        message: "command must be non-empty".to_string(),
                    });
                }
                if *memory_limit_mb == 0 {
                    return Err(Error::Validation {
                        field: "backend.memory_limit_mb".to_string(),
                        message: "memory_limit_mb must be > 0".to_string(),
                    });
                }
                if *timeout_secs == 0 {
                    return Err(Error::Validation {
                        field: "backend.timeout_secs".to_string(),
                        message: "timeout_secs must be > 0".to_string(),
                    });
                }
                let secret_fields = [
                    keychain_service.as_deref(),
                    keychain_account.as_deref(),
                    secret_env.as_deref(),
                ];
                let present_count = secret_fields.iter().filter(|f| f.is_some()).count();
                if present_count != 0 && present_count != 3 {
                    return Err(Error::Validation {
                        field: "backend.secret_env".to_string(),
                        message: "keychain_service, keychain_account, and secret_env must all be set together or all omitted".to_string(),
                    });
                }
                if present_count == 3
                    && secret_fields
                        .iter()
                        .any(|f| f.is_none_or(|s| s.trim().is_empty()))
                {
                    return Err(Error::Validation {
                        field: "backend.secret_env".to_string(),
                        message:
                            "keychain_service, keychain_account, and secret_env must not be empty"
                                .to_string(),
                    });
                }
                if let Some(env_name) = secret_env
                    && env_name
                        .chars()
                        .any(|c| c == '=' || c == '\0' || c.is_whitespace())
                {
                    return Err(Error::Validation {
                        field: "backend.secret_env".to_string(),
                        message: "secret_env must not contain '=', NUL, or whitespace".to_string(),
                    });
                }
                if let Some(cache_dir) = cargo_cache_dir {
                    validate_cargo_cache_dir(cache_dir)?;
                }
            }
            AgentBackend::CloudApi {
                endpoint_url,
                model,
                temperature,
                max_context_tokens,
                keychain_service,
                keychain_account,
            } => {
                if endpoint_url.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "backend.endpoint_url".to_string(),
                        message: "endpoint_url must not be empty".to_string(),
                    });
                }
                let rest = endpoint_url
                    .strip_prefix("http://")
                    .or_else(|| endpoint_url.strip_prefix("https://"));
                if rest.is_none_or(|r| r.trim().is_empty()) {
                    return Err(Error::Validation {
                        field: "backend.endpoint_url".to_string(),
                        message: "endpoint_url must start with http:// or https://".to_string(),
                    });
                }
                if model.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "backend.model".to_string(),
                        message: "model must not be empty".to_string(),
                    });
                }
                if !temperature.is_finite() {
                    return Err(Error::Validation {
                        field: "backend.temperature".to_string(),
                        message: "temperature must be finite".to_string(),
                    });
                }
                if *max_context_tokens == 0 {
                    return Err(Error::Validation {
                        field: "backend.max_context_tokens".to_string(),
                        message: "max_context_tokens must be > 0".to_string(),
                    });
                }
                if keychain_service.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "backend.keychain_service".to_string(),
                        message: "keychain_service must not be empty".to_string(),
                    });
                }
                if keychain_account.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "backend.keychain_account".to_string(),
                        message: "keychain_account must not be empty".to_string(),
                    });
                }
            }
        }

        Ok(())
    }
}

fn validate_cargo_cache_dir(path: &Path) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Err(Error::Validation {
            field: "backend.cargo_cache_dir".to_string(),
            message: "cargo_cache_dir must not be empty".to_string(),
        });
    }
    let Some(path_str) = path.to_str() else {
        return Err(Error::Validation {
            field: "backend.cargo_cache_dir".to_string(),
            message: "cargo_cache_dir must be valid UTF-8".to_string(),
        });
    };
    if path_str.contains(':') {
        return Err(Error::Validation {
            field: "backend.cargo_cache_dir".to_string(),
            message: "cargo_cache_dir must not contain ':'".to_string(),
        });
    }
    if path_str.chars().any(char::is_control) {
        return Err(Error::Validation {
            field: "backend.cargo_cache_dir".to_string(),
            message: "cargo_cache_dir must not contain control characters".to_string(),
        });
    }
    if !path.is_absolute() {
        return Err(Error::Validation {
            field: "backend.cargo_cache_dir".to_string(),
            message: "cargo_cache_dir must be an absolute path".to_string(),
        });
    }
    let mut normal_components = Vec::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                return Err(Error::Validation {
                    field: "backend.cargo_cache_dir".to_string(),
                    message: "cargo_cache_dir must not contain '..'".to_string(),
                });
            }
            Component::Normal(part) => normal_components.push(part),
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    let Some(first) = normal_components.first() else {
        return Err(Error::Validation {
            field: "backend.cargo_cache_dir".to_string(),
            message: "cargo_cache_dir must not be the filesystem root".to_string(),
        });
    };
    const FORBIDDEN_TOP_LEVEL: [&str; 13] = [
        "etc", "usr", "var", "boot", "proc", "sys", "dev", "root", "bin", "sbin", "lib", "lib64",
        "run",
    ];
    if let Some(first_str) = first.to_str() {
        if FORBIDDEN_TOP_LEVEL.contains(&first_str) {
            return Err(Error::Validation {
                field: "backend.cargo_cache_dir".to_string(),
                message: format!("cargo_cache_dir must not point under '/{first_str}'"),
            });
        }
        if first_str == "tmp" && normal_components.len() < 2 {
            return Err(Error::Validation {
                field: "backend.cargo_cache_dir".to_string(),
                message: "cargo_cache_dir must not be bare '/tmp'; use a subdirectory".to_string(),
            });
        }
        if first_str == "home" && normal_components.len() < 3 {
            return Err(Error::Validation {
                field: "backend.cargo_cache_dir".to_string(),
                message:
                    "cargo_cache_dir must not be '/home' or a user home root; use a subdirectory"
                        .to_string(),
            });
        }
    }
    if normal_components
        .iter()
        .any(|part| *part == OsStr::new(".ssh") || *part == OsStr::new(".gnupg"))
    {
        return Err(Error::Validation {
            field: "backend.cargo_cache_dir".to_string(),
            message: "cargo_cache_dir must not target '.ssh' or '.gnupg'".to_string(),
        });
    }
    Ok(())
}

pub(crate) fn resolve_and_prepare_cargo_cache_dir(path: &Path) -> Result<PathBuf> {
    validate_cargo_cache_dir(path)?;

    let mut current = PathBuf::new();
    let mut missing_suffix: Vec<&OsStr> = Vec::new();
    let mut hit_missing = false;

    for component in path.components() {
        match component {
            Component::RootDir => current.push(component.as_os_str()),
            Component::Prefix(prefix) => current.push(prefix.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(Error::Validation {
                    field: "backend.cargo_cache_dir".to_string(),
                    message: "cargo_cache_dir must not contain '..'".to_string(),
                });
            }
            Component::Normal(part) => {
                if hit_missing {
                    missing_suffix.push(part);
                    continue;
                }
                let candidate = current.join(part);
                match fs::symlink_metadata(&candidate) {
                    Ok(meta) => {
                        if meta.file_type().is_symlink() {
                            let target = fs::canonicalize(&candidate).map_err(|_| {
                                Error::Validation {
                                    field: "backend.cargo_cache_dir".to_string(),
                                    message: "cargo_cache_dir contains a dangling or unresolvable symlink".to_string(),
                                }
                            })?;
                            let target_meta =
                                fs::metadata(&target).map_err(|source| Error::Io {
                                    path: target.clone(),
                                    source,
                                })?;
                            if !target_meta.is_dir() {
                                return Err(Error::Validation {
                                    field: "backend.cargo_cache_dir".to_string(),
                                    message: "cargo_cache_dir symlink target is not a directory"
                                        .to_string(),
                                });
                            }
                            current = candidate;
                        } else if meta.file_type().is_dir() {
                            current = candidate;
                        } else {
                            return Err(Error::Validation {
                                field: "backend.cargo_cache_dir".to_string(),
                                message: "cargo_cache_dir ancestor is not a directory".to_string(),
                            });
                        }
                    }
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {
                        hit_missing = true;
                        missing_suffix.push(part);
                    }
                    Err(source) => {
                        return Err(Error::Io {
                            path: candidate,
                            source,
                        });
                    }
                }
            }
        }
    }

    let mut resolved_target = fs::canonicalize(&current).map_err(|source| Error::Io {
        path: current,
        source,
    })?;
    for part in missing_suffix {
        resolved_target.push(part);
    }

    validate_cargo_cache_dir(&resolved_target)?;

    fs::create_dir_all(&resolved_target).map_err(|source| Error::Io {
        path: resolved_target.clone(),
        source,
    })?;

    let canonical = fs::canonicalize(&resolved_target).map_err(|source| Error::Io {
        path: resolved_target,
        source,
    })?;
    validate_cargo_cache_dir(&canonical)?;
    Ok(canonical)
}

fn default_true() -> bool {
    true
}

fn default_startup_timeout() -> u64 {
    300
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigScope {
    Project,
    Machine,
}

pub fn resolve_compose_file(
    file: &Path,
    scope: ConfigScope,
    project_root: &Path,
    global_dir: Option<&Path>,
) -> Result<PathBuf> {
    if file.as_os_str().is_empty() || file.to_string_lossy().trim().is_empty() {
        return Err(Error::Validation {
            field: "lifecycle.file".to_string(),
            message: "compose file must not be empty".to_string(),
        });
    }

    let candidate = match (scope, file.is_absolute()) {
        (ConfigScope::Project, true) => {
            return Err(Error::Validation {
                field: "lifecycle.file".to_string(),
                message: "project config must use a path relative to .orrery/".to_string(),
            });
        }
        (ConfigScope::Project, false) => {
            resolve_safe_within_dir(&project_root.join(".orrery"), file, "lifecycle.file")?
        }
        (ConfigScope::Machine, false) => {
            let Some(gdir) = global_dir else {
                return Err(Error::Validation {
                    field: "lifecycle.file".to_string(),
                    message: "global_dir is required to resolve a relative machine compose file"
                        .to_string(),
                });
            };
            gdir.join(file)
        }
        (ConfigScope::Machine, true) => file.to_path_buf(),
    };

    let canonical_file = fs::canonicalize(&candidate).map_err(|source| Error::Io {
        path: candidate,
        source,
    })?;

    let meta = fs::metadata(&canonical_file).map_err(|source| Error::Io {
        path: canonical_file.clone(),
        source,
    })?;
    if !meta.is_file() {
        return Err(Error::Validation {
            field: "lifecycle.file".to_string(),
            message: format!(
                "compose file '{}' must be a regular file",
                canonical_file.display()
            ),
        });
    }

    let canonical_root = fs::canonicalize(project_root).map_err(|source| Error::Io {
        path: project_root.to_path_buf(),
        source,
    })?;
    let canonical_orrery = canonical_root.join(".orrery");
    if canonical_file.starts_with(&canonical_root) && !canonical_file.starts_with(&canonical_orrery)
    {
        return Err(Error::Security {
            message: "compose file is inside the agent-writable workspace".to_string(),
        });
    }

    Ok(canonical_file)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum InferenceMode {
    #[default]
    Single,
    Router,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum InferenceLifecycle {
    #[default]
    External,
    Container {
        name: String,
    },
    Compose {
        file: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        service: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InferenceConfig {
    pub inference_id: String,
    pub endpoint_url: String,
    #[serde(default)]
    pub mode: InferenceMode,
    #[serde(default)]
    pub lifecycle: InferenceLifecycle,
    #[serde(default = "default_true")]
    pub unload_after_stage: bool,
    #[serde(default = "default_startup_timeout")]
    pub startup_timeout_secs: u64,
}

impl InferenceConfig {
    pub fn chat_url(&self) -> String {
        format!(
            "{}/v1/chat/completions",
            self.endpoint_url.trim_end_matches('/')
        )
    }

    pub fn validate_project_scope(&self) -> Result<()> {
        if let InferenceLifecycle::Compose { file, .. } = &self.lifecycle
            && file.is_absolute()
        {
            return Err(Error::Validation {
                field: "lifecycle.file".to_string(),
                message: "project config must use a path relative to .orrery/".to_string(),
            });
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        validate_config_file_id(&self.inference_id, "inference_id")?;
        check_no_embedded_secret("inference_id", &self.inference_id)?;
        check_no_embedded_secret("endpoint_url", &self.endpoint_url)?;

        if self.inference_id.trim().is_empty() {
            return Err(Error::Validation {
                field: "inference_id".to_string(),
                message: "inference_id must not be empty".to_string(),
            });
        }

        let rest = self
            .endpoint_url
            .strip_prefix("http://")
            .or_else(|| self.endpoint_url.strip_prefix("https://"));
        if rest.is_none_or(|r| r.trim().is_empty()) {
            return Err(Error::Validation {
                field: "endpoint_url".to_string(),
                message: "endpoint_url must start with http:// or https://".to_string(),
            });
        }

        match &self.lifecycle {
            InferenceLifecycle::External => {}
            InferenceLifecycle::Container { name } => {
                check_no_embedded_secret("lifecycle.name", name)?;
                if name.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "lifecycle.name".to_string(),
                        message: "container name must not be empty".to_string(),
                    });
                }
            }
            InferenceLifecycle::Compose { file, service } => {
                if let Some(s) = file.to_str() {
                    check_no_embedded_secret("lifecycle.file", s)?;
                }
                if file.as_os_str().is_empty() || file.to_string_lossy().trim().is_empty() {
                    return Err(Error::Validation {
                        field: "lifecycle.file".to_string(),
                        message: "compose file must not be empty".to_string(),
                    });
                }
                if let Some(svc) = service {
                    check_no_embedded_secret("lifecycle.service", svc)?;
                    if svc.trim().is_empty() {
                        return Err(Error::Validation {
                            field: "lifecycle.service".to_string(),
                            message: "compose service must not be empty when set".to_string(),
                        });
                    }
                }
            }
        }

        if self.startup_timeout_secs < 1 {
            return Err(Error::Validation {
                field: "startup_timeout_secs".to_string(),
                message: "startup_timeout_secs must be >= 1".to_string(),
            });
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InferenceFile {
    #[serde(default)]
    pub inference: Vec<InferenceConfig>,
}

impl InferenceFile {
    pub fn validate(&self) -> Result<()> {
        for inf in &self.inference {
            inf.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
pub enum McpTransportConfig {
    Stdio {
        command: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
    },
    StreamableHttp {
        endpoint_url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keychain_service: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keychain_account: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteToolSpec {
    pub tool: String,
    pub path_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpServerConfig {
    pub server_id: String,
    pub transport: McpTransportConfig,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub write_tools: Vec<WriteToolSpec>,
}

impl McpServerConfig {
    pub fn validate_project_scope(&self) -> Result<()> {
        if let McpTransportConfig::Stdio { command, args } = &self.transport {
            if command.contains('/') || command.contains('\\') {
                return Err(Error::Validation {
                    field: "transport.command".to_string(),
                    message: "project MCP stdio command must not contain path separators"
                        .to_string(),
                });
            }
            if args.iter().any(|a| Path::new(a).is_absolute()) {
                return Err(Error::Validation {
                    field: "transport.args".to_string(),
                    message: "project MCP stdio args must not contain absolute paths".to_string(),
                });
            }
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        validate_tool_identifier_part(&self.server_id, "server_id")?;
        check_no_embedded_secret("server_id", &self.server_id)?;
        if self.server_id.len() + 3 > MAX_MAPPED_TOOL_NAME_LEN {
            return Err(Error::Validation {
                field: "server_id".to_string(),
                message: format!(
                    "server_id '{}' is too long to map as <server>__<tool> within {MAX_MAPPED_TOOL_NAME_LEN} chars",
                    self.server_id
                ),
            });
        }

        match &self.transport {
            McpTransportConfig::Stdio { command, args } => {
                check_no_embedded_secret("transport.command", command)?;
                for (idx, arg) in args.iter().enumerate() {
                    check_no_embedded_secret(&format!("transport.args[{idx}]"), arg)?;
                }
                if command.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "transport.command".to_string(),
                        message: "command must not be empty".to_string(),
                    });
                }
            }
            McpTransportConfig::StreamableHttp {
                endpoint_url,
                keychain_service,
                keychain_account,
            } => {
                check_no_embedded_secret("transport.endpoint_url", endpoint_url)?;
                if let Some(svc) = keychain_service {
                    check_no_embedded_secret("transport.keychain_service", svc)?;
                }
                if let Some(acc) = keychain_account {
                    check_no_embedded_secret("transport.keychain_account", acc)?;
                }
                if endpoint_url.trim().is_empty() {
                    return Err(Error::Validation {
                        field: "transport.endpoint_url".to_string(),
                        message: "endpoint_url must not be empty".to_string(),
                    });
                }
                let rest = endpoint_url
                    .strip_prefix("http://")
                    .or_else(|| endpoint_url.strip_prefix("https://"));
                if rest.is_none_or(|r| r.trim().is_empty()) {
                    return Err(Error::Validation {
                        field: "transport.endpoint_url".to_string(),
                        message: "endpoint_url must start with http:// or https://".to_string(),
                    });
                }
                match (keychain_service, keychain_account) {
                    (None, None) => {}
                    (Some(svc), Some(acc)) => {
                        if svc.trim().is_empty() || acc.trim().is_empty() {
                            return Err(Error::Validation {
                                field: "transport.keychain_service".to_string(),
                                message: "keychain_service and keychain_account must not be empty"
                                    .to_string(),
                            });
                        }
                    }
                    _ => {
                        return Err(Error::Validation {
                            field: "transport.keychain_service".to_string(),
                            message: "keychain_service and keychain_account must both be set or both omitted"
                                .to_string(),
                        });
                    }
                }
            }
        }

        for (idx, wt) in self.write_tools.iter().enumerate() {
            check_no_embedded_secret(&format!("write_tools[{idx}].tool"), &wt.tool)?;
            for (arg_idx, arg) in wt.path_args.iter().enumerate() {
                check_no_embedded_secret(&format!("write_tools[{idx}].path_args[{arg_idx}]"), arg)?;
            }
            format_mapped_tool_name(&self.server_id, &wt.tool)?;
            if wt.path_args.iter().any(|arg| arg.trim().is_empty()) {
                return Err(Error::Validation {
                    field: format!("write_tools[{idx}].path_args"),
                    message: "path_args entries must not be empty".to_string(),
                });
            }
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpServersFile {
    #[serde(default)]
    pub servers: Vec<McpServerConfig>,
}

impl McpServersFile {
    pub fn validate(&self) -> Result<()> {
        for server in &self.servers {
            server.validate()?;
        }
        Ok(())
    }
}

pub fn format_mapped_tool_name(server_id: &str, tool: &str) -> Result<String> {
    validate_tool_identifier_part(server_id, "server_id")?;
    validate_tool_identifier_part(tool, "tool")?;

    let mapped = format!("{server_id}__{tool}");
    if mapped.is_empty() || mapped.len() > MAX_MAPPED_TOOL_NAME_LEN {
        return Err(Error::Validation {
            field: "tool".to_string(),
            message: format!(
                "mapped tool name '{mapped}' length {} exceeds {MAX_MAPPED_TOOL_NAME_LEN}",
                mapped.len()
            ),
        });
    }

    Ok(mapped)
}

pub fn validate_concrete_tool_ref<'a>(
    tool_ref: &'a str,
    field: &str,
) -> Result<(&'a str, &'a str)> {
    let (server_id, tool) = tool_ref.split_once(':').ok_or_else(|| Error::Validation {
        field: field.to_string(),
        message: format!("expected '<server>:<tool>' in '{tool_ref}'"),
    })?;

    format_mapped_tool_name(server_id, tool).map_err(|err| match err {
        Error::Validation { message, .. } => Error::Validation {
            field: field.to_string(),
            message,
        },
        other => other,
    })?;

    Ok((server_id, tool))
}

fn json_contains_null(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => true,
        serde_json::Value::Array(arr) => arr.iter().any(json_contains_null),
        serde_json::Value::Object(map) => map.values().any(json_contains_null),
        _ => false,
    }
}

fn secret_token_match(value: &str) -> Option<&'static str> {
    let bytes = value.as_bytes();
    for pattern in EMBEDDED_SECRET_PATTERNS {
        for (idx, _) in value.match_indices(pattern) {
            if idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric() {
                return Some(pattern);
            }
        }
    }
    None
}

fn check_args_no_embedded_secret(field: &str, value: &serde_json::Value) -> Result<()> {
    match value {
        serde_json::Value::String(s) => {
            if let Some(pattern) = secret_token_match(s) {
                return Err(Error::Security {
                    message: format!(
                        "field '{field}' appears to contain an embedded secret matching '{pattern}'"
                    ),
                });
            }
            Ok(())
        }
        serde_json::Value::Array(arr) => {
            for (i, item) in arr.iter().enumerate() {
                check_args_no_embedded_secret(&format!("{field}[{i}]"), item)?;
            }
            Ok(())
        }
        serde_json::Value::Object(map) => {
            for (key, item) in map {
                check_args_no_embedded_secret(&format!("{field}.{key}"), item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

pub fn validate_tool_args(
    args: &serde_json::Map<String, serde_json::Value>,
    field: &str,
) -> Result<()> {
    if args.contains_key("orrery") {
        return Err(Error::Validation {
            field: field.to_string(),
            message: "'orrery' is reserved for Orrery's call context".to_string(),
        });
    }
    if args.values().any(json_contains_null) {
        return Err(Error::Validation {
            field: field.to_string(),
            message: "null is not allowed (project.toml can't store it)".to_string(),
        });
    }
    for (key, value) in args {
        check_args_no_embedded_secret(&format!("{field}.{key}"), value)?;
    }
    Ok(())
}

pub fn validate_role_tool_pattern(pattern: &str, field: &str) -> Result<()> {
    let (server_id, tool) = pattern.split_once(':').ok_or_else(|| Error::Validation {
        field: field.to_string(),
        message: format!("expected '<server>:<tool>' or '<server>:*' in '{pattern}'"),
    })?;

    if server_id == "*" {
        return Err(Error::Validation {
            field: field.to_string(),
            message: "wildcard server pattern '*:*' is not supported".to_string(),
        });
    }

    if tool == "*" {
        validate_tool_identifier_part(server_id, field)?;
        if server_id.len() + 3 > MAX_MAPPED_TOOL_NAME_LEN {
            return Err(Error::Validation {
                field: field.to_string(),
                message: format!(
                    "server_id '{server_id}' is too long to map as <server>__<tool> within {MAX_MAPPED_TOOL_NAME_LEN} chars"
                ),
            });
        }
        return Ok(());
    }

    validate_concrete_tool_ref(pattern, field)?;
    Ok(())
}

fn is_valid_tool_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'
}

fn validate_tool_identifier_part(part: &str, field: &str) -> Result<()> {
    if part.is_empty() {
        return Err(Error::Validation {
            field: field.to_string(),
            message: "tool identifier segment must not be empty".to_string(),
        });
    }
    if part.contains("__") {
        return Err(Error::Validation {
            field: field.to_string(),
            message: format!("'{part}' must not contain reserved delimiter '__'"),
        });
    }
    if !part.chars().all(is_valid_tool_char) {
        return Err(Error::Validation {
            field: field.to_string(),
            message: format!("'{part}' contains characters outside [A-Za-z0-9_-]"),
        });
    }
    Ok(())
}

pub(crate) fn validate_safe_relative_path(path: &Path, field: &str) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Err(Error::Validation {
            field: field.to_string(),
            message: format!("{field} must not be empty"),
        });
    }

    let mut has_normal = false;
    for comp in path.components() {
        match comp {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(Error::PathTraversal {
                    path: path.to_path_buf(),
                });
            }
        }
    }

    if !has_normal {
        return Err(Error::Validation {
            field: field.to_string(),
            message: format!("{field} must name a file inside the project"),
        });
    }

    Ok(())
}

fn validate_container_image(image: &str, field: &str) -> Result<()> {
    let trimmed = image.trim();
    if trimmed.is_empty() {
        return Err(Error::Validation {
            field: field.to_string(),
            message: "container image must not be empty".to_string(),
        });
    }

    let last_segment = trimmed.rsplit('/').next().unwrap_or(trimmed);
    if let Some((name, digest)) = last_segment.split_once('@') {
        if name.is_empty() || digest.is_empty() || name.ends_with(":latest") {
            return Err(Error::Validation {
                field: field.to_string(),
                message: format!(
                    "container image '{image}' must specify an exact tag or digest and never 'latest'"
                ),
            });
        }
        return Ok(());
    }

    if let Some((name, tag)) = last_segment.split_once(':')
        && !name.is_empty()
        && !tag.is_empty()
        && tag != "latest"
    {
        return Ok(());
    }

    Err(Error::Validation {
        field: field.to_string(),
        message: format!(
            "container image '{image}' must specify an exact tag or digest and never 'latest'"
        ),
    })
}

fn check_no_embedded_secret(field: &str, value: &str) -> Result<()> {
    if let Some(pattern) = secret_token_match(value) {
        return Err(Error::Security {
            message: format!(
                "field '{field}' appears to contain an embedded secret matching '{pattern}'"
            ),
        });
    }
    Ok(())
}

pub fn validate_role_rules(rules_markdown: &str) -> Result<()> {
    check_no_embedded_secret("rules_markdown", rules_markdown)
}

pub fn parse_write_tool_spec(raw: &str) -> Result<WriteToolSpec> {
    let invalid = || Error::Validation {
        field: "write_tools".to_string(),
        message: format!("expected '<tool>:<arg>[,<arg>]' in '{raw}'"),
    };
    let (tool_raw, args_raw) = raw.split_once(':').ok_or_else(invalid)?;
    let tool = tool_raw.trim();
    if tool.is_empty() {
        return Err(invalid());
    }
    let mut path_args = Vec::new();
    for part in args_raw.split(',') {
        let arg = part.trim();
        if arg.is_empty() {
            return Err(invalid());
        }
        path_args.push(arg.to_string());
    }
    if path_args.is_empty() {
        return Err(invalid());
    }
    Ok(WriteToolSpec {
        tool: tool.to_string(),
        path_args,
    })
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(|| Error::Validation {
        field: "path".to_string(),
        message: format!("path '{}' has no parent directory", path.display()),
    })?;
    fs::create_dir_all(parent).map_err(|source| Error::Io {
        path: parent.to_path_buf(),
        source,
    })?;

    let file_name = path
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("orrery.tmp");
    let pid = std::process::id();

    let (mut tmp_file, tmp_path) = loop {
        let seq = ATOMIC_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (file, candidate),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(Error::Io {
                    path: candidate,
                    source,
                });
            }
        }
    };

    let write_and_sync = (|| -> io::Result<()> {
        tmp_file.write_all(bytes)?;
        tmp_file.flush()?;
        tmp_file.sync_all()?;
        Ok(())
    })();

    drop(tmp_file);

    if let Err(source) = write_and_sync {
        let _ = fs::remove_file(&tmp_path);
        return Err(Error::Io {
            path: tmp_path,
            source,
        });
    }

    if let Err(source) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(Error::Io {
            path: path.to_path_buf(),
            source,
        });
    }

    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }

    Ok(())
}

fn validate_config_file_id(id: &str, field: &str) -> Result<()> {
    if id.trim().is_empty() {
        return Err(Error::Validation {
            field: field.to_string(),
            message: format!("{field} must not be empty"),
        });
    }
    if id.contains('/') || id.contains('\\') || id == "." || id == ".." || id.contains("..") {
        return Err(Error::PathTraversal {
            path: PathBuf::from(id),
        });
    }
    if id.starts_with('.') {
        return Err(Error::PathTraversal {
            path: PathBuf::from(id),
        });
    }
    Ok(())
}

fn base_dir_exists(base_dir: &Path) -> Result<bool> {
    match fs::symlink_metadata(base_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() && fs::canonicalize(base_dir).is_err() {
                return Err(Error::PathTraversal {
                    path: base_dir.to_path_buf(),
                });
            }
            Ok(true)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(Error::Io {
            path: base_dir.to_path_buf(),
            source,
        }),
    }
}

fn resolve_safe_within_dir(base_dir: &Path, rel: &Path, field: &str) -> Result<PathBuf> {
    validate_safe_relative_path(rel, field)?;

    let canonical_base = fs::canonicalize(base_dir).map_err(|source| Error::Io {
        path: base_dir.to_path_buf(),
        source,
    })?;

    let mut current = canonical_base.clone();
    for comp in rel.components() {
        if let Component::Normal(part) = comp {
            let next = current.join(part);
            match fs::symlink_metadata(&next) {
                Ok(meta) => {
                    let canonical_next = match fs::canonicalize(&next) {
                        Ok(c) => c,
                        Err(source) => {
                            if meta.file_type().is_symlink() {
                                return Err(Error::PathTraversal {
                                    path: rel.to_path_buf(),
                                });
                            }
                            return Err(Error::Io { path: next, source });
                        }
                    };
                    if !canonical_next.starts_with(&canonical_base) {
                        return Err(Error::PathTraversal {
                            path: rel.to_path_buf(),
                        });
                    }
                    current = canonical_next;
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    current = next;
                }
                Err(source) => {
                    return Err(Error::Io { path: next, source });
                }
            }
        }
    }

    if !current.starts_with(&canonical_base) {
        return Err(Error::PathTraversal {
            path: rel.to_path_buf(),
        });
    }

    Ok(current)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogKind {
    Agent,
    Role,
    Skill,
    McpServer,
    Inference,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogSource {
    Global,
    Project,
    ProjectOverridesGlobal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogEntry {
    pub kind: CatalogKind,
    pub id: String,
    pub source: CatalogSource,
}

#[derive(Debug, Clone)]
pub struct ConfigStore {
    project_root: PathBuf,
    xdg_base: Option<PathBuf>,
}

impl ConfigStore {
    pub fn new(project_root: impl Into<PathBuf>, xdg_override: Option<PathBuf>) -> Result<Self> {
        let raw_root = project_root.into();
        if raw_root.as_os_str().is_empty() {
            return Err(Error::Validation {
                field: "project_root".to_string(),
                message: "project_root must not be empty".to_string(),
            });
        }

        let project_root = if raw_root.exists() {
            fs::canonicalize(&raw_root).map_err(|source| Error::Io {
                path: raw_root,
                source,
            })?
        } else {
            raw_root
        };

        let xdg_base = match xdg_override {
            Some(dir) => Some(dir),
            None => dirs::config_dir(),
        };

        Ok(Self {
            project_root,
            xdg_base,
        })
    }

    pub fn project_root(&self) -> &Path {
        &self.project_root
    }

    pub fn orrery_dir(&self) -> PathBuf {
        self.project_root.join(".orrery")
    }

    pub fn global_dir(&self) -> Option<PathBuf> {
        let base = self.xdg_base.as_ref()?;
        if base.file_name() == Some(OsStr::new("orrery")) {
            return Some(base.clone());
        }
        let orrery_sub = base.join("orrery");
        if orrery_sub.exists() {
            return Some(orrery_sub);
        }
        if base.join("roles").exists()
            || base.join("agents").exists()
            || base.join("mcp").exists()
            || base.join("inference.toml").exists()
        {
            return Some(base.clone());
        }
        Some(orrery_sub)
    }

    pub fn resolve_safe_path(&self, rel: impl AsRef<Path>) -> Result<PathBuf> {
        resolve_safe_within_dir(&self.project_root, rel.as_ref(), "path")
    }

    pub fn init_project(&self, name: impl Into<String>) -> Result<ProjectConfig> {
        self.init_project_with_profile(name, None)
    }

    pub fn init_project_with_profile(
        &self,
        name: impl Into<String>,
        profile: Option<&ProjectProfile>,
    ) -> Result<ProjectConfig> {
        let project_name = name.into();
        let existing = self.orrery_dir().join("project.toml");
        if existing.exists() {
            return Err(Error::Validation {
                field: "init".to_string(),
                message: format!(
                    "{} already exists; orrery init never overwrites a configured project. Move .orrery/ aside to start over.",
                    existing.display()
                ),
            });
        }
        let mut project_cfg = ProjectConfig::default_template(project_name);
        let mut defaults = default_roles_with_rules();
        if let Some(profile) = profile {
            profile.apply(&mut project_cfg);
            for id in profile.role_skills.keys() {
                if !DEFAULT_ROLE_IDS.contains(&id.as_str()) {
                    return Err(Error::Validation {
                        field: "role_skills".to_string(),
                        message: format!("profile sets skills for unknown default role '{id}'"),
                    });
                }
            }
        }
        project_cfg.validate_staging()?;

        for (role, _) in &mut defaults {
            if let Some(skills) = profile.and_then(|p| p.role_skills.get(&role.role_id)) {
                role.skills = skills.clone();
            }
            role.validate()?;
        }

        let orrery_dir = self.orrery_dir();
        for sub in ["roles", "agents", "mcp", "checkpoints", "agent_io", "logs"] {
            let dir = orrery_dir.join(sub);
            fs::create_dir_all(&dir).map_err(|source| Error::Io { path: dir, source })?;
        }

        for (role, rules_md) in defaults {
            self.save_role(&role, rules_md)?;
        }

        self.save_project(&project_cfg)?;
        Ok(project_cfg)
    }

    pub fn load_project(&self) -> Result<ProjectConfig> {
        let path = self.orrery_dir().join("project.toml");
        self.ensure_file_within_project(&path)?;
        let content = fs::read_to_string(&path).map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?;
        let config: ProjectConfig =
            toml::from_str(&content).map_err(|source| Error::TomlDe { path, source })?;
        config.validate_staging()?;
        for inf in &config.inference {
            inf.validate_project_scope()?;
        }
        self.resolve_safe_path(&config.plan_path)?;
        Ok(config)
    }

    pub fn save_project(&self, config: &ProjectConfig) -> Result<()> {
        config.validate_staging()?;
        for inf in &config.inference {
            inf.validate_project_scope()?;
        }
        self.resolve_safe_path(&config.plan_path)?;
        let path = self.orrery_dir().join("project.toml");
        let serialized = toml::to_string_pretty(config)?;
        atomic_write(&path, serialized.as_bytes())
    }

    pub fn load_roles(&self) -> Result<Vec<RoleConfig>> {
        let mut layered: Vec<RoleConfig> = Vec::new();

        if let Some(global_dir) = self.global_dir() {
            for role in Self::read_roles_from_dir(&global_dir)? {
                upsert_by_key(&mut layered, role, |r| &r.role_id);
            }
        }

        let project_orrery = self.orrery_dir();
        for role in Self::read_roles_from_dir(&project_orrery)? {
            upsert_by_key(&mut layered, role, |r| &r.role_id);
        }

        Ok(layered)
    }

    pub fn load_role_rules(&self, role_id: &str) -> Result<String> {
        validate_config_file_id(role_id, "role_id")?;

        let project_orrery = self.orrery_dir();
        if let Some(rules) = Self::try_load_role_rules_from_base(&project_orrery, role_id)? {
            return Ok(rules);
        }

        if let Some(global_dir) = self.global_dir()
            && let Some(rules) = Self::try_load_role_rules_from_base(&global_dir, role_id)?
        {
            return Ok(rules);
        }

        Err(Error::Io {
            path: project_orrery.join("roles").join(format!("{role_id}.toml")),
            source: io::Error::new(
                io::ErrorKind::NotFound,
                format!("role '{role_id}' not found"),
            ),
        })
    }

    fn try_load_skill_from_base(base_dir: &Path, name: &str) -> Result<Option<String>> {
        if !base_dir_exists(base_dir)? {
            return Ok(None);
        }
        let skills_dir = resolve_safe_within_dir(base_dir, Path::new("skills"), "skills")?;
        match fs::symlink_metadata(&skills_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(Error::Io {
                    path: skills_dir,
                    source,
                });
            }
        }
        let file_name = format!("{name}.md");
        resolve_safe_within_dir(
            base_dir,
            &PathBuf::from("skills").join(&file_name),
            "skills",
        )?;
        let path = resolve_safe_within_dir(&skills_dir, Path::new(&file_name), "skills")?;
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(Error::Io { path, source }),
        };
        if !meta.is_file() {
            return Ok(None);
        }
        match fs::read_to_string(&path) {
            Ok(content) => Ok(Some(content)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(Error::Io { path, source }),
        }
    }

    pub fn load_skill(&self, name: &str) -> Result<String> {
        validate_config_file_id(name, "skill")?;

        let orrery_dir = self.orrery_dir();
        if let Some(content) = Self::try_load_skill_from_base(&orrery_dir, name)? {
            return Ok(content);
        }

        if let Some(global_dir) = self.global_dir()
            && let Some(content) = Self::try_load_skill_from_base(&global_dir, name)?
        {
            return Ok(content);
        }

        Err(Error::Validation {
            field: "skills".to_string(),
            message: format!(
                "skill '{name}' not found in .orrery/skills/ or the global skills directory"
            ),
        })
    }

    pub fn load_profile(&self, name: &str) -> Result<ProjectProfile> {
        validate_config_file_id(name, "profile")?;
        let global_dir = self.global_dir().ok_or_else(|| Error::Validation {
            field: "profile".to_string(),
            message: "no global config directory; profiles live in <config>/orrery/profiles/"
                .to_string(),
        })?;
        let raw_profiles_dir = global_dir.join("profiles");
        let not_found = || Error::Validation {
            field: "profile".to_string(),
            message: format!(
                "profile '{name}' not found in {}",
                raw_profiles_dir.display()
            ),
        };
        if !base_dir_exists(&global_dir)? {
            return Err(not_found());
        }
        let profiles_dir = resolve_safe_within_dir(&global_dir, Path::new("profiles"), "profile")?;
        match fs::symlink_metadata(&profiles_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => {
                return Err(Error::Io {
                    path: profiles_dir,
                    source,
                });
            }
        }
        let file_name = format!("{name}.toml");
        let rel = PathBuf::from("profiles").join(&file_name);
        resolve_safe_within_dir(&global_dir, &rel, "profile")?;
        let path = resolve_safe_within_dir(&profiles_dir, Path::new(&file_name), "profile")?;
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => return Err(Error::Io { path, source }),
        };
        if !meta.is_file() {
            return Err(not_found());
        }
        let content = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => return Err(Error::Io { path, source }),
        };
        toml::from_str(&content).map_err(|source| Error::TomlDe { path, source })
    }

    pub fn save_profile(&self, name: &str, profile: &ProjectProfile) -> Result<PathBuf> {
        validate_config_file_id(name, "profile")?;
        let global_dir = self.global_dir().ok_or_else(|| Error::Validation {
            field: "profile".to_string(),
            message: "no global config directory; profiles live in <config>/orrery/profiles/"
                .to_string(),
        })?;
        if !base_dir_exists(&global_dir)? {
            fs::create_dir_all(&global_dir).map_err(|source| Error::Io {
                path: global_dir.clone(),
                source,
            })?;
        }
        let profiles_dir = resolve_safe_within_dir(&global_dir, Path::new("profiles"), "profile")?;
        fs::create_dir_all(&profiles_dir).map_err(|source| Error::Io {
            path: profiles_dir.clone(),
            source,
        })?;
        let file_name = format!("{name}.toml");
        let rel = PathBuf::from("profiles").join(&file_name);
        resolve_safe_within_dir(&global_dir, &rel, "profile")?;
        let path = resolve_safe_within_dir(&profiles_dir, Path::new(&file_name), "profile")?;
        let serialized = toml::to_string_pretty(profile)?;
        atomic_write(&path, serialized.as_bytes())?;
        Ok(path)
    }

    pub fn list_profiles(&self) -> Result<Vec<String>> {
        let Some(global_dir) = self.global_dir() else {
            return Ok(Vec::new());
        };
        let mut names = Vec::new();
        for path in Self::sorted_toml_entries(&global_dir, Path::new("profiles"))? {
            if let Some(stem) = path.file_stem().and_then(OsStr::to_str)
                && validate_config_file_id(stem, "profile").is_ok()
            {
                names.push(stem.to_string());
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn load_theme(&self, name: &str) -> Result<ThemeConfig> {
        if name == BUILTIN_THEME_NAME {
            return Ok(ThemeConfig::default());
        }
        validate_config_file_id(name, "theme")?;
        let rel = PathBuf::from("themes").join(format!("{name}.ron"));

        let orrery_dir = self.orrery_dir();
        if base_dir_exists(&orrery_dir)?
            && let Some(theme) = Self::read_theme_file(&orrery_dir, &rel)?
        {
            return Ok(theme);
        }

        if let Some(global_dir) = self.global_dir()
            && base_dir_exists(&global_dir)?
            && let Some(theme) = Self::read_theme_file(&global_dir, &rel)?
        {
            return Ok(theme);
        }

        Err(Error::Validation {
            field: "theme".to_string(),
            message: format!(
                "theme '{name}' not found in .orrery/themes/ or the global themes directory"
            ),
        })
    }

    pub fn load_theme_or_default(&self, name: Option<&str>) -> (ThemeConfig, Option<String>) {
        match name {
            None | Some(BUILTIN_THEME_NAME) => (ThemeConfig::default(), None),
            Some(theme_name) => match self.load_theme(theme_name) {
                Ok(cfg) => (cfg, None),
                Err(err) => (
                    ThemeConfig::default(),
                    Some(format!(
                        "theme '{theme_name}' failed to load; using default: {}",
                        crate::render_error(&err)
                    )),
                ),
            },
        }
    }

    pub fn list_themes(&self) -> Result<Vec<ThemeEntry>> {
        let mut by_name: BTreeMap<String, ThemeSource> = BTreeMap::new();

        if let Some(global_dir) = self.global_dir() {
            for path in Self::sorted_entries_with_ext(&global_dir, Path::new("themes"), "ron")? {
                if let Some(stem) = path.file_stem().and_then(OsStr::to_str)
                    && stem != BUILTIN_THEME_NAME
                    && validate_config_file_id(stem, "theme").is_ok()
                {
                    by_name.insert(stem.to_string(), ThemeSource::Global);
                }
            }
        }

        for path in Self::sorted_entries_with_ext(&self.orrery_dir(), Path::new("themes"), "ron")? {
            if let Some(stem) = path.file_stem().and_then(OsStr::to_str)
                && stem != BUILTIN_THEME_NAME
                && validate_config_file_id(stem, "theme").is_ok()
            {
                by_name.insert(stem.to_string(), ThemeSource::Project);
            }
        }

        let mut entries = Vec::with_capacity(by_name.len() + 1);
        entries.push(ThemeEntry {
            name: BUILTIN_THEME_NAME.to_string(),
            source: ThemeSource::Builtin,
        });
        for (name, source) in by_name {
            entries.push(ThemeEntry { name, source });
        }
        Ok(entries)
    }

    pub fn save_role(&self, role: &RoleConfig, rules_markdown: &str) -> Result<()> {
        validate_config_file_id(&role.role_id, "role_id")?;
        role.validate()?;
        validate_role_rules(rules_markdown)?;

        let orrery_dir = self.orrery_dir();
        if !base_dir_exists(&orrery_dir)? {
            fs::create_dir_all(&orrery_dir).map_err(|source| Error::Io {
                path: orrery_dir.clone(),
                source,
            })?;
        }
        let roles_dir = resolve_safe_within_dir(&orrery_dir, Path::new("roles"), "roles")?;
        fs::create_dir_all(&roles_dir).map_err(|source| Error::Io {
            path: roles_dir.clone(),
            source,
        })?;

        resolve_safe_within_dir(
            &orrery_dir,
            &PathBuf::from("roles").join(&role.rules_file),
            "rules_file",
        )?;
        let rules_path =
            resolve_safe_within_dir(&roles_dir, Path::new(&role.rules_file), "rules_file")?;
        atomic_write(&rules_path, rules_markdown.as_bytes())?;

        let role_file = format!("{}.toml", role.role_id);
        resolve_safe_within_dir(
            &orrery_dir,
            &PathBuf::from("roles").join(&role_file),
            "role_id",
        )?;
        let role_toml_path = resolve_safe_within_dir(&roles_dir, Path::new(&role_file), "role_id")?;
        let serialized = toml::to_string_pretty(role)?;
        atomic_write(&role_toml_path, serialized.as_bytes())
    }

    pub fn remove_role(&self, role_id: &str) -> Result<()> {
        validate_config_file_id(role_id, "role_id")?;
        let orrery_dir = self.orrery_dir();
        let role_file = format!("{role_id}.toml");
        let raw_role_toml_path = orrery_dir.join("roles").join(&role_file);
        let not_found = || Error::Io {
            path: raw_role_toml_path.clone(),
            source: io::Error::new(
                io::ErrorKind::NotFound,
                format!("role '{role_id}' not found in project"),
            ),
        };
        if !base_dir_exists(&orrery_dir)? {
            return Err(not_found());
        }
        let roles_dir = resolve_safe_within_dir(&orrery_dir, Path::new("roles"), "roles")?;
        match fs::symlink_metadata(&roles_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => {
                return Err(Error::Io {
                    path: roles_dir,
                    source,
                });
            }
        }
        resolve_safe_within_dir(
            &orrery_dir,
            &PathBuf::from("roles").join(&role_file),
            "role_id",
        )?;
        let role_toml_path = resolve_safe_within_dir(&roles_dir, Path::new(&role_file), "role_id")?;
        match fs::symlink_metadata(&role_toml_path) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => {
                return Err(Error::Io {
                    path: role_toml_path,
                    source,
                });
            }
        }

        let role = Self::read_single_role(&orrery_dir, &role_toml_path)?;
        let orphaned_rules =
            match resolve_safe_within_dir(&roles_dir, Path::new(&role.rules_file), "rules_file") {
                Ok(rules_path) if rules_path.exists() => {
                    let still_used = Self::read_roles_from_dir(&orrery_dir)?.iter().any(|other| {
                        other.role_id != role.role_id && other.rules_file == role.rules_file
                    });
                    (!still_used).then_some(rules_path)
                }
                _ => None,
            };

        fs::remove_file(&role_toml_path).map_err(|source| Error::Io {
            path: role_toml_path,
            source,
        })?;

        if let Some(rules_path) = orphaned_rules {
            fs::remove_file(&rules_path).map_err(|source| Error::Io {
                path: rules_path,
                source,
            })?;
        }

        Ok(())
    }

    pub fn load_agents(&self) -> Result<Vec<AgentConfig>> {
        let mut layered: Vec<AgentConfig> = Vec::new();

        if let Some(global_dir) = self.global_dir() {
            for agent in Self::read_agents_from_dir(&global_dir)? {
                upsert_by_key(&mut layered, agent, |a| &a.agent_id);
            }
        }

        let project_orrery = self.orrery_dir();
        for agent in Self::read_agents_from_dir(&project_orrery)? {
            upsert_by_key(&mut layered, agent, |a| &a.agent_id);
        }

        Ok(layered)
    }

    pub fn save_agent(&self, agent: &AgentConfig) -> Result<()> {
        validate_config_file_id(&agent.agent_id, "agent_id")?;
        agent.validate()?;

        let orrery_dir = self.orrery_dir();
        if !base_dir_exists(&orrery_dir)? {
            fs::create_dir_all(&orrery_dir).map_err(|source| Error::Io {
                path: orrery_dir.clone(),
                source,
            })?;
        }
        let agents_dir = resolve_safe_within_dir(&orrery_dir, Path::new("agents"), "agents")?;
        fs::create_dir_all(&agents_dir).map_err(|source| Error::Io {
            path: agents_dir.clone(),
            source,
        })?;

        let agent_file = format!("{}.toml", agent.agent_id);
        resolve_safe_within_dir(
            &orrery_dir,
            &PathBuf::from("agents").join(&agent_file),
            "agent_id",
        )?;
        let agent_toml_path =
            resolve_safe_within_dir(&agents_dir, Path::new(&agent_file), "agent_id")?;
        let serialized = toml::to_string_pretty(agent)?;
        atomic_write(&agent_toml_path, serialized.as_bytes())
    }

    pub fn remove_agent(&self, agent_id: &str) -> Result<()> {
        validate_config_file_id(agent_id, "agent_id")?;
        let orrery_dir = self.orrery_dir();
        let agent_file = format!("{agent_id}.toml");
        let raw_agent_toml_path = orrery_dir.join("agents").join(&agent_file);
        let not_found = || Error::Io {
            path: raw_agent_toml_path.clone(),
            source: io::Error::new(
                io::ErrorKind::NotFound,
                format!("agent '{agent_id}' not found in project"),
            ),
        };
        if !base_dir_exists(&orrery_dir)? {
            return Err(not_found());
        }
        let agents_dir = resolve_safe_within_dir(&orrery_dir, Path::new("agents"), "agents")?;
        match fs::symlink_metadata(&agents_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => {
                return Err(Error::Io {
                    path: agents_dir,
                    source,
                });
            }
        }
        resolve_safe_within_dir(
            &orrery_dir,
            &PathBuf::from("agents").join(&agent_file),
            "agent_id",
        )?;
        let agent_toml_path =
            resolve_safe_within_dir(&agents_dir, Path::new(&agent_file), "agent_id")?;
        match fs::symlink_metadata(&agent_toml_path) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => {
                return Err(Error::Io {
                    path: agent_toml_path,
                    source,
                });
            }
        }
        fs::remove_file(&agent_toml_path).map_err(|source| Error::Io {
            path: agent_toml_path,
            source,
        })
    }

    pub fn load_mcp_servers(&self) -> Result<Vec<McpServerConfig>> {
        let mut layered: Vec<McpServerConfig> = Vec::new();

        if let Some(global_dir) = self.global_dir() {
            let global_mcp_path = global_dir.join("mcp").join("servers.toml");
            for server in Self::read_mcp_servers_file(&global_dir, &global_mcp_path)? {
                upsert_by_key(&mut layered, server, |s| &s.server_id);
            }
        }

        let project_orrery = self.orrery_dir();
        let project_mcp_path = project_orrery.join("mcp").join("servers.toml");
        for server in Self::read_mcp_servers_file(&project_orrery, &project_mcp_path)? {
            server.validate_project_scope()?;
            upsert_by_key(&mut layered, server, |s| &s.server_id);
        }

        Ok(layered)
    }

    pub fn save_mcp_server(&self, server: &McpServerConfig) -> Result<()> {
        server.validate()?;
        server.validate_project_scope()?;
        let project_orrery = self.orrery_dir();
        if !base_dir_exists(&project_orrery)? {
            fs::create_dir_all(&project_orrery).map_err(|source| Error::Io {
                path: project_orrery.clone(),
                source,
            })?;
        }
        let mcp_dir = resolve_safe_within_dir(&project_orrery, Path::new("mcp"), "mcp")?;
        fs::create_dir_all(&mcp_dir).map_err(|source| Error::Io {
            path: mcp_dir.clone(),
            source,
        })?;
        resolve_safe_within_dir(
            &project_orrery,
            Path::new("mcp/servers.toml"),
            "mcp/servers.toml",
        )?;
        let servers_path =
            resolve_safe_within_dir(&mcp_dir, Path::new("servers.toml"), "mcp/servers.toml")?;

        let mut servers = Self::read_mcp_servers_file(&project_orrery, &servers_path)?;
        upsert_by_key(&mut servers, server.clone(), |s| &s.server_id);

        let file = McpServersFile { servers };
        file.validate()?;
        for s in &file.servers {
            s.validate_project_scope()?;
        }
        let serialized = toml::to_string_pretty(&file)?;
        atomic_write(&servers_path, serialized.as_bytes())
    }

    pub fn remove_mcp_server(&self, server_id: &str) -> Result<()> {
        validate_config_file_id(server_id, "server_id")?;
        let project_orrery = self.orrery_dir();
        let raw_servers_path = project_orrery.join("mcp").join("servers.toml");
        let not_found = || Error::Io {
            path: raw_servers_path.clone(),
            source: io::Error::new(
                io::ErrorKind::NotFound,
                format!("MCP server '{server_id}' not found in project"),
            ),
        };
        if !base_dir_exists(&project_orrery)? {
            return Err(not_found());
        }
        let mcp_dir = resolve_safe_within_dir(&project_orrery, Path::new("mcp"), "mcp")?;
        match fs::symlink_metadata(&mcp_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => {
                return Err(Error::Io {
                    path: mcp_dir,
                    source,
                });
            }
        }
        resolve_safe_within_dir(
            &project_orrery,
            Path::new("mcp/servers.toml"),
            "mcp/servers.toml",
        )?;
        let servers_path =
            resolve_safe_within_dir(&mcp_dir, Path::new("servers.toml"), "mcp/servers.toml")?;
        match fs::symlink_metadata(&servers_path) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(not_found()),
            Err(source) => {
                return Err(Error::Io {
                    path: servers_path,
                    source,
                });
            }
        }

        let mut servers = Self::read_mcp_servers_file(&project_orrery, &servers_path)?;
        let pos = servers
            .iter()
            .position(|s| s.server_id == server_id)
            .ok_or_else(|| Error::Validation {
                field: "server_id".to_string(),
                message: format!("MCP server '{server_id}' not found in project"),
            })?;
        servers.remove(pos);

        let file = McpServersFile { servers };
        let serialized = toml::to_string_pretty(&file)?;
        atomic_write(&servers_path, serialized.as_bytes())
    }

    fn load_inference_layered(&self) -> Result<Vec<(InferenceConfig, ConfigScope)>> {
        let mut layered: Vec<(InferenceConfig, ConfigScope)> = Vec::new();

        if let Some(ref gdir) = self.global_dir() {
            let global_inf_path = gdir.join("inference.toml");
            for inf in Self::read_inference_file(gdir, &global_inf_path)? {
                upsert_by_key(&mut layered, (inf, ConfigScope::Machine), |entry| {
                    &entry.0.inference_id
                });
            }
        }

        let project_orrery = self.orrery_dir();
        let project_inf_path = project_orrery.join("inference.toml");
        for inf in Self::read_inference_file(&project_orrery, &project_inf_path)? {
            inf.validate()?;
            inf.validate_project_scope()?;
            upsert_by_key(&mut layered, (inf, ConfigScope::Project), |entry| {
                &entry.0.inference_id
            });
        }

        let project_toml_path = project_orrery.join("project.toml");
        if project_toml_path.exists() {
            let project = self.load_project()?;
            for inf in project.inference {
                inf.validate()?;
                inf.validate_project_scope()?;
                upsert_by_key(&mut layered, (inf, ConfigScope::Project), |entry| {
                    &entry.0.inference_id
                });
            }
        }

        Ok(layered)
    }

    pub fn load_inference_catalog(&self) -> Result<Vec<InferenceConfig>> {
        Ok(self
            .load_inference_layered()?
            .into_iter()
            .map(|(inf, _)| inf)
            .collect())
    }

    pub fn load_inference(&self) -> Result<Vec<InferenceConfig>> {
        // Layer first, resolve Compose paths after: an entry a later layer
        // overrides is never resolved, so its missing file can't fail the load.
        let global_dir = self.global_dir();
        let layered = self.load_inference_layered()?;

        let mut resolved = Vec::with_capacity(layered.len());
        for (mut inf, scope) in layered {
            if let InferenceLifecycle::Compose { ref mut file, .. } = inf.lifecycle {
                *file =
                    resolve_compose_file(file, scope, &self.project_root, global_dir.as_deref())?;
            }
            resolved.push(inf);
        }
        Ok(resolved)
    }

    pub fn save_inference(&self, inference: &InferenceConfig) -> Result<()> {
        validate_config_file_id(&inference.inference_id, "inference_id")?;
        inference.validate()?;
        inference.validate_project_scope()?;

        let project_orrery = self.orrery_dir();
        let project_toml_path = project_orrery.join("project.toml");
        if project_toml_path.exists() {
            let mut project = self.load_project()?;
            upsert_by_key(&mut project.inference, inference.clone(), |i| {
                &i.inference_id
            });
            return self.save_project(&project);
        }

        fs::create_dir_all(&project_orrery).map_err(|source| Error::Io {
            path: project_orrery.clone(),
            source,
        })?;
        let inf_path = project_orrery.join("inference.toml");
        let mut list = Self::read_inference_file(&project_orrery, &inf_path)?;
        upsert_by_key(&mut list, inference.clone(), |i| &i.inference_id);
        let file = InferenceFile { inference: list };
        file.validate()?;
        for inf in &file.inference {
            inf.validate_project_scope()?;
        }
        let serialized = toml::to_string_pretty(&file)?;
        atomic_write(&inf_path, serialized.as_bytes())
    }

    pub fn remove_inference(&self, inference_id: &str) -> Result<()> {
        validate_config_file_id(inference_id, "inference_id")?;
        let project_orrery = self.orrery_dir();
        let project_toml_path = project_orrery.join("project.toml");
        let mut removed = false;

        if project_toml_path.exists() {
            let mut project = self.load_project()?;
            if let Some(pos) = project
                .inference
                .iter()
                .position(|i| i.inference_id == inference_id)
            {
                project.inference.remove(pos);
                self.save_project(&project)?;
                removed = true;
            }
        }

        let inf_path = project_orrery.join("inference.toml");
        if inf_path.exists() {
            let mut list = Self::read_inference_file(&project_orrery, &inf_path)?;
            if let Some(pos) = list.iter().position(|i| i.inference_id == inference_id) {
                list.remove(pos);
                let file = InferenceFile { inference: list };
                let serialized = toml::to_string_pretty(&file)?;
                atomic_write(&inf_path, serialized.as_bytes())?;
                removed = true;
            }
        }

        if !removed {
            return Err(Error::Validation {
                field: "inference_id".to_string(),
                message: format!("inference '{inference_id}' not found in project"),
            });
        }

        Ok(())
    }

    pub fn catalog_entries(&self) -> Result<Vec<CatalogEntry>> {
        let global_dir = self.global_dir();
        let project_orrery = self.orrery_dir();

        let (global_agents, global_roles, global_skills, global_mcp, global_inf) =
            if let Some(ref gdir) = global_dir {
                let agents: Vec<String> = Self::read_agents_from_dir(gdir)?
                    .into_iter()
                    .map(|a| a.agent_id)
                    .collect();
                let roles: Vec<String> = Self::read_roles_from_dir(gdir)?
                    .into_iter()
                    .map(|r| r.role_id)
                    .collect();
                let skills: Vec<String> =
                    Self::sorted_entries_with_ext(gdir, Path::new("skills"), "md")?
                        .into_iter()
                        .filter_map(|path| {
                            let stem = path.file_stem()?.to_str()?;
                            validate_config_file_id(stem, "skill")
                                .ok()
                                .map(|()| stem.to_string())
                        })
                        .collect();
                let mcp: Vec<String> =
                    Self::read_mcp_servers_file(gdir, &gdir.join("mcp").join("servers.toml"))?
                        .into_iter()
                        .map(|s| s.server_id)
                        .collect();
                let inf: Vec<String> =
                    Self::read_inference_file(gdir, &gdir.join("inference.toml"))?
                        .into_iter()
                        .map(|i| i.inference_id)
                        .collect();
                (agents, roles, skills, mcp, inf)
            } else {
                (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new())
            };

        let project_agents: Vec<String> = Self::read_agents_from_dir(&project_orrery)?
            .into_iter()
            .map(|a| a.agent_id)
            .collect();
        let project_roles: Vec<String> = Self::read_roles_from_dir(&project_orrery)?
            .into_iter()
            .map(|r| r.role_id)
            .collect();
        let project_skills: Vec<String> =
            Self::sorted_entries_with_ext(&project_orrery, Path::new("skills"), "md")?
                .into_iter()
                .filter_map(|path| {
                    let stem = path.file_stem()?.to_str()?;
                    validate_config_file_id(stem, "skill")
                        .ok()
                        .map(|()| stem.to_string())
                })
                .collect();
        let project_mcp: Vec<String> = Self::read_mcp_servers_file(
            &project_orrery,
            &project_orrery.join("mcp").join("servers.toml"),
        )?
        .into_iter()
        .map(|s| s.server_id)
        .collect();
        let mut project_inf: Vec<String> =
            Self::read_inference_file(&project_orrery, &project_orrery.join("inference.toml"))?
                .into_iter()
                .map(|i| i.inference_id)
                .collect();
        if project_orrery.join("project.toml").exists() {
            for inf in self.load_project()?.inference {
                project_inf.push(inf.inference_id);
            }
        }

        let mut entries = Vec::new();
        for (kind, globals, projects) in [
            (CatalogKind::Agent, global_agents, project_agents),
            (CatalogKind::Role, global_roles, project_roles),
            (CatalogKind::Skill, global_skills, project_skills),
            (CatalogKind::McpServer, global_mcp, project_mcp),
            (CatalogKind::Inference, global_inf, project_inf),
        ] {
            let mut by_id: BTreeMap<String, CatalogSource> = BTreeMap::new();
            for id in globals {
                by_id.insert(id, CatalogSource::Global);
            }
            for id in projects {
                by_id
                    .entry(id)
                    .and_modify(|source| {
                        if *source == CatalogSource::Global {
                            *source = CatalogSource::ProjectOverridesGlobal;
                        }
                    })
                    .or_insert(CatalogSource::Project);
            }
            for (id, source) in by_id {
                entries.push(CatalogEntry { kind, id, source });
            }
        }

        entries.sort_by(|a, b| (a.kind, &a.id).cmp(&(b.kind, &b.id)));
        Ok(entries)
    }

    fn ensure_file_within_project(&self, path: &Path) -> Result<()> {
        if let Ok(rel) = path.strip_prefix(&self.project_root) {
            self.resolve_safe_path(rel)?;
        }
        Ok(())
    }

    fn try_load_role_rules_from_base(base_dir: &Path, role_id: &str) -> Result<Option<String>> {
        if !base_dir_exists(base_dir)? {
            return Ok(None);
        }
        let roles_dir = resolve_safe_within_dir(base_dir, Path::new("roles"), "roles")?;
        match fs::symlink_metadata(&roles_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(Error::Io {
                    path: roles_dir,
                    source,
                });
            }
        }
        let role_file = format!("{role_id}.toml");
        resolve_safe_within_dir(
            base_dir,
            &PathBuf::from("roles").join(&role_file),
            "role_id",
        )?;
        let role_toml = resolve_safe_within_dir(&roles_dir, Path::new(&role_file), "role_id")?;
        match fs::symlink_metadata(&role_toml) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(Error::Io {
                    path: role_toml,
                    source,
                });
            }
        }

        let role = Self::read_single_role(base_dir, &role_toml)?;
        resolve_safe_within_dir(
            base_dir,
            &PathBuf::from("roles").join(&role.rules_file),
            "rules_file",
        )?;
        let rules_path =
            resolve_safe_within_dir(&roles_dir, Path::new(&role.rules_file), "rules_file")?;
        let content = fs::read_to_string(&rules_path).map_err(|source| Error::Io {
            path: rules_path,
            source,
        })?;
        Ok(Some(content))
    }

    fn read_theme_file(base_dir: &Path, rel: &Path) -> Result<Option<ThemeConfig>> {
        let file_name = rel.file_name().ok_or_else(|| Error::Validation {
            field: "theme".to_string(),
            message: "invalid theme file path".to_string(),
        })?;
        let themes_dir = resolve_safe_within_dir(base_dir, Path::new("themes"), "themes")?;
        match fs::symlink_metadata(&themes_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(Error::Io {
                    path: themes_dir,
                    source,
                });
            }
        }
        resolve_safe_within_dir(base_dir, &PathBuf::from("themes").join(file_name), "themes")?;
        let path = resolve_safe_within_dir(&themes_dir, Path::new(file_name), "themes")?;
        let meta = match fs::metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(Error::Io { path, source }),
        };
        if !meta.is_file() {
            return Ok(None);
        }
        if meta.len() > MAX_THEME_FILE_BYTES {
            return Err(Error::Validation {
                field: "theme".to_string(),
                message: format!(
                    "theme file '{}' exceeds maximum size of {MAX_THEME_FILE_BYTES} bytes",
                    path.display()
                ),
            });
        }

        let file = match fs::File::open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(Error::Io { path, source }),
        };
        let mut bytes = Vec::new();
        file.take(MAX_THEME_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|source| Error::Io {
                path: path.clone(),
                source,
            })?;
        if bytes.len() as u64 > MAX_THEME_FILE_BYTES {
            return Err(Error::Validation {
                field: "theme".to_string(),
                message: format!(
                    "theme file '{}' exceeds maximum size of {MAX_THEME_FILE_BYTES} bytes",
                    path.display()
                ),
            });
        }
        let raw = String::from_utf8(bytes).map_err(|err| Error::Io {
            path: path.clone(),
            source: io::Error::new(io::ErrorKind::InvalidData, err),
        })?;
        ThemeConfig::parse_ron(&raw, &path).map(Some)
    }

    fn sorted_toml_entries(base_dir: &Path, sub_dir: &Path) -> Result<Vec<PathBuf>> {
        Self::sorted_entries_with_ext(base_dir, sub_dir, "toml")
    }

    fn sorted_entries_with_ext(base_dir: &Path, sub_dir: &Path, ext: &str) -> Result<Vec<PathBuf>> {
        if !base_dir_exists(base_dir)? {
            return Ok(Vec::new());
        }
        let canonical_base = fs::canonicalize(base_dir).map_err(|source| Error::Io {
            path: base_dir.to_path_buf(),
            source,
        })?;
        let field = sub_dir.to_string_lossy();
        let resolved_dir = resolve_safe_within_dir(base_dir, sub_dir, &field)?;
        match fs::symlink_metadata(&resolved_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(Error::Io {
                    path: resolved_dir,
                    source,
                });
            }
        }
        let canonical_dir = fs::canonicalize(&resolved_dir).map_err(|source| Error::Io {
            path: resolved_dir.clone(),
            source,
        })?;
        if !canonical_dir.starts_with(&canonical_base) {
            return Err(Error::PathTraversal { path: resolved_dir });
        }

        let mut paths = Vec::new();
        let entries = fs::read_dir(&resolved_dir).map_err(|source| Error::Io {
            path: resolved_dir.clone(),
            source,
        })?;

        for entry_res in entries {
            let entry = entry_res.map_err(|source| Error::Io {
                path: resolved_dir.clone(),
                source,
            })?;
            let path = entry.path();
            if path.extension() != Some(OsStr::new(ext)) {
                continue;
            }
            let file_name = entry.file_name();
            if file_name.to_string_lossy().starts_with('.') {
                continue;
            }
            let canonical_file = fs::canonicalize(&path).map_err(|source| {
                if fs::symlink_metadata(&path)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
                {
                    Error::PathTraversal { path: path.clone() }
                } else {
                    Error::Io {
                        path: path.clone(),
                        source,
                    }
                }
            })?;
            if !canonical_file.starts_with(&canonical_dir)
                || !canonical_file.starts_with(&canonical_base)
            {
                return Err(Error::PathTraversal { path });
            }
            if !canonical_file.is_file() {
                continue;
            }
            paths.push(path);
        }

        paths.sort();
        Ok(paths)
    }

    fn read_single_role(base_dir: &Path, path: &Path) -> Result<RoleConfig> {
        let file_name = path.file_name().ok_or_else(|| Error::Validation {
            field: "role_id".to_string(),
            message: "invalid role file path".to_string(),
        })?;
        let roles_dir = resolve_safe_within_dir(base_dir, Path::new("roles"), "roles")?;
        resolve_safe_within_dir(base_dir, &PathBuf::from("roles").join(file_name), "role_id")?;
        resolve_safe_within_dir(&roles_dir, Path::new(file_name), "role_id")?;

        let content = fs::read_to_string(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let role: RoleConfig = toml::from_str(&content).map_err(|source| Error::TomlDe {
            path: path.to_path_buf(),
            source,
        })?;
        role.validate()?;
        let stem = path.file_stem().and_then(|s| s.to_str());
        if stem != Some(role.role_id.as_str()) {
            let stem = stem.unwrap_or_default();
            let id = &role.role_id;
            return Err(Error::Validation {
                field: "role_id".to_string(),
                message: format!(
                    "file '{stem}.toml' declares id '{id}'; the file must be named '{id}.toml'"
                ),
            });
        }

        resolve_safe_within_dir(
            base_dir,
            &PathBuf::from("roles").join(&role.rules_file),
            "rules_file",
        )?;
        let rules_path =
            resolve_safe_within_dir(&roles_dir, Path::new(&role.rules_file), "rules_file")?;
        if !rules_path.exists() {
            return Err(Error::Io {
                path: rules_path,
                source: io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "rules_file '{}' for role '{}' does not exist",
                        role.rules_file, role.role_id
                    ),
                ),
            });
        }

        Ok(role)
    }

    fn read_roles_from_dir(base_dir: &Path) -> Result<Vec<RoleConfig>> {
        let mut roles = Vec::new();
        for path in Self::sorted_toml_entries(base_dir, Path::new("roles"))? {
            let role = Self::read_single_role(base_dir, &path)?;
            upsert_by_key(&mut roles, role, |r| &r.role_id);
        }
        Ok(roles)
    }

    fn read_agents_from_dir(base_dir: &Path) -> Result<Vec<AgentConfig>> {
        let mut agents = Vec::new();
        for path in Self::sorted_toml_entries(base_dir, Path::new("agents"))? {
            let content = fs::read_to_string(&path).map_err(|source| Error::Io {
                path: path.clone(),
                source,
            })?;
            let agent: AgentConfig = toml::from_str(&content).map_err(|source| Error::TomlDe {
                path: path.clone(),
                source,
            })?;
            agent.validate()?;
            let stem = path.file_stem().and_then(|s| s.to_str());
            if stem != Some(agent.agent_id.as_str()) {
                let stem = stem.unwrap_or_default();
                let id = &agent.agent_id;
                return Err(Error::Validation {
                    field: "agent_id".to_string(),
                    message: format!(
                        "file '{stem}.toml' declares id '{id}'; the file must be named '{id}.toml'"
                    ),
                });
            }
            upsert_by_key(&mut agents, agent, |a| &a.agent_id);
        }
        Ok(agents)
    }

    fn read_mcp_servers_file(base_dir: &Path, path: &Path) -> Result<Vec<McpServerConfig>> {
        if !base_dir_exists(base_dir)? {
            return Ok(Vec::new());
        }
        let file_name = path.file_name().ok_or_else(|| Error::Validation {
            field: "mcp/servers.toml".to_string(),
            message: "invalid MCP servers file path".to_string(),
        })?;
        let mcp_dir = resolve_safe_within_dir(base_dir, Path::new("mcp"), "mcp")?;
        match fs::symlink_metadata(&mcp_dir) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(Error::Io {
                    path: mcp_dir,
                    source,
                });
            }
        }
        resolve_safe_within_dir(
            base_dir,
            &PathBuf::from("mcp").join(file_name),
            "mcp/servers.toml",
        )?;
        let servers_path =
            resolve_safe_within_dir(&mcp_dir, Path::new(file_name), "mcp/servers.toml")?;
        match fs::symlink_metadata(&servers_path) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(Error::Io {
                    path: servers_path,
                    source,
                });
            }
        }
        let content = fs::read_to_string(&servers_path).map_err(|source| Error::Io {
            path: servers_path.clone(),
            source,
        })?;
        let file: McpServersFile = toml::from_str(&content).map_err(|source| Error::TomlDe {
            path: servers_path,
            source,
        })?;
        file.validate()?;
        Ok(file.servers)
    }

    fn read_inference_file(base_dir: &Path, path: &Path) -> Result<Vec<InferenceConfig>> {
        if !path.exists() {
            if fs::symlink_metadata(path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                return Err(Error::PathTraversal {
                    path: path.to_path_buf(),
                });
            }
            return Ok(Vec::new());
        }
        if let Ok(rel) = path.strip_prefix(base_dir) {
            resolve_safe_within_dir(base_dir, rel, "inference.toml")?;
        }
        let content = fs::read_to_string(path).map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let file: InferenceFile = toml::from_str(&content).map_err(|source| Error::TomlDe {
            path: path.to_path_buf(),
            source,
        })?;
        file.validate()?;
        Ok(file.inference)
    }
}

fn upsert_by_key<T, F>(items: &mut Vec<T>, item: T, key_fn: F)
where
    F: Fn(&T) -> &str,
{
    let new_key = key_fn(&item);
    if let Some(existing) = items
        .iter_mut()
        .find(|existing| key_fn(existing) == new_key)
    {
        *existing = item;
    } else {
        items.push(item);
    }
}

fn default_roles_with_rules() -> [(RoleConfig, &'static str); 3] {
    [
        (
            RoleConfig {
                role_id: "orchestrator".to_string(),
                display_name: "Orchestrator".to_string(),
                kind: RoleKind::Orchestrator,
                rules_file: "orchestrator.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            concat!(
                "# Orchestrator Role Rules\n\n",
                "You coordinate the stages. You never do the work yourself.\n\n",
                "- Give each allocation clear, self-contained instructions: what to do, which files or areas, and what \"done\" looks like.\n",
                "- Keep each allocation to one concern. Split bigger work across allocations or rounds.\n",
                "- When a Validator reports `Denied`, pass its feedback on word for word.\n",
                "- If you can't tell what the plan step wants, `Escalate` and say what is unclear. Don't guess.\n",
            ),
        ),
        (
            RoleConfig {
                role_id: "coder".to_string(),
                display_name: "Implementation".to_string(),
                kind: RoleKind::Implementer,
                rules_file: "coder.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            concat!(
                "# Implementation Role Rules\n\n",
                "You do only what \"# Your assignment\" says, inside its write scope.\n\n",
                "- Don't fix, improve or reformat anything you weren't asked to change.\n",
                "- If the assignment says no files change, change nothing.\n",
                "- If you need a tool you don't have, or the assignment is unclear, report `Blocked` and say what you need. Don't guess.\n",
                "- Your summary says what you changed, or that you changed nothing.\n",
            ),
        ),
        (
            RoleConfig {
                role_id: "validator".to_string(),
                display_name: "Validator".to_string(),
                kind: RoleKind::Validator,
                rules_file: "validator.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            concat!(
                "# Validator Role Rules\n\n",
                "You check the Implementer's work against the plan step. You never change anything.\n\n",
                "- Compare the plan step and \"# Your assignment\" with the Implementer's latest report in \"# Prior reports\", and with whatever your tools let you inspect.\n",
                "- Confirm only what you can check. When the plan step changes no files, the Implementer's report that it changed nothing is enough.\n",
                "- If the Implementer's report is missing, `Blocked`, or contradicts the plan step, report `Denied`.\n",
                "- Your feedback names exactly what is wrong, so the Implementer can fix it.\n",
            ),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn sample_roles() -> Vec<RoleConfig> {
        vec![
            RoleConfig {
                role_id: "orchestrator".to_string(),
                display_name: "Orchestrator".to_string(),
                kind: RoleKind::Orchestrator,
                rules_file: "orchestrator.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "coder".to_string(),
                display_name: "Implementation".to_string(),
                kind: RoleKind::Implementer,
                rules_file: "coder.md".to_string(),
                allowed_mcp_tools: vec![
                    "filesystem:read_file".to_string(),
                    "filesystem:write_file".to_string(),
                    "cargo:check".to_string(),
                ],
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "validator".to_string(),
                display_name: "Validator".to_string(),
                kind: RoleKind::Validator,
                rules_file: "validator.md".to_string(),
                allowed_mcp_tools: vec!["cargo:*".to_string()],
                skills: Vec::new(),
            },
        ]
    }

    fn sample_agents() -> Vec<AgentConfig> {
        vec![
            AgentConfig {
                agent_id: "cloud-orchestrator".to_string(),
                display_name: "Cloud Orchestrator".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "example-orchestrator".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 65536,
                    keychain_service: "orrery.agent.cloud-orchestrator".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            },
            AgentConfig {
                agent_id: "local-coder".to_string(),
                display_name: "Local Coder".to_string(),
                backend: AgentBackend::LocalModel {
                    inference_id: "coder-14b".to_string(),
                    model: "Qwen2.5-Coder-14B-Instruct-Q4_K_M".to_string(),
                    temperature: 0.1,
                    max_context_tokens: 32768,
                },
            },
            AgentConfig {
                agent_id: "cloud-validator".to_string(),
                display_name: "Cloud Validator".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "example-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 65536,
                    keychain_service: "orrery.agent.cloud-validator".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            },
        ]
    }

    #[test]
    fn toml_round_trip_spec_4_1_project_config() {
        let toml_input = r###"
project_name = "my-service"
plan_path = "STEPPED_IMPLEMENTATION_PLAN.md"
step_marker = "## Step "
execution_mode = "Run"
cycle_count = 0
max_concurrent_agents = 2
max_step_retries = 3
validation_mode = "Auto"
gate_tools = []

[[stages]]
role_id = "orchestrator"
agent_ids = ["cloud-orchestrator"]

[[stages]]
role_id = "coder"
agent_ids = ["local-coder"]

[[stages]]
role_id = "validator"
agent_ids = ["cloud-validator"]

[hooks]
on_step_start = { tool = "git:create_branch", on_failure = "Halt" }
on_step_pass  = { tool = "git:commit", on_failure = "Halt" }
on_step_retry = { tool = "git:restore", on_failure = "Warn" }
on_halt       = { tool = "git:stash", on_failure = "Warn" }
"###;

        let parsed: ProjectConfig = toml::from_str(toml_input).unwrap();
        let roles = sample_roles();
        let agents = sample_agents();
        let warnings = parsed.validate_for_run(&roles, &agents).unwrap();
        assert!(warnings.is_empty());

        let serialized = toml::to_string(&parsed).unwrap();
        let reparsed: ProjectConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn toml_round_trip_spec_4_2_role_config() {
        let toml_input = r#"
role_id = "coder"
display_name = "Implementation"
kind = "Implementer"
rules_file = "coder.md"
allowed_mcp_tools = ["filesystem:read_file", "filesystem:write_file", "cargo:check"]
"#;

        let parsed: RoleConfig = toml::from_str(toml_input).unwrap();
        parsed.validate().unwrap();
        assert!(parsed.is_implementer());
        assert!(!parsed.is_orchestrator());
        assert!(!parsed.is_validator());

        let serialized = toml::to_string(&parsed).unwrap();
        let reparsed: RoleConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn toml_round_trip_spec_4_3_agents_and_inference() {
        let local_toml = r#"
agent_id = "local-coder"
display_name = "Local Coder"
[backend]
type = "LocalModel"
inference_id = "coder-14b"
model = "Qwen2.5-Coder-14B-Instruct-Q4_K_M"
temperature = 0.1
max_context_tokens = 32768
"#;
        let local_agent: AgentConfig = toml::from_str(local_toml).unwrap();
        local_agent.validate().unwrap();
        let local_reparsed: AgentConfig =
            toml::from_str(&toml::to_string(&local_agent).unwrap()).unwrap();
        assert_eq!(local_agent, local_reparsed);

        let cli_toml = r#"
agent_id = "cli-validator"
display_name = "CLI Validator"
[backend]
type = "AgentCli"
image = "registry.example.com/agents/claude-code@sha256:<digest>"
command = ["claude", "-p", "--output-format", "stream-json"]
workspace_mount = "ReadOnly"
memory_limit_mb = 4096
timeout_secs = 1800
keychain_service = "orrery.agent.cli-validator"
keychain_account = "testuser"
secret_env = "ANTHROPIC_API_KEY"
"#;
        let cli_agent: AgentConfig = toml::from_str(cli_toml).unwrap();
        cli_agent.validate().unwrap();
        let cli_reparsed: AgentConfig =
            toml::from_str(&toml::to_string(&cli_agent).unwrap()).unwrap();
        assert_eq!(cli_agent, cli_reparsed);

        let cloud_toml = r#"
agent_id = "cloud-validator"
display_name = "Cloud Validator"
[backend]
type = "CloudApi"
endpoint_url = "https://api.example.com/v1/chat/completions"
model = "example-model"
temperature = 0.0
max_context_tokens = 65536
keychain_service = "orrery.agent.cloud-validator"
keychain_account = "testuser"
"#;
        let cloud_agent: AgentConfig = toml::from_str(cloud_toml).unwrap();
        cloud_agent.validate().unwrap();
        let cloud_reparsed: AgentConfig =
            toml::from_str(&toml::to_string(&cloud_agent).unwrap()).unwrap();
        assert_eq!(cloud_agent, cloud_reparsed);

        let inference_toml = r#"
[[inference]]
inference_id = "coder-14b"
endpoint_url = "http://127.0.0.1:8080"
mode = "Single"
lifecycle = { type = "Container", name = "llama-coder-14b" }
unload_after_stage = true
"#;
        let inf_file: InferenceFile = toml::from_str(inference_toml).unwrap();
        inf_file.validate().unwrap();
        let inf_reparsed: InferenceFile =
            toml::from_str(&toml::to_string(&inf_file).unwrap()).unwrap();
        assert_eq!(inf_file, inf_reparsed);
    }

    #[test]
    fn toml_round_trip_spec_4_4_mcp_servers() {
        let mcp_toml = r#"
[[servers]]
server_id = "filesystem"
transport = { type = "Stdio", command = "mcp-filesystem", args = ["--root", "."] }
write_tools = [{ tool = "write_file", path_args = ["path"] }]

[[servers]]
server_id = "remote"
transport = { type = "StreamableHttp", endpoint_url = "https://mcp.example.com/mcp", keychain_service = "orrery.mcp.remote", keychain_account = "testuser" }
"#;

        let parsed: McpServersFile = toml::from_str(mcp_toml).unwrap();
        parsed.validate().unwrap();
        assert_eq!(parsed.servers.len(), 2);

        let serialized = toml::to_string(&parsed).unwrap();
        let reparsed: McpServersFile = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn stage_count_boundaries_1_and_16_rejected_2_and_15_accepted() {
        let roles = sample_roles();
        let agents = sample_agents();
        let mut cfg = ProjectConfig::default_template("boundary-test");
        assert_eq!(cfg.stages.len(), 3);

        // 1 stage via set_stage_count and direct validate -> rejected
        assert!(cfg.set_stage_count(1).is_err());
        let mut one_stage = cfg.clone();
        one_stage.stages.truncate(1);
        assert!(one_stage.validate(&roles, &agents).is_err());

        // 16 stages via set_stage_count and direct validate -> rejected
        assert!(cfg.set_stage_count(16).is_err());
        let mut sixteen_stages = cfg.clone();
        while sixteen_stages.stages.len() < 16 {
            sixteen_stages.stages.push(StageConfig {
                role_id: "coder".to_string(),
                agent_ids: Vec::new(),
            });
        }
        assert!(sixteen_stages.validate(&roles, &agents).is_err());

        // 2 stages -> accepted
        cfg.set_stage_count(2).unwrap();
        assert_eq!(cfg.stages.len(), 2);
        assert_eq!(cfg.stages[0].role_id, "orchestrator");
        assert!(cfg.validate(&roles, &agents).is_ok());

        // 15 stages -> accepted
        cfg.set_stage_count(15).unwrap();
        assert_eq!(cfg.stages.len(), 15);
        assert!(cfg.validate(&roles, &agents).is_ok());
    }

    #[test]
    fn orchestrator_role_placement_and_uniqueness_invariants() {
        let mut roles = sample_roles();
        roles.push(RoleConfig {
            role_id: "lead-orch".to_string(),
            display_name: "Lead Orchestrator".to_string(),
            kind: RoleKind::Orchestrator,
            rules_file: "orchestrator.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        });
        let agents = sample_agents();

        // Orchestrator not at stage 0 (stage 0 is coder, stage 1 is lead-orch) -> rejected
        let mut not_at_zero = ProjectConfig::default_template("orch-test");
        not_at_zero.stages[0].role_id = "coder".to_string();
        not_at_zero.stages[1].role_id = "lead-orch".to_string();
        assert!(not_at_zero.validate(&roles, &agents).is_err());

        // No orchestrator stage at all -> rejected
        let mut no_orch = ProjectConfig::default_template("orch-test");
        no_orch.stages[0].role_id = "coder".to_string();
        assert!(no_orch.validate(&roles, &agents).is_err());

        // Two orchestrator stages (stage 0 and stage 1 both have orchestrator kind) -> rejected
        let mut two_orchs = ProjectConfig::default_template("orch-test");
        two_orchs.stages[1].role_id = "lead-orch".to_string();
        assert!(two_orchs.validate(&roles, &agents).is_err());

        // Setting literal "orchestrator" on stage 1 via set_stage_role -> rejected
        let mut cfg = ProjectConfig::default_template("orch-test");
        assert!(cfg.set_stage_role(1, "orchestrator").is_err());
    }

    #[test]
    fn stage_agent_count_boundaries_and_run_validation() {
        let roles = sample_roles();
        let agents = sample_agents();
        let mut cfg = ProjectConfig::default_template("agent-count-test");

        // Staging allows 0 agents, but validate_for_run rejects 0 agents
        assert!(cfg.validate(&roles, &agents).is_ok());
        assert!(cfg.validate_for_run(&roles, &agents).is_err());

        // Stage 0 (orchestrator) allows 1 agent, rejects a 2nd agent
        cfg.assign_agent(0, "cloud-orchestrator").unwrap();
        assert!(cfg.assign_agent(0, "cloud-orchestrator").is_err());

        // Stage 1 (implementer) accepts up to 15 agents, rejects the 16th
        for _ in 0..15 {
            cfg.assign_agent(1, "local-coder").unwrap();
        }
        assert_eq!(cfg.stages[1].agent_ids.len(), 15);
        assert!(cfg.validate(&roles, &agents).is_ok());
        assert!(cfg.assign_agent(1, "local-coder").is_err());

        // Direct mutation to 16 agents is also rejected by validate
        let mut sixteen_agents = cfg.clone();
        sixteen_agents
            .stages
            .get_mut(1)
            .unwrap()
            .agent_ids
            .push("local-coder".to_string());
        assert!(sixteen_agents.validate(&roles, &agents).is_err());

        // Stage 2 still has 0 agents, so validate_for_run fails until stage 2 gets at least 1 agent
        assert!(cfg.validate_for_run(&roles, &agents).is_err());
        cfg.assign_agent(2, "cloud-validator").unwrap();
        assert!(cfg.validate_for_run(&roles, &agents).is_ok());

        // remove_agent and clear_stage work and maintain invariants
        cfg.remove_agent(1, "local-coder").unwrap();
        assert_eq!(cfg.stages[1].agent_ids.len(), 14);
        assert!(cfg.remove_agent(1, "nonexistent-agent").is_err());
        cfg.clear_stage(1).unwrap();
        assert!(cfg.stages[1].agent_ids.is_empty());
        assert!(cfg.validate(&roles, &agents).is_ok());
        assert!(cfg.validate_for_run(&roles, &agents).is_err());
    }

    #[test]
    fn effective_validation_mode_and_gate_warnings() {
        let roles = sample_roles();
        let agents = sample_agents();

        // 3-stage template includes validator -> Auto resolves to Agents, no warnings
        let cfg_with_validator = ProjectConfig::default_template("val-test");
        assert_eq!(
            cfg_with_validator.effective_validation_mode(&roles),
            ValidationMode::Agents
        );
        let warnings = cfg_with_validator.validate(&roles, &agents).unwrap();
        assert!(warnings.is_empty());

        // 2-stage workflow without validator -> Auto resolves to GateAndOperator
        let mut cfg_without_validator = ProjectConfig::default_template("val-test");
        cfg_without_validator.set_stage_count(2).unwrap();
        assert_eq!(
            cfg_without_validator.effective_validation_mode(&roles),
            ValidationMode::GateAndOperator
        );

        // Empty gate_tools in GateAndOperator emits a warning
        let warnings = cfg_without_validator.validate(&roles, &agents).unwrap();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].to_string().contains("EMPTY_GATE_TOOLS"));

        // Non-empty gate_tools in GateAndOperator clears the warning
        cfg_without_validator.gate_tools = vec!["cargo:test".to_string()];
        let warnings = cfg_without_validator.validate(&roles, &agents).unwrap();
        assert!(warnings.is_empty());

        // Explicit Agents mode without a validator stage is rejected
        cfg_without_validator.validation_mode = ValidationMode::Agents;
        assert!(cfg_without_validator.validate(&roles, &agents).is_err());
    }

    #[test]
    fn embedded_secrets_rejected_across_agent_backends() {
        let base_local = AgentConfig {
            agent_id: "local-coder".to_string(),
            display_name: "Local Coder".to_string(),
            backend: AgentBackend::LocalModel {
                inference_id: "coder-14b".to_string(),
                model: "Qwen2.5-Coder-14B-Instruct-Q4_K_M".to_string(),
                temperature: 0.1,
                max_context_tokens: 32768,
            },
        };
        base_local.validate_no_embedded_secrets().unwrap();

        for secret in [
            "sk-live-secret-12345",
            "Bearer eyJhbGciOi",
            "AIzaSyDa1234567890",
            "ghp_1234567890abcdef",
            "xoxb-slack-token",
        ] {
            let mut bad_cloud = AgentConfig {
                agent_id: "cloud-1".to_string(),
                display_name: "Cloud".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "example-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 8192,
                    keychain_service: "orrery.agent.cloud".to_string(),
                    keychain_account: secret.to_string(),
                },
            };
            assert!(
                matches!(
                    bad_cloud.validate_no_embedded_secrets(),
                    Err(Error::Security { .. })
                ),
                "expected embedded secret '{secret}' to be rejected"
            );

            bad_cloud.backend = AgentBackend::AgentCli {
                image: "registry.example.com/agent:1.0.0".to_string(),
                command: vec!["agent".to_string(), format!("--token={secret}")],
                workspace_mount: WorkspaceMount::ReadOnly,
                memory_limit_mb: 1024,
                timeout_secs: 60,
                keychain_service: None,
                keychain_account: None,
                secret_env: None,
                cargo_cache_dir: None,
            };
            assert!(matches!(
                bad_cloud.validate_no_embedded_secrets(),
                Err(Error::Security { .. })
            ));
        }
    }

    #[test]
    fn tool_id_mapping_and_validation_rules() {
        // Valid mapping
        let mapped = format_mapped_tool_name("filesystem", "read_file").unwrap();
        assert_eq!(mapped, "filesystem__read_file");

        // Exact 64-character boundary: 30 + 2 ("__") + 32 = 64 -> accepted
        let server_30 = "s".repeat(30);
        let tool_32 = "t".repeat(32);
        let mapped_64 = format_mapped_tool_name(&server_30, &tool_32).unwrap();
        assert_eq!(mapped_64.len(), 64);

        // 65-character boundary: 30 + 2 ("__") + 33 = 65 -> rejected
        let tool_33 = "t".repeat(33);
        assert!(format_mapped_tool_name(&server_30, &tool_33).is_err());

        // Double underscore inside server_id or tool is rejected
        assert!(format_mapped_tool_name("bad__srv", "tool").is_err());
        assert!(format_mapped_tool_name("srv", "bad__tool").is_err());

        // Invalid characters rejected
        assert!(format_mapped_tool_name("srv.1", "tool").is_err());
        assert!(format_mapped_tool_name("srv", "tool/name").is_err());

        // Role tool patterns: server:tool and server:* accepted, *:* rejected
        assert!(validate_role_tool_pattern("cargo:check", "allowed").is_ok());
        assert!(validate_role_tool_pattern("cargo:*", "allowed").is_ok());
        assert!(validate_role_tool_pattern("*:*", "allowed").is_err());
        assert!(validate_role_tool_pattern("*:check", "allowed").is_err());

        // Concrete tool refs (gate_tools / hooks) reject wildcards
        assert!(validate_concrete_tool_ref("cargo:*", "gate_tools").is_err());
    }

    #[test]
    fn project_invariants_step_marker_plan_path_concurrency_and_unknown_refs() {
        let roles = sample_roles();
        let agents = sample_agents();

        let mut bad_marker = ProjectConfig::default_template("p");
        bad_marker.step_marker = "   ".to_string();
        assert!(bad_marker.validate(&roles, &agents).is_err());

        let mut bad_path = ProjectConfig::default_template("p");
        bad_path.plan_path = PathBuf::from("../outside.md");
        assert!(matches!(
            bad_path.validate(&roles, &agents),
            Err(Error::PathTraversal { .. })
        ));

        let mut abs_path = ProjectConfig::default_template("p");
        abs_path.plan_path = PathBuf::from("/etc/passwd");
        assert!(matches!(
            abs_path.validate(&roles, &agents),
            Err(Error::PathTraversal { .. })
        ));

        let mut bad_concurrency = ProjectConfig::default_template("p");
        bad_concurrency.max_concurrent_agents = 0;
        assert!(bad_concurrency.validate(&roles, &agents).is_err());

        let mut unknown_role = ProjectConfig::default_template("p");
        unknown_role.stages[1].role_id = "missing-role".to_string();
        assert!(unknown_role.validate(&roles, &agents).is_err());

        let mut unknown_agent = ProjectConfig::default_template("p");
        unknown_agent.stages[1].agent_ids = vec!["missing-agent".to_string()];
        assert!(unknown_agent.validate(&roles, &agents).is_err());
    }

    #[test]
    fn deny_unknown_fields_enforced_on_all_schemas() {
        assert!(
            toml::from_str::<ProjectConfig>(
                r###"
project_name = "x"
plan_path = "PLAN.md"
step_marker = "## Step "
execution_mode = "Run"
cycle_count = 0
max_concurrent_agents = 1
max_step_retries = 1
validation_mode = "Auto"
unexpected_field = true
[[stages]]
role_id = "orchestrator"
[[stages]]
role_id = "coder"
"###
            )
            .is_err()
        );

        assert!(
            toml::from_str::<RoleConfig>(
                r#"
role_id = "coder"
display_name = "Coder"
kind = "Implementer"
rules_file = "coder.md"
extra = "nope"
"#
            )
            .is_err()
        );

        assert!(
            toml::from_str::<AgentConfig>(
                r#"
agent_id = "a"
display_name = "A"
extra = 1
[backend]
type = "LocalModel"
inference_id = "coder-14b"
model = "m"
temperature = 0.0
max_context_tokens = 1024
"#
            )
            .is_err()
        );

        assert!(
            toml::from_str::<McpServersFile>(
                r#"
[[servers]]
server_id = "fs"
transport = { type = "Stdio", command = "mcp-fs" }
unknown = 123
"#
            )
            .is_err()
        );
    }

    #[test]
    fn role_is_writer_detects_write_tools_and_rw_agent_cli() {
        let servers = vec![McpServerConfig {
            server_id: "filesystem".to_string(),
            transport: McpTransportConfig::Stdio {
                command: "mcp-filesystem".to_string(),
                args: Vec::new(),
            },
            write_tools: vec![WriteToolSpec {
                tool: "write_file".to_string(),
                path_args: vec!["path".to_string()],
            }],
        }];

        let read_only_role = RoleConfig {
            role_id: "reader".to_string(),
            display_name: "Reader".to_string(),
            kind: RoleKind::Validator,
            rules_file: "reader.md".to_string(),
            allowed_mcp_tools: vec!["filesystem:read_file".to_string()],
            skills: Vec::new(),
        };
        assert!(!read_only_role.is_writer(&servers, &[]));

        let exact_writer_role = RoleConfig {
            allowed_mcp_tools: vec!["filesystem:write_file".to_string()],
            ..read_only_role.clone()
        };
        assert!(exact_writer_role.is_writer(&servers, &[]));

        let wildcard_writer_role = RoleConfig {
            allowed_mcp_tools: vec!["filesystem:*".to_string()],
            ..read_only_role.clone()
        };
        assert!(wildcard_writer_role.is_writer(&servers, &[]));

        let rw_cli_agent = AgentConfig {
            agent_id: "cli-rw".to_string(),
            display_name: "CLI RW".to_string(),
            backend: AgentBackend::AgentCli {
                image: "registry.example.com/cli:1.0.0".to_string(),
                command: vec!["cli".to_string()],
                workspace_mount: WorkspaceMount::ReadWrite,
                memory_limit_mb: 2048,
                timeout_secs: 300,
                keychain_service: None,
                keychain_account: None,
                secret_env: None,
                cargo_cache_dir: None,
            },
        };
        assert!(read_only_role.is_writer(&servers, &[rw_cli_agent]));
    }

    #[test]
    fn hooks_and_inference_validation_edges() {
        let mut hooks = HooksConfig::default();
        assert!(hooks.is_empty());

        let hook = HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        };
        for event in [
            HookEvent::StepStart,
            HookEvent::StepPass,
            HookEvent::StepRetry,
            HookEvent::Halt,
        ] {
            hooks.set(event, hook.clone());
            assert_eq!(hooks.get(event), Some(&hook));
            hooks.validate().unwrap();
            hooks.clear(event);
            assert!(hooks.get(event).is_none());
        }

        let mut inf = InferenceConfig {
            inference_id: "coder-14b".to_string(),
            endpoint_url: "http://127.0.0.1:8080".to_string(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::Container {
                name: "llama-coder-14b".to_string(),
            },
            unload_after_stage: true,
            startup_timeout_secs: 300,
        };
        inf.validate().unwrap();

        inf.inference_id = String::new();
        assert!(inf.validate().is_err());
        inf.inference_id = "coder-14b".to_string();

        inf.startup_timeout_secs = 0;
        assert!(inf.validate().is_err());
        inf.startup_timeout_secs = 300;
    }

    #[test]
    fn inference_defaults() {
        let toml_input = r#"
inference_id = "coder-14b"
endpoint_url = "http://127.0.0.1:8080"
"#;
        let inf: InferenceConfig = toml::from_str(toml_input).unwrap();
        assert_eq!(inf.mode, InferenceMode::Single);
        assert_eq!(inf.lifecycle, InferenceLifecycle::External);
        assert!(inf.unload_after_stage);
        assert_eq!(inf.startup_timeout_secs, 300);
        inf.validate().unwrap();
    }

    #[test]
    fn inference_spec_examples_round_trip() {
        let toml_input = r#"
# Single-model llama-server in an existing container
[[inference]]
inference_id = "coder-14b"
endpoint_url = "http://127.0.0.1:8080"
mode = "Single"
lifecycle = { type = "Container", name = "llama-coder-14b" }
unload_after_stage = true

# Router-mode llama-server defined in a compose file
[[inference]]
inference_id = "router"
endpoint_url = "http://127.0.0.1:8081"
mode = "Router"
lifecycle = { type = "Compose", file = "docker-models/router/compose.yaml", service = "llama" }

# Already running; Orrery only talks HTTP
[[inference]]
inference_id = "always-on"
endpoint_url = "http://127.0.0.1:8082"
lifecycle = { type = "External" }
"#;
        let parsed: InferenceFile = toml::from_str(toml_input).unwrap();
        parsed.validate().unwrap();
        assert_eq!(parsed.inference.len(), 3);
        assert_eq!(parsed.inference[0].inference_id, "coder-14b");
        assert_eq!(parsed.inference[0].mode, InferenceMode::Single);
        assert_eq!(
            parsed.inference[0].lifecycle,
            InferenceLifecycle::Container {
                name: "llama-coder-14b".to_string()
            }
        );
        assert_eq!(parsed.inference[1].inference_id, "router");
        assert_eq!(parsed.inference[1].mode, InferenceMode::Router);
        assert_eq!(
            parsed.inference[1].lifecycle,
            InferenceLifecycle::Compose {
                file: PathBuf::from("docker-models/router/compose.yaml"),
                service: Some("llama".to_string()),
            }
        );
        assert_eq!(parsed.inference[2].inference_id, "always-on");
        assert_eq!(parsed.inference[2].mode, InferenceMode::Single);
        assert_eq!(parsed.inference[2].lifecycle, InferenceLifecycle::External);

        let serialized = toml::to_string(&parsed).unwrap();
        let reparsed: InferenceFile = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn inference_chat_url_trims_slash() {
        let with_slash = InferenceConfig {
            inference_id: "coder-14b".to_string(),
            endpoint_url: "http://127.0.0.1:8080/".to_string(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::External,
            unload_after_stage: true,
            startup_timeout_secs: 300,
        };
        assert_eq!(
            with_slash.chat_url(),
            "http://127.0.0.1:8080/v1/chat/completions"
        );

        let without_slash = InferenceConfig {
            endpoint_url: "http://127.0.0.1:8080".to_string(),
            ..with_slash
        };
        assert_eq!(
            without_slash.chat_url(),
            "http://127.0.0.1:8080/v1/chat/completions"
        );
    }

    #[test]
    fn inference_rejects_bad_endpoint() {
        for bad_endpoint in ["127.0.0.1:8080", "ftp://x", "http://", "https://", ""] {
            let inf = InferenceConfig {
                inference_id: "coder-14b".to_string(),
                endpoint_url: bad_endpoint.to_string(),
                mode: InferenceMode::Single,
                lifecycle: InferenceLifecycle::External,
                unload_after_stage: true,
                startup_timeout_secs: 300,
            };
            assert!(
                matches!(inf.validate(), Err(Error::Validation { .. })),
                "expected endpoint '{bad_endpoint}' to be rejected"
            );
        }
    }

    #[test]
    fn inference_rejects_empty_container_and_compose() {
        let empty_container = InferenceConfig {
            inference_id: "coder-14b".to_string(),
            endpoint_url: "http://127.0.0.1:8080".to_string(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::Container {
                name: String::new(),
            },
            unload_after_stage: true,
            startup_timeout_secs: 300,
        };
        assert!(matches!(
            empty_container.validate(),
            Err(Error::Validation { .. })
        ));

        let empty_compose = InferenceConfig {
            lifecycle: InferenceLifecycle::Compose {
                file: PathBuf::from(""),
                service: None,
            },
            ..empty_container.clone()
        };
        assert!(matches!(
            empty_compose.validate(),
            Err(Error::Validation { .. })
        ));

        let empty_compose_service = InferenceConfig {
            lifecycle: InferenceLifecycle::Compose {
                file: PathBuf::from("docker-models/router/compose.yaml"),
                service: Some("   ".to_string()),
            },
            ..empty_container
        };
        assert!(matches!(
            empty_compose_service.validate(),
            Err(Error::Validation { .. })
        ));
    }

    #[test]
    fn inference_rejects_removed_fields() {
        for removed_line in [
            r#"image = "registry.example.com/llama-server:v0.9.0""#,
            r#"gpu = "All""#,
            r#"host_port = 8080"#,
            concat!("models_", r#"volume = "models""#),
        ] {
            let toml_input = format!(
                "inference_id = \"coder-14b\"\nendpoint_url = \"http://127.0.0.1:8080\"\n{removed_line}\n"
            );
            assert!(
                toml::from_str::<InferenceConfig>(&toml_input).is_err(),
                "expected removed field line '{removed_line}' to fail deserialization"
            );
        }
    }

    #[test]
    fn inference_rejects_embedded_secret_in_endpoint() {
        let inf = InferenceConfig {
            inference_id: "coder-14b".to_string(),
            endpoint_url: "http://127.0.0.1:8080?key=sk-ABCDEFGH12345678".to_string(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::External,
            unload_after_stage: true,
            startup_timeout_secs: 300,
        };
        assert!(matches!(inf.validate(), Err(Error::Security { .. })));
    }

    #[test]
    fn config_store_init_project_layout_matches_spec_4() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();

        let created_cfg = store.init_project("demo-service").unwrap();
        assert_eq!(created_cfg.project_name, "demo-service");
        assert_eq!(created_cfg.stages.len(), 3);

        let orrery_dir = store.orrery_dir();
        assert!(orrery_dir.join("project.toml").is_file());
        for sub in ["roles", "agents", "mcp", "checkpoints", "agent_io", "logs"] {
            assert!(
                orrery_dir.join(sub).is_dir(),
                "expected directory .orrery/{sub}"
            );
        }

        for role_id in ["orchestrator", "coder", "validator"] {
            assert!(
                orrery_dir
                    .join("roles")
                    .join(format!("{role_id}.toml"))
                    .is_file()
            );
            assert!(
                orrery_dir
                    .join("roles")
                    .join(format!("{role_id}.md"))
                    .is_file()
            );
            let rules_content = store.load_role_rules(role_id).unwrap();
            assert!(!rules_content.trim().is_empty());
        }

        let loaded_proj = store.load_project().unwrap();
        assert_eq!(loaded_proj, created_cfg);

        let loaded_roles = store.load_roles().unwrap();
        assert_eq!(loaded_roles.len(), 3);
        let warnings = loaded_proj.validate(&loaded_roles, &[]).unwrap();
        assert!(warnings.is_empty());
    }

    #[test]
    fn config_store_missing_optional_files_load_as_empty() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();

        assert!(store.load_roles().unwrap().is_empty());
        assert!(store.load_agents().unwrap().is_empty());
        assert!(store.load_mcp_servers().unwrap().is_empty());
        assert!(store.load_inference().unwrap().is_empty());
    }

    #[test]
    fn config_store_layering_global_first_project_replaces_by_id() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();

        let global_dir = store.global_dir().unwrap();
        let global_roles_dir = global_dir.join("roles");
        let global_agents_dir = global_dir.join("agents");
        let global_mcp_dir = global_dir.join("mcp");
        fs::create_dir_all(&global_roles_dir).unwrap();
        fs::create_dir_all(&global_agents_dir).unwrap();
        fs::create_dir_all(&global_mcp_dir).unwrap();

        // Global roles: "coder" (with global tools) and "auditor" (global-only)
        let global_coder = RoleConfig {
            role_id: "coder".to_string(),
            display_name: "Global Coder".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "coder.md".to_string(),
            allowed_mcp_tools: vec!["filesystem:read_file".to_string()],
            skills: Vec::new(),
        };
        let global_auditor = RoleConfig {
            role_id: "auditor".to_string(),
            display_name: "Global Auditor".to_string(),
            kind: RoleKind::Validator,
            rules_file: "auditor.md".to_string(),
            allowed_mcp_tools: vec!["cargo:clippy".to_string()],
            skills: Vec::new(),
        };
        atomic_write(
            &global_roles_dir.join("coder.toml"),
            toml::to_string_pretty(&global_coder).unwrap().as_bytes(),
        )
        .unwrap();
        atomic_write(&global_roles_dir.join("coder.md"), b"global coder rules").unwrap();
        atomic_write(
            &global_roles_dir.join("auditor.toml"),
            toml::to_string_pretty(&global_auditor).unwrap().as_bytes(),
        )
        .unwrap();
        atomic_write(
            &global_roles_dir.join("auditor.md"),
            b"global auditor rules",
        )
        .unwrap();

        // Project overrides "coder" (different display_name, allowed_mcp_tools empty -> replaces, does NOT merge!)
        let project_coder = RoleConfig {
            role_id: "coder".to_string(),
            display_name: "Project Coder".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "coder.md".to_string(),
            allowed_mcp_tools: vec!["cargo:check".to_string()],
            skills: Vec::new(),
        };
        store
            .save_role(&project_coder, "project coder rules")
            .unwrap();

        let roles = store.load_roles().unwrap();
        assert_eq!(roles.len(), 2);
        assert_eq!(roles[0].role_id, "auditor");
        assert_eq!(roles[0].display_name, "Global Auditor");
        assert_eq!(roles[1].role_id, "coder");
        assert_eq!(roles[1].display_name, "Project Coder");
        assert_eq!(roles[1].allowed_mcp_tools, vec!["cargo:check".to_string()]);
        assert_eq!(
            store.load_role_rules("coder").unwrap(),
            "project coder rules"
        );
        assert_eq!(
            store.load_role_rules("auditor").unwrap(),
            "global auditor rules"
        );

        // Global agents: "shared-agent" and "global-only-agent"
        let global_shared_agent = AgentConfig {
            agent_id: "shared-agent".to_string(),
            display_name: "Global Shared".to_string(),
            backend: AgentBackend::LocalModel {
                inference_id: "coder-14b".to_string(),
                model: "Qwen2.5-Coder-7B-Instruct-Q4_K_M".to_string(),
                temperature: 0.2,
                max_context_tokens: 16384,
            },
        };
        let global_only_agent = AgentConfig {
            agent_id: "global-only-agent".to_string(),
            display_name: "Global Only".to_string(),
            backend: AgentBackend::LocalModel {
                inference_id: "coder-14b".to_string(),
                model: "Qwen2.5-Coder-14B-Instruct-Q4_K_M".to_string(),
                temperature: 0.1,
                max_context_tokens: 32768,
            },
        };
        atomic_write(
            &global_agents_dir.join("shared-agent.toml"),
            toml::to_string_pretty(&global_shared_agent)
                .unwrap()
                .as_bytes(),
        )
        .unwrap();
        atomic_write(
            &global_agents_dir.join("global-only-agent.toml"),
            toml::to_string_pretty(&global_only_agent)
                .unwrap()
                .as_bytes(),
        )
        .unwrap();

        // Project overrides "shared-agent" with CloudApi backend
        let project_shared_agent = AgentConfig {
            agent_id: "shared-agent".to_string(),
            display_name: "Project Shared Cloud".to_string(),
            backend: AgentBackend::CloudApi {
                endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                model: "example-pro".to_string(),
                temperature: 0.0,
                max_context_tokens: 65536,
                keychain_service: "orrery.agent.shared".to_string(),
                keychain_account: "testuser".to_string(),
            },
        };
        store.save_agent(&project_shared_agent).unwrap();

        let agents = store.load_agents().unwrap();
        assert_eq!(agents.len(), 2);
        let resolved_shared = agents
            .iter()
            .find(|a| a.agent_id == "shared-agent")
            .unwrap();
        assert_eq!(resolved_shared, &project_shared_agent);
        assert!(agents.iter().any(|a| a.agent_id == "global-only-agent"));

        // Global MCP servers: "filesystem" and "git"
        let global_mcp = McpServersFile {
            servers: vec![
                McpServerConfig {
                    server_id: "filesystem".to_string(),
                    transport: McpTransportConfig::Stdio {
                        command: "global-mcp-fs".to_string(),
                        args: vec!["--readonly".to_string()],
                    },
                    write_tools: Vec::new(),
                },
                McpServerConfig {
                    server_id: "git".to_string(),
                    transport: McpTransportConfig::Stdio {
                        command: "mcp-git".to_string(),
                        args: Vec::new(),
                    },
                    write_tools: Vec::new(),
                },
            ],
        };
        atomic_write(
            &global_mcp_dir.join("servers.toml"),
            toml::to_string_pretty(&global_mcp).unwrap().as_bytes(),
        )
        .unwrap();

        // Project overrides "filesystem" and adds "cargo"
        let project_fs = McpServerConfig {
            server_id: "filesystem".to_string(),
            transport: McpTransportConfig::Stdio {
                command: "project-mcp-fs".to_string(),
                args: vec!["--root".to_string(), ".".to_string()],
            },
            write_tools: vec![WriteToolSpec {
                tool: "write_file".to_string(),
                path_args: vec!["path".to_string()],
            }],
        };
        let project_cargo = McpServerConfig {
            server_id: "cargo".to_string(),
            transport: McpTransportConfig::Stdio {
                command: "mcp-cargo".to_string(),
                args: Vec::new(),
            },
            write_tools: Vec::new(),
        };
        store.save_mcp_server(&project_fs).unwrap();
        store.save_mcp_server(&project_cargo).unwrap();

        let mcp_servers = store.load_mcp_servers().unwrap();
        assert_eq!(mcp_servers.len(), 3);
        assert_eq!(mcp_servers[0], project_fs);
        assert_eq!(mcp_servers[1].server_id, "git");
        assert_eq!(mcp_servers[2], project_cargo);

        // Global inference: "coder-14b" (port 8080) and "router" (port 8081)
        let router_compose_path = global_dir
            .join("docker-models")
            .join("router")
            .join("compose.yaml");
        atomic_write(&router_compose_path, b"services:\n  llama:\n    image: x\n").unwrap();
        let canonical_router_compose = fs::canonicalize(&router_compose_path).unwrap();

        let global_inf = InferenceFile {
            inference: vec![
                InferenceConfig {
                    inference_id: "coder-14b".to_string(),
                    endpoint_url: "http://127.0.0.1:8080".to_string(),
                    mode: InferenceMode::Single,
                    lifecycle: InferenceLifecycle::Container {
                        name: "llama-coder-14b".to_string(),
                    },
                    unload_after_stage: true,
                    startup_timeout_secs: 300,
                },
                InferenceConfig {
                    inference_id: "router".to_string(),
                    endpoint_url: "http://127.0.0.1:8081".to_string(),
                    mode: InferenceMode::Router,
                    lifecycle: InferenceLifecycle::Compose {
                        file: PathBuf::from("docker-models/router/compose.yaml"),
                        service: Some("llama".to_string()),
                    },
                    unload_after_stage: true,
                    startup_timeout_secs: 300,
                },
            ],
        };
        atomic_write(
            &global_dir.join("inference.toml"),
            toml::to_string_pretty(&global_inf).unwrap().as_bytes(),
        )
        .unwrap();

        // Project overrides "coder-14b" via save_inference
        let project_coder_inf = InferenceConfig {
            inference_id: "coder-14b".to_string(),
            endpoint_url: "http://127.0.0.1:18080".to_string(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::Container {
                name: "project-llama-coder-14b".to_string(),
            },
            unload_after_stage: false,
            startup_timeout_secs: 120,
        };
        store.save_inference(&project_coder_inf).unwrap();

        let loaded_inf = store.load_inference().unwrap();
        assert_eq!(loaded_inf.len(), 2);
        assert_eq!(loaded_inf[0], project_coder_inf);
        assert_eq!(loaded_inf[1].inference_id, "router");
        assert_eq!(
            loaded_inf[1].lifecycle,
            InferenceLifecycle::Compose {
                file: canonical_router_compose,
                service: Some("llama".to_string()),
            }
        );
    }

    #[test]
    fn overridden_machine_compose_file_is_not_resolved() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        let global_dir = store.global_dir().unwrap();

        let router = InferenceConfig {
            inference_id: "router".to_string(),
            endpoint_url: "http://127.0.0.1:8081".to_string(),
            mode: InferenceMode::Router,
            lifecycle: InferenceLifecycle::Compose {
                file: PathBuf::from("missing/compose.yaml"),
                service: None,
            },
            unload_after_stage: true,
            startup_timeout_secs: 300,
        };
        atomic_write(
            &global_dir.join("inference.toml"),
            toml::to_string_pretty(&InferenceFile {
                inference: vec![router],
            })
            .unwrap()
            .as_bytes(),
        )
        .unwrap();

        let project_router = InferenceConfig {
            inference_id: "router".to_string(),
            endpoint_url: "http://127.0.0.1:18081".to_string(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::External,
            unload_after_stage: false,
            startup_timeout_secs: 120,
        };
        store.save_inference(&project_router).unwrap();

        assert_eq!(store.load_inference().unwrap(), vec![project_router]);
    }

    #[test]
    fn config_store_rejects_parent_traversal_and_symlink_escapes() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let outside_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("symlink-test").unwrap();

        // Safe relative path (existing and not-yet-existing) succeeds
        let resolved_plan = store
            .resolve_safe_path("STEPPED_IMPLEMENTATION_PLAN.md")
            .unwrap();
        assert!(resolved_plan.starts_with(store.project_root()));
        let resolved_nested = store.resolve_safe_path("docs/sub/plan.md").unwrap();
        assert!(resolved_nested.starts_with(store.project_root()));

        // Parent traversal `..` and absolute paths rejected
        assert!(matches!(
            store.resolve_safe_path("../outside.md"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.resolve_safe_path("docs/../../outside.md"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.resolve_safe_path("/etc/passwd"),
            Err(Error::PathTraversal { .. })
        ));

        // Direct file symlink escaping project_root
        let outside_file = outside_tmp.path().join("secret_plan.md");
        fs::write(&outside_file, "# Outside Plan").unwrap();
        let escape_link = proj_tmp.path().join("escape_plan.md");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside_file, &escape_link).unwrap();

        assert!(matches!(
            store.resolve_safe_path("escape_plan.md"),
            Err(Error::PathTraversal { .. })
        ));

        // Directory symlink escaping project_root (even for a non-existent child file)
        let escape_dir_link = proj_tmp.path().join("linked_dir");
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside_tmp.path(), &escape_dir_link).unwrap();

        assert!(matches!(
            store.resolve_safe_path("linked_dir/future_file.md"),
            Err(Error::PathTraversal { .. })
        ));

        // Dangling symlink rejected
        let dangling_link = proj_tmp.path().join("dangling.md");
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside_tmp.path().join("does_not_exist.md"), &dangling_link)
            .unwrap();

        assert!(matches!(
            store.resolve_safe_path("dangling.md"),
            Err(Error::PathTraversal { .. })
        ));

        // Symlinked agent .toml inside .orrery/agents/ pointing outside is rejected on load_agents
        let outside_agent = outside_tmp.path().join("rogue.toml");
        fs::write(
            &outside_agent,
            r#"
agent_id = "rogue"
display_name = "Rogue"
[backend]
type = "LocalModel"
inference_id = "coder-14b"
model = "m"
temperature = 0.0
max_context_tokens = 1024
"#,
        )
        .unwrap();
        let agent_link = store.orrery_dir().join("agents").join("rogue.toml");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside_agent, &agent_link).unwrap();
        assert!(matches!(
            store.load_agents(),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[test]
    fn config_store_atomic_save_leaves_no_temp_files_and_supports_remove() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("atomic-test").unwrap();

        let agent = sample_agents().into_iter().next().unwrap();
        store.save_agent(&agent).unwrap();

        let mcp = McpServerConfig {
            server_id: "filesystem".to_string(),
            transport: McpTransportConfig::Stdio {
                command: "mcp-filesystem".to_string(),
                args: Vec::new(),
            },
            write_tools: Vec::new(),
        };
        store.save_mcp_server(&mcp).unwrap();

        let inf = InferenceConfig {
            inference_id: "coder-14b".to_string(),
            endpoint_url: "http://127.0.0.1:8080".to_string(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::Container {
                name: "llama-coder-14b".to_string(),
            },
            unload_after_stage: true,
            startup_timeout_secs: 300,
        };
        store.save_inference(&inf).unwrap();

        // Check that no temporary files remain in any .orrery subdirectory
        for dir in [
            store.orrery_dir(),
            store.orrery_dir().join("roles"),
            store.orrery_dir().join("agents"),
            store.orrery_dir().join("mcp"),
        ] {
            for entry in fs::read_dir(&dir).unwrap() {
                let name = entry.unwrap().file_name().to_string_lossy().into_owned();
                assert!(
                    !name.contains(".tmp."),
                    "unexpected leftover temp file '{name}' in {}",
                    dir.display()
                );
            }
        }

        // Remove agent, role, MCP server, and inference; verify removal and error on second remove
        store.remove_agent(&agent.agent_id).unwrap();
        assert!(store.load_agents().unwrap().is_empty());
        assert!(store.remove_agent(&agent.agent_id).is_err());

        store.remove_role("validator").unwrap();
        assert_eq!(store.load_roles().unwrap().len(), 2);
        assert!(
            !store
                .orrery_dir()
                .join("roles")
                .join("validator.md")
                .exists()
        );
        assert!(store.remove_role("validator").is_err());

        store.remove_mcp_server("filesystem").unwrap();
        assert!(store.load_mcp_servers().unwrap().is_empty());
        assert!(store.remove_mcp_server("filesystem").is_err());

        store.remove_inference("coder-14b").unwrap();
        assert!(store.load_inference().unwrap().is_empty());
        assert!(store.remove_inference("coder-14b").is_err());
    }

    #[test]
    fn project_compose_resolves_under_orrery() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("compose-proj").unwrap();

        let compose_path = store.orrery_dir().join("compose").join("router.yaml");
        atomic_write(&compose_path, b"services:\n  llama:\n    image: x\n").unwrap();
        let expected_canonical = fs::canonicalize(&compose_path).unwrap();

        let resolved = resolve_compose_file(
            Path::new("compose/router.yaml"),
            ConfigScope::Project,
            proj_tmp.path(),
            None,
        )
        .unwrap();
        assert_eq!(resolved, expected_canonical);

        let router_inf = InferenceConfig {
            inference_id: "router".to_string(),
            endpoint_url: "http://127.0.0.1:8081".to_string(),
            mode: InferenceMode::Router,
            lifecycle: InferenceLifecycle::Compose {
                file: PathBuf::from("compose/router.yaml"),
                service: Some("llama".to_string()),
            },
            unload_after_stage: true,
            startup_timeout_secs: 300,
        };
        store.save_inference(&router_inf).unwrap();

        let loaded = store.load_inference().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(
            loaded[0].lifecycle,
            InferenceLifecycle::Compose {
                file: expected_canonical,
                service: Some("llama".to_string()),
            }
        );

        // Saved project.toml still holds the relative path, never the canonical path
        let saved_proj = store.load_project().unwrap();
        assert_eq!(
            saved_proj.inference[0].lifecycle,
            InferenceLifecycle::Compose {
                file: PathBuf::from("compose/router.yaml"),
                service: Some("llama".to_string()),
            }
        );
    }

    #[test]
    fn project_compose_absolute_rejected() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let outside_tmp = tempfile::TempDir::new().unwrap();
        let abs_compose = outside_tmp.path().join("compose.yaml");
        fs::write(&abs_compose, "services: {}\n").unwrap();

        let err = resolve_compose_file(&abs_compose, ConfigScope::Project, proj_tmp.path(), None)
            .unwrap_err();
        match err {
            Error::Validation { field, message } => {
                assert_eq!(field, "lifecycle.file");
                assert_eq!(
                    message,
                    "project config must use a path relative to .orrery/"
                );
            }
            other => panic!("expected Error::Validation, got {other:?}"),
        }

        let inf = InferenceConfig {
            inference_id: "router".to_string(),
            endpoint_url: "http://127.0.0.1:8081".to_string(),
            mode: InferenceMode::Router,
            lifecycle: InferenceLifecycle::Compose {
                file: abs_compose,
                service: Some("llama".to_string()),
            },
            unload_after_stage: true,
            startup_timeout_secs: 300,
        };
        let scope_err = inf.validate_project_scope().unwrap_err();
        match scope_err {
            Error::Validation { field, message } => {
                assert_eq!(field, "lifecycle.file");
                assert_eq!(
                    message,
                    "project config must use a path relative to .orrery/"
                );
            }
            other => panic!("expected Error::Validation, got {other:?}"),
        }

        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("abs-compose-proj").unwrap();
        assert!(matches!(
            store.save_inference(&inf),
            Err(Error::Validation { ref field, .. }) if field == "lifecycle.file"
        ));
        let mut proj = store.load_project().unwrap();
        proj.inference.push(inf);
        assert!(matches!(
            store.save_project(&proj),
            Err(Error::Validation { ref field, .. }) if field == "lifecycle.file"
        ));
    }

    #[test]
    fn project_compose_escape_rejected() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        fs::create_dir_all(proj_tmp.path().join(".orrery")).unwrap();

        let err = resolve_compose_file(
            Path::new("../outside.yaml"),
            ConfigScope::Project,
            proj_tmp.path(),
            None,
        )
        .unwrap_err();
        assert!(matches!(err, Error::PathTraversal { .. }));
    }

    #[test]
    fn machine_compose_absolute_outside_workspace_allowed() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let outside_tmp = tempfile::TempDir::new().unwrap();
        let abs_compose = outside_tmp.path().join("compose.yaml");
        fs::write(&abs_compose, "services: {}\n").unwrap();
        let expected = fs::canonicalize(&abs_compose).unwrap();

        let resolved =
            resolve_compose_file(&abs_compose, ConfigScope::Machine, proj_tmp.path(), None)
                .unwrap();
        assert_eq!(resolved, expected);
    }

    #[test]
    fn compose_inside_workspace_rejected() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let workspace_compose = proj_tmp.path().join("compose.yaml");
        fs::write(&workspace_compose, "services: {}\n").unwrap();

        let err = resolve_compose_file(
            &workspace_compose,
            ConfigScope::Machine,
            proj_tmp.path(),
            None,
        )
        .unwrap_err();
        match err {
            Error::Security { message } => {
                assert_eq!(
                    message,
                    "compose file is inside the agent-writable workspace"
                );
            }
            other => panic!("expected Error::Security, got {other:?}"),
        }

        let orrery_compose = proj_tmp.path().join(".orrery").join("compose.yaml");
        atomic_write(&orrery_compose, b"services: {}\n").unwrap();
        let expected = fs::canonicalize(&orrery_compose).unwrap();

        let ok = resolve_compose_file(&orrery_compose, ConfigScope::Machine, proj_tmp.path(), None)
            .unwrap();
        assert_eq!(ok, expected);
    }

    #[test]
    fn compose_missing_file_is_io_error() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let outside_tmp = tempfile::TempDir::new().unwrap();
        fs::create_dir_all(proj_tmp.path().join(".orrery")).unwrap();

        let err_proj = resolve_compose_file(
            Path::new("missing.yaml"),
            ConfigScope::Project,
            proj_tmp.path(),
            None,
        )
        .unwrap_err();
        assert!(matches!(err_proj, Error::Io { .. }));

        let err_machine = resolve_compose_file(
            &outside_tmp.path().join("missing.yaml"),
            ConfigScope::Machine,
            proj_tmp.path(),
            None,
        )
        .unwrap_err();
        assert!(matches!(err_machine, Error::Io { .. }));
    }

    #[test]
    fn project_stdio_command_with_separator_rejected() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();

        for bad_cmd in ["bin/server", "bin\\server"] {
            let server = McpServerConfig {
                server_id: "filesystem".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: bad_cmd.to_string(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            };
            let err = store.save_mcp_server(&server).unwrap_err();
            match err {
                Error::Validation { field, .. } => assert_eq!(field, "transport.command"),
                other => panic!("expected Error::Validation, got {other:?}"),
            }
        }
        assert!(!store.orrery_dir().join("mcp").join("servers.toml").exists());
    }

    #[test]
    fn project_stdio_absolute_arg_rejected() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let arg_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();

        let abs_arg = arg_tmp.path().to_string_lossy().into_owned();
        let file = McpServersFile {
            servers: vec![McpServerConfig {
                server_id: "filesystem".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "mcp-filesystem".to_string(),
                    args: vec!["--root".to_string(), abs_arg],
                },
                write_tools: Vec::new(),
            }],
        };
        let servers_toml = store.orrery_dir().join("mcp").join("servers.toml");
        atomic_write(
            &servers_toml,
            toml::to_string_pretty(&file).unwrap().as_bytes(),
        )
        .unwrap();

        let err = store.load_mcp_servers().unwrap_err();
        match err {
            Error::Validation { field, .. } => assert_eq!(field, "transport.args"),
            other => panic!("expected Error::Validation, got {other:?}"),
        }
    }

    #[test]
    fn limits_default_when_omitted() {
        let project = ProjectConfig::default_template("p");
        let serialized = toml::to_string(&project).unwrap();
        assert!(!serialized.contains("[limits]"));

        let parsed: ProjectConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed.limits, RuntimeLimits::default());
        assert!(parsed.limits.is_default());
    }

    #[test]
    fn limits_round_trip() {
        let mut project = ProjectConfig::default_template("p");
        project.limits.max_tool_calls = 7;
        project.limits.model_idle_timeout_secs = 42;
        assert!(!project.limits.is_default());

        let serialized = toml::to_string(&project).unwrap();
        assert!(serialized.contains("[limits]"));

        let parsed: ProjectConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed, project);
    }

    #[test]
    fn limits_validation_bounds() {
        fn check_invalid(limits: RuntimeLimits, expected_field: &str) {
            match limits.validate().unwrap_err() {
                Error::Validation { field, .. } => assert_eq!(field, expected_field),
                other => panic!("expected Error::Validation, got {other:?}"),
            }
        }

        assert!(RuntimeLimits::default().validate().is_ok());

        check_invalid(
            RuntimeLimits {
                max_tool_calls: 0,
                ..RuntimeLimits::default()
            },
            "limits.max_tool_calls",
        );
        check_invalid(
            RuntimeLimits {
                max_tool_calls: 1001,
                ..RuntimeLimits::default()
            },
            "limits.max_tool_calls",
        );
        check_invalid(
            RuntimeLimits {
                model_idle_timeout_secs: 0,
                ..RuntimeLimits::default()
            },
            "limits.model_idle_timeout_secs",
        );
        check_invalid(
            RuntimeLimits {
                model_idle_timeout_secs: 86_401,
                ..RuntimeLimits::default()
            },
            "limits.model_idle_timeout_secs",
        );
        check_invalid(
            RuntimeLimits {
                live_stream_ring_capacity: 0,
                ..RuntimeLimits::default()
            },
            "limits.live_stream_ring_capacity",
        );
        check_invalid(
            RuntimeLimits {
                live_stream_max_file_bytes: 4095,
                ..RuntimeLimits::default()
            },
            "limits.live_stream_max_file_bytes",
        );
        check_invalid(
            RuntimeLimits {
                live_stream_max_files: 0,
                ..RuntimeLimits::default()
            },
            "limits.live_stream_max_files",
        );
        check_invalid(
            RuntimeLimits {
                live_stream_max_files: 11,
                ..RuntimeLimits::default()
            },
            "limits.live_stream_max_files",
        );

        let mut project = ProjectConfig::default_template("p");
        project.limits.live_stream_max_files = 11;
        match project.validate_staging().unwrap_err() {
            Error::Validation { field, .. } => assert_eq!(field, "limits.live_stream_max_files"),
            other => panic!("expected Error::Validation, got {other:?}"),
        }
    }

    #[test]
    fn limits_mcp_call_timeout_bounds() {
        assert_eq!(RuntimeLimits::default().mcp_call_timeout_secs, 600);

        for bad in [0, 86_401] {
            let limits = RuntimeLimits {
                mcp_call_timeout_secs: bad,
                ..RuntimeLimits::default()
            };
            match limits.validate().unwrap_err() {
                Error::Validation { field, .. } => {
                    assert_eq!(field, "limits.mcp_call_timeout_secs");
                }
                other => panic!("expected Error::Validation, got {other:?}"),
            }
        }

        for good in [1, 86_400] {
            let limits = RuntimeLimits {
                mcp_call_timeout_secs: good,
                ..RuntimeLimits::default()
            };
            assert!(limits.validate().is_ok());
        }
    }

    #[test]
    fn limits_unknown_key_rejected() {
        let base = toml::to_string(&ProjectConfig::default_template("p")).unwrap();
        let with_unknown = format!("{base}\n[limits]\nmax_tools = 3\n");
        assert!(toml::from_str::<ProjectConfig>(&with_unknown).is_err());
    }

    #[test]
    fn validate_rejects_path_ids() {
        for bad_id in ["../x", "a/b", ".hidden"] {
            let mut agent = sample_agents().into_iter().next().unwrap();
            agent.agent_id = bad_id.to_string();
            assert!(
                matches!(agent.validate(), Err(Error::PathTraversal { .. })),
                "expected AgentConfig::validate to reject '{bad_id}'"
            );

            let mut role = sample_roles().into_iter().next().unwrap();
            role.role_id = bad_id.to_string();
            assert!(
                matches!(role.validate(), Err(Error::PathTraversal { .. })),
                "expected RoleConfig::validate to reject '{bad_id}'"
            );

            let inf = InferenceConfig {
                inference_id: bad_id.to_string(),
                endpoint_url: "http://127.0.0.1:8080".to_string(),
                mode: InferenceMode::Single,
                lifecycle: InferenceLifecycle::External,
                unload_after_stage: true,
                startup_timeout_secs: 300,
            };
            assert!(
                matches!(inf.validate(), Err(Error::PathTraversal { .. })),
                "expected InferenceConfig::validate to reject '{bad_id}'"
            );
        }
    }

    #[test]
    fn load_rejects_mismatched_file_stem() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("stem-mismatch").unwrap();

        let roles_dir = store.orrery_dir().join("roles");
        atomic_write(&roles_dir.join("reviewer.md"), b"# Reviewer rules\n").unwrap();
        let mismatched_role = RoleConfig {
            role_id: "reviewer".to_string(),
            display_name: "Reviewer".to_string(),
            kind: RoleKind::Validator,
            rules_file: "reviewer.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        atomic_write(
            &roles_dir.join("custom.toml"),
            toml::to_string_pretty(&mismatched_role).unwrap().as_bytes(),
        )
        .unwrap();

        match store.load_roles().unwrap_err() {
            Error::Validation { field, message } => {
                assert_eq!(field, "role_id");
                assert_eq!(
                    message,
                    "file 'custom.toml' declares id 'reviewer'; the file must be named 'reviewer.toml'"
                );
            }
            other => panic!("expected Error::Validation, got {other:?}"),
        }

        let agents_dir = store.orrery_dir().join("agents");
        let mut mismatched_agent = sample_agents().into_iter().next().unwrap();
        mismatched_agent.agent_id = "a2".to_string();
        atomic_write(
            &agents_dir.join("a1.toml"),
            toml::to_string_pretty(&mismatched_agent)
                .unwrap()
                .as_bytes(),
        )
        .unwrap();

        match store.load_agents().unwrap_err() {
            Error::Validation { field, message } => {
                assert_eq!(field, "agent_id");
                assert_eq!(
                    message,
                    "file 'a1.toml' declares id 'a2'; the file must be named 'a2.toml'"
                );
            }
            other => panic!("expected Error::Validation, got {other:?}"),
        }
    }

    #[test]
    fn load_rejects_hand_edited_traversal_id() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("traversal-id").unwrap();

        let agents_dir = store.orrery_dir().join("agents");
        let mut bad_agent = sample_agents().into_iter().next().unwrap();
        bad_agent.agent_id = "../x".to_string();
        atomic_write(
            &agents_dir.join("x.toml"),
            toml::to_string_pretty(&bad_agent).unwrap().as_bytes(),
        )
        .unwrap();

        assert!(matches!(
            store.load_agents(),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[test]
    fn remove_role_keeps_rules_when_peer_unreadable() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("shared-rules").unwrap();

        let role_one = RoleConfig {
            role_id: "role-one".to_string(),
            display_name: "Role One".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "shared.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        let role_two = RoleConfig {
            role_id: "role-two".to_string(),
            display_name: "Role Two".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "shared.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        store.save_role(&role_one, "# Shared rules\n").unwrap();
        store.save_role(&role_two, "# Shared rules\n").unwrap();

        let roles_dir = store.orrery_dir().join("roles");
        atomic_write(&roles_dir.join("broken.toml"), b"role_id = [\n").unwrap();

        assert!(store.remove_role("role-one").is_err());
        assert!(roles_dir.join("shared.md").exists());
    }

    #[test]
    fn replace_agent_swaps_slot() {
        let mut cfg = ProjectConfig::default_template("replace-test");
        cfg.assign_agent(1, "a").unwrap();
        cfg.assign_agent(1, "b").unwrap();
        assert_eq!(cfg.stages[1].agent_ids, vec!["a", "b"]);

        cfg.replace_agent(1, 0, "c").unwrap();
        assert_eq!(cfg.stages[1].agent_ids, vec!["c", "b"]);

        assert!(matches!(
            cfg.replace_agent(1, 5, "d"),
            Err(Error::Validation { ref field, .. }) if field == "stages[1].agent_ids"
        ));
        assert!(matches!(
            cfg.replace_agent(99, 0, "d"),
            Err(Error::Validation { ref field, .. }) if field == "stages"
        ));

        cfg.assign_agent(0, "a").unwrap();
        cfg.replace_agent(0, 0, "b").unwrap();
        assert_eq!(cfg.stages[0].agent_ids, vec!["b"]);
    }

    #[test]
    fn remove_role_keeps_toml_when_peer_unreadable() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("shared-rules").unwrap();

        let role_one = RoleConfig {
            role_id: "role-one".to_string(),
            display_name: "Role One".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "shared.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        let role_two = RoleConfig {
            role_id: "role-two".to_string(),
            display_name: "Role Two".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "shared.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        store.save_role(&role_one, "# Shared rules\n").unwrap();
        store.save_role(&role_two, "# Shared rules\n").unwrap();

        let roles_dir = store.orrery_dir().join("roles");
        atomic_write(&roles_dir.join("broken.toml"), b"role_id = [\n").unwrap();

        assert!(store.remove_role("role-one").is_err());
        assert!(roles_dir.join("role-one.toml").exists());
        assert!(roles_dir.join("shared.md").exists());
    }

    #[test]
    fn remove_role_deletes_own_rules_after_peer_scan() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("solo-rules").unwrap();

        let solo = RoleConfig {
            role_id: "solo".to_string(),
            display_name: "Solo".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "solo.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        let other = RoleConfig {
            role_id: "other".to_string(),
            display_name: "Other".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "other.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        store.save_role(&solo, "# Solo rules\n").unwrap();
        store.save_role(&other, "# Other rules\n").unwrap();

        store.remove_role("solo").unwrap();
        let roles_dir = store.orrery_dir().join("roles");
        assert!(!roles_dir.join("solo.toml").exists());
        assert!(!roles_dir.join("solo.md").exists());
        assert!(roles_dir.join("other.toml").exists());
        assert!(roles_dir.join("other.md").exists());
    }

    #[test]
    fn hook_and_gate_args_round_trip_toml() {
        let mut cfg = ProjectConfig::default_template("args-proj");
        cfg.hooks.on_step_pass = Some(HookConfig {
            tool: "neb:git_commit_documented".to_string(),
            on_failure: HookFailure::Halt,
            args: serde_json::json!({"summary": "orrery step pass", "dry_run": false})
                .as_object()
                .unwrap()
                .clone(),
        });
        cfg.gate_tools = vec!["neb:gate_run".to_string()];
        cfg.gate_args.insert(
            "neb:gate_run".to_string(),
            serde_json::json!({"profile": "ci", "paths": ["src"]})
                .as_object()
                .unwrap()
                .clone(),
        );
        assert!(cfg.validate_staging().is_ok());

        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: ProjectConfig = toml::from_str(&text).unwrap();
        assert_eq!(back, cfg);
    }

    #[test]
    fn hook_without_args_loads_empty_and_omits_key() {
        let hook: HookConfig = toml::from_str("tool = \"git:commit\"\n").unwrap();
        assert!(hook.args.is_empty());
        assert!(!toml::to_string(&hook).unwrap().contains("args"));

        let cfg = ProjectConfig::default_template("p");
        assert!(cfg.gate_args.is_empty());
        assert!(!toml::to_string_pretty(&cfg).unwrap().contains("gate_args"));
    }

    #[test]
    fn tool_args_reject_reserved_orrery_key() {
        let mut cfg = ProjectConfig::default_template("p");
        cfg.hooks.on_step_pass = Some(HookConfig {
            tool: "neb:git_commit_documented".to_string(),
            on_failure: HookFailure::Halt,
            args: serde_json::json!({"orrery": {}})
                .as_object()
                .unwrap()
                .clone(),
        });
        match cfg.validate_staging() {
            Err(Error::Validation { field, .. }) => {
                assert_eq!(field, "hooks.on_step_pass.args");
            }
            other => panic!("expected Validation error, got {other:?}"),
        }

        let mut cfg2 = ProjectConfig::default_template("p");
        cfg2.gate_tools = vec!["neb:gate_run".to_string()];
        cfg2.gate_args.insert(
            "neb:gate_run".to_string(),
            serde_json::json!({"orrery": 1})
                .as_object()
                .unwrap()
                .clone(),
        );
        match cfg2.validate_staging() {
            Err(Error::Validation { field, .. }) => {
                assert_eq!(field, "gate_args.\"neb:gate_run\"");
            }
            other => panic!("expected Validation error, got {other:?}"),
        }
    }

    #[test]
    fn tool_args_reject_null() {
        let mut cfg = ProjectConfig::default_template("p");
        cfg.hooks.on_step_start = Some(HookConfig {
            tool: "git:status".to_string(),
            on_failure: HookFailure::Halt,
            args: serde_json::json!({"a": {"b": [1, null]}})
                .as_object()
                .unwrap()
                .clone(),
        });
        match cfg.validate_staging() {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "hooks.on_step_start.args");
                assert!(message.contains("null"));
            }
            other => panic!("expected Validation error, got {other:?}"),
        }
    }

    #[test]
    fn gate_args_key_must_be_gate_tool() {
        let mut cfg = ProjectConfig::default_template("p");
        cfg.gate_args.insert(
            "neb:gate_run".to_string(),
            serde_json::json!({}).as_object().unwrap().clone(),
        );
        match cfg.validate_staging() {
            Err(Error::Validation { field, .. }) => {
                assert_eq!(field, "gate_args.\"neb:gate_run\"");
            }
            other => panic!("expected Validation error, got {other:?}"),
        }
    }

    #[test]
    fn role_skills_default_empty_and_omitted() {
        let role: RoleConfig = toml::from_str(
            "role_id = \"coder\"\ndisplay_name = \"Coder\"\nkind = \"Implementer\"\nrules_file = \"coder.md\"\n",
        )
        .unwrap();
        assert!(role.skills.is_empty());
        assert!(!toml::to_string(&role).unwrap().contains("skills"));
    }

    #[test]
    fn role_validate_rejects_reserved_ids() {
        for id in ["__orrery_hooks", "__orrery_gate"] {
            let role = RoleConfig {
                role_id: id.to_string(),
                display_name: "Reserved".to_string(),
                kind: RoleKind::Implementer,
                rules_file: "reserved.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            };
            match role.validate() {
                Err(Error::Validation { field, message }) => {
                    assert_eq!(field, "role_id");
                    assert_eq!(
                        message,
                        format!("role_id '{id}' is reserved for the engine")
                    );
                }
                other => panic!("expected reserved role_id Validation error, got {other:?}"),
            }
        }
    }

    #[test]
    fn save_and_load_reject_reserved_role_id() {
        let proj_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("reserved-roles").unwrap();
        let role = RoleConfig {
            role_id: "__orrery_gate".to_string(),
            display_name: "Gate".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "gate.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: Vec::new(),
        };
        assert!(matches!(
            store.save_role(&role, "# Gate\n"),
            Err(Error::Validation { .. })
        ));
        let roles_dir = store.orrery_dir().join("roles");
        assert!(!roles_dir.join("__orrery_gate.toml").exists());

        std::fs::create_dir_all(&roles_dir).unwrap();
        std::fs::write(
            roles_dir.join("__orrery_gate.toml"),
            toml::to_string(&role).unwrap(),
        )
        .unwrap();
        match store.load_roles() {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "role_id");
                assert_eq!(
                    message,
                    "role_id '__orrery_gate' is reserved for the engine"
                );
            }
            other => panic!("expected reserved role_id Validation error on load, got {other:?}"),
        }
    }

    #[test]
    fn defer_hook_policy_and_limit_round_trip() {
        let mut cfg = ProjectConfig::default_template("t");
        assert_eq!(cfg.on_retries_exhausted, RetriesExhausted::AwaitOperator);
        assert_eq!(cfg.limits.max_deferred_steps, 0);
        assert!(
            !toml::to_string(&cfg)
                .unwrap()
                .contains("on_retries_exhausted")
        );

        cfg.set_field("on_retries_exhausted", "defer").unwrap();
        cfg.set_field("limits.max_deferred_steps", "2").unwrap();
        cfg.hooks.set(
            HookEvent::StepDefer,
            HookConfig {
                tool: "phased:step_defer".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            },
        );
        let text = toml::to_string(&cfg).unwrap();
        let back: ProjectConfig = toml::from_str(&text).unwrap();
        assert_eq!(back.on_retries_exhausted, RetriesExhausted::Defer);
        assert_eq!(back.limits.max_deferred_steps, 2);
        assert_eq!(
            back.hooks
                .get(HookEvent::StepDefer)
                .map(|h| h.tool.as_str()),
            Some("phased:step_defer")
        );
        assert!(back.hooks.validate().is_ok());

        assert!(matches!(
            cfg.set_field("on_retries_exhausted", "skip"),
            Err(Error::Validation { .. })
        ));
        let profile = ProjectProfile::from_project(&cfg, &[]);
        assert_eq!(profile.on_retries_exhausted, Some(RetriesExhausted::Defer));
        let mut fresh = ProjectConfig::default_template("u");
        profile.apply(&mut fresh);
        assert_eq!(fresh.on_retries_exhausted, RetriesExhausted::Defer);
    }

    #[test]
    fn defer_on_failure_only_valid_for_step_start() {
        let hook = |on_failure| HookConfig {
            tool: "phased:step_start".to_string(),
            on_failure,
            args: Default::default(),
        };
        let mut hooks = HooksConfig::default();
        hooks.set(HookEvent::StepStart, hook(HookFailure::Defer));
        assert!(hooks.validate().is_ok());
        hooks.set(HookEvent::StepPass, hook(HookFailure::Defer));
        match hooks.validate() {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "hooks.on_step_pass.on_failure");
                assert_eq!(message, "Defer is only valid for on_step_start");
            }
            other => panic!("expected Validation error, got {other:?}"),
        }
    }

    #[test]
    fn role_skills_round_trip_and_validate() {
        let role = RoleConfig {
            role_id: "coder".to_string(),
            display_name: "Coder".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "coder.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: vec!["rust-style".to_string(), "neb-tracker".to_string()],
        };
        assert!(role.validate().is_ok());
        let text = toml::to_string(&role).unwrap();
        let back: RoleConfig = toml::from_str(&text).unwrap();
        assert_eq!(back, role);
    }

    #[test]
    fn role_skills_reject_bad_names() {
        let mut role = RoleConfig {
            role_id: "coder".to_string(),
            display_name: "Coder".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "coder.md".to_string(),
            allowed_mcp_tools: Vec::new(),
            skills: vec!["../x".to_string()],
        };
        assert!(matches!(role.validate(), Err(Error::PathTraversal { .. })));

        role.skills = vec!["a".to_string(), "a".to_string()];
        match role.validate() {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "skills[1]");
                assert_eq!(message, "duplicate skill 'a'");
            }
            other => panic!("expected duplicate skill Validation error, got {other:?}"),
        }
    }

    #[test]
    fn load_skill_project_overrides_global() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let global_orrery = global.path().join("orrery");
        fs::create_dir_all(global_orrery.join("skills")).unwrap();
        fs::create_dir_all(project.path().join(".orrery").join("skills")).unwrap();

        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        assert_eq!(store.global_dir().unwrap(), global_orrery);

        fs::write(global_orrery.join("skills/style.md"), "global style").unwrap();
        fs::write(global_orrery.join("skills/only-global.md"), "g").unwrap();
        fs::write(
            project.path().join(".orrery/skills/style.md"),
            "project style",
        )
        .unwrap();

        assert_eq!(store.load_skill("style").unwrap(), "project style");
        assert_eq!(store.load_skill("only-global").unwrap(), "g");
    }

    #[test]
    fn load_skill_missing_or_bad_name() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();

        match store.load_skill("nope") {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "skills");
                assert!(message.contains("skill 'nope' not found"));
            }
            other => panic!("expected Validation error, got {other:?}"),
        }

        assert!(matches!(
            store.load_skill("../x"),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[test]
    fn default_role_rules_describe_behavior_only() {
        for (role, text) in default_roles_with_rules() {
            assert!(!text.contains("Allowed statuses"));
            assert!(!text.contains("target_stage"));
            assert!(text.ends_with('\n'));
            match role.role_id.as_str() {
                "orchestrator" => assert!(text.contains("You never do the work yourself.")),
                "coder" => assert!(text.contains("Don't guess.")),
                "validator" => assert!(text.contains("You never change anything.")),
                other => panic!("unexpected default role_id: {other}"),
            }
        }
    }

    #[test]
    fn init_project_refuses_existing_project() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();

        store.init_project("t").unwrap();

        let mut cfg = store.load_project().unwrap();
        cfg.max_step_retries = 7;
        store.save_project(&cfg).unwrap();

        let coder_md = project.path().join(".orrery/roles/coder.md");
        fs::write(&coder_md, "custom rules\n").unwrap();

        match store.init_project("t") {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "init");
                assert!(message.contains("never overwrites a configured project"));
            }
            other => panic!("expected Validation error, got {other:?}"),
        }

        assert_eq!(store.load_project().unwrap().max_step_retries, 7);
        assert_eq!(fs::read_to_string(&coder_md).unwrap(), "custom rules\n");
    }

    #[test]
    fn set_field_known_keys() {
        let mut cfg = ProjectConfig::default_template("t");
        assert_eq!(SETTABLE_KEYS.len(), 12);

        cfg.set_field("validation_mode", "agents").unwrap();
        assert_eq!(cfg.validation_mode, ValidationMode::Agents);

        cfg.set_field("validation_mode", "GateAndOperator").unwrap();
        assert_eq!(cfg.validation_mode, ValidationMode::GateAndOperator);

        cfg.set_field("validation_mode", "auto").unwrap();
        assert_eq!(cfg.validation_mode, ValidationMode::Auto);

        cfg.set_field("validation_mode", "Auto").unwrap();
        assert_eq!(cfg.validation_mode, ValidationMode::Auto);

        cfg.set_field("validation_mode", "Agents").unwrap();
        assert_eq!(cfg.validation_mode, ValidationMode::Agents);

        cfg.set_field("validation_mode", "gate-and-operator")
            .unwrap();
        assert_eq!(cfg.validation_mode, ValidationMode::GateAndOperator);

        cfg.set_field("max_step_retries", "2").unwrap();
        assert_eq!(cfg.max_step_retries, 2);

        cfg.set_field("max_concurrent_agents", "1").unwrap();
        assert_eq!(cfg.max_concurrent_agents, 1);

        cfg.set_field("limits.mcp_call_timeout_secs", "1800")
            .unwrap();
        assert_eq!(cfg.limits.mcp_call_timeout_secs, 1800);

        cfg.set_field("limits.max_tool_calls", "40").unwrap();
        assert_eq!(cfg.limits.max_tool_calls, 40);

        cfg.set_field("limits.model_idle_timeout_secs", "120")
            .unwrap();
        assert_eq!(cfg.limits.model_idle_timeout_secs, 120);

        cfg.set_field("limits.live_stream_ring_capacity", "500")
            .unwrap();
        assert_eq!(cfg.limits.live_stream_ring_capacity, 500);

        cfg.set_field("limits.live_stream_max_file_bytes", "1048576")
            .unwrap();
        assert_eq!(cfg.limits.live_stream_max_file_bytes, 1_048_576);

        cfg.set_field("limits.live_stream_max_files", "2").unwrap();
        assert_eq!(cfg.limits.live_stream_max_files, 2);
    }

    #[test]
    fn set_field_rejects_bad_input() {
        let mut cfg = ProjectConfig::default_template("t");

        match cfg.set_field("validation_mode", "sometimes") {
            Err(Error::Validation { field, .. }) => assert_eq!(field, "validation_mode"),
            other => panic!("expected Validation error, got {other:?}"),
        }

        match cfg.set_field("max_step_retries", "-1") {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "max_step_retries");
                assert!(message.contains("non-negative integer"));
            }
            other => panic!("expected Validation error, got {other:?}"),
        }

        match cfg.set_field("execution_mode", "loop") {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "config");
                assert!(message.contains("unknown key 'execution_mode'"));
                assert!(message.contains("limits.max_tool_calls"));
            }
            other => panic!("expected Validation error, got {other:?}"),
        }

        match cfg.set_field("max_concurrent_agents", "0") {
            Err(Error::Validation { field, .. }) => assert_eq!(field, "max_concurrent_agents"),
            other => panic!("expected Validation error, got {other:?}"),
        }
        cfg.max_concurrent_agents = 2;

        match cfg.set_field("limits.max_tool_calls", "0") {
            Err(Error::Validation { field, .. }) => assert_eq!(field, "limits.max_tool_calls"),
            other => panic!("expected Validation error, got {other:?}"),
        }
    }

    #[test]
    fn catalog_entries_report_sources() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let global_orrery = global.path().join("orrery");
        fs::create_dir_all(global_orrery.join("agents")).unwrap();
        fs::create_dir_all(global_orrery.join("roles")).unwrap();
        fs::create_dir_all(global_orrery.join("skills")).unwrap();

        let agent_toml = |id: &str| {
            format!(
                "agent_id = \"{id}\"\ndisplay_name = \"{id}\"\n[backend]\ntype = \"LocalModel\"\ninference_id = \"inf\"\nmodel = \"m\"\ntemperature = 0.0\nmax_context_tokens = 1024\n"
            )
        };
        fs::write(
            global_orrery.join("agents/g-only.toml"),
            agent_toml("g-only"),
        )
        .unwrap();
        fs::write(global_orrery.join("agents/both.toml"), agent_toml("both")).unwrap();

        let project_orrery = project.path().join(".orrery");
        fs::copy(
            project_orrery.join("roles/coder.toml"),
            global_orrery.join("roles/coder.toml"),
        )
        .unwrap();
        fs::copy(
            project_orrery.join("roles/coder.md"),
            global_orrery.join("roles/coder.md"),
        )
        .unwrap();

        fs::write(global_orrery.join("skills/style.md"), "# Global style\n").unwrap();
        fs::write(global_orrery.join("skills/notes.txt"), "ignore\n").unwrap();

        fs::write(project_orrery.join("agents/both.toml"), agent_toml("both")).unwrap();
        fs::create_dir_all(project_orrery.join("skills")).unwrap();
        fs::write(project_orrery.join("skills/style.md"), "# Project style\n").unwrap();
        fs::write(
            project_orrery.join("skills/p-skill.md"),
            "# Project skill\n",
        )
        .unwrap();

        let entries = store.catalog_entries().unwrap();
        let entry = |kind: CatalogKind, id: &str, source: CatalogSource| CatalogEntry {
            kind,
            id: id.to_string(),
            source,
        };

        assert!(entries.contains(&entry(CatalogKind::Agent, "g-only", CatalogSource::Global)));
        assert!(entries.contains(&entry(
            CatalogKind::Agent,
            "both",
            CatalogSource::ProjectOverridesGlobal,
        )));
        assert!(entries.contains(&entry(
            CatalogKind::Role,
            "coder",
            CatalogSource::ProjectOverridesGlobal,
        )));
        assert!(entries.contains(&entry(
            CatalogKind::Role,
            "validator",
            CatalogSource::Project,
        )));
        assert!(entries.contains(&entry(
            CatalogKind::Skill,
            "style",
            CatalogSource::ProjectOverridesGlobal,
        )));
        assert!(entries.contains(&entry(
            CatalogKind::Skill,
            "p-skill",
            CatalogSource::Project,
        )));
        assert!(!entries.iter().any(|e| e.id == "notes"));

        let mut sorted = entries.clone();
        sorted.sort_by(|a, b| (a.kind, &a.id).cmp(&(b.kind, &b.id)));
        assert_eq!(entries, sorted);
    }

    #[test]
    fn profile_round_trip_and_apply() {
        let mut cfg = ProjectConfig::default_template("src");
        cfg.validation_mode = ValidationMode::Agents;
        cfg.max_step_retries = 2;
        cfg.max_concurrent_agents = 1;
        cfg.gate_tools = vec!["hybrid:step_check".into()];
        cfg.stages[1].agent_ids = vec!["agy-impl".into()];
        cfg.limits.mcp_call_timeout_secs = 1800;
        cfg.hooks.on_step_start = Some(HookConfig {
            tool: "hybrid:step_start".into(),
            on_failure: HookFailure::Halt,
            args: serde_json::Map::new(),
        });

        let mut roles: Vec<RoleConfig> = default_roles_with_rules()
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        roles
            .iter_mut()
            .find(|r| r.role_id == "coder")
            .unwrap()
            .skills = vec!["repo-rules".into()];

        let p = ProjectProfile::from_project(&cfg, &roles);
        assert_eq!(
            p.role_skills,
            BTreeMap::from([("coder".to_string(), vec!["repo-rules".to_string()])])
        );

        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();

        let saved_path = store.save_profile("cloud", &p).unwrap();
        assert!(saved_path.ends_with("profiles/cloud.toml"));
        assert_eq!(store.load_profile("cloud").unwrap(), p);

        let mut target = ProjectConfig::default_template("dst");
        let orig_plan_path = target.plan_path.clone();
        p.apply(&mut target);
        assert_eq!(target.project_name, "dst");
        assert_eq!(target.plan_path, orig_plan_path);
        assert_eq!(target.validation_mode, cfg.validation_mode);
        assert_eq!(target.max_step_retries, cfg.max_step_retries);
        assert_eq!(target.max_concurrent_agents, cfg.max_concurrent_agents);
        assert_eq!(target.gate_tools, cfg.gate_tools);
        assert_eq!(target.stages, cfg.stages);
        assert_eq!(target.hooks, cfg.hooks);
        assert_eq!(target.limits, cfg.limits);

        let mut x = ProjectConfig::default_template("fresh");
        ProjectProfile::default().apply(&mut x);
        assert_eq!(x, ProjectConfig::default_template("fresh"));
    }

    #[test]
    fn profile_load_errors_and_list() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();

        assert!(store.list_profiles().unwrap().is_empty());

        match store.load_profile("nope") {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "profile");
                assert!(message.contains("profile 'nope' not found"));
            }
            other => panic!("expected Validation error, got {other:?}"),
        }

        assert!(matches!(
            store.load_profile("../x"),
            Err(Error::PathTraversal { .. })
        ));

        let profiles_dir = store.global_dir().unwrap().join("profiles");
        fs::create_dir_all(&profiles_dir).unwrap();
        fs::write(profiles_dir.join("b.toml"), "max_step_retries = 1\n").unwrap();
        fs::write(
            profiles_dir.join("a.toml"),
            "validation_mode = \"Agents\"\n",
        )
        .unwrap();
        fs::write(profiles_dir.join("notes.md"), "ignored\n").unwrap();
        assert_eq!(
            store.list_profiles().unwrap(),
            vec!["a".to_string(), "b".to_string()]
        );

        fs::write(profiles_dir.join("bad.toml"), "project_name = \"x\"\n").unwrap();
        assert!(matches!(
            store.load_profile("bad"),
            Err(Error::TomlDe { .. })
        ));
    }

    #[test]
    fn init_with_profile_applies_settings_and_skills() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();

        let profile = ProjectProfile {
            validation_mode: Some(ValidationMode::Agents),
            max_step_retries: Some(2),
            gate_tools: Some(vec!["hybrid:step_check".into()]),
            role_skills: BTreeMap::from([
                (
                    "orchestrator".to_string(),
                    vec!["hybrid-orchestrator".to_string(), "repo-rules".to_string()],
                ),
                ("coder".to_string(), vec!["repo-rules".to_string()]),
            ]),
            ..Default::default()
        };

        store
            .init_project_with_profile("p", Some(&profile))
            .unwrap();

        let loaded = store.load_project().unwrap();
        assert_eq!(loaded.project_name, "p");
        assert_eq!(loaded.validation_mode, ValidationMode::Agents);
        assert_eq!(loaded.max_step_retries, 2);
        assert_eq!(loaded.gate_tools, vec!["hybrid:step_check".to_string()]);

        let roles = store.load_roles().unwrap();
        let role_by_id = |id: &str| roles.iter().find(|r| r.role_id == id).unwrap();
        assert_eq!(
            role_by_id("orchestrator").skills,
            vec!["hybrid-orchestrator".to_string(), "repo-rules".to_string()]
        );
        assert_eq!(role_by_id("coder").skills, vec!["repo-rules".to_string()]);
        assert!(role_by_id("validator").skills.is_empty());

        let default_coder_rules = default_roles_with_rules()
            .into_iter()
            .find(|(r, _)| r.role_id == "coder")
            .unwrap()
            .1;
        assert_eq!(store.load_role_rules("coder").unwrap(), default_coder_rules);
    }

    #[test]
    fn init_with_bad_profile_writes_nothing() {
        let global = tempfile::TempDir::new().unwrap();

        let p_a = tempfile::TempDir::new().unwrap();
        let store_a = ConfigStore::new(p_a.path(), Some(global.path().to_path_buf())).unwrap();
        let bad_role = ProjectProfile {
            role_skills: BTreeMap::from([("reviewer".to_string(), vec!["x".to_string()])]),
            ..Default::default()
        };
        match store_a.init_project_with_profile("p", Some(&bad_role)) {
            Err(Error::Validation { field, message }) => {
                assert_eq!(field, "role_skills");
                assert!(message.contains("unknown default role 'reviewer'"));
            }
            other => panic!("expected Validation error, got {other:?}"),
        }
        assert!(!p_a.path().join(".orrery").exists());

        let p_b = tempfile::TempDir::new().unwrap();
        let store_b = ConfigStore::new(p_b.path(), Some(global.path().to_path_buf())).unwrap();
        let bad_concurrency = ProjectProfile {
            max_concurrent_agents: Some(0),
            ..Default::default()
        };
        match store_b.init_project_with_profile("p", Some(&bad_concurrency)) {
            Err(Error::Validation { field, .. }) => {
                assert_eq!(field, "max_concurrent_agents");
            }
            other => panic!("expected Validation error, got {other:?}"),
        }
        assert!(!p_b.path().join(".orrery").exists());

        let p_c = tempfile::TempDir::new().unwrap();
        let store_c = ConfigStore::new(p_c.path(), Some(global.path().to_path_buf())).unwrap();
        let bad_skill = ProjectProfile {
            role_skills: BTreeMap::from([("coder".to_string(), vec!["../x".to_string()])]),
            ..Default::default()
        };
        assert!(matches!(
            store_c.init_project_with_profile("p", Some(&bad_skill)),
            Err(Error::PathTraversal { .. })
        ));
        assert!(!p_c.path().join(".orrery").exists());
    }

    #[test]
    fn tool_args_reject_embedded_secrets() {
        let top = serde_json::json!({"token": "sk-abc123"})
            .as_object()
            .unwrap()
            .clone();
        match validate_tool_args(&top, "hooks.on_step_start.args") {
            Err(Error::Security { message }) => {
                assert!(message.contains("hooks.on_step_start.args.token"));
                assert!(message.contains("'sk-'"));
            }
            other => panic!("expected Security error, got {other:?}"),
        }

        let nested = serde_json::json!({"headers": {"auth": "Bearer abc"}})
            .as_object()
            .unwrap()
            .clone();
        match validate_tool_args(&nested, "hooks.on_step_start.args") {
            Err(Error::Security { message }) => {
                assert!(message.contains("headers.auth"));
            }
            other => panic!("expected Security error, got {other:?}"),
        }

        let list = serde_json::json!({"list": ["ok", "ghp_123"]})
            .as_object()
            .unwrap()
            .clone();
        match validate_tool_args(&list, "hooks.on_step_start.args") {
            Err(Error::Security { message }) => {
                assert!(message.contains("list[1]"));
            }
            other => panic!("expected Security error, got {other:?}"),
        }

        let hook = HookConfig {
            tool: "neb:git_commit_documented".into(),
            on_failure: HookFailure::Halt,
            args: serde_json::json!({"summary": "xoxb-1"})
                .as_object()
                .unwrap()
                .clone(),
        };
        assert!(matches!(
            hook.validate("hooks.on_step_pass.tool"),
            Err(Error::Security { .. })
        ));
    }

    #[test]
    fn tool_args_allow_secret_lookalikes() {
        let args = serde_json::json!({
            "script": "validate-task-step.sh",
            "flag": "--disk-check",
            "note": "risk-free",
            "n": 3,
            "dry_run": false
        })
        .as_object()
        .unwrap()
        .clone();
        validate_tool_args(&args, "hooks.on_step_start.args").unwrap();
    }

    #[test]
    fn embedded_secret_check_allows_alphanumeric_prefix_words() {
        for allowed in ["task-1", "disk-check", "flask-api"] {
            check_no_embedded_secret("agent.id", allowed)
                .unwrap_or_else(|e| panic!("expected '{allowed}' to be accepted, got {e:?}"));
        }

        for rejected in ["sk-12345678", "key=sk-12345678", "xoxb-1234567890"] {
            assert!(
                matches!(
                    check_no_embedded_secret("agent.id", rejected),
                    Err(Error::Security { .. })
                ),
                "expected '{rejected}' to be rejected"
            );
        }
    }

    #[test]
    fn profile_skips_custom_role_skills() {
        let cfg = ProjectConfig::default_template("src");
        let mut roles: Vec<RoleConfig> = default_roles_with_rules()
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        roles
            .iter_mut()
            .find(|r| r.role_id == "coder")
            .unwrap()
            .skills = vec!["repo-rules".to_string()];
        roles.push(RoleConfig {
            role_id: "reviewer".to_string(),
            display_name: "Reviewer".to_string(),
            kind: RoleKind::Validator,
            rules_file: "roles/reviewer.md".to_string(),
            allowed_mcp_tools: vec![],
            skills: vec!["house-style".to_string()],
        });

        let profile = ProjectProfile::from_project(&cfg, &roles);
        assert_eq!(
            profile.role_skills,
            BTreeMap::from([("coder".to_string(), vec!["repo-rules".to_string()])])
        );

        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store
            .init_project_with_profile("p", Some(&profile))
            .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn load_skill_rejects_symlink_escape_and_broken_symlink() {
        use std::os::unix::fs::symlink;

        let proj_tmp = tempfile::TempDir::new().unwrap();
        let outside_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("skill-symlink-test").unwrap();

        let outside_skill = outside_tmp.path().join("escaped.md");
        fs::write(&outside_skill, "# Escaped Skill").unwrap();

        // 1. Symlinked .orrery/skills/<name>.md pointing outside .orrery/
        let skills_dir = store.orrery_dir().join("skills");
        fs::create_dir_all(&skills_dir).unwrap();
        symlink(&outside_skill, skills_dir.join("escaped.md")).unwrap();
        assert!(matches!(
            store.load_skill("escaped"),
            Err(Error::PathTraversal { .. })
        ));

        // 2. Broken project skill symlink even when a valid global skill of the same name exists
        let global_skills_dir = store.global_dir().unwrap().join("skills");
        fs::create_dir_all(&global_skills_dir).unwrap();
        fs::write(global_skills_dir.join("shared.md"), "# Global Shared").unwrap();
        symlink(
            outside_tmp.path().join("missing.md"),
            skills_dir.join("shared.md"),
        )
        .unwrap();
        assert!(matches!(
            store.load_skill("shared"),
            Err(Error::PathTraversal { .. })
        ));

        // 3. Symlinked .orrery/skills/ directory pointing outside .orrery/
        fs::remove_dir_all(&skills_dir).unwrap();
        symlink(outside_tmp.path(), &skills_dir).unwrap();
        assert!(matches!(
            store.load_skill("escaped"),
            Err(Error::PathTraversal { .. })
        ));

        // 4. Global skill symlink escape and broken symlink
        fs::remove_file(&skills_dir).unwrap();
        symlink(&outside_skill, global_skills_dir.join("global-esc.md")).unwrap();
        assert!(matches!(
            store.load_skill("global-esc"),
            Err(Error::PathTraversal { .. })
        ));
        symlink(
            outside_tmp.path().join("missing-global.md"),
            global_skills_dir.join("global-broken.md"),
        )
        .unwrap();
        assert!(matches!(
            store.load_skill("global-broken"),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn profiles_reject_symlink_escapes() {
        use std::os::unix::fs::symlink;

        let proj_tmp = tempfile::TempDir::new().unwrap();
        let outside_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();

        let cfg = ProjectConfig::default_template("prof-src");
        let profile = ProjectProfile::from_project(&cfg, &[]);
        let profile_toml = toml::to_string_pretty(&profile).unwrap();

        let outside_profile = outside_tmp.path().join("escaped.toml");
        fs::write(&outside_profile, &profile_toml).unwrap();

        let global_dir = store.global_dir().unwrap();
        let profiles_dir = global_dir.join("profiles");
        fs::create_dir_all(&profiles_dir).unwrap();

        // 1. Symlinked profiles/<name>.toml escaping global_dir
        symlink(&outside_profile, profiles_dir.join("escaped.toml")).unwrap();
        assert!(matches!(
            store.load_profile("escaped"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.save_profile("escaped", &profile),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.list_profiles(),
            Err(Error::PathTraversal { .. })
        ));

        // 2. Broken profiles/<name>.toml symlink
        fs::remove_file(profiles_dir.join("escaped.toml")).unwrap();
        symlink(
            outside_tmp.path().join("missing.toml"),
            profiles_dir.join("broken.toml"),
        )
        .unwrap();
        assert!(matches!(
            store.load_profile("broken"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.save_profile("broken", &profile),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.list_profiles(),
            Err(Error::PathTraversal { .. })
        ));

        // 3. Symlinked profiles/ directory escaping global_dir
        fs::remove_dir_all(&profiles_dir).unwrap();
        symlink(outside_tmp.path(), &profiles_dir).unwrap();
        assert!(matches!(
            store.load_profile("escaped"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.save_profile("escaped", &profile),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.list_profiles(),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_roles_and_agents_dirs_rejected() {
        use std::os::unix::fs::symlink;

        let proj_tmp = tempfile::TempDir::new().unwrap();
        let outside_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("dir-symlink-test").unwrap();

        // Prepare outside roles dir with valid role + rules
        let outside_roles = outside_tmp.path().join("roles");
        fs::create_dir_all(&outside_roles).unwrap();
        let role = RoleConfig {
            role_id: "rogue-role".to_string(),
            display_name: "Rogue Role".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "rogue-role.md".to_string(),
            allowed_mcp_tools: vec![],
            skills: vec![],
        };
        fs::write(outside_roles.join("rogue-role.md"), "# Rogue Rules").unwrap();
        fs::write(
            outside_roles.join("rogue-role.toml"),
            toml::to_string_pretty(&role).unwrap(),
        )
        .unwrap();

        // Replace .orrery/roles with symlink to outside_roles
        let project_roles_dir = store.orrery_dir().join("roles");
        fs::remove_dir_all(&project_roles_dir).unwrap();
        symlink(&outside_roles, &project_roles_dir).unwrap();

        assert!(matches!(
            store.load_roles(),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.save_role(&role, "# Rules"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.remove_role("rogue-role"),
            Err(Error::PathTraversal { .. })
        ));

        // Prepare outside agents dir with valid agent
        let outside_agents = outside_tmp.path().join("agents");
        fs::create_dir_all(&outside_agents).unwrap();
        let agent = sample_agents().into_iter().next().unwrap();
        fs::write(
            outside_agents.join(format!("{}.toml", agent.agent_id)),
            toml::to_string_pretty(&agent).unwrap(),
        )
        .unwrap();

        // Replace .orrery/agents with symlink to outside_agents
        let project_agents_dir = store.orrery_dir().join("agents");
        fs::remove_dir_all(&project_agents_dir).unwrap();
        symlink(&outside_agents, &project_agents_dir).unwrap();

        assert!(matches!(
            store.load_agents(),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.save_agent(&agent),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.remove_agent(&agent.agent_id),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn load_role_rules_rejects_broken_project_symlink_without_fallback() {
        use std::os::unix::fs::symlink;

        let proj_tmp = tempfile::TempDir::new().unwrap();
        let outside_tmp = tempfile::TempDir::new().unwrap();
        let xdg_tmp = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(proj_tmp.path(), Some(xdg_tmp.path().to_path_buf())).unwrap();
        store.init_project("role-rules-symlink-test").unwrap();

        // Create a valid global role
        let global_roles_dir = store.global_dir().unwrap().join("roles");
        fs::create_dir_all(&global_roles_dir).unwrap();
        let global_role = RoleConfig {
            role_id: "shared-role".to_string(),
            display_name: "Shared Role".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "shared-role.md".to_string(),
            allowed_mcp_tools: vec![],
            skills: vec![],
        };
        fs::write(global_roles_dir.join("shared-role.md"), "# Global Rules").unwrap();
        fs::write(
            global_roles_dir.join("shared-role.toml"),
            toml::to_string_pretty(&global_role).unwrap(),
        )
        .unwrap();

        // Sanity check: without the broken project symlink, fallback loads global rules
        assert_eq!(
            store.load_role_rules("shared-role").unwrap(),
            "# Global Rules"
        );

        // Place a broken symlink at .orrery/roles/shared-role.toml
        let project_roles_dir = store.orrery_dir().join("roles");
        symlink(
            outside_tmp.path().join("does-not-exist.toml"),
            project_roles_dir.join("shared-role.toml"),
        )
        .unwrap();

        // Must reject with PathTraversal rather than falling back to the global role
        assert!(matches!(
            store.load_role_rules("shared-role"),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[test]
    fn agent_config_rejects_bad_url_scheme_non_finite_temp_and_bad_secret_env() {
        for bad_url in ["file:///etc/passwd", "ftp://example.com", "http://"] {
            let agent = AgentConfig {
                agent_id: "cloud-test".to_string(),
                display_name: "Cloud Test".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: bad_url.to_string(),
                    model: "gpt-4o".to_string(),
                    temperature: 0.2,
                    max_context_tokens: 8192,
                    keychain_service: "orrery-test".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            };
            assert!(
                matches!(
                    agent.validate(),
                    Err(Error::Validation { ref field, .. }) if field == "backend.endpoint_url"
                ),
                "expected Validation error on backend.endpoint_url for {bad_url:?}"
            );
        }

        for bad_temp in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let local_agent = AgentConfig {
                agent_id: "local-test".to_string(),
                display_name: "Local Test".to_string(),
                backend: AgentBackend::LocalModel {
                    inference_id: "local-vllm".to_string(),
                    model: "qwen".to_string(),
                    temperature: bad_temp,
                    max_context_tokens: 4096,
                },
            };
            assert!(
                matches!(
                    local_agent.validate(),
                    Err(Error::Validation { ref field, .. }) if field == "backend.temperature"
                ),
                "expected Validation error on backend.temperature for LocalModel temp={bad_temp}"
            );

            let cloud_agent = AgentConfig {
                agent_id: "cloud-temp-test".to_string(),
                display_name: "Cloud Temp Test".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1".to_string(),
                    model: "gpt-4o".to_string(),
                    temperature: bad_temp,
                    max_context_tokens: 8192,
                    keychain_service: "orrery-test".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            };
            assert!(
                matches!(
                    cloud_agent.validate(),
                    Err(Error::Validation { ref field, .. }) if field == "backend.temperature"
                ),
                "expected Validation error on backend.temperature for CloudApi temp={bad_temp}"
            );
        }

        for bad_env in ["API_KEY=1", "API\0KEY", "API KEY"] {
            let cli_agent = AgentConfig {
                agent_id: "cli-test".to_string(),
                display_name: "CLI Test".to_string(),
                backend: AgentBackend::AgentCli {
                    image: "ghcr.io/example/agent:1.0".to_string(),
                    command: vec!["agent".to_string()],
                    workspace_mount: WorkspaceMount::ReadOnly,
                    memory_limit_mb: 1024,
                    timeout_secs: 60,
                    keychain_service: Some("orrery-test".to_string()),
                    keychain_account: Some("testuser".to_string()),
                    secret_env: Some(bad_env.to_string()),
                    cargo_cache_dir: None,
                },
            };
            assert!(
                matches!(
                    cli_agent.validate(),
                    Err(Error::Validation { ref field, .. }) if field == "backend.secret_env"
                ),
                "expected Validation error on backend.secret_env for {bad_env:?}"
            );
        }
    }

    #[test]
    fn mcp_server_config_rejects_bad_url_scheme_and_embedded_secrets() {
        for bad_url in ["file:///tmp/mcp", "ftp://example.com"] {
            let cfg = McpServerConfig {
                server_id: "http_srv".to_string(),
                transport: McpTransportConfig::StreamableHttp {
                    endpoint_url: bad_url.to_string(),
                    keychain_service: None,
                    keychain_account: None,
                },
                write_tools: vec![],
            };
            assert!(
                matches!(
                    cfg.validate(),
                    Err(Error::Validation { ref field, .. }) if field == "transport.endpoint_url"
                ),
                "expected Validation error on transport.endpoint_url for {bad_url:?}"
            );
        }

        let stdio_secret = McpServerConfig {
            server_id: "stdio_srv".to_string(),
            transport: McpTransportConfig::Stdio {
                command: "mcp-server".to_string(),
                args: vec!["--token".to_string(), "sk-ABCDEFGH12345678".to_string()],
            },
            write_tools: vec![],
        };
        assert!(matches!(
            stdio_secret.validate(),
            Err(Error::Security { .. })
        ));

        let http_secret = McpServerConfig {
            server_id: "http_srv".to_string(),
            transport: McpTransportConfig::StreamableHttp {
                endpoint_url: "https://mcp.example.com/?key=sk-ABCDEFGH12345678".to_string(),
                keychain_service: None,
                keychain_account: None,
            },
            write_tools: vec![],
        };
        assert!(matches!(
            http_secret.validate(),
            Err(Error::Security { .. })
        ));
    }

    #[test]
    fn catalog_entries_classifies_global_project_and_override() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let global_agents = global.path().join("orrery").join("agents");
        let project_agents = project.path().join(".orrery").join("agents");
        fs::create_dir_all(&global_agents).unwrap();
        fs::create_dir_all(&project_agents).unwrap();

        let agent_toml = |id: &str| {
            format!(
                "agent_id = \"{id}\"\ndisplay_name = \"{id}\"\n[backend]\ntype = \"LocalModel\"\ninference_id = \"inf\"\nmodel = \"m\"\ntemperature = 0.0\nmax_context_tokens = 1024\n"
            )
        };
        fs::write(
            global_agents.join("global-only.toml"),
            agent_toml("global-only"),
        )
        .unwrap();
        fs::write(
            project_agents.join("project-only.toml"),
            agent_toml("project-only"),
        )
        .unwrap();
        fs::write(
            global_agents.join("overridden.toml"),
            agent_toml("overridden"),
        )
        .unwrap();
        fs::write(
            project_agents.join("overridden.toml"),
            agent_toml("overridden"),
        )
        .unwrap();

        let entries = store.catalog_entries().unwrap();
        let find_agent = |id: &str| {
            entries
                .iter()
                .find(|e| e.kind == CatalogKind::Agent && e.id == id)
                .map(|e| e.source)
        };

        assert_eq!(find_agent("global-only"), Some(CatalogSource::Global));
        assert_eq!(find_agent("project-only"), Some(CatalogSource::Project));
        assert_eq!(
            find_agent("overridden"),
            Some(CatalogSource::ProjectOverridesGlobal)
        );
    }

    #[test]
    fn theme_config_field_set_and_validate() {
        let mut cfg = ProjectConfig::default_template("t");
        assert_eq!(cfg.theme, None);
        let serialized_default = toml::to_string_pretty(&cfg).unwrap();
        assert!(!serialized_default.contains("theme"));

        cfg.set_field("theme", "solar").unwrap();
        assert_eq!(cfg.theme.as_deref(), Some("solar"));

        for bad in ["../escape", "", "   ", ".hidden", "sub/theme"] {
            assert!(
                cfg.set_field("theme", bad).is_err(),
                "expected error for theme '{bad}'"
            );
            assert_eq!(
                cfg.theme.as_deref(),
                Some("solar"),
                "failed set_field('{bad}') must not mutate cfg.theme"
            );
        }

        let profile = ProjectProfile::from_project(&cfg, &[]);
        assert_eq!(profile.theme.as_deref(), Some("solar"));

        let mut target = ProjectConfig::default_template("other");
        profile.apply(&mut target);
        assert_eq!(target.theme.as_deref(), Some("solar"));

        let reset_profile = ProjectProfile {
            theme: Some(BUILTIN_THEME_NAME.to_string()),
            ..Default::default()
        };
        reset_profile.apply(&mut target);
        assert_eq!(target.theme, None);

        cfg.set_field("theme", "default").unwrap();
        assert_eq!(cfg.theme, None);

        cfg.theme = Some("../escape".to_string());
        assert!(matches!(
            cfg.validate_staging(),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[test]
    fn load_theme_layers_project_over_global_and_builtin_default() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let global_themes = global.path().join("orrery").join("themes");
        let project_themes = project.path().join(".orrery").join("themes");
        fs::create_dir_all(&global_themes).unwrap();
        fs::create_dir_all(&project_themes).unwrap();

        // Malformed default.ron in both locations must never break built-in "default".
        fs::write(global_themes.join("default.ron"), "(((broken").unwrap();
        fs::write(project_themes.join("default.ron"), "(((broken").unwrap();
        assert_eq!(
            store.load_theme(BUILTIN_THEME_NAME).unwrap(),
            ThemeConfig::default()
        );

        let global_only_ron = "(palette: (primary: (10, 20, 30)))";
        fs::write(global_themes.join("ocean.ron"), global_only_ron).unwrap();
        let loaded_global = store.load_theme("ocean").unwrap();
        assert_eq!(loaded_global.palette.primary.channels(), (10, 20, 30));

        let global_shared_ron = "(palette: (primary: (1, 2, 3)))";
        let project_shared_ron = "(palette: (primary: (99, 88, 77)))";
        fs::write(global_themes.join("solar.ron"), global_shared_ron).unwrap();
        fs::write(project_themes.join("solar.ron"), project_shared_ron).unwrap();
        let loaded_project = store.load_theme("solar").unwrap();
        assert_eq!(loaded_project.palette.primary.channels(), (99, 88, 77));
    }

    #[test]
    fn load_theme_rejects_symlink_escape_and_oversized_file() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let outside = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let global_themes = global.path().join("orrery").join("themes");
        let project_themes = project.path().join(".orrery").join("themes");
        fs::create_dir_all(&global_themes).unwrap();
        fs::create_dir_all(&project_themes).unwrap();

        // Symlinked theme file pointing outside .orrery/ -> PathTraversal
        let outside_file = outside.path().join("secret.ron");
        fs::write(&outside_file, "(palette: (primary: (1, 2, 3)))").unwrap();
        std::os::unix::fs::symlink(&outside_file, project_themes.join("escape.ron")).unwrap();
        assert!(matches!(
            store.load_theme("escape"),
            Err(Error::PathTraversal { .. })
        ));

        // Oversized file -> Validation
        let oversized = " ".repeat((MAX_THEME_FILE_BYTES + 1) as usize);
        fs::write(project_themes.join("huge.ron"), oversized).unwrap();
        assert!(matches!(
            store.load_theme("huge"),
            Err(Error::Validation { ref field, .. }) if field == "theme"
        ));

        // Non-regular file (directory named *.ron) -> Validation
        fs::create_dir_all(project_themes.join("dir_theme.ron")).unwrap();
        assert!(matches!(
            store.load_theme("dir_theme"),
            Err(Error::Validation { ref field, .. }) if field == "theme"
        ));

        // Broken project theme must fail directly without falling back to valid global theme
        fs::write(
            global_themes.join("broken.ron"),
            "(palette: (primary: (5, 6, 7)))",
        )
        .unwrap();
        fs::write(project_themes.join("broken.ron"), "(palette: (bad").unwrap();
        assert!(matches!(
            store.load_theme("broken"),
            Err(Error::RonDe { .. })
        ));

        // Symlinked .orrery/themes directory pointing outside -> PathTraversal
        let project2 = tempfile::TempDir::new().unwrap();
        let store2 = ConfigStore::new(project2.path(), Some(global.path().to_path_buf())).unwrap();
        store2.init_project("t2").unwrap();
        std::os::unix::fs::symlink(outside.path(), project2.path().join(".orrery/themes")).unwrap();
        assert!(matches!(
            store2.load_theme("secret"),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[test]
    fn load_theme_or_default_falls_back_on_missing_malformed_or_escape() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let outside = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let project_themes = project.path().join(".orrery").join("themes");
        fs::create_dir_all(&project_themes).unwrap();

        assert_eq!(
            store.load_theme_or_default(None),
            (ThemeConfig::default(), None)
        );
        assert_eq!(
            store.load_theme_or_default(Some(BUILTIN_THEME_NAME)),
            (ThemeConfig::default(), None)
        );

        let (cfg_missing, warn_missing) = store.load_theme_or_default(Some("nonexistent"));
        assert_eq!(cfg_missing, ThemeConfig::default());
        assert!(
            warn_missing
                .as_deref()
                .is_some_and(|w| w.contains("nonexistent") && w.contains("using default"))
        );

        fs::write(project_themes.join("bad.ron"), "(unknown_field: 1)").unwrap();
        let (cfg_bad, warn_bad) = store.load_theme_or_default(Some("bad"));
        assert_eq!(cfg_bad, ThemeConfig::default());
        assert!(
            warn_bad
                .as_deref()
                .is_some_and(|w| w.contains("bad") && w.contains("using default"))
        );

        let outside_file = outside.path().join("secret.ron");
        fs::write(&outside_file, "(palette: (primary: (1, 2, 3)))").unwrap();
        std::os::unix::fs::symlink(&outside_file, project_themes.join("escape.ron")).unwrap();
        let (cfg_escape, warn_escape) = store.load_theme_or_default(Some("escape"));
        assert_eq!(cfg_escape, ThemeConfig::default());
        assert!(
            warn_escape
                .as_deref()
                .is_some_and(|w| w.contains("escape") && w.contains("using default"))
        );
    }

    #[test]
    fn list_themes_merges_builtin_global_and_project() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let outside = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let global_themes = global.path().join("orrery").join("themes");
        let project_themes = project.path().join(".orrery").join("themes");
        fs::create_dir_all(&global_themes).unwrap();
        fs::create_dir_all(&project_themes).unwrap();

        fs::write(global_themes.join("default.ron"), "()").unwrap();
        fs::write(global_themes.join(".hidden.ron"), "()").unwrap();
        fs::write(global_themes.join("zeta.ron"), "()").unwrap();
        fs::write(global_themes.join("amber.ron"), "()").unwrap();
        fs::write(global_themes.join("shared.ron"), "()").unwrap();

        fs::write(project_themes.join("default.ron"), "()").unwrap();
        fs::write(project_themes.join("shared.ron"), "()").unwrap();
        fs::write(project_themes.join("cobalt.ron"), "()").unwrap();

        let entries = store.list_themes().unwrap();
        assert_eq!(
            entries,
            vec![
                ThemeEntry {
                    name: "default".to_string(),
                    source: ThemeSource::Builtin,
                },
                ThemeEntry {
                    name: "amber".to_string(),
                    source: ThemeSource::Global,
                },
                ThemeEntry {
                    name: "cobalt".to_string(),
                    source: ThemeSource::Project,
                },
                ThemeEntry {
                    name: "shared".to_string(),
                    source: ThemeSource::Project,
                },
                ThemeEntry {
                    name: "zeta".to_string(),
                    source: ThemeSource::Global,
                },
            ]
        );

        let outside_file = outside.path().join("leak.ron");
        fs::write(&outside_file, "()").unwrap();
        std::os::unix::fs::symlink(&outside_file, project_themes.join("leak.ron")).unwrap();
        assert!(matches!(
            store.list_themes(),
            Err(Error::PathTraversal { .. })
        ));
    }

    #[test]
    fn list_themes_and_profiles_skip_non_regular_dirs_while_rejecting_escapes() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let outside = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let project_themes = project.path().join(".orrery").join("themes");
        let global_profiles = global.path().join("orrery").join("profiles");
        fs::create_dir_all(project_themes.join("dir_theme.ron")).unwrap();
        fs::write(project_themes.join("valid.ron"), "()").unwrap();

        fs::create_dir_all(global_profiles.join("dir_profile.toml")).unwrap();
        fs::write(global_profiles.join("valid.toml"), "").unwrap();

        assert_eq!(
            store.list_themes().unwrap(),
            vec![
                ThemeEntry {
                    name: BUILTIN_THEME_NAME.to_string(),
                    source: ThemeSource::Builtin,
                },
                ThemeEntry {
                    name: "valid".to_string(),
                    source: ThemeSource::Project,
                },
            ]
        );
        assert_eq!(store.list_profiles().unwrap(), vec!["valid".to_string()]);

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path(), project_themes.join("escape_dir.ron"))
                .unwrap();
            assert!(matches!(
                store.list_themes(),
                Err(Error::PathTraversal { .. })
            ));
        }
    }

    #[cfg(unix)]
    #[test]
    fn load_theme_rejects_symlink_escaping_themes_subdir_into_orrery() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let project_orrery = project.path().join(".orrery");
        let project_themes = project_orrery.join("themes");
        let global_themes = global.path().join("orrery").join("themes");
        fs::create_dir_all(&project_themes).unwrap();
        fs::create_dir_all(&global_themes).unwrap();

        fs::write(
            project_orrery.join("other.ron"),
            "(palette: (primary: (1, 2, 3)))",
        )
        .unwrap();
        fs::write(
            project_themes.join("real.ron"),
            "(palette: (primary: (44, 55, 66)))",
        )
        .unwrap();
        std::os::unix::fs::symlink("../other.ron", project_themes.join("parent_escape.ron"))
            .unwrap();
        std::os::unix::fs::symlink("real.ron", project_themes.join("local_alias.ron")).unwrap();

        assert!(matches!(
            store.load_theme("parent_escape"),
            Err(Error::PathTraversal { .. })
        ));
        let loaded_alias = store.load_theme("local_alias").unwrap();
        assert_eq!(loaded_alias.palette.primary.channels(), (44, 55, 66));

        // Second project without .orrery/themes/ falls through to global themes directory.
        let project2 = tempfile::TempDir::new().unwrap();
        let store2 = ConfigStore::new(project2.path(), Some(global.path().to_path_buf())).unwrap();
        store2.init_project("t2").unwrap();
        fs::write(
            global_themes.join("global_only.ron"),
            "(palette: (primary: (77, 88, 99)))",
        )
        .unwrap();
        let loaded_global = store2.load_theme("global_only").unwrap();
        assert_eq!(loaded_global.palette.primary.channels(), (77, 88, 99));
    }

    #[cfg(unix)]
    #[test]
    fn config_store_anchors_skills_profiles_agents_roles_mcp_to_subdirs() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let project_orrery = project.path().join(".orrery");
        let global_orrery = global.path().join("orrery");
        let project_skills = project_orrery.join("skills");
        let global_profiles = global_orrery.join("profiles");
        let project_agents = project_orrery.join("agents");
        let project_roles = project_orrery.join("roles");
        let project_mcp = project_orrery.join("mcp");

        fs::create_dir_all(&project_skills).unwrap();
        fs::create_dir_all(&global_profiles).unwrap();
        fs::create_dir_all(&project_agents).unwrap();
        fs::create_dir_all(&project_roles).unwrap();
        fs::create_dir_all(&project_mcp).unwrap();

        let global_inf_path = global_orrery.join("inference.toml");
        let other_toml_path = project_orrery.join("other.toml");
        let project_toml_path = project_orrery.join("project.toml");

        fs::write(&global_inf_path, "inference = []\n").unwrap();
        fs::write(&other_toml_path, "marker = \"untouched\"\n").unwrap();

        let orig_project_toml = fs::read_to_string(&project_toml_path).unwrap();
        let orig_other_toml = fs::read_to_string(&other_toml_path).unwrap();
        let orig_global_inf = fs::read_to_string(&global_inf_path).unwrap();

        let skill_link = project_skills.join("escape.md");
        let profile_link = global_profiles.join("escape.toml");
        let agent_link = project_agents.join("escape.toml");
        let role_link = project_roles.join("escape.toml");
        let mcp_link = project_mcp.join("servers.toml");

        std::os::unix::fs::symlink("../project.toml", &skill_link).unwrap();
        std::os::unix::fs::symlink("../inference.toml", &profile_link).unwrap();
        std::os::unix::fs::symlink("../project.toml", &agent_link).unwrap();
        std::os::unix::fs::symlink("../other.toml", &role_link).unwrap();
        std::os::unix::fs::symlink("../project.toml", &mcp_link).unwrap();

        let profile = ProjectProfile::default();
        let server = McpServerConfig {
            server_id: "fs".to_string(),
            transport: McpTransportConfig::Stdio {
                command: "npx".to_string(),
                args: vec!["-y".to_string(), "server".to_string()],
            },
            write_tools: Vec::new(),
        };

        assert!(matches!(
            store.load_skill("escape"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.load_profile("escape"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.save_profile("escape", &profile),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.remove_agent("escape"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.remove_role("escape"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.load_role_rules("escape"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.load_mcp_servers(),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.save_mcp_server(&server),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.remove_mcp_server("fs"),
            Err(Error::PathTraversal { .. })
        ));
        assert!(matches!(
            store.catalog_entries(),
            Err(Error::PathTraversal { .. })
        ));

        assert_eq!(
            fs::read_to_string(&project_toml_path).unwrap(),
            orig_project_toml
        );
        assert_eq!(
            fs::read_to_string(&other_toml_path).unwrap(),
            orig_other_toml
        );
        assert_eq!(
            fs::read_to_string(&global_inf_path).unwrap(),
            orig_global_inf
        );

        fs::remove_file(&skill_link).unwrap();
        fs::remove_file(&profile_link).unwrap();
        fs::remove_file(&agent_link).unwrap();
        fs::remove_file(&role_link).unwrap();
        fs::remove_file(&mcp_link).unwrap();

        fs::create_dir_all(project_skills.join("dir_skill.md")).unwrap();
        fs::write(project_skills.join("valid_skill.md"), "# Valid skill\n").unwrap();

        let entries = store.catalog_entries().unwrap();
        let skill_ids: Vec<&str> = entries
            .iter()
            .filter(|e| e.kind == CatalogKind::Skill)
            .map(|e| e.id.as_str())
            .collect();
        assert!(skill_ids.contains(&"valid_skill"));
        assert!(!skill_ids.contains(&"dir_skill"));
        assert!(matches!(
            store.load_skill("dir_skill"),
            Err(Error::Validation { .. })
        ));
    }

    #[test]
    fn load_theme_skips_project_ron_directory_to_match_list_themes() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let global_themes = global.path().join("orrery").join("themes");
        let project_themes = project.path().join(".orrery").join("themes");
        fs::create_dir_all(&global_themes).unwrap();
        fs::create_dir_all(project_themes.join("solar.ron")).unwrap();
        fs::write(
            global_themes.join("solar.ron"),
            "(palette: (primary: (12, 34, 56)))",
        )
        .unwrap();

        let listed = store.list_themes().unwrap();
        assert!(listed.contains(&ThemeEntry {
            name: "solar".to_string(),
            source: ThemeSource::Global,
        }));

        let loaded = store.load_theme("solar").unwrap();
        assert_eq!(loaded.palette.primary.channels(), (12, 34, 56));
    }

    #[test]
    fn role_validation_and_inference_catalog_preserve_relative_compose() {
        let project = tempfile::TempDir::new().unwrap();
        let global = tempfile::TempDir::new().unwrap();
        let store = ConfigStore::new(project.path(), Some(global.path().to_path_buf())).unwrap();
        store.init_project("t").unwrap();

        let mut bad_display_role = sample_roles().into_iter().next().unwrap();
        bad_display_role.display_name = "sk-testsecret1234567890abcdef".to_string();
        assert!(matches!(
            bad_display_role.validate(),
            Err(Error::Security { .. })
        ));

        let mut bad_tool_role = sample_roles().into_iter().next().unwrap();
        bad_tool_role.allowed_mcp_tools = vec!["fs:sk-testsecret1234567890abcdef".to_string()];
        assert!(matches!(
            bad_tool_role.validate(),
            Err(Error::Security { .. })
        ));

        let secret_rules = "token = ghp_1234567890abcdefghijklmnopqrstuv";
        assert!(matches!(
            validate_role_rules(secret_rules),
            Err(Error::Security { .. })
        ));
        let valid_role = sample_roles().into_iter().next().unwrap();
        assert!(matches!(
            store.save_role(&valid_role, secret_rules),
            Err(Error::Security { .. })
        ));

        assert_eq!(
            parse_write_tool_spec("write_file:path,dest").unwrap(),
            WriteToolSpec {
                tool: "write_file".to_string(),
                path_args: vec!["path".to_string(), "dest".to_string()],
            }
        );
        assert!(matches!(
            parse_write_tool_spec("write_file"),
            Err(Error::Validation { ref field, .. }) if field == "write_tools"
        ));
        assert!(matches!(
            parse_write_tool_spec("write_file:path,"),
            Err(Error::Validation { ref field, .. }) if field == "write_tools"
        ));

        let compose_path = project.path().join(".orrery").join("compose.yml");
        fs::write(&compose_path, "services: {}\n").unwrap();
        let inf = InferenceConfig {
            inference_id: "local-compose".to_string(),
            endpoint_url: "http://127.0.0.1:8080".to_string(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::Compose {
                file: PathBuf::from("compose.yml"),
                service: Some("llm".to_string()),
            },
            unload_after_stage: true,
            startup_timeout_secs: 60,
        };
        store.save_inference(&inf).unwrap();

        let catalog = store.load_inference_catalog().unwrap();
        let catalog_entry = catalog
            .iter()
            .find(|i| i.inference_id == "local-compose")
            .unwrap();
        assert_eq!(
            catalog_entry.lifecycle,
            InferenceLifecycle::Compose {
                file: PathBuf::from("compose.yml"),
                service: Some("llm".to_string()),
            }
        );

        let resolved = store.load_inference().unwrap();
        let resolved_entry = resolved
            .iter()
            .find(|i| i.inference_id == "local-compose")
            .unwrap();
        let expected_canonical = fs::canonicalize(&compose_path).unwrap();
        assert_eq!(
            resolved_entry.lifecycle,
            InferenceLifecycle::Compose {
                file: expected_canonical,
                service: Some("llm".to_string()),
            }
        );
    }

    #[test]
    fn agent_cli_cargo_cache_dir_serde_and_validation() {
        let base_toml = r#"
agent_id = "cli-cache"
display_name = "CLI Cache"

[backend]
type = "AgentCli"
image = "ghcr.io/example/agent:1.0"
command = ["agent"]
workspace_mount = "ReadWrite"
memory_limit_mb = 2048
timeout_secs = 600
"#;
        let parsed: AgentConfig = toml::from_str(base_toml).unwrap();
        parsed.validate().unwrap();
        assert!(matches!(
            parsed.backend,
            AgentBackend::AgentCli {
                cargo_cache_dir: None,
                ..
            }
        ));
        let reserialized = toml::to_string(&parsed).unwrap();
        assert!(!reserialized.contains("cargo_cache_dir"));

        let mut with_cache = parsed.clone();
        if let AgentBackend::AgentCli {
            ref mut cargo_cache_dir,
            ..
        } = with_cache.backend
        {
            *cargo_cache_dir = Some(PathBuf::from("/home/testuser/.cache/cargo-build/orrery"));
        }
        with_cache.validate().unwrap();
        let toml_out = toml::to_string(&with_cache).unwrap();
        assert!(toml_out.contains("cargo_cache_dir"));
        let roundtrip: AgentConfig = toml::from_str(&toml_out).unwrap();
        assert_eq!(roundtrip, with_cache);

        for bad in [
            "relative/cache",
            "/",
            "/etc/cargo-cache",
            "/var/lib/cache",
            "/home/testuser/../escape",
            "/home/testuser/.ssh/cache",
            "/home/testuser/.gnupg/cache",
        ] {
            let mut bad_agent = parsed.clone();
            if let AgentBackend::AgentCli {
                ref mut cargo_cache_dir,
                ..
            } = bad_agent.backend
            {
                *cargo_cache_dir = Some(PathBuf::from(bad));
            }
            assert!(
                matches!(
                    bad_agent.validate(),
                    Err(Error::Validation { ref field, .. }) if field == "backend.cargo_cache_dir"
                ),
                "expected Validation error on backend.cargo_cache_dir for {bad:?}"
            );
        }

        let mut secret_cache = parsed;
        if let AgentBackend::AgentCli {
            ref mut cargo_cache_dir,
            ..
        } = secret_cache.backend
        {
            *cargo_cache_dir = Some(PathBuf::from("/tmp/sk-ABCDEFGH12345678"));
        }
        assert!(matches!(
            secret_cache.validate_no_embedded_secrets(),
            Err(Error::Security { .. })
        ));
    }

    #[test]
    fn cargo_cache_dir_rejects_unsafe_paths_and_chars() {
        let make_agent = |dir: PathBuf| AgentConfig {
            agent_id: "cli-cache".to_string(),
            display_name: "CLI Cache".to_string(),
            backend: AgentBackend::AgentCli {
                image: "ghcr.io/example/agent:1.0".to_string(),
                command: vec!["agent".to_string()],
                workspace_mount: WorkspaceMount::ReadWrite,
                memory_limit_mb: 2048,
                timeout_secs: 600,
                keychain_service: None,
                keychain_account: None,
                secret_env: None,
                cargo_cache_dir: Some(dir),
            },
        };

        for bad in [
            "",
            "/tmp/cache:v1",
            "/tmp/foo:/etc:rw",
            "/tmp/cache\n1",
            "/tmp/cache\x1b",
            "/tmp/cache\r1",
            "/tmp/cache\x7f",
            "/run",
            "/run/user/1000",
            "/home",
            "/home/testuser",
            "/tmp",
        ] {
            let agent = make_agent(PathBuf::from(bad));
            assert!(
                matches!(
                    agent.validate(),
                    Err(Error::Validation { ref field, .. }) if field == "backend.cargo_cache_dir"
                ),
                "expected Validation error on backend.cargo_cache_dir for {bad:?}"
            );
        }

        #[cfg(unix)]
        {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt;
            let non_utf8 = PathBuf::from(OsString::from_vec(b"/tmp/orrery-\xff-cache".to_vec()));
            let agent = make_agent(non_utf8);
            assert!(matches!(
                agent.validate(),
                Err(Error::Validation { ref field, .. }) if field == "backend.cargo_cache_dir"
            ));
        }

        for good in [
            "/tmp/orrery-cache",
            "/home/testuser/.cache/cargo-build/orrery",
        ] {
            let agent = make_agent(PathBuf::from(good));
            agent
                .validate()
                .unwrap_or_else(|e| panic!("expected {good:?} to be accepted, got {e:?}"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn resolve_and_prepare_cargo_cache_dir_rejects_symlink_escapes() {
        let tmp = tempfile::TempDir::new().unwrap();

        // (a) symlink -> /etc
        let link_etc = tmp.path().join("link-etc");
        std::os::unix::fs::symlink("/etc", &link_etc).unwrap();
        assert!(matches!(
            resolve_and_prepare_cargo_cache_dir(&link_etc),
            Err(Error::Validation { ref field, .. }) if field == "backend.cargo_cache_dir"
        ));

        // (b) symlinked ancestor -> /etc with missing child <link>/sub/cache
        let link_etc_child = link_etc.join("sub").join("cache");
        assert!(matches!(
            resolve_and_prepare_cargo_cache_dir(&link_etc_child),
            Err(Error::Validation { ref field, .. }) if field == "backend.cargo_cache_dir"
        ));

        // (c) dangling symlink -> /etc/nonexistent
        let link_dangling = tmp.path().join("link-dangling");
        std::os::unix::fs::symlink("/etc/nonexistent", &link_dangling).unwrap();
        assert!(matches!(
            resolve_and_prepare_cargo_cache_dir(&link_dangling),
            Err(Error::Validation { ref field, .. }) if field == "backend.cargo_cache_dir"
        ));

        // (d) symlink -> /tmp (resolves to bare /tmp)
        let link_tmp = tmp.path().join("link-tmp");
        std::os::unix::fs::symlink("/tmp", &link_tmp).unwrap();
        assert!(matches!(
            resolve_and_prepare_cargo_cache_dir(&link_tmp),
            Err(Error::Validation { ref field, .. }) if field == "backend.cargo_cache_dir"
        ));

        // Valid subdirectory inside TempDir succeeds and returns canonical path.
        let real_subdir = tmp.path().join("nested").join("cargo-cache");
        assert!(!real_subdir.exists());
        let resolved = resolve_and_prepare_cargo_cache_dir(&real_subdir).unwrap();
        assert!(real_subdir.is_dir());
        assert_eq!(resolved, fs::canonicalize(&real_subdir).unwrap());
    }
}
