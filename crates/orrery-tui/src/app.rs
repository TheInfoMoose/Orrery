use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;

use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use orrery_core::checkpoint::{EnginePhase, StepStatus};
use orrery_core::config::{
    AgentBackend, AgentConfig, CatalogKind, CatalogSource, ExecutionMode, InferenceConfig,
    InferenceLifecycle, InferenceMode, MAX_STAGE_AGENTS, MAX_STAGES, MIN_STAGES, McpServerConfig,
    McpTransportConfig, ProjectConfig, RoleConfig, RoleKind, WorkspaceMount, WriteToolSpec,
    parse_write_tool_spec, validate_role_rules,
};
use orrery_core::engine::{EngineEvent, RunOutcome};
use orrery_core::lifecycle::{FindingDecision, FindingDisposition, LifecycleState};
use orrery_core::plan::ImplementationPlan;
use orrery_core::stream_log::StreamEvent;
use orrery_core::theme::BUILTIN_THEME_NAME;

use crate::layout::{UiLayoutRegions, UiRegion};
use crate::theme::Theme;

const STREAM_CAPACITY: usize = 2_000;
const STREAM_PAGE_STEP: usize = 10;
const REMOVE_OPTION: &str = "(remove)";
pub(crate) const EDIT_BLOCKED_WHILE_RUNNING: &str =
    "cannot edit configuration while a run is in progress";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    TopMenu,
    StepsPanel,
    StageCanvas,
    LiveStream,
    FooterMenu,
}

impl Focus {
    fn next(self) -> Self {
        match self {
            Self::TopMenu => Self::StepsPanel,
            Self::StepsPanel => Self::StageCanvas,
            Self::StageCanvas => Self::LiveStream,
            Self::LiveStream => Self::FooterMenu,
            Self::FooterMenu => Self::TopMenu,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::TopMenu => Self::FooterMenu,
            Self::StepsPanel => Self::TopMenu,
            Self::StageCanvas => Self::StepsPanel,
            Self::LiveStream => Self::StageCanvas,
            Self::FooterMenu => Self::LiveStream,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RunStatus {
    #[default]
    Idle,
    Running,
    AwaitingOperator,
    Passed,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectorKind {
    Role,
    Agent,
    Theme,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    pub stage: usize,
    pub slot: usize,
    pub kind: SelectorKind,
    pub options: Vec<String>,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogTab {
    Roles,
    Agents,
    McpServers,
    Inference,
}

impl CatalogTab {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Roles => Self::Agents,
            Self::Agents => Self::McpServers,
            Self::McpServers => Self::Inference,
            Self::Inference => Self::Roles,
        }
    }

    pub(crate) fn prev(self) -> Self {
        match self {
            Self::Roles => Self::Inference,
            Self::Agents => Self::Roles,
            Self::McpServers => Self::Agents,
            Self::Inference => Self::McpServers,
        }
    }

    pub(crate) fn catalog_kind(self) -> CatalogKind {
        match self {
            Self::Roles => CatalogKind::Role,
            Self::Agents => CatalogKind::Agent,
            Self::McpServers => CatalogKind::McpServer,
            Self::Inference => CatalogKind::Inference,
        }
    }

    pub(crate) fn kind_label(self) -> &'static str {
        match self {
            Self::Roles => "role",
            Self::Agents => "agent",
            Self::McpServers => "MCP server",
            Self::Inference => "inference",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogListState {
    pub tab: CatalogTab,
    pub selected: usize,
    pub scroll: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InferenceLifecycleKind {
    External,
    Container,
    Compose,
}

impl InferenceLifecycleKind {
    fn next(self) -> Self {
        match self {
            Self::External => Self::Container,
            Self::Container => Self::Compose,
            Self::Compose => Self::External,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::External => Self::Compose,
            Self::Container => Self::External,
            Self::Compose => Self::Container,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentBackendKind {
    LocalModel,
    AgentCli,
    CloudApi,
}

impl AgentBackendKind {
    fn next(self) -> Self {
        match self {
            Self::LocalModel => Self::AgentCli,
            Self::AgentCli => Self::CloudApi,
            Self::CloudApi => Self::LocalModel,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::LocalModel => Self::CloudApi,
            Self::AgentCli => Self::LocalModel,
            Self::CloudApi => Self::AgentCli,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpTransportKind {
    Stdio,
    StreamableHttp,
}

impl McpTransportKind {
    fn toggle(self) -> Self {
        match self {
            Self::Stdio => Self::StreamableHttp,
            Self::StreamableHttp => Self::Stdio,
        }
    }
}

pub(crate) fn parse_command_tokens(input: &str, field: &str) -> orrery_core::Result<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_token = true;
                let mut closed = false;
                for ch in chars.by_ref() {
                    if ch == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(ch);
                }
                if !closed {
                    return Err(orrery_core::Error::Validation {
                        field: field.to_string(),
                        message: "unclosed single quote".to_string(),
                    });
                }
            }
            '"' => {
                in_token = true;
                let mut closed = false;
                while let Some(ch) = chars.next() {
                    match ch {
                        '"' => {
                            closed = true;
                            break;
                        }
                        '\\' => match chars.peek().copied() {
                            Some('"' | '\\') => {
                                if let Some(escaped) = chars.next() {
                                    current.push(escaped);
                                }
                            }
                            Some(_) => {
                                current.push('\\');
                            }
                            None => {
                                return Err(orrery_core::Error::Validation {
                                    field: field.to_string(),
                                    message: "unclosed double quote".to_string(),
                                });
                            }
                        },
                        other => current.push(other),
                    }
                }
                if !closed {
                    return Err(orrery_core::Error::Validation {
                        field: field.to_string(),
                        message: "unclosed double quote".to_string(),
                    });
                }
            }
            other if other.is_whitespace() => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            other => {
                in_token = true;
                current.push(other);
            }
        }
    }

    if in_token {
        tokens.push(current);
    }

    Ok(tokens)
}

pub(crate) fn format_command_tokens(tokens: &[String]) -> String {
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        if token.is_empty()
            || token
                .chars()
                .any(|c| c.is_whitespace() || c == '\'' || c == '"' || c == '\\')
        {
            let mut quoted = String::with_capacity(token.len() + 2);
            quoted.push('"');
            for ch in token.chars() {
                if ch == '"' || ch == '\\' {
                    quoted.push('\\');
                }
                quoted.push(ch);
            }
            quoted.push('"');
            out.push(quoted);
        } else {
            out.push(token.clone());
        }
    }
    out.join(" ")
}

fn format_write_tools(write_tools: &[WriteToolSpec]) -> String {
    write_tools
        .iter()
        .map(|wt| format!("{}:{}", wt.tool, wt.path_args.join(",")))
        .collect::<Vec<_>>()
        .join("; ")
}

fn non_empty_trimmed(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogFormKind {
    Role {
        role_id: String,
        display_name: String,
        kind: RoleKind,
        allowed_mcp_tools: String,
        skills: String,
        rules_markdown: String,
    },
    Agent {
        agent_id: String,
        display_name: String,
        backend_kind: AgentBackendKind,
        inference_id: String,
        endpoint_url: String,
        model: String,
        temperature: String,
        max_context_tokens: String,
        image: String,
        command: String,
        workspace_mount: WorkspaceMount,
        memory_limit_mb: String,
        timeout_secs: String,
        secret_env: String,
        keychain_service: String,
        keychain_account: String,
    },
    McpServer {
        server_id: String,
        transport_kind: McpTransportKind,
        command: String,
        args: String,
        endpoint_url: String,
        keychain_service: String,
        keychain_account: String,
        write_tools: String,
    },
    Inference {
        inference_id: String,
        endpoint_url: String,
        mode: InferenceMode,
        lifecycle_kind: InferenceLifecycleKind,
        container_name: String,
        compose_file: String,
        compose_service: String,
        unload_after_stage: bool,
        startup_timeout_secs: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogFormState {
    pub editing_id: Option<String>,
    pub focused_field: usize,
    pub error: Option<String>,
    pub kind: CatalogFormKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CatalogFormField {
    RoleId,
    RoleDisplayName,
    RoleKind,
    RoleAllowedMcpTools,
    RoleSkills,
    RoleRulesMarkdown,
    AgentId,
    AgentDisplayName,
    AgentBackendKind,
    AgentInferenceId,
    AgentEndpointUrl,
    AgentModel,
    AgentTemperature,
    AgentMaxContextTokens,
    AgentImage,
    AgentCommand,
    AgentWorkspaceMount,
    AgentMemoryLimitMb,
    AgentTimeoutSecs,
    AgentSecretEnv,
    AgentKeychainService,
    AgentKeychainAccount,
    McpServerId,
    McpTransportKind,
    McpCommand,
    McpArgs,
    McpEndpointUrl,
    McpKeychainService,
    McpKeychainAccount,
    McpWriteTools,
    InferenceId,
    InferenceEndpointUrl,
    InferenceMode,
    InferenceLifecycleKind,
    InferenceContainerName,
    InferenceComposeFile,
    InferenceComposeService,
    InferenceUnloadAfterStage,
    InferenceStartupTimeoutSecs,
}

impl CatalogFormField {
    fn is_enum_or_bool(self) -> bool {
        matches!(
            self,
            Self::RoleKind
                | Self::AgentBackendKind
                | Self::AgentWorkspaceMount
                | Self::McpTransportKind
                | Self::InferenceMode
                | Self::InferenceLifecycleKind
                | Self::InferenceUnloadAfterStage
        )
    }
}

impl CatalogFormState {
    pub fn tab(&self) -> CatalogTab {
        match self.kind {
            CatalogFormKind::Role { .. } => CatalogTab::Roles,
            CatalogFormKind::Agent { .. } => CatalogTab::Agents,
            CatalogFormKind::McpServer { .. } => CatalogTab::McpServers,
            CatalogFormKind::Inference { .. } => CatalogTab::Inference,
        }
    }

    fn visible_fields(&self) -> Vec<CatalogFormField> {
        match &self.kind {
            CatalogFormKind::Role { .. } => vec![
                CatalogFormField::RoleId,
                CatalogFormField::RoleDisplayName,
                CatalogFormField::RoleKind,
                CatalogFormField::RoleAllowedMcpTools,
                CatalogFormField::RoleSkills,
                CatalogFormField::RoleRulesMarkdown,
            ],
            CatalogFormKind::Agent { backend_kind, .. } => {
                let mut fields = vec![
                    CatalogFormField::AgentId,
                    CatalogFormField::AgentDisplayName,
                    CatalogFormField::AgentBackendKind,
                ];
                match backend_kind {
                    AgentBackendKind::LocalModel => {
                        fields.push(CatalogFormField::AgentInferenceId);
                        fields.push(CatalogFormField::AgentModel);
                        fields.push(CatalogFormField::AgentTemperature);
                        fields.push(CatalogFormField::AgentMaxContextTokens);
                    }
                    AgentBackendKind::AgentCli => {
                        fields.push(CatalogFormField::AgentImage);
                        fields.push(CatalogFormField::AgentCommand);
                        fields.push(CatalogFormField::AgentWorkspaceMount);
                        fields.push(CatalogFormField::AgentMemoryLimitMb);
                        fields.push(CatalogFormField::AgentTimeoutSecs);
                        fields.push(CatalogFormField::AgentSecretEnv);
                        fields.push(CatalogFormField::AgentKeychainService);
                        fields.push(CatalogFormField::AgentKeychainAccount);
                    }
                    AgentBackendKind::CloudApi => {
                        fields.push(CatalogFormField::AgentEndpointUrl);
                        fields.push(CatalogFormField::AgentModel);
                        fields.push(CatalogFormField::AgentTemperature);
                        fields.push(CatalogFormField::AgentMaxContextTokens);
                        fields.push(CatalogFormField::AgentKeychainService);
                        fields.push(CatalogFormField::AgentKeychainAccount);
                    }
                }
                fields
            }
            CatalogFormKind::McpServer { transport_kind, .. } => {
                let mut fields = vec![
                    CatalogFormField::McpServerId,
                    CatalogFormField::McpTransportKind,
                ];
                match transport_kind {
                    McpTransportKind::Stdio => {
                        fields.push(CatalogFormField::McpCommand);
                        fields.push(CatalogFormField::McpArgs);
                        fields.push(CatalogFormField::McpWriteTools);
                    }
                    McpTransportKind::StreamableHttp => {
                        fields.push(CatalogFormField::McpEndpointUrl);
                        fields.push(CatalogFormField::McpKeychainService);
                        fields.push(CatalogFormField::McpKeychainAccount);
                        fields.push(CatalogFormField::McpWriteTools);
                    }
                }
                fields
            }
            CatalogFormKind::Inference { lifecycle_kind, .. } => {
                let mut fields = vec![
                    CatalogFormField::InferenceId,
                    CatalogFormField::InferenceEndpointUrl,
                    CatalogFormField::InferenceMode,
                    CatalogFormField::InferenceLifecycleKind,
                ];
                match lifecycle_kind {
                    InferenceLifecycleKind::External => {}
                    InferenceLifecycleKind::Container => {
                        fields.push(CatalogFormField::InferenceContainerName);
                    }
                    InferenceLifecycleKind::Compose => {
                        fields.push(CatalogFormField::InferenceComposeFile);
                        fields.push(CatalogFormField::InferenceComposeService);
                    }
                }
                fields.push(CatalogFormField::InferenceUnloadAfterStage);
                fields.push(CatalogFormField::InferenceStartupTimeoutSecs);
                fields
            }
        }
    }

    fn min_focused_field(&self) -> usize {
        usize::from(self.editing_id.is_some())
    }

    fn clamp_focus(&mut self) {
        let len = self.visible_fields().len();
        let min = self.min_focused_field().min(len.saturating_sub(1));
        if self.focused_field < min {
            self.focused_field = min;
        } else if self.focused_field >= len {
            self.focused_field = len.saturating_sub(1);
        }
    }

    fn focus_next(&mut self) {
        let len = self.visible_fields().len();
        let min = self.min_focused_field().min(len.saturating_sub(1));
        if self.focused_field + 1 < len {
            self.focused_field += 1;
        } else {
            self.focused_field = min;
        }
    }

    fn focus_prev(&mut self) {
        let len = self.visible_fields().len();
        let min = self.min_focused_field().min(len.saturating_sub(1));
        if self.focused_field > min {
            self.focused_field -= 1;
        } else {
            self.focused_field = len.saturating_sub(1);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Modal {
    #[default]
    None,
    Ingest {
        input: String,
        marker: String,
        marker_focused: bool,
    },
    CyclesEntry {
        input: String,
    },
    Settings,
    Help,
    QuitConfirm,
    RejectFeedback {
        input: String,
    },
    DeferReason {
        input: String,
    },
    Selector(Selector),
    CatalogList(CatalogListState),
    CatalogForm(Box<CatalogFormState>),
    Gate1Approval {
        reject_input: String,
        rejecting: bool,
        scroll: u16,
    },
    Gate2Triage {
        selected: usize,
        decisions: Vec<FindingDecision>,
        scroll: u16,
    },
    LifecycleStatus {
        scroll: u16,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppAction {
    Run,
    Interrupt,
    Approve,
    Reject(String),
    Defer(String),
    IngestPlan(PathBuf),
    SetMode(ExecutionMode),
    SetCycles(usize),
    SetStageCount(usize),
    SetStageRole {
        stage: usize,
        role_id: String,
    },
    AssignAgent {
        stage: usize,
        agent_id: String,
    },
    UnassignAgent {
        stage: usize,
        agent_id: String,
    },
    SaveRole {
        role: RoleConfig,
        rules_markdown: String,
    },
    RemoveRole(String),
    SaveAgent(AgentConfig),
    RemoveAgent(String),
    SaveMcpServer(McpServerConfig),
    RemoveMcpServer(String),
    SaveInference(InferenceConfig),
    RemoveInference(String),
    SetMouseCapture(bool),
    SetTheme(String),
    LifecycleLint,
    Gate1Approve,
    Gate1Reject(String),
    ReviewBlind,
    ReviewContract,
    Gate2ApplyTriage(Vec<FindingDecision>),
    ResumePhaseIssue,
    Quit,
    Refresh,
}

#[derive(Debug, Clone, PartialEq)]
pub struct App {
    pub project_root: PathBuf,
    pub config: ProjectConfig,
    pub roles: Vec<RoleConfig>,
    pub agents: Vec<AgentConfig>,
    pub mcp_servers: Vec<McpServerConfig>,
    pub inference: Vec<InferenceConfig>,
    pub role_rules: BTreeMap<String, String>,
    pub catalog_sources: BTreeMap<(CatalogKind, String), CatalogSource>,
    pub plan: Option<ImplementationPlan>,
    pub step_statuses: Vec<StepStatus>,
    pub lifecycle: LifecycleState,
    pub focus: Focus,
    pub modal: Modal,
    pub top_index: usize,
    pub footer_index: usize,
    pub step_selected: usize,
    pub stage_selected: usize,
    pub slot_selected: usize,
    pub step_scroll: usize,
    pub stage_scroll: usize,
    pub slot_scroll: usize,
    pub stream: VecDeque<StreamEvent>,
    pub stream_scroll: usize,
    pub mouse_capture: bool,
    pub status: RunStatus,
    pub awaiting_operator: bool,
    pub status_message: Option<String>,
    pub should_quit: bool,
    pub run_passed: usize,
    pub warnings: Vec<String>,
    pub settings_scroll: u16,
    pub help_scroll: u16,
    pub theme: Theme,
    pub available_themes: Vec<String>,
    pub theme_warning: Option<String>,
    pub theme_list_warning: Option<String>,
    pub(crate) pending_catalog_form: Option<CatalogFormState>,
}

impl App {
    pub fn new(
        project_root: PathBuf,
        config: ProjectConfig,
        roles: Vec<RoleConfig>,
        agents: Vec<AgentConfig>,
    ) -> Self {
        let mut app = Self {
            project_root,
            config,
            roles,
            agents,
            mcp_servers: Vec::new(),
            inference: Vec::new(),
            role_rules: BTreeMap::new(),
            catalog_sources: BTreeMap::new(),
            plan: None,
            step_statuses: Vec::new(),
            lifecycle: LifecycleState::default(),
            focus: Focus::TopMenu,
            modal: Modal::None,
            top_index: 0,
            footer_index: 0,
            step_selected: 0,
            stage_selected: 0,
            slot_selected: 0,
            step_scroll: 0,
            stage_scroll: 0,
            slot_scroll: 0,
            stream: VecDeque::new(),
            stream_scroll: 0,
            mouse_capture: true,
            status: RunStatus::Idle,
            awaiting_operator: false,
            status_message: None,
            should_quit: false,
            run_passed: 0,
            warnings: Vec::new(),
            settings_scroll: 0,
            help_scroll: 0,
            theme: Theme::default(),
            available_themes: vec![orrery_core::theme::BUILTIN_THEME_NAME.to_string()],
            theme_warning: None,
            theme_list_warning: None,
            pending_catalog_form: None,
        };
        app.refresh_warnings();
        app
    }

    pub fn refresh_warnings(&mut self) {
        self.warnings = match self.config.validate(&self.roles, &self.agents) {
            Ok(ws) => ws.iter().map(ToString::to_string).collect(),
            Err(e) => vec![orrery_core::render_error(&e)],
        };
        if let Some(warn) = &self.theme_warning {
            self.warnings.push(warn.clone());
        }
        if let Some(warn) = &self.theme_list_warning {
            self.warnings.push(warn.clone());
        }
    }

    fn is_running(&self) -> bool {
        matches!(
            self.status,
            RunStatus::Running | RunStatus::AwaitingOperator
        )
    }

    fn block_edit_while_running(&mut self) -> bool {
        if self.is_running() {
            self.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.to_string());
            true
        } else {
            false
        }
    }

    pub fn unlocked_slots(&self, stage: usize) -> usize {
        let Some(stage_cfg) = self.config.stages.get(stage) else {
            return 0;
        };
        if stage_cfg.role_id.trim().is_empty() {
            return 0;
        }
        let is_orchestrator = self
            .roles
            .iter()
            .find(|r| r.role_id == stage_cfg.role_id)
            .map_or(
                stage_cfg.role_id == "orchestrator",
                RoleConfig::is_orchestrator,
            );
        if is_orchestrator {
            1
        } else {
            MAX_STAGE_AGENTS.min(stage_cfg.agent_ids.len() + 1)
        }
    }

    pub fn approve_visible(&self) -> bool {
        self.awaiting_operator
    }

    pub fn push_stream_event(&mut self, event: StreamEvent) {
        while self.stream.len() >= STREAM_CAPACITY {
            self.stream.pop_front();
        }
        self.stream.push_back(event);
    }

    fn set_step_status(&mut self, step_number: usize, status: StepStatus) -> Option<StepStatus> {
        if let Some(plan) = &self.plan
            && let Some(pos) = plan.steps.iter().position(|s| s.number == step_number)
            && let Some(slot) = self.step_statuses.get_mut(pos)
        {
            return Some(std::mem::replace(slot, status));
        }
        if step_number > 0
            && let Some(slot) = self.step_statuses.get_mut(step_number - 1)
        {
            return Some(std::mem::replace(slot, status));
        }
        None
    }

    pub fn apply_engine_event(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::PhaseChanged(phase) => match phase {
                EnginePhase::Idle => {
                    self.status = RunStatus::Idle;
                    self.awaiting_operator = false;
                }
                EnginePhase::OrchestratorTurn
                | EnginePhase::StageTurn
                | EnginePhase::Gate
                | EnginePhase::Hook => {
                    self.status = RunStatus::Running;
                    self.awaiting_operator = false;
                }
                EnginePhase::AwaitingOperator => {
                    self.status = RunStatus::AwaitingOperator;
                    self.awaiting_operator = true;
                }
                EnginePhase::Done => {
                    self.status = RunStatus::Passed;
                    self.awaiting_operator = false;
                }
            },
            EngineEvent::StepStatusChanged {
                step_number,
                status,
            } => {
                let prev = self.set_step_status(*step_number, *status);
                match status {
                    StepStatus::AwaitingOperator => {
                        self.status = RunStatus::AwaitingOperator;
                        self.awaiting_operator = true;
                    }
                    StepStatus::Failed => {
                        self.status = RunStatus::Error;
                        self.awaiting_operator = false;
                    }
                    StepStatus::InProgress => {
                        self.status = RunStatus::Running;
                        self.awaiting_operator = false;
                    }
                    StepStatus::Passed => {
                        if prev != Some(StepStatus::Passed) {
                            self.run_passed = self.run_passed.saturating_add(1);
                        }
                    }
                    StepStatus::Deferred => {
                        self.awaiting_operator = false;
                    }
                    StepStatus::Pending => {}
                }
            }
            EngineEvent::RoundStarted { .. } => {
                self.status = RunStatus::Running;
                self.awaiting_operator = false;
            }
            EngineEvent::AwaitingOperator {
                step_number,
                reason,
            } => {
                self.status = RunStatus::AwaitingOperator;
                self.awaiting_operator = true;
                self.status_message = Some(reason.clone());
                self.set_step_status(*step_number, StepStatus::AwaitingOperator);
            }
            EngineEvent::RunFinished(outcome) => match outcome {
                RunOutcome::Completed { steps_passed } => {
                    self.run_passed = *steps_passed;
                    self.status = RunStatus::Passed;
                    self.awaiting_operator = false;
                }
                RunOutcome::NoPendingSteps => {
                    self.status = RunStatus::Passed;
                    self.awaiting_operator = false;
                }
                RunOutcome::AwaitingOperator {
                    step_number,
                    reason,
                } => {
                    self.status = RunStatus::AwaitingOperator;
                    self.awaiting_operator = true;
                    self.status_message = Some(reason.clone());
                    self.set_step_status(*step_number, StepStatus::AwaitingOperator);
                }
                RunOutcome::Interrupted => {
                    self.status = RunStatus::Idle;
                    self.awaiting_operator = false;
                }
                RunOutcome::Deferred {
                    step_number,
                    reason,
                } => {
                    self.status = RunStatus::Idle;
                    self.awaiting_operator = false;
                    self.status_message = Some(format!("Step {step_number} deferred: {reason}"));
                }
                RunOutcome::DeferLimitReached { deferred, limit } => {
                    self.status = RunStatus::Idle;
                    self.awaiting_operator = false;
                    self.status_message = Some(format!(
                        "Stopped: {deferred} steps deferred (limit {limit})."
                    ));
                }
            },
        }
    }

    pub fn handle_key_event(&mut self, key: KeyEvent) -> Vec<AppAction> {
        if key.kind == KeyEventKind::Release {
            return Vec::new();
        }

        // Row 1: Ctrl+C -> running: [Interrupt]; idle: []. Any other key with CONTROL or ALT -> [], no state change.
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
            && matches!(key.code, KeyCode::Char('c' | 'C'))
        {
            return if self.is_running() {
                vec![AppAction::Interrupt]
            } else {
                Vec::new()
            };
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Vec::new();
        }

        // Rows 2-5: Modal handling.
        match &mut self.modal {
            // Row 2: Text modal (Ingest, CyclesEntry, RejectFeedback)
            Modal::Ingest {
                input,
                marker,
                marker_focused,
            } => {
                return match key.code {
                    KeyCode::Tab | KeyCode::BackTab => {
                        *marker_focused = !*marker_focused;
                        Vec::new()
                    }
                    KeyCode::Char(c) if !c.is_control() => {
                        if *marker_focused {
                            marker.push(c);
                        } else {
                            input.push(c);
                        }
                        Vec::new()
                    }
                    KeyCode::Backspace => {
                        if *marker_focused {
                            marker.pop();
                        } else {
                            input.pop();
                        }
                        Vec::new()
                    }
                    KeyCode::Enter => {
                        if marker.trim().is_empty() {
                            self.status_message = Some("step marker must not be empty".to_string());
                            Vec::new()
                        } else {
                            let path = PathBuf::from(std::mem::take(input));
                            let new_marker = std::mem::take(marker);
                            if self.config.step_marker != new_marker {
                                self.config.step_marker = new_marker;
                            }
                            self.refresh_warnings();
                            self.pending_catalog_form = None;
                            self.modal = Modal::None;
                            vec![AppAction::IngestPlan(path)]
                        }
                    }
                    KeyCode::Esc => {
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
            }
            Modal::CyclesEntry { input } => {
                return match key.code {
                    KeyCode::Char(c) if c.is_ascii_digit() => {
                        if input.len() < 3 {
                            input.push(c);
                        }
                        Vec::new()
                    }
                    KeyCode::Backspace => {
                        input.pop();
                        Vec::new()
                    }
                    KeyCode::Enter => {
                        let text = std::mem::take(input);
                        let n = if text.is_empty() {
                            0
                        } else {
                            text.parse::<usize>().unwrap_or(0)
                        };
                        self.config.cycle_count = n;
                        self.refresh_warnings();
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        vec![AppAction::SetCycles(n)]
                    }
                    KeyCode::Esc => {
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
            }
            Modal::RejectFeedback { input } => {
                return match key.code {
                    KeyCode::Char(c) if !c.is_control() => {
                        input.push(c);
                        Vec::new()
                    }
                    KeyCode::Backspace => {
                        input.pop();
                        Vec::new()
                    }
                    KeyCode::Enter => {
                        let text = std::mem::take(input);
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        vec![AppAction::Reject(text)]
                    }
                    KeyCode::Esc => {
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
            }
            Modal::DeferReason { input } => {
                return match key.code {
                    KeyCode::Char(c) if !c.is_control() => {
                        input.push(c);
                        Vec::new()
                    }
                    KeyCode::Backspace => {
                        input.pop();
                        Vec::new()
                    }
                    KeyCode::Enter => {
                        if input.trim().is_empty() {
                            Vec::new()
                        } else {
                            let text = std::mem::take(input);
                            self.pending_catalog_form = None;
                            self.modal = Modal::None;
                            vec![AppAction::Defer(text)]
                        }
                    }
                    KeyCode::Esc => {
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
            }
            // Row 3: Selector
            Modal::Selector(selector) => {
                return match key.code {
                    KeyCode::Up => {
                        selector.index = selector.index.saturating_sub(1);
                        Vec::new()
                    }
                    KeyCode::Down => {
                        if selector.index + 1 < selector.options.len() {
                            selector.index += 1;
                        }
                        Vec::new()
                    }
                    KeyCode::Esc => {
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        Vec::new()
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        let stage = selector.stage;
                        let slot = selector.slot;
                        let kind = selector.kind;
                        let chosen = selector.options.get(selector.index).cloned();
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        if let Some(option) = chosen {
                            self.apply_selector_choice(stage, slot, kind, option)
                        } else {
                            Vec::new()
                        }
                    }
                    _ => Vec::new(),
                };
            }
            // Row 4: QuitConfirm
            Modal::QuitConfirm => {
                return match key.code {
                    KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        self.should_quit = true;
                        vec![AppAction::Interrupt, AppAction::Quit]
                    }
                    KeyCode::Esc | KeyCode::Char('n' | 'N') => {
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
            }
            // Row 5: Help / Settings
            Modal::Help => {
                return match key.code {
                    KeyCode::Up => {
                        self.help_scroll = self.help_scroll.saturating_sub(1);
                        Vec::new()
                    }
                    KeyCode::Down => {
                        self.help_scroll = self.help_scroll.saturating_add(1).min(500);
                        Vec::new()
                    }
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {
                        self.pending_catalog_form = None;
                        self.modal = Modal::None;
                        self.help_scroll = 0;
                        Vec::new()
                    }
                    _ => Vec::new(),
                };
            }
            Modal::Settings => {
                return self.handle_settings_key(key.code);
            }
            Modal::CatalogList(_) => {
                return self.handle_catalog_list_key(key.code);
            }
            Modal::CatalogForm(_) => {
                return self.handle_catalog_form_key(key.code);
            }
            Modal::Gate1Approval { .. } => {
                return self.handle_gate1_key(key.code);
            }
            Modal::Gate2Triage { .. } => {
                return self.handle_gate2_key(key.code);
            }
            Modal::LifecycleStatus { .. } => {
                return self.handle_lifecycle_status_key(key.code);
            }
            Modal::None => {}
        }

        // Row 6: No modal global keys.
        match key.code {
            KeyCode::Tab => {
                self.focus = self.focus.next();
                return Vec::new();
            }
            KeyCode::BackTab => {
                self.focus = self.focus.prev();
                return Vec::new();
            }
            KeyCode::Char('q') => {
                return self.activate_quit();
            }
            KeyCode::Char('?') => {
                self.modal = Modal::Help;
                return Vec::new();
            }
            KeyCode::Char('m') => {
                return self.toggle_mouse_capture();
            }
            KeyCode::Char('d') if self.approve_visible() => {
                self.modal = Modal::DeferReason {
                    input: String::new(),
                };
                return Vec::new();
            }
            KeyCode::F(5) => {
                return vec![AppAction::Refresh];
            }
            KeyCode::Char('r') if !self.is_running() => {
                return self.activate_footer_item(0);
            }
            KeyCode::Char('a') => {
                return self.activate_footer_item(1);
            }
            KeyCode::Char('x') => {
                return self.activate_footer_item(2);
            }
            KeyCode::Char('s') => {
                return self.activate_footer_item(4);
            }
            KeyCode::Char('g') => {
                self.pending_catalog_form = None;
                self.modal = Modal::Gate1Approval {
                    reject_input: String::new(),
                    rejecting: false,
                    scroll: 0,
                };
                return Vec::new();
            }
            KeyCode::Char('t') => {
                self.pending_catalog_form = None;
                let decisions = self
                    .lifecycle
                    .triage_findings
                    .iter()
                    .map(|f| FindingDecision {
                        card_id: f.card_id.clone(),
                        disposition: f.decision.unwrap_or(f.recommended),
                    })
                    .collect();
                self.modal = Modal::Gate2Triage {
                    selected: 0,
                    decisions,
                    scroll: 0,
                };
                return Vec::new();
            }
            KeyCode::Char('p') => {
                self.pending_catalog_form = None;
                self.modal = Modal::LifecycleStatus { scroll: 0 };
                return Vec::new();
            }
            KeyCode::Char('i') => {
                return self.activate_top_item(0);
            }
            KeyCode::Char('l') => {
                return self.activate_top_item(1);
            }
            KeyCode::Char('c') => {
                return self.activate_top_item(2);
            }
            KeyCode::Char('[') => {
                return self.activate_top_item(4);
            }
            KeyCode::Char(']') => {
                return self.activate_top_item(5);
            }
            KeyCode::Char(digit @ '1'..='5') => {
                self.focus = match digit {
                    '1' => Focus::TopMenu,
                    '2' => Focus::StepsPanel,
                    '3' => Focus::StageCanvas,
                    '4' => Focus::LiveStream,
                    _ => Focus::FooterMenu,
                };
                return Vec::new();
            }
            _ => {}
        }

        // Rows 7-11: Panel focus keys.
        match self.focus {
            Focus::TopMenu => self.handle_top_menu_key(key.code),
            Focus::StepsPanel => self.handle_steps_panel_key(key.code),
            Focus::StageCanvas => self.handle_stage_canvas_key(key.code),
            Focus::LiveStream => self.handle_live_stream_key(key.code),
            Focus::FooterMenu => self.handle_footer_menu_key(key.code),
        }
    }

    fn activate_quit(&mut self) -> Vec<AppAction> {
        if self.is_running() {
            self.modal = Modal::QuitConfirm;
            Vec::new()
        } else {
            self.should_quit = true;
            vec![AppAction::Quit]
        }
    }

    fn toggle_mouse_capture(&mut self) -> Vec<AppAction> {
        self.mouse_capture = !self.mouse_capture;
        vec![AppAction::SetMouseCapture(self.mouse_capture)]
    }

    fn apply_selector_choice(
        &mut self,
        stage: usize,
        slot: usize,
        kind: SelectorKind,
        option: String,
    ) -> Vec<AppAction> {
        match kind {
            SelectorKind::Role => match self.config.set_stage_role(stage, option.clone()) {
                Ok(()) => {
                    let max_slot = self.unlocked_slots(self.stage_selected);
                    self.slot_selected = self.slot_selected.min(max_slot);
                    self.refresh_warnings();
                    vec![AppAction::SetStageRole {
                        stage,
                        role_id: option,
                    }]
                }
                Err(err) => {
                    self.status_message = Some(orrery_core::render_error(&err));
                    Vec::new()
                }
            },
            SelectorKind::Agent => {
                if option == REMOVE_OPTION {
                    let existing = self
                        .config
                        .stages
                        .get(stage)
                        .and_then(|s| s.agent_ids.get(slot).cloned());
                    let Some(agent_id) = existing else {
                        return Vec::new();
                    };
                    match self.config.remove_agent(stage, &agent_id) {
                        Ok(()) => {
                            let max_slot = self.unlocked_slots(self.stage_selected);
                            self.slot_selected = self.slot_selected.min(max_slot);
                            self.refresh_warnings();
                            vec![AppAction::UnassignAgent { stage, agent_id }]
                        }
                        Err(err) => {
                            self.status_message = Some(orrery_core::render_error(&err));
                            Vec::new()
                        }
                    }
                } else {
                    let result = if self
                        .config
                        .stages
                        .get(stage)
                        .is_some_and(|s| slot < s.agent_ids.len())
                    {
                        self.config.replace_agent(stage, slot, option.clone())
                    } else {
                        self.config.assign_agent(stage, option.clone())
                    };
                    match result {
                        Ok(()) => {
                            self.refresh_warnings();
                            vec![AppAction::AssignAgent {
                                stage,
                                agent_id: option,
                            }]
                        }
                        Err(err) => {
                            self.status_message = Some(orrery_core::render_error(&err));
                            Vec::new()
                        }
                    }
                }
            }
            SelectorKind::Theme => {
                self.config.theme = if option == BUILTIN_THEME_NAME {
                    None
                } else {
                    Some(option.clone())
                };
                self.refresh_warnings();
                vec![AppAction::SetTheme(option)]
            }
        }
    }

    fn change_stage_count(&mut self, delta: isize) -> Vec<AppAction> {
        if self.block_edit_while_running() {
            return Vec::new();
        }
        let cur = self.config.stages.len();
        let next = if delta > 0 {
            cur.saturating_add(delta.cast_unsigned())
                .clamp(MIN_STAGES, MAX_STAGES)
        } else {
            cur.saturating_sub(delta.unsigned_abs())
                .clamp(MIN_STAGES, MAX_STAGES)
        };
        if next == cur {
            return Vec::new();
        }
        match self.config.set_stage_count(next) {
            Ok(()) => {
                if self.stage_selected >= next {
                    self.stage_selected = next - 1;
                }
                if self.stage_scroll >= next {
                    self.stage_scroll = next - 1;
                }
                let max_slot = self.unlocked_slots(self.stage_selected);
                self.slot_selected = self.slot_selected.min(max_slot);
                self.refresh_warnings();
                vec![AppAction::SetStageCount(next)]
            }
            Err(err) => {
                self.status_message = Some(orrery_core::render_error(&err));
                Vec::new()
            }
        }
    }

    /// What Enter / Space on top-menu item `index` does. Direct keys call it too.
    fn activate_top_item(&mut self, index: usize) -> Vec<AppAction> {
        if matches!(index, 0 | 1 | 2 | 4 | 5) && self.block_edit_while_running() {
            return Vec::new();
        }
        match index {
            0 => {
                self.modal = Modal::Ingest {
                    input: String::new(),
                    marker: self.config.step_marker.clone(),
                    marker_focused: false,
                };
                Vec::new()
            }
            1 => {
                let toggled = match self.config.execution_mode {
                    ExecutionMode::Run => ExecutionMode::Loop,
                    ExecutionMode::Loop => ExecutionMode::Run,
                };
                self.config.execution_mode = toggled;
                self.refresh_warnings();
                vec![AppAction::SetMode(toggled)]
            }
            2 => {
                if self.config.execution_mode == ExecutionMode::Loop {
                    self.modal = Modal::CyclesEntry {
                        input: self.config.cycle_count.to_string(),
                    };
                }
                Vec::new()
            }
            4 => self.change_stage_count(-1),
            5 => self.change_stage_count(1),
            _ => Vec::new(),
        }
    }

    // Row 7: Focus TopMenu
    fn handle_top_menu_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        match code {
            KeyCode::Left => {
                self.top_index = self.top_index.saturating_sub(1);
                Vec::new()
            }
            KeyCode::Right => {
                if self.top_index < 5 {
                    self.top_index += 1;
                }
                Vec::new()
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.activate_top_item(self.top_index),
            KeyCode::Char('+' | '-') => match self.top_index {
                2 => {
                    if self.block_edit_while_running() {
                        return Vec::new();
                    }
                    if self.config.execution_mode == ExecutionMode::Run {
                        return Vec::new();
                    }
                    let next = if code == KeyCode::Char('+') {
                        self.config.cycle_count.saturating_add(1)
                    } else {
                        self.config.cycle_count.saturating_sub(1)
                    };
                    self.config.cycle_count = next;
                    self.refresh_warnings();
                    vec![AppAction::SetCycles(next)]
                }
                4 | 5 => {
                    if self.block_edit_while_running() {
                        return Vec::new();
                    }
                    let delta = if code == KeyCode::Char('+') { 1 } else { -1 };
                    self.change_stage_count(delta)
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    // Row 8: Focus StepsPanel
    fn handle_steps_panel_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        match code {
            KeyCode::Up => {
                self.step_selected = self.step_selected.saturating_sub(1);
                Vec::new()
            }
            KeyCode::Down => {
                let len = self
                    .plan
                    .as_ref()
                    .map_or(0, |p| p.steps.len())
                    .max(self.step_statuses.len());
                if len > 0 && self.step_selected + 1 < len {
                    self.step_selected += 1;
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    // Row 9: Focus StageCanvas
    fn handle_stage_canvas_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        match code {
            KeyCode::Left => {
                if self.stage_selected > 0 {
                    self.stage_selected -= 1;
                    if self.stage_selected < self.stage_scroll {
                        self.stage_scroll = self.stage_selected;
                    }
                    let max_slot = self.unlocked_slots(self.stage_selected);
                    self.slot_selected = self.slot_selected.min(max_slot);
                }
                Vec::new()
            }
            KeyCode::Right => {
                if self.stage_selected + 1 < self.config.stages.len() {
                    self.stage_selected += 1;
                    let max_slot = self.unlocked_slots(self.stage_selected);
                    self.slot_selected = self.slot_selected.min(max_slot);
                }
                Vec::new()
            }
            KeyCode::Up => {
                self.slot_selected = self.slot_selected.saturating_sub(1);
                if self.slot_selected == 0 {
                    self.slot_scroll = 0;
                } else if self.slot_selected - 1 < self.slot_scroll {
                    self.slot_scroll = self.slot_selected - 1;
                }
                Vec::new()
            }
            KeyCode::Down => {
                let max_slot = self.unlocked_slots(self.stage_selected);
                if self.slot_selected < max_slot {
                    self.slot_selected += 1;
                }
                Vec::new()
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.open_stage_canvas_selector(),
            KeyCode::Delete => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                if self.slot_selected == 0 {
                    return Vec::new();
                }
                let slot_idx = self.slot_selected - 1;
                let Some(agent_id) = self
                    .config
                    .stages
                    .get(self.stage_selected)
                    .and_then(|s| s.agent_ids.get(slot_idx))
                    .cloned()
                else {
                    return Vec::new();
                };
                match self.config.remove_agent(self.stage_selected, &agent_id) {
                    Ok(()) => {
                        let max_slot = self.unlocked_slots(self.stage_selected);
                        self.slot_selected = self.slot_selected.min(max_slot);
                        self.refresh_warnings();
                        vec![AppAction::UnassignAgent {
                            stage: self.stage_selected,
                            agent_id,
                        }]
                    }
                    Err(err) => {
                        self.status_message = Some(orrery_core::render_error(&err));
                        Vec::new()
                    }
                }
            }
            _ => Vec::new(),
        }
    }

    fn open_stage_canvas_selector(&mut self) -> Vec<AppAction> {
        if self.block_edit_while_running() {
            return Vec::new();
        }
        let stage = self.stage_selected;
        if self.slot_selected == 0 {
            let options = self.roles.iter().map(|r| r.role_id.clone()).collect();
            self.modal = Modal::Selector(Selector {
                stage,
                slot: 0,
                kind: SelectorKind::Role,
                options,
                index: 0,
            });
            return Vec::new();
        }
        let max_slot = self.unlocked_slots(stage);
        if self.slot_selected > max_slot {
            return Vec::new();
        }
        let slot_idx = self.slot_selected - 1;
        let mut options: Vec<String> = self.agents.iter().map(|a| a.agent_id.clone()).collect();
        let holds_agent = self
            .config
            .stages
            .get(stage)
            .is_some_and(|s| slot_idx < s.agent_ids.len());
        if holds_agent {
            options.push(REMOVE_OPTION.to_string());
        }
        self.modal = Modal::Selector(Selector {
            stage,
            slot: slot_idx,
            kind: SelectorKind::Agent,
            options,
            index: 0,
        });
        Vec::new()
    }

    // Row 10: Focus LiveStream
    fn handle_live_stream_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        match code {
            KeyCode::Up => {
                self.stream_scroll = self.stream_scroll.saturating_add(1);
                Vec::new()
            }
            KeyCode::Down => {
                self.stream_scroll = self.stream_scroll.saturating_sub(1);
                Vec::new()
            }
            KeyCode::PageUp => {
                self.stream_scroll = self.stream_scroll.saturating_add(STREAM_PAGE_STEP);
                Vec::new()
            }
            KeyCode::PageDown => {
                self.stream_scroll = self.stream_scroll.saturating_sub(STREAM_PAGE_STEP);
                Vec::new()
            }
            KeyCode::End => {
                self.stream_scroll = 0;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// What Enter / Space on footer item `index` does. Direct keys call it too.
    fn activate_footer_item(&mut self, index: usize) -> Vec<AppAction> {
        match index {
            0 => {
                if self.is_running() {
                    vec![AppAction::Interrupt]
                } else {
                    vec![AppAction::Run]
                }
            }
            1 => {
                if self.approve_visible() {
                    vec![AppAction::Approve]
                } else {
                    Vec::new()
                }
            }
            2 => {
                if self.approve_visible() {
                    self.modal = Modal::RejectFeedback {
                        input: String::new(),
                    };
                }
                Vec::new()
            }
            3 => {
                if self.approve_visible() {
                    self.modal = Modal::DeferReason {
                        input: String::new(),
                    };
                }
                Vec::new()
            }
            4 => {
                self.modal = Modal::Settings;
                Vec::new()
            }
            5 => {
                self.modal = Modal::Help;
                Vec::new()
            }
            6 => self.toggle_mouse_capture(),
            7 => self.activate_quit(),
            _ => Vec::new(),
        }
    }

    // Row 11: Focus FooterMenu
    fn handle_footer_menu_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        if !self.approve_visible() && (1..=3).contains(&self.footer_index) {
            self.footer_index = 0;
            if matches!(code, KeyCode::Enter | KeyCode::Char(' ')) {
                return Vec::new();
            }
        }
        match code {
            KeyCode::Left => {
                self.footer_index = self.footer_index.saturating_sub(1);
                while !self.approve_visible() && (1..=3).contains(&self.footer_index) {
                    self.footer_index = self.footer_index.saturating_sub(1);
                }
                Vec::new()
            }
            KeyCode::Right => {
                if self.footer_index < 7 {
                    self.footer_index += 1;
                }
                while !self.approve_visible()
                    && (1..=3).contains(&self.footer_index)
                    && self.footer_index < 7
                {
                    self.footer_index += 1;
                }
                Vec::new()
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.activate_footer_item(self.footer_index),
            _ => Vec::new(),
        }
    }

    /// Caps the Help / Settings scroll at the last row of their text for a
    /// terminal of size `area`, so Up moves the text right after a long Down.
    pub fn clamp_modal_scroll(&mut self, area: ratatui::layout::Rect) {
        match &mut self.modal {
            Modal::Help => {
                let max = crate::widgets::modal_scroll_max(self, area);
                self.help_scroll = self.help_scroll.min(max);
            }
            Modal::Settings => {
                let max = crate::widgets::modal_scroll_max(self, area);
                self.settings_scroll = self.settings_scroll.min(max);
            }
            Modal::CatalogList(list) => {
                let len = match list.tab {
                    CatalogTab::Roles => self.roles.len(),
                    CatalogTab::Agents => self.agents.len(),
                    CatalogTab::McpServers => self.mcp_servers.len(),
                    CatalogTab::Inference => self.inference.len(),
                };
                let rect = crate::widgets::catalog_modal_rect(area);
                let visible = usize::from(rect.height.saturating_sub(4)).max(1);
                if len == 0 {
                    list.selected = 0;
                    list.scroll = 0;
                } else {
                    list.selected = list.selected.min(len - 1);
                    if list.selected < list.scroll {
                        list.scroll = list.selected;
                    } else if list.selected >= list.scroll + visible {
                        list.scroll = list.selected + 1 - visible;
                    }
                    list.scroll = list.scroll.min(len.saturating_sub(visible));
                }
            }
            Modal::Gate1Approval { .. } => {
                let max = crate::widgets::modal_scroll_max(self, area);
                if let Modal::Gate1Approval { scroll, .. } = &mut self.modal {
                    *scroll = (*scroll).min(max);
                }
            }
            Modal::Gate2Triage { .. } => {
                let max = crate::widgets::modal_scroll_max(self, area);
                let visible = crate::widgets::gate2_list_height(crate::layout::inner_rect(
                    crate::widgets::catalog_modal_rect(area),
                ));
                if let Modal::Gate2Triage {
                    selected,
                    decisions,
                    scroll,
                } = &mut self.modal
                {
                    if decisions.is_empty() {
                        *selected = 0;
                        *scroll = 0;
                    } else {
                        *selected = (*selected).min(decisions.len() - 1);
                        let visible = visible.max(1);
                        let mut s = usize::from(*scroll);
                        if *selected < s {
                            s = *selected;
                        } else if *selected >= s + visible {
                            s = *selected + 1 - visible;
                        }
                        *scroll = u16::try_from(s).unwrap_or(u16::MAX).min(max);
                    }
                }
            }
            Modal::LifecycleStatus { .. } => {
                let max = crate::widgets::modal_scroll_max(self, area);
                if let Modal::LifecycleStatus { scroll } = &mut self.modal {
                    *scroll = (*scroll).min(max);
                }
            }
            _ => {}
        }
    }

    fn catalog_tab_len(&self, tab: CatalogTab) -> usize {
        match tab {
            CatalogTab::Roles => self.roles.len(),
            CatalogTab::Agents => self.agents.len(),
            CatalogTab::McpServers => self.mcp_servers.len(),
            CatalogTab::Inference => self.inference.len(),
        }
    }

    fn catalog_item_id(&self, tab: CatalogTab, index: usize) -> Option<String> {
        match tab {
            CatalogTab::Roles => self.roles.get(index).map(|r| r.role_id.clone()),
            CatalogTab::Agents => self.agents.get(index).map(|a| a.agent_id.clone()),
            CatalogTab::McpServers => self.mcp_servers.get(index).map(|m| m.server_id.clone()),
            CatalogTab::Inference => self.inference.get(index).map(|i| i.inference_id.clone()),
        }
    }

    fn handle_catalog_list_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        let (tab, selected) = match &self.modal {
            Modal::CatalogList(list) => (list.tab, list.selected),
            _ => return Vec::new(),
        };

        match code {
            KeyCode::Left => {
                self.pending_catalog_form = None;
                if let Modal::CatalogList(list) = &mut self.modal {
                    list.tab = list.tab.prev();
                    list.selected = 0;
                    list.scroll = 0;
                }
                Vec::new()
            }
            KeyCode::Right => {
                self.pending_catalog_form = None;
                if let Modal::CatalogList(list) = &mut self.modal {
                    list.tab = list.tab.next();
                    list.selected = 0;
                    list.scroll = 0;
                }
                Vec::new()
            }
            KeyCode::Char('1') => {
                self.pending_catalog_form = None;
                if let Modal::CatalogList(list) = &mut self.modal {
                    list.tab = CatalogTab::Roles;
                    list.selected = 0;
                    list.scroll = 0;
                }
                Vec::new()
            }
            KeyCode::Char('2') => {
                self.pending_catalog_form = None;
                if let Modal::CatalogList(list) = &mut self.modal {
                    list.tab = CatalogTab::Agents;
                    list.selected = 0;
                    list.scroll = 0;
                }
                Vec::new()
            }
            KeyCode::Char('3') => {
                self.pending_catalog_form = None;
                if let Modal::CatalogList(list) = &mut self.modal {
                    list.tab = CatalogTab::McpServers;
                    list.selected = 0;
                    list.scroll = 0;
                }
                Vec::new()
            }
            KeyCode::Char('4') => {
                self.pending_catalog_form = None;
                if let Modal::CatalogList(list) = &mut self.modal {
                    list.tab = CatalogTab::Inference;
                    list.selected = 0;
                    list.scroll = 0;
                }
                Vec::new()
            }
            KeyCode::Up => {
                if let Modal::CatalogList(list) = &mut self.modal {
                    list.selected = list.selected.saturating_sub(1);
                }
                Vec::new()
            }
            KeyCode::Down => {
                let len = self.catalog_tab_len(tab);
                if let Modal::CatalogList(list) = &mut self.modal
                    && len > 0
                    && list.selected + 1 < len
                {
                    list.selected += 1;
                }
                Vec::new()
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                self.pending_catalog_form = None;
                self.modal = Modal::Settings;
                Vec::new()
            }
            KeyCode::Char('a' | '+') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                let kind = match tab {
                    CatalogTab::Roles => CatalogFormKind::Role {
                        role_id: String::new(),
                        display_name: String::new(),
                        kind: RoleKind::Implementer,
                        allowed_mcp_tools: String::new(),
                        skills: String::new(),
                        rules_markdown: String::new(),
                    },
                    CatalogTab::Agents => CatalogFormKind::Agent {
                        agent_id: String::new(),
                        display_name: String::new(),
                        backend_kind: AgentBackendKind::LocalModel,
                        inference_id: String::new(),
                        endpoint_url: String::new(),
                        model: String::new(),
                        temperature: "0.1".to_string(),
                        max_context_tokens: "32768".to_string(),
                        image: String::new(),
                        command: String::new(),
                        workspace_mount: WorkspaceMount::None,
                        memory_limit_mb: "4096".to_string(),
                        timeout_secs: "1800".to_string(),
                        secret_env: String::new(),
                        keychain_service: String::new(),
                        keychain_account: String::new(),
                    },
                    CatalogTab::McpServers => CatalogFormKind::McpServer {
                        server_id: String::new(),
                        transport_kind: McpTransportKind::Stdio,
                        command: String::new(),
                        args: String::new(),
                        endpoint_url: String::new(),
                        keychain_service: String::new(),
                        keychain_account: String::new(),
                        write_tools: String::new(),
                    },
                    CatalogTab::Inference => CatalogFormKind::Inference {
                        inference_id: String::new(),
                        endpoint_url: String::new(),
                        mode: InferenceMode::Single,
                        lifecycle_kind: InferenceLifecycleKind::External,
                        container_name: String::new(),
                        compose_file: String::new(),
                        compose_service: String::new(),
                        unload_after_stage: true,
                        startup_timeout_secs: "300".to_string(),
                    },
                };
                self.pending_catalog_form = None;
                self.modal = Modal::CatalogForm(Box::new(CatalogFormState {
                    editing_id: None,
                    focused_field: 0,
                    error: None,
                    kind,
                }));
                Vec::new()
            }
            KeyCode::Char('e') | KeyCode::Enter => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                match tab {
                    CatalogTab::Roles => {
                        let Some(role) = self.roles.get(selected) else {
                            return Vec::new();
                        };
                        let rules_markdown = self
                            .role_rules
                            .get(&role.role_id)
                            .cloned()
                            .unwrap_or_default();
                        let editing_id = role.role_id.clone();
                        self.pending_catalog_form = None;
                        self.modal = Modal::CatalogForm(Box::new(CatalogFormState {
                            editing_id: Some(editing_id),
                            focused_field: 1,
                            error: None,
                            kind: CatalogFormKind::Role {
                                role_id: role.role_id.clone(),
                                display_name: role.display_name.clone(),
                                kind: role.kind,
                                allowed_mcp_tools: role.allowed_mcp_tools.join(", "),
                                skills: role.skills.join(", "),
                                rules_markdown,
                            },
                        }));
                    }
                    CatalogTab::Agents => {
                        let Some(agent) = self.agents.get(selected) else {
                            return Vec::new();
                        };
                        let editing_id = agent.agent_id.clone();
                        let kind = match &agent.backend {
                            AgentBackend::LocalModel {
                                inference_id,
                                model,
                                temperature,
                                max_context_tokens,
                            } => CatalogFormKind::Agent {
                                agent_id: agent.agent_id.clone(),
                                display_name: agent.display_name.clone(),
                                backend_kind: AgentBackendKind::LocalModel,
                                inference_id: inference_id.clone(),
                                endpoint_url: String::new(),
                                model: model.clone(),
                                temperature: temperature.to_string(),
                                max_context_tokens: max_context_tokens.to_string(),
                                image: String::new(),
                                command: String::new(),
                                workspace_mount: WorkspaceMount::None,
                                memory_limit_mb: "4096".to_string(),
                                timeout_secs: "1800".to_string(),
                                secret_env: String::new(),
                                keychain_service: String::new(),
                                keychain_account: String::new(),
                            },
                            AgentBackend::AgentCli {
                                image,
                                command,
                                workspace_mount,
                                memory_limit_mb,
                                timeout_secs,
                                keychain_service,
                                keychain_account,
                                secret_env,
                                ..
                            } => CatalogFormKind::Agent {
                                agent_id: agent.agent_id.clone(),
                                display_name: agent.display_name.clone(),
                                backend_kind: AgentBackendKind::AgentCli,
                                inference_id: String::new(),
                                endpoint_url: String::new(),
                                model: String::new(),
                                temperature: "0.1".to_string(),
                                max_context_tokens: "32768".to_string(),
                                image: image.clone(),
                                command: format_command_tokens(command),
                                workspace_mount: *workspace_mount,
                                memory_limit_mb: memory_limit_mb.to_string(),
                                timeout_secs: timeout_secs.to_string(),
                                secret_env: secret_env.clone().unwrap_or_default(),
                                keychain_service: keychain_service.clone().unwrap_or_default(),
                                keychain_account: keychain_account.clone().unwrap_or_default(),
                            },
                            AgentBackend::CloudApi {
                                endpoint_url,
                                model,
                                temperature,
                                max_context_tokens,
                                keychain_service,
                                keychain_account,
                            } => CatalogFormKind::Agent {
                                agent_id: agent.agent_id.clone(),
                                display_name: agent.display_name.clone(),
                                backend_kind: AgentBackendKind::CloudApi,
                                inference_id: String::new(),
                                endpoint_url: endpoint_url.clone(),
                                model: model.clone(),
                                temperature: temperature.to_string(),
                                max_context_tokens: max_context_tokens.to_string(),
                                image: String::new(),
                                command: String::new(),
                                workspace_mount: WorkspaceMount::None,
                                memory_limit_mb: "4096".to_string(),
                                timeout_secs: "1800".to_string(),
                                secret_env: String::new(),
                                keychain_service: keychain_service.clone(),
                                keychain_account: keychain_account.clone(),
                            },
                        };
                        self.pending_catalog_form = None;
                        self.modal = Modal::CatalogForm(Box::new(CatalogFormState {
                            editing_id: Some(editing_id),
                            focused_field: 1,
                            error: None,
                            kind,
                        }));
                    }
                    CatalogTab::McpServers => {
                        let Some(server) = self.mcp_servers.get(selected) else {
                            return Vec::new();
                        };
                        let editing_id = server.server_id.clone();
                        let write_tools = format_write_tools(&server.write_tools);
                        let kind = match &server.transport {
                            McpTransportConfig::Stdio { command, args } => {
                                CatalogFormKind::McpServer {
                                    server_id: server.server_id.clone(),
                                    transport_kind: McpTransportKind::Stdio,
                                    command: command.clone(),
                                    args: format_command_tokens(args),
                                    endpoint_url: String::new(),
                                    keychain_service: String::new(),
                                    keychain_account: String::new(),
                                    write_tools,
                                }
                            }
                            McpTransportConfig::StreamableHttp {
                                endpoint_url,
                                keychain_service,
                                keychain_account,
                            } => CatalogFormKind::McpServer {
                                server_id: server.server_id.clone(),
                                transport_kind: McpTransportKind::StreamableHttp,
                                command: String::new(),
                                args: String::new(),
                                endpoint_url: endpoint_url.clone(),
                                keychain_service: keychain_service.clone().unwrap_or_default(),
                                keychain_account: keychain_account.clone().unwrap_or_default(),
                                write_tools,
                            },
                        };
                        self.pending_catalog_form = None;
                        self.modal = Modal::CatalogForm(Box::new(CatalogFormState {
                            editing_id: Some(editing_id),
                            focused_field: 1,
                            error: None,
                            kind,
                        }));
                    }
                    CatalogTab::Inference => {
                        let Some(inf) = self.inference.get(selected) else {
                            return Vec::new();
                        };
                        let (lifecycle_kind, container_name, compose_file, compose_service) =
                            match &inf.lifecycle {
                                InferenceLifecycle::External => (
                                    InferenceLifecycleKind::External,
                                    String::new(),
                                    String::new(),
                                    String::new(),
                                ),
                                InferenceLifecycle::Container { name } => (
                                    InferenceLifecycleKind::Container,
                                    name.clone(),
                                    String::new(),
                                    String::new(),
                                ),
                                InferenceLifecycle::Compose { file, service } => (
                                    InferenceLifecycleKind::Compose,
                                    String::new(),
                                    file.to_string_lossy().into_owned(),
                                    service.clone().unwrap_or_default(),
                                ),
                            };
                        let editing_id = inf.inference_id.clone();
                        self.pending_catalog_form = None;
                        self.modal = Modal::CatalogForm(Box::new(CatalogFormState {
                            editing_id: Some(editing_id),
                            focused_field: 1,
                            error: None,
                            kind: CatalogFormKind::Inference {
                                inference_id: inf.inference_id.clone(),
                                endpoint_url: inf.endpoint_url.clone(),
                                mode: inf.mode,
                                lifecycle_kind,
                                container_name,
                                compose_file,
                                compose_service,
                                unload_after_stage: inf.unload_after_stage,
                                startup_timeout_secs: inf.startup_timeout_secs.to_string(),
                            },
                        }));
                    }
                }
                Vec::new()
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                let Some(id) = self.catalog_item_id(tab, selected) else {
                    return Vec::new();
                };
                let catalog_kind = tab.catalog_kind();
                if self.catalog_sources.get(&(catalog_kind, id.clone()))
                    == Some(&CatalogSource::Global)
                {
                    self.status_message = Some(format!(
                        "cannot remove global {} '{id}' from project catalog",
                        tab.kind_label()
                    ));
                    return Vec::new();
                }
                self.pending_catalog_form = None;
                let action = match tab {
                    CatalogTab::Roles => {
                        self.roles.remove(selected);
                        self.role_rules.remove(&id);
                        AppAction::RemoveRole(id.clone())
                    }
                    CatalogTab::Agents => {
                        self.agents.remove(selected);
                        AppAction::RemoveAgent(id.clone())
                    }
                    CatalogTab::McpServers => {
                        self.mcp_servers.remove(selected);
                        AppAction::RemoveMcpServer(id.clone())
                    }
                    CatalogTab::Inference => {
                        self.inference.remove(selected);
                        AppAction::RemoveInference(id.clone())
                    }
                };
                self.catalog_sources.remove(&(catalog_kind, id));
                let new_len = self.catalog_tab_len(tab);
                if let Modal::CatalogList(list) = &mut self.modal {
                    if new_len == 0 {
                        list.selected = 0;
                        list.scroll = 0;
                    } else if list.selected >= new_len {
                        list.selected = new_len - 1;
                    }
                }
                self.refresh_warnings();
                vec![action]
            }
            _ => Vec::new(),
        }
    }

    fn handle_catalog_form_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        match code {
            KeyCode::Tab | KeyCode::Down => {
                if let Modal::CatalogForm(form) = &mut self.modal {
                    form.focus_next();
                }
                return Vec::new();
            }
            KeyCode::BackTab | KeyCode::Up => {
                if let Modal::CatalogForm(form) = &mut self.modal {
                    form.focus_prev();
                }
                return Vec::new();
            }
            KeyCode::Esc => {
                self.pending_catalog_form = None;
                if let Modal::CatalogForm(form) = &self.modal {
                    let tab = form.tab();
                    self.modal = Modal::CatalogList(CatalogListState {
                        tab,
                        selected: 0,
                        scroll: 0,
                    });
                }
                return Vec::new();
            }
            KeyCode::Enter => {
                return self.submit_catalog_form();
            }
            _ => {}
        }

        let Modal::CatalogForm(form) = &mut self.modal else {
            return Vec::new();
        };
        let fields = form.visible_fields();
        let Some(&field) = fields.get(form.focused_field) else {
            return Vec::new();
        };

        // Enum / bool fields cycle with Left, Right, or Space.
        match field {
            CatalogFormField::RoleKind => {
                if matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' '))
                    && let CatalogFormKind::Role { kind, .. } = &mut form.kind
                {
                    *kind = match (code, *kind) {
                        (KeyCode::Left, RoleKind::Orchestrator) => RoleKind::Validator,
                        (KeyCode::Left, RoleKind::Implementer) => RoleKind::Orchestrator,
                        (KeyCode::Left, RoleKind::Validator) => RoleKind::Implementer,
                        (_, RoleKind::Orchestrator) => RoleKind::Implementer,
                        (_, RoleKind::Implementer) => RoleKind::Validator,
                        (_, RoleKind::Validator) => RoleKind::Orchestrator,
                    };
                    form.error = None;
                }
                return Vec::new();
            }
            CatalogFormField::AgentBackendKind => {
                if matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')) {
                    if let CatalogFormKind::Agent {
                        backend_kind,
                        temperature,
                        max_context_tokens,
                        ..
                    } = &mut form.kind
                    {
                        *backend_kind = if code == KeyCode::Left {
                            backend_kind.prev()
                        } else {
                            backend_kind.next()
                        };
                        match backend_kind {
                            AgentBackendKind::LocalModel => {
                                if temperature == "0.0" {
                                    *temperature = "0.1".to_string();
                                }
                                if max_context_tokens == "65536" {
                                    *max_context_tokens = "32768".to_string();
                                }
                            }
                            AgentBackendKind::CloudApi => {
                                if temperature == "0.1" {
                                    *temperature = "0.0".to_string();
                                }
                                if max_context_tokens == "32768" {
                                    *max_context_tokens = "65536".to_string();
                                }
                            }
                            AgentBackendKind::AgentCli => {}
                        }
                    }
                    form.clamp_focus();
                    form.error = None;
                }
                return Vec::new();
            }
            CatalogFormField::AgentWorkspaceMount => {
                if matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' '))
                    && let CatalogFormKind::Agent {
                        workspace_mount, ..
                    } = &mut form.kind
                {
                    *workspace_mount = match (code, *workspace_mount) {
                        (KeyCode::Left, WorkspaceMount::None) => WorkspaceMount::ReadWrite,
                        (KeyCode::Left, WorkspaceMount::ReadOnly) => WorkspaceMount::None,
                        (KeyCode::Left, WorkspaceMount::ReadWrite) => WorkspaceMount::ReadOnly,
                        (_, WorkspaceMount::None) => WorkspaceMount::ReadOnly,
                        (_, WorkspaceMount::ReadOnly) => WorkspaceMount::ReadWrite,
                        (_, WorkspaceMount::ReadWrite) => WorkspaceMount::None,
                    };
                    form.error = None;
                }
                return Vec::new();
            }
            CatalogFormField::McpTransportKind => {
                if matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')) {
                    if let CatalogFormKind::McpServer { transport_kind, .. } = &mut form.kind {
                        *transport_kind = transport_kind.toggle();
                    }
                    form.clamp_focus();
                    form.error = None;
                }
                return Vec::new();
            }
            CatalogFormField::InferenceMode => {
                if matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' '))
                    && let CatalogFormKind::Inference { mode, .. } = &mut form.kind
                {
                    *mode = match *mode {
                        InferenceMode::Single => InferenceMode::Router,
                        InferenceMode::Router => InferenceMode::Single,
                    };
                    form.error = None;
                }
                return Vec::new();
            }
            CatalogFormField::InferenceLifecycleKind => {
                if matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' ')) {
                    if let CatalogFormKind::Inference { lifecycle_kind, .. } = &mut form.kind {
                        *lifecycle_kind = if code == KeyCode::Left {
                            lifecycle_kind.prev()
                        } else {
                            lifecycle_kind.next()
                        };
                    }
                    form.clamp_focus();
                    form.error = None;
                }
                return Vec::new();
            }
            CatalogFormField::InferenceUnloadAfterStage => {
                if matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Char(' '))
                    && let CatalogFormKind::Inference {
                        unload_after_stage, ..
                    } = &mut form.kind
                {
                    *unload_after_stage = !*unload_after_stage;
                    form.error = None;
                }
                return Vec::new();
            }
            _ => {}
        }

        // Read-only ID field when editing.
        if form.editing_id.is_some()
            && matches!(
                field,
                CatalogFormField::RoleId
                    | CatalogFormField::AgentId
                    | CatalogFormField::McpServerId
                    | CatalogFormField::InferenceId
            )
        {
            return Vec::new();
        }

        // Text fields accept printable characters (including Space) and Backspace.
        let target: Option<&mut String> = match (&mut form.kind, field) {
            (CatalogFormKind::Role { role_id, .. }, CatalogFormField::RoleId) => Some(role_id),
            (CatalogFormKind::Role { display_name, .. }, CatalogFormField::RoleDisplayName) => {
                Some(display_name)
            }
            (
                CatalogFormKind::Role {
                    allowed_mcp_tools, ..
                },
                CatalogFormField::RoleAllowedMcpTools,
            ) => Some(allowed_mcp_tools),
            (CatalogFormKind::Role { skills, .. }, CatalogFormField::RoleSkills) => Some(skills),
            (CatalogFormKind::Role { rules_markdown, .. }, CatalogFormField::RoleRulesMarkdown) => {
                Some(rules_markdown)
            }
            (CatalogFormKind::Agent { agent_id, .. }, CatalogFormField::AgentId) => Some(agent_id),
            (CatalogFormKind::Agent { display_name, .. }, CatalogFormField::AgentDisplayName) => {
                Some(display_name)
            }
            (CatalogFormKind::Agent { inference_id, .. }, CatalogFormField::AgentInferenceId) => {
                Some(inference_id)
            }
            (CatalogFormKind::Agent { endpoint_url, .. }, CatalogFormField::AgentEndpointUrl) => {
                Some(endpoint_url)
            }
            (CatalogFormKind::Agent { model, .. }, CatalogFormField::AgentModel) => Some(model),
            (CatalogFormKind::Agent { temperature, .. }, CatalogFormField::AgentTemperature) => {
                Some(temperature)
            }
            (
                CatalogFormKind::Agent {
                    max_context_tokens, ..
                },
                CatalogFormField::AgentMaxContextTokens,
            ) => Some(max_context_tokens),
            (CatalogFormKind::Agent { image, .. }, CatalogFormField::AgentImage) => Some(image),
            (CatalogFormKind::Agent { command, .. }, CatalogFormField::AgentCommand) => {
                Some(command)
            }
            (
                CatalogFormKind::Agent {
                    memory_limit_mb, ..
                },
                CatalogFormField::AgentMemoryLimitMb,
            ) => Some(memory_limit_mb),
            (CatalogFormKind::Agent { timeout_secs, .. }, CatalogFormField::AgentTimeoutSecs) => {
                Some(timeout_secs)
            }
            (CatalogFormKind::Agent { secret_env, .. }, CatalogFormField::AgentSecretEnv) => {
                Some(secret_env)
            }
            (
                CatalogFormKind::Agent {
                    keychain_service, ..
                },
                CatalogFormField::AgentKeychainService,
            ) => Some(keychain_service),
            (
                CatalogFormKind::Agent {
                    keychain_account, ..
                },
                CatalogFormField::AgentKeychainAccount,
            ) => Some(keychain_account),
            (CatalogFormKind::McpServer { server_id, .. }, CatalogFormField::McpServerId) => {
                Some(server_id)
            }
            (CatalogFormKind::McpServer { command, .. }, CatalogFormField::McpCommand) => {
                Some(command)
            }
            (CatalogFormKind::McpServer { args, .. }, CatalogFormField::McpArgs) => Some(args),
            (CatalogFormKind::McpServer { endpoint_url, .. }, CatalogFormField::McpEndpointUrl) => {
                Some(endpoint_url)
            }
            (
                CatalogFormKind::McpServer {
                    keychain_service, ..
                },
                CatalogFormField::McpKeychainService,
            ) => Some(keychain_service),
            (
                CatalogFormKind::McpServer {
                    keychain_account, ..
                },
                CatalogFormField::McpKeychainAccount,
            ) => Some(keychain_account),
            (CatalogFormKind::McpServer { write_tools, .. }, CatalogFormField::McpWriteTools) => {
                Some(write_tools)
            }
            (CatalogFormKind::Inference { inference_id, .. }, CatalogFormField::InferenceId) => {
                Some(inference_id)
            }
            (
                CatalogFormKind::Inference { endpoint_url, .. },
                CatalogFormField::InferenceEndpointUrl,
            ) => Some(endpoint_url),
            (
                CatalogFormKind::Inference { container_name, .. },
                CatalogFormField::InferenceContainerName,
            ) => Some(container_name),
            (
                CatalogFormKind::Inference { compose_file, .. },
                CatalogFormField::InferenceComposeFile,
            ) => Some(compose_file),
            (
                CatalogFormKind::Inference {
                    compose_service, ..
                },
                CatalogFormField::InferenceComposeService,
            ) => Some(compose_service),
            (
                CatalogFormKind::Inference {
                    startup_timeout_secs,
                    ..
                },
                CatalogFormField::InferenceStartupTimeoutSecs,
            ) => Some(startup_timeout_secs),
            _ => None,
        };

        if let Some(buf) = target {
            match code {
                KeyCode::Char(c) if !c.is_control() => {
                    buf.push(c);
                    form.error = None;
                }
                KeyCode::Backspace => {
                    buf.pop();
                    form.error = None;
                }
                _ => {}
            }
        }
        Vec::new()
    }

    fn set_catalog_form_error(&mut self, msg: String) -> Vec<AppAction> {
        if let Modal::CatalogForm(form) = &mut self.modal {
            form.error = Some(msg.clone());
        }
        self.status_message = Some(msg);
        Vec::new()
    }

    fn snapshot_pending_catalog_form(&mut self) {
        if let Modal::CatalogForm(form) = &self.modal {
            let mut snapshot = (**form).clone();
            snapshot.error = None;
            self.pending_catalog_form = Some(snapshot);
        }
    }

    fn submit_catalog_form(&mut self) -> Vec<AppAction> {
        if self.block_edit_while_running() {
            return Vec::new();
        }
        let Modal::CatalogForm(form) = &self.modal else {
            return Vec::new();
        };
        let editing_id = form.editing_id.clone();

        match &form.kind {
            CatalogFormKind::Role {
                role_id,
                display_name,
                kind,
                allowed_mcp_tools,
                skills,
                rules_markdown,
            } => {
                let role_id = role_id.trim().to_string();
                let display_name = display_name.trim().to_string();
                let allowed_mcp_tools: Vec<String> = allowed_mcp_tools
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect();
                let skills: Vec<String> = skills
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect();
                let rules_file = if editing_id.is_some() {
                    self.roles
                        .iter()
                        .find(|r| r.role_id == role_id)
                        .map_or_else(|| format!("{role_id}.md"), |r| r.rules_file.clone())
                } else {
                    format!("{role_id}.md")
                };
                let role = RoleConfig {
                    role_id: role_id.clone(),
                    display_name,
                    kind: *kind,
                    rules_file,
                    allowed_mcp_tools,
                    skills,
                };
                let rules_markdown = rules_markdown.clone();
                if let Err(err) = role
                    .validate()
                    .and_then(|()| validate_role_rules(&rules_markdown))
                {
                    let msg = orrery_core::render_error(&err);
                    if let Modal::CatalogForm(form) = &mut self.modal {
                        form.error = Some(msg.clone());
                    }
                    self.status_message = Some(msg);
                    return Vec::new();
                }

                let idx = if let Some(pos) = self.roles.iter().position(|r| r.role_id == role_id) {
                    self.roles[pos] = role.clone();
                    pos
                } else {
                    self.roles.push(role.clone());
                    self.roles.len() - 1
                };
                self.role_rules
                    .insert(role_id.clone(), rules_markdown.clone());
                let key = (CatalogKind::Role, role_id);
                let source = match self.catalog_sources.get(&key) {
                    Some(CatalogSource::Global | CatalogSource::ProjectOverridesGlobal) => {
                        CatalogSource::ProjectOverridesGlobal
                    }
                    _ => CatalogSource::Project,
                };
                self.catalog_sources.insert(key, source);
                self.refresh_warnings();
                self.snapshot_pending_catalog_form();
                self.modal = Modal::CatalogList(CatalogListState {
                    tab: CatalogTab::Roles,
                    selected: idx,
                    scroll: 0,
                });
                vec![AppAction::SaveRole {
                    role,
                    rules_markdown,
                }]
            }
            CatalogFormKind::Agent {
                agent_id,
                display_name,
                backend_kind,
                inference_id,
                endpoint_url,
                model,
                temperature,
                max_context_tokens,
                image,
                command,
                workspace_mount,
                memory_limit_mb,
                timeout_secs,
                secret_env,
                keychain_service,
                keychain_account,
            } => {
                let agent_id = agent_id.trim().to_string();
                let display_name = display_name.trim().to_string();
                let backend = match backend_kind {
                    AgentBackendKind::LocalModel => {
                        let Ok(temperature) = temperature.trim().parse::<f64>() else {
                            return self.set_catalog_form_error(
                                "temperature must be a finite number".to_string(),
                            );
                        };
                        let Ok(max_context_tokens) = max_context_tokens.trim().parse::<usize>()
                        else {
                            return self.set_catalog_form_error(
                                "max_context_tokens must be a positive integer".to_string(),
                            );
                        };
                        AgentBackend::LocalModel {
                            inference_id: inference_id.trim().to_string(),
                            model: model.trim().to_string(),
                            temperature,
                            max_context_tokens,
                        }
                    }
                    AgentBackendKind::AgentCli => {
                        let command = match parse_command_tokens(command, "backend.command") {
                            Ok(tokens) => tokens,
                            Err(err) => {
                                return self
                                    .set_catalog_form_error(orrery_core::render_error(&err));
                            }
                        };
                        let Ok(memory_limit_mb) = memory_limit_mb.trim().parse::<u64>() else {
                            return self.set_catalog_form_error(
                                "memory_limit_mb must be a positive integer".to_string(),
                            );
                        };
                        let Ok(timeout_secs) = timeout_secs.trim().parse::<u64>() else {
                            return self.set_catalog_form_error(
                                "timeout_secs must be a positive integer".to_string(),
                            );
                        };
                        let existing_cargo_cache_dir = editing_id.as_ref().and_then(|eid| {
                            self.agents.iter().find_map(|a| {
                                if &a.agent_id == eid {
                                    match &a.backend {
                                        AgentBackend::AgentCli {
                                            cargo_cache_dir, ..
                                        } => cargo_cache_dir.clone(),
                                        _ => None,
                                    }
                                } else {
                                    None
                                }
                            })
                        });
                        AgentBackend::AgentCli {
                            image: image.trim().to_string(),
                            command,
                            workspace_mount: *workspace_mount,
                            memory_limit_mb,
                            timeout_secs,
                            keychain_service: non_empty_trimmed(keychain_service),
                            keychain_account: non_empty_trimmed(keychain_account),
                            secret_env: non_empty_trimmed(secret_env),
                            cargo_cache_dir: existing_cargo_cache_dir,
                        }
                    }
                    AgentBackendKind::CloudApi => {
                        let Ok(temperature) = temperature.trim().parse::<f64>() else {
                            return self.set_catalog_form_error(
                                "temperature must be a finite number".to_string(),
                            );
                        };
                        let Ok(max_context_tokens) = max_context_tokens.trim().parse::<usize>()
                        else {
                            return self.set_catalog_form_error(
                                "max_context_tokens must be a positive integer".to_string(),
                            );
                        };
                        AgentBackend::CloudApi {
                            endpoint_url: endpoint_url.trim().to_string(),
                            model: model.trim().to_string(),
                            temperature,
                            max_context_tokens,
                            keychain_service: keychain_service.trim().to_string(),
                            keychain_account: keychain_account.trim().to_string(),
                        }
                    }
                };
                let agent = AgentConfig {
                    agent_id: agent_id.clone(),
                    display_name,
                    backend,
                };
                if let Err(err) = agent.validate() {
                    return self.set_catalog_form_error(orrery_core::render_error(&err));
                }

                let idx = if let Some(pos) = self.agents.iter().position(|a| a.agent_id == agent_id)
                {
                    self.agents[pos] = agent.clone();
                    pos
                } else {
                    self.agents.push(agent.clone());
                    self.agents.len() - 1
                };
                let key = (CatalogKind::Agent, agent_id);
                let source = match self.catalog_sources.get(&key) {
                    Some(CatalogSource::Global | CatalogSource::ProjectOverridesGlobal) => {
                        CatalogSource::ProjectOverridesGlobal
                    }
                    _ => CatalogSource::Project,
                };
                self.catalog_sources.insert(key, source);
                self.refresh_warnings();
                self.snapshot_pending_catalog_form();
                self.modal = Modal::CatalogList(CatalogListState {
                    tab: CatalogTab::Agents,
                    selected: idx,
                    scroll: 0,
                });
                vec![AppAction::SaveAgent(agent)]
            }
            CatalogFormKind::McpServer {
                server_id,
                transport_kind,
                command,
                args,
                endpoint_url,
                keychain_service,
                keychain_account,
                write_tools,
            } => {
                let server_id = server_id.trim().to_string();
                let mut parsed_write_tools = Vec::new();
                for entry in write_tools
                    .split(|c: char| c == ';' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                {
                    match parse_write_tool_spec(entry) {
                        Ok(spec) => parsed_write_tools.push(spec),
                        Err(err) => {
                            return self.set_catalog_form_error(orrery_core::render_error(&err));
                        }
                    }
                }
                let transport = match transport_kind {
                    McpTransportKind::Stdio => {
                        let args = match parse_command_tokens(args, "transport.args") {
                            Ok(tokens) => tokens,
                            Err(err) => {
                                return self
                                    .set_catalog_form_error(orrery_core::render_error(&err));
                            }
                        };
                        McpTransportConfig::Stdio {
                            command: command.trim().to_string(),
                            args,
                        }
                    }
                    McpTransportKind::StreamableHttp => McpTransportConfig::StreamableHttp {
                        endpoint_url: endpoint_url.trim().to_string(),
                        keychain_service: non_empty_trimmed(keychain_service),
                        keychain_account: non_empty_trimmed(keychain_account),
                    },
                };
                let server = McpServerConfig {
                    server_id: server_id.clone(),
                    transport,
                    write_tools: parsed_write_tools,
                };
                if let Err(err) = server
                    .validate()
                    .and_then(|()| server.validate_project_scope())
                {
                    return self.set_catalog_form_error(orrery_core::render_error(&err));
                }

                let idx = if let Some(pos) = self
                    .mcp_servers
                    .iter()
                    .position(|s| s.server_id == server_id)
                {
                    self.mcp_servers[pos] = server.clone();
                    pos
                } else {
                    self.mcp_servers.push(server.clone());
                    self.mcp_servers.len() - 1
                };
                let key = (CatalogKind::McpServer, server_id);
                let source = match self.catalog_sources.get(&key) {
                    Some(CatalogSource::Global | CatalogSource::ProjectOverridesGlobal) => {
                        CatalogSource::ProjectOverridesGlobal
                    }
                    _ => CatalogSource::Project,
                };
                self.catalog_sources.insert(key, source);
                self.refresh_warnings();
                self.snapshot_pending_catalog_form();
                self.modal = Modal::CatalogList(CatalogListState {
                    tab: CatalogTab::McpServers,
                    selected: idx,
                    scroll: 0,
                });
                vec![AppAction::SaveMcpServer(server)]
            }
            CatalogFormKind::Inference {
                inference_id,
                endpoint_url,
                mode,
                lifecycle_kind,
                container_name,
                compose_file,
                compose_service,
                unload_after_stage,
                startup_timeout_secs,
            } => {
                let Ok(timeout) = startup_timeout_secs.trim().parse::<u64>() else {
                    let msg = "startup_timeout_secs must be a positive integer".to_string();
                    if let Modal::CatalogForm(form) = &mut self.modal {
                        form.error = Some(msg.clone());
                    }
                    self.status_message = Some(msg);
                    return Vec::new();
                };
                let inference_id = inference_id.trim().to_string();
                let endpoint_url = endpoint_url.trim().to_string();
                let lifecycle = match lifecycle_kind {
                    InferenceLifecycleKind::External => InferenceLifecycle::External,
                    InferenceLifecycleKind::Container => InferenceLifecycle::Container {
                        name: container_name.trim().to_string(),
                    },
                    InferenceLifecycleKind::Compose => {
                        let svc = compose_service.trim();
                        InferenceLifecycle::Compose {
                            file: PathBuf::from(compose_file.trim()),
                            service: if svc.is_empty() {
                                None
                            } else {
                                Some(svc.to_string())
                            },
                        }
                    }
                };
                let inf = InferenceConfig {
                    inference_id: inference_id.clone(),
                    endpoint_url,
                    mode: *mode,
                    lifecycle,
                    unload_after_stage: *unload_after_stage,
                    startup_timeout_secs: timeout,
                };
                if let Err(err) = inf.validate().and_then(|()| inf.validate_project_scope()) {
                    let msg = orrery_core::render_error(&err);
                    if let Modal::CatalogForm(form) = &mut self.modal {
                        form.error = Some(msg.clone());
                    }
                    self.status_message = Some(msg);
                    return Vec::new();
                }

                let idx = if let Some(pos) = self
                    .inference
                    .iter()
                    .position(|i| i.inference_id == inference_id)
                {
                    self.inference[pos] = inf.clone();
                    pos
                } else {
                    self.inference.push(inf.clone());
                    self.inference.len() - 1
                };
                let key = (CatalogKind::Inference, inference_id);
                let source = match self.catalog_sources.get(&key) {
                    Some(CatalogSource::Global | CatalogSource::ProjectOverridesGlobal) => {
                        CatalogSource::ProjectOverridesGlobal
                    }
                    _ => CatalogSource::Project,
                };
                self.catalog_sources.insert(key, source);
                self.refresh_warnings();
                self.snapshot_pending_catalog_form();
                self.modal = Modal::CatalogList(CatalogListState {
                    tab: CatalogTab::Inference,
                    selected: idx,
                    scroll: 0,
                });
                vec![AppAction::SaveInference(inf)]
            }
        }
    }

    pub fn keep_selection_visible(&mut self, regions: &UiLayoutRegions) {
        if regions.too_small {
            return;
        }
        let height = usize::from(regions.live_stream.height.saturating_sub(2));
        let width = usize::from(regions.live_stream.width.saturating_sub(2));
        let limit = self.stream_scroll.saturating_add(height);
        let rows = crate::widgets::live_stream_rows(&self.stream, width, limit);
        self.stream_scroll = self.stream_scroll.min(rows.saturating_sub(height));

        let step_rows = usize::from(regions.steps_panel.height.saturating_sub(2));
        if step_rows > 0 {
            let total_steps = self
                .plan
                .as_ref()
                .map_or(0, |p| p.steps.len())
                .max(self.step_statuses.len());
            if self.step_selected < self.step_scroll {
                self.step_scroll = self.step_selected;
            } else if self.step_selected >= self.step_scroll + step_rows {
                self.step_scroll = self.step_selected + 1 - step_rows;
            }
            self.step_scroll = self.step_scroll.min(total_steps.saturating_sub(step_rows));
        }

        let canvas_inner = crate::layout::inner_rect(regions.stage_canvas);
        let max_visible_stages = if canvas_inner.width == 0 || canvas_inner.height == 0 {
            0
        } else {
            usize::from((canvas_inner.width / crate::layout::MIN_STAGE_COL_WIDTH).max(1))
        };
        if max_visible_stages > 0 {
            if self.stage_selected < self.stage_scroll {
                self.stage_scroll = self.stage_selected;
            } else if self.stage_selected >= self.stage_scroll + max_visible_stages {
                self.stage_scroll = self.stage_selected + 1 - max_visible_stages;
            }
            self.stage_scroll = self
                .stage_scroll
                .min(self.config.stages.len().saturating_sub(max_visible_stages));
        }

        if self.slot_selected > 0 {
            let slot_idx = self.slot_selected - 1;
            let header_h = canvas_inner.height.min(3);
            let visible_slots = usize::from(canvas_inner.height.saturating_sub(header_h));
            if visible_slots > 0 {
                if slot_idx < self.slot_scroll {
                    self.slot_scroll = slot_idx;
                } else if slot_idx >= self.slot_scroll + visible_slots {
                    self.slot_scroll = slot_idx + 1 - visible_slots;
                }
                let unlocked = self.unlocked_slots(self.stage_selected);
                self.slot_scroll = self.slot_scroll.min(unlocked.saturating_sub(visible_slots));
            }
        } else {
            self.slot_scroll = 0;
        }
    }

    fn handle_settings_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        match code {
            KeyCode::Up => {
                self.settings_scroll = self.settings_scroll.saturating_sub(1);
                Vec::new()
            }
            KeyCode::Down => {
                self.settings_scroll = self.settings_scroll.saturating_add(1).min(500);
                Vec::new()
            }
            KeyCode::Char('r') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                self.settings_scroll = 0;
                self.pending_catalog_form = None;
                self.modal = Modal::CatalogList(CatalogListState {
                    tab: CatalogTab::Roles,
                    selected: 0,
                    scroll: 0,
                });
                Vec::new()
            }
            KeyCode::Char('a') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                self.settings_scroll = 0;
                self.pending_catalog_form = None;
                self.modal = Modal::CatalogList(CatalogListState {
                    tab: CatalogTab::Agents,
                    selected: 0,
                    scroll: 0,
                });
                Vec::new()
            }
            KeyCode::Char('m') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                self.settings_scroll = 0;
                self.pending_catalog_form = None;
                self.modal = Modal::CatalogList(CatalogListState {
                    tab: CatalogTab::McpServers,
                    selected: 0,
                    scroll: 0,
                });
                Vec::new()
            }
            KeyCode::Char('i') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                self.settings_scroll = 0;
                self.pending_catalog_form = None;
                self.modal = Modal::CatalogList(CatalogListState {
                    tab: CatalogTab::Inference,
                    selected: 0,
                    scroll: 0,
                });
                Vec::new()
            }
            KeyCode::Char('t') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                let options = if self.available_themes.is_empty() {
                    vec![BUILTIN_THEME_NAME.to_string()]
                } else {
                    self.available_themes.clone()
                };
                let active = self.config.theme.as_deref().unwrap_or(BUILTIN_THEME_NAME);
                let index = options.iter().position(|opt| opt == active).unwrap_or(0);
                self.settings_scroll = 0;
                self.pending_catalog_form = None;
                self.modal = Modal::Selector(Selector {
                    stage: 0,
                    slot: 0,
                    kind: SelectorKind::Theme,
                    options,
                    index,
                });
                Vec::new()
            }
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {
                self.pending_catalog_form = None;
                self.modal = Modal::None;
                self.settings_scroll = 0;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_gate1_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        let rejecting = match &self.modal {
            Modal::Gate1Approval { rejecting, .. } => *rejecting,
            _ => return Vec::new(),
        };

        if rejecting {
            return match code {
                KeyCode::Char(c) if !c.is_control() => {
                    if let Modal::Gate1Approval { reject_input, .. } = &mut self.modal {
                        reject_input.push(c);
                    }
                    Vec::new()
                }
                KeyCode::Backspace => {
                    if let Modal::Gate1Approval { reject_input, .. } = &mut self.modal {
                        reject_input.pop();
                    }
                    Vec::new()
                }
                KeyCode::Up => {
                    if let Modal::Gate1Approval { scroll, .. } = &mut self.modal {
                        *scroll = scroll.saturating_sub(1);
                    }
                    Vec::new()
                }
                KeyCode::Down => {
                    if let Modal::Gate1Approval { scroll, .. } = &mut self.modal {
                        *scroll = scroll.saturating_add(1).min(500);
                    }
                    Vec::new()
                }
                KeyCode::Enter => {
                    if self.block_edit_while_running() {
                        return Vec::new();
                    }
                    let reason = match &mut self.modal {
                        Modal::Gate1Approval { reject_input, .. } => {
                            if reject_input.trim().is_empty() {
                                return Vec::new();
                            }
                            std::mem::take(reject_input)
                        }
                        _ => return Vec::new(),
                    };
                    self.pending_catalog_form = None;
                    self.modal = Modal::None;
                    vec![AppAction::Gate1Reject(reason)]
                }
                KeyCode::Esc => {
                    self.pending_catalog_form = None;
                    self.modal = Modal::None;
                    Vec::new()
                }
                _ => Vec::new(),
            };
        }

        match code {
            KeyCode::Char('a') | KeyCode::Enter => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                self.pending_catalog_form = None;
                self.modal = Modal::None;
                vec![AppAction::Gate1Approve]
            }
            KeyCode::Char('x') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                if let Modal::Gate1Approval { rejecting, .. } = &mut self.modal {
                    *rejecting = true;
                }
                Vec::new()
            }
            KeyCode::Char('l') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                vec![AppAction::LifecycleLint]
            }
            KeyCode::Up => {
                if let Modal::Gate1Approval { scroll, .. } = &mut self.modal {
                    *scroll = scroll.saturating_sub(1);
                }
                Vec::new()
            }
            KeyCode::Down => {
                if let Modal::Gate1Approval { scroll, .. } = &mut self.modal {
                    *scroll = scroll.saturating_add(1).min(500);
                }
                Vec::new()
            }
            KeyCode::Esc => {
                self.pending_catalog_form = None;
                self.modal = Modal::None;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_gate2_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        match code {
            KeyCode::Up => {
                if let Modal::Gate2Triage { selected, .. } = &mut self.modal {
                    *selected = selected.saturating_sub(1);
                }
                Vec::new()
            }
            KeyCode::Down => {
                if let Modal::Gate2Triage {
                    selected,
                    decisions,
                    ..
                } = &mut self.modal
                    && *selected + 1 < decisions.len()
                {
                    *selected += 1;
                }
                Vec::new()
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') => {
                if let Modal::Gate2Triage {
                    selected,
                    decisions,
                    ..
                } = &mut self.modal
                {
                    if decisions.is_empty() {
                        return Vec::new();
                    }
                    let idx = (*selected).min(decisions.len() - 1);
                    *selected = idx;
                    let cur = decisions[idx].disposition;
                    decisions[idx].disposition = if code == KeyCode::Left {
                        match cur {
                            FindingDisposition::NextPhase => FindingDisposition::Drop,
                            FindingDisposition::Backlog => FindingDisposition::NextPhase,
                            FindingDisposition::Drop => FindingDisposition::Backlog,
                        }
                    } else {
                        match cur {
                            FindingDisposition::NextPhase => FindingDisposition::Backlog,
                            FindingDisposition::Backlog => FindingDisposition::Drop,
                            FindingDisposition::Drop => FindingDisposition::NextPhase,
                        }
                    };
                }
                Vec::new()
            }
            KeyCode::Enter => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                let decisions = match &mut self.modal {
                    Modal::Gate2Triage { decisions, .. } => std::mem::take(decisions),
                    _ => return Vec::new(),
                };
                self.pending_catalog_form = None;
                self.modal = Modal::None;
                vec![AppAction::Gate2ApplyTriage(decisions)]
            }
            KeyCode::Esc => {
                self.pending_catalog_form = None;
                self.modal = Modal::None;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_lifecycle_status_key(&mut self, code: KeyCode) -> Vec<AppAction> {
        match code {
            KeyCode::Char('b') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                vec![AppAction::ReviewBlind]
            }
            KeyCode::Char('c') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                vec![AppAction::ReviewContract]
            }
            KeyCode::Char('i') => {
                if self.block_edit_while_running() {
                    return Vec::new();
                }
                vec![AppAction::ResumePhaseIssue]
            }
            KeyCode::Up => {
                if let Modal::LifecycleStatus { scroll } = &mut self.modal {
                    *scroll = scroll.saturating_sub(1);
                }
                Vec::new()
            }
            KeyCode::Down => {
                if let Modal::LifecycleStatus { scroll } = &mut self.modal {
                    *scroll = scroll.saturating_add(1).min(500);
                }
                Vec::new()
            }
            KeyCode::Esc => {
                self.pending_catalog_form = None;
                self.modal = Modal::None;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn handle_modal_mouse_event(
        &mut self,
        mouse: MouseEvent,
        area: ratatui::layout::Rect,
    ) -> Vec<AppAction> {
        let col = mouse.column;
        let row = mouse.row;
        match &self.modal {
            Modal::Help => {
                let rect = crate::widgets::centered_modal_rect(area);
                if !crate::layout::contains(rect, col, row) {
                    return Vec::new();
                }
                match mouse.kind {
                    MouseEventKind::ScrollUp => {
                        self.help_scroll = self.help_scroll.saturating_sub(1);
                    }
                    MouseEventKind::ScrollDown => {
                        self.help_scroll = self.help_scroll.saturating_add(1).min(500);
                    }
                    _ => {}
                }
                Vec::new()
            }
            Modal::Settings => {
                let rect = crate::widgets::centered_modal_rect(area);
                if !crate::layout::contains(rect, col, row) {
                    return Vec::new();
                }
                match mouse.kind {
                    MouseEventKind::ScrollUp => self.handle_settings_key(KeyCode::Up),
                    MouseEventKind::ScrollDown => self.handle_settings_key(KeyCode::Down),
                    MouseEventKind::Down(MouseButton::Left) => {
                        for (action, btn_rect) in crate::widgets::settings_footer_rects(area) {
                            if crate::layout::contains(btn_rect, col, row) {
                                let ch = match action {
                                    crate::widgets::SettingsFooterAction::Roles => 'r',
                                    crate::widgets::SettingsFooterAction::Agents => 'a',
                                    crate::widgets::SettingsFooterAction::McpServers => 'm',
                                    crate::widgets::SettingsFooterAction::Inference => 'i',
                                    crate::widgets::SettingsFooterAction::Theme => 't',
                                };
                                return self.handle_settings_key(KeyCode::Char(ch));
                            }
                        }
                        Vec::new()
                    }
                    _ => Vec::new(),
                }
            }
            Modal::CatalogList(list) => {
                let geom = crate::widgets::catalog_list_geometry(self, list, area);
                if !crate::layout::contains(geom.modal_rect, col, row) {
                    return Vec::new();
                }
                match mouse.kind {
                    MouseEventKind::ScrollUp => self.handle_catalog_list_key(KeyCode::Up),
                    MouseEventKind::ScrollDown => self.handle_catalog_list_key(KeyCode::Down),
                    MouseEventKind::Down(MouseButton::Left) => {
                        for (tab, tab_rect) in geom.tabs {
                            if crate::layout::contains(tab_rect, col, row) {
                                self.pending_catalog_form = None;
                                if let Modal::CatalogList(list) = &mut self.modal {
                                    list.tab = tab;
                                    list.selected = 0;
                                    list.scroll = 0;
                                }
                                return Vec::new();
                            }
                        }
                        for (item_idx, item_rect) in geom.items {
                            if crate::layout::contains(item_rect, col, row) {
                                let already_selected = matches!(
                                    &self.modal,
                                    Modal::CatalogList(list) if list.selected == item_idx
                                );
                                if already_selected {
                                    return self.handle_catalog_list_key(KeyCode::Char('e'));
                                }
                                if let Modal::CatalogList(list) = &mut self.modal {
                                    list.selected = item_idx;
                                }
                                return Vec::new();
                            }
                        }
                        for (action, btn_rect) in geom.buttons {
                            if crate::layout::contains(btn_rect, col, row) {
                                let code = match action {
                                    crate::widgets::CatalogListAction::Add => KeyCode::Char('a'),
                                    crate::widgets::CatalogListAction::Edit => KeyCode::Char('e'),
                                    crate::widgets::CatalogListAction::Remove => KeyCode::Char('d'),
                                    crate::widgets::CatalogListAction::Back => KeyCode::Esc,
                                };
                                return self.handle_catalog_list_key(code);
                            }
                        }
                        Vec::new()
                    }
                    _ => Vec::new(),
                }
            }
            Modal::CatalogForm(form) => {
                let geom = crate::widgets::catalog_form_geometry(form, area, &self.theme);
                if !crate::layout::contains(geom.modal_rect, col, row) {
                    return Vec::new();
                }
                match mouse.kind {
                    MouseEventKind::ScrollUp => self.handle_catalog_form_key(KeyCode::Up),
                    MouseEventKind::ScrollDown => self.handle_catalog_form_key(KeyCode::Down),
                    MouseEventKind::Down(MouseButton::Left) => {
                        for (field_idx, field_rect) in geom.fields {
                            if crate::layout::contains(field_rect, col, row) {
                                let (already_focused, is_choice) =
                                    if let Modal::CatalogForm(form) = &self.modal {
                                        let already = form.focused_field == field_idx;
                                        let choice = form
                                            .visible_fields()
                                            .get(field_idx)
                                            .is_some_and(|f| f.is_enum_or_bool());
                                        (already, choice)
                                    } else {
                                        (false, false)
                                    };
                                if already_focused {
                                    if is_choice {
                                        return self.handle_catalog_form_key(KeyCode::Char(' '));
                                    }
                                    return Vec::new();
                                }
                                if let Modal::CatalogForm(form) = &mut self.modal {
                                    form.focused_field = field_idx;
                                }
                                return Vec::new();
                            }
                        }
                        for (action, btn_rect) in geom.buttons {
                            if crate::layout::contains(btn_rect, col, row) {
                                let code = match action {
                                    crate::widgets::CatalogFormAction::Save => KeyCode::Enter,
                                    crate::widgets::CatalogFormAction::Next => KeyCode::Tab,
                                    crate::widgets::CatalogFormAction::Cancel => KeyCode::Esc,
                                };
                                return self.handle_catalog_form_key(code);
                            }
                        }
                        Vec::new()
                    }
                    _ => Vec::new(),
                }
            }
            Modal::Gate1Approval { rejecting, .. } => {
                let rejecting = *rejecting;
                let geom = crate::widgets::gate1_geometry(area);
                if !crate::layout::contains(geom.modal_rect, col, row) {
                    return Vec::new();
                }
                match mouse.kind {
                    MouseEventKind::ScrollUp => self.handle_gate1_key(KeyCode::Up),
                    MouseEventKind::ScrollDown => self.handle_gate1_key(KeyCode::Down),
                    MouseEventKind::Down(MouseButton::Left) => {
                        for (action, btn_rect) in geom.buttons {
                            if crate::layout::contains(btn_rect, col, row) {
                                return match action {
                                    crate::widgets::Gate1Action::Approve => {
                                        if self.block_edit_while_running() {
                                            return Vec::new();
                                        }
                                        self.pending_catalog_form = None;
                                        self.modal = Modal::None;
                                        vec![AppAction::Gate1Approve]
                                    }
                                    crate::widgets::Gate1Action::Reject => {
                                        if rejecting {
                                            self.handle_gate1_key(KeyCode::Enter)
                                        } else {
                                            self.handle_gate1_key(KeyCode::Char('x'))
                                        }
                                    }
                                    crate::widgets::Gate1Action::Lint => {
                                        if self.block_edit_while_running() {
                                            return Vec::new();
                                        }
                                        vec![AppAction::LifecycleLint]
                                    }
                                    crate::widgets::Gate1Action::Close => {
                                        self.handle_gate1_key(KeyCode::Esc)
                                    }
                                };
                            }
                        }
                        Vec::new()
                    }
                    _ => Vec::new(),
                }
            }
            Modal::Gate2Triage {
                selected,
                decisions,
                scroll,
            } => {
                let geom = crate::widgets::gate2_geometry(*selected, decisions, *scroll, area);
                if !crate::layout::contains(geom.modal_rect, col, row) {
                    return Vec::new();
                }
                match mouse.kind {
                    MouseEventKind::ScrollUp => self.handle_gate2_key(KeyCode::Up),
                    MouseEventKind::ScrollDown => self.handle_gate2_key(KeyCode::Down),
                    MouseEventKind::Down(MouseButton::Left) => {
                        for (card_idx, card_rect) in geom.cards {
                            if crate::layout::contains(card_rect, col, row) {
                                let already_selected = matches!(
                                    &self.modal,
                                    Modal::Gate2Triage { selected, .. } if *selected == card_idx
                                );
                                if already_selected {
                                    return self.handle_gate2_key(KeyCode::Char(' '));
                                }
                                if let Modal::Gate2Triage { selected, .. } = &mut self.modal {
                                    *selected = card_idx;
                                }
                                return Vec::new();
                            }
                        }
                        for (action, btn_rect) in geom.buttons {
                            if crate::layout::contains(btn_rect, col, row) {
                                let code = match action {
                                    crate::widgets::Gate2Action::Apply => KeyCode::Enter,
                                    crate::widgets::Gate2Action::Cycle => KeyCode::Char(' '),
                                    crate::widgets::Gate2Action::Close => KeyCode::Esc,
                                };
                                return self.handle_gate2_key(code);
                            }
                        }
                        Vec::new()
                    }
                    _ => Vec::new(),
                }
            }
            Modal::LifecycleStatus { .. } => {
                let geom = crate::widgets::lifecycle_status_geometry(area);
                if !crate::layout::contains(geom.modal_rect, col, row) {
                    return Vec::new();
                }
                match mouse.kind {
                    MouseEventKind::ScrollUp => self.handle_lifecycle_status_key(KeyCode::Up),
                    MouseEventKind::ScrollDown => self.handle_lifecycle_status_key(KeyCode::Down),
                    MouseEventKind::Down(MouseButton::Left) => {
                        for (action, btn_rect) in geom.buttons {
                            if crate::layout::contains(btn_rect, col, row) {
                                let code = match action {
                                    crate::widgets::LifecycleStatusAction::ReviewBlind => {
                                        KeyCode::Char('b')
                                    }
                                    crate::widgets::LifecycleStatusAction::ReviewContract => {
                                        KeyCode::Char('c')
                                    }
                                    crate::widgets::LifecycleStatusAction::PhaseIssue => {
                                        KeyCode::Char('i')
                                    }
                                    crate::widgets::LifecycleStatusAction::Close => KeyCode::Esc,
                                };
                                return self.handle_lifecycle_status_key(code);
                            }
                        }
                        Vec::new()
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    pub fn handle_mouse_event(
        &mut self,
        mouse: MouseEvent,
        regions: &UiLayoutRegions,
    ) -> Vec<AppAction> {
        if !self.mouse_capture {
            return Vec::new();
        }
        let Some(area) = regions.viewport() else {
            return Vec::new();
        };
        if self.modal != Modal::None {
            return self.handle_modal_mouse_event(mouse, area);
        }
        let Some(region) = regions.region_at(mouse.column, mouse.row) else {
            return Vec::new();
        };

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => match region {
                UiRegion::IngestButton => {
                    self.focus = Focus::TopMenu;
                    self.top_index = 0;
                    self.handle_top_menu_key(KeyCode::Enter)
                }
                UiRegion::ModeToggle => {
                    self.focus = Focus::TopMenu;
                    self.top_index = 1;
                    self.handle_top_menu_key(KeyCode::Enter)
                }
                UiRegion::CyclesControl => {
                    self.focus = Focus::TopMenu;
                    self.top_index = 2;
                    self.handle_top_menu_key(KeyCode::Enter)
                }
                UiRegion::PassedCounter => {
                    self.focus = Focus::TopMenu;
                    self.top_index = 3;
                    self.handle_top_menu_key(KeyCode::Enter)
                }
                UiRegion::StagesMinus => {
                    self.focus = Focus::TopMenu;
                    self.top_index = 4;
                    self.handle_top_menu_key(KeyCode::Enter)
                }
                UiRegion::StagesPlus => {
                    self.focus = Focus::TopMenu;
                    self.top_index = 5;
                    self.handle_top_menu_key(KeyCode::Enter)
                }
                UiRegion::StepsList => {
                    self.focus = Focus::StepsPanel;
                    let inner_y = regions.steps_panel.y.saturating_add(1);
                    let clicked_row = usize::from(mouse.row.saturating_sub(inner_y));
                    let target = self.step_scroll.saturating_add(clicked_row);
                    let len = self
                        .plan
                        .as_ref()
                        .map_or(0, |p| p.steps.len())
                        .max(self.step_statuses.len());
                    if target < len {
                        self.step_selected = target;
                    }
                    self.handle_steps_panel_key(KeyCode::Enter)
                }
                UiRegion::StageHeader(stage) => {
                    if stage < self.config.stages.len() {
                        self.focus = Focus::StageCanvas;
                        self.stage_selected = stage;
                        self.slot_selected = 0;
                        self.handle_stage_canvas_key(KeyCode::Enter)
                    } else {
                        Vec::new()
                    }
                }
                UiRegion::AgentSlot { stage, slot } => {
                    if stage < self.config.stages.len() {
                        self.focus = Focus::StageCanvas;
                        self.stage_selected = stage;
                        let unlocked = self.unlocked_slots(stage);
                        if slot < unlocked {
                            self.slot_selected = slot + 1;
                            self.handle_stage_canvas_key(KeyCode::Enter)
                        } else {
                            self.slot_selected = self.slot_selected.min(unlocked);
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    }
                }
                UiRegion::LiveStream => {
                    self.focus = Focus::LiveStream;
                    self.handle_live_stream_key(KeyCode::Enter)
                }
                UiRegion::RunStopButton => {
                    self.focus = Focus::FooterMenu;
                    self.footer_index = 0;
                    self.handle_footer_menu_key(KeyCode::Enter)
                }
                UiRegion::ApproveButton => {
                    if self.approve_visible() {
                        self.focus = Focus::FooterMenu;
                        self.footer_index = 1;
                        self.handle_footer_menu_key(KeyCode::Enter)
                    } else {
                        Vec::new()
                    }
                }
                UiRegion::RejectButton => {
                    if self.approve_visible() {
                        self.focus = Focus::FooterMenu;
                        self.footer_index = 2;
                        self.handle_footer_menu_key(KeyCode::Enter)
                    } else {
                        Vec::new()
                    }
                }
                UiRegion::DeferButton => {
                    if self.approve_visible() {
                        self.focus = Focus::FooterMenu;
                        self.footer_index = 3;
                        self.handle_footer_menu_key(KeyCode::Enter)
                    } else {
                        Vec::new()
                    }
                }
                UiRegion::SettingsButton => {
                    self.focus = Focus::FooterMenu;
                    self.footer_index = 4;
                    self.handle_footer_menu_key(KeyCode::Enter)
                }
                UiRegion::HelpButton => {
                    self.focus = Focus::FooterMenu;
                    self.footer_index = 5;
                    self.handle_footer_menu_key(KeyCode::Enter)
                }
                UiRegion::MouseToggle => {
                    self.focus = Focus::FooterMenu;
                    self.footer_index = 6;
                    self.handle_footer_menu_key(KeyCode::Enter)
                }
                UiRegion::QuitButton => {
                    self.focus = Focus::FooterMenu;
                    self.footer_index = 7;
                    self.handle_footer_menu_key(KeyCode::Enter)
                }
            },
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let code = if mouse.kind == MouseEventKind::ScrollUp {
                    KeyCode::Up
                } else {
                    KeyCode::Down
                };
                match region {
                    UiRegion::StepsList => {
                        self.focus = Focus::StepsPanel;
                        self.handle_steps_panel_key(code)
                    }
                    UiRegion::LiveStream => {
                        self.focus = Focus::LiveStream;
                        self.handle_live_stream_key(code)
                    }
                    UiRegion::StageHeader(stage) | UiRegion::AgentSlot { stage, .. } => {
                        if stage < self.config.stages.len() {
                            self.focus = Focus::StageCanvas;
                            self.stage_selected = stage;
                            let max_slot = self.unlocked_slots(stage);
                            self.slot_selected = self.slot_selected.min(max_slot);
                            self.handle_stage_canvas_key(code)
                        } else {
                            Vec::new()
                        }
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_core::config::{AgentBackend, RoleKind, ValidationMode};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    fn sample_roles() -> Vec<RoleConfig> {
        vec![
            RoleConfig {
                role_id: "orchestrator".to_string(),
                display_name: "Orchestrator".to_string(),
                kind: RoleKind::Orchestrator,
                rules_file: "roles/orchestrator.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "coder".to_string(),
                display_name: "Coder".to_string(),
                kind: RoleKind::Implementer,
                rules_file: "roles/coder.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "validator".to_string(),
                display_name: "Validator".to_string(),
                kind: RoleKind::Validator,
                rules_file: "roles/validator.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
        ]
    }

    fn sample_agents() -> Vec<AgentConfig> {
        vec![
            AgentConfig {
                agent_id: "orch_a".to_string(),
                display_name: "Orch A".to_string(),
                backend: AgentBackend::LocalModel {
                    inference_id: "inf".to_string(),
                    model: "m".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 4096,
                },
            },
            AgentConfig {
                agent_id: "coder_a".to_string(),
                display_name: "Coder A".to_string(),
                backend: AgentBackend::LocalModel {
                    inference_id: "inf".to_string(),
                    model: "m".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 4096,
                },
            },
            AgentConfig {
                agent_id: "coder_b".to_string(),
                display_name: "Coder B".to_string(),
                backend: AgentBackend::LocalModel {
                    inference_id: "inf".to_string(),
                    model: "m".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 4096,
                },
            },
        ]
    }

    fn make_app() -> App {
        App::new(
            PathBuf::from("."),
            ProjectConfig::default_template("demo"),
            sample_roles(),
            sample_agents(),
        )
    }

    #[test]
    fn ctrl_c_interrupts_only_when_running() {
        let mut app = make_app();
        assert_eq!(app.status, RunStatus::Idle);
        assert!(app.handle_key_event(ctrl('c')).is_empty());

        app.status = RunStatus::Running;
        assert_eq!(app.handle_key_event(ctrl('c')), vec![AppAction::Interrupt]);
    }

    #[test]
    fn other_modifier_chords_do_nothing() {
        let mut app = make_app();
        let before = app.clone();
        for evt in [
            ctrl('q'),
            ctrl('s'),
            KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT),
            KeyEvent::new(KeyCode::Tab, KeyModifiers::CONTROL),
        ] {
            let actions = app.handle_key_event(evt);
            assert!(actions.is_empty());
            assert_eq!(app, before);
        }
    }

    #[test]
    fn tab_and_backtab_cycle_focus() {
        let mut app = make_app();
        assert_eq!(app.focus, Focus::TopMenu);

        let expected_forward = [
            Focus::StepsPanel,
            Focus::StageCanvas,
            Focus::LiveStream,
            Focus::FooterMenu,
            Focus::TopMenu,
        ];
        for expected in expected_forward {
            assert!(app.handle_key_event(key(KeyCode::Tab)).is_empty());
            assert_eq!(app.focus, expected);
        }

        let expected_backward = [
            Focus::FooterMenu,
            Focus::LiveStream,
            Focus::StageCanvas,
            Focus::StepsPanel,
            Focus::TopMenu,
        ];
        for expected in expected_backward {
            assert!(app.handle_key_event(key(KeyCode::BackTab)).is_empty());
            assert_eq!(app.focus, expected);
        }
    }

    #[test]
    fn q_quits_when_idle_confirms_when_running() {
        let mut app = make_app();
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('q'))),
            vec![AppAction::Quit]
        );
        assert!(app.should_quit);
        assert_eq!(app.modal, Modal::None);

        let mut running_app = make_app();
        running_app.status = RunStatus::Running;
        assert!(
            running_app
                .handle_key_event(key(KeyCode::Char('q')))
                .is_empty()
        );
        assert!(!running_app.should_quit);
        assert_eq!(running_app.modal, Modal::QuitConfirm);

        assert!(
            running_app
                .handle_key_event(key(KeyCode::Char('n')))
                .is_empty()
        );
        assert_eq!(running_app.modal, Modal::None);
        assert!(!running_app.should_quit);
    }

    #[test]
    fn quit_confirm_enter_interrupts_and_quits() {
        let mut app = make_app();
        app.status = RunStatus::Running;
        app.handle_key_event(key(KeyCode::Char('q')));
        assert_eq!(app.modal, Modal::QuitConfirm);

        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(actions, vec![AppAction::Interrupt, AppAction::Quit]);
        assert!(app.should_quit);
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn question_mark_opens_help_esc_closes() {
        let mut app = make_app();
        assert!(app.handle_key_event(key(KeyCode::Char('?'))).is_empty());
        assert_eq!(app.modal, Modal::Help);

        assert!(app.handle_key_event(key(KeyCode::Esc)).is_empty());
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn m_toggles_mouse_capture() {
        let mut app = make_app();
        assert!(app.mouse_capture);

        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('m'))),
            vec![AppAction::SetMouseCapture(false)]
        );
        assert!(!app.mouse_capture);

        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('m'))),
            vec![AppAction::SetMouseCapture(true)]
        );
        assert!(app.mouse_capture);
    }

    #[test]
    fn text_entry_keeps_q_and_m_as_text() {
        let mut app = make_app();
        app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            app.modal,
            Modal::Ingest {
                input: String::new(),
                marker: app.config.step_marker.clone(),
                marker_focused: false,
            }
        );

        for c in ['q', 'm', '?'] {
            assert!(app.handle_key_event(key(KeyCode::Char(c))).is_empty());
        }
        assert!(!app.should_quit);
        assert!(app.mouse_capture);
        assert_eq!(
            app.modal,
            Modal::Ingest {
                input: "qm?".to_string(),
                marker: app.config.step_marker.clone(),
                marker_focused: false,
            }
        );

        assert!(app.handle_key_event(key(KeyCode::Backspace)).is_empty());
        assert_eq!(
            app.modal,
            Modal::Ingest {
                input: "qm".to_string(),
                marker: app.config.step_marker.clone(),
                marker_focused: false,
            }
        );
    }

    #[test]
    fn ingest_enter_emits_path() {
        let mut app = make_app();
        app.handle_key_event(key(KeyCode::Enter));
        for c in "PLAN.md".chars() {
            app.handle_key_event(key(KeyCode::Char(c)));
        }
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            actions,
            vec![AppAction::IngestPlan(PathBuf::from("PLAN.md"))]
        );
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn mode_toggle_emits_set_mode() {
        let mut app = make_app();
        app.handle_key_event(key(KeyCode::Right));
        assert_eq!(app.top_index, 1);

        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::SetMode(ExecutionMode::Loop)]
        );
        assert_eq!(app.config.execution_mode, ExecutionMode::Loop);

        assert_eq!(
            app.handle_key_event(key(KeyCode::Char(' '))),
            vec![AppAction::SetMode(ExecutionMode::Run)]
        );
        assert_eq!(app.config.execution_mode, ExecutionMode::Run);
    }

    #[test]
    fn cycles_plus_minus_and_dimmed_in_run() {
        let mut app = make_app();
        app.top_index = 2;
        assert_eq!(app.config.execution_mode, ExecutionMode::Run);
        assert!(app.handle_key_event(key(KeyCode::Char('+'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char('-'))).is_empty());
        assert_eq!(app.config.cycle_count, 0);

        app.config.execution_mode = ExecutionMode::Loop;
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('+'))),
            vec![AppAction::SetCycles(1)]
        );
        assert_eq!(app.config.cycle_count, 1);
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('+'))),
            vec![AppAction::SetCycles(2)]
        );
        assert_eq!(app.config.cycle_count, 2);
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('-'))),
            vec![AppAction::SetCycles(1)]
        );
        assert_eq!(app.config.cycle_count, 1);
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('-'))),
            vec![AppAction::SetCycles(0)]
        );
        assert_eq!(app.config.cycle_count, 0);
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('-'))),
            vec![AppAction::SetCycles(0)]
        );
        assert_eq!(app.config.cycle_count, 0);
    }

    #[test]
    fn stage_count_clamps_2_to_15() {
        let mut app = make_app();
        app.top_index = 4;
        assert_eq!(app.config.stages.len(), 3);

        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('-'))),
            vec![AppAction::SetStageCount(2)]
        );
        assert_eq!(app.config.stages.len(), 2);

        // At minimum (2), '-' produces no action.
        assert!(app.handle_key_event(key(KeyCode::Char('-'))).is_empty());
        assert_eq!(app.config.stages.len(), 2);

        app.top_index = 5;
        for expected in 3..=15 {
            assert_eq!(
                app.handle_key_event(key(KeyCode::Char('+'))),
                vec![AppAction::SetStageCount(expected)]
            );
            assert_eq!(app.config.stages.len(), expected);
        }

        // At maximum (15), '+' produces no action.
        assert!(app.handle_key_event(key(KeyCode::Char('+'))).is_empty());
        assert_eq!(app.config.stages.len(), 15);
    }

    #[test]
    fn role_selection_unlocks_first_slot() {
        let mut app = make_app();
        app.config.stages[1].role_id.clear();
        assert_eq!(app.unlocked_slots(1), 0);

        app.focus = Focus::StageCanvas;
        app.handle_key_event(key(KeyCode::Right));
        assert_eq!(app.stage_selected, 1);
        assert_eq!(app.slot_selected, 0);

        // Open role selector on stage 1 header and pick "coder" (index 1).
        app.handle_key_event(key(KeyCode::Enter));
        app.handle_key_event(key(KeyCode::Down));
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            actions,
            vec![AppAction::SetStageRole {
                stage: 1,
                role_id: "coder".to_string()
            }]
        );
        assert_eq!(app.unlocked_slots(1), 1);
    }

    #[test]
    fn orchestrator_has_one_slot() {
        let mut app = make_app();
        assert_eq!(app.unlocked_slots(0), 1);

        app.focus = Focus::StageCanvas;
        app.handle_key_event(key(KeyCode::Down));
        assert_eq!(app.slot_selected, 1);

        // Cannot move past slot 1 on orchestrator.
        app.handle_key_event(key(KeyCode::Down));
        assert_eq!(app.slot_selected, 1);

        // Assign an agent to stage 0 slot 0.
        app.handle_key_event(key(KeyCode::Enter));
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            actions,
            vec![AppAction::AssignAgent {
                stage: 0,
                agent_id: "orch_a".to_string()
            }]
        );
        assert_eq!(app.unlocked_slots(0), 1);
    }

    #[test]
    fn other_roles_unlock_up_to_15() {
        let mut app = make_app();
        assert_eq!(app.unlocked_slots(1), 1);

        for count in 1..=14 {
            app.config
                .assign_agent(1, format!("coder_{count}"))
                .unwrap();
            assert_eq!(app.unlocked_slots(1), count + 1);
        }

        app.config.assign_agent(1, "coder_15").unwrap();
        assert_eq!(app.unlocked_slots(1), 15);
    }

    #[test]
    fn delete_unassigns_agent() {
        let mut app = make_app();
        app.config.assign_agent(1, "coder_a").unwrap();
        app.config.assign_agent(1, "coder_b").unwrap();

        app.focus = Focus::StageCanvas;
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Down));
        assert_eq!(app.stage_selected, 1);
        assert_eq!(app.slot_selected, 1);

        let actions = app.handle_key_event(key(KeyCode::Delete));
        assert_eq!(
            actions,
            vec![AppAction::UnassignAgent {
                stage: 1,
                agent_id: "coder_a".to_string()
            }]
        );
        assert_eq!(app.config.stages[1].agent_ids, vec!["coder_b".to_string()]);

        // Also test removing via Selector "(remove)" option.
        app.handle_key_event(key(KeyCode::Enter));
        if let Modal::Selector(ref mut sel) = app.modal {
            sel.index = sel.options.len() - 1;
        }
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            actions,
            vec![AppAction::UnassignAgent {
                stage: 1,
                agent_id: "coder_b".to_string()
            }]
        );
        assert!(app.config.stages[1].agent_ids.is_empty());
    }

    #[test]
    fn invalid_edit_sets_status_message_no_action() {
        let mut app = make_app();
        app.focus = Focus::StageCanvas;
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Right));
        assert_eq!(app.stage_selected, 2);
        assert_eq!(app.slot_selected, 0);

        // Open role selector on stage 2 and select index 0 ("orchestrator").
        app.handle_key_event(key(KeyCode::Enter));
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert!(actions.is_empty());
        assert!(app.status_message.is_some());
        assert_eq!(app.config.stages[2].role_id, "validator");
    }

    #[test]
    fn live_stream_scroll_and_end_follows() {
        let mut app = make_app();
        for i in 0..25 {
            app.push_stream_event(StreamEvent::notice(format!("line {i}")));
        }
        app.focus = Focus::LiveStream;
        assert_eq!(app.stream_scroll, 0);

        app.handle_key_event(key(KeyCode::Up));
        assert_eq!(app.stream_scroll, 1);

        app.handle_key_event(key(KeyCode::PageUp));
        assert_eq!(app.stream_scroll, 11);

        app.handle_key_event(key(KeyCode::Down));
        assert_eq!(app.stream_scroll, 10);

        app.handle_key_event(key(KeyCode::PageDown));
        assert_eq!(app.stream_scroll, 0);

        app.handle_key_event(key(KeyCode::PageUp));
        assert!(app.stream_scroll > 0);
        app.handle_key_event(key(KeyCode::End));
        assert_eq!(app.stream_scroll, 0);
    }

    #[test]
    fn live_stream_scroll_clamps_to_wrapped_rows() {
        let mut app = make_app();
        let regions = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 120, 40),
            app.config.stages.len(),
            0,
            0,
        );
        let height = usize::from(regions.live_stream.height - 2);
        for i in 0..3 {
            app.push_stream_event(StreamEvent::notice(format!("event {i}")));
        }
        app.stream_scroll = 500;
        app.keep_selection_visible(&regions);
        assert_eq!(app.stream_scroll, 0);

        for i in 3..height + 10 {
            app.push_stream_event(StreamEvent::notice(format!("event {i}")));
        }
        app.stream_scroll = 500;
        app.keep_selection_visible(&regions);
        assert_eq!(app.stream_scroll, 10);

        app.handle_live_stream_key(KeyCode::Down);
        assert_eq!(app.stream_scroll, 9);
    }

    #[test]
    fn deferred_status_change_clears_awaiting() {
        let mut app = make_app();
        app.awaiting_operator = true;
        app.apply_engine_event(&EngineEvent::StepStatusChanged {
            step_number: 1,
            status: StepStatus::Deferred,
        });
        assert!(!app.awaiting_operator);
    }

    #[test]
    fn run_finished_deferred_sets_message() {
        let mut app = make_app();
        app.awaiting_operator = true;
        app.apply_engine_event(&EngineEvent::RunFinished(RunOutcome::Deferred {
            step_number: 2,
            reason: "park it".to_string(),
        }));
        assert_eq!(app.status, RunStatus::Idle);
        assert!(!app.awaiting_operator);
        assert_eq!(
            app.status_message.as_deref(),
            Some("Step 2 deferred: park it")
        );

        app.apply_engine_event(&EngineEvent::RunFinished(RunOutcome::DeferLimitReached {
            deferred: 3,
            limit: 2,
        }));
        assert_eq!(
            app.status_message.as_deref(),
            Some("Stopped: 3 steps deferred (limit 2).")
        );
    }

    #[test]
    fn d_key_opens_defer_modal_and_enter_defers() {
        let mut app = make_app();
        app.handle_key_event(key(KeyCode::Char('d')));
        assert_eq!(app.modal, Modal::None);

        app.awaiting_operator = true;
        assert!(app.handle_key_event(key(KeyCode::Char('d'))).is_empty());
        assert!(matches!(app.modal, Modal::DeferReason { .. }));
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert!(matches!(app.modal, Modal::DeferReason { .. }));
        for c in "park".chars() {
            app.handle_key_event(key(KeyCode::Char(c)));
        }
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Defer("park".to_string())]
        );
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn approve_visible_whenever_awaiting() {
        let mut app = make_app();
        app.awaiting_operator = true;
        assert!(app.approve_visible());

        app.focus = Focus::FooterMenu;
        app.footer_index = 1;
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Approve]
        );

        app.footer_index = 2;
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert_eq!(
            app.modal,
            Modal::RejectFeedback {
                input: String::new()
            }
        );
        for c in "needs fix".chars() {
            app.handle_key_event(key(KeyCode::Char(c)));
        }
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Reject("needs fix".to_string())]
        );

        app.awaiting_operator = false;
        assert!(!app.approve_visible());

        app.footer_index = 1;
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        app.footer_index = 2;
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn footer_defer_opens_reason_modal() {
        let mut app = make_app();
        app.awaiting_operator = true;
        app.focus = Focus::FooterMenu;
        app.footer_index = 3;
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert_eq!(
            app.modal,
            Modal::DeferReason {
                input: String::new(),
            }
        );

        app.modal = Modal::None;
        app.awaiting_operator = false;
        app.footer_index = 3;
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert_eq!(app.modal, Modal::None);

        let regions = layout_120x40(app.config.stages.len());
        let rect = find_region_rect(&regions, UiRegion::DeferButton);
        assert!(
            app.handle_mouse_event(left_click(rect.x, rect.y), &regions)
                .is_empty()
        );
        assert_eq!(app.modal, Modal::None);

        app.awaiting_operator = true;
        assert!(
            app.handle_mouse_event(left_click(rect.x, rect.y), &regions)
                .is_empty()
        );
        assert_eq!(
            app.modal,
            Modal::DeferReason {
                input: String::new(),
            }
        );
    }

    #[test]
    fn engine_events_update_status() {
        let mut app = make_app();
        app.step_statuses = vec![StepStatus::Pending, StepStatus::Pending];

        app.apply_engine_event(&EngineEvent::PhaseChanged(EnginePhase::OrchestratorTurn));
        assert_eq!(app.status, RunStatus::Running);
        assert!(!app.awaiting_operator);

        app.apply_engine_event(&EngineEvent::StepStatusChanged {
            step_number: 1,
            status: StepStatus::InProgress,
        });
        assert_eq!(app.step_statuses[0], StepStatus::InProgress);

        app.apply_engine_event(&EngineEvent::AwaitingOperator {
            step_number: 1,
            reason: "gate review".to_string(),
        });
        assert_eq!(app.status, RunStatus::AwaitingOperator);
        assert!(app.awaiting_operator);
        assert_eq!(app.step_statuses[0], StepStatus::AwaitingOperator);

        app.apply_engine_event(&EngineEvent::RoundStarted {
            step_number: 1,
            round: 2,
        });
        assert_eq!(app.status, RunStatus::Running);
        assert!(!app.awaiting_operator);

        app.apply_engine_event(&EngineEvent::RunFinished(RunOutcome::Completed {
            steps_passed: 1,
        }));
        assert_eq!(app.status, RunStatus::Passed);
        assert!(!app.awaiting_operator);

        app.apply_engine_event(&EngineEvent::RunFinished(RunOutcome::Interrupted));
        assert_eq!(app.status, RunStatus::Idle);

        app.apply_engine_event(&EngineEvent::PhaseChanged(EnginePhase::Idle));
        assert_eq!(app.status, RunStatus::Idle);
        app.apply_engine_event(&EngineEvent::PhaseChanged(EnginePhase::AwaitingOperator));
        assert_eq!(app.status, RunStatus::AwaitingOperator);
        assert!(app.awaiting_operator);
        app.apply_engine_event(&EngineEvent::PhaseChanged(EnginePhase::Done));
        assert_eq!(app.status, RunStatus::Passed);
        app.apply_engine_event(&EngineEvent::StepStatusChanged {
            step_number: 2,
            status: StepStatus::Failed,
        });
        assert_eq!(app.status, RunStatus::Error);
        app.apply_engine_event(&EngineEvent::RunFinished(RunOutcome::AwaitingOperator {
            step_number: 2,
            reason: "retry check".to_string(),
        }));
        assert_eq!(app.status, RunStatus::AwaitingOperator);
    }

    #[test]
    fn steps_panel_footer_menu_and_stream_cap_edges() {
        let mut app = make_app();
        app.step_statuses = vec![
            StepStatus::Pending,
            StepStatus::Pending,
            StepStatus::Pending,
        ];
        app.focus = Focus::StepsPanel;
        app.handle_key_event(key(KeyCode::Down));
        assert_eq!(app.step_selected, 1);
        app.handle_key_event(key(KeyCode::Down));
        assert_eq!(app.step_selected, 2);
        app.handle_key_event(key(KeyCode::Down));
        assert_eq!(app.step_selected, 2);
        app.handle_key_event(key(KeyCode::Up));
        assert_eq!(app.step_selected, 1);

        // Stream cap at 2,000 events.
        for i in 0..2_005 {
            app.push_stream_event(StreamEvent::notice(format!("msg {i}")));
        }
        assert_eq!(app.stream.len(), 2_000);
        assert_eq!(app.stream.front().unwrap().text, "msg 5");
        assert_eq!(app.stream.back().unwrap().text, "msg 2004");

        // FooterMenu navigation & actions.
        app.focus = Focus::FooterMenu;
        assert_eq!(app.footer_index, 0);
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Run]
        );
        app.status = RunStatus::Running;
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Interrupt]
        );
        app.status = RunStatus::Idle;

        app.footer_index = 4;
        app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(app.modal, Modal::Settings);
        app.handle_key_event(key(KeyCode::Char('q')));
        assert_eq!(app.modal, Modal::None);

        app.footer_index = 5;
        app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(app.modal, Modal::Help);
        app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(app.modal, Modal::None);

        app.footer_index = 6;
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::SetMouseCapture(false)]
        );
        app.handle_key_event(key(KeyCode::Right));
        assert_eq!(app.footer_index, 7);
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Quit]
        );
    }

    fn left_click(col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn wheel_up(col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn wheel_down(col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn layout_120x40(stage_count: usize) -> UiLayoutRegions {
        UiLayoutRegions::compute(ratatui::layout::Rect::new(0, 0, 120, 40), stage_count, 0, 0)
    }

    fn find_region_rect(regions: &UiLayoutRegions, target: UiRegion) -> ratatui::layout::Rect {
        regions
            .top_items
            .iter()
            .chain(regions.footer_items.iter())
            .find_map(|&(region, rect)| (region == target).then_some(rect))
            .unwrap()
    }

    #[test]
    fn click_run_emits_run() {
        let mut app = make_app();
        let regions = layout_120x40(app.config.stages.len());
        let rect = find_region_rect(&regions, UiRegion::RunStopButton);
        let actions = app.handle_mouse_event(left_click(rect.x, rect.y), &regions);
        assert_eq!(actions, vec![AppAction::Run]);
        assert_eq!(app.focus, Focus::FooterMenu);
        assert_eq!(app.footer_index, 0);
    }

    #[test]
    fn click_ingest_opens_modal() {
        let mut app = make_app();
        let regions = layout_120x40(app.config.stages.len());
        let rect = find_region_rect(&regions, UiRegion::IngestButton);
        let actions = app.handle_mouse_event(left_click(rect.x, rect.y), &regions);
        assert!(actions.is_empty());
        assert_eq!(app.focus, Focus::TopMenu);
        assert_eq!(app.top_index, 0);
        assert_eq!(
            app.modal,
            Modal::Ingest {
                input: String::new(),
                marker: app.config.step_marker.clone(),
                marker_focused: false,
            }
        );
    }

    #[test]
    fn click_stage_header_opens_role_selector() {
        let mut app = make_app();
        let regions = layout_120x40(app.config.stages.len());
        let col = &regions.stage_columns[1];
        let actions = app.handle_mouse_event(left_click(col.header.x, col.header.y), &regions);
        assert!(actions.is_empty());
        assert_eq!(app.focus, Focus::StageCanvas);
        assert_eq!(app.stage_selected, 1);
        assert_eq!(app.slot_selected, 0);
        assert!(matches!(
            app.modal,
            Modal::Selector(Selector {
                stage: 1,
                slot: 0,
                kind: SelectorKind::Role,
                ..
            })
        ));
    }

    #[test]
    fn click_locked_slot_does_nothing() {
        let mut app = make_app();
        let regions = layout_120x40(app.config.stages.len());
        // Stage 1 has 0 assigned agents -> unlocked_slots(1) == 1 (only slot 0 is unlocked, slot 1 is locked).
        assert_eq!(app.unlocked_slots(1), 1);
        let (_, locked_rect) = regions.stage_columns[1]
            .slots
            .iter()
            .find(|&&(idx, _)| idx == 1)
            .copied()
            .unwrap();
        let actions = app.handle_mouse_event(left_click(locked_rect.x, locked_rect.y), &regions);
        assert!(actions.is_empty());
        assert_eq!(app.modal, Modal::None);

        // Clicking unlocked slot 0 opens Agent selector.
        let (_, unlocked_rect) = regions.stage_columns[1]
            .slots
            .iter()
            .find(|&&(idx, _)| idx == 0)
            .copied()
            .unwrap();
        let actions =
            app.handle_mouse_event(left_click(unlocked_rect.x, unlocked_rect.y), &regions);
        assert!(actions.is_empty());
        assert_eq!(app.slot_selected, 1);
        assert!(matches!(
            app.modal,
            Modal::Selector(Selector {
                stage: 1,
                slot: 0,
                kind: SelectorKind::Agent,
                ..
            })
        ));
    }

    #[test]
    fn wheel_scrolls_live_stream() {
        let mut app = make_app();
        for i in 0..20 {
            app.push_stream_event(StreamEvent::notice(format!("line {i}")));
        }
        let regions = layout_120x40(app.config.stages.len());
        let col = regions.live_stream.x + 1;
        let row = regions.live_stream.y + 1;

        assert!(
            app.handle_mouse_event(wheel_up(col, row), &regions)
                .is_empty()
        );
        assert_eq!(app.focus, Focus::LiveStream);
        assert_eq!(app.stream_scroll, 1);

        assert!(
            app.handle_mouse_event(wheel_up(col, row), &regions)
                .is_empty()
        );
        assert_eq!(app.stream_scroll, 2);

        assert!(
            app.handle_mouse_event(wheel_down(col, row), &regions)
                .is_empty()
        );
        assert_eq!(app.stream_scroll, 1);

        // Also verify wheel over StepsList and StageCanvas column.
        app.step_statuses = vec![StepStatus::Pending, StepStatus::Pending];
        let step_col = regions.steps_panel.x + 1;
        let step_row = regions.steps_panel.y + 1;
        app.handle_mouse_event(wheel_down(step_col, step_row), &regions);
        assert_eq!(app.focus, Focus::StepsPanel);
        assert_eq!(app.step_selected, 1);
        app.handle_mouse_event(wheel_up(step_col, step_row), &regions);
        assert_eq!(app.step_selected, 0);

        let stage_col = regions.stage_columns[1].header.x;
        let stage_row = regions.stage_columns[1].header.y;
        app.handle_mouse_event(wheel_down(stage_col, stage_row), &regions);
        assert_eq!(app.focus, Focus::StageCanvas);
        assert_eq!(app.stage_selected, 1);
        assert_eq!(app.slot_selected, 1);
        app.handle_mouse_event(wheel_up(stage_col, stage_row), &regions);
        assert_eq!(app.slot_selected, 0);
    }

    #[test]
    fn mouse_ignored_when_capture_off() {
        let mut app = make_app();
        app.mouse_capture = false;
        let before = app.clone();
        let regions = layout_120x40(app.config.stages.len());
        let rect = find_region_rect(&regions, UiRegion::RunStopButton);
        let actions = app.handle_mouse_event(left_click(rect.x, rect.y), &regions);
        assert!(actions.is_empty());
        assert_eq!(app, before);
    }

    #[test]
    fn click_hidden_approve_does_nothing() {
        let mut app = make_app();
        let before = app.clone();
        let regions = layout_120x40(app.config.stages.len());
        let approve_rect = find_region_rect(&regions, UiRegion::ApproveButton);
        let reject_rect = find_region_rect(&regions, UiRegion::RejectButton);

        assert!(!app.approve_visible());
        assert!(
            app.handle_mouse_event(left_click(approve_rect.x, approve_rect.y), &regions)
                .is_empty()
        );
        assert!(
            app.handle_mouse_event(left_click(reject_rect.x, reject_rect.y), &regions)
                .is_empty()
        );
        assert_eq!(app, before);

        // When approve_visible() is true, clicking Approve emits Approve and clicking Reject opens modal.
        app.awaiting_operator = true;
        assert!(app.approve_visible());
        assert_eq!(
            app.handle_mouse_event(left_click(approve_rect.x, approve_rect.y), &regions),
            vec![AppAction::Approve]
        );
        assert!(
            app.handle_mouse_event(left_click(reject_rect.x, reject_rect.y), &regions)
                .is_empty()
        );
        assert!(matches!(app.modal, Modal::RejectFeedback { .. }));
    }

    #[test]
    fn click_stage_plus_minus_changes_count() {
        let mut app = make_app();
        assert_eq!(app.config.stages.len(), 3);
        let regions = layout_120x40(app.config.stages.len());
        let plus_rect = find_region_rect(&regions, UiRegion::StagesPlus);
        let minus_rect = find_region_rect(&regions, UiRegion::StagesMinus);

        let actions = app.handle_mouse_event(left_click(plus_rect.x, plus_rect.y), &regions);
        assert_eq!(actions, vec![AppAction::SetStageCount(4)]);
        assert_eq!(app.config.stages.len(), 4);

        let actions = app.handle_mouse_event(left_click(minus_rect.x, minus_rect.y), &regions);
        assert_eq!(actions, vec![AppAction::SetStageCount(3)]);
        assert_eq!(app.config.stages.len(), 3);
    }

    #[test]
    fn keep_selection_visible_scrolls_slots_and_stages() {
        let mut app = make_app();
        for i in 0..8 {
            app.config.assign_agent(1, format!("coder_{i}")).unwrap();
        }
        app.stage_selected = 1;
        app.slot_selected = 8;

        let r_small = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        app.keep_selection_visible(&r_small);
        let r_small_after = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        assert!(
            r_small_after.stage_columns[1]
                .slots
                .iter()
                .any(|&(idx, _)| idx == 7),
            "slot index 7 should be visible after keep_selection_visible"
        );

        // At 80x24 with 10 stages, scrolling right adjusts stage_scroll, and left scrolls back.
        app.config.set_stage_count(10).unwrap();
        app.stage_scroll = 0;
        app.stage_selected = 5;
        let r_narrow = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        app.keep_selection_visible(&r_narrow);
        assert!(app.stage_scroll > 0);
        app.stage_selected = 0;
        app.keep_selection_visible(&r_narrow);
        assert_eq!(app.stage_scroll, 0);

        // At 200x60 with 10 stages and stage_selected = 5 from stage_scroll = 0, stage_scroll stays 0 (all fit).
        app.stage_scroll = 0;
        app.stage_selected = 5;
        let r_wide = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 200, 60),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        app.keep_selection_visible(&r_wide);
        assert_eq!(app.stage_scroll, 0);
    }

    #[test]
    fn keep_selection_visible_resets_slot_scroll_on_header() {
        let mut app = make_app();
        for i in 0..8 {
            app.config.assign_agent(1, format!("coder_{i}")).unwrap();
        }
        app.stage_selected = 1;
        app.slot_scroll = 5;
        app.slot_selected = 0;
        let regions = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        app.keep_selection_visible(&regions);
        assert_eq!(app.slot_scroll, 0);
    }

    #[test]
    fn stage_canvas_up_to_header_resets_slot_scroll() {
        let mut app = make_app();
        for i in 0..4 {
            app.config.assign_agent(1, format!("coder_{i}")).unwrap();
        }
        app.stage_selected = 1;
        app.slot_selected = 1;
        app.slot_scroll = 3;
        let actions = app.handle_stage_canvas_key(KeyCode::Up);
        assert!(actions.is_empty());
        assert_eq!(app.slot_selected, 0);
        assert_eq!(app.slot_scroll, 0);
    }

    #[test]
    fn keep_selection_visible_scrolls_steps() {
        let mut app = make_app();
        app.step_statuses = vec![StepStatus::Pending; 20];
        let regions = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        let rows = usize::from(regions.steps_panel.height.saturating_sub(2));
        assert!(rows > 0 && rows < 20);

        app.step_selected = 18;
        app.keep_selection_visible(&regions);
        assert_eq!(app.step_scroll + rows - 1, 18);

        app.step_selected = 0;
        app.keep_selection_visible(&regions);
        assert_eq!(app.step_scroll, 0);
    }

    #[test]
    fn steps_click_respects_scroll() {
        let mut app = make_app();
        app.step_statuses = vec![StepStatus::Pending; 20];
        app.step_scroll = 12;
        let regions = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        let first_inner_col = regions.steps_panel.x + 1;
        let first_inner_row = regions.steps_panel.y + 1;
        let actions =
            app.handle_mouse_event(left_click(first_inner_col, first_inner_row), &regions);
        assert!(actions.is_empty());
        assert_eq!(app.focus, Focus::StepsPanel);
        assert_eq!(app.step_selected, 12);
    }

    #[test]
    fn cycles_entry_sets_cycles() {
        let mut app = make_app();
        app.config.execution_mode = ExecutionMode::Loop;
        app.top_index = 2;
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert_eq!(
            app.modal,
            Modal::CyclesEntry {
                input: "0".to_string()
            }
        );

        assert!(app.handle_key_event(key(KeyCode::Backspace)).is_empty());
        assert_eq!(
            app.modal,
            Modal::CyclesEntry {
                input: String::new()
            }
        );

        for c in ['1', '2'] {
            assert!(app.handle_key_event(key(KeyCode::Char(c))).is_empty());
        }
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(actions, vec![AppAction::SetCycles(12)]);
        assert_eq!(app.config.cycle_count, 12);
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn cycles_entry_ignored_in_run_mode() {
        let mut app = make_app();
        assert_eq!(app.config.execution_mode, ExecutionMode::Run);
        app.top_index = 2;
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn ingest_modal_edits_marker() {
        let mut app = make_app();
        app.handle_key_event(key(KeyCode::Enter));
        for c in "plan.md".chars() {
            app.handle_key_event(key(KeyCode::Char(c)));
        }
        app.handle_key_event(key(KeyCode::Tab));
        for _ in 0..app.config.step_marker.len() {
            app.handle_key_event(key(KeyCode::Backspace));
        }
        for c in "### STEP ".chars() {
            app.handle_key_event(key(KeyCode::Char(c)));
        }
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            actions,
            vec![AppAction::IngestPlan(PathBuf::from("plan.md"))]
        );
        assert_eq!(app.config.step_marker, "### STEP ");
        assert_eq!(app.modal, Modal::None);
    }

    #[test]
    fn ingest_empty_marker_rejected() {
        let mut app = make_app();
        app.handle_key_event(key(KeyCode::Enter));
        for c in "plan.md".chars() {
            app.handle_key_event(key(KeyCode::Char(c)));
        }
        app.handle_key_event(key(KeyCode::Tab));
        for _ in 0..app.config.step_marker.len() {
            app.handle_key_event(key(KeyCode::Backspace));
        }
        for c in "   ".chars() {
            app.handle_key_event(key(KeyCode::Char(c)));
        }
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert!(actions.is_empty());
        assert!(matches!(app.modal, Modal::Ingest { .. }));
        assert_eq!(
            app.status_message.as_deref(),
            Some("step marker must not be empty")
        );
    }

    #[test]
    fn run_passed_counts_passed_events() {
        let mut app = make_app();
        assert_eq!(app.run_passed, 0);
        app.apply_engine_event(&EngineEvent::StepStatusChanged {
            step_number: 1,
            status: StepStatus::Passed,
        });
        app.apply_engine_event(&EngineEvent::StepStatusChanged {
            step_number: 2,
            status: StepStatus::Passed,
        });
        assert_eq!(app.run_passed, 2);
    }

    #[test]
    fn warnings_refreshed_after_edit() {
        let mut config = ProjectConfig::default_template("demo");
        config.stages.pop();
        assert!(config.gate_tools.is_empty());
        let mut app = App::new(PathBuf::from("."), config, sample_roles(), sample_agents());
        assert_eq!(
            app.config.effective_validation_mode(&app.roles),
            ValidationMode::GateAndOperator
        );
        assert_eq!(app.warnings.len(), 1);

        // Set stage 1 role to validator via the Selector edit path, making effective validation_mode Agents.
        app.focus = Focus::StageCanvas;
        app.stage_selected = 1;
        app.slot_selected = 0;
        app.handle_key_event(key(KeyCode::Enter));
        app.handle_key_event(key(KeyCode::Down));
        app.handle_key_event(key(KeyCode::Down));
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            actions,
            vec![AppAction::SetStageRole {
                stage: 1,
                role_id: "validator".to_string()
            }]
        );
        assert_eq!(
            app.config.effective_validation_mode(&app.roles),
            ValidationMode::Agents
        );
        assert_eq!(app.warnings.len(), 0);
    }

    #[test]
    fn settings_scroll_keys() {
        let mut app = make_app();
        app.focus = Focus::FooterMenu;
        app.footer_index = 4;
        app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(app.modal, Modal::Settings);
        assert_eq!(app.settings_scroll, 0);

        for _ in 0..3 {
            app.handle_key_event(key(KeyCode::Down));
        }
        assert_eq!(app.settings_scroll, 3);

        app.handle_key_event(key(KeyCode::Up));
        assert_eq!(app.settings_scroll, 2);

        app.handle_key_event(key(KeyCode::Esc));
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.settings_scroll, 0);
    }

    #[test]
    fn selector_replaces_occupied_slot() {
        let mut app = make_app();
        app.config.assign_agent(0, "orch_a").unwrap();
        assert_eq!(app.config.stages[0].agent_ids, vec!["orch_a".to_string()]);

        app.focus = Focus::StageCanvas;
        app.stage_selected = 0;
        app.slot_selected = 1;
        app.handle_key_event(key(KeyCode::Enter));
        app.handle_key_event(key(KeyCode::Down));
        let actions = app.handle_key_event(key(KeyCode::Enter));

        assert_eq!(app.config.stages[0].agent_ids, vec!["coder_a".to_string()]);
        assert_eq!(
            actions,
            vec![AppAction::AssignAgent {
                stage: 0,
                agent_id: "coder_a".to_string(),
            }]
        );
    }

    #[test]
    fn footer_nav_skips_hidden_buttons() {
        let mut app = make_app();
        app.awaiting_operator = false;
        app.focus = Focus::FooterMenu;
        app.footer_index = 0;

        app.handle_key_event(key(KeyCode::Right));
        assert_eq!(app.footer_index, 4);

        app.handle_key_event(key(KeyCode::Left));
        assert_eq!(app.footer_index, 0);

        app.footer_index = 2;
        app.handle_key_event(key(KeyCode::Right));
        assert_eq!(app.footer_index, 4);

        app.awaiting_operator = true;
        app.footer_index = 0;
        app.handle_key_event(key(KeyCode::Right));
        assert_eq!(app.footer_index, 1);
    }

    #[test]
    fn f5_sends_refresh() {
        let mut app = make_app();
        assert_eq!(
            app.handle_key_event(key(KeyCode::F(5))),
            vec![AppAction::Refresh]
        );
        app.modal = Modal::Help;
        assert!(app.handle_key_event(key(KeyCode::F(5))).is_empty());
    }

    #[test]
    fn direct_keys_match_their_controls() {
        let mut app = make_app();

        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('r'))),
            vec![AppAction::Run]
        );
        app.status = RunStatus::Running;
        assert!(app.handle_key_event(key(KeyCode::Char('r'))).is_empty());
        app.status = RunStatus::Idle;

        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char('x'))).is_empty());
        assert_eq!(app.modal, Modal::None);

        app.awaiting_operator = true;
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('a'))),
            vec![AppAction::Approve]
        );
        assert!(app.handle_key_event(key(KeyCode::Char('x'))).is_empty());
        assert_eq!(
            app.modal,
            Modal::RejectFeedback {
                input: String::new()
            }
        );
        app.modal = Modal::None;
        app.awaiting_operator = false;

        assert!(app.handle_key_event(key(KeyCode::Char('s'))).is_empty());
        assert_eq!(app.modal, Modal::Settings);
        app.modal = Modal::None;

        assert!(app.handle_key_event(key(KeyCode::Char('i'))).is_empty());
        assert!(matches!(app.modal, Modal::Ingest { .. }));
        app.modal = Modal::None;

        let mode = app.config.execution_mode;
        let actions = app.handle_key_event(key(KeyCode::Char('l')));
        assert!(matches!(actions.as_slice(), [AppAction::SetMode(_)]));
        assert_ne!(app.config.execution_mode, mode);
        app.handle_key_event(key(KeyCode::Char('l')));
        assert_eq!(app.config.execution_mode, mode);

        let expected_inc = app.clone().activate_top_item(5);
        assert_eq!(app.handle_key_event(key(KeyCode::Char(']'))), expected_inc);

        let expected_dec = app.clone().activate_top_item(4);
        assert_eq!(app.handle_key_event(key(KeyCode::Char('['))), expected_dec);
    }

    #[test]
    fn digit_keys_move_focus() {
        let mut app = make_app();

        assert!(app.handle_key_event(key(KeyCode::Char('4'))).is_empty());
        assert_eq!(app.focus, Focus::LiveStream);

        assert!(app.handle_key_event(key(KeyCode::Char('2'))).is_empty());
        assert_eq!(app.focus, Focus::StepsPanel);

        assert!(app.handle_key_event(key(KeyCode::Char('5'))).is_empty());
        assert_eq!(app.focus, Focus::FooterMenu);

        assert!(app.handle_key_event(key(KeyCode::Char('3'))).is_empty());
        assert_eq!(app.focus, Focus::StageCanvas);

        assert!(app.handle_key_event(key(KeyCode::Char('1'))).is_empty());
        assert_eq!(app.focus, Focus::TopMenu);
    }

    #[test]
    fn direct_keys_ignored_in_text_modals() {
        let mut app = make_app();
        app.modal = Modal::RejectFeedback {
            input: String::new(),
        };
        assert!(app.handle_key_event(key(KeyCode::Char('r'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char('s'))).is_empty());
        assert_eq!(
            app.modal,
            Modal::RejectFeedback {
                input: "ras".to_string()
            }
        );
    }

    #[test]
    fn help_scrolls_and_resets() {
        let mut app = make_app();
        assert!(app.handle_key_event(key(KeyCode::Char('?'))).is_empty());
        assert_eq!(app.modal, Modal::Help);

        for _ in 0..3 {
            assert!(app.handle_key_event(key(KeyCode::Down)).is_empty());
        }
        assert_eq!(app.help_scroll, 3);

        assert!(app.handle_key_event(key(KeyCode::Up)).is_empty());
        assert_eq!(app.help_scroll, 2);

        assert!(app.handle_key_event(key(KeyCode::Esc)).is_empty());
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.help_scroll, 0);
    }

    #[test]
    fn help_scroll_clamps_to_text() {
        let mut app = make_app();
        let area = ratatui::layout::Rect::new(0, 0, 80, 24);
        assert!(app.handle_key_event(key(KeyCode::Char('?'))).is_empty());
        for _ in 0..100 {
            app.handle_key_event(key(KeyCode::Down));
        }
        assert_eq!(app.help_scroll, 100);
        app.clamp_modal_scroll(area);
        let max = crate::widgets::modal_scroll_max(&app, area);
        assert!(max > 0);
        assert_eq!(app.help_scroll, max);
        app.handle_key_event(key(KeyCode::Up));
        assert_eq!(app.help_scroll, max - 1);

        app.modal = Modal::Settings;
        app.settings_scroll = 500;
        app.clamp_modal_scroll(area);
        assert_eq!(
            app.settings_scroll,
            crate::widgets::modal_scroll_max(&app, area)
        );
    }

    #[test]
    fn run_passed_does_not_double_count_and_uses_completed_outcome() {
        let mut app = make_app();
        app.step_statuses = vec![StepStatus::Pending, StepStatus::Pending];
        app.apply_engine_event(&EngineEvent::StepStatusChanged {
            step_number: 1,
            status: StepStatus::Passed,
        });
        app.apply_engine_event(&EngineEvent::StepStatusChanged {
            step_number: 1,
            status: StepStatus::Passed,
        });
        assert_eq!(app.run_passed, 1);

        app.apply_engine_event(&EngineEvent::RunFinished(RunOutcome::Completed {
            steps_passed: 3,
        }));
        assert_eq!(app.status, RunStatus::Passed);
        assert_eq!(app.run_passed, 3);
    }

    #[test]
    fn edits_blocked_while_running() {
        let mut app = make_app();
        let initial_config = app.config.clone();
        app.status = RunStatus::Running;
        let expected_msg = Some("cannot edit configuration while a run is in progress".to_string());

        for ch in ['i', 'l', 'c', '[', ']'] {
            app.status_message = None;
            let actions = app.handle_key_event(key(KeyCode::Char(ch)));
            assert!(actions.is_empty(), "key '{ch}' should return no actions");
            assert_eq!(app.config, initial_config, "key '{ch}' mutated config");
            assert_eq!(app.modal, Modal::None, "key '{ch}' opened a modal");
            assert_eq!(
                app.status_message, expected_msg,
                "key '{ch}' should set blocked status message"
            );
        }

        app.focus = Focus::StageCanvas;
        app.stage_selected = 0;
        app.slot_selected = 1;

        app.status_message = None;
        let enter_actions = app.handle_key_event(key(KeyCode::Enter));
        assert!(enter_actions.is_empty());
        assert_eq!(app.config, initial_config);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.status_message, expected_msg);

        app.status_message = None;
        let delete_actions = app.handle_key_event(key(KeyCode::Delete));
        assert!(delete_actions.is_empty());
        assert_eq!(app.config, initial_config);
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.status_message, expected_msg);
    }

    #[test]
    fn keep_selection_visible_clamps_scroll_when_viewport_grows() {
        let mut app = make_app();
        app.step_statuses = vec![StepStatus::Pending; 12];
        app.config.set_stage_count(6).unwrap();
        app.config.set_stage_role(5, "coder").unwrap();
        for i in 0..8 {
            app.config.assign_agent(5, format!("coder_{i}")).unwrap();
        }
        app.step_selected = 11;
        app.stage_selected = 5;
        app.slot_selected = 8;

        let small = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        app.keep_selection_visible(&small);
        assert!(app.step_scroll > 0);
        assert!(app.stage_scroll > 0);
        assert!(app.slot_scroll > 0);

        let large = UiLayoutRegions::compute(
            ratatui::layout::Rect::new(0, 0, 160, 50),
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        app.keep_selection_visible(&large);

        let large_step_rows = usize::from(large.steps_panel.height.saturating_sub(2));
        let canvas_inner = crate::layout::inner_rect(large.stage_canvas);
        let large_visible_stages =
            usize::from((canvas_inner.width / crate::layout::MIN_STAGE_COL_WIDTH).max(1));
        let large_visible_slots = usize::from(
            canvas_inner
                .height
                .saturating_sub(canvas_inner.height.min(3)),
        );
        assert_eq!(
            app.step_scroll,
            app.step_statuses.len().saturating_sub(large_step_rows)
        );
        assert_eq!(
            app.stage_scroll,
            app.config.stages.len().saturating_sub(large_visible_stages)
        );
        assert_eq!(
            app.slot_scroll,
            app.unlocked_slots(app.stage_selected)
                .saturating_sub(large_visible_slots)
        );
        assert_eq!(app.step_scroll, 0);
        assert_eq!(app.stage_scroll, 0);
        assert_eq!(app.slot_scroll, 0);
    }

    #[test]
    fn selector_space_confirms_and_empty_placeholders_render() {
        let mut app = make_app();
        app.modal = Modal::Selector(Selector {
            stage: 1,
            slot: 0,
            kind: SelectorKind::Agent,
            options: vec!["qwen".into(), "claude".into()],
            index: 1,
        });
        let actions = app.handle_key_event(key(KeyCode::Char(' ')));
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.config.stages[1].agent_ids, vec!["claude".to_string()]);
        assert_eq!(
            actions,
            vec![AppAction::AssignAgent {
                stage: 1,
                agent_id: "claude".into(),
            }]
        );
    }

    #[test]
    fn settings_theme_picker_opens_selects_and_blocks_while_running() {
        let mut app = make_app();
        app.available_themes = vec!["default".into(), "solar".into()];
        app.modal = Modal::Settings;

        // (a) While RunStatus::Running, pressing 't' sets EDIT_BLOCKED_WHILE_RUNNING and does not open Selector.
        app.status = RunStatus::Running;
        let actions = app.handle_key_event(key(KeyCode::Char('t')));
        assert!(actions.is_empty());
        assert_eq!(app.modal, Modal::Settings);
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );

        // (b) While RunStatus::Idle, pressing 't' opens Modal::Selector(Theme) at index 0;
        // Down + Enter selects "solar".
        app.status = RunStatus::Idle;
        app.status_message = None;
        app.settings_scroll = 3;
        let actions = app.handle_key_event(key(KeyCode::Char('t')));
        assert!(actions.is_empty());
        assert_eq!(app.settings_scroll, 0);
        assert_eq!(
            app.modal,
            Modal::Selector(Selector {
                stage: 0,
                slot: 0,
                kind: SelectorKind::Theme,
                options: vec!["default".into(), "solar".into()],
                index: 0,
            })
        );

        assert!(app.handle_key_event(key(KeyCode::Down)).is_empty());
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.config.theme.as_deref(), Some("solar"));
        assert_eq!(actions, vec![AppAction::SetTheme("solar".into())]);

        // Selecting "default" clears app.config.theme to None.
        app.modal = Modal::Settings;
        assert!(app.handle_key_event(key(KeyCode::Char('t'))).is_empty());
        assert_eq!(
            app.modal,
            Modal::Selector(Selector {
                stage: 0,
                slot: 0,
                kind: SelectorKind::Theme,
                options: vec!["default".into(), "solar".into()],
                index: 1,
            })
        );
        assert!(app.handle_key_event(key(KeyCode::Up)).is_empty());
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(app.modal, Modal::None);
        assert_eq!(app.config.theme, None);
        assert_eq!(actions, vec![AppAction::SetTheme("default".into())]);
    }

    fn type_text(app: &mut App, text: &str) {
        for ch in text.chars() {
            let actions = app.handle_key_event(key(KeyCode::Char(ch)));
            assert!(
                actions.is_empty(),
                "typing '{ch}' should not emit actions: {actions:?}"
            );
        }
    }

    #[test]
    fn catalog_role_and_inference_flows_add_edit_remove_and_guard_global() {
        let mut app = make_app();
        app.modal = Modal::Settings;

        // Open Catalog on Roles via 'r'.
        assert!(app.handle_key_event(key(KeyCode::Char('r'))).is_empty());
        assert_eq!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::Roles,
                selected: 0,
                scroll: 0,
            })
        );

        // Open Add Role form via 'a'.
        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        assert!(matches!(app.modal, Modal::CatalogForm(_)));

        // Fill Role ID = "reviewer"
        type_text(&mut app, "reviewer");
        app.handle_key_event(key(KeyCode::Tab));
        // Fill Display name = "Code Reviewer" (with space!)
        type_text(&mut app, "Code Reviewer");
        app.handle_key_event(key(KeyCode::Tab));
        // Cycle RoleKind from default Implementer -> Validator
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Tab));
        // Allowed MCP tools
        type_text(&mut app, "fs:read_file, git:diff");
        app.handle_key_event(key(KeyCode::Tab));
        // Skills
        type_text(&mut app, "rust");
        app.handle_key_event(key(KeyCode::Tab));
        // Rules markdown
        type_text(&mut app, "Review changes carefully.");

        let actions = app.handle_key_event(key(KeyCode::Enter));
        let expected_role = RoleConfig {
            role_id: "reviewer".into(),
            display_name: "Code Reviewer".into(),
            kind: RoleKind::Validator,
            rules_file: "reviewer.md".into(),
            allowed_mcp_tools: vec!["fs:read_file".into(), "git:diff".into()],
            skills: vec!["rust".into()],
        };
        assert_eq!(
            actions,
            vec![AppAction::SaveRole {
                role: expected_role.clone(),
                rules_markdown: "Review changes carefully.".into(),
            }]
        );
        assert!(app.roles.contains(&expected_role));
        assert_eq!(
            app.role_rules.get("reviewer").map(String::as_str),
            Some("Review changes carefully.")
        );
        assert!(matches!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::Roles,
                ..
            })
        ));

        // Put multiline rules_markdown into app.role_rules, then edit display_name
        // and verify multiline rules_markdown is preserved.
        app.role_rules
            .insert("reviewer".into(), "Line 1\nLine 2\nLine 3".into());
        assert!(app.handle_key_event(key(KeyCode::Char('e'))).is_empty());
        if let Modal::CatalogForm(ref form) = app.modal {
            assert_eq!(form.editing_id.as_deref(), Some("reviewer"));
            assert_eq!(form.focused_field, 1);
        } else {
            panic!("expected CatalogForm in edit mode");
        }
        type_text(&mut app, " v2");
        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            actions,
            vec![AppAction::SaveRole {
                role: RoleConfig {
                    display_name: "Code Reviewer v2".into(),
                    ..expected_role
                },
                rules_markdown: "Line 1\nLine 2\nLine 3".into(),
            }]
        );
        assert_eq!(
            app.role_rules.get("reviewer").map(String::as_str),
            Some("Line 1\nLine 2\nLine 3")
        );

        // Switch to Inference tab via '4' and add a Compose inference.
        assert!(app.handle_key_event(key(KeyCode::Char('4'))).is_empty());
        assert_eq!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::Inference,
                selected: 0,
                scroll: 0,
            })
        );
        assert!(app.handle_key_event(key(KeyCode::Char('+'))).is_empty());
        // inference_id
        type_text(&mut app, "local-llm");
        app.handle_key_event(key(KeyCode::Tab));
        // endpoint_url
        type_text(&mut app, "http://192.0.2.10:8080");
        app.handle_key_event(key(KeyCode::Tab));
        // mode stays Single; advance to lifecycle
        app.handle_key_event(key(KeyCode::Tab));
        // lifecycle: External -> Container -> Compose
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Tab));
        // compose_file
        type_text(&mut app, "compose.yml");
        app.handle_key_event(key(KeyCode::Tab));
        // compose_service
        type_text(&mut app, "llm");
        app.handle_key_event(key(KeyCode::Tab));
        // unload_after_stage: toggle true -> false
        app.handle_key_event(key(KeyCode::Char(' ')));
        app.handle_key_event(key(KeyCode::Tab));
        // startup_timeout_secs: clear "300" and type "120"
        for _ in 0..3 {
            app.handle_key_event(key(KeyCode::Backspace));
        }
        type_text(&mut app, "120");

        let actions = app.handle_key_event(key(KeyCode::Enter));
        let expected_inf = InferenceConfig {
            inference_id: "local-llm".into(),
            endpoint_url: "http://192.0.2.10:8080".into(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::Compose {
                file: PathBuf::from("compose.yml"),
                service: Some("llm".into()),
            },
            unload_after_stage: false,
            startup_timeout_secs: 120,
        };
        assert_eq!(
            actions,
            vec![AppAction::SaveInference(expected_inf.clone())]
        );
        assert_eq!(app.inference, vec![expected_inf]);

        // Guard removal of a Global item.
        app.catalog_sources.insert(
            (CatalogKind::Inference, "local-llm".into()),
            CatalogSource::Global,
        );
        let actions = app.handle_key_event(key(KeyCode::Char('d')));
        assert!(actions.is_empty());
        assert_eq!(app.inference.len(), 1);
        assert!(
            app.status_message
                .as_deref()
                .is_some_and(|m| m.contains("cannot remove global")),
            "expected global guard message, got {:?}",
            app.status_message
        );

        // Allow removal of a Project item.
        app.catalog_sources.insert(
            (CatalogKind::Inference, "local-llm".into()),
            CatalogSource::Project,
        );
        let actions = app.handle_key_event(key(KeyCode::Char('d')));
        assert_eq!(
            actions,
            vec![AppAction::RemoveInference("local-llm".into())]
        );
        assert!(app.inference.is_empty());
    }

    #[test]
    fn catalog_role_and_inference_validation_errors_keep_form_open_and_block_when_running() {
        let mut app = make_app();

        // While Running, 'r' and 'i' in Settings are blocked.
        app.status = RunStatus::Running;
        app.modal = Modal::Settings;
        for ch in ['r', 'i'] {
            app.status_message = None;
            let actions = app.handle_key_event(key(KeyCode::Char(ch)));
            assert!(actions.is_empty());
            assert_eq!(app.modal, Modal::Settings);
            assert_eq!(
                app.status_message.as_deref(),
                Some(EDIT_BLOCKED_WHILE_RUNNING)
            );
        }

        app.status = RunStatus::Idle;
        app.status_message = None;

        // 1. Reserved role_id = "__orrery_hooks" (from RESERVED_ROLE_IDS in config.rs)
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 0,
            error: None,
            kind: CatalogFormKind::Role {
                role_id: "__orrery_hooks".into(),
                display_name: "Hooks Role".into(),
                kind: RoleKind::Implementer,
                allowed_mcp_tools: String::new(),
                skills: String::new(),
                rules_markdown: "Some rules".into(),
            },
        }));
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        match &app.modal {
            Modal::CatalogForm(form) => {
                assert!(form.error.is_some(), "expected reserved role_id error");
                match &form.kind {
                    CatalogFormKind::Role {
                        role_id,
                        display_name,
                        ..
                    } => {
                        assert_eq!(role_id, "__orrery_hooks");
                        assert_eq!(display_name, "Hooks Role");
                    }
                    _ => panic!("expected Role form"),
                }
            }
            other => panic!("expected CatalogForm to stay open, got {other:?}"),
        }

        // 2. Embedded secret in rules_markdown
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 5,
            error: None,
            kind: CatalogFormKind::Role {
                role_id: "reviewer".into(),
                display_name: "Reviewer".into(),
                kind: RoleKind::Validator,
                allowed_mcp_tools: String::new(),
                skills: String::new(),
                rules_markdown: "token sk-secret1234567890abcdef".into(),
            },
        }));
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        match &app.modal {
            Modal::CatalogForm(form) => {
                assert!(form.error.is_some(), "expected embedded secret error");
                match &form.kind {
                    CatalogFormKind::Role { rules_markdown, .. } => {
                        assert_eq!(rules_markdown, "token sk-secret1234567890abcdef");
                    }
                    _ => panic!("expected Role form"),
                }
            }
            other => panic!("expected CatalogForm to stay open, got {other:?}"),
        }

        // 3. Non-HTTP endpoint_url
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 1,
            error: None,
            kind: CatalogFormKind::Inference {
                inference_id: "srv1".into(),
                endpoint_url: "ftp://192.0.2.10:8080".into(),
                mode: InferenceMode::Single,
                lifecycle_kind: InferenceLifecycleKind::External,
                container_name: String::new(),
                compose_file: String::new(),
                compose_service: String::new(),
                unload_after_stage: true,
                startup_timeout_secs: "300".into(),
            },
        }));
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        match &app.modal {
            Modal::CatalogForm(form) => {
                assert!(form.error.is_some(), "expected non-HTTP endpoint error");
                match &form.kind {
                    CatalogFormKind::Inference { endpoint_url, .. } => {
                        assert_eq!(endpoint_url, "ftp://192.0.2.10:8080");
                    }
                    _ => panic!("expected Inference form"),
                }
            }
            other => panic!("expected CatalogForm to stay open, got {other:?}"),
        }

        // 4. Absolute compose path "/etc/compose.yml"
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 4,
            error: None,
            kind: CatalogFormKind::Inference {
                inference_id: "srv2".into(),
                endpoint_url: "http://192.0.2.10:8080".into(),
                mode: InferenceMode::Single,
                lifecycle_kind: InferenceLifecycleKind::Compose,
                container_name: String::new(),
                compose_file: "/etc/compose.yml".into(),
                compose_service: "llm".into(),
                unload_after_stage: true,
                startup_timeout_secs: "300".into(),
            },
        }));
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        match &app.modal {
            Modal::CatalogForm(form) => {
                assert!(form.error.is_some(), "expected absolute compose path error");
                match &form.kind {
                    CatalogFormKind::Inference { compose_file, .. } => {
                        assert_eq!(compose_file, "/etc/compose.yml");
                    }
                    _ => panic!("expected Inference form"),
                }
            }
            other => panic!("expected CatalogForm to stay open, got {other:?}"),
        }

        // 5. Non-numeric startup_timeout_secs = "abc"
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 5,
            error: None,
            kind: CatalogFormKind::Inference {
                inference_id: "srv3".into(),
                endpoint_url: "http://192.0.2.10:8080".into(),
                mode: InferenceMode::Single,
                lifecycle_kind: InferenceLifecycleKind::External,
                container_name: String::new(),
                compose_file: String::new(),
                compose_service: String::new(),
                unload_after_stage: true,
                startup_timeout_secs: "abc".into(),
            },
        }));
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        match &app.modal {
            Modal::CatalogForm(form) => {
                assert!(form.error.is_some(), "expected non-numeric timeout error");
                match &form.kind {
                    CatalogFormKind::Inference {
                        startup_timeout_secs,
                        ..
                    } => {
                        assert_eq!(startup_timeout_secs, "abc");
                    }
                    _ => panic!("expected Inference form"),
                }
            }
            other => panic!("expected CatalogForm to stay open, got {other:?}"),
        }
    }

    #[test]
    fn agent_and_mcp_forms_validate_roundtrip_and_reject_secrets() {
        let mut app = make_app();

        // While Running, 'a' and 'm' in Settings are blocked.
        app.status = RunStatus::Running;
        app.modal = Modal::Settings;
        for ch in ['a', 'm'] {
            app.status_message = None;
            let actions = app.handle_key_event(key(KeyCode::Char(ch)));
            assert!(actions.is_empty());
            assert_eq!(app.modal, Modal::Settings);
            assert_eq!(
                app.status_message.as_deref(),
                Some(EDIT_BLOCKED_WHILE_RUNNING)
            );
        }

        app.status = RunStatus::Idle;
        app.status_message = None;

        // Open Settings -> 'a' -> CatalogList(Agents), resetting settings_scroll.
        app.modal = Modal::Settings;
        app.settings_scroll = 4;
        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        assert_eq!(app.settings_scroll, 0);
        assert_eq!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::Agents,
                selected: 0,
                scroll: 0,
            })
        );

        // 1. Add a LocalModel agent via keyboard.
        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        // agent_id
        type_text(&mut app, "local-coder");
        app.handle_key_event(key(KeyCode::Tab));
        // display_name
        type_text(&mut app, "Local Coder");
        app.handle_key_event(key(KeyCode::Tab));
        // backend_kind stays LocalModel
        app.handle_key_event(key(KeyCode::Tab));
        // inference_id
        type_text(&mut app, "local-llm");
        app.handle_key_event(key(KeyCode::Tab));
        // model
        type_text(&mut app, "qwen3-coder");
        // temperature ("0.1") and max_context_tokens ("32768") stay defaults
        let actions = app.handle_key_event(key(KeyCode::Enter));
        let expected_local = AgentConfig {
            agent_id: "local-coder".into(),
            display_name: "Local Coder".into(),
            backend: AgentBackend::LocalModel {
                inference_id: "local-llm".into(),
                model: "qwen3-coder".into(),
                temperature: 0.1,
                max_context_tokens: 32768,
            },
        };
        assert_eq!(actions, vec![AppAction::SaveAgent(expected_local.clone())]);
        assert!(app.agents.contains(&expected_local));

        // 2. Add an AgentCli agent via keyboard with quoted command, ReadWrite, optional secret_env + keychain.
        assert!(app.handle_key_event(key(KeyCode::Char('+'))).is_empty());
        // agent_id
        type_text(&mut app, "cli-worker");
        app.handle_key_event(key(KeyCode::Tab));
        // display_name
        type_text(&mut app, "CLI Worker");
        app.handle_key_event(key(KeyCode::Tab));
        // backend_kind: LocalModel -> AgentCli
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Tab));
        // image
        type_text(&mut app, "registry.example.com/worker:1.0");
        app.handle_key_event(key(KeyCode::Tab));
        // command
        type_text(&mut app, "runner --prompt \"fix step 1\"");
        app.handle_key_event(key(KeyCode::Tab));
        // workspace_mount: None -> ReadOnly -> ReadWrite
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Tab));
        // memory_limit_mb ("4096") stays default
        app.handle_key_event(key(KeyCode::Tab));
        // timeout_secs ("1800") stays default
        app.handle_key_event(key(KeyCode::Tab));
        // secret_env
        type_text(&mut app, "WORKER_TOKEN");
        app.handle_key_event(key(KeyCode::Tab));
        // keychain_service
        type_text(&mut app, "orrery");
        app.handle_key_event(key(KeyCode::Tab));
        // keychain_account
        type_text(&mut app, "cli-worker");

        let actions = app.handle_key_event(key(KeyCode::Enter));
        let expected_cli = AgentConfig {
            agent_id: "cli-worker".into(),
            display_name: "CLI Worker".into(),
            backend: AgentBackend::AgentCli {
                image: "registry.example.com/worker:1.0".into(),
                command: vec!["runner".into(), "--prompt".into(), "fix step 1".into()],
                workspace_mount: WorkspaceMount::ReadWrite,
                memory_limit_mb: 4096,
                timeout_secs: 1800,
                keychain_service: Some("orrery".into()),
                keychain_account: Some("cli-worker".into()),
                secret_env: Some("WORKER_TOKEN".into()),
                cargo_cache_dir: None,
            },
        };
        assert_eq!(actions, vec![AppAction::SaveAgent(expected_cli.clone())]);

        // Open Edit on the newly saved AgentCli agent (currently selected) and press Enter without edits.
        assert!(app.handle_key_event(key(KeyCode::Char('e'))).is_empty());
        let roundtrip_actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            roundtrip_actions,
            vec![AppAction::SaveAgent(expected_cli.clone())]
        );

        // 3. Add a CloudApi agent via keyboard.
        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        // agent_id
        type_text(&mut app, "cloud-claude");
        app.handle_key_event(key(KeyCode::Tab));
        // display_name
        type_text(&mut app, "Cloud Agent");
        app.handle_key_event(key(KeyCode::Tab));
        // backend_kind: LocalModel -> AgentCli -> CloudApi
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Right));
        app.handle_key_event(key(KeyCode::Tab));
        // endpoint_url
        type_text(&mut app, "https://api.example.com/v1");
        app.handle_key_event(key(KeyCode::Tab));
        // model
        type_text(&mut app, "cloud-model-1");
        app.handle_key_event(key(KeyCode::Tab));
        // temperature ("0.0") stays default
        app.handle_key_event(key(KeyCode::Tab));
        // max_context_tokens ("65536") stays default
        app.handle_key_event(key(KeyCode::Tab));
        // keychain_service
        type_text(&mut app, "orrery");
        app.handle_key_event(key(KeyCode::Tab));
        // keychain_account
        type_text(&mut app, "cloud");

        let actions = app.handle_key_event(key(KeyCode::Enter));
        let expected_cloud = AgentConfig {
            agent_id: "cloud-claude".into(),
            display_name: "Cloud Agent".into(),
            backend: AgentBackend::CloudApi {
                endpoint_url: "https://api.example.com/v1".into(),
                model: "cloud-model-1".into(),
                temperature: 0.0,
                max_context_tokens: 65536,
                keychain_service: "orrery".into(),
                keychain_account: "cloud".into(),
            },
        };
        assert_eq!(actions, vec![AppAction::SaveAgent(expected_cloud)]);

        // 4. Open Settings -> 'm' -> CatalogList(McpServers) and add Stdio + StreamableHttp MCP servers.
        app.modal = Modal::Settings;
        app.settings_scroll = 3;
        assert!(app.handle_key_event(key(KeyCode::Char('m'))).is_empty());
        assert_eq!(app.settings_scroll, 0);
        assert_eq!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::McpServers,
                selected: 0,
                scroll: 0,
            })
        );

        // Add Stdio MCP server
        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        // server_id
        type_text(&mut app, "mcp-fs");
        app.handle_key_event(key(KeyCode::Tab));
        // transport_kind stays Stdio
        app.handle_key_event(key(KeyCode::Tab));
        // command
        type_text(&mut app, "mcp-fs");
        app.handle_key_event(key(KeyCode::Tab));
        // args
        type_text(&mut app, "--root \"sub dir\"");
        app.handle_key_event(key(KeyCode::Tab));
        // write_tools
        type_text(&mut app, "write_file:path,dest; edit_file:path");

        let actions = app.handle_key_event(key(KeyCode::Enter));
        let expected_stdio = McpServerConfig {
            server_id: "mcp-fs".into(),
            transport: McpTransportConfig::Stdio {
                command: "mcp-fs".into(),
                args: vec!["--root".into(), "sub dir".into()],
            },
            write_tools: vec![
                WriteToolSpec {
                    tool: "write_file".into(),
                    path_args: vec!["path".into(), "dest".into()],
                },
                WriteToolSpec {
                    tool: "edit_file".into(),
                    path_args: vec!["path".into()],
                },
            ],
        };
        assert_eq!(
            actions,
            vec![AppAction::SaveMcpServer(expected_stdio.clone())]
        );

        // Edit -> Save lossless round-trip for Stdio MCP server
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        let stdio_roundtrip = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            stdio_roundtrip,
            vec![AppAction::SaveMcpServer(expected_stdio)]
        );

        // Add StreamableHttp MCP server
        assert!(app.handle_key_event(key(KeyCode::Char('+'))).is_empty());
        // server_id
        type_text(&mut app, "mcp-http");
        app.handle_key_event(key(KeyCode::Tab));
        // transport_kind: Stdio -> StreamableHttp
        app.handle_key_event(key(KeyCode::Char(' ')));
        app.handle_key_event(key(KeyCode::Tab));
        // endpoint_url
        type_text(&mut app, "https://mcp.example.com/sse");
        app.handle_key_event(key(KeyCode::Tab));
        // keychain_service
        type_text(&mut app, "orrery");
        app.handle_key_event(key(KeyCode::Tab));
        // keychain_account
        type_text(&mut app, "mcp");

        let actions = app.handle_key_event(key(KeyCode::Enter));
        let expected_http = McpServerConfig {
            server_id: "mcp-http".into(),
            transport: McpTransportConfig::StreamableHttp {
                endpoint_url: "https://mcp.example.com/sse".into(),
                keychain_service: Some("orrery".into()),
                keychain_account: Some("mcp".into()),
            },
            write_tools: Vec::new(),
        };
        assert_eq!(
            actions,
            vec![AppAction::SaveMcpServer(expected_http.clone())]
        );

        // Edit -> Save lossless round-trip for StreamableHttp MCP server
        assert!(app.handle_key_event(key(KeyCode::Char('e'))).is_empty());
        let http_roundtrip = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(
            http_roundtrip,
            vec![AppAction::SaveMcpServer(expected_http)]
        );

        // 5. Validation failures keep Modal::CatalogForm open with form.error.is_some().
        let assert_form_rejected = |app: &mut App, kind: CatalogFormKind, label: &str| {
            app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
                editing_id: None,
                focused_field: 0,
                error: None,
                kind,
            }));
            let actions = app.handle_key_event(key(KeyCode::Enter));
            assert!(
                actions.is_empty(),
                "{label}: expected no actions on validation error"
            );
            match &app.modal {
                Modal::CatalogForm(form) => {
                    assert!(
                        form.error.is_some(),
                        "{label}: expected form.error to be Some"
                    );
                }
                other => panic!("{label}: expected CatalogForm to stay open, got {other:?}"),
            }
        };

        // Embedded secret in CloudApi keychain_account
        assert_form_rejected(
            &mut app,
            CatalogFormKind::Agent {
                agent_id: "bad-cloud".into(),
                display_name: "Bad Cloud".into(),
                backend_kind: AgentBackendKind::CloudApi,
                inference_id: String::new(),
                endpoint_url: "https://api.example.com/v1".into(),
                model: "m".into(),
                temperature: "0.0".into(),
                max_context_tokens: "65536".into(),
                image: String::new(),
                command: String::new(),
                workspace_mount: WorkspaceMount::None,
                memory_limit_mb: "4096".into(),
                timeout_secs: "1800".into(),
                secret_env: String::new(),
                keychain_service: "orrery".into(),
                keychain_account: "sk-live1234567890abcdef".into(),
            },
            "embedded secret in CloudApi keychain_account",
        );

        // Embedded secret in MCP Stdio args
        assert_form_rejected(
            &mut app,
            CatalogFormKind::McpServer {
                server_id: "bad-mcp-secret".into(),
                transport_kind: McpTransportKind::Stdio,
                command: "mcp-fs".into(),
                args: "--token sk-live1234567890abcdef".into(),
                endpoint_url: String::new(),
                keychain_service: String::new(),
                keychain_account: String::new(),
                write_tools: String::new(),
            },
            "embedded secret in MCP Stdio args",
        );

        // Container image with :latest
        assert_form_rejected(
            &mut app,
            CatalogFormKind::Agent {
                agent_id: "bad-latest".into(),
                display_name: "Bad Latest".into(),
                backend_kind: AgentBackendKind::AgentCli,
                inference_id: String::new(),
                endpoint_url: String::new(),
                model: String::new(),
                temperature: "0.1".into(),
                max_context_tokens: "32768".into(),
                image: "worker:latest".into(),
                command: "runner".into(),
                workspace_mount: WorkspaceMount::None,
                memory_limit_mb: "4096".into(),
                timeout_secs: "1800".into(),
                secret_env: String::new(),
                keychain_service: String::new(),
                keychain_account: String::new(),
            },
            "container image :latest",
        );

        // Partial keychain (keychain_service set without keychain_account)
        assert_form_rejected(
            &mut app,
            CatalogFormKind::McpServer {
                server_id: "bad-partial-kc".into(),
                transport_kind: McpTransportKind::StreamableHttp,
                command: String::new(),
                args: String::new(),
                endpoint_url: "https://mcp.example.com/sse".into(),
                keychain_service: "orrery".into(),
                keychain_account: String::new(),
                write_tools: String::new(),
            },
            "partial keychain on StreamableHttp",
        );

        // Project stdio command with path separator "./bin/mcp"
        assert_form_rejected(
            &mut app,
            CatalogFormKind::McpServer {
                server_id: "bad-stdio-path".into(),
                transport_kind: McpTransportKind::Stdio,
                command: "./bin/mcp".into(),
                args: String::new(),
                endpoint_url: String::new(),
                keychain_service: String::new(),
                keychain_account: String::new(),
                write_tools: String::new(),
            },
            "project stdio path separator",
        );

        // Unclosed quote in AgentCli command
        assert_form_rejected(
            &mut app,
            CatalogFormKind::Agent {
                agent_id: "bad-quote".into(),
                display_name: "Bad Quote".into(),
                backend_kind: AgentBackendKind::AgentCli,
                inference_id: String::new(),
                endpoint_url: String::new(),
                model: String::new(),
                temperature: "0.1".into(),
                max_context_tokens: "32768".into(),
                image: "registry.example.com/worker:1.0".into(),
                command: "runner \"unterminated".into(),
                workspace_mount: WorkspaceMount::None,
                memory_limit_mb: "4096".into(),
                timeout_secs: "1800".into(),
                secret_env: String::new(),
                keychain_service: String::new(),
                keychain_account: String::new(),
            },
            "unclosed quote in AgentCli command",
        );

        // Non-finite temperature ("NaN")
        assert_form_rejected(
            &mut app,
            CatalogFormKind::Agent {
                agent_id: "bad-nan".into(),
                display_name: "Bad NaN".into(),
                backend_kind: AgentBackendKind::LocalModel,
                inference_id: "local-llm".into(),
                endpoint_url: String::new(),
                model: "qwen".into(),
                temperature: "NaN".into(),
                max_context_tokens: "32768".into(),
                image: String::new(),
                command: String::new(),
                workspace_mount: WorkspaceMount::None,
                memory_limit_mb: "4096".into(),
                timeout_secs: "1800".into(),
                secret_env: String::new(),
                keychain_service: String::new(),
                keychain_account: String::new(),
            },
            "NaN temperature",
        );
    }

    #[test]
    fn catalog_mouse_clicks_and_wheel_navigate_settings_list_and_form() {
        let mut app = make_app();
        app.mouse_capture = true;
        app.inference.push(InferenceConfig {
            inference_id: "local-llm".into(),
            endpoint_url: "http://127.0.0.1:8080/v1".into(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::External,
            unload_after_stage: false,
            startup_timeout_secs: 60,
        });
        app.mcp_servers = vec![
            McpServerConfig {
                server_id: "mcp-alpha".into(),
                transport: McpTransportConfig::Stdio {
                    command: "mcp-alpha".into(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            },
            McpServerConfig {
                server_id: "mcp-beta".into(),
                transport: McpTransportConfig::Stdio {
                    command: "mcp-beta".into(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            },
        ];

        let area = ratatui::layout::Rect::new(0, 0, 80, 24);
        let regions = UiLayoutRegions::compute(area, app.config.stages.len(), 0, 0);
        assert_eq!(regions.viewport(), Some(area));

        let click_at = |app: &mut App, x: u16, y: u16| -> Vec<AppAction> {
            app.handle_mouse_event(
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: x,
                    row: y,
                    modifiers: KeyModifiers::NONE,
                },
                &regions,
            )
        };
        let wheel_at = |app: &mut App, kind: MouseEventKind, x: u16, y: u16| -> Vec<AppAction> {
            app.handle_mouse_event(
                MouseEvent {
                    kind,
                    column: x,
                    row: y,
                    modifiers: KeyModifiers::NONE,
                },
                &regions,
            )
        };
        let type_text = |app: &mut App, text: &str| {
            for ch in text.chars() {
                app.handle_key_event(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE));
            }
        };

        // 1. Click [Settings] in footer -> Modal::Settings
        let (_, settings_btn) = regions
            .footer_items
            .iter()
            .find(|(r, _)| *r == UiRegion::SettingsButton)
            .copied()
            .expect("SettingsButton rect");
        assert!(click_at(&mut app, settings_btn.x, settings_btn.y).is_empty());
        assert_eq!(app.modal, Modal::Settings);

        // 2. Click [Agents] in Settings footer -> Modal::CatalogList(Agents)
        let settings_footer = crate::widgets::settings_footer_rects(area);
        let (_, agents_btn) = settings_footer
            .iter()
            .find(|(a, _)| *a == crate::widgets::SettingsFooterAction::Agents)
            .copied()
            .expect("Settings [Agents] rect");
        assert!(click_at(&mut app, agents_btn.x, agents_btn.y).is_empty());
        assert!(matches!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::Agents,
                selected: 0,
                scroll: 0,
            })
        ));

        // 3. Clicking RunStopButton outside modal while CatalogList is open is a no-op
        let (_, run_btn) = regions
            .footer_items
            .iter()
            .find(|(r, _)| *r == UiRegion::RunStopButton)
            .copied()
            .expect("RunStopButton rect");
        let outside_actions = click_at(&mut app, run_btn.x, run_btn.y);
        assert!(
            outside_actions.is_empty(),
            "click outside modal must not trigger background action: {outside_actions:?}"
        );
        assert!(matches!(app.modal, Modal::CatalogList(_)));

        // 4. Click [+ Add] in CatalogList -> Modal::CatalogForm(Agent)
        let list_geom = match &app.modal {
            Modal::CatalogList(list) => crate::widgets::catalog_list_geometry(&app, list, area),
            other => panic!("expected CatalogList, got {other:?}"),
        };
        let (_, add_btn) = list_geom
            .buttons
            .iter()
            .find(|(a, _)| *a == crate::widgets::CatalogListAction::Add)
            .copied()
            .expect("[+ Add] rect");
        assert!(click_at(&mut app, add_btn.x, add_btn.y).is_empty());
        assert!(matches!(
            app.modal,
            Modal::CatalogForm(ref form) if matches!(form.kind, CatalogFormKind::Agent { .. })
        ));

        // 5. Click [Save] on empty form -> invalid save stays open with error
        let form_geom = match &app.modal {
            Modal::CatalogForm(form) => {
                crate::widgets::catalog_form_geometry(form, area, &app.theme)
            }
            other => panic!("expected CatalogForm, got {other:?}"),
        };
        let (_, save_btn) = form_geom
            .buttons
            .iter()
            .find(|(a, _)| *a == crate::widgets::CatalogFormAction::Save)
            .copied()
            .expect("[Save] rect");
        assert!(click_at(&mut app, save_btn.x, save_btn.y).is_empty());
        assert!(
            matches!(app.modal, Modal::CatalogForm(ref form) if form.error.is_some()),
            "invalid save should keep CatalogForm open with error"
        );

        // 6. Click fields in CatalogForm and type valid LocalModel agent values, then click [Save]
        let click_form_field = |app: &mut App, target_idx: usize| {
            let geom = match &app.modal {
                Modal::CatalogForm(form) => {
                    crate::widgets::catalog_form_geometry(form, area, &app.theme)
                }
                other => panic!("expected CatalogForm, got {other:?}"),
            };
            let (_, rect) = geom
                .fields
                .iter()
                .find(|(idx, _)| *idx == target_idx)
                .copied()
                .unwrap_or_else(|| panic!("field {target_idx} should be visible"));
            assert!(click_at(app, rect.x, rect.y).is_empty());
        };

        click_form_field(&mut app, 0);
        type_text(&mut app, "mouse-coder");
        click_form_field(&mut app, 1);
        type_text(&mut app, "Mouse Coder");
        click_form_field(&mut app, 3);
        type_text(&mut app, "local-llm");
        click_form_field(&mut app, 4);
        type_text(&mut app, "qwen-coder");

        let save_actions = click_at(&mut app, save_btn.x, save_btn.y);
        assert!(
            matches!(
                save_actions.as_slice(),
                [AppAction::SaveAgent(cfg)] if cfg.agent_id == "mouse-coder"
            ),
            "expected SaveAgent for mouse-coder, got {save_actions:?}"
        );
        assert!(matches!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::Agents,
                ..
            })
        ));

        // 7. Click tab [MCP] -> CatalogTab::McpServers
        let list_geom = match &app.modal {
            Modal::CatalogList(list) => crate::widgets::catalog_list_geometry(&app, list, area),
            other => panic!("expected CatalogList, got {other:?}"),
        };
        let (_, mcp_tab) = list_geom
            .tabs
            .iter()
            .find(|(t, _)| *t == CatalogTab::McpServers)
            .copied()
            .expect("[MCP] tab rect");
        assert!(click_at(&mut app, mcp_tab.x, mcp_tab.y).is_empty());
        assert!(matches!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::McpServers,
                selected: 0,
                scroll: 0,
            })
        ));

        // 8. Wheel scroll down moves selected to 1
        let modal_rect = crate::widgets::catalog_modal_rect(area);
        assert!(
            wheel_at(
                &mut app,
                MouseEventKind::ScrollDown,
                modal_rect.x + 2,
                modal_rect.y + 2,
            )
            .is_empty()
        );
        assert!(matches!(
            app.modal,
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::McpServers,
                selected: 1,
                ..
            })
        ));

        // 9. Click [Remove] -> emits RemoveMcpServer("mcp-beta")
        let list_geom = match &app.modal {
            Modal::CatalogList(list) => crate::widgets::catalog_list_geometry(&app, list, area),
            other => panic!("expected CatalogList, got {other:?}"),
        };
        let (_, remove_btn) = list_geom
            .buttons
            .iter()
            .find(|(a, _)| *a == crate::widgets::CatalogListAction::Remove)
            .copied()
            .expect("[Remove] rect");
        let remove_actions = click_at(&mut app, remove_btn.x, remove_btn.y);
        assert_eq!(
            remove_actions,
            vec![AppAction::RemoveMcpServer("mcp-beta".into())]
        );

        // 10. Click [Back] -> returns to Modal::Settings
        let (_, back_btn) = list_geom
            .buttons
            .iter()
            .find(|(a, _)| *a == crate::widgets::CatalogListAction::Back)
            .copied()
            .expect("[Back] rect");
        assert!(click_at(&mut app, back_btn.x, back_btn.y).is_empty());
        assert_eq!(app.modal, Modal::Settings);

        // 11. Clicking [Agents] in Settings while Running sets EDIT_BLOCKED_WHILE_RUNNING
        app.status = RunStatus::Running;
        assert!(click_at(&mut app, agents_btn.x, agents_btn.y).is_empty());
        assert_eq!(app.modal, Modal::Settings);
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
    }

    #[test]
    fn agent_form_edit_preserves_existing_cargo_cache_dir() {
        let cache_dir = PathBuf::from("/tmp/orrery-test-cache");
        let cached_agent = AgentConfig {
            agent_id: "cli-cached".into(),
            display_name: "CLI Cached".into(),
            backend: AgentBackend::AgentCli {
                image: "registry.example.com/worker:1.0".into(),
                command: vec!["runner".into(), "--prompt".into(), "step".into()],
                workspace_mount: WorkspaceMount::ReadWrite,
                memory_limit_mb: 4096,
                timeout_secs: 1800,
                keychain_service: Some("orrery".into()),
                keychain_account: Some("cli-cached".into()),
                secret_env: Some("WORKER_TOKEN".into()),
                cargo_cache_dir: Some(cache_dir.clone()),
            },
        };
        let mut app = App::new(
            PathBuf::from("."),
            ProjectConfig::default_template("demo"),
            sample_roles(),
            vec![cached_agent.clone()],
        );

        app.modal = Modal::Settings;
        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char('e'))).is_empty());
        assert!(matches!(
            &app.modal,
            Modal::CatalogForm(form)
                if form.editing_id.as_deref() == Some("cli-cached")
                    && matches!(form.kind, CatalogFormKind::Agent { .. })
        ));

        let actions = app.handle_key_event(key(KeyCode::Enter));
        assert_eq!(actions, vec![AppAction::SaveAgent(cached_agent)]);
        assert!(matches!(
            &actions[0],
            AppAction::SaveAgent(AgentConfig {
                backend: AgentBackend::AgentCli {
                    cargo_cache_dir,
                    ..
                },
                ..
            }) if cargo_cache_dir == &Some(cache_dir)
        ));
    }

    #[test]
    fn lifecycle_modals_keyboard_and_triage_cycle_flows() {
        use orrery_core::lifecycle::{LifecycleStage, TriageFinding};

        let mut app = App::new(
            PathBuf::from("."),
            ProjectConfig::default_template("demo"),
            sample_roles(),
            sample_agents(),
        );
        app.lifecycle.phase_id = "AK".into();
        app.lifecycle.stage = LifecycleStage::Gate1AwaitingApproval;
        app.lifecycle.triage_findings = vec![
            TriageFinding {
                card_id: "card-1".into(),
                title: "First finding".into(),
                class: "bug".into(),
                location: "src/lib.rs:10".into(),
                recommended: FindingDisposition::NextPhase,
                decision: None,
            },
            TriageFinding {
                card_id: "card-2".into(),
                title: "Second finding".into(),
                class: "cleanup".into(),
                location: "src/app.rs:20".into(),
                recommended: FindingDisposition::Backlog,
                decision: Some(FindingDisposition::Drop),
            },
        ];

        // 1. Gate 1 Approval: open via `g`, lint (`l`), approve (`a`), and inline reject (`x` + text + Enter)
        assert!(app.handle_key_event(key(KeyCode::Char('g'))).is_empty());
        assert!(matches!(
            app.modal,
            Modal::Gate1Approval {
                rejecting: false,
                scroll: 0,
                ..
            }
        ));
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('l'))),
            vec![AppAction::LifecycleLint]
        );
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('a'))),
            vec![AppAction::Gate1Approve]
        );
        assert_eq!(app.modal, Modal::None);

        // Reopen Gate 1 and test inline rejection
        assert!(app.handle_key_event(key(KeyCode::Char('g'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char('x'))).is_empty());
        // Empty reject reason must not emit Gate1Reject
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        for ch in "missing drops".chars() {
            assert!(app.handle_key_event(key(KeyCode::Char(ch))).is_empty());
        }
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Gate1Reject("missing drops".into())]
        );
        assert_eq!(app.modal, Modal::None);

        // 2. Gate 2 Triage: open via `t`, pre-populates from decision/recommended, cycle Space/Right/Left, Enter applies
        assert!(app.handle_key_event(key(KeyCode::Char('t'))).is_empty());
        match &app.modal {
            Modal::Gate2Triage {
                selected,
                decisions,
                ..
            } => {
                assert_eq!(*selected, 0);
                assert_eq!(decisions.len(), 2);
                assert_eq!(decisions[0].disposition, FindingDisposition::NextPhase);
                assert_eq!(decisions[1].disposition, FindingDisposition::Drop);
            }
            other => panic!("expected Gate2Triage, got {other:?}"),
        }
        // Space cycles card-1: NextPhase -> Backlog
        assert!(app.handle_key_event(key(KeyCode::Char(' '))).is_empty());
        // Right cycles card-1: Backlog -> Drop
        assert!(app.handle_key_event(key(KeyCode::Right)).is_empty());
        // Down selects card-2, Space cycles Drop -> NextPhase
        assert!(app.handle_key_event(key(KeyCode::Down)).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char(' '))).is_empty());
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Gate2ApplyTriage(vec![
                FindingDecision {
                    card_id: "card-1".into(),
                    disposition: FindingDisposition::Drop,
                },
                FindingDecision {
                    card_id: "card-2".into(),
                    disposition: FindingDisposition::NextPhase,
                },
            ])]
        );
        assert_eq!(app.modal, Modal::None);

        // Empty Gate 2 Triage: Space/Left/Right no-op safely and Enter emits empty Vec
        app.lifecycle.triage_findings.clear();
        assert!(app.handle_key_event(key(KeyCode::Char('t'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char(' '))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Left)).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Right)).is_empty());
        assert_eq!(
            app.handle_key_event(key(KeyCode::Enter)),
            vec![AppAction::Gate2ApplyTriage(Vec::new())]
        );
        assert_eq!(app.modal, Modal::None);

        // 3. Lifecycle Status: open via `p`, trigger `b`, `c`, `i`, scroll, close via `Esc`
        assert!(app.handle_key_event(key(KeyCode::Char('p'))).is_empty());
        assert_eq!(app.modal, Modal::LifecycleStatus { scroll: 0 });
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('b'))),
            vec![AppAction::ReviewBlind]
        );
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('c'))),
            vec![AppAction::ReviewContract]
        );
        assert_eq!(
            app.handle_key_event(key(KeyCode::Char('i'))),
            vec![AppAction::ResumePhaseIssue]
        );
        assert!(app.handle_key_event(key(KeyCode::Down)).is_empty());
        assert_eq!(app.modal, Modal::LifecycleStatus { scroll: 1 });
        assert!(app.handle_key_event(key(KeyCode::Up)).is_empty());
        assert_eq!(app.modal, Modal::LifecycleStatus { scroll: 0 });
        assert!(app.handle_key_event(key(KeyCode::Esc)).is_empty());
        assert_eq!(app.modal, Modal::None);

        // 4. block_edit_while_running blocks mutating actions in all 3 modals when Running
        app.status = RunStatus::Running;
        assert!(app.handle_key_event(key(KeyCode::Char('g'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char('a'))).is_empty());
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
        app.status_message = None;
        assert!(app.handle_key_event(key(KeyCode::Char('l'))).is_empty());
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
        assert!(app.handle_key_event(key(KeyCode::Esc)).is_empty());

        app.status_message = None;
        assert!(app.handle_key_event(key(KeyCode::Char('t'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Enter)).is_empty());
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
        assert!(app.handle_key_event(key(KeyCode::Esc)).is_empty());

        app.status_message = None;
        assert!(app.handle_key_event(key(KeyCode::Char('p'))).is_empty());
        assert!(app.handle_key_event(key(KeyCode::Char('b'))).is_empty());
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
        app.status_message = None;
        assert!(app.handle_key_event(key(KeyCode::Char('c'))).is_empty());
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
        app.status_message = None;
        assert!(app.handle_key_event(key(KeyCode::Char('i'))).is_empty());
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
    }

    #[test]
    fn lifecycle_modals_mouse_hit_testing() {
        use orrery_core::lifecycle::TriageFinding;

        let mut app = App::new(
            PathBuf::from("."),
            ProjectConfig::default_template("demo"),
            sample_roles(),
            sample_agents(),
        );
        app.lifecycle.triage_findings = vec![
            TriageFinding {
                card_id: "card-1".into(),
                title: "Card One".into(),
                class: "bug".into(),
                location: "src/a.rs:1".into(),
                recommended: FindingDisposition::NextPhase,
                decision: None,
            },
            TriageFinding {
                card_id: "card-2".into(),
                title: "Card Two".into(),
                class: "debt".into(),
                location: "src/b.rs:2".into(),
                recommended: FindingDisposition::Backlog,
                decision: None,
            },
        ];

        let area = ratatui::layout::Rect::new(0, 0, 80, 24);
        let regions = UiLayoutRegions::compute(area, app.config.stages.len(), 0, 0);
        let click_at = |app: &mut App, x: u16, y: u16| -> Vec<AppAction> {
            app.handle_mouse_event(
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Left),
                    column: x,
                    row: y,
                    modifiers: KeyModifiers::NONE,
                },
                &regions,
            )
        };

        // 1. Gate 1 Approval: click [Lint], then click [Approve]
        assert!(app.handle_key_event(key(KeyCode::Char('g'))).is_empty());
        let g1_geom = crate::widgets::gate1_geometry(area);
        let (_, lint_btn) = g1_geom
            .buttons
            .iter()
            .find(|(a, _)| *a == crate::widgets::Gate1Action::Lint)
            .copied()
            .expect("[Lint] rect");
        assert_eq!(
            click_at(&mut app, lint_btn.x, lint_btn.y),
            vec![AppAction::LifecycleLint]
        );
        let (_, approve_btn) = g1_geom
            .buttons
            .iter()
            .find(|(a, _)| *a == crate::widgets::Gate1Action::Approve)
            .copied()
            .expect("[Approve] rect");
        assert_eq!(
            click_at(&mut app, approve_btn.x, approve_btn.y),
            vec![AppAction::Gate1Approve]
        );
        assert_eq!(app.modal, Modal::None);

        // 2. Gate 2 Triage: click finding row 1 to select it, click again to cycle Backlog -> Drop, then click [Apply]
        assert!(app.handle_key_event(key(KeyCode::Char('t'))).is_empty());
        let g2_geom = match &app.modal {
            Modal::Gate2Triage {
                selected,
                decisions,
                scroll,
            } => crate::widgets::gate2_geometry(*selected, decisions, *scroll, area),
            other => panic!("expected Gate2Triage, got {other:?}"),
        };
        let (_, row1_rect) = g2_geom
            .cards
            .iter()
            .find(|(idx, _)| *idx == 1)
            .copied()
            .expect("card row 1 rect");
        assert!(click_at(&mut app, row1_rect.x, row1_rect.y).is_empty());
        match &app.modal {
            Modal::Gate2Triage { selected, .. } => assert_eq!(*selected, 1),
            other => panic!("expected Gate2Triage, got {other:?}"),
        }
        assert!(click_at(&mut app, row1_rect.x, row1_rect.y).is_empty());
        let (_, apply_btn) = g2_geom
            .buttons
            .iter()
            .find(|(a, _)| *a == crate::widgets::Gate2Action::Apply)
            .copied()
            .expect("[Apply] rect");
        assert_eq!(
            click_at(&mut app, apply_btn.x, apply_btn.y),
            vec![AppAction::Gate2ApplyTriage(vec![
                FindingDecision {
                    card_id: "card-1".into(),
                    disposition: FindingDisposition::NextPhase,
                },
                FindingDecision {
                    card_id: "card-2".into(),
                    disposition: FindingDisposition::Drop,
                },
            ])]
        );
        assert_eq!(app.modal, Modal::None);

        // 3. Lifecycle Status: click [Phase-Issue]
        assert!(app.handle_key_event(key(KeyCode::Char('p'))).is_empty());
        let status_geom = crate::widgets::lifecycle_status_geometry(area);
        let (_, issue_btn) = status_geom
            .buttons
            .iter()
            .find(|(a, _)| *a == crate::widgets::LifecycleStatusAction::PhaseIssue)
            .copied()
            .expect("[Phase-Issue] rect");
        assert_eq!(
            click_at(&mut app, issue_btn.x, issue_btn.y),
            vec![AppAction::ResumePhaseIssue]
        );
    }
}
