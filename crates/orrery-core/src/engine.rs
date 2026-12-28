use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

use crate::checkpoint::{
    AgentReport, CheckpointManager, EnginePhase, HookResult, OperatorDecision, ReconcileOutcome,
    ReportStatus, StampedReport, StepStatus, SubtaskAllocation, WorkflowCheckpoint,
};
use crate::config::{
    AgentBackend, AgentConfig, ConfigStore, ExecutionMode, HookEvent, HookFailure, HooksConfig,
    McpServerConfig, McpTransportConfig, ProjectConfig, RetriesExhausted, RoleConfig, RoleKind,
    ValidationMode, format_mapped_tool_name, validate_concrete_tool_ref,
};
use crate::docker::{
    BollardContainerBackend, ContainerBackend, DockerComposeCli, DockerInferenceControl,
    InferenceControl, ResourceManager, StageLease,
};
use crate::llm::{
    AgentDriver, AgentInvocation, CliContainerDriver, HttpChatDriver, StageSummary,
    build_agent_system_prompt, build_orchestrator_prompt, build_user_prompt,
};
use crate::mcp::{
    McpConnector, McpGatekeeper, RmcpConnector, WriteScope, tool_result_is_error, tool_result_text,
};
use crate::plan::{ImplementationPlan, PlanStep, StepKind};
use crate::security::{LazySecretStore, SecretRedactor, SecretStore};
use crate::stream_log::{LiveStreamConfig, LiveStreamHub, StreamEvent, StreamEventKind};
use crate::{Error, Result};

const EVENT_CHANNEL_CAPACITY: usize = 256;
const OPERATOR_CHANNEL_CAPACITY: usize = 8;
const PASS_CHECK_AWAITING_REASON: &str = "awaiting operator approval for step pass";
const STEP_PASS_HOOK_AWAITING_REASON: &str = "hook step_pass failed";
const MAX_HOOK_OUTPUT_BYTES: usize = 4096;

const ESCALATION_NOTE_MAX_CHARS: usize = 300;

/// The reason for a retries-exhausted escalation: the bare limit message, plus
/// the last failure note (whitespace-collapsed, cut at `ESCALATION_NOTE_MAX_CHARS`).
fn retries_exhausted_reason(max_step_retries: usize, notes: &[String]) -> String {
    let base = format!("max step retries ({max_step_retries}) exhausted");
    let Some(last) = notes.last() else {
        return base;
    };
    let collapsed = last.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return base;
    }
    let note = if collapsed.chars().count() > ESCALATION_NOTE_MAX_CHARS {
        let mut cut: String = collapsed
            .chars()
            .take(ESCALATION_NOTE_MAX_CHARS - 1)
            .collect();
        cut.push('…');
        cut
    } else {
        collapsed
    };
    format!("{base}; last failure: {note}")
}

fn push_step_note(state: &mut WorkflowCheckpoint, step_state: &mut StepRunState, note: String) {
    step_state.notes.push(note);
    state.pending_notes = step_state.notes.clone();
}

pub struct DriverSet {
    pub chat: Arc<dyn AgentDriver>,
    pub cli: Arc<dyn AgentDriver>,
}

impl DriverSet {
    fn driver_for(&self, backend: &AgentBackend) -> &Arc<dyn AgentDriver> {
        match backend {
            AgentBackend::LocalModel { .. } | AgentBackend::CloudApi { .. } => &self.chat,
            AgentBackend::AgentCli { .. } => &self.cli,
        }
    }
}

pub struct EngineContext {
    pub project_root: PathBuf,
    pub project: ProjectConfig,
    pub roles: Vec<RoleConfig>,
    pub role_rules: HashMap<String, String>,
    pub agents: Vec<AgentConfig>,
    pub servers: Vec<McpServerConfig>,
    pub plan: ImplementationPlan,
    pub checkpoints: CheckpointManager,
    pub stream: Arc<LiveStreamHub>,
    pub gatekeeper: Arc<McpGatekeeper>,
    pub resources: Arc<ResourceManager>,
    pub drivers: DriverSet,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOptions {
    pub mode: Option<ExecutionMode>,
    pub cycles: Option<usize>,
    pub start_step: Option<String>,
    pub wait_for_operator: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    Completed { steps_passed: usize },
    NoPendingSteps,
    AwaitingOperator { step_number: usize, reason: String },
    Interrupted,
    Deferred { step_number: usize, reason: String },
    DeferLimitReached { deferred: usize, limit: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    PhaseChanged(EnginePhase),
    StepStatusChanged {
        step_number: usize,
        status: StepStatus,
    },
    RoundStarted {
        step_number: usize,
        round: usize,
    },
    AwaitingOperator {
        step_number: usize,
        reason: String,
    },
    RunFinished(RunOutcome),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchKind {
    Forward,
    Retry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageTurnRecord {
    pub stage_index: usize,
    pub kind: RoleKind,
    pub expected_agents: Vec<String>,
    pub statuses: Vec<(String, ReportStatus)>,
}

pub fn check_dispatch(
    target: usize,
    last_stage_run: Option<usize>,
    kinds: &[RoleKind],
) -> Result<DispatchKind> {
    if target == 0 {
        return Err(Error::Engine {
            step_number: 0,
            message: "cannot dispatch to orchestrator stage 0".to_string(),
        });
    }
    if target >= kinds.len() {
        return Err(Error::Engine {
            step_number: 0,
            message: format!(
                "target stage {target} is out of range for {} stages",
                kinds.len()
            ),
        });
    }
    if kinds[target] == RoleKind::Orchestrator {
        return Err(Error::Engine {
            step_number: 0,
            message: format!("cannot dispatch to orchestrator stage {target}"),
        });
    }

    let next = last_stage_run.map_or(1, |last| last + 1);
    if target == next {
        return Ok(DispatchKind::Forward);
    }

    if target < next {
        if kinds[target] != RoleKind::Validator {
            return Ok(DispatchKind::Retry);
        }
        return Err(Error::Engine {
            step_number: 0,
            message: format!("cannot retry directly to validator stage {target}"),
        });
    }

    Err(Error::Engine {
        step_number: 0,
        message: format!(
            "cannot dispatch to stage {target}; expected next stage {next} or an earlier non-validator stage"
        ),
    })
}

pub fn agents_pass_rule(
    history: &[StageTurnRecord],
    gate_ok: bool,
) -> std::result::Result<(), String> {
    let Some((val_idx, val_record)) = history
        .iter()
        .enumerate()
        .rev()
        .find(|(_, record)| record.kind == RoleKind::Validator)
    else {
        return Err("no validator stage has run in this step".to_string());
    };

    if val_record.expected_agents.is_empty() {
        return Err("validator stage has no expected agents".to_string());
    }

    for expected in &val_record.expected_agents {
        let Some((_, status)) = val_record.statuses.iter().find(|(id, _)| id == expected) else {
            return Err(format!("missing report from validator agent '{expected}'"));
        };
        if *status != ReportStatus::Confirmed {
            return Err(format!(
                "validator agent '{expected}' reported {status:?}, expected Confirmed"
            ));
        }
    }

    for (agent_id, status) in &val_record.statuses {
        if *status != ReportStatus::Confirmed {
            return Err(format!(
                "validator agent '{agent_id}' reported {status:?}, expected Confirmed"
            ));
        }
    }

    if history[val_idx + 1..]
        .iter()
        .any(|record| record.kind == RoleKind::Implementer)
    {
        return Err("an implementer stage ran after the last validator stage".to_string());
    }

    if !gate_ok {
        return Err("gate check failed".to_string());
    }

    Ok(())
}

enum StageTurnOutcome {
    Completed(StageTurnRecord),
    ProtocolViolation(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AwaitingContext {
    PassCheck,
    StepPassHook,
    HaltOrEscalation,
    UserStep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AwaitEntry {
    Fresh,
    Reenter,
}

enum AwaitResolution {
    PassStep,
    ContinueOrchestrator,
    HaltRun(RunOutcome),
}

enum Applied {
    Resolved(AwaitResolution),
    Defer(String),
}

enum HookOutcome {
    Skipped,
    Completed,
    Halt(String),
    Defer(String),
}

enum StepPassOutcome {
    FinishedRun(RunOutcome),
    NextStep,
    ContinueRound,
}

fn hook_event_name(event: HookEvent) -> &'static str {
    match event {
        HookEvent::StepStart => "step_start",
        HookEvent::StepPass => "step_pass",
        HookEvent::StepRetry => "step_retry",
        HookEvent::Halt => "halt",
        HookEvent::StepDefer => "step_defer",
    }
}

fn build_hook_role(hooks: &HooksConfig) -> RoleConfig {
    let allowed_mcp_tools = [
        &hooks.on_step_start,
        &hooks.on_step_pass,
        &hooks.on_step_retry,
        &hooks.on_halt,
        &hooks.on_step_defer,
    ]
    .into_iter()
    .flatten()
    .map(|h| h.tool.clone())
    .collect();

    RoleConfig {
        role_id: "__orrery_hooks".to_string(),
        display_name: "__orrery_hooks".to_string(),
        kind: RoleKind::Orchestrator,
        rules_file: String::new(),
        allowed_mcp_tools,
        skills: Vec::new(),
    }
}

fn truncate_utf8(mut text: String, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

struct StepRunState {
    step_idx: usize,
    step_number: usize,
    notes: Vec<String>,
    history: Vec<StageTurnRecord>,
    last_stage_run: Option<usize>,
    consecutive_violations: usize,
    stage_ran_since_gate_failure: bool,
}

pub struct WorkflowEngine {
    ctx: EngineContext,
    events: broadcast::Sender<EngineEvent>,
    operator_tx: mpsc::Sender<OperatorDecision>,
    operator_rx: tokio::sync::Mutex<mpsc::Receiver<OperatorDecision>>,
    current_lease: tokio::sync::Mutex<Option<Arc<StageLease>>>,
}

macro_rules! race_cancel {
    ($self:expr, $cancel:expr, $state:expr, $step_idx:expr, $step:expr, $fut:expr) => {
        tokio::select! {
            biased;
            () = $cancel.cancelled() => {
                return $self.handle_cancel(&mut $state, $step_idx, $step).await;
            }
            res = $fut => res,
        }
    };
}

#[derive(Default)]
struct RunPassTracker {
    user_step_passed: bool,
    last_deferred: Option<(usize, String)>,
    queue_exhausted: bool,
}

impl WorkflowEngine {
    pub fn new(ctx: EngineContext) -> Result<Self> {
        ctx.project.validate_for_run(&ctx.roles, &ctx.agents)?;
        let (events, _) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        let (operator_tx, operator_rx) = mpsc::channel(OPERATOR_CHANNEL_CAPACITY);
        Ok(Self {
            ctx,
            events,
            operator_tx,
            operator_rx: tokio::sync::Mutex::new(operator_rx),
            current_lease: tokio::sync::Mutex::new(None),
        })
    }

    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<EngineEvent> {
        self.events.subscribe()
    }

    pub fn operator_sender(&self) -> tokio::sync::mpsc::Sender<OperatorDecision> {
        self.operator_tx.clone()
    }

    pub fn subscribe_stream(&self) -> tokio::sync::broadcast::Receiver<StreamEvent> {
        self.ctx.stream.subscribe()
    }

    pub fn recent_stream(&self, limit: usize) -> Result<Vec<StreamEvent>> {
        self.ctx.stream.recent(limit)
    }

    pub fn redact(&self, text: &str) -> String {
        self.ctx
            .stream
            .redactor()
            .redact(text)
            .unwrap_or_else(|_| "[error text withheld: redactor unavailable]".to_string())
    }

    pub async fn shutdown(&self) {
        if let Err(err) = self.ctx.resources.shutdown().await {
            let _ = self.ctx.stream.emit(StreamEvent::notice(format!(
                "inference shutdown failed: {err}"
            )));
        }
        if let Err(err) = self.ctx.gatekeeper.shutdown().await {
            let _ = self
                .ctx
                .stream
                .emit(StreamEvent::notice(format!("MCP shutdown failed: {err}")));
        }
    }

    pub async fn run(&self, opts: RunOptions, cancel: CancellationToken) -> Result<RunOutcome> {
        let result = self.run_with_deferrals(opts, cancel).await;
        if let Ok(outcome @ (RunOutcome::Deferred { .. } | RunOutcome::DeferLimitReached { .. })) =
            &result
        {
            self.emit_event(EngineEvent::RunFinished(outcome.clone()));
        }
        if let Err(err) = self.ctx.resources.shutdown().await {
            self.ctx.stream.emit(StreamEvent::notice(format!(
                "inference shutdown failed: {err}"
            )))?;
        }
        if let Err(err) = self.ctx.gatekeeper.shutdown().await {
            let _ = self
                .ctx
                .stream
                .emit(StreamEvent::notice(format!("MCP shutdown failed: {err}")));
        }
        result
    }

    async fn run_with_deferrals(
        &self,
        opts: RunOptions,
        cancel: CancellationToken,
    ) -> Result<RunOutcome> {
        let mode = opts.mode.unwrap_or(self.ctx.project.execution_mode);
        let limit = self.ctx.project.limits.max_deferred_steps;
        let mut opts = opts;
        let mut first_pass = true;
        let mut tracker = RunPassTracker::default();
        loop {
            tracker.queue_exhausted = false;
            let outcome = self
                .run_steps(opts.clone(), cancel.clone(), first_pass, &mut tracker)
                .await?;
            if tracker.queue_exhausted || mode != ExecutionMode::Loop {
                return Ok(outcome);
            }
            let RunOutcome::Deferred {
                step_number,
                reason,
            } = outcome
            else {
                return Ok(outcome);
            };
            tracker.last_deferred = Some((step_number, reason));
            let deferred = self
                .ctx
                .checkpoints
                .load_state()?
                .map_or(0, |s| s.steps_deferred_this_run);
            if limit > 0 && deferred > limit {
                return Ok(RunOutcome::DeferLimitReached { deferred, limit });
            }
            opts.start_step = None;
            first_pass = false;
        }
    }

    async fn run_steps(
        &self,
        opts: RunOptions,
        cancel: CancellationToken,
        first_pass: bool,
        tracker: &mut RunPassTracker,
    ) -> Result<RunOutcome> {
        let mode = opts.mode.unwrap_or(self.ctx.project.execution_mode);
        let cycles = opts.cycles.unwrap_or(self.ctx.project.cycle_count);
        let validation_mode = self.ctx.project.effective_validation_mode(&self.ctx.roles);
        let mut requested_start = opts.start_step;

        let mut state = match self.ctx.checkpoints.load_state()? {
            Some(mut loaded) => {
                if let ReconcileOutcome::Updated {
                    changed_steps,
                    appended,
                    removed,
                } = loaded.reconcile(&self.ctx.plan)?
                {
                    let changed_numbers: Vec<usize> = changed_steps
                        .iter()
                        .map(|&i| self.ctx.plan.steps.get(i).map_or(i + 1, |s| s.number))
                        .collect();
                    self.ctx.stream.emit(StreamEvent {
                        timestamp: Timestamp::now(),
                        step_number: None,
                        stage_index: None,
                        agent_id: None,
                        kind: StreamEventKind::SystemNotice,
                        text: format!(
                            "plan reconciled: changed steps {changed_numbers:?}, appended {appended}, removed {removed}"
                        ),
                    })?;
                    self.ctx.checkpoints.save_state(&loaded)?;
                }
                loaded
            }
            None => WorkflowCheckpoint::new(&self.ctx.plan),
        };

        if first_pass
            && !state
                .step_statuses
                .iter()
                .any(|s| matches!(s, StepStatus::InProgress | StepStatus::AwaitingOperator))
        {
            state.steps_passed_this_run = 0;
            state.steps_deferred_this_run = 0;
        }

        let stage_summaries = self.build_stage_summaries()?;
        let stage_kinds: Vec<RoleKind> = stage_summaries.iter().map(|s| s.kind).collect();

        loop {
            let Some(step_idx) = self.pick_next_step_index(&state, requested_start.take())? else {
                tracker.queue_exhausted = true;
                state.phase = EnginePhase::Done;
                state.active_stage_index = None;
                self.ctx.checkpoints.save_state(&state)?;
                self.emit_event(EngineEvent::PhaseChanged(EnginePhase::Done));
                let outcome = if state.steps_passed_this_run > 0 || tracker.user_step_passed {
                    RunOutcome::Completed {
                        steps_passed: state.steps_passed_this_run,
                    }
                } else if state.steps_deferred_this_run > 0
                    && let Some((step_number, reason)) = tracker.last_deferred.clone()
                {
                    return Ok(RunOutcome::Deferred {
                        step_number,
                        reason,
                    });
                } else if state.steps_deferred_this_run > 0 {
                    RunOutcome::Completed {
                        steps_passed: state.steps_passed_this_run,
                    }
                } else {
                    RunOutcome::NoPendingSteps
                };
                self.emit_event(EngineEvent::RunFinished(outcome.clone()));
                return Ok(outcome);
            };

            let step = &self.ctx.plan.steps[step_idx];
            state.current_step_index = step_idx;

            if step.kind == StepKind::User {
                if let Some(outcome) = race_cancel!(
                    self,
                    cancel,
                    state,
                    step_idx,
                    step,
                    self.run_user_step(&mut state, step_idx, opts.wait_for_operator)
                )? {
                    return Ok(outcome);
                }
                tracker.user_step_passed = true;
                continue;
            }

            let mut step_state = if state.step_statuses[step_idx] == StepStatus::AwaitingOperator {
                let (history, last_stage_run, last_is_step_passed) =
                    self.reconstruct_step_history(&step.id)?;
                let mut resumed = StepRunState {
                    step_idx,
                    step_number: step.number,
                    notes: Vec::new(),
                    history,
                    last_stage_run,
                    consecutive_violations: 0,
                    stage_ran_since_gate_failure: true,
                };
                let context =
                    if state.awaiting_reason.as_deref() == Some(STEP_PASS_HOOK_AWAITING_REASON) {
                        AwaitingContext::StepPassHook
                    } else if validation_mode == ValidationMode::GateAndOperator
                        && last_is_step_passed
                        && state.awaiting_reason.as_deref() == Some(PASS_CHECK_AWAITING_REASON)
                    {
                        AwaitingContext::PassCheck
                    } else {
                        AwaitingContext::HaltOrEscalation
                    };
                let resolution = match state.operator_decision.take() {
                    Some(decision) => {
                        match self.apply_operator_decision(
                            &mut state,
                            &mut resumed,
                            context,
                            decision,
                        )? {
                            Applied::Resolved(resolution) => resolution,
                            Applied::Defer(reason) => race_cancel!(
                                self,
                                cancel,
                                state,
                                step_idx,
                                step,
                                self.defer_step(
                                    &mut state,
                                    &mut resumed,
                                    reason,
                                    opts.wait_for_operator,
                                )
                            )?,
                        }
                    }
                    None => {
                        let reason = state
                            .awaiting_reason
                            .clone()
                            .unwrap_or_else(|| "awaiting operator".to_string());
                        race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.enter_awaiting_operator(
                                &mut state,
                                &mut resumed,
                                reason,
                                context,
                                AwaitEntry::Reenter,
                                opts.wait_for_operator,
                            )
                        )?
                    }
                };
                match resolution {
                    AwaitResolution::PassStep => {
                        match race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.complete_step_pass(
                                &mut state,
                                &mut resumed,
                                step,
                                mode,
                                cycles,
                                opts.wait_for_operator,
                            )
                        )? {
                            StepPassOutcome::FinishedRun(outcome) => return Ok(outcome),
                            StepPassOutcome::NextStep => continue,
                            StepPassOutcome::ContinueRound => resumed,
                        }
                    }
                    AwaitResolution::ContinueOrchestrator => resumed,
                    AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                }
            } else if state.step_statuses[step_idx] == StepStatus::InProgress {
                self.ctx
                    .checkpoints
                    .delete_reports_for_id(&step.id, state.round)?;
                let (history, last_stage_run, _) = self.reconstruct_step_history(&step.id)?;
                let last_stage_run = if state.reset_last_stage_run {
                    None
                } else {
                    last_stage_run
                };
                state.round = state.round.saturating_sub(1);
                state.active_stage_index = None;
                state.awaiting_reason = None;
                let mut resumed = StepRunState {
                    step_idx,
                    step_number: step.number,
                    notes: state.pending_notes.clone(),
                    history,
                    last_stage_run,
                    consecutive_violations: 0,
                    stage_ran_since_gate_failure: true,
                };
                if let Some(decision) = state.operator_decision.take()
                    && let Applied::Defer(reason) = self.apply_operator_decision(
                        &mut state,
                        &mut resumed,
                        AwaitingContext::HaltOrEscalation,
                        decision,
                    )?
                {
                    match race_cancel!(
                        self,
                        cancel,
                        state,
                        step_idx,
                        step,
                        self.defer_step(&mut state, &mut resumed, reason, opts.wait_for_operator,)
                    )? {
                        AwaitResolution::ContinueOrchestrator | AwaitResolution::PassStep => {}
                        AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                    }
                }
                resumed
            } else {
                state.step_statuses[step_idx] = StepStatus::InProgress;
                state.round = 0;
                state.active_stage_index = None;
                state.retry_count = 0;
                state.awaiting_reason = None;
                state.pending_notes.clear();
                state.reset_last_stage_run = false;
                state.allow_recovery_retry = false;
                self.emit_event(EngineEvent::StepStatusChanged {
                    step_number: step.number,
                    status: StepStatus::InProgress,
                });
                self.ctx.checkpoints.clear_step_by_id(&step.id)?;
                let mut fresh = StepRunState {
                    step_idx,
                    step_number: step.number,
                    notes: Vec::new(),
                    history: Vec::new(),
                    last_stage_run: None,
                    consecutive_violations: 0,
                    stage_ran_since_gate_failure: true,
                };
                if let Some(decision) = state.operator_decision.take()
                    && let Applied::Defer(reason) = self.apply_operator_decision(
                        &mut state,
                        &mut fresh,
                        AwaitingContext::HaltOrEscalation,
                        decision,
                    )?
                {
                    match race_cancel!(
                        self,
                        cancel,
                        state,
                        step_idx,
                        step,
                        self.defer_step(&mut state, &mut fresh, reason, opts.wait_for_operator,)
                    )? {
                        AwaitResolution::ContinueOrchestrator | AwaitResolution::PassStep => {}
                        AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                    }
                }
                match race_cancel!(
                    self,
                    cancel,
                    state,
                    step_idx,
                    step,
                    self.run_hook(&mut state, step, HookEvent::StepStart)
                )? {
                    HookOutcome::Halt(reason) => {
                        match race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.enter_awaiting_operator(
                                &mut state,
                                &mut fresh,
                                reason,
                                AwaitingContext::HaltOrEscalation,
                                AwaitEntry::Fresh,
                                opts.wait_for_operator,
                            )
                        )? {
                            AwaitResolution::ContinueOrchestrator | AwaitResolution::PassStep => {}
                            AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                        }
                    }
                    HookOutcome::Defer(reason) => {
                        match race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.defer_step(
                                &mut state,
                                &mut fresh,
                                reason,
                                opts.wait_for_operator,
                            )
                        )? {
                            AwaitResolution::ContinueOrchestrator | AwaitResolution::PassStep => {}
                            AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                        }
                    }
                    HookOutcome::Skipped | HookOutcome::Completed => {}
                }
                fresh
            };

            loop {
                state.round += 1;
                state.phase = EnginePhase::OrchestratorTurn;
                state.active_stage_index = Some(0);
                self.emit_event(EngineEvent::PhaseChanged(EnginePhase::OrchestratorTurn));
                self.emit_event(EngineEvent::RoundStarted {
                    step_number: step.number,
                    round: state.round,
                });
                self.ctx.checkpoints.save_state(&state)?;

                let turn_notes = std::mem::take(&mut step_state.notes);
                let orch_report = match race_cancel!(
                    self,
                    cancel,
                    state,
                    step_idx,
                    step,
                    self.run_orchestrator_turn(&state, step, &stage_summaries, &turn_notes)
                ) {
                    Ok(report) => report,
                    Err(Error::Report { message }) => {
                        if let Some(outcome) = race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.record_violation(
                                &mut state,
                                &mut step_state,
                                &message,
                                opts.wait_for_operator,
                            )
                        )? {
                            return Ok(outcome);
                        }
                        continue;
                    }
                    Err(err) => return Err(err),
                };

                match orch_report.status {
                    ReportStatus::Dispatch => {
                        let Some(target_stage) = orch_report.target_stage else {
                            if let Some(outcome) = race_cancel!(
                                self,
                                cancel,
                                state,
                                step_idx,
                                step,
                                self.record_violation(
                                    &mut state,
                                    &mut step_state,
                                    "Dispatch report requires target_stage",
                                    opts.wait_for_operator,
                                )
                            )? {
                                return Ok(outcome);
                            }
                            continue;
                        };

                        let dispatch_kind = match check_dispatch(
                            target_stage,
                            step_state.last_stage_run,
                            &stage_kinds,
                        ) {
                            Ok(kind) => kind,
                            Err(Error::Engine { message, .. }) => {
                                if let Some(outcome) = race_cancel!(
                                    self,
                                    cancel,
                                    state,
                                    step_idx,
                                    step,
                                    self.record_violation(
                                        &mut state,
                                        &mut step_state,
                                        &message,
                                        opts.wait_for_operator,
                                    )
                                )? {
                                    return Ok(outcome);
                                }
                                continue;
                            }
                            Err(other) => return Err(other),
                        };

                        if let Err(msg) =
                            self.validate_stage_allocations(target_stage, &orch_report.allocations)
                        {
                            if let Some(outcome) = race_cancel!(
                                self,
                                cancel,
                                state,
                                step_idx,
                                step,
                                self.record_violation(
                                    &mut state,
                                    &mut step_state,
                                    &msg,
                                    opts.wait_for_operator,
                                )
                            )? {
                                return Ok(outcome);
                            }
                            continue;
                        }

                        if dispatch_kind == DispatchKind::Retry {
                            state.retry_count += 1;
                            let max_retries = self
                                .ctx
                                .project
                                .max_step_retries
                                .max(usize::from(state.allow_recovery_retry));
                            if state.retry_count > max_retries {
                                let reason = format!(
                                    "max step retries ({}) exhausted",
                                    self.ctx.project.max_step_retries
                                );
                                let failure_notes = if step_state.notes.is_empty() {
                                    &turn_notes
                                } else {
                                    &step_state.notes
                                };
                                let escalation_reason = retries_exhausted_reason(
                                    self.ctx.project.max_step_retries,
                                    failure_notes,
                                );
                                if self.ctx.project.on_retries_exhausted == RetriesExhausted::Defer
                                {
                                    match race_cancel!(
                                        self,
                                        cancel,
                                        state,
                                        step_idx,
                                        step,
                                        self.defer_step(
                                            &mut state,
                                            &mut step_state,
                                            reason,
                                            opts.wait_for_operator,
                                        )
                                    )? {
                                        AwaitResolution::ContinueOrchestrator
                                        | AwaitResolution::PassStep => continue,
                                        AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                                    }
                                }
                                match race_cancel!(
                                    self,
                                    cancel,
                                    state,
                                    step_idx,
                                    step,
                                    self.enter_awaiting_operator(
                                        &mut state,
                                        &mut step_state,
                                        escalation_reason,
                                        AwaitingContext::HaltOrEscalation,
                                        AwaitEntry::Fresh,
                                        opts.wait_for_operator,
                                    )
                                )? {
                                    AwaitResolution::ContinueOrchestrator
                                    | AwaitResolution::PassStep => continue,
                                    AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                                }
                            }

                            if let HookOutcome::Halt(reason) = race_cancel!(
                                self,
                                cancel,
                                state,
                                step_idx,
                                step,
                                self.run_hook(&mut state, step, HookEvent::StepRetry)
                            )? {
                                match race_cancel!(
                                    self,
                                    cancel,
                                    state,
                                    step_idx,
                                    step,
                                    self.enter_awaiting_operator(
                                        &mut state,
                                        &mut step_state,
                                        reason,
                                        AwaitingContext::HaltOrEscalation,
                                        AwaitEntry::Fresh,
                                        opts.wait_for_operator,
                                    )
                                )? {
                                    AwaitResolution::ContinueOrchestrator
                                    | AwaitResolution::PassStep => continue,
                                    AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                                }
                            }
                        }

                        state.phase = EnginePhase::StageTurn;
                        state.active_stage_index = Some(target_stage);
                        self.emit_event(EngineEvent::PhaseChanged(EnginePhase::StageTurn));

                        match race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.run_stage_turn(
                                &state,
                                step,
                                target_stage,
                                &orch_report.allocations
                            )
                        )? {
                            StageTurnOutcome::Completed(record) => {
                                step_state.consecutive_violations = 0;
                                step_state.stage_ran_since_gate_failure = true;
                                step_state.last_stage_run = Some(target_stage);
                                step_state.history.push(record);
                                state.active_stage_index = None;
                                state.pending_notes.clear();
                                state.reset_last_stage_run = false;
                                state.allow_recovery_retry = false;
                                self.ctx.checkpoints.save_state(&state)?;
                            }
                            StageTurnOutcome::ProtocolViolation(msg) => {
                                if let Some(outcome) = race_cancel!(
                                    self,
                                    cancel,
                                    state,
                                    step_idx,
                                    step,
                                    self.record_violation(
                                        &mut state,
                                        &mut step_state,
                                        &msg,
                                        opts.wait_for_operator,
                                    )
                                )? {
                                    return Ok(outcome);
                                }
                                continue;
                            }
                        }
                    }
                    ReportStatus::Escalate => {
                        step_state.consecutive_violations = 0;
                        let reason = orch_report
                            .feedback
                            .unwrap_or_else(|| orch_report.summary.clone());
                        match race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.enter_awaiting_operator(
                                &mut state,
                                &mut step_state,
                                reason,
                                AwaitingContext::HaltOrEscalation,
                                AwaitEntry::Fresh,
                                opts.wait_for_operator,
                            )
                        )? {
                            AwaitResolution::ContinueOrchestrator | AwaitResolution::PassStep => {
                                continue;
                            }
                            AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                        }
                    }
                    ReportStatus::StepPassed => match validation_mode {
                        ValidationMode::Agents | ValidationMode::Auto => {
                            if let Err(reason) = agents_pass_rule(&step_state.history, true) {
                                if let Some(outcome) = race_cancel!(
                                    self,
                                    cancel,
                                    state,
                                    step_idx,
                                    step,
                                    self.record_violation(
                                        &mut state,
                                        &mut step_state,
                                        &reason,
                                        opts.wait_for_operator,
                                    )
                                )? {
                                    return Ok(outcome);
                                }
                                continue;
                            }

                            let (gate_ok, gate_note) = race_cancel!(
                                self,
                                cancel,
                                state,
                                step_idx,
                                step,
                                self.run_gates(&mut state, step)
                            )?;
                            match agents_pass_rule(&step_state.history, gate_ok) {
                                Ok(()) => {
                                    match race_cancel!(
                                        self,
                                        cancel,
                                        state,
                                        step_idx,
                                        step,
                                        self.complete_step_pass(
                                            &mut state,
                                            &mut step_state,
                                            step,
                                            mode,
                                            cycles,
                                            opts.wait_for_operator,
                                        )
                                    )? {
                                        StepPassOutcome::FinishedRun(outcome) => {
                                            return Ok(outcome);
                                        }
                                        StepPassOutcome::NextStep => break,
                                        StepPassOutcome::ContinueRound => continue,
                                    }
                                }
                                Err(reason) => {
                                    let note = match gate_note {
                                        Some(detail) => format!("{reason}: {detail}"),
                                        None => reason,
                                    };
                                    if !step_state.stage_ran_since_gate_failure {
                                        let msg = format!(
                                            "StepPassed again without new work after a failed gate: {note}"
                                        );
                                        if let Some(outcome) = race_cancel!(
                                            self,
                                            cancel,
                                            state,
                                            step_idx,
                                            step,
                                            self.record_violation(
                                                &mut state,
                                                &mut step_state,
                                                &msg,
                                                opts.wait_for_operator,
                                            )
                                        )? {
                                            return Ok(outcome);
                                        }
                                        continue;
                                    }
                                    step_state.stage_ran_since_gate_failure = false;
                                    push_step_note(&mut state, &mut step_state, note);
                                    self.ctx.checkpoints.save_state(&state)?;
                                    continue;
                                }
                            }
                        }
                        ValidationMode::GateAndOperator => {
                            let (gate_ok, gate_note) = race_cancel!(
                                self,
                                cancel,
                                state,
                                step_idx,
                                step,
                                self.run_gates(&mut state, step)
                            )?;
                            if !gate_ok {
                                let note =
                                    gate_note.unwrap_or_else(|| "gate check failed".to_string());
                                if !step_state.stage_ran_since_gate_failure {
                                    let msg = format!(
                                        "StepPassed again without new work after a failed gate: {note}"
                                    );
                                    if let Some(outcome) = race_cancel!(
                                        self,
                                        cancel,
                                        state,
                                        step_idx,
                                        step,
                                        self.record_violation(
                                            &mut state,
                                            &mut step_state,
                                            &msg,
                                            opts.wait_for_operator,
                                        )
                                    )? {
                                        return Ok(outcome);
                                    }
                                    continue;
                                }
                                step_state.stage_ran_since_gate_failure = false;
                                push_step_note(&mut state, &mut step_state, note);
                                self.ctx.checkpoints.save_state(&state)?;
                                continue;
                            }

                            step_state.consecutive_violations = 0;
                            match race_cancel!(
                                self,
                                cancel,
                                state,
                                step_idx,
                                step,
                                self.enter_awaiting_operator(
                                    &mut state,
                                    &mut step_state,
                                    PASS_CHECK_AWAITING_REASON.to_string(),
                                    AwaitingContext::PassCheck,
                                    AwaitEntry::Fresh,
                                    opts.wait_for_operator,
                                )
                            )? {
                                AwaitResolution::PassStep => {
                                    match race_cancel!(
                                        self,
                                        cancel,
                                        state,
                                        step_idx,
                                        step,
                                        self.complete_step_pass(
                                            &mut state,
                                            &mut step_state,
                                            step,
                                            mode,
                                            cycles,
                                            opts.wait_for_operator,
                                        )
                                    )? {
                                        StepPassOutcome::FinishedRun(outcome) => {
                                            return Ok(outcome);
                                        }
                                        StepPassOutcome::NextStep => break,
                                        StepPassOutcome::ContinueRound => continue,
                                    }
                                }
                                AwaitResolution::ContinueOrchestrator => continue,
                                AwaitResolution::HaltRun(outcome) => return Ok(outcome),
                            }
                        }
                    },
                    other => {
                        let msg = format!("unexpected orchestrator status {other:?}");
                        if let Some(outcome) = race_cancel!(
                            self,
                            cancel,
                            state,
                            step_idx,
                            step,
                            self.record_violation(
                                &mut state,
                                &mut step_state,
                                &msg,
                                opts.wait_for_operator,
                            )
                        )? {
                            return Ok(outcome);
                        }
                        continue;
                    }
                }
            }
        }
    }

    async fn handle_cancel(
        &self,
        state: &mut WorkflowCheckpoint,
        step_idx: usize,
        step: &PlanStep,
    ) -> Result<RunOutcome> {
        if let Some(lease_arc) = self.current_lease.lock().await.take() {
            match Arc::try_unwrap(lease_arc) {
                Ok(lease) => self.ctx.resources.end_stage(lease).await?,
                Err(_) => {
                    return Err(Error::Engine {
                        step_number: step.number,
                        message: "stage lease still shared on cancel".into(),
                    });
                }
            }
        } else {
            for id in self
                .ctx
                .project
                .stages
                .first()
                .map(|s| s.agent_ids.clone())
                .unwrap_or_default()
            {
                if matches!(self.find_agent(&id)?.backend, AgentBackend::AgentCli { .. }) {
                    self.ctx
                        .resources
                        .remove_cli_agent(&state.run_id, &id)
                        .await?;
                }
            }
        }

        if state.step_statuses[step_idx] == StepStatus::AwaitingOperator {
            state.phase = EnginePhase::AwaitingOperator;
            state.active_stage_index = None;
            self.ctx.checkpoints.save_state(state)?;
            self.emit_event(EngineEvent::RunFinished(RunOutcome::Interrupted));
            return Ok(RunOutcome::Interrupted);
        }

        if state.awaiting_reason.as_deref() == Some(STEP_PASS_HOOK_AWAITING_REASON) {
            state.step_statuses[step_idx] = StepStatus::AwaitingOperator;
            state.phase = EnginePhase::AwaitingOperator;
            state.active_stage_index = None;
            self.ctx.checkpoints.save_state(state)?;
            if step.kind == StepKind::Agent {
                self.run_halt_hook(state, step).await?;
            }
            if state.phase != EnginePhase::AwaitingOperator {
                state.phase = EnginePhase::AwaitingOperator;
                self.ctx.checkpoints.save_state(state)?;
            }
            self.emit_event(EngineEvent::RunFinished(RunOutcome::Interrupted));
            return Ok(RunOutcome::Interrupted);
        }

        if state.step_statuses[step_idx] == StepStatus::Passed {
            state.phase = EnginePhase::Idle;
            state.active_stage_index = None;
            self.ctx.checkpoints.save_state(state)?;
            self.emit_event(EngineEvent::RunFinished(RunOutcome::Interrupted));
            return Ok(RunOutcome::Interrupted);
        }

        state.step_statuses[step_idx] = StepStatus::InProgress;
        state.phase = EnginePhase::OrchestratorTurn;
        state.active_stage_index = None;
        state.awaiting_reason = None;
        self.ctx.checkpoints.save_state(state)?;

        self.run_halt_hook(state, step).await?;
        if state.phase != EnginePhase::OrchestratorTurn {
            state.phase = EnginePhase::OrchestratorTurn;
            self.ctx.checkpoints.save_state(state)?;
        }

        self.emit_event(EngineEvent::RunFinished(RunOutcome::Interrupted));
        Ok(RunOutcome::Interrupted)
    }

    fn emit_event(&self, event: EngineEvent) {
        let _ = self.events.send(event);
    }

    async fn record_violation(
        &self,
        state: &mut WorkflowCheckpoint,
        step_state: &mut StepRunState,
        msg: &str,
        wait_for_operator: bool,
    ) -> Result<Option<RunOutcome>> {
        step_state.consecutive_violations += 1;
        let reason = format!("protocol violation: {msg}");
        if step_state.consecutive_violations < 2 {
            push_step_note(state, step_state, reason);
            self.ctx.checkpoints.save_state(state)?;
            return Ok(None);
        }

        match self
            .enter_awaiting_operator(
                state,
                step_state,
                reason,
                AwaitingContext::HaltOrEscalation,
                AwaitEntry::Fresh,
                wait_for_operator,
            )
            .await?
        {
            AwaitResolution::HaltRun(outcome) => Ok(Some(outcome)),
            AwaitResolution::ContinueOrchestrator | AwaitResolution::PassStep => Ok(None),
        }
    }

    async fn run_user_step(
        &self,
        state: &mut WorkflowCheckpoint,
        step_idx: usize,
        wait_for_operator: bool,
    ) -> Result<Option<RunOutcome>> {
        let step = &self.ctx.plan.steps[step_idx];
        let mut step_state = StepRunState {
            step_idx,
            step_number: step.number,
            notes: Vec::new(),
            history: Vec::new(),
            last_stage_run: None,
            consecutive_violations: 0,
            stage_ran_since_gate_failure: true,
        };
        let resolution = if state.step_statuses[step_idx] == StepStatus::AwaitingOperator
            && let Some(decision) = state.operator_decision.take()
        {
            match self.apply_operator_decision(
                state,
                &mut step_state,
                AwaitingContext::UserStep,
                decision,
            )? {
                Applied::Resolved(resolution) => resolution,
                Applied::Defer(reason) => {
                    self.defer_step(state, &mut step_state, reason, wait_for_operator)
                        .await?
                }
            }
        } else {
            self.enter_awaiting_operator(
                state,
                &mut step_state,
                format!("user step {}", step.title),
                AwaitingContext::UserStep,
                AwaitEntry::Fresh,
                wait_for_operator,
            )
            .await?
        };
        match resolution {
            AwaitResolution::PassStep => {
                state.step_statuses[step_idx] = StepStatus::Passed;
                state.awaiting_reason = None;
                self.ctx.checkpoints.save_state(state)?;
                self.emit_event(EngineEvent::StepStatusChanged {
                    step_number: step.number,
                    status: StepStatus::Passed,
                });
                Ok(None)
            }
            AwaitResolution::HaltRun(outcome) => Ok(Some(outcome)),
            AwaitResolution::ContinueOrchestrator => Err(Error::Engine {
                step_number: step.number,
                message: "user step got an orchestrator decision".to_string(),
            }),
        }
    }

    async fn await_operator_decision(
        &self,
        state: &mut WorkflowCheckpoint,
        step_state: &mut StepRunState,
        reason: String,
        context: AwaitingContext,
        entry: AwaitEntry,
        wait_for_operator: bool,
    ) -> Result<Applied> {
        {
            let mut rx = self.operator_rx.lock().await;
            while rx.try_recv().is_ok() {}
        }

        let step = &self.ctx.plan.steps[step_state.step_idx];
        let should_run_halt = step.kind == StepKind::Agent && entry == AwaitEntry::Fresh;

        state.phase = EnginePhase::AwaitingOperator;
        state.step_statuses[step_state.step_idx] = StepStatus::AwaitingOperator;
        state.active_stage_index = None;
        state.awaiting_reason = Some(reason.clone());
        state.pending_notes.clear();
        state.reset_last_stage_run = false;
        state.allow_recovery_retry = false;
        step_state.notes.clear();
        step_state.last_stage_run = step_state.history.last().map(|r| r.stage_index);
        self.ctx.checkpoints.save_state(state)?;

        if should_run_halt {
            self.run_halt_hook(state, step).await?;
        }

        state.phase = EnginePhase::AwaitingOperator;
        state.step_statuses[step_state.step_idx] = StepStatus::AwaitingOperator;
        state.active_stage_index = None;
        state.awaiting_reason = Some(reason.clone());
        state.pending_notes.clear();
        state.reset_last_stage_run = false;
        state.allow_recovery_retry = false;
        self.emit_event(EngineEvent::PhaseChanged(EnginePhase::AwaitingOperator));
        self.emit_event(EngineEvent::StepStatusChanged {
            step_number: step_state.step_number,
            status: StepStatus::AwaitingOperator,
        });
        self.emit_event(EngineEvent::AwaitingOperator {
            step_number: step_state.step_number,
            reason: reason.clone(),
        });
        self.ctx.checkpoints.save_state(state)?;

        if !wait_for_operator {
            let outcome = RunOutcome::AwaitingOperator {
                step_number: step_state.step_number,
                reason,
            };
            self.emit_event(EngineEvent::RunFinished(outcome.clone()));
            return Ok(Applied::Resolved(AwaitResolution::HaltRun(outcome)));
        }

        let decision = {
            let mut rx = self.operator_rx.lock().await;
            rx.recv().await.ok_or_else(|| Error::Engine {
                step_number: step_state.step_number,
                message: "operator channel closed while awaiting decision".to_string(),
            })?
        };

        self.apply_operator_decision(state, step_state, context, decision)
    }

    async fn enter_awaiting_operator(
        &self,
        state: &mut WorkflowCheckpoint,
        step_state: &mut StepRunState,
        reason: String,
        context: AwaitingContext,
        entry: AwaitEntry,
        wait_for_operator: bool,
    ) -> Result<AwaitResolution> {
        match self
            .await_operator_decision(state, step_state, reason, context, entry, wait_for_operator)
            .await?
        {
            Applied::Resolved(resolution) => Ok(resolution),
            Applied::Defer(reason) => {
                self.defer_step(state, step_state, reason, wait_for_operator)
                    .await
            }
        }
    }

    async fn defer_step(
        &self,
        state: &mut WorkflowCheckpoint,
        step_state: &mut StepRunState,
        mut reason: String,
        wait_for_operator: bool,
    ) -> Result<AwaitResolution> {
        let step = &self.ctx.plan.steps[step_state.step_idx];
        loop {
            if step.kind == StepKind::Agent {
                let mut extra = serde_json::Map::new();
                extra.insert("defer_reason".to_string(), serde_json::json!(reason));
                if let HookOutcome::Halt(hook_reason) = self
                    .run_hook_with(state, step, HookEvent::StepDefer, extra)
                    .await?
                {
                    match self
                        .await_operator_decision(
                            state,
                            step_state,
                            hook_reason,
                            AwaitingContext::HaltOrEscalation,
                            AwaitEntry::Fresh,
                            wait_for_operator,
                        )
                        .await?
                    {
                        Applied::Resolved(resolution) => return Ok(resolution),
                        Applied::Defer(next_reason) => {
                            reason = next_reason;
                            continue;
                        }
                    }
                }
            }

            state.step_statuses[step_state.step_idx] = StepStatus::Deferred;
            state.steps_deferred_this_run += 1;
            state.phase = EnginePhase::Idle;
            state.active_stage_index = None;
            state.awaiting_reason = None;
            state.operator_decision = None;
            state.retry_count = 0;
            state.round = 0;
            state.pending_notes.clear();
            state.reset_last_stage_run = false;
            state.allow_recovery_retry = false;
            self.ctx.checkpoints.save_state(state)?;
            self.emit_event(EngineEvent::StepStatusChanged {
                step_number: step_state.step_number,
                status: StepStatus::Deferred,
            });
            self.ctx.stream.emit(StreamEvent {
                timestamp: Timestamp::now(),
                step_number: Some(step_state.step_number),
                stage_index: None,
                agent_id: None,
                kind: StreamEventKind::SystemNotice,
                text: format!("STEP {} deferred: {reason}", step.id),
            })?;
            return Ok(AwaitResolution::HaltRun(RunOutcome::Deferred {
                step_number: step_state.step_number,
                reason,
            }));
        }
    }

    fn apply_operator_decision(
        &self,
        state: &mut WorkflowCheckpoint,
        step_state: &mut StepRunState,
        context: AwaitingContext,
        decision: OperatorDecision,
    ) -> Result<Applied> {
        state.operator_decision = None;
        step_state.consecutive_violations = 0;

        if let OperatorDecision::Defer { reason } = decision {
            return Ok(Applied::Defer(reason));
        }

        state.awaiting_reason = None;

        match (context, decision) {
            (_, OperatorDecision::Defer { .. }) => unreachable!(),
            (
                AwaitingContext::PassCheck
                | AwaitingContext::StepPassHook
                | AwaitingContext::UserStep,
                OperatorDecision::Approve,
            ) => Ok(Applied::Resolved(AwaitResolution::PassStep)),
            (AwaitingContext::UserStep, OperatorDecision::Reject { feedback }) => {
                let reason = format!("user step rejected: {feedback}");
                state.step_statuses[step_state.step_idx] = StepStatus::AwaitingOperator;
                state.phase = EnginePhase::AwaitingOperator;
                state.awaiting_reason = Some(reason.clone());
                self.ctx.checkpoints.save_state(state)?;
                let outcome = RunOutcome::AwaitingOperator {
                    step_number: step_state.step_number,
                    reason,
                };
                self.emit_event(EngineEvent::RunFinished(outcome.clone()));
                Ok(Applied::Resolved(AwaitResolution::HaltRun(outcome)))
            }
            (AwaitingContext::PassCheck, OperatorDecision::Reject { feedback }) => {
                state.retry_count += 1;
                step_state.last_stage_run = None;
                state.reset_last_stage_run = true;
                state.allow_recovery_retry = false;
                push_step_note(state, step_state, format!("operator rejected: {feedback}"));
                state.step_statuses[step_state.step_idx] = StepStatus::InProgress;
                self.emit_event(EngineEvent::StepStatusChanged {
                    step_number: step_state.step_number,
                    status: StepStatus::InProgress,
                });
                self.ctx.checkpoints.save_state(state)?;
                Ok(Applied::Resolved(AwaitResolution::ContinueOrchestrator))
            }
            (AwaitingContext::HaltOrEscalation, OperatorDecision::Approve) => {
                state.retry_count = 0;
                state.allow_recovery_retry = true;
                state.step_statuses[step_state.step_idx] = StepStatus::InProgress;
                self.emit_event(EngineEvent::StepStatusChanged {
                    step_number: step_state.step_number,
                    status: StepStatus::InProgress,
                });
                self.ctx.checkpoints.save_state(state)?;
                Ok(Applied::Resolved(AwaitResolution::ContinueOrchestrator))
            }
            (
                AwaitingContext::StepPassHook | AwaitingContext::HaltOrEscalation,
                OperatorDecision::Reject { feedback },
            ) => {
                state.retry_count = 0;
                state.allow_recovery_retry = true;
                push_step_note(state, step_state, format!("operator rejected: {feedback}"));
                state.step_statuses[step_state.step_idx] = StepStatus::InProgress;
                self.emit_event(EngineEvent::StepStatusChanged {
                    step_number: step_state.step_number,
                    status: StepStatus::InProgress,
                });
                self.ctx.checkpoints.save_state(state)?;
                Ok(Applied::Resolved(AwaitResolution::ContinueOrchestrator))
            }
        }
    }

    async fn complete_step_pass(
        &self,
        state: &mut WorkflowCheckpoint,
        step_state: &mut StepRunState,
        step: &PlanStep,
        mode: ExecutionMode,
        cycles: usize,
        wait_for_operator: bool,
    ) -> Result<StepPassOutcome> {
        loop {
            state.step_statuses[step_state.step_idx] = StepStatus::InProgress;
            state.awaiting_reason = Some(STEP_PASS_HOOK_AWAITING_REASON.to_string());
            state.pending_notes.clear();
            state.reset_last_stage_run = false;
            state.allow_recovery_retry = false;

            if let HookOutcome::Halt(_) = self.run_hook(state, step, HookEvent::StepPass).await? {
                match self
                    .enter_awaiting_operator(
                        state,
                        step_state,
                        STEP_PASS_HOOK_AWAITING_REASON.to_string(),
                        AwaitingContext::StepPassHook,
                        AwaitEntry::Fresh,
                        wait_for_operator,
                    )
                    .await?
                {
                    AwaitResolution::PassStep => continue,
                    AwaitResolution::ContinueOrchestrator => {
                        return Ok(StepPassOutcome::ContinueRound);
                    }
                    AwaitResolution::HaltRun(outcome) => {
                        return Ok(StepPassOutcome::FinishedRun(outcome));
                    }
                }
            }

            state.step_statuses[step_state.step_idx] = StepStatus::Passed;
            state.active_stage_index = None;
            state.awaiting_reason = None;
            state.pending_notes.clear();
            state.reset_last_stage_run = false;
            state.allow_recovery_retry = false;
            self.emit_event(EngineEvent::StepStatusChanged {
                step_number: step.number,
                status: StepStatus::Passed,
            });

            state.steps_passed_this_run += 1;

            let should_stop = match mode {
                ExecutionMode::Run => true,
                ExecutionMode::Loop => {
                    (cycles > 0 && state.steps_passed_this_run >= cycles)
                        || !state.step_statuses.contains(&StepStatus::Pending)
                }
            };
            if should_stop {
                state.phase = EnginePhase::Done;
            }

            self.ctx.checkpoints.save_state(state)?;

            if should_stop {
                let outcome = RunOutcome::Completed {
                    steps_passed: state.steps_passed_this_run,
                };
                self.emit_event(EngineEvent::PhaseChanged(EnginePhase::Done));
                self.emit_event(EngineEvent::RunFinished(outcome.clone()));
                return Ok(StepPassOutcome::FinishedRun(outcome));
            }

            return Ok(StepPassOutcome::NextStep);
        }
    }

    async fn run_halt_hook(&self, state: &mut WorkflowCheckpoint, step: &PlanStep) -> Result<()> {
        let _ = self.run_hook(state, step, HookEvent::Halt).await?;
        Ok(())
    }

    async fn run_hook(
        &self,
        state: &mut WorkflowCheckpoint,
        step: &PlanStep,
        event: HookEvent,
    ) -> Result<HookOutcome> {
        self.run_hook_with(state, step, event, serde_json::Map::new())
            .await
    }

    async fn run_hook_with(
        &self,
        state: &mut WorkflowCheckpoint,
        step: &PlanStep,
        event: HookEvent,
        extra: serde_json::Map<String, serde_json::Value>,
    ) -> Result<HookOutcome> {
        let Some(hook_cfg) = self.ctx.project.hooks.get(event).cloned() else {
            return Ok(HookOutcome::Skipped);
        };

        state.phase = EnginePhase::Hook;
        state.active_stage_index = None;
        self.emit_event(EngineEvent::PhaseChanged(EnginePhase::Hook));

        let field_name = match event {
            HookEvent::StepStart => "hooks.on_step_start.tool",
            HookEvent::StepPass => "hooks.on_step_pass.tool",
            HookEvent::StepRetry => "hooks.on_step_retry.tool",
            HookEvent::Halt => "hooks.on_halt.tool",
            HookEvent::StepDefer => "hooks.on_step_defer.tool",
        };
        let (server_id, tool) = validate_concrete_tool_ref(&hook_cfg.tool, field_name)?;
        let hook_role = build_hook_role(&self.ctx.project.hooks);
        let event_str = hook_event_name(event);

        let mut orrery = serde_json::json!({
            "project_name": self.ctx.project.project_name,
            "run_id": state.run_id.to_string(),
            "step_number": step.number,
            "step_id": step.id,
            "step_title": step.title,
            "plan_step_sha256": step.sha256_hex,
            "event": event_str,
        });
        if let Some(item) = &step.item_id
            && let Some(obj) = orrery.as_object_mut()
        {
            obj.insert("item_id".to_string(), serde_json::json!(item));
        }
        if let Some(obj) = orrery.as_object_mut() {
            obj.extend(extra);
        }
        let args = merge_tool_args(&hook_cfg.args, orrery);

        let exec_res = self
            .ctx
            .gatekeeper
            .execute_for_role(&hook_role, &WriteScope::anywhere(), server_id, tool, args)
            .await;

        let (success, raw_output) = match exec_res {
            Ok(val) if !tool_result_is_error(&val) => (true, tool_result_text(&val)),
            Ok(val) => {
                let text = tool_result_text(&val);
                let detail = if text.is_empty() {
                    "tool returned isError=true".to_string()
                } else {
                    text
                };
                (false, detail)
            }
            Err(err) => {
                let detail = match std::error::Error::source(&err) {
                    Some(src) => format!("{err}: {src}"),
                    None => err.to_string(),
                };
                (false, detail)
            }
        };

        let redacted = self.ctx.stream.redactor().redact(&raw_output)?;
        let output = truncate_utf8(redacted, MAX_HOOK_OUTPUT_BYTES);

        state.push_hook_result(HookResult {
            event,
            step_number: step.number,
            tool: hook_cfg.tool.clone(),
            success,
            output: output.clone(),
            recorded_at: Timestamp::now(),
        });
        self.ctx.checkpoints.save_state(state)?;

        if success {
            return Ok(HookOutcome::Completed);
        }

        match hook_cfg.on_failure {
            HookFailure::Halt => Ok(HookOutcome::Halt(format!("hook {event_str} failed"))),
            HookFailure::Warn => {
                let notice_text = if output.is_empty() {
                    format!("hook {event_str} ({}) failed", hook_cfg.tool)
                } else {
                    format!("hook {event_str} ({}) failed: {output}", hook_cfg.tool)
                };
                self.ctx.stream.emit(StreamEvent {
                    timestamp: Timestamp::now(),
                    step_number: Some(step.number),
                    stage_index: None,
                    agent_id: None,
                    kind: StreamEventKind::SystemNotice,
                    text: notice_text,
                })?;
                Ok(HookOutcome::Completed)
            }
            HookFailure::Defer => Ok(HookOutcome::Defer(if output.is_empty() {
                format!("hook {event_str} failed")
            } else {
                format!("hook {event_str} failed: {output}")
            })),
        }
    }

    async fn run_gates(
        &self,
        state: &mut WorkflowCheckpoint,
        step: &PlanStep,
    ) -> Result<(bool, Option<String>)> {
        if self.ctx.project.gate_tools.is_empty() {
            return Ok((true, None));
        }

        state.phase = EnginePhase::Gate;
        state.active_stage_index = None;
        self.emit_event(EngineEvent::PhaseChanged(EnginePhase::Gate));

        let gate_role = RoleConfig {
            role_id: "__orrery_gate".to_string(),
            display_name: "__orrery_gate".to_string(),
            kind: RoleKind::Validator,
            rules_file: String::new(),
            allowed_mcp_tools: self.ctx.project.gate_tools.clone(),
            skills: Vec::new(),
        };
        let mut orrery = serde_json::json!({
            "project_name": self.ctx.project.project_name,
            "run_id": state.run_id.to_string(),
            "step_number": step.number,
            "step_id": step.id,
            "step_title": step.title,
            "plan_step_sha256": step.sha256_hex,
            "event": "gate",
        });
        if let Some(item) = &step.item_id
            && let Some(obj) = orrery.as_object_mut()
        {
            obj.insert("item_id".to_string(), serde_json::json!(item));
        }
        let no_args = serde_json::Map::new();

        for (idx, tool_ref) in self.ctx.project.gate_tools.iter().enumerate() {
            let (server_id, tool) =
                validate_concrete_tool_ref(tool_ref, &format!("gate_tools[{idx}]"))?;
            let args = merge_tool_args(
                self.ctx.project.gate_args.get(tool_ref).unwrap_or(&no_args),
                orrery.clone(),
            );
            let exec_res = self
                .ctx
                .gatekeeper
                .execute_for_role(&gate_role, &WriteScope::anywhere(), server_id, tool, args)
                .await;

            match exec_res {
                Ok(val) if !tool_result_is_error(&val) => {
                    let text = tool_result_text(&val);
                    let event_text = if text.is_empty() {
                        format!("{server_id}:{tool} passed")
                    } else {
                        format!("{server_id}:{tool} passed: {text}")
                    };
                    self.ctx.stream.emit(StreamEvent {
                        timestamp: Timestamp::now(),
                        step_number: Some(step.number),
                        stage_index: None,
                        agent_id: None,
                        kind: StreamEventKind::GateResult,
                        text: event_text,
                    })?;
                }
                Ok(val) => {
                    let text = tool_result_text(&val);
                    let detail = if text.is_empty() {
                        "tool returned isError=true".to_string()
                    } else {
                        text
                    };
                    let msg = format!("gate '{server_id}:{tool}' failed: {detail}");
                    self.ctx.stream.emit(StreamEvent {
                        timestamp: Timestamp::now(),
                        step_number: Some(step.number),
                        stage_index: None,
                        agent_id: None,
                        kind: StreamEventKind::GateResult,
                        text: msg.clone(),
                    })?;
                    return Ok((false, Some(msg)));
                }
                Err(err) => {
                    let detail = match std::error::Error::source(&err) {
                        Some(src) => format!("{err}: {src}"),
                        None => err.to_string(),
                    };
                    let msg = format!("gate '{server_id}:{tool}' failed: {detail}");
                    self.ctx.stream.emit(StreamEvent {
                        timestamp: Timestamp::now(),
                        step_number: Some(step.number),
                        stage_index: None,
                        agent_id: None,
                        kind: StreamEventKind::GateResult,
                        text: msg.clone(),
                    })?;
                    return Ok((false, Some(msg)));
                }
            }
        }

        Ok((true, None))
    }

    fn reconstruct_step_history(
        &self,
        step_id: &str,
    ) -> Result<(Vec<StageTurnRecord>, Option<usize>, bool)> {
        let reports = self.ctx.checkpoints.load_reports_for_id(step_id, None)?;
        let last_is_step_passed = reports
            .last()
            .is_some_and(|r| r.stage_index == 0 && r.report.status == ReportStatus::StepPassed);
        let mut history: Vec<StageTurnRecord> = Vec::new();
        let mut current_group: Option<(usize, StageTurnRecord)> = None;
        let mut dispatched_agents: HashMap<(usize, usize), Vec<String>> = HashMap::new();

        let is_complete_stage_turn = |record: &StageTurnRecord| {
            record.expected_agents.iter().all(|expected| {
                record
                    .statuses
                    .iter()
                    .any(|(agent_id, _)| agent_id == expected)
            })
        };

        for stamped in reports {
            if stamped.stage_index == 0 {
                if stamped.report.status == ReportStatus::Dispatch
                    && let Some(target_stage) = stamped.report.target_stage
                    && !stamped.report.allocations.is_empty()
                {
                    dispatched_agents.insert(
                        (stamped.round, target_stage),
                        stamped
                            .report
                            .allocations
                            .iter()
                            .map(|alloc| alloc.target_agent_id.clone())
                            .collect(),
                    );
                }
                continue;
            }
            let same_group = current_group.as_ref().is_some_and(|(r, rec)| {
                *r == stamped.round && rec.stage_index == stamped.stage_index
            });
            if !same_group {
                if let Some((_, record)) = current_group.take()
                    && is_complete_stage_turn(&record)
                {
                    history.push(record);
                }
                let Some(stage_cfg) = self.ctx.project.stages.get(stamped.stage_index) else {
                    continue;
                };
                let role = self.find_role(&stage_cfg.role_id)?;
                let expected_agents = if role.kind == RoleKind::Validator {
                    stage_cfg.agent_ids.clone()
                } else {
                    dispatched_agents
                        .get(&(stamped.round, stamped.stage_index))
                        .cloned()
                        .unwrap_or_else(|| stage_cfg.agent_ids.clone())
                };
                current_group = Some((
                    stamped.round,
                    StageTurnRecord {
                        stage_index: stamped.stage_index,
                        kind: role.kind,
                        expected_agents,
                        statuses: vec![(stamped.agent_id, stamped.report.status)],
                    },
                ));
            } else if let Some((_, ref mut record)) = current_group {
                record
                    .statuses
                    .push((stamped.agent_id, stamped.report.status));
            }
        }

        if let Some((_, record)) = current_group
            && is_complete_stage_turn(&record)
        {
            history.push(record);
        }

        let last_stage_run = history.last().map(|r| r.stage_index);
        Ok((history, last_stage_run, last_is_step_passed))
    }

    fn pick_next_step_index(
        &self,
        state: &WorkflowCheckpoint,
        start_step: Option<String>,
    ) -> Result<Option<usize>> {
        if let Some(arg) = start_step {
            let Some(step) = self.ctx.plan.resolve_step(&arg) else {
                return Err(Error::Engine {
                    step_number: arg.parse::<usize>().unwrap_or(0),
                    message: format!("step '{arg}' not found in the plan"),
                });
            };
            let idx = step.index;
            if state.step_statuses.get(idx) != Some(&StepStatus::Pending) {
                return Err(Error::Engine {
                    step_number: step.number,
                    message: format!("step {} is not Pending", step.id),
                });
            }
            return Ok(Some(idx));
        }

        if matches!(
            state.step_statuses.get(state.current_step_index),
            Some(StepStatus::InProgress | StepStatus::AwaitingOperator)
        ) {
            return Ok(Some(state.current_step_index));
        }
        if let Some(idx) = state.step_statuses.iter().position(|&status| {
            matches!(
                status,
                StepStatus::InProgress | StepStatus::AwaitingOperator
            )
        }) {
            return Ok(Some(idx));
        }

        Ok(state
            .step_statuses
            .iter()
            .position(|&status| status == StepStatus::Pending))
    }

    fn build_stage_summaries(&self) -> Result<Vec<StageSummary>> {
        let mut summaries = Vec::with_capacity(self.ctx.project.stages.len());
        for (index, stage) in self.ctx.project.stages.iter().enumerate() {
            let role = self.find_role(&stage.role_id)?;
            summaries.push(StageSummary {
                index,
                role_id: stage.role_id.clone(),
                kind: role.kind,
                agent_ids: stage.agent_ids.clone(),
            });
        }
        Ok(summaries)
    }

    fn find_role(&self, role_id: &str) -> Result<RoleConfig> {
        self.ctx
            .roles
            .iter()
            .find(|r| r.role_id == role_id)
            .cloned()
            .ok_or_else(|| Error::Validation {
                field: "role_id".to_string(),
                message: format!("unknown role_id '{role_id}'"),
            })
    }

    fn find_agent(&self, agent_id: &str) -> Result<AgentConfig> {
        self.ctx
            .agents
            .iter()
            .find(|a| a.agent_id == agent_id)
            .cloned()
            .ok_or_else(|| Error::Validation {
                field: "agent_id".to_string(),
                message: format!("unknown agent_id '{agent_id}'"),
            })
    }

    fn validate_stage_allocations(
        &self,
        target_stage: usize,
        allocations: &[SubtaskAllocation],
    ) -> std::result::Result<(), String> {
        if allocations.is_empty() {
            return Err("Dispatch report requires non-empty allocations".to_string());
        }
        let stage_cfg = &self.ctx.project.stages[target_stage];
        for (idx, alloc) in allocations.iter().enumerate() {
            if !stage_cfg.agent_ids.contains(&alloc.target_agent_id) {
                return Err(format!(
                    "target_agent_id '{}' is not in stage {target_stage}",
                    alloc.target_agent_id
                ));
            }
            if allocations[..idx]
                .iter()
                .any(|prior| prior.target_agent_id == alloc.target_agent_id)
            {
                let id = &alloc.target_agent_id;
                return Err(format!(
                    "agent '{id}' is allocated more than once in one stage turn"
                ));
            }
            if !alloc.write_scope.is_empty()
                && let Err(err) = WriteScope::new(alloc.write_scope.clone())
            {
                return Err(format!("invalid write_scope: {err}"));
            }
        }
        Ok(())
    }

    async fn run_orchestrator_turn(
        &self,
        state: &WorkflowCheckpoint,
        step: &PlanStep,
        stage_summaries: &[StageSummary],
        notes: &[String],
    ) -> Result<AgentReport> {
        let stage_cfg = &self.ctx.project.stages[0];
        let role = self.find_role(&stage_cfg.role_id)?;
        let agent = self.find_agent(&stage_cfg.agent_ids[0])?;
        let rules = self
            .ctx
            .role_rules
            .get(&role.role_id)
            .map(String::as_str)
            .unwrap_or_default();

        let prior = self.ctx.checkpoints.load_reports_for_id(&step.id, None)?;
        let system_prompt = build_agent_system_prompt(
            &role,
            rules,
            &agent.backend,
            0,
            self.ctx.project.stages.len(),
            self.ctx.project.effective_validation_mode(&self.ctx.roles),
        );
        let user_prompt = build_orchestrator_prompt(step, stage_summaries, &prior, notes);
        let tools = self.ctx.gatekeeper.tools_for_role(&role);

        let inv = AgentInvocation {
            run_id: state.run_id,
            step_number: step.number,
            stage_index: 0,
            stage_count: self.ctx.project.stages.len(),
            round: state.round,
            role: role.clone(),
            agent: agent.clone(),
            system_prompt,
            user_prompt,
            tools,
            write_scope: WriteScope::anywhere(),
        };

        let driver = self.ctx.drivers.driver_for(&agent.backend);
        let report = driver
            .run_turn(&inv, &self.ctx.gatekeeper, &self.ctx.stream)
            .await?;

        self.stamp_and_save_report(
            step,
            state.round,
            0,
            &role.role_id,
            &agent.agent_id,
            &report,
        )?;
        Ok(report)
    }

    async fn run_stage_turn(
        &self,
        state: &WorkflowCheckpoint,
        step: &PlanStep,
        stage_index: usize,
        allocations: &[SubtaskAllocation],
    ) -> Result<StageTurnOutcome> {
        let stage_cfg = &self.ctx.project.stages[stage_index];
        let role = self.find_role(&stage_cfg.role_id)?;
        let rules = self
            .ctx
            .role_rules
            .get(&role.role_id)
            .map(String::as_str)
            .unwrap_or_default();
        let tools = self.ctx.gatekeeper.tools_for_role(&role);

        let mut stage_agents = Vec::with_capacity(stage_cfg.agent_ids.len());
        for agent_id in &stage_cfg.agent_ids {
            stage_agents.push(self.find_agent(agent_id)?);
        }
        let writer = role.is_writer(&self.ctx.servers, &stage_agents);

        let effective_allocations: Vec<SubtaskAllocation> = if role.kind == RoleKind::Validator {
            let first_instructions = allocations
                .first()
                .map(|a| a.instructions.clone())
                .unwrap_or_default();
            stage_cfg
                .agent_ids
                .iter()
                .map(|agent_id| {
                    if let Some(existing) =
                        allocations.iter().find(|a| &a.target_agent_id == agent_id)
                    {
                        existing.clone()
                    } else {
                        SubtaskAllocation {
                            target_agent_id: agent_id.clone(),
                            instructions: first_instructions.clone(),
                            write_scope: Vec::new(),
                        }
                    }
                })
                .collect()
        } else {
            allocations.to_vec()
        };

        let prior = self.ctx.checkpoints.load_reports_for_id(&step.id, None)?;
        let mode = self.ctx.project.effective_validation_mode(&self.ctx.roles);

        let mut invocations = Vec::with_capacity(effective_allocations.len());
        for alloc in &effective_allocations {
            let agent = self.find_agent(&alloc.target_agent_id)?;
            let write_scope = if alloc.write_scope.is_empty() {
                WriteScope::anywhere()
            } else {
                WriteScope::new(alloc.write_scope.clone())?
            };
            let system_prompt = build_agent_system_prompt(
                &role,
                rules,
                &agent.backend,
                stage_index,
                self.ctx.project.stages.len(),
                mode,
            );
            let user_prompt = build_user_prompt(step, Some(alloc), &prior, &[]);
            invocations.push(AgentInvocation {
                run_id: state.run_id,
                step_number: step.number,
                stage_index,
                stage_count: self.ctx.project.stages.len(),
                round: state.round,
                role: role.clone(),
                agent,
                system_prompt,
                user_prompt,
                tools: tools.clone(),
                write_scope,
            });
        }

        let lease = Arc::new(
            self.ctx
                .resources
                .begin_stage(state.run_id, &stage_agents, writer, &effective_allocations)
                .await?,
        );
        *self.current_lease.lock().await = Some(Arc::clone(&lease));

        let turn_results = {
            let lease_ref = &lease;
            let futures = invocations.iter().map(|inv| async move {
                let permit = lease_ref.acquire_slot().await?;
                let driver = self.ctx.drivers.driver_for(&inv.agent.backend);
                let res = driver
                    .run_turn(inv, &self.ctx.gatekeeper, &self.ctx.stream)
                    .await;
                drop(permit);
                res.map(|report| (inv.agent.agent_id.clone(), report))
            });
            futures_util::future::join_all(futures).await
        };
        drop(lease);

        let mut statuses = Vec::with_capacity(turn_results.len());
        let mut fatal_error: Option<Error> = None;
        let mut report_error: Option<String> = None;

        let mut record_turn_error = |err: Error| match err {
            Error::Report { message } => {
                if report_error.is_none() {
                    report_error = Some(message);
                }
            }
            other => {
                if fatal_error.is_none() {
                    fatal_error = Some(other);
                }
            }
        };

        for res in turn_results {
            match res {
                Ok((agent_id, report)) => {
                    if let Err(err) = self.stamp_and_save_report(
                        step,
                        state.round,
                        stage_index,
                        &role.role_id,
                        &agent_id,
                        &report,
                    ) {
                        record_turn_error(err);
                    } else {
                        statuses.push((agent_id, report.status));
                    }
                }
                Err(err) => record_turn_error(err),
            }
        }

        if let Some(lease_arc) = self.current_lease.lock().await.take() {
            match Arc::try_unwrap(lease_arc) {
                Ok(lease) => self.ctx.resources.end_stage(lease).await?,
                Err(_) => {
                    return Err(Error::Engine {
                        step_number: step.number,
                        message: "stage lease still shared at end of stage turn".into(),
                    });
                }
            }
        }

        if let Some(err) = fatal_error {
            return Err(err);
        }
        if let Some(message) = report_error {
            return Ok(StageTurnOutcome::ProtocolViolation(message));
        }

        Ok(StageTurnOutcome::Completed(StageTurnRecord {
            stage_index,
            kind: role.kind,
            expected_agents: stage_cfg.agent_ids.clone(),
            statuses,
        }))
    }

    fn stamp_and_save_report(
        &self,
        step: &PlanStep,
        round: usize,
        stage_index: usize,
        role_id: &str,
        agent_id: &str,
        report: &AgentReport,
    ) -> Result<()> {
        let recorded_at = Timestamp::now();
        let stamped = StampedReport {
            step_number: step.number,
            step_id: Some(step.id.clone()),
            plan_step_sha256: step.sha256_hex.clone(),
            round,
            stage_index,
            role_id: role_id.to_string(),
            agent_id: agent_id.to_string(),
            recorded_at,
            report: report.clone(),
        };
        self.ctx.checkpoints.save_report(&stamped)?;
        self.ctx.stream.emit(StreamEvent {
            timestamp: recorded_at,
            step_number: Some(step.number),
            stage_index: Some(stage_index),
            agent_id: Some(agent_id.to_string()),
            kind: StreamEventKind::ReportSaved,
            text: format!("{:?}: {}", report.status, report.summary),
        })?;
        Ok(())
    }
}

pub struct Backends {
    pub secrets: Arc<dyn SecretStore>,
    pub containers: Arc<dyn ContainerBackend>,
    pub inference_control: Arc<dyn InferenceControl>,
    pub connector: Arc<dyn McpConnector>,
    pub drivers: DriverSet,
}

impl Backends {
    pub fn real(project_root: &Path) -> Result<Self> {
        Self::real_with_config_home(project_root, None, Arc::new(LazySecretStore::os_keyring()))
    }

    pub fn real_with_config_home(
        project_root: &Path,
        config_home: Option<PathBuf>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self> {
        let store = ConfigStore::new(project_root, config_home)?;
        let limits = store.load_project()?.limits;
        let inference = store.load_inference()?;
        let containers: Arc<dyn ContainerBackend> = Arc::new(BollardContainerBackend::connect()?);
        let inference_control: Arc<dyn InferenceControl> = Arc::new(DockerInferenceControl::new(
            Arc::clone(&containers),
            Arc::new(DockerComposeCli::new()),
        ));
        let connector: Arc<dyn McpConnector> = Arc::new(RmcpConnector {
            secrets: Arc::clone(&secrets),
            project_root: store.project_root().to_path_buf(),
            search_path: std::env::var_os("PATH"),
            stream: std::sync::OnceLock::new(),
        });
        let drivers = DriverSet {
            chat: Arc::new(
                HttpChatDriver::new(Arc::clone(&secrets), inference)
                    .with_max_tool_calls(limits.max_tool_calls)
                    .with_idle_timeout(Duration::from_secs(limits.model_idle_timeout_secs)),
            ),
            cli: Arc::new(CliContainerDriver::new(
                Arc::clone(&containers),
                Arc::clone(&secrets),
                store.project_root().to_path_buf(),
            )),
        };
        Ok(Self {
            secrets,
            containers,
            inference_control,
            connector,
            drivers,
        })
    }
}

pub fn merge_tool_args(
    configured: &serde_json::Map<String, serde_json::Value>,
    orrery: serde_json::Value,
) -> serde_json::Value {
    let mut merged = configured.clone();
    merged.insert("orrery".to_string(), orrery);
    serde_json::Value::Object(merged)
}

pub fn compose_role_rules(rules_markdown: &str, skills: &[(String, String)]) -> String {
    let mut out = rules_markdown.to_string();
    for (name, body) in skills {
        out.push_str(&format!("\n\n# Skill: {name}\n\n{}", body.trim()));
    }
    out
}

pub fn referenced_mcp_servers(project: &ProjectConfig, roles: &[RoleConfig]) -> BTreeSet<String> {
    let mut servers = BTreeSet::new();
    for role in roles {
        if project.stages.iter().any(|s| s.role_id == role.role_id) {
            for entry in &role.allowed_mcp_tools {
                if let Some((server_id, _)) = entry.split_once(':') {
                    servers.insert(server_id.to_string());
                }
            }
        }
    }
    for entry in &project.gate_tools {
        if let Some((server_id, _)) = entry.split_once(':') {
            servers.insert(server_id.to_string());
        }
    }
    for hook in [
        &project.hooks.on_step_start,
        &project.hooks.on_step_pass,
        &project.hooks.on_step_retry,
        &project.hooks.on_halt,
        &project.hooks.on_step_defer,
    ]
    .into_iter()
    .flatten()
    {
        if let Some((server_id, _)) = hook.tool.split_once(':') {
            servers.insert(server_id.to_string());
        }
    }
    servers
}

pub async fn build_engine(store: &ConfigStore, backends: Backends) -> Result<WorkflowEngine> {
    let project = store.load_project()?;
    let roles = store.load_roles()?;
    let active_roles: BTreeSet<&str> = project.stages.iter().map(|s| s.role_id.as_str()).collect();
    let mut role_rules = HashMap::with_capacity(active_roles.len());
    for role in &roles {
        if !active_roles.contains(role.role_id.as_str()) {
            continue;
        }
        let rules = store.load_role_rules(&role.role_id)?;
        let skills = role
            .skills
            .iter()
            .map(|name| Ok((name.clone(), store.load_skill(name)?)))
            .collect::<Result<Vec<_>>>()?;
        role_rules.insert(role.role_id.clone(), compose_role_rules(&rules, &skills));
    }
    let agents = store.load_agents()?;
    let servers = store.load_mcp_servers()?;
    let inference = store.load_inference()?;

    let plan_path = store.resolve_safe_path(&project.plan_path)?;
    let plan = crate::phase::load_run_plan(&plan_path, &project.step_marker, &store.orrery_dir())?;

    let referenced = referenced_mcp_servers(&project, &roles);
    let mut keychain_notices: Vec<String> = Vec::new();
    let redactor = Arc::new(SecretRedactor::new());
    for agent in &agents {
        let on_stage = project
            .stages
            .iter()
            .any(|s| s.agent_ids.contains(&agent.agent_id));
        if !on_stage {
            continue;
        }
        let pair = match &agent.backend {
            AgentBackend::LocalModel { .. } => None,
            AgentBackend::AgentCli {
                keychain_service,
                keychain_account,
                ..
            } => keychain_service.as_deref().zip(keychain_account.as_deref()),
            AgentBackend::CloudApi {
                keychain_service,
                keychain_account,
                ..
            } => Some((keychain_service.as_str(), keychain_account.as_str())),
        };
        if let Some((service, account)) = pair {
            match backends.secrets.get(service, account) {
                Ok(secret) => redactor.register(&secret)?,
                Err(err) => keychain_notices.push(format!(
                    "keychain entry {service}/{account} for agent '{}' could not be read ({err}); it will not be redacted",
                    agent.agent_id
                )),
            }
        }
    }
    for server in &servers {
        if !referenced.contains(&server.server_id) {
            continue;
        }
        if let McpTransportConfig::StreamableHttp {
            keychain_service: Some(service),
            keychain_account: Some(account),
            ..
        } = &server.transport
        {
            match backends.secrets.get(service, account) {
                Ok(secret) => redactor.register(&secret)?,
                Err(err) => keychain_notices.push(format!(
                    "keychain entry {service}/{account} for MCP server '{}' could not be read ({err}); it will not be redacted",
                    server.server_id
                )),
            }
        }
    }

    backends
        .inference_control
        .attach_redactor(Arc::clone(&redactor));

    let orrery_dir = store.orrery_dir();
    let stream = Arc::new(LiveStreamHub::new(
        orrery_dir.join("logs"),
        LiveStreamConfig {
            ring_capacity: project.limits.live_stream_ring_capacity,
            max_file_bytes: project.limits.live_stream_max_file_bytes,
            max_files: project.limits.live_stream_max_files,
        },
        redactor,
    )?);
    for notice in keychain_notices {
        stream.emit(StreamEvent::notice(notice))?;
    }
    backends.connector.attach_stream(Arc::clone(&stream));

    let mut gatekeeper = McpGatekeeper::new();
    gatekeeper.set_project_root(store.project_root().to_path_buf());
    gatekeeper.set_call_timeout(std::time::Duration::from_secs(
        project.limits.mcp_call_timeout_secs,
    ));
    for server in &servers {
        if referenced.contains(&server.server_id) {
            let transport = backends.connector.connect(server).await?;
            gatekeeper.register(
                server.server_id.clone(),
                transport,
                server.write_tools.clone(),
            );
        } else {
            stream.emit(StreamEvent::notice(format!(
                "MCP server '{}' is not used by this workflow; not connected",
                server.server_id
            )))?;
        }
    }
    for role in &roles {
        if !active_roles.contains(role.role_id.as_str()) {
            continue;
        }
        for pattern in &role.allowed_mcp_tools {
            if let Some((server_id, _)) = pattern.split_once(':')
                && !servers.iter().any(|s| s.server_id == server_id)
            {
                return Err(Error::Validation {
                    field: "allowed_mcp_tools".to_string(),
                    message: format!(
                        "role '{}' references unknown MCP server '{server_id}'",
                        role.role_id
                    ),
                });
            }
        }
    }
    for entry in &project.gate_tools {
        if let Some((server_id, _)) = entry.split_once(':')
            && !servers.iter().any(|s| s.server_id == server_id)
        {
            return Err(Error::Validation {
                field: "gate_tools".to_string(),
                message: format!("gate_tools references unknown MCP server '{server_id}'"),
            });
        }
    }
    for hook in [
        &project.hooks.on_step_start,
        &project.hooks.on_step_pass,
        &project.hooks.on_step_retry,
        &project.hooks.on_halt,
        &project.hooks.on_step_defer,
    ]
    .into_iter()
    .flatten()
    {
        if let Some((server_id, _)) = hook.tool.split_once(':')
            && !servers.iter().any(|s| s.server_id == server_id)
        {
            return Err(Error::Validation {
                field: "hooks".to_string(),
                message: format!("hooks references unknown MCP server '{server_id}'"),
            });
        }
    }
    gatekeeper.refresh_catalog().await?;
    for tool in gatekeeper.catalog() {
        if format_mapped_tool_name(&tool.server_id, &tool.name).is_err() {
            stream.emit(StreamEvent::notice(format!(
                "MCP tool '{}:{}' is hidden: its name can't map to a function name",
                tool.server_id, tool.name
            )))?;
        }
    }

    let resources = Arc::new(ResourceManager::new(
        backends.containers,
        backends.inference_control,
        inference,
        project.max_concurrent_agents,
        store.project_root().to_path_buf(),
    ));
    let checkpoints = CheckpointManager::new(orrery_dir.join("checkpoints"));

    let ctx = EngineContext {
        project_root: store.project_root().to_path_buf(),
        project,
        roles,
        role_rules,
        agents,
        servers,
        plan,
        checkpoints,
        stream,
        gatekeeper: Arc::new(gatekeeper),
        resources,
        drivers: backends.drivers,
    };

    WorkflowEngine::new(ctx)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use jiff::Timestamp;
    use tokio_util::sync::CancellationToken;

    use super::{
        Backends, DispatchKind, DriverSet, ESCALATION_NOTE_MAX_CHARS, EngineContext, EngineEvent,
        RunOptions, RunOutcome, StageTurnRecord, WorkflowEngine, agents_pass_rule, build_engine,
        build_hook_role, check_dispatch, compose_role_rules, merge_tool_args,
        retries_exhausted_reason,
    };
    use crate::Error;
    use crate::checkpoint::{
        AgentReport, CheckpointManager, EnginePhase, OperatorDecision, ReportStatus, StampedReport,
        StepStatus, SubtaskAllocation,
    };
    use crate::config::{
        AgentBackend, AgentConfig, ConfigStore, ExecutionMode, HookConfig, HookEvent, HookFailure,
        HooksConfig, InferenceConfig, InferenceLifecycle, InferenceMode, McpServerConfig,
        McpTransportConfig, ProjectConfig, RoleConfig, RoleKind, StageConfig, ValidationMode,
        WorkspaceMount, WriteToolSpec,
    };
    use crate::docker::{
        MockCall, MockContainerBackend, MockInferenceControl, ResourceManager, cli_container_name,
    };
    use crate::llm::{AgentDriver, AgentInvocation, MockAgentDriver};
    use crate::mcp::{McpGatekeeper, MockMcpConnector, MockMcpTransport, WriteScope};
    use crate::plan::ImplementationPlan;
    use crate::security::{InMemorySecretStore, SecretRedactor, SecretStore, SecretValue};
    use crate::stream_log::{LiveStreamConfig, LiveStreamHub, StreamEvent, StreamEventKind};

    pub(super) fn test_context(dir: &Path, stages: &[(RoleKind, &[&str])]) -> EngineContext {
        let orrery_dir = dir.join(".orrery");
        let mut roles = Vec::new();
        let mut role_rules = HashMap::new();
        let mut stage_configs = Vec::new();
        let mut agents = Vec::new();

        for (idx, (kind, agent_ids)) in stages.iter().enumerate() {
            let base = match kind {
                RoleKind::Orchestrator => "orchestrator",
                RoleKind::Implementer => "implementer",
                RoleKind::Validator => "validator",
            };
            let role_id = if roles.iter().any(|r: &RoleConfig| r.role_id == base) {
                format!("{base}_{idx}")
            } else {
                base.to_string()
            };

            roles.push(RoleConfig {
                role_id: role_id.clone(),
                display_name: role_id.clone(),
                kind: *kind,
                rules_file: format!("roles/{role_id}.md"),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            });
            role_rules.insert(role_id.clone(), format!("Rules for {role_id}"));

            stage_configs.push(StageConfig {
                role_id,
                agent_ids: agent_ids.iter().map(|id| (*id).to_string()).collect(),
            });

            for &agent_id in *agent_ids {
                if !agents.iter().any(|a: &AgentConfig| a.agent_id == agent_id) {
                    agents.push(AgentConfig {
                        agent_id: agent_id.to_string(),
                        display_name: agent_id.to_string(),
                        backend: AgentBackend::LocalModel {
                            inference_id: "router".to_string(),
                            model: "test-model".to_string(),
                            temperature: 0.0,
                            max_context_tokens: 4096,
                        },
                    });
                }
            }
        }

        let inference = vec![InferenceConfig {
            inference_id: "router".to_string(),
            endpoint_url: "http://192.0.2.1:8080".to_string(),
            mode: InferenceMode::Router,
            lifecycle: InferenceLifecycle::External,
            unload_after_stage: true,
            startup_timeout_secs: 30,
        }];

        let mut project = ProjectConfig::default_template("test-project");
        project.stages = stage_configs;
        project.inference = inference.clone();

        let plan = ImplementationPlan::parse(
            "## Step 1: First\nStep 1 body\n## Step 2: Second\nStep 2 body\n## Step 3: Third\nStep 3 body\n",
            "## Step ",
        )
        .expect("3-step test plan should parse");

        let checkpoints = CheckpointManager::new(orrery_dir.join("checkpoints"));
        let stream = Arc::new(
            LiveStreamHub::new(
                orrery_dir.join("logs"),
                LiveStreamConfig {
                    ring_capacity: project.limits.live_stream_ring_capacity,
                    max_file_bytes: project.limits.live_stream_max_file_bytes,
                    max_files: project.limits.live_stream_max_files,
                },
                Arc::new(SecretRedactor::new()),
            )
            .expect("test stream hub should initialize"),
        );
        let gatekeeper = Arc::new(McpGatekeeper::new());
        let resources = Arc::new(ResourceManager::new(
            Arc::new(MockContainerBackend::new()),
            Arc::new(MockInferenceControl::new()),
            inference,
            project.max_concurrent_agents,
            dir.to_path_buf(),
        ));

        let mock_driver: Arc<dyn AgentDriver> = Arc::new(MockAgentDriver::new());
        let drivers = DriverSet {
            chat: Arc::clone(&mock_driver),
            cli: mock_driver,
        };

        EngineContext {
            project_root: dir.to_path_buf(),
            project,
            roles,
            role_rules,
            agents,
            servers: Vec::new(),
            plan,
            checkpoints,
            stream,
            gatekeeper,
            resources,
            drivers,
        }
    }

    fn attach_mock_driver(ctx: &mut EngineContext) -> Arc<MockAgentDriver> {
        let mock = Arc::new(MockAgentDriver::new());
        let dyn_driver: Arc<dyn AgentDriver> = Arc::clone(&mock) as Arc<dyn AgentDriver>;
        ctx.drivers = DriverSet {
            chat: Arc::clone(&dyn_driver),
            cli: dyn_driver,
        };
        mock
    }

    fn dispatch_report(target_stage: usize, agent_id: &str, instructions: &str) -> AgentReport {
        AgentReport {
            status: ReportStatus::Dispatch,
            summary: format!("Dispatching to stage {target_stage} ({agent_id})"),
            target_stage: Some(target_stage),
            allocations: vec![SubtaskAllocation {
                target_agent_id: agent_id.to_string(),
                instructions: instructions.to_string(),
                write_scope: Vec::new(),
            }],
            feedback: None,
            artifacts: Vec::new(),
        }
    }

    fn step_passed_report() -> AgentReport {
        AgentReport {
            status: ReportStatus::StepPassed,
            summary: "Step passed".to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: None,
            artifacts: Vec::new(),
        }
    }

    fn complete_report() -> AgentReport {
        AgentReport {
            status: ReportStatus::Complete,
            summary: "Implementation complete".to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: None,
            artifacts: vec!["src/lib.rs".to_string()],
        }
    }

    fn confirmed_report() -> AgentReport {
        AgentReport {
            status: ReportStatus::Confirmed,
            summary: "Validation confirmed".to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: None,
            artifacts: Vec::new(),
        }
    }

    fn denied_report(feedback: &str) -> AgentReport {
        AgentReport {
            status: ReportStatus::Denied,
            summary: "Validation denied".to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: Some(feedback.to_string()),
            artifacts: Vec::new(),
        }
    }

    fn escalate_report(feedback: &str) -> AgentReport {
        AgentReport {
            status: ReportStatus::Escalate,
            summary: "Escalating to operator".to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: Some(feedback.to_string()),
            artifacts: Vec::new(),
        }
    }

    fn script_passing_step(mock: &MockAgentDriver, orch: &str, imp: &str, val: &str) {
        mock.push(orch, Ok(dispatch_report(1, imp, "Implement step")));
        mock.push(imp, Ok(complete_report()));
        mock.push(orch, Ok(dispatch_report(2, val, "Validate step")));
        mock.push(val, Ok(confirmed_report()));
        mock.push(orch, Ok(step_passed_report()));
    }

    #[test]
    fn dispatch_forward_from_start() {
        let kinds = [
            RoleKind::Orchestrator,
            RoleKind::Implementer,
            RoleKind::Validator,
        ];
        assert_eq!(
            check_dispatch(1, None, &kinds).unwrap(),
            DispatchKind::Forward
        );
        let err = check_dispatch(2, None, &kinds).unwrap_err();
        assert!(matches!(err, Error::Engine { step_number: 0, .. }));
    }

    #[test]
    fn dispatch_forward_next() {
        let kinds = [
            RoleKind::Orchestrator,
            RoleKind::Implementer,
            RoleKind::Validator,
        ];
        assert_eq!(
            check_dispatch(2, Some(1), &kinds).unwrap(),
            DispatchKind::Forward
        );
    }

    #[test]
    fn dispatch_retry_to_earlier_implementer() {
        let kinds = [
            RoleKind::Orchestrator,
            RoleKind::Implementer,
            RoleKind::Validator,
        ];
        assert_eq!(
            check_dispatch(1, Some(2), &kinds).unwrap(),
            DispatchKind::Retry
        );
    }

    #[test]
    fn dispatch_to_orchestrator_rejected() {
        let kinds = [
            RoleKind::Orchestrator,
            RoleKind::Implementer,
            RoleKind::Validator,
        ];
        let err_from_start = check_dispatch(0, None, &kinds).unwrap_err();
        assert!(matches!(
            err_from_start,
            Error::Engine { step_number: 0, .. }
        ));

        let err_after_stage = check_dispatch(0, Some(1), &kinds).unwrap_err();
        assert!(matches!(
            err_after_stage,
            Error::Engine { step_number: 0, .. }
        ));
    }

    #[test]
    fn dispatch_retry_to_validator_rejected() {
        let kinds = [
            RoleKind::Orchestrator,
            RoleKind::Implementer,
            RoleKind::Validator,
            RoleKind::Implementer,
        ];
        let err = check_dispatch(2, Some(2), &kinds).unwrap_err();
        assert!(matches!(err, Error::Engine { step_number: 0, .. }));

        let err_later = check_dispatch(2, Some(3), &kinds).unwrap_err();
        assert!(matches!(err_later, Error::Engine { step_number: 0, .. }));
    }

    #[test]
    fn dispatch_out_of_range_rejected() {
        let kinds = [
            RoleKind::Orchestrator,
            RoleKind::Implementer,
            RoleKind::Validator,
        ];
        let err_at_len = check_dispatch(3, Some(2), &kinds).unwrap_err();
        assert!(matches!(err_at_len, Error::Engine { step_number: 0, .. }));

        let err_beyond = check_dispatch(99, None, &kinds).unwrap_err();
        assert!(matches!(err_beyond, Error::Engine { step_number: 0, .. }));
    }

    #[test]
    fn pass_rule_all_validators_confirmed() {
        let history = vec![
            StageTurnRecord {
                stage_index: 1,
                kind: RoleKind::Implementer,
                expected_agents: vec!["coder".into()],
                statuses: vec![("coder".into(), ReportStatus::Complete)],
            },
            StageTurnRecord {
                stage_index: 2,
                kind: RoleKind::Validator,
                expected_agents: vec!["val-1".into(), "val-2".into()],
                statuses: vec![
                    ("val-1".into(), ReportStatus::Confirmed),
                    ("val-2".into(), ReportStatus::Confirmed),
                ],
            },
        ];
        assert!(agents_pass_rule(&history, true).is_ok());
    }

    #[test]
    fn pass_rule_one_denied_fails() {
        let history = vec![
            StageTurnRecord {
                stage_index: 1,
                kind: RoleKind::Implementer,
                expected_agents: vec!["coder".into()],
                statuses: vec![("coder".into(), ReportStatus::Complete)],
            },
            StageTurnRecord {
                stage_index: 2,
                kind: RoleKind::Validator,
                expected_agents: vec!["val-1".into(), "val-2".into()],
                statuses: vec![
                    ("val-1".into(), ReportStatus::Confirmed),
                    ("val-2".into(), ReportStatus::Denied),
                ],
            },
        ];
        let err = agents_pass_rule(&history, true).unwrap_err();
        assert!(err.contains("val-2"));
    }

    #[test]
    fn pass_rule_missing_validator_report_fails() {
        let history = vec![
            StageTurnRecord {
                stage_index: 1,
                kind: RoleKind::Implementer,
                expected_agents: vec!["coder".into()],
                statuses: vec![("coder".into(), ReportStatus::Complete)],
            },
            StageTurnRecord {
                stage_index: 2,
                kind: RoleKind::Validator,
                expected_agents: vec!["val-1".into(), "val-2".into()],
                statuses: vec![("val-1".into(), ReportStatus::Confirmed)],
            },
        ];
        let err = agents_pass_rule(&history, true).unwrap_err();
        assert!(err.contains("val-2"));
    }

    #[test]
    fn pass_rule_implementer_after_validator_fails() {
        let history = vec![
            StageTurnRecord {
                stage_index: 1,
                kind: RoleKind::Implementer,
                expected_agents: vec!["coder".into()],
                statuses: vec![("coder".into(), ReportStatus::Complete)],
            },
            StageTurnRecord {
                stage_index: 2,
                kind: RoleKind::Validator,
                expected_agents: vec!["val-1".into()],
                statuses: vec![("val-1".into(), ReportStatus::Confirmed)],
            },
            StageTurnRecord {
                stage_index: 1,
                kind: RoleKind::Implementer,
                expected_agents: vec!["coder".into()],
                statuses: vec![("coder".into(), ReportStatus::Complete)],
            },
        ];
        let err = agents_pass_rule(&history, true).unwrap_err();
        assert!(err.contains("implementer"));
    }

    #[test]
    fn pass_rule_gate_failed_fails() {
        let history = vec![
            StageTurnRecord {
                stage_index: 1,
                kind: RoleKind::Implementer,
                expected_agents: vec!["coder".into()],
                statuses: vec![("coder".into(), ReportStatus::Complete)],
            },
            StageTurnRecord {
                stage_index: 2,
                kind: RoleKind::Validator,
                expected_agents: vec!["val-1".into()],
                statuses: vec![("val-1".into(), ReportStatus::Confirmed)],
            },
        ];
        let err = agents_pass_rule(&history, false).unwrap_err();
        assert!(err.contains("gate"));
    }

    #[test]
    fn pass_rule_no_validator_stage_fails() {
        let history = vec![StageTurnRecord {
            stage_index: 1,
            kind: RoleKind::Implementer,
            expected_agents: vec!["coder".into()],
            statuses: vec![("coder".into(), ReportStatus::Complete)],
        }];
        let err = agents_pass_rule(&history, true).unwrap_err();
        assert!(err.contains("validator"));
    }

    #[tokio::test]
    async fn new_rejects_config_invalid_for_run() {
        let dir = tempfile::tempdir().unwrap();
        let bad_ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &[]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let err = match WorkflowEngine::new(bad_ctx) {
            Ok(_) => panic!("expected invalid config to fail"),
            Err(err) => err,
        };
        assert!(matches!(err, Error::Validation { .. }));

        let ok_ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let engine = WorkflowEngine::new(ok_ctx).unwrap();
        let _rx = engine.subscribe();
        let tx = engine.operator_sender();
        tx.send(OperatorDecision::Approve).await.unwrap();
        let run_err = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap_err();
        assert!(matches!(run_err, Error::Agent { .. }));
    }

    #[tokio::test]
    async fn run_mode_passes_one_step_and_stops() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let checkpoints = ctx.checkpoints.clone();
        let engine = WorkflowEngine::new(ctx).unwrap();
        let mut events_rx = engine.subscribe();

        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Passed);
        assert_eq!(state.step_statuses[1], StepStatus::Pending);
        assert_eq!(state.step_statuses[2], StepStatus::Pending);
        assert_eq!(state.steps_passed_this_run, 1);

        let mut saw_finished = false;
        while let Ok(ev) = events_rx.try_recv() {
            if ev == EngineEvent::RunFinished(RunOutcome::Completed { steps_passed: 1 }) {
                saw_finished = true;
            }
        }
        assert!(saw_finished);
    }

    #[tokio::test]
    async fn loop_cycles_three_passes_three() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.plan = ImplementationPlan::parse(
            "## Step 1: One\nBody 1\n## Step 2: Two\nBody 2\n## Step 3: Three\nBody 3\n## Step 4: Four\nBody 4\n",
            "## Step ",
        )
        .unwrap();

        let mock = attach_mock_driver(&mut ctx);
        for _ in 0..3 {
            script_passing_step(&mock, "orch", "imp", "val");
        }

        let checkpoints = ctx.checkpoints.clone();
        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    mode: Some(ExecutionMode::Loop),
                    cycles: Some(3),
                    start_step: None,
                    wait_for_operator: false,
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();

        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 3 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state.step_statuses,
            vec![
                StepStatus::Passed,
                StepStatus::Passed,
                StepStatus::Passed,
                StepStatus::Pending,
            ]
        );
        assert_eq!(state.steps_passed_this_run, 3);
    }

    #[tokio::test]
    async fn loop_cycles_zero_passes_all() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock = attach_mock_driver(&mut ctx);
        for _ in 0..3 {
            script_passing_step(&mock, "orch", "imp", "val");
        }

        let checkpoints = ctx.checkpoints.clone();
        let engine = WorkflowEngine::new(ctx).unwrap();
        let opts = RunOptions {
            mode: Some(ExecutionMode::Loop),
            cycles: Some(0),
            start_step: None,
            wait_for_operator: false,
        };

        let outcome = engine
            .run(opts.clone(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 3 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Passed, StepStatus::Passed, StepStatus::Passed]
        );

        let second_outcome = engine.run(opts, CancellationToken::new()).await.unwrap();
        assert_eq!(second_outcome, RunOutcome::NoPendingSteps);
    }

    #[tokio::test]
    async fn orchestrator_runs_between_every_stage_turn() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let stage_indices: Vec<usize> = mock.invocations().iter().map(|i| i.stage_index).collect();
        assert_eq!(stage_indices, vec![0, 1, 0, 2, 0]);
        for (idx, &stage_idx) in stage_indices.iter().enumerate() {
            if idx % 2 == 0 {
                assert_eq!(stage_idx, 0);
            } else {
                assert_ne!(stage_idx, 0);
            }
        }
    }

    #[tokio::test]
    async fn step_passed_while_validator_denied_is_violation() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Initial work")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate work")));
        mock.push("val", Ok(denied_report("Missing edge-case test")));
        // Premature StepPassed while validator denied -> protocol violation
        mock.push("orch", Ok(step_passed_report()));
        // Next orchestrator turn gets protocol violation note and dispatches back to stage 1
        mock.push("orch", Ok(dispatch_report(1, "imp", "Fix edge-case test")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Re-validate")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let orch_prompts: Vec<String> = mock
            .invocations()
            .into_iter()
            .filter(|inv| inv.stage_index == 0)
            .map(|inv| inv.user_prompt)
            .collect();
        assert_eq!(orch_prompts.len(), 6);
        assert!(orch_prompts[3].contains("protocol violation"));
    }

    #[tokio::test]
    async fn dispatch_skipping_stage_is_violation() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock = attach_mock_driver(&mut ctx);

        // Skipping stage 1 directly to stage 2 -> protocol violation
        mock.push("orch", Ok(dispatch_report(2, "val", "Skip implementer")));
        // Redo orchestrator turn properly
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let orch_prompts: Vec<String> = mock
            .invocations()
            .into_iter()
            .filter(|inv| inv.stage_index == 0)
            .map(|inv| inv.user_prompt)
            .collect();
        assert_eq!(orch_prompts.len(), 4);
        assert!(orch_prompts[1].contains("protocol violation"));

        // Second consecutive violation enters AwaitingOperator
        let dir2 = tempfile::tempdir().unwrap();
        let mut ctx2 = test_context(
            dir2.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock2 = attach_mock_driver(&mut ctx2);
        mock2.push("orch", Ok(dispatch_report(2, "val", "Skip 1")));
        mock2.push("orch", Ok(dispatch_report(2, "val", "Skip 2")));

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(
            outcome2,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));
    }

    #[tokio::test]
    async fn checkpoint_saved_after_every_round() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let checkpoints = ctx.checkpoints.clone();
        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let orch_turns = mock
            .invocations()
            .iter()
            .filter(|inv| inv.stage_index == 0)
            .count();
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.round, orch_turns);
        assert_eq!(state.round, 3);
    }

    #[tokio::test]
    async fn reports_stamped_with_step_hash_and_round() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let step1_hash = ctx.plan.steps[0].sha256_hex.clone();
        let checkpoints = ctx.checkpoints.clone();
        let stream = Arc::clone(&ctx.stream);
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let reports = checkpoints.load_reports_for_id("1", None).unwrap();
        assert_eq!(reports.len(), 5);
        for stamped in &reports {
            assert_eq!(stamped.step_number, 1);
            assert_eq!(stamped.plan_step_sha256, step1_hash);
        }

        let summary: Vec<(usize, usize, &str)> = reports
            .iter()
            .map(|r| (r.round, r.stage_index, r.agent_id.as_str()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (1, 0, "orch"),
                (1, 1, "imp"),
                (2, 0, "orch"),
                (2, 2, "val"),
                (3, 0, "orch"),
            ]
        );

        let saved_events = stream
            .recent(50)
            .unwrap()
            .into_iter()
            .filter(|ev| ev.kind == StreamEventKind::ReportSaved)
            .count();
        assert_eq!(saved_events, 5);
    }

    #[tokio::test]
    async fn stage_lease_closed_after_run() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let resources = Arc::clone(&ctx.resources);
        let agents = ctx.agents.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let lease = resources
            .begin_stage(uuid::Uuid::new_v4(), &agents, false, &[])
            .await
            .expect("fresh begin_stage after run must succeed");
        resources.end_stage(lease).await.unwrap();
    }

    #[tokio::test]
    async fn protocol_violation_variants_and_cli_driver_routing() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );

        // Configure implementer as AgentCli to verify DriverSet routing to cli driver
        ctx.agents[1].backend = AgentBackend::AgentCli {
            image: "test-cli:1.0.0".to_string(),
            command: vec!["run".to_string()],
            workspace_mount: crate::config::WorkspaceMount::ReadOnly,
            memory_limit_mb: 512,
            timeout_secs: 30,
            keychain_service: None,
            keychain_account: None,
            secret_env: None,
            cargo_cache_dir: None,
        };

        let chat_mock = Arc::new(MockAgentDriver::new());
        let cli_mock = Arc::new(MockAgentDriver::new());
        ctx.drivers = DriverSet {
            chat: Arc::clone(&chat_mock) as Arc<dyn AgentDriver>,
            cli: Arc::clone(&cli_mock) as Arc<dyn AgentDriver>,
        };

        // Round 1: orchestrator returns Error::Report -> violation 1
        chat_mock.push(
            "orch",
            Err(Error::Report {
                message: "malformed JSON".to_string(),
            }),
        );
        // Round 2: orchestrator dispatches to stage 1 and stage 1 completes (resets consecutive_violations)
        chat_mock.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "Dispatch with write scope".to_string(),
                target_stage: Some(1),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "imp".to_string(),
                    instructions: "Implement".to_string(),
                    write_scope: vec!["src".to_string()],
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        cli_mock.push("imp", Ok(complete_report()));
        // Round 3: orchestrator dispatches to stage 2 with an unknown target_agent_id -> violation 1
        chat_mock.push("orch", Ok(dispatch_report(2, "ghost-agent", "Validate")));
        // Round 4: orchestrator dispatches to stage 2 and validator denies (resets consecutive_violations)
        chat_mock.push("orch", Ok(dispatch_report(2, "val", "Validate")));
        chat_mock.push("val", Ok(denied_report("Needs fix")));
        // Round 5: orchestrator retries stage 1, stage agent returns Error::Report -> violation 1
        chat_mock.push("orch", Ok(dispatch_report(1, "imp", "Retry implement")));
        cli_mock.push(
            "imp",
            Err(Error::Report {
                message: "invalid report.toml".to_string(),
            }),
        );
        // Round 6: orchestrator retries stage 1, stage agent succeeds (resets consecutive_violations)
        chat_mock.push("orch", Ok(dispatch_report(1, "imp", "Implement cleanly")));
        cli_mock.push("imp", Ok(complete_report()));
        // Round 7: orchestrator dispatches to stage 2, validator confirms
        chat_mock.push("orch", Ok(dispatch_report(2, "val", "Re-validate")));
        chat_mock.push("val", Ok(confirmed_report()));
        // Round 8: StepPassed
        chat_mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    mode: None,
                    cycles: None,
                    start_step: Some("1".into()),
                    wait_for_operator: false,
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });
        assert_eq!(cli_mock.invocations().len(), 3);
        assert_eq!(
            cli_mock.invocations()[0].write_scope.prefixes(),
            &["src".to_string()]
        );

        // Two consecutive stage Error::Report violations enter AwaitingOperator
        let dir2 = tempfile::tempdir().unwrap();
        let mut ctx2 = test_context(
            dir2.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock2 = attach_mock_driver(&mut ctx2);
        mock2.push("orch", Ok(dispatch_report(1, "imp", "Attempt 1")));
        mock2.push(
            "imp",
            Err(Error::Report {
                message: "bad report 1".to_string(),
            }),
        );
        mock2.push("orch", Ok(dispatch_report(1, "imp", "Attempt 2")));
        mock2.push(
            "imp",
            Err(Error::Report {
                message: "bad report 2".to_string(),
            }),
        );

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(
            outcome2,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));
    }

    #[tokio::test]
    async fn deny_revise_confirm_passes() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Initial implement")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Initial validate")));
        mock.push("val", Ok(denied_report("Missing test")));
        mock.push(
            "orch",
            Ok(dispatch_report(1, "imp", "Revise implementation")),
        );
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Re-validate")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Passed);
        assert_eq!(state.retry_count, 1);
    }

    #[tokio::test]
    async fn retries_exhausted_defer_policy_defers_step() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.max_step_retries = 1;
        ctx.project.on_retries_exhausted = crate::config::RetriesExhausted::Defer;
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Attempt 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate 1")));
        mock.push("val", Ok(denied_report("Denial 1")));
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate 2")));
        mock.push("val", Ok(denied_report("Denial 2")));
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 2")));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::Deferred {
                step_number: 1,
                reason: "max step retries (1) exhausted".to_string(),
            }
        );
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Deferred);
        assert_eq!(state.steps_deferred_this_run, 1);
    }

    #[tokio::test]
    async fn start_hook_defer_failure_defers_step() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_start = Some(crate::config::HookConfig {
            tool: "git:check".to_string(),
            on_failure: HookFailure::Defer,
            args: Default::default(),
        });
        let mut gk = McpGatekeeper::new();
        gk.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "check",
                serde_json::json!({ "isError": true, "content": [{ "type": "text", "text": "PRE_GATE failed" }] }),
            )),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::Deferred {
                step_number: 1,
                reason: "hook step_start failed: PRE_GATE failed".to_string(),
            }
        );
        assert!(mock.invocations().is_empty());
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Deferred);
    }

    #[tokio::test]
    async fn loop_mode_defers_each_step_and_completes() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_start = Some(crate::config::HookConfig {
            tool: "git:check".to_string(),
            on_failure: HookFailure::Defer,
            args: Default::default(),
        });
        let mut gk = McpGatekeeper::new();
        gk.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "check",
                serde_json::json!({ "isError": true, "content": [{ "type": "text", "text": "PRE_GATE failed" }] }),
            )),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);
        let checkpoints = ctx.checkpoints.clone();
        let _mock = attach_mock_driver(&mut ctx);

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    mode: Some(ExecutionMode::Loop),
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::Deferred {
                step_number: 3,
                reason: "hook step_start failed: PRE_GATE failed".to_string(),
            }
        );
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.phase, EnginePhase::Done);
        assert_eq!(
            state.step_statuses,
            vec![
                StepStatus::Deferred,
                StepStatus::Deferred,
                StepStatus::Deferred
            ]
        );
        assert_eq!(state.steps_deferred_this_run, 3);
    }

    #[tokio::test]
    async fn loop_mode_stops_at_defer_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_start = Some(crate::config::HookConfig {
            tool: "git:check".to_string(),
            on_failure: HookFailure::Defer,
            args: Default::default(),
        });
        ctx.project.limits.max_deferred_steps = 1;
        let mut gk = McpGatekeeper::new();
        gk.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "check",
                serde_json::json!({ "isError": true, "content": [{ "type": "text", "text": "PRE_GATE failed" }] }),
            )),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);
        let checkpoints = ctx.checkpoints.clone();
        let _mock = attach_mock_driver(&mut ctx);

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    mode: Some(ExecutionMode::Loop),
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::DeferLimitReached {
                deferred: 2,
                limit: 1,
            }
        );
        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state.step_statuses,
            vec![
                StepStatus::Deferred,
                StepStatus::Deferred,
                StepStatus::Pending
            ]
        );
    }

    #[tokio::test]
    async fn retries_exhausted_awaits_operator() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.max_step_retries = 1;
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Attempt 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate 1")));
        mock.push("val", Ok(denied_report("Denial 1")));
        // Retry 1 (allowed, retry_count == 1 <= max_step_retries)
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate 2")));
        mock.push("val", Ok(denied_report("Denial 2")));
        // Retry 2 (exceeds max_step_retries == 1 -> AwaitingOperator)
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 2")));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(
            outcome,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(state.phase, EnginePhase::AwaitingOperator);
        assert!(state.awaiting_reason.is_some());
        assert_eq!(state.retry_count, 2);
    }

    #[test]
    fn retries_exhausted_reason_names_last_failure() {
        assert_eq!(
            retries_exhausted_reason(2, &[]),
            "max step retries (2) exhausted"
        );
        assert_eq!(
            retries_exhausted_reason(2, &["   ".to_string()]),
            "max step retries (2) exhausted"
        );
        assert_eq!(
            retries_exhausted_reason(
                2,
                &[
                    "first".to_string(),
                    "gate failed:\n  phased:step_check\tFAIL".to_string(),
                ],
            ),
            "max step retries (2) exhausted; last failure: gate failed: phased:step_check FAIL"
        );

        let long = retries_exhausted_reason(1, &["x".repeat(400)]);
        let prefix = "max step retries (1) exhausted; last failure: ";
        assert!(long.starts_with(prefix));
        assert!(long.ends_with('…'));
        let tail = long.strip_prefix(prefix).unwrap();
        assert_eq!(tail.chars().count(), ESCALATION_NOTE_MAX_CHARS);
    }

    #[tokio::test]
    async fn escalate_awaits_operator_headless() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push(
            "orch",
            Ok(escalate_report("Requirement conflict in step 1")),
        );

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "Requirement conflict in step 1".to_string(),
            }
        );

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(state.phase, EnginePhase::AwaitingOperator);
        assert_eq!(
            state.awaiting_reason.as_deref(),
            Some("Requirement conflict in step 1")
        );
    }

    #[tokio::test]
    async fn stored_approve_resumes_after_escalation() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        // First run: denial -> retry (retry_count = 1) -> Escalate -> AwaitingOperator
        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate")));
        mock.push("val", Ok(denied_report("Needs clarification")));
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(escalate_report("Need operator decision")));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let first_outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(
            first_outcome,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        let mut saved = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(saved.retry_count, 1);
        assert_eq!(saved.step_statuses[0], StepStatus::AwaitingOperator);
        saved.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&saved).unwrap();

        let invocations_before = mock.invocations().len();

        // Second run: stored Approve resets retry_count to 0 and runs orchestrator turn
        mock.push(
            "orch",
            Ok(dispatch_report(2, "val", "Validate after approve")),
        );
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let second_outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(second_outcome, RunOutcome::Completed { steps_passed: 1 });
        assert!(mock.invocations().len() > invocations_before);
        assert_eq!(mock.invocations()[invocations_before].stage_index, 0);

        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.retry_count, 0);
        assert_eq!(final_state.operator_decision, None);
        assert_eq!(final_state.step_statuses[0], StepStatus::Passed);

        // Also verify stored Reject after escalation resets retry_count to 0 and feeds feedback note,
        // and stored Approve in GateAndOperator mode passes the step on resume.
        let dir2 = tempfile::tempdir().unwrap();
        let mut ctx2 = test_context(
            dir2.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
            ],
        );
        let cp2 = ctx2.checkpoints.clone();
        let mock2 = attach_mock_driver(&mut ctx2);
        mock2.push("orch", Ok(escalate_report("Escalated in 2-stage")));

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let out_esc = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(out_esc, RunOutcome::AwaitingOperator { .. }));

        let mut st2 = cp2.load_state().unwrap().unwrap();
        st2.retry_count = 2;
        st2.operator_decision = Some(OperatorDecision::Reject {
            feedback: "try approach B".to_string(),
        });
        cp2.save_state(&st2).unwrap();

        mock2.push("orch", Ok(dispatch_report(1, "imp", "Implement B")));
        mock2.push("imp", Ok(complete_report()));
        mock2.push("orch", Ok(step_passed_report()));

        let out_gate = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(out_gate, RunOutcome::AwaitingOperator { .. }));
        assert!(
            mock2.invocations()[1]
                .user_prompt
                .contains("try approach B")
        );

        let mut st3 = cp2.load_state().unwrap().unwrap();
        assert_eq!(st3.retry_count, 0);
        st3.operator_decision = Some(OperatorDecision::Approve);
        cp2.save_state(&st3).unwrap();

        let out_done = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out_done, RunOutcome::Completed { steps_passed: 1 });

        // Verify that in Agents mode, escalating with PASS_CHECK_AWAITING_REASON after a validator
        // denial cannot spoof AwaitingContext::PassCheck on resume and still enforces validator confirmation.
        let dir3 = tempfile::tempdir().unwrap();
        let mut ctx3 = test_context(
            dir3.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let cp3 = ctx3.checkpoints.clone();
        let mock3 = attach_mock_driver(&mut ctx3);
        mock3.push("orch", Ok(dispatch_report(1, "imp", "Implement")));
        mock3.push("imp", Ok(complete_report()));
        mock3.push("orch", Ok(dispatch_report(2, "val", "Validate")));
        mock3.push("val", Ok(denied_report("Still broken")));
        mock3.push(
            "orch",
            Ok(escalate_report(super::PASS_CHECK_AWAITING_REASON)),
        );

        let engine3 = WorkflowEngine::new(ctx3).unwrap();
        let out3_esc = engine3
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(out3_esc, RunOutcome::AwaitingOperator { .. }));

        let mut st3_res = cp3.load_state().unwrap().unwrap();
        st3_res.operator_decision = Some(OperatorDecision::Approve);
        cp3.save_state(&st3_res).unwrap();

        // Premature StepPassed after resume is rejected because reconstructed history has Denied
        mock3.push("orch", Ok(step_passed_report()));
        mock3.push("orch", Ok(dispatch_report(1, "imp", "Fix after denial")));
        mock3.push("imp", Ok(complete_report()));
        mock3.push("orch", Ok(dispatch_report(2, "val", "Re-validate")));
        mock3.push("val", Ok(confirmed_report()));
        mock3.push("orch", Ok(step_passed_report()));

        let out3_done = engine3
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(out3_done, RunOutcome::Completed { steps_passed: 1 });
        assert_eq!(cp3.load_state().unwrap().unwrap().retry_count, 1);
    }

    #[tokio::test]
    async fn gate_failure_blocks_pass() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.gate_tools = vec!["cargo:test".to_string(), "cargo:clippy".to_string()];

        let transport = Arc::new(
            MockMcpTransport::new("cargo")
                .with_failing_tool("test", "assertion failed in unit test")
                .with_tool(
                    "clippy",
                    serde_json::json!({ "content": [{ "type": "text", "text": "clean" }] }),
                ),
        );
        let mut gk = McpGatekeeper::new();
        gk.register("cargo", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let stream = Arc::clone(&ctx.stream);
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate")));
        mock.push("val", Ok(confirmed_report()));
        // StepPassed triggers gate -> first gate tool fails -> stops at first failure and returns to orchestrator with gate note
        mock.push("orch", Ok(step_passed_report()));
        mock.push(
            "orch",
            Ok(escalate_report("Gate failed; awaiting operator")),
        );

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(
            outcome,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        // Stopped at the first failure: cargo:clippy was never called
        assert_eq!(transport.calls().len(), 1);
        assert_eq!(transport.calls()[0].0, "test");

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_ne!(state.step_statuses[0], StepStatus::Passed);

        let orch_prompts: Vec<String> = mock
            .invocations()
            .into_iter()
            .filter(|inv| inv.stage_index == 0)
            .map(|inv| inv.user_prompt)
            .collect();
        assert_eq!(orch_prompts.len(), 4);
        assert!(orch_prompts[3].contains("gate"));
        assert!(orch_prompts[3].contains("assertion failed in unit test"));

        let gate_events: Vec<_> = stream
            .recent(50)
            .unwrap()
            .into_iter()
            .filter(|ev| ev.kind == StreamEventKind::GateResult)
            .collect();
        assert_eq!(gate_events.len(), 1);
        assert!(gate_events[0].text.contains("cargo:test"));

        // Also verify isError=true gate result in GateAndOperator mode blocks pass and increments retry on Retry dispatch
        let dir2 = tempfile::tempdir().unwrap();
        let mut ctx2 = test_context(
            dir2.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
            ],
        );
        ctx2.project.gate_tools = vec!["cargo:lint".to_string()];
        let mut gk2 = McpGatekeeper::new();
        gk2.register(
            "cargo",
            Arc::new(MockMcpTransport::new("cargo").with_tool(
                "lint",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "unused variable" }]
                }),
            )),
            Vec::new(),
        );
        ctx2.gatekeeper = Arc::new(gk2);
        let cp2 = ctx2.checkpoints.clone();
        let mock2 = attach_mock_driver(&mut ctx2);
        mock2.push("orch", Ok(dispatch_report(1, "imp", "Implement")));
        mock2.push("imp", Ok(complete_report()));
        mock2.push("orch", Ok(step_passed_report()));
        mock2.push("orch", Ok(dispatch_report(1, "imp", "Fix lint")));
        mock2.push("imp", Ok(complete_report()));
        mock2.push("orch", Ok(escalate_report("Stop after retry")));

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let _ = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        let st2 = cp2.load_state().unwrap().unwrap();
        assert_eq!(st2.retry_count, 1);
    }

    #[tokio::test]
    async fn gate_and_operator_approve_passes() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
            ],
        );
        ctx.project.gate_tools = vec!["cargo:check".to_string()];

        let mut gk = McpGatekeeper::new();
        gk.register(
            "cargo",
            Arc::new(MockMcpTransport::new("cargo").with_tool(
                "check",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "ok" }]
                }),
            )),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement step")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = Arc::new(WorkflowEngine::new(ctx).unwrap());
        let mut events_rx = engine.subscribe();
        let op_tx = engine.operator_sender();
        let run_handle = {
            let engine = Arc::clone(&engine);
            tokio::spawn(async move {
                engine
                    .run(
                        RunOptions {
                            wait_for_operator: true,
                            ..Default::default()
                        },
                        CancellationToken::new(),
                    )
                    .await
            })
        };

        loop {
            if let EngineEvent::AwaitingOperator { .. } = events_rx.recv().await.unwrap() {
                break;
            }
        }
        op_tx.send(OperatorDecision::Approve).await.unwrap();

        let outcome = run_handle.await.unwrap().unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Passed);
    }

    #[tokio::test]
    async fn gate_and_operator_reject_feeds_feedback() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
            ],
        );
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Initial work")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(step_passed_report()));
        // After operator Reject { feedback: "fix the README" }, orchestrator runs again
        mock.push("orch", Ok(dispatch_report(1, "imp", "Update README")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = Arc::new(WorkflowEngine::new(ctx).unwrap());
        let mut events_rx = engine.subscribe();
        let tx = engine.operator_sender();
        let run_handle = {
            let engine = Arc::clone(&engine);
            tokio::spawn(async move {
                engine
                    .run(
                        RunOptions {
                            wait_for_operator: true,
                            ..Default::default()
                        },
                        CancellationToken::new(),
                    )
                    .await
            })
        };

        loop {
            if let EngineEvent::AwaitingOperator { .. } = events_rx.recv().await.unwrap() {
                break;
            }
        }
        tx.send(OperatorDecision::Reject {
            feedback: "fix the README".to_string(),
        })
        .await
        .unwrap();

        loop {
            if let EngineEvent::AwaitingOperator { .. } = events_rx.recv().await.unwrap() {
                break;
            }
        }
        tx.send(OperatorDecision::Approve).await.unwrap();

        let outcome = run_handle.await.unwrap().unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let orch_prompts: Vec<String> = mock
            .invocations()
            .into_iter()
            .filter(|inv| inv.stage_index == 0)
            .map(|inv| inv.user_prompt)
            .collect();
        assert_eq!(orch_prompts.len(), 4);
        assert!(orch_prompts[2].contains("fix the README"));

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.retry_count, 1);
        assert_eq!(state.step_statuses[0], StepStatus::Passed);
    }

    #[tokio::test]
    async fn protocol_violation_twice_awaits_operator() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(2, "val", "Violation 1")));
        mock.push("orch", Ok(dispatch_report(2, "val", "Violation 2")));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        match outcome {
            RunOutcome::AwaitingOperator {
                step_number,
                reason,
            } => {
                assert_eq!(step_number, 1);
                assert!(reason.contains("protocol violation"));
            }
            other => panic!("expected AwaitingOperator, got {other:?}"),
        }

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(state.phase, EnginePhase::AwaitingOperator);
    }

    #[tokio::test]
    async fn retry_without_denial_counts() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.max_step_retries = 1;
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Attempt 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 2")));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(state.retry_count, 2);
    }

    #[tokio::test]
    async fn repeated_failed_gate_without_work_awaits_operator() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.gate_tools = vec!["cargo:test".to_string()];

        let mut gk = McpGatekeeper::new();
        gk.register(
            "cargo",
            Arc::new(MockMcpTransport::new("cargo").with_failing_tool("test", "unit test failure")),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));
        mock.push("orch", Ok(step_passed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        match outcome {
            RunOutcome::AwaitingOperator {
                step_number,
                reason,
            } => {
                assert_eq!(step_number, 1);
                assert!(reason.contains("without new work"));
            }
            other => panic!("expected AwaitingOperator, got {other:?}"),
        }

        let orch_prompts: Vec<String> = mock
            .invocations()
            .into_iter()
            .filter(|inv| inv.stage_index == 0)
            .map(|inv| inv.user_prompt)
            .collect();
        assert_eq!(orch_prompts.len(), 5);
        assert!(orch_prompts[4].contains("without new work"));

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);

        // Also cover GateAndOperator repeated failed gate without new work
        let dir2 = tempfile::tempdir().unwrap();
        let mut ctx2 = test_context(
            dir2.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
            ],
        );
        ctx2.project.gate_tools = vec!["cargo:test".to_string()];
        let mut gk2 = McpGatekeeper::new();
        gk2.register(
            "cargo",
            Arc::new(MockMcpTransport::new("cargo").with_failing_tool("test", "unit test failure")),
            Vec::new(),
        );
        ctx2.gatekeeper = Arc::new(gk2);
        let mock2 = attach_mock_driver(&mut ctx2);
        mock2.push("orch", Ok(dispatch_report(1, "imp", "Implement")));
        mock2.push("imp", Ok(complete_report()));
        mock2.push("orch", Ok(step_passed_report()));
        mock2.push("orch", Ok(step_passed_report()));
        mock2.push("orch", Ok(step_passed_report()));

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome2,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));
    }

    #[tokio::test]
    async fn hook_args_contain_orrery_object() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_start = Some(HookConfig {
            tool: "git:status".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });

        let transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "status",
            serde_json::json!({
                "content": [{ "type": "text", "text": "clean tree" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let expected_step_hash = ctx.plan.steps[0].sha256_hex.clone();
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "status");

        let orrery_obj = calls[0]
            .1
            .get("orrery")
            .and_then(|v| v.as_object())
            .unwrap();
        assert_eq!(orrery_obj.len(), 7);
        assert_eq!(
            orrery_obj.get("project_name").and_then(|v| v.as_str()),
            Some("test-project")
        );
        assert_eq!(
            orrery_obj.get("run_id").and_then(|v| v.as_str()),
            Some(state.run_id.to_string().as_str())
        );
        assert_eq!(
            orrery_obj.get("step_number").and_then(|v| v.as_u64()),
            Some(1)
        );
        assert_eq!(
            orrery_obj.get("step_id").and_then(|v| v.as_str()),
            Some("1")
        );
        assert!(!orrery_obj.contains_key("item_id"));
        assert_eq!(
            orrery_obj.get("step_title").and_then(|v| v.as_str()),
            Some("1: First")
        );
        assert_eq!(
            orrery_obj.get("plan_step_sha256").and_then(|v| v.as_str()),
            Some(expected_step_hash.as_str())
        );
        assert_eq!(
            orrery_obj.get("event").and_then(|v| v.as_str()),
            Some("step_start")
        );

        assert_eq!(state.hook_results.len(), 1);
        assert_eq!(state.hook_results[0].event, HookEvent::StepStart);
        assert_eq!(state.hook_results[0].step_number, 1);
        assert_eq!(state.hook_results[0].tool, "git:status");
        assert!(state.hook_results[0].success);
        assert_eq!(state.hook_results[0].output, "clean tree");
    }

    #[tokio::test]
    async fn step_retry_hook_runs_before_each_retry() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_retry = Some(HookConfig {
            tool: "git:reset".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });

        let transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "reset",
            serde_json::json!({
                "content": [{ "type": "text", "text": "reset ok" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        // Initial pass attempt -> denied
        mock.push("orch", Ok(dispatch_report(1, "imp", "Attempt 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate 1")));
        mock.push("val", Ok(denied_report("Denial 1")));
        // Retry 1 -> denied
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate 2")));
        mock.push("val", Ok(denied_report("Denial 2")));
        // Retry 2 -> confirmed -> pass
        mock.push("orch", Ok(dispatch_report(1, "imp", "Retry 2")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate 3")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let mut events_rx = engine.subscribe();

        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let calls = transport.calls();
        assert_eq!(calls.len(), 2);
        for (name, args) in &calls {
            assert_eq!(name, "reset");
            assert_eq!(args["orrery"]["event"], "step_retry");
        }

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.hook_results.len(), 2);
        assert_eq!(state.hook_results[0].event, HookEvent::StepRetry);
        assert_eq!(state.hook_results[1].event, HookEvent::StepRetry);

        // Verify each retry hook ran before the retried stage's invocation
        let reports = checkpoints.load_reports_for_id("1", None).unwrap();
        let retry1_stage_report = reports
            .iter()
            .find(|r| r.round == 3 && r.stage_index == 1)
            .unwrap();
        let retry2_stage_report = reports
            .iter()
            .find(|r| r.round == 5 && r.stage_index == 1)
            .unwrap();
        assert!(state.hook_results[0].recorded_at <= retry1_stage_report.recorded_at);
        assert!(state.hook_results[1].recorded_at <= retry2_stage_report.recorded_at);

        let mut phases = Vec::new();
        while let Ok(ev) = events_rx.try_recv() {
            if let EngineEvent::PhaseChanged(phase) = ev {
                phases.push(phase);
            }
        }
        let hook_positions: Vec<usize> = phases
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| (p == EnginePhase::Hook).then_some(i))
            .collect();
        assert_eq!(hook_positions.len(), 2);
        for pos in hook_positions {
            assert_eq!(phases.get(pos + 1), Some(&EnginePhase::StageTurn));
        }
    }

    #[tokio::test]
    async fn step_pass_hook_runs_after_pass() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:tag".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });

        let transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "tag",
            serde_json::json!({
                "content": [{ "type": "text", "text": "tagged step-1" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let mut events_rx = engine.subscribe();

        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "tag");
        assert_eq!(calls[0].1["orrery"]["event"], "step_pass");

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Passed);
        assert_eq!(state.hook_results.len(), 1);
        assert_eq!(state.hook_results[0].event, HookEvent::StepPass);
        assert!(state.hook_results[0].success);

        let mut events = Vec::new();
        while let Ok(ev) = events_rx.try_recv() {
            events.push(ev);
        }
        let passed_idx = events
            .iter()
            .position(|ev| {
                *ev == EngineEvent::StepStatusChanged {
                    step_number: 1,
                    status: StepStatus::Passed,
                }
            })
            .expect("StepStatusChanged(Passed) event must be emitted");
        let hook_idx = events
            .iter()
            .position(|ev| *ev == EngineEvent::PhaseChanged(EnginePhase::Hook))
            .expect("PhaseChanged(Hook) event must be emitted");
        let done_idx = events
            .iter()
            .position(|ev| *ev == EngineEvent::PhaseChanged(EnginePhase::Done))
            .expect("PhaseChanged(Done) event must be emitted");
        assert!(hook_idx < passed_idx);
        assert!(passed_idx < done_idx);
    }

    #[tokio::test]
    async fn halt_hook_failure_awaits_operator() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_start = Some(HookConfig {
            tool: "git:check".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        ctx.project.hooks.on_halt = Some(HookConfig {
            tool: "git:notify_halt".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });

        let transport = Arc::new(
            MockMcpTransport::new("git")
                .with_failing_tool("check", "uncommitted changes")
                .with_tool(
                    "notify_halt",
                    serde_json::json!({
                        "content": [{ "type": "text", "text": "halt notified" }]
                    }),
                ),
        );
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "hook step_start failed".to_string(),
            }
        );
        assert!(mock.invocations().is_empty());

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(state.phase, EnginePhase::AwaitingOperator);
        assert_eq!(
            state.awaiting_reason.as_deref(),
            Some("hook step_start failed")
        );
        assert_eq!(state.hook_results.len(), 2);
        assert_eq!(state.hook_results[0].event, HookEvent::StepStart);
        assert!(!state.hook_results[0].success);
        assert_eq!(state.hook_results[1].event, HookEvent::Halt);
        assert!(state.hook_results[1].success);

        // Also cover isError=true hook failure on step_retry and step_pass with HookFailure::Halt
        let dir2 = tempfile::tempdir().unwrap();
        let mut ctx2 = test_context(
            dir2.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx2.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let mut gk2 = McpGatekeeper::new();
        gk2.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "nothing to commit" }]
                }),
            )),
            Vec::new(),
        );
        ctx2.gatekeeper = Arc::new(gk2);
        let mock2 = attach_mock_driver(&mut ctx2);
        script_passing_step(&mock2, "orch", "imp", "val");

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            outcome2,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "hook step_pass failed".to_string(),
            }
        );
    }

    #[tokio::test]
    async fn warn_hook_failure_continues_with_notice() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_start = Some(HookConfig {
            tool: "git:notify".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });

        let mut gk = McpGatekeeper::new();
        gk.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_failing_tool("notify", "webhook offline")),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let stream = Arc::clone(&ctx.stream);
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Passed);
        assert_eq!(state.hook_results.len(), 1);
        assert_eq!(state.hook_results[0].event, HookEvent::StepStart);
        assert!(!state.hook_results[0].success);
        assert!(state.hook_results[0].output.contains("webhook offline"));

        let notices: Vec<_> = stream
            .recent(50)
            .unwrap()
            .into_iter()
            .filter(|ev| ev.kind == StreamEventKind::SystemNotice)
            .collect();
        assert_eq!(notices.len(), 1);
        assert!(notices[0].text.contains("step_start"));
        assert!(notices[0].text.contains("webhook offline"));
    }

    #[tokio::test]
    async fn hook_role_can_call_only_hook_tools() {
        let mut hooks = HooksConfig::default();
        hooks.set(
            HookEvent::StepPass,
            HookConfig {
                tool: "git:commit".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            },
        );
        let role = build_hook_role(&hooks);
        assert_eq!(role.role_id, "__orrery_hooks");
        assert!(McpGatekeeper::is_tool_allowed(&role, "git", "commit"));
        assert!(!McpGatekeeper::is_tool_allowed(&role, "git", "push"));

        let transport = Arc::new(
            MockMcpTransport::new("git")
                .with_tool(
                    "commit",
                    serde_json::json!({ "content": [{ "type": "text", "text": "committed" }] }),
                )
                .with_tool(
                    "push",
                    serde_json::json!({ "content": [{ "type": "text", "text": "pushed" }] }),
                ),
        );
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&transport) as _, Vec::new());

        let err = gk
            .execute_for_role(
                &role,
                &WriteScope::anywhere(),
                "git",
                "push",
                serde_json::json!({}),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Security { .. }));
        assert!(transport.calls().is_empty());

        let ok = gk
            .execute_for_role(
                &role,
                &WriteScope::anywhere(),
                "git",
                "commit",
                serde_json::json!({}),
            )
            .await
            .unwrap();
        assert_eq!(ok["content"][0]["text"], "committed");
        assert_eq!(transport.calls().len(), 1);
    }

    #[tokio::test]
    async fn hook_output_redacted_and_truncated() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );

        let secret = SecretValue::new("s3cr3t-hook-token-value-9999");
        ctx.stream.redactor().register(&secret).unwrap();

        // Build > 5,000 chars of output containing the registered secret and multi-byte UTF-8 chars
        let long_text = format!("token=s3cr3t-hook-token-value-9999; {}", "é".repeat(5_000));
        assert!(long_text.chars().count() > 5_000);

        ctx.project.hooks.on_step_start = Some(HookConfig {
            tool: "git:log".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });

        let mut gk = McpGatekeeper::new();
        gk.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "log",
                serde_json::json!({
                    "content": [{ "type": "text", "text": long_text }]
                }),
            )),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.hook_results.len(), 1);
        let stored_output = &state.hook_results[0].output;
        assert!(stored_output.contains("[REDACTED]"));
        assert!(!stored_output.contains("s3cr3t-hook-token-value-9999"));
        assert!(stored_output.len() <= 4096);
        assert!(stored_output.len() >= 4094);
    }

    fn set_max_concurrency(ctx: &mut EngineContext, max_concurrent_agents: usize) {
        ctx.project.max_concurrent_agents = max_concurrent_agents;
        ctx.resources = Arc::new(ResourceManager::new(
            Arc::new(MockContainerBackend::new()),
            Arc::new(MockInferenceControl::new()),
            ctx.project.inference.clone(),
            max_concurrent_agents,
            ctx.project_root.clone(),
        ));
    }

    fn mark_implementer_as_writer(ctx: &mut EngineContext) {
        ctx.servers.push(McpServerConfig {
            server_id: "fs".to_string(),
            transport: McpTransportConfig::Stdio {
                command: "fs-server".to_string(),
                args: Vec::new(),
            },
            write_tools: vec![WriteToolSpec {
                tool: "write_file".to_string(),
                path_args: vec!["path".to_string()],
            }],
        });
        if let Some(role) = ctx
            .roles
            .iter_mut()
            .find(|r| r.kind == RoleKind::Implementer)
        {
            role.allowed_mcp_tools.push("fs:write_file".to_string());
        }
    }

    fn dispatch_two_implementers(scope_a: Vec<String>, scope_b: Vec<String>) -> AgentReport {
        AgentReport {
            status: ReportStatus::Dispatch,
            summary: "Dispatching two implementers".to_string(),
            target_stage: Some(1),
            allocations: vec![
                SubtaskAllocation {
                    target_agent_id: "imp-1".to_string(),
                    instructions: "Implement part 1".to_string(),
                    write_scope: scope_a,
                },
                SubtaskAllocation {
                    target_agent_id: "imp-2".to_string(),
                    instructions: "Implement part 2".to_string(),
                    write_scope: scope_b,
                },
            ],
            feedback: None,
            artifacts: Vec::new(),
        }
    }

    #[tokio::test]
    async fn non_writer_stage_runs_in_parallel() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp-1", "imp-2"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        set_max_concurrency(&mut ctx, 2);

        let mock = attach_mock_driver(&mut ctx);
        mock.set_delay(Duration::from_millis(50));

        mock.push(
            "orch",
            Ok(dispatch_two_implementers(Vec::new(), Vec::new())),
        );
        mock.push("imp-1", Ok(complete_report()));
        mock.push("imp-2", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Verify step 1")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });
        assert_eq!(mock.max_in_flight(), 2);
    }

    #[tokio::test]
    async fn writer_stage_serialized_without_scopes() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp-1", "imp-2"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        set_max_concurrency(&mut ctx, 2);
        mark_implementer_as_writer(&mut ctx);

        let mock = attach_mock_driver(&mut ctx);
        mock.set_delay(Duration::from_millis(50));

        mock.push(
            "orch",
            Ok(dispatch_two_implementers(Vec::new(), Vec::new())),
        );
        mock.push("imp-1", Ok(complete_report()));
        mock.push("imp-2", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Verify step 1")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });
        assert_eq!(mock.max_in_flight(), 1);

        let invocations = mock.invocations();
        let imp1_inv = invocations
            .iter()
            .find(|inv| inv.agent.agent_id == "imp-1")
            .unwrap();
        assert_eq!(imp1_inv.write_scope, WriteScope::anywhere());
    }

    #[tokio::test]
    async fn writer_stage_parallel_with_disjoint_scopes() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp-1", "imp-2"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        set_max_concurrency(&mut ctx, 2);
        mark_implementer_as_writer(&mut ctx);

        let mock = attach_mock_driver(&mut ctx);
        mock.set_delay(Duration::from_millis(50));

        mock.push(
            "orch",
            Ok(dispatch_two_implementers(
                vec!["src/a.rs".to_string()],
                vec!["src/b.rs".to_string()],
            )),
        );
        mock.push("imp-1", Ok(complete_report()));
        mock.push("imp-2", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Verify step 1")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });
        assert_eq!(mock.max_in_flight(), 2);

        let invocations = mock.invocations();
        let imp1_inv = invocations
            .iter()
            .find(|inv| inv.agent.agent_id == "imp-1")
            .unwrap();
        let imp2_inv = invocations
            .iter()
            .find(|inv| inv.agent.agent_id == "imp-2")
            .unwrap();
        assert_eq!(
            imp1_inv.write_scope,
            WriteScope::new(vec!["src/a.rs".to_string()]).unwrap()
        );
        assert_eq!(
            imp2_inv.write_scope,
            WriteScope::new(vec!["src/b.rs".to_string()]).unwrap()
        );
    }

    #[tokio::test]
    async fn writer_stage_serialized_with_overlapping_scopes() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp-1", "imp-2"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        set_max_concurrency(&mut ctx, 2);
        mark_implementer_as_writer(&mut ctx);

        let mock = attach_mock_driver(&mut ctx);
        mock.set_delay(Duration::from_millis(50));

        mock.push(
            "orch",
            Ok(dispatch_two_implementers(
                vec!["src".to_string()],
                vec!["src/lib.rs".to_string()],
            )),
        );
        mock.push("imp-1", Ok(complete_report()));
        mock.push("imp-2", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Verify step 1")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });
        assert_eq!(mock.max_in_flight(), 1);
    }

    #[tokio::test]
    async fn validator_broadcast_runs_every_validator() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val-1", "val-2"]),
            ],
        );

        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock.push("imp", Ok(complete_report()));
        // Dispatch to validator stage with only 1 allocation (for val-1)
        mock.push(
            "orch",
            Ok(dispatch_report(2, "val-1", "Check broadcast instructions")),
        );
        mock.push("val-1", Ok(confirmed_report()));
        mock.push("val-2", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let invocations = mock.invocations();
        let val1_inv = invocations
            .iter()
            .find(|inv| inv.agent.agent_id == "val-1")
            .expect("val-1 should be invoked");
        let val2_inv = invocations
            .iter()
            .find(|inv| inv.agent.agent_id == "val-2")
            .expect("val-2 should be invoked via broadcast");
        assert!(
            val1_inv
                .user_prompt
                .contains("Check broadcast instructions")
        );
        assert!(
            val2_inv
                .user_prompt
                .contains("Check broadcast instructions")
        );
        assert_eq!(val1_inv.user_prompt, val2_inv.user_prompt);
    }

    #[tokio::test]
    async fn pass_requires_every_broadcast_validator() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val-1", "val-2"]),
            ],
        );

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock.push("imp", Ok(complete_report()));
        // Only allocate val-1; val-2 runs via broadcast and denies
        mock.push("orch", Ok(dispatch_report(2, "val-1", "Validate step 1")));
        mock.push("val-1", Ok(confirmed_report()));
        mock.push("val-2", Ok(denied_report("val-2 rejected")));
        // Orchestrator tries to pass -> protocol violation because val-2 denied
        mock.push("orch", Ok(step_passed_report()));
        // Orchestrator retries implementer, then both validators confirm
        mock.push(
            "orch",
            Ok(dispatch_report(1, "imp", "Fix issue from val-2")),
        );
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val-1", "Re-validate")));
        mock.push("val-1", Ok(confirmed_report()));
        mock.push("val-2", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Passed);
        assert_eq!(state.retry_count, 1);

        let orch_invocations: Vec<_> = mock
            .invocations()
            .into_iter()
            .filter(|inv| inv.agent.agent_id == "orch")
            .collect();
        // Round 4 orchestrator turn (after premature StepPassed in Round 3) must contain the violation note
        assert!(
            orch_invocations[3]
                .user_prompt
                .contains("protocol violation")
        );
        assert!(orch_invocations[3].user_prompt.contains("val-2"));
    }

    #[tokio::test]
    async fn duplicate_allocation_is_violation() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );

        let mock = attach_mock_driver(&mut ctx);

        // Round 1: orchestrator dispatches two allocations targeting the same implementer "imp"
        mock.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "Duplicate allocations for imp".to_string(),
                target_stage: Some(1),
                allocations: vec![
                    SubtaskAllocation {
                        target_agent_id: "imp".to_string(),
                        instructions: "Task A".to_string(),
                        write_scope: Vec::new(),
                    },
                    SubtaskAllocation {
                        target_agent_id: "imp".to_string(),
                        instructions: "Task B".to_string(),
                        write_scope: Vec::new(),
                    },
                ],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        // Round 2: orchestrator fixes its dispatch and completes the step
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let invocations = mock.invocations();
        // Invocations 0 and 1 are both "orch" (Round 1 and Round 2), proving "imp" had zero invocations in Round 1
        assert_eq!(invocations[0].agent.agent_id, "orch");
        assert_eq!(invocations[0].round, 1);
        assert_eq!(invocations[1].agent.agent_id, "orch");
        assert_eq!(invocations[1].round, 2);
        assert!(invocations[1].user_prompt.contains(
            "protocol violation: agent 'imp' is allocated more than once in one stage turn"
        ));
        assert_eq!(
            invocations
                .iter()
                .filter(|inv| inv.agent.agent_id == "imp" && inv.round == 1)
                .count(),
            0
        );
    }

    struct StageDelayedMockDriver {
        orch: Arc<MockAgentDriver>,
        stages: Arc<MockAgentDriver>,
    }

    #[async_trait::async_trait]
    impl AgentDriver for StageDelayedMockDriver {
        async fn run_turn(
            &self,
            inv: &AgentInvocation,
            mcp: &McpGatekeeper,
            stream: &LiveStreamHub,
        ) -> crate::Result<AgentReport> {
            if inv.stage_index == 0 {
                self.orch.run_turn(inv, mcp, stream).await
            } else {
                self.stages.run_turn(inv, mcp, stream).await
            }
        }
    }

    fn attach_stage_delayed_driver(
        ctx: &mut EngineContext,
        stage_delay: Duration,
    ) -> (Arc<MockAgentDriver>, Arc<MockAgentDriver>) {
        let orch = Arc::new(MockAgentDriver::new());
        let stages = Arc::new(MockAgentDriver::new());
        stages.set_delay(stage_delay);
        let combined: Arc<dyn AgentDriver> = Arc::new(StageDelayedMockDriver {
            orch: Arc::clone(&orch),
            stages: Arc::clone(&stages),
        });
        ctx.drivers = DriverSet {
            chat: Arc::clone(&combined),
            cli: combined,
        };
        (orch, stages)
    }

    #[tokio::test]
    async fn cancel_mid_stage_saves_checkpoint_and_closes_lease() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let checkpoints = ctx.checkpoints.clone();
        let resources = Arc::clone(&ctx.resources);
        let stage_agents = vec![ctx.agents[1].clone()];

        let (orch_mock, stage_mock) =
            attach_stage_delayed_driver(&mut ctx, Duration::from_millis(500));
        orch_mock.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        stage_mock.push("imp", Ok(complete_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_trigger.cancel();
        });

        let outcome = engine.run(RunOptions::default(), cancel).await.unwrap();
        assert_eq!(outcome, RunOutcome::Interrupted);

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::InProgress);
        assert_eq!(state.phase, EnginePhase::OrchestratorTurn);
        assert_eq!(state.round, 1);

        let new_lease = resources
            .begin_stage(state.run_id, &stage_agents, true, &[])
            .await
            .expect("new begin_stage must succeed after cancel closed the previous lease");
        resources.end_stage(new_lease).await.unwrap();
    }

    #[tokio::test]
    async fn cancel_runs_halt_hook() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_halt = Some(HookConfig {
            tool: "notify:halt".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });

        let transport = Arc::new(MockMcpTransport::new("notify").with_tool(
            "halt",
            serde_json::json!({
                "content": [{ "type": "text", "text": "halted on cancel" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("notify", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let (orch_mock, stage_mock) =
            attach_stage_delayed_driver(&mut ctx, Duration::from_millis(500));
        orch_mock.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        stage_mock.push("imp", Ok(complete_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_trigger.cancel();
        });

        let outcome = engine.run(RunOptions::default(), cancel).await.unwrap();
        assert_eq!(outcome, RunOutcome::Interrupted);

        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "halt");
        assert_eq!(calls[0].1["orrery"]["event"], "halt");
        assert_eq!(calls[0].1["orrery"]["step_number"], 1);

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::InProgress);
        assert_eq!(state.phase, EnginePhase::OrchestratorTurn);
        assert_eq!(state.hook_results.len(), 1);
        assert_eq!(state.hook_results[0].event, HookEvent::Halt);
        assert_eq!(state.hook_results[0].output, "halted on cancel");
    }

    #[tokio::test]
    async fn resume_restarts_interrupted_round_orchestrator() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let checkpoints = ctx.checkpoints.clone();

        let (orch_mock, stage_mock) =
            attach_stage_delayed_driver(&mut ctx, Duration::from_millis(500));
        orch_mock.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "Stale round 1 dispatch before interrupt".to_string(),
                target_stage: Some(1),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "imp".to_string(),
                    instructions: "Initial interrupted task".to_string(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        stage_mock.push("imp", Ok(complete_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_trigger.cancel();
        });

        let first_outcome = engine.run(RunOptions::default(), cancel).await.unwrap();
        assert_eq!(first_outcome, RunOutcome::Interrupted);

        // Before resume, round 1's stale orchestrator report exists on disk
        let stale_reports = checkpoints.load_reports_for_id("1", Some(1)).unwrap();
        assert_eq!(stale_reports.len(), 1);
        assert_eq!(
            stale_reports[0].report.summary,
            "Stale round 1 dispatch before interrupt"
        );

        // Clear the delay and script a clean pass for the resumed run
        stage_mock.set_delay(Duration::ZERO);
        orch_mock.push(
            "orch",
            Ok(dispatch_report(1, "imp", "Fresh round 1 dispatch")),
        );
        stage_mock.push("imp", Ok(complete_report()));
        orch_mock.push("orch", Ok(dispatch_report(2, "val", "Validate step 1")));
        stage_mock.push("val", Ok(confirmed_report()));
        orch_mock.push("orch", Ok(step_passed_report()));

        let orch_count_before = orch_mock.invocations().len();
        assert_eq!(orch_count_before, 1);

        let second_outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(second_outcome, RunOutcome::Completed { steps_passed: 1 });

        let orch_invocations = orch_mock.invocations();
        let resumed_first = &orch_invocations[orch_count_before];
        assert_eq!(resumed_first.stage_index, 0);
        assert_eq!(resumed_first.agent.agent_id, "orch");
        assert_eq!(resumed_first.round, 1);
        assert!(
            !resumed_first
                .user_prompt
                .contains("Stale round 1 dispatch before interrupt")
        );

        let round1_reports = checkpoints.load_reports_for_id("1", Some(1)).unwrap();
        assert!(
            round1_reports
                .iter()
                .all(|r| r.report.summary != "Stale round 1 dispatch before interrupt")
        );
    }

    #[tokio::test]
    async fn edited_passed_step_blocks_start() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx1 = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock1 = attach_mock_driver(&mut ctx1);
        script_passing_step(&mock1, "orch", "imp", "val");

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome1, RunOutcome::Completed { steps_passed: 1 });

        let mut ctx2 = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx2.plan = ImplementationPlan::parse(
            "## Step 1: First\nEdited step 1 body\n## Step 2: Second\nStep 2 body\n## Step 3: Third\nStep 3 body\n",
            "## Step ",
        )
        .unwrap();
        let mock2 = attach_mock_driver(&mut ctx2);

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let err = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap_err();
        match err {
            Error::Engine {
                step_number,
                message,
            } => {
                assert_eq!(step_number, 1);
                assert!(message.contains("orrery reset --step 1"));
            }
            other => panic!("expected Error::Engine for step 1, got {other:?}"),
        }
        assert!(mock2.invocations().is_empty());
    }

    #[tokio::test]
    async fn appended_step_accepted_on_start() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx1 = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock1 = attach_mock_driver(&mut ctx1);
        script_passing_step(&mock1, "orch", "imp", "val");

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome1, RunOutcome::Completed { steps_passed: 1 });

        let mut ctx2 = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx2.plan = ImplementationPlan::parse(
            "## Step 1: First\nStep 1 body\n## Step 2: Second\nEdited step 2 body\n## Step 3: Third\nStep 3 body\n## Step 4: Fourth\nStep 4 body\n",
            "## Step ",
        )
        .unwrap();
        let checkpoints = ctx2.checkpoints.clone();
        let mock2 = attach_mock_driver(&mut ctx2);
        script_passing_step(&mock2, "orch", "imp", "val");

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses.len(), 4);
        assert_eq!(
            state.step_statuses,
            vec![
                StepStatus::Passed,
                StepStatus::Passed,
                StepStatus::Pending,
                StepStatus::Pending,
            ]
        );
    }

    #[tokio::test]
    async fn start_step_must_be_pending() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    start_step: Some("2".into()),
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.current_step_index, 1);
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Pending, StepStatus::Passed, StepStatus::Pending]
        );

        let invocations_before = mock.invocations().len();
        let err = engine
            .run(
                RunOptions {
                    start_step: Some("2".into()),
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        match err {
            Error::Engine { step_number, .. } => assert_eq!(step_number, 2),
            other => panic!("expected Error::Engine for non-Pending step 2, got {other:?}"),
        }
        assert_eq!(mock.invocations().len(), invocations_before);

        let missing_err = engine
            .run(
                RunOptions {
                    start_step: Some("99".into()),
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        match missing_err {
            Error::Engine { step_number, .. } => assert_eq!(step_number, 99),
            other => panic!("expected Error::Engine for missing step 99, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn cancel_mid_cli_stage_removes_container() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );

        let imp_agent = ctx
            .agents
            .iter_mut()
            .find(|a| a.agent_id == "imp")
            .expect("stage-1 agent imp must exist");
        imp_agent.backend = AgentBackend::AgentCli {
            image: "alpine:3.20".to_string(),
            command: vec!["sh".to_string(), "-c".to_string(), "true".to_string()],
            workspace_mount: WorkspaceMount::ReadWrite,
            timeout_secs: 60,
            memory_limit_mb: 512,
            secret_env: None,
            keychain_service: None,
            keychain_account: None,
            cargo_cache_dir: None,
        };

        let container_backend = Arc::new(MockContainerBackend::new());
        ctx.resources = Arc::new(ResourceManager::new(
            Arc::clone(&container_backend) as _,
            Arc::new(MockInferenceControl::new()),
            ctx.project.inference.clone(),
            ctx.project.max_concurrent_agents,
            dir.path().to_path_buf(),
        ));

        let chat_mock = Arc::new(MockAgentDriver::new());
        chat_mock.push("orch", Ok(dispatch_report(1, "imp", "Run CLI implementer")));

        let cli_mock = Arc::new(MockAgentDriver::new());
        cli_mock.set_delay(Duration::from_millis(500));
        cli_mock.push("imp", Ok(complete_report()));

        ctx.drivers = DriverSet {
            chat: chat_mock,
            cli: cli_mock,
        };

        let checkpoints = ctx.checkpoints.clone();
        let engine = WorkflowEngine::new(ctx).unwrap();

        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_trigger.cancel();
        });

        let outcome = engine.run(RunOptions::default(), cancel).await.unwrap();
        assert_eq!(outcome, RunOutcome::Interrupted);

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::InProgress);
        assert!(
            container_backend
                .calls()
                .contains(&MockCall::Remove(cli_container_name(&state.run_id, "imp")))
        );
    }

    #[tokio::test]
    async fn cancel_while_awaiting_operator_keeps_awaiting() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_halt = Some(HookConfig {
            tool: "notify:halt".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });

        let transport = Arc::new(MockMcpTransport::new("notify").with_tool(
            "halt",
            serde_json::json!({
                "content": [{ "type": "text", "text": "halted on escalate" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("notify", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        mock.push("orch", Ok(escalate_report("Need operator guidance")));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_trigger.cancel();
        });

        let first_outcome = engine
            .run(
                RunOptions {
                    wait_for_operator: true,
                    ..Default::default()
                },
                cancel,
            )
            .await
            .unwrap();
        assert_eq!(first_outcome, RunOutcome::Interrupted);

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(state.phase, EnginePhase::AwaitingOperator);
        assert_eq!(
            state.awaiting_reason.as_deref(),
            Some("Need operator guidance")
        );
        assert_eq!(state.hook_results.len(), 1);
        assert_eq!(state.hook_results[0].event, HookEvent::Halt);
        assert_eq!(transport.calls().len(), 1);

        let invocations_after_first = mock.invocations().len();
        assert_eq!(invocations_after_first, 1);

        let second_outcome = engine
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            second_outcome,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "Need operator guidance".to_string(),
            }
        );
        assert_eq!(mock.invocations().len(), invocations_after_first);
        assert_eq!(transport.calls().len(), 1);
    }

    fn init_project_with_agents(
        dir: &Path,
        write_plan: bool,
    ) -> (
        ConfigStore,
        Backends,
        Arc<MockAgentDriver>,
        Arc<InMemorySecretStore>,
    ) {
        let root = dir.join("project");
        let xdg = dir.join("xdg");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&xdg).unwrap();

        let store = ConfigStore::new(&root, Some(xdg)).unwrap();
        store.init_project("test-project").unwrap();

        store
            .save_inference(&InferenceConfig {
                inference_id: "router".to_string(),
                endpoint_url: "http://192.0.2.1:8080".to_string(),
                mode: InferenceMode::Router,
                lifecycle: InferenceLifecycle::External,
                unload_after_stage: true,
                startup_timeout_secs: 30,
            })
            .unwrap();
        let mut project = store.load_project().unwrap();

        for (stage_idx, id) in ["orch", "imp", "val"].into_iter().enumerate() {
            store
                .save_agent(&AgentConfig {
                    agent_id: id.to_string(),
                    display_name: id.to_string(),
                    backend: AgentBackend::LocalModel {
                        inference_id: "router".to_string(),
                        model: "test-model".to_string(),
                        temperature: 0.0,
                        max_context_tokens: 4096,
                    },
                })
                .unwrap();
            project.assign_agent(stage_idx, id).unwrap();
        }
        store.save_project(&project).unwrap();

        if write_plan {
            std::fs::write(
                store.project_root().join(&project.plan_path),
                "## Step 1: First\nStep 1 body\n## Step 2: Second\nStep 2 body\n",
            )
            .unwrap();
        }

        let secrets = Arc::new(InMemorySecretStore::new());
        let mock_driver = Arc::new(MockAgentDriver::new());
        let dyn_driver: Arc<dyn AgentDriver> = Arc::clone(&mock_driver) as Arc<dyn AgentDriver>;
        let backends = Backends {
            secrets: Arc::clone(&secrets) as Arc<dyn SecretStore>,
            containers: Arc::new(MockContainerBackend::new()),
            inference_control: Arc::new(MockInferenceControl::new()),
            connector: Arc::new(MockMcpConnector::default()),
            drivers: DriverSet {
                chat: Arc::clone(&dyn_driver),
                cli: dyn_driver,
            },
        };

        (store, backends, mock_driver, secrets)
    }

    #[tokio::test]
    async fn build_engine_from_initialized_project() {
        let dir = tempfile::tempdir().unwrap();
        let (store, backends, mock_driver, _secrets) = init_project_with_agents(dir.path(), true);

        script_passing_step(&mock_driver, "orch", "imp", "val");

        let engine = build_engine(&store, backends).await.unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = engine.ctx.checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Passed, StepStatus::Pending]
        );
    }

    #[tokio::test]
    async fn build_engine_registers_secrets_with_redactor() {
        let dir = tempfile::tempdir().unwrap();
        let (store, backends, _mock_driver, secrets) = init_project_with_agents(dir.path(), true);

        let cloud_secret = "s3cr3t-cloud-api-token-987654";
        secrets
            .set(
                "orrery.cloud",
                "testuser",
                &SecretValue::new(cloud_secret.to_string()),
            )
            .unwrap();

        store
            .save_agent(&AgentConfig {
                agent_id: "imp".to_string(),
                display_name: "Cloud Implementer".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "cloud-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 8192,
                    keychain_service: "orrery.cloud".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            })
            .unwrap();

        let engine = build_engine(&store, backends).await.unwrap();
        engine
            .ctx
            .stream
            .emit(StreamEvent {
                timestamp: Timestamp::now(),
                step_number: Some(1),
                stage_index: Some(1),
                agent_id: Some("imp".to_string()),
                kind: StreamEventKind::Output,
                text: format!("leaked={cloud_secret}"),
            })
            .unwrap();

        let events = engine.ctx.stream.recent(10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].text, "leaked=[REDACTED]");
        assert!(!events[0].text.contains(cloud_secret));
    }

    #[tokio::test]
    async fn build_engine_missing_plan_is_io_error() {
        let dir = tempfile::tempdir().unwrap();
        let (store, backends, _mock_driver, _secrets) = init_project_with_agents(dir.path(), false);

        let err = match build_engine(&store, backends).await {
            Ok(_) => panic!("expected Error::Io for missing plan file"),
            Err(err) => err,
        };
        assert!(
            matches!(err, Error::Io { .. }),
            "expected Error::Io, got {err:?}"
        );
    }

    #[tokio::test]
    async fn build_engine_unknown_mcp_server_errors() {
        let dir = tempfile::tempdir().unwrap();
        let (store, backends, _mock_driver, _secrets) = init_project_with_agents(dir.path(), true);

        let mut coder_role = store
            .load_roles()
            .unwrap()
            .into_iter()
            .find(|r| r.role_id == "coder")
            .unwrap();
        let coder_rules = store.load_role_rules("coder").unwrap();
        coder_role.allowed_mcp_tools = vec!["unknown_srv:*".to_string()];
        store.save_role(&coder_role, &coder_rules).unwrap();

        store
            .save_mcp_server(&McpServerConfig {
                server_id: "unknown_srv".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "fake-mcp".to_string(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .unwrap();

        let err = match build_engine(&store, backends).await {
            Ok(_) => panic!("expected error when MCP connector does not know server"),
            Err(err) => err,
        };
        match err {
            Error::Mcp { server_id, .. } => assert_eq!(server_id, "unknown_srv"),
            other => panic!("expected Error::Mcp, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn build_engine_attaches_stream_to_connector() {
        use crate::mcp::{McpConnector, McpTransport};
        use std::sync::atomic::{AtomicBool, Ordering};

        struct RecordingConnector {
            inner: MockMcpConnector,
            attached: Arc<AtomicBool>,
        }

        #[async_trait::async_trait]
        impl McpConnector for RecordingConnector {
            async fn connect(
                &self,
                server: &McpServerConfig,
            ) -> crate::Result<Arc<dyn McpTransport>> {
                self.inner.connect(server).await
            }

            fn attach_stream(&self, _stream: Arc<LiveStreamHub>) {
                self.attached.store(true, Ordering::SeqCst);
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let (store, mut backends, _mock_driver, _secrets) =
            init_project_with_agents(dir.path(), true);
        let attached = Arc::new(AtomicBool::new(false));
        backends.connector = Arc::new(RecordingConnector {
            inner: MockMcpConnector::default(),
            attached: Arc::clone(&attached),
        });

        let _engine = build_engine(&store, backends).await.unwrap();
        assert!(attached.load(Ordering::SeqCst));
    }

    #[test]
    fn referenced_servers_from_stages_gates_hooks() {
        let mut project = ProjectConfig::default_template("test-project");
        project.gate_tools = vec!["cargo:test".to_string()];
        project.hooks.on_step_pass = Some(HookConfig {
            tool: "notify:send".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });

        let roles = vec![
            RoleConfig {
                role_id: "orchestrator".to_string(),
                display_name: "Orchestrator".to_string(),
                kind: RoleKind::Orchestrator,
                rules_file: "orchestrator.md".to_string(),
                allowed_mcp_tools: vec!["fs:read_file".to_string()],
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "coder".to_string(),
                display_name: "Coder".to_string(),
                kind: RoleKind::Implementer,
                rules_file: "coder.md".to_string(),
                allowed_mcp_tools: vec!["git:*".to_string()],
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "validator".to_string(),
                display_name: "Validator".to_string(),
                kind: RoleKind::Validator,
                rules_file: "validator.md".to_string(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "researcher".to_string(),
                display_name: "Researcher".to_string(),
                kind: RoleKind::Implementer,
                rules_file: "researcher.md".to_string(),
                allowed_mcp_tools: vec!["web:fetch".to_string()],
                skills: Vec::new(),
            },
        ];

        let referenced = super::referenced_mcp_servers(&project, &roles);
        let expected: BTreeSet<String> = ["cargo", "fs", "git", "notify"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(referenced, expected);
        assert!(!referenced.contains("web"));
    }

    #[tokio::test]
    async fn build_engine_skips_unused_server() {
        let dir = tempfile::tempdir().unwrap();
        let (store, mut backends, _mock_driver, _secrets) =
            init_project_with_agents(dir.path(), true);

        let mut coder_role = store
            .load_roles()
            .unwrap()
            .into_iter()
            .find(|r| r.role_id == "coder")
            .unwrap();
        let coder_rules = store.load_role_rules("coder").unwrap();
        coder_role.allowed_mcp_tools = vec!["fs:read_file".to_string()];
        store.save_role(&coder_role, &coder_rules).unwrap();

        for server_id in ["fs", "unused"] {
            store
                .save_mcp_server(&McpServerConfig {
                    server_id: server_id.to_string(),
                    transport: McpTransportConfig::Stdio {
                        command: "fake-mcp".to_string(),
                        args: Vec::new(),
                    },
                    write_tools: Vec::new(),
                })
                .unwrap();
        }

        let mut connector = MockMcpConnector::default();
        connector.transports.insert(
            "fs".to_string(),
            Arc::new(MockMcpTransport::new("fs").with_tool(
                "read_file",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "ok" }]
                }),
            )),
        );
        backends.connector = Arc::new(connector);

        let engine = build_engine(&store, backends).await.unwrap();
        let events = engine.ctx.stream.recent(10).unwrap();
        assert!(events.iter().any(|ev| {
            ev.kind == StreamEventKind::SystemNotice
                && ev.text == "MCP server 'unused' is not used by this workflow; not connected"
        }));
    }

    #[tokio::test]
    async fn defer_decision_defers_step_and_runs_defer_hook() {
        let dir = tempfile::tempdir().unwrap();
        let stages = &[
            (RoleKind::Orchestrator, &["orch"][..]),
            (RoleKind::Implementer, &["imp"][..]),
            (RoleKind::Validator, &["val"][..]),
        ];

        // Run 1: on_step_pass = git:commit (Halt) failing with isError: true
        let mut ctx1 = test_context(dir.path(), stages);
        ctx1.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let mut gk1 = McpGatekeeper::new();
        gk1.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "commit failed" }]
                }),
            )),
            Vec::new(),
        );
        ctx1.gatekeeper = Arc::new(gk1);
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        script_passing_step(&mock1, "orch", "imp", "val");

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome1,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "hook step_pass failed".to_string(),
            }
        );

        let mut state = checkpoints.load_state().unwrap().unwrap();
        state.operator_decision = Some(OperatorDecision::Defer {
            reason: "park it".to_string(),
        });
        checkpoints.save_state(&state).unwrap();

        // Run 2: on_step_defer = git:park succeeding and fresh MockAgentDriver with no scripts
        let mut ctx2 = test_context(dir.path(), stages);
        ctx2.project.hooks.on_step_defer = Some(HookConfig {
            tool: "git:park".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let transport2 = Arc::new(MockMcpTransport::new("git").with_tool(
            "park",
            serde_json::json!({
                "content": [{ "type": "text", "text": "parked" }]
            }),
        ));
        let mut gk2 = McpGatekeeper::new();
        gk2.register("git", Arc::clone(&transport2) as _, Vec::new());
        ctx2.gatekeeper = Arc::new(gk2);
        let mock2 = attach_mock_driver(&mut ctx2);

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome2,
            RunOutcome::Deferred {
                step_number: 1,
                reason: "park it".to_string(),
            }
        );
        assert!(mock2.invocations().is_empty());
        let calls = transport2.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "park");
        assert_eq!(calls[0].1["orrery"]["defer_reason"], "park it");
        assert_eq!(calls[0].1["orrery"]["event"], "step_defer");
        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.step_statuses[0], StepStatus::Deferred);
        assert_eq!(final_state.steps_deferred_this_run, 1);
        assert!(final_state.operator_decision.is_none());
        assert!(final_state.awaiting_reason.is_none());
    }

    #[tokio::test]
    async fn defer_hook_halt_awaits_operator() {
        let dir = tempfile::tempdir().unwrap();
        let stages = &[
            (RoleKind::Orchestrator, &["orch"][..]),
            (RoleKind::Implementer, &["imp"][..]),
            (RoleKind::Validator, &["val"][..]),
        ];

        // Run 1: on_step_pass = git:commit (Halt) failing with isError: true
        let mut ctx1 = test_context(dir.path(), stages);
        ctx1.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let mut gk1 = McpGatekeeper::new();
        gk1.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "commit failed" }]
                }),
            )),
            Vec::new(),
        );
        ctx1.gatekeeper = Arc::new(gk1);
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        script_passing_step(&mock1, "orch", "imp", "val");

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome1,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "hook step_pass failed".to_string(),
            }
        );

        let mut state = checkpoints.load_state().unwrap().unwrap();
        state.operator_decision = Some(OperatorDecision::Defer {
            reason: "park it".to_string(),
        });
        checkpoints.save_state(&state).unwrap();

        // Run 2: on_step_defer = git:park failing with isError: true
        let mut ctx2 = test_context(dir.path(), stages);
        ctx2.project.hooks.on_step_defer = Some(HookConfig {
            tool: "git:park".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let transport2 = Arc::new(MockMcpTransport::new("git").with_tool(
            "park",
            serde_json::json!({
                "isError": true,
                "content": [{ "type": "text", "text": "restore failed" }]
            }),
        ));
        let mut gk2 = McpGatekeeper::new();
        gk2.register("git", Arc::clone(&transport2) as _, Vec::new());
        ctx2.gatekeeper = Arc::new(gk2);
        let _mock2 = attach_mock_driver(&mut ctx2);

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome2,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "hook step_defer failed".to_string(),
            }
        );
        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(final_state.steps_deferred_this_run, 0);
        assert_eq!(
            final_state.awaiting_reason.as_deref(),
            Some("hook step_defer failed")
        );
    }

    #[tokio::test]
    async fn step_pass_hook_halt_approve_reruns_hook_only() {
        let dir = tempfile::tempdir().unwrap();
        let stages = &[
            (RoleKind::Orchestrator, &["orch"][..]),
            (RoleKind::Implementer, &["imp"][..]),
            (RoleKind::Validator, &["val"][..]),
        ];

        // Run 1: on_step_pass = git:commit (Halt) failing with isError: true
        let mut ctx1 = test_context(dir.path(), stages);
        ctx1.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let mut gk1 = McpGatekeeper::new();
        gk1.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "commit failed" }]
                }),
            )),
            Vec::new(),
        );
        ctx1.gatekeeper = Arc::new(gk1);
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        script_passing_step(&mock1, "orch", "imp", "val");

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome1,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "hook step_pass failed".to_string(),
            }
        );

        let mut state = checkpoints.load_state().unwrap().unwrap();
        state.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&state).unwrap();

        // Run 2: succeeding commit and fresh MockAgentDriver with no scripts
        let mut ctx2 = test_context(dir.path(), stages);
        ctx2.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let transport2 = Arc::new(MockMcpTransport::new("git").with_tool(
            "commit",
            serde_json::json!({
                "content": [{ "type": "text", "text": "committed" }]
            }),
        ));
        let mut gk2 = McpGatekeeper::new();
        gk2.register("git", Arc::clone(&transport2) as _, Vec::new());
        ctx2.gatekeeper = Arc::new(gk2);
        let mock2 = attach_mock_driver(&mut ctx2);

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });
        assert!(mock2.invocations().is_empty());

        let calls = transport2.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "commit");

        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.step_statuses[0], StepStatus::Passed);
    }

    #[tokio::test]
    async fn step_pass_hook_halt_reject_reruns_orchestrator() {
        let dir = tempfile::tempdir().unwrap();
        let stages = &[
            (RoleKind::Orchestrator, &["orch"][..]),
            (RoleKind::Implementer, &["imp"][..]),
            (RoleKind::Validator, &["val"][..]),
        ];

        // Run 1: on_step_pass = git:commit (Halt) failing with isError: true
        let mut ctx1 = test_context(dir.path(), stages);
        ctx1.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let mut gk1 = McpGatekeeper::new();
        gk1.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "commit failed" }]
                }),
            )),
            Vec::new(),
        );
        ctx1.gatekeeper = Arc::new(gk1);
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        script_passing_step(&mock1, "orch", "imp", "val");

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome1,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "hook step_pass failed".to_string(),
            }
        );

        let mut state = checkpoints.load_state().unwrap().unwrap();
        state.operator_decision = Some(OperatorDecision::Reject {
            feedback: "tag missing".to_string(),
        });
        checkpoints.save_state(&state).unwrap();

        // Run 2: scripted with script_passing_step and succeeding commit
        let mut ctx2 = test_context(dir.path(), stages);
        ctx2.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let mut gk2 = McpGatekeeper::new();
        gk2.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "committed" }]
                }),
            )),
            Vec::new(),
        );
        ctx2.gatekeeper = Arc::new(gk2);
        let mock2 = attach_mock_driver(&mut ctx2);
        script_passing_step(&mock2, "orch", "imp", "val");

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });

        let invocations = mock2.invocations();
        assert!(!invocations.is_empty());
        assert_eq!(invocations[0].stage_index, 0);
        assert!(
            invocations[0]
                .user_prompt
                .contains("operator rejected: tag missing")
        );
    }

    #[tokio::test]
    async fn step_pass_hook_halt_approve_while_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });

        let transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "commit",
            serde_json::json!({
                "isError": true,
                "content": [{ "type": "text", "text": "commit failed" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = Arc::new(WorkflowEngine::new(ctx).unwrap());
        let mut events_rx = engine.subscribe();
        let op_tx = engine.operator_sender();
        let cancel = CancellationToken::new();

        let run_handle = {
            let engine = Arc::clone(&engine);
            let cancel = cancel.clone();
            tokio::spawn(async move {
                engine
                    .run(
                        RunOptions {
                            wait_for_operator: true,
                            ..Default::default()
                        },
                        cancel,
                    )
                    .await
            })
        };

        // Wait for first AwaitingOperator
        loop {
            if let EngineEvent::AwaitingOperator {
                step_number,
                reason,
            } = events_rx.recv().await.unwrap()
            {
                assert_eq!(step_number, 1);
                assert_eq!(reason, "hook step_pass failed");
                break;
            }
        }

        let inv_count_at_first = mock.invocations().len();
        assert_eq!(
            transport
                .calls()
                .iter()
                .filter(|(t, _)| t == "commit")
                .count(),
            1
        );

        op_tx.send(OperatorDecision::Approve).await.unwrap();

        // Wait for second AwaitingOperator
        loop {
            if let EngineEvent::AwaitingOperator {
                step_number,
                reason,
            } = events_rx.recv().await.unwrap()
            {
                assert_eq!(step_number, 1);
                assert_eq!(reason, "hook step_pass failed");
                break;
            }
        }

        assert_eq!(
            transport
                .calls()
                .iter()
                .filter(|(t, _)| t == "commit")
                .count(),
            2
        );
        assert_eq!(mock.invocations().len(), inv_count_at_first);

        cancel.cancel();
        let outcome = run_handle.await.unwrap().unwrap();
        assert_eq!(outcome, RunOutcome::Interrupted);
    }

    #[tokio::test]
    async fn build_engine_reports_hidden_tool() {
        let dir = tempfile::tempdir().unwrap();
        let (store, mut backends, _mock_driver, _secrets) =
            init_project_with_agents(dir.path(), true);

        let mut coder_role = store
            .load_roles()
            .unwrap()
            .into_iter()
            .find(|r| r.role_id == "coder")
            .unwrap();
        let coder_rules = store.load_role_rules("coder").unwrap();
        coder_role.allowed_mcp_tools = vec!["fs:*".to_string()];
        store.save_role(&coder_role, &coder_rules).unwrap();

        store
            .save_mcp_server(&McpServerConfig {
                server_id: "fs".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "fake-mcp".to_string(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .unwrap();

        let mut connector = MockMcpConnector::default();
        connector.transports.insert(
            "fs".to_string(),
            Arc::new(
                MockMcpTransport::new("fs")
                    .with_tool(
                        "read_file",
                        serde_json::json!({
                            "content": [{ "type": "text", "text": "ok" }]
                        }),
                    )
                    .with_tool(
                        "read.file",
                        serde_json::json!({
                            "content": [{ "type": "text", "text": "ok" }]
                        }),
                    ),
            ),
        );
        backends.connector = Arc::new(connector);

        let engine = build_engine(&store, backends).await.unwrap();
        let events = engine.ctx.stream.recent(20).unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|ev| {
                    ev.kind == StreamEventKind::SystemNotice
                        && ev.text
                            == "MCP tool 'fs:read.file' is hidden: its name can't map to a function name"
                })
                .count(),
            1
        );
        assert!(
            !events
                .iter()
                .any(|ev| ev.text.contains("'fs:read_file' is hidden"))
        );
    }

    #[tokio::test]
    async fn run_stops_started_inference_on_exit() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.inference[0].lifecycle = InferenceLifecycle::Container {
            name: "llama-test".into(),
        };
        ctx.project.inference[0].mode = InferenceMode::Single;
        ctx.project.inference[0].unload_after_stage = false;

        let handle = Arc::new(MockInferenceControl::new());
        ctx.resources = Arc::new(ResourceManager::new(
            Arc::new(MockContainerBackend::new()),
            Arc::clone(&handle) as _,
            ctx.project.inference.clone(),
            ctx.project.max_concurrent_agents,
            ctx.project_root.clone(),
        ));

        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });
        assert!(
            handle
                .calls()
                .contains(&crate::docker::InferenceCall::Stop("router".into()))
        );
    }

    #[tokio::test]
    async fn stale_operator_decision_is_drained() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock = attach_mock_driver(&mut ctx);
        mock.push("orch", Ok(escalate_report("need guidance")));
        mock.push("orch", Ok(escalate_report("still need guidance")));

        let engine = Arc::new(WorkflowEngine::new(ctx).unwrap());
        let mut events_rx = engine.subscribe();
        let op_tx = engine.operator_sender();

        op_tx.send(OperatorDecision::Approve).await.unwrap();

        let cancel = CancellationToken::new();
        let mut handle = {
            let engine = Arc::clone(&engine);
            let cancel = cancel.clone();
            tokio::spawn(async move {
                engine
                    .run(
                        RunOptions {
                            wait_for_operator: true,
                            ..Default::default()
                        },
                        cancel,
                    )
                    .await
            })
        };

        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let EngineEvent::AwaitingOperator { .. } = events_rx.recv().await.unwrap() {
                    break;
                }
            }
        })
        .await
        .expect("timed out waiting for AwaitingOperator");

        assert!(
            tokio::time::timeout(Duration::from_millis(200), &mut handle)
                .await
                .is_err()
        );

        op_tx
            .send(OperatorDecision::Reject {
                feedback: "x".into(),
            })
            .await
            .unwrap();

        cancel.cancel();
        let _ = handle.await.unwrap();
    }

    #[tokio::test]
    async fn fresh_step_start_clears_old_reports() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.checkpoints
            .save_report(&StampedReport {
                step_number: 1,
                step_id: Some(ctx.plan.steps[0].id.clone()),
                plan_step_sha256: ctx.plan.steps[0].sha256_hex.clone(),
                round: 2,
                stage_index: 0,
                role_id: "orchestrator".to_string(),
                agent_id: "orch".to_string(),
                recorded_at: Timestamp::now(),
                report: AgentReport {
                    status: ReportStatus::Complete,
                    summary: "stale-from-before-reset".to_string(),
                    target_stage: None,
                    allocations: Vec::new(),
                    feedback: None,
                    artifacts: Vec::new(),
                },
            })
            .unwrap();

        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let reports = engine
            .ctx
            .checkpoints
            .load_reports_for_id("1", None)
            .unwrap();
        assert!(!reports.is_empty());
        assert!(
            !reports
                .iter()
                .any(|r| r.report.summary == "stale-from-before-reset")
        );
    }

    #[tokio::test]
    async fn build_engine_warns_on_unreadable_keychain() {
        let dir = tempfile::tempdir().unwrap();
        let (store, backends, _mock_driver, _secrets) = init_project_with_agents(dir.path(), true);

        store
            .save_agent(&AgentConfig {
                agent_id: "cloud-missing".to_string(),
                display_name: "Cloud Missing".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "cloud-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 8192,
                    keychain_service: "orrery.test.missing".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            })
            .unwrap();
        let mut project = store.load_project().unwrap();
        project.assign_agent(1, "cloud-missing").unwrap();
        store.save_project(&project).unwrap();

        let engine = build_engine(&store, backends).await.unwrap();
        let events = engine.ctx.stream.recent(50).unwrap();
        assert!(events.iter().any(|ev| {
            ev.kind == StreamEventKind::SystemNotice
                && ev.text.contains(
                    "orrery.test.missing/testuser for agent 'cloud-missing' could not be read",
                )
                && ev.text.contains("it will not be redacted")
        }));
    }

    #[tokio::test]
    async fn cancel_without_lease_removes_cli_orchestrator() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );

        let orch_agent = ctx
            .agents
            .iter_mut()
            .find(|a| a.agent_id == "orch")
            .expect("stage-0 agent orch must exist");
        orch_agent.backend = AgentBackend::AgentCli {
            image: format!("busybox@sha256:{}", "0".repeat(64)),
            command: vec!["sh".to_string()],
            workspace_mount: WorkspaceMount::None,
            memory_limit_mb: 256,
            timeout_secs: 60,
            keychain_service: None,
            keychain_account: None,
            secret_env: None,
            cargo_cache_dir: None,
        };

        let container_backend = Arc::new(MockContainerBackend::new());
        ctx.resources = Arc::new(ResourceManager::new(
            Arc::clone(&container_backend) as _,
            Arc::new(MockInferenceControl::new()),
            ctx.project.inference.clone(),
            ctx.project.max_concurrent_agents,
            dir.path().to_path_buf(),
        ));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let mut state = crate::checkpoint::WorkflowCheckpoint::new(&engine.ctx.plan);
        let step = engine.ctx.plan.steps[0].clone();

        let outcome = engine.handle_cancel(&mut state, 0, &step).await.unwrap();
        assert_eq!(outcome, RunOutcome::Interrupted);
        assert!(
            container_backend
                .calls()
                .contains(&MockCall::Remove(cli_container_name(&state.run_id, "orch")))
        );
    }

    #[test]
    fn redact_masks_registered_secret() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.stream
            .redactor()
            .register(&SecretValue::new("sk-test-leak-123"))
            .unwrap();
        let engine = WorkflowEngine::new(ctx).unwrap();
        let redacted = engine.redact("echo sk-test-leak-123 done");
        assert!(redacted.contains("[REDACTED]"), "got: {redacted}");
        assert!(!redacted.contains("sk-test-leak-123"), "got: {redacted}");
    }

    #[test]
    fn merge_tool_args_adds_orrery_and_keeps_configured() {
        let configured = serde_json::json!({"summary": "s", "dry_run": false})
            .as_object()
            .unwrap()
            .clone();
        assert_eq!(
            merge_tool_args(&configured, serde_json::json!({"event": "step_pass"})),
            serde_json::json!({"summary": "s", "dry_run": false, "orrery": {"event": "step_pass"}})
        );
    }

    #[test]
    fn merge_tool_args_empty_config_is_orrery_only() {
        assert_eq!(
            merge_tool_args(
                &serde_json::Map::new(),
                serde_json::json!({"event": "gate"})
            ),
            serde_json::json!({"orrery": {"event": "gate"}})
        );
    }

    #[test]
    fn merge_tool_args_orrery_wins_over_configured() {
        let configured = serde_json::json!({"orrery": "x", "a": 1})
            .as_object()
            .unwrap()
            .clone();
        assert_eq!(
            merge_tool_args(&configured, serde_json::json!({"event": "halt"})),
            serde_json::json!({"a": 1, "orrery": {"event": "halt"}})
        );
    }

    #[tokio::test]
    async fn step_pass_hook_sends_configured_args() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:tag".to_string(),
            on_failure: HookFailure::Halt,
            args: serde_json::json!({"summary": "orrery step pass", "dry_run": false})
                .as_object()
                .unwrap()
                .clone(),
        });

        let transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "tag",
            serde_json::json!({
                "content": [{ "type": "text", "text": "tagged step-1" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1["summary"], "orrery step pass");
        assert_eq!(calls[0].1["dry_run"], false);
        assert_eq!(calls[0].1["orrery"]["event"], "step_pass");
    }

    #[tokio::test]
    async fn gate_sends_per_tool_args() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.gate_tools = vec!["cargo:test".to_string(), "cargo:clippy".to_string()];
        ctx.project.gate_args.insert(
            "cargo:test".to_string(),
            serde_json::json!({"profile": "ci"})
                .as_object()
                .unwrap()
                .clone(),
        );

        let transport = Arc::new(
            MockMcpTransport::new("cargo")
                .with_tool(
                    "test",
                    serde_json::json!({"content": [{"type": "text", "text": "ok"}]}),
                )
                .with_tool(
                    "clippy",
                    serde_json::json!({"content": [{"type": "text", "text": "clean"}]}),
                ),
        );
        let mut gk = McpGatekeeper::new();
        gk.register("cargo", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let calls = transport.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].0, "test");
        assert_eq!(calls[0].1["profile"], "ci");
        assert_eq!(calls[0].1["orrery"]["event"], "gate");
        assert_eq!(calls[1].0, "clippy");
        assert!(calls[1].1.get("profile").is_none());
        assert_eq!(calls[1].1["orrery"]["event"], "gate");
    }

    #[tokio::test]
    async fn agents_receive_protocol_contract() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let invs = mock.invocations();
        let s0 = invs.iter().find(|i| i.stage_index == 0).unwrap();
        assert!(
            s0.system_prompt
                .contains("Allowed statuses: `Dispatch`, `StepPassed`, `Escalate`.")
        );
        let s1 = invs.iter().find(|i| i.stage_index == 1).unwrap();
        assert!(
            s1.system_prompt
                .contains("Allowed statuses: `Complete`, `Blocked`.")
        );
        let s2 = invs.iter().find(|i| i.stage_index == 2).unwrap();
        assert!(
            s2.system_prompt
                .contains("Allowed statuses: `Confirmed`, `Denied`.")
        );
        for inv in &invs {
            assert!(inv.system_prompt.contains("# Orrery protocol"));
        }
    }

    #[tokio::test]
    async fn orchestrator_contract_follows_validation_mode() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
            ],
        );
        ctx.project.validation_mode = ValidationMode::GateAndOperator;
        let mock = attach_mock_driver(&mut ctx);
        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement step")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(outcome, RunOutcome::AwaitingOperator { .. }));

        let invs = mock.invocations();
        let s0 = invs.iter().find(|i| i.stage_index == 0).unwrap();
        assert!(
            s0.system_prompt
                .contains("Orrery then runs the gate tools and asks the operator.")
        );
    }

    #[test]
    fn compose_role_rules_appends_skills() {
        assert_eq!(
            compose_role_rules(
                "Rules.",
                &[
                    ("a".into(), "  Body A\n".into()),
                    ("b".into(), "Body B".into())
                ]
            ),
            "Rules.\n\n# Skill: a\n\nBody A\n\n# Skill: b\n\nBody B"
        );
        assert_eq!(compose_role_rules("Rules.", &[]), "Rules.");
    }

    #[tokio::test]
    async fn build_engine_includes_role_skills() {
        let dir = tempfile::tempdir().unwrap();
        let (store, backends, mock_driver, secrets) = init_project_with_agents(dir.path(), true);

        let skills_dir = store.orrery_dir().join("skills");
        std::fs::create_dir_all(&skills_dir).unwrap();
        std::fs::write(skills_dir.join("house-style.md"), "Keep functions short.").unwrap();

        let mut role = store
            .load_roles()
            .unwrap()
            .into_iter()
            .find(|r| r.role_id == "coder")
            .unwrap();
        let rules = store.load_role_rules("coder").unwrap();
        role.skills = vec!["house-style".into()];
        store.save_role(&role, &rules).unwrap();

        let engine = build_engine(&store, backends).await.unwrap();
        assert!(
            engine.ctx.role_rules["coder"]
                .contains("# Skill: house-style\n\nKeep functions short.")
        );

        role.skills = vec!["missing".into()];
        store.save_role(&role, &rules).unwrap();

        let dyn_driver: Arc<dyn AgentDriver> = Arc::clone(&mock_driver) as Arc<dyn AgentDriver>;
        let backends2 = Backends {
            secrets: Arc::clone(&secrets) as Arc<dyn SecretStore>,
            containers: Arc::new(MockContainerBackend::new()),
            inference_control: Arc::new(MockInferenceControl::new()),
            connector: Arc::new(MockMcpConnector::default()),
            drivers: DriverSet {
                chat: Arc::clone(&dyn_driver),
                cli: dyn_driver,
            },
        };
        let res = build_engine(&store, backends2).await;
        assert!(matches!(res, Err(Error::Validation { .. })));
    }

    #[tokio::test]
    async fn user_step_pauses_then_approve_passes() {
        use crate::phase::{PhaseQueue, QueueEntry, apply_queue};

        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.plan = apply_queue(
            &ctx.plan,
            &PhaseQueue {
                phase: String::new(),
                queue: vec![
                    QueueEntry {
                        user: Some("U1".into()),
                        title: Some("Check".into()),
                        ..Default::default()
                    },
                    QueueEntry {
                        step: Some("1".into()),
                        ..Default::default()
                    },
                ],
            },
        )
        .unwrap();
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "user step U1: Check".into(),
            }
        );
        assert!(mock.invocations().is_empty());

        let mut state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::AwaitingOperator, StepStatus::Pending]
        );
        state.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&state).unwrap();

        let outcome2 = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });

        let state2 = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state2.step_statuses,
            vec![StepStatus::Passed, StepStatus::Passed]
        );
    }

    #[tokio::test]
    async fn user_step_reject_halts() {
        use crate::phase::{PhaseQueue, QueueEntry, apply_queue};

        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.plan = apply_queue(
            &ctx.plan,
            &PhaseQueue {
                phase: String::new(),
                queue: vec![
                    QueueEntry {
                        user: Some("U1".into()),
                        title: Some("Check".into()),
                        ..Default::default()
                    },
                    QueueEntry {
                        step: Some("1".into()),
                        ..Default::default()
                    },
                ],
            },
        )
        .unwrap();
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "user step U1: Check".into(),
            }
        );

        let mut state = checkpoints.load_state().unwrap().unwrap();
        state.operator_decision = Some(OperatorDecision::Reject {
            feedback: "not yet".into(),
        });
        checkpoints.save_state(&state).unwrap();

        let outcome2 = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            outcome2,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "user step rejected: not yet".into(),
            }
        );

        let state2 = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state2.step_statuses,
            vec![StepStatus::AwaitingOperator, StepStatus::Pending]
        );
        assert!(mock.invocations().is_empty());
    }

    #[tokio::test]
    async fn start_step_accepts_lettered_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.plan =
            ImplementationPlan::parse("## Step 1A: a\nbody\n## Step 1B: b\nbody\n", "## Step ")
                .unwrap();
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    start_step: Some("1B".into()),
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Pending, StepStatus::Passed]
        );

        let err = engine
            .run(
                RunOptions {
                    start_step: Some("1C".into()),
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        match err {
            Error::Engine {
                step_number,
                message,
            } => {
                assert_eq!(step_number, 0);
                assert!(message.contains("step '1C' not found"), "got: {message}");
            }
            other => panic!("expected Error::Engine for missing step 1C, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn hook_args_include_item_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.plan.steps[0].item_id = Some("TASK-0001".into());
        ctx.project.hooks.on_step_start = Some(HookConfig {
            tool: "git:status".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });

        let transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "status",
            serde_json::json!({
                "content": [{ "type": "text", "text": "clean tree" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        let orrery_obj = calls[0]
            .1
            .get("orrery")
            .and_then(|v| v.as_object())
            .unwrap();
        assert_eq!(
            orrery_obj.get("item_id").and_then(|v| v.as_str()),
            Some("TASK-0001")
        );
    }

    #[tokio::test]
    async fn build_engine_ignores_unreferenced_roles_and_agents() {
        use std::sync::Mutex;

        struct SpySecretStore {
            inner: Arc<InMemorySecretStore>,
            queried: Arc<Mutex<Vec<(String, String)>>>,
        }

        impl SecretStore for SpySecretStore {
            fn set(&self, service: &str, account: &str, secret: &SecretValue) -> crate::Result<()> {
                self.inner.set(service, account, secret)
            }

            fn get(&self, service: &str, account: &str) -> crate::Result<SecretValue> {
                self.queried
                    .lock()
                    .unwrap()
                    .push((service.to_string(), account.to_string()));
                if service == "orrery.unused" && account == "testuser" {
                    panic!("unreferenced agent keychain entry must not be queried");
                }
                self.inner.get(service, account)
            }

            fn delete(&self, service: &str, account: &str) -> crate::Result<()> {
                self.inner.delete(service, account)
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let (store, mut backends, _mock_driver, secrets) =
            init_project_with_agents(dir.path(), true);

        let queried = Arc::new(Mutex::new(Vec::new()));
        backends.secrets = Arc::new(SpySecretStore {
            inner: Arc::clone(&secrets),
            queried: Arc::clone(&queried),
        });

        let unused_role = RoleConfig {
            role_id: "unused-role".to_string(),
            display_name: "Unused Role".to_string(),
            kind: RoleKind::Implementer,
            rules_file: "unused-role.md".to_string(),
            allowed_mcp_tools: vec!["unknown_unused_srv:*".to_string()],
            skills: vec!["missing-skill".to_string()],
        };
        store.save_role(&unused_role, "Unused rules.").unwrap();

        store
            .save_agent(&AgentConfig {
                agent_id: "unused-cloud".to_string(),
                display_name: "Unused Cloud".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "cloud-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 8192,
                    keychain_service: "orrery.unused".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            })
            .unwrap();

        let engine = build_engine(&store, backends).await.unwrap();
        assert!(!engine.ctx.role_rules.contains_key("unused-role"));
        let calls = queried.lock().unwrap();
        assert!(
            !calls
                .iter()
                .any(|(s, a)| s == "orrery.unused" && a == "testuser"),
            "unexpected keychain queries: {calls:?}"
        );
    }

    #[tokio::test]
    async fn build_engine_rejects_unknown_gate_and_hook_mcp_servers() {
        let dir = tempfile::tempdir().unwrap();
        let (store, backends, mock_driver, secrets) = init_project_with_agents(dir.path(), true);

        let mut project = store.load_project().unwrap();
        project.gate_tools = vec!["missing_gate_srv:check".to_string()];
        store.save_project(&project).unwrap();

        let err = match build_engine(&store, backends).await {
            Ok(_) => panic!("expected Error::Validation for unknown gate_tools MCP server"),
            Err(err) => err,
        };
        match err {
            Error::Validation { field, message } => {
                assert_eq!(field, "gate_tools");
                assert!(
                    message.contains("missing_gate_srv"),
                    "unexpected message: {message}"
                );
            }
            other => panic!("expected Error::Validation, got {other:?}"),
        }

        project.gate_tools.clear();
        project.hooks.on_step_pass = Some(HookConfig {
            tool: "missing_hook_srv:notify".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });
        store.save_project(&project).unwrap();

        let dyn_driver: Arc<dyn AgentDriver> = Arc::clone(&mock_driver) as Arc<dyn AgentDriver>;
        let backends2 = Backends {
            secrets: Arc::clone(&secrets) as Arc<dyn SecretStore>,
            containers: Arc::new(MockContainerBackend::new()),
            inference_control: Arc::new(MockInferenceControl::new()),
            connector: Arc::new(MockMcpConnector::default()),
            drivers: DriverSet {
                chat: Arc::clone(&dyn_driver),
                cli: dyn_driver,
            },
        };

        let err = match build_engine(&store, backends2).await {
            Ok(_) => panic!("expected Error::Validation for unknown hooks MCP server"),
            Err(err) => err,
        };
        match err {
            Error::Validation { field, message } => {
                assert_eq!(field, "hooks");
                assert!(
                    message.contains("missing_hook_srv"),
                    "unexpected message: {message}"
                );
            }
            other => panic!("expected Error::Validation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn trailing_user_step_approve_completes_and_persists_done() {
        use crate::phase::{PhaseQueue, QueueEntry, apply_queue};

        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.plan = apply_queue(
            &ctx.plan,
            &PhaseQueue {
                phase: String::new(),
                queue: vec![QueueEntry {
                    user: Some("U1".into()),
                    title: Some("Final sign-off".into()),
                    ..Default::default()
                }],
            },
        )
        .unwrap();
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: "user step U1: Final sign-off".into(),
            }
        );
        assert!(mock.invocations().is_empty());

        let mut state = checkpoints.load_state().unwrap().unwrap();
        state.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&state).unwrap();

        let outcome2 = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 0 });

        let state2 = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state2.phase, EnginePhase::Done);
        assert_eq!(state2.step_statuses, vec![StepStatus::Passed]);
    }

    #[tokio::test]
    async fn loop_mode_all_deferred_returns_deferred_and_persists_done() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_start = Some(crate::config::HookConfig {
            tool: "git:check".to_string(),
            on_failure: HookFailure::Defer,
            args: Default::default(),
        });
        let mut gk = McpGatekeeper::new();
        gk.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "check",
                serde_json::json!({ "isError": true, "content": [{ "type": "text", "text": "PRE_GATE failed" }] }),
            )),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);
        let checkpoints = ctx.checkpoints.clone();
        let _mock = attach_mock_driver(&mut ctx);

        let engine = WorkflowEngine::new(ctx).unwrap();
        let mut events_rx = engine.subscribe();
        let outcome = engine
            .run(
                RunOptions {
                    mode: Some(ExecutionMode::Loop),
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome,
            RunOutcome::Deferred {
                step_number: 3,
                reason: "hook step_start failed: PRE_GATE failed".to_string(),
            }
        );

        let mut events = Vec::new();
        while let Ok(ev) = events_rx.try_recv() {
            events.push(ev);
        }
        let deferred_finished_count = events
            .iter()
            .filter(|ev| {
                matches!(
                    ev,
                    EngineEvent::RunFinished(RunOutcome::Deferred { step_number: 3, .. })
                )
            })
            .count();
        assert_eq!(
            deferred_finished_count, 1,
            "expected exactly one RunFinished(Deferred), got events: {events:?}"
        );

        let state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.phase, EnginePhase::Done);
        assert_eq!(state.steps_deferred_this_run, 3);
    }

    struct BlockingMcpTransport {
        started: Arc<tokio::sync::Notify>,
    }

    #[async_trait::async_trait]
    impl crate::mcp::McpTransport for BlockingMcpTransport {
        async fn list_tools(&self) -> crate::Result<Vec<crate::mcp::McpToolSchema>> {
            Ok(Vec::new())
        }

        async fn call_tool(
            &self,
            _name: &str,
            _args: serde_json::Value,
        ) -> crate::Result<serde_json::Value> {
            self.started.notify_one();
            std::future::pending().await
        }
    }

    #[tokio::test]
    async fn cancel_during_step_pass_hook_awaits_operator_and_reruns_on_approve() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });

        let started = Arc::new(tokio::sync::Notify::new());
        let mut gk = McpGatekeeper::new();
        gk.register(
            "git",
            Arc::new(BlockingMcpTransport {
                started: Arc::clone(&started),
            }),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            started.notified().await;
            cancel_trigger.cancel();
        });

        let outcome = engine.run(RunOptions::default(), cancel).await.unwrap();
        assert_eq!(outcome, RunOutcome::Interrupted);

        let mut state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(state.phase, EnginePhase::AwaitingOperator);
        assert_eq!(state.active_stage_index, None);
        assert_eq!(
            state.awaiting_reason.as_deref(),
            Some("hook step_pass failed")
        );

        state.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&state).unwrap();

        let mut ctx2 = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx2.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        let git_transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "commit",
            serde_json::json!({
                "content": [{ "type": "text", "text": "committed" }]
            }),
        ));
        let mut gk2 = McpGatekeeper::new();
        gk2.register("git", git_transport.clone(), Vec::new());
        ctx2.gatekeeper = Arc::new(gk2);
        let mock2 = attach_mock_driver(&mut ctx2);

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });
        assert!(mock2.invocations().is_empty());
        assert_eq!(git_transport.calls().len(), 1);
        assert_eq!(git_transport.calls()[0].0, "commit");

        let state2 = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state2.step_statuses[0], StepStatus::Passed);
        assert_eq!(state2.phase, EnginePhase::Done);
        assert_eq!(state2.awaiting_reason, None);
    }

    #[tokio::test]
    async fn cancel_during_halt_hook_after_step_pass_failure_awaits_operator_and_reruns_on_approve()
    {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        ctx.project.hooks.on_halt = Some(HookConfig {
            tool: "notify:halt".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });

        let started = Arc::new(tokio::sync::Notify::new());
        let mut gk = McpGatekeeper::new();
        gk.register(
            "git",
            Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "commit failed" }]
                }),
            )),
            Vec::new(),
        );
        gk.register(
            "notify",
            Arc::new(BlockingMcpTransport {
                started: Arc::clone(&started),
            }),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);
        script_passing_step(&mock, "orch", "imp", "val");

        let engine = WorkflowEngine::new(ctx).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            started.notified().await;
            cancel_trigger.cancel();
        });

        let outcome = engine.run(RunOptions::default(), cancel).await.unwrap();
        assert_eq!(outcome, RunOutcome::Interrupted);

        let mut state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
        assert_eq!(state.phase, EnginePhase::AwaitingOperator);
        assert_eq!(state.active_stage_index, None);
        assert_eq!(
            state.awaiting_reason.as_deref(),
            Some("hook step_pass failed")
        );

        state.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&state).unwrap();

        let mut ctx2 = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx2.project.hooks.on_step_pass = Some(HookConfig {
            tool: "git:commit".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });
        ctx2.project.hooks.on_halt = Some(HookConfig {
            tool: "notify:halt".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });
        let git_transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "commit",
            serde_json::json!({
                "content": [{ "type": "text", "text": "committed" }]
            }),
        ));
        let notify_transport = Arc::new(MockMcpTransport::new("notify").with_tool(
            "halt",
            serde_json::json!({
                "content": [{ "type": "text", "text": "notified" }]
            }),
        ));
        let mut gk2 = McpGatekeeper::new();
        gk2.register("git", git_transport.clone(), Vec::new());
        gk2.register("notify", notify_transport.clone(), Vec::new());
        ctx2.gatekeeper = Arc::new(gk2);
        let mock2 = attach_mock_driver(&mut ctx2);

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });
        assert!(mock2.invocations().is_empty());
        assert_eq!(git_transport.calls().len(), 1);
        assert_eq!(git_transport.calls()[0].0, "commit");
        assert!(notify_transport.calls().is_empty());

        let state2 = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(state2.step_statuses[0], StepStatus::Passed);
        assert_eq!(state2.phase, EnginePhase::Done);
        assert_eq!(state2.awaiting_reason, None);
    }

    #[tokio::test]
    async fn retries_exhausted_escalation_includes_last_failure_note() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.max_step_retries = 0;
        ctx.project.gate_tools = vec!["cargo:test".to_string()];

        let mut gk = McpGatekeeper::new();
        gk.register(
            "cargo",
            Arc::new(MockMcpTransport::new("cargo").with_tool(
                "test",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "cargo test failed: assertion error" }]
                }),
            )),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gk);

        let mock = attach_mock_driver(&mut ctx);
        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate step 1")));
        mock.push("val", Ok(confirmed_report()));
        mock.push("orch", Ok(step_passed_report()));
        // Gate fails; orchestrator dispatches a retry which exhausts max_step_retries = 0.
        mock.push(
            "orch",
            Ok(dispatch_report(1, "imp", "Retry after gate failure")),
        );

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        match outcome {
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason,
            } => {
                assert!(
                    reason.contains("max step retries (0) exhausted; last failure: "),
                    "unexpected reason: {reason}"
                );
                assert!(
                    reason.contains("cargo test failed: assertion error"),
                    "reason missing gate failure detail: {reason}"
                );
            }
            other => panic!("expected AwaitingOperator, got {other:?}"),
        }
    }

    struct BlockingOrchDriver {
        started: Arc<tokio::sync::Notify>,
    }

    #[async_trait::async_trait]
    impl AgentDriver for BlockingOrchDriver {
        async fn run_turn(
            &self,
            _inv: &AgentInvocation,
            _mcp: &McpGatekeeper,
            _stream: &LiveStreamHub,
        ) -> crate::Result<AgentReport> {
            self.started.notify_one();
            std::future::pending::<()>().await;
            unreachable!()
        }
    }

    #[tokio::test]
    async fn pass_check_reject_survives_interrupt_and_restart() {
        let dir = tempfile::tempdir().unwrap();
        let make_ctx = || {
            let mut ctx = test_context(
                dir.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp"]),
                ],
            );
            ctx.project.validation_mode = ValidationMode::GateAndOperator;
            ctx.project.max_step_retries = 2;
            ctx
        };

        // Run 1: reach PassCheck and halt awaiting operator decision.
        let mut ctx1 = make_ctx();
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock1.push("imp", Ok(complete_report()));
        mock1.push("orch", Ok(step_passed_report()));

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome1,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        // Record PassCheck rejection on disk, then cancel while the next orchestrator turn is in flight.
        let mut st = checkpoints.load_state().unwrap().unwrap();
        st.operator_decision = Some(OperatorDecision::Reject {
            feedback: "fix edge case".to_string(),
        });
        checkpoints.save_state(&st).unwrap();

        let mut ctx2 = make_ctx();
        let started = Arc::new(tokio::sync::Notify::new());
        let blocking: Arc<dyn AgentDriver> = Arc::new(BlockingOrchDriver {
            started: Arc::clone(&started),
        });
        ctx2.drivers = DriverSet {
            chat: Arc::clone(&blocking),
            cli: blocking,
        };
        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            started.notified().await;
            cancel_trigger.cancel();
        });
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel,
            )
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Interrupted);

        let interrupted_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(interrupted_state.step_statuses[0], StepStatus::InProgress);
        assert_eq!(interrupted_state.retry_count, 1);
        assert!(interrupted_state.reset_last_stage_run);
        assert!(
            interrupted_state
                .pending_notes
                .iter()
                .any(|n| n.contains("operator rejected: fix edge case")),
            "pending_notes missing rejection: {:?}",
            interrupted_state.pending_notes
        );

        // Run 3: fresh engine resumes; orchestrator sees rejection note and stage 1 dispatch is Forward.
        let mut ctx3 = make_ctx();
        let mock3 = attach_mock_driver(&mut ctx3);
        mock3.push("orch", Ok(dispatch_report(1, "imp", "Fix edge case")));
        mock3.push("imp", Ok(complete_report()));
        mock3.push("orch", Ok(step_passed_report()));

        let engine3 = WorkflowEngine::new(ctx3).unwrap();
        let outcome3 = engine3
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome3,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        let invocations = mock3.invocations();
        assert!(
            invocations[0]
                .user_prompt
                .contains("operator rejected: fix edge case"),
            "resumed orchestrator prompt missing rejection note: {}",
            invocations[0].user_prompt
        );

        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.retry_count, 1);
        assert!(final_state.pending_notes.is_empty());
        assert!(!final_state.reset_last_stage_run);
    }

    #[tokio::test]
    async fn run_stage_turn_persists_all_parallel_ok_reports_when_one_fails() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp-1", "imp-2"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        set_max_concurrency(&mut ctx, 2);

        let step_id = ctx.plan.steps[0].id.clone();
        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        mock.push(
            "orch",
            Ok(dispatch_two_implementers(Vec::new(), Vec::new())),
        );
        mock.push(
            "imp-1",
            Err(Error::Report {
                message: "imp-1 returned malformed report".to_string(),
            }),
        );
        mock.push(
            "imp-2",
            Ok(AgentReport {
                status: ReportStatus::Complete,
                summary: "imp-2 finished cleanly".to_string(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        mock.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Escalate,
                summary: "escalating after imp-1 protocol violation".to_string(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: Some("imp-1 failed to report".to_string()),
                artifacts: Vec::new(),
            }),
        );

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        let reports = checkpoints.load_reports_for_id(&step_id, None).unwrap();
        assert!(
            reports.iter().any(|r| {
                r.round == 1
                    && r.stage_index == 1
                    && r.agent_id == "imp-2"
                    && r.step_id.as_deref() == Some(step_id.as_str())
                    && r.report.summary == "imp-2 finished cleanly"
            }),
            "expected imp-2 Ok report to be persisted even though imp-1 failed; got: {reports:?}"
        );
    }

    #[tokio::test]
    async fn build_engine_attaches_redactor_to_inference_control() {
        use crate::docker::InferenceControl;
        use std::sync::Mutex;

        struct CapturingInferenceControl {
            redactor: Arc<Mutex<Option<Arc<SecretRedactor>>>>,
        }

        #[async_trait::async_trait]
        impl InferenceControl for CapturingInferenceControl {
            async fn is_running(&self, _inference: &InferenceConfig) -> crate::Result<bool> {
                Ok(true)
            }

            async fn start(&self, _inference: &InferenceConfig) -> crate::Result<()> {
                Ok(())
            }

            async fn stop(&self, _inference: &InferenceConfig) -> crate::Result<()> {
                Ok(())
            }

            async fn wait_ready(&self, _inference: &InferenceConfig) -> crate::Result<()> {
                Ok(())
            }

            async fn unload(
                &self,
                _inference: &InferenceConfig,
                _model: &str,
            ) -> crate::Result<()> {
                Ok(())
            }

            fn attach_redactor(&self, redactor: Arc<SecretRedactor>) {
                *self.redactor.lock().unwrap() = Some(redactor);
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let (store, mut backends, _mock_driver, secrets) =
            init_project_with_agents(dir.path(), true);

        let agent_secret = "agent-session-secret-554433";
        secrets
            .set(
                "orrery.cloud",
                "testuser",
                &SecretValue::new(agent_secret.to_string()),
            )
            .unwrap();

        store
            .save_agent(&AgentConfig {
                agent_id: "imp".to_string(),
                display_name: "Cloud Implementer".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "cloud-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 8192,
                    keychain_service: "orrery.cloud".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            })
            .unwrap();

        let captured = Arc::new(Mutex::new(None));
        backends.inference_control = Arc::new(CapturingInferenceControl {
            redactor: Arc::clone(&captured),
        });

        let _engine = build_engine(&store, backends).await.unwrap();
        let redactor = captured
            .lock()
            .unwrap()
            .clone()
            .expect("attach_redactor should be called by build_engine");
        let redacted = redactor
            .redact(&format!("stderr leaked {agent_secret}"))
            .unwrap();
        assert_eq!(redacted, "stderr leaked [REDACTED]");
    }

    #[tokio::test]
    async fn workflow_engine_run_shuts_down_mcp_transports() {
        use crate::mcp::{McpToolSchema, McpTransport};
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct RecordingShutdownTransport {
            shutdown_calls: Arc<AtomicUsize>,
        }

        #[async_trait::async_trait]
        impl McpTransport for RecordingShutdownTransport {
            async fn list_tools(&self) -> crate::Result<Vec<McpToolSchema>> {
                Ok(Vec::new())
            }

            async fn call_tool(
                &self,
                _name: &str,
                _args: serde_json::Value,
            ) -> crate::Result<serde_json::Value> {
                Ok(serde_json::json!({}))
            }

            async fn shutdown(&self) -> crate::Result<()> {
                self.shutdown_calls.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        ctx.project.validation_mode = ValidationMode::Agents;

        let shutdown_calls = Arc::new(AtomicUsize::new(0));
        let mut gatekeeper = McpGatekeeper::new();
        gatekeeper.register(
            "srv",
            Arc::new(RecordingShutdownTransport {
                shutdown_calls: Arc::clone(&shutdown_calls),
            }),
            Vec::new(),
        );
        ctx.gatekeeper = Arc::new(gatekeeper);

        let mock = attach_mock_driver(&mut ctx);
        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(dispatch_report(2, "val", "Validate step 1")));
        mock.push(
            "val",
            Ok(AgentReport {
                status: ReportStatus::Confirmed,
                summary: "confirmed".to_string(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        mock.push("orch", Ok(step_passed_report()));

        let engine = WorkflowEngine::new(ctx).unwrap();
        let outcome = engine
            .run(RunOptions::default(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });
        assert_eq!(shutdown_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn backends_real_with_config_home_uses_custom_config_home() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use crate::security::LazySecretStore;

        let dir = tempfile::tempdir().unwrap();
        let custom_config_home = dir.path().join("custom-config-home");
        let store = ConfigStore::new(dir.path(), Some(custom_config_home.clone())).unwrap();
        store.init_project("test").unwrap();

        let global_orrery = custom_config_home.join("orrery");
        std::fs::create_dir_all(&global_orrery).unwrap();
        std::fs::write(global_orrery.join("inference.toml"), "not valid toml = [").unwrap();

        let init_calls = Arc::new(AtomicUsize::new(0));
        let init_calls_clone = Arc::clone(&init_calls);
        let lazy_secrets: Arc<dyn SecretStore> = Arc::new(LazySecretStore::new(move || {
            init_calls_clone.fetch_add(1, Ordering::SeqCst);
            Ok(Arc::new(InMemorySecretStore::new()))
        }));

        let err =
            Backends::real_with_config_home(dir.path(), Some(custom_config_home), lazy_secrets)
                .err()
                .expect("invalid global inference.toml should fail");
        assert!(
            matches!(err, Error::TomlDe { .. }),
            "expected Error::TomlDe, got: {err:?}"
        );
        assert_eq!(init_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn cancel_during_stage_after_reject_preserves_pending_notes_and_reset_flag() {
        struct BlockingStageDriver {
            stage_started: Arc<tokio::sync::Notify>,
        }

        #[async_trait::async_trait]
        impl AgentDriver for BlockingStageDriver {
            async fn run_turn(
                &self,
                inv: &AgentInvocation,
                _mcp: &McpGatekeeper,
                _stream: &LiveStreamHub,
            ) -> crate::Result<AgentReport> {
                if inv.stage_index == 0 {
                    Ok(dispatch_report(1, "imp", "Fix edge case"))
                } else {
                    self.stage_started.notify_one();
                    std::future::pending::<()>().await;
                    unreachable!()
                }
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let make_ctx = || {
            let mut ctx = test_context(
                dir.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp"]),
                ],
            );
            ctx.project.validation_mode = ValidationMode::GateAndOperator;
            ctx.project.max_step_retries = 1;
            ctx
        };

        // Run 1: reach PassCheck and halt awaiting operator decision.
        let mut ctx1 = make_ctx();
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock1.push("imp", Ok(complete_report()));
        mock1.push("orch", Ok(step_passed_report()));

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome1,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        // Record PassCheck rejection, then cancel during the subsequent stage turn.
        let mut st = checkpoints.load_state().unwrap().unwrap();
        st.operator_decision = Some(OperatorDecision::Reject {
            feedback: "fix stage cancel edge case".to_string(),
        });
        checkpoints.save_state(&st).unwrap();

        let mut ctx2 = make_ctx();
        let stage_started = Arc::new(tokio::sync::Notify::new());
        let blocking: Arc<dyn AgentDriver> = Arc::new(BlockingStageDriver {
            stage_started: Arc::clone(&stage_started),
        });
        ctx2.drivers = DriverSet {
            chat: Arc::clone(&blocking),
            cli: blocking,
        };
        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            stage_started.notified().await;
            cancel_trigger.cancel();
        });
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel,
            )
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Interrupted);

        let interrupted_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(interrupted_state.step_statuses[0], StepStatus::InProgress);
        assert_eq!(interrupted_state.retry_count, 1);
        assert!(interrupted_state.reset_last_stage_run);
        assert!(
            interrupted_state
                .pending_notes
                .iter()
                .any(|n| n.contains("operator rejected: fix stage cancel edge case")),
            "pending_notes missing rejection after stage cancel: {:?}",
            interrupted_state.pending_notes
        );

        // Run 3: resume; orchestrator sees rejection note and stage 1 dispatch is Forward (retry_count stays 1).
        let mut ctx3 = make_ctx();
        let mock3 = attach_mock_driver(&mut ctx3);
        mock3.push("orch", Ok(dispatch_report(1, "imp", "Fix edge case")));
        mock3.push("imp", Ok(complete_report()));
        mock3.push("orch", Ok(step_passed_report()));

        let engine3 = WorkflowEngine::new(ctx3).unwrap();
        let outcome3 = engine3
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome3,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        let invocations = mock3.invocations();
        assert!(
            invocations[0]
                .user_prompt
                .contains("operator rejected: fix stage cancel edge case"),
            "resumed orchestrator prompt missing rejection note: {}",
            invocations[0].user_prompt
        );

        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.retry_count, 1);
        assert!(final_state.pending_notes.is_empty());
        assert!(!final_state.reset_last_stage_run);
    }

    #[tokio::test]
    async fn orchestrator_report_error_syncs_pending_notes_without_stale_entries() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct ReportErrThenBlockDriver {
            calls: AtomicUsize,
            second_round_started: Arc<tokio::sync::Notify>,
            prompts: std::sync::Mutex<Vec<String>>,
        }

        #[async_trait::async_trait]
        impl AgentDriver for ReportErrThenBlockDriver {
            async fn run_turn(
                &self,
                inv: &AgentInvocation,
                _mcp: &McpGatekeeper,
                _stream: &LiveStreamHub,
            ) -> crate::Result<AgentReport> {
                self.prompts.lock().unwrap().push(inv.user_prompt.clone());
                let call = self.calls.fetch_add(1, Ordering::SeqCst);
                if call == 0 {
                    Err(Error::Report {
                        message: "malformed orchestrator report".to_string(),
                    })
                } else {
                    self.second_round_started.notify_one();
                    std::future::pending::<()>().await;
                    unreachable!()
                }
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let make_ctx = || {
            let mut ctx = test_context(
                dir.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp"]),
                ],
            );
            ctx.project.validation_mode = ValidationMode::GateAndOperator;
            ctx.project.max_step_retries = 2;
            ctx
        };

        // Run 1: reach PassCheck and reject so pending_notes and reset_last_stage_run are persisted.
        let mut ctx1 = make_ctx();
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock1.push("imp", Ok(complete_report()));
        mock1.push("orch", Ok(step_passed_report()));

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(matches!(
            outcome1,
            RunOutcome::AwaitingOperator { step_number: 1, .. }
        ));

        let mut st = checkpoints.load_state().unwrap().unwrap();
        st.operator_decision = Some(OperatorDecision::Reject {
            feedback: "stale pre-turn rejection".to_string(),
        });
        checkpoints.save_state(&st).unwrap();

        // Run 2: orchestrator returns Error::Report on first turn, then blocks on second turn.
        let mut ctx2 = make_ctx();
        let second_round_started = Arc::new(tokio::sync::Notify::new());
        let driver = Arc::new(ReportErrThenBlockDriver {
            calls: AtomicUsize::new(0),
            second_round_started: Arc::clone(&second_round_started),
            prompts: std::sync::Mutex::new(Vec::new()),
        });
        let dyn_driver: Arc<dyn AgentDriver> = driver.clone();
        ctx2.drivers = DriverSet {
            chat: Arc::clone(&dyn_driver),
            cli: dyn_driver,
        };
        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            second_round_started.notified().await;
            cancel_trigger.cancel();
        });

        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel,
            )
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Interrupted);

        let saved = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            saved.pending_notes.len(),
            1,
            "notes: {:?}",
            saved.pending_notes
        );
        assert!(
            saved.pending_notes[0].contains("protocol violation: malformed orchestrator report"),
            "unexpected pending note: {:?}",
            saved.pending_notes
        );
        assert!(
            !saved
                .pending_notes
                .iter()
                .any(|n| n.contains("stale pre-turn rejection")),
            "stale pre-turn note should have been cleared: {:?}",
            saved.pending_notes
        );
        assert!(
            saved.reset_last_stage_run,
            "reset_last_stage_run should remain true until a stage commits"
        );

        let prompts = driver.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 2);
        assert!(prompts[0].contains("stale pre-turn rejection"));
        assert!(prompts[1].contains("protocol violation: malformed orchestrator report"));
        assert!(!prompts[1].contains("stale pre-turn rejection"));
    }

    #[tokio::test]
    async fn parallel_stage_fatal_error_beats_report_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp-1", "imp-2"]),
                (RoleKind::Validator, &["val"]),
            ],
        );
        set_max_concurrency(&mut ctx, 2);

        let mock = attach_mock_driver(&mut ctx);
        mock.push(
            "orch",
            Ok(dispatch_two_implementers(Vec::new(), Vec::new())),
        );
        mock.push(
            "imp-1",
            Err(Error::Report {
                message: "imp-1 returned malformed report".to_string(),
            }),
        );
        mock.push(
            "imp-2",
            Err(Error::Io {
                path: dir.path().join("imp-2.log"),
                source: std::io::Error::other("imp-2 fatal io error"),
            }),
        );

        let engine = WorkflowEngine::new(ctx).unwrap();
        let err = engine
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .expect_err("fatal error in parallel stage must not be masked by Error::Report");
        assert!(
            matches!(err, Error::Io { ref source, .. } if source.to_string().contains("imp-2 fatal io error")),
            "expected fatal Error::Io, got: {err:?}"
        );
        let orch_calls = mock
            .invocations()
            .into_iter()
            .filter(|inv| inv.agent.agent_id == "orch")
            .count();
        assert_eq!(
            orch_calls, 1,
            "engine must not continue after fatal stage error"
        );
    }

    #[tokio::test]
    async fn reconstruct_step_history_ignores_incomplete_parallel_stage_on_resume() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct PartialParallelThenCancelDriver {
            orch_calls: AtomicUsize,
            second_orch_started: Arc<tokio::sync::Notify>,
        }

        #[async_trait::async_trait]
        impl AgentDriver for PartialParallelThenCancelDriver {
            async fn run_turn(
                &self,
                inv: &AgentInvocation,
                _mcp: &McpGatekeeper,
                _stream: &LiveStreamHub,
            ) -> crate::Result<AgentReport> {
                match inv.agent.agent_id.as_str() {
                    "orch" => {
                        let call = self.orch_calls.fetch_add(1, Ordering::SeqCst);
                        if call == 0 {
                            Ok(dispatch_two_implementers(Vec::new(), Vec::new()))
                        } else {
                            self.second_orch_started.notify_one();
                            std::future::pending::<()>().await;
                            unreachable!()
                        }
                    }
                    "imp-1" => Ok(complete_report()),
                    "imp-2" => Err(Error::Report {
                        message: "imp-2 returned malformed report".to_string(),
                    }),
                    other => panic!("unexpected agent {other}"),
                }
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let make_ctx = || {
            let mut ctx = test_context(
                dir.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp-1", "imp-2"]),
                    (RoleKind::Validator, &["val"]),
                ],
            );
            set_max_concurrency(&mut ctx, 2);
            ctx.project.max_step_retries = 0;
            ctx
        };

        // Run 1: round 1 has imp-1 Ok (persisted) and imp-2 Error::Report; round 2 cancels in orchestrator.
        let mut ctx1 = make_ctx();
        let step_id = ctx1.plan.steps[0].id.clone();
        let checkpoints = ctx1.checkpoints.clone();
        let second_orch_started = Arc::new(tokio::sync::Notify::new());
        let driver1: Arc<dyn AgentDriver> = Arc::new(PartialParallelThenCancelDriver {
            orch_calls: AtomicUsize::new(0),
            second_orch_started: Arc::clone(&second_orch_started),
        });
        ctx1.drivers = DriverSet {
            chat: Arc::clone(&driver1),
            cli: driver1,
        };

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            second_orch_started.notified().await;
            cancel_trigger.cancel();
        });
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel,
            )
            .await
            .unwrap();
        assert_eq!(outcome1, RunOutcome::Interrupted);

        // imp-1's round-1 report must be persisted on disk.
        let reports_after_cancel = checkpoints.load_reports_for_id(&step_id, None).unwrap();
        assert!(
            reports_after_cancel
                .iter()
                .any(|r| r.round == 1 && r.stage_index == 1 && r.agent_id == "imp-1"),
            "expected imp-1 round-1 report on disk: {reports_after_cancel:?}"
        );

        // Run 2: resume; dispatching stage 1 must be treated as Forward (retry_count == 0, not exhausted).
        let mut ctx2 = make_ctx();
        let mock2 = attach_mock_driver(&mut ctx2);
        mock2.push(
            "orch",
            Ok(dispatch_two_implementers(Vec::new(), Vec::new())),
        );
        mock2.push("imp-1", Ok(complete_report()));
        mock2.push("imp-2", Ok(complete_report()));
        mock2.push("orch", Ok(dispatch_report(2, "val", "Validate step 1")));
        mock2.push("val", Ok(confirmed_report()));
        mock2.push("orch", Ok(step_passed_report()));

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });

        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            final_state.retry_count, 0,
            "resumed dispatch after incomplete parallel stage must be Forward"
        );

        // imp-1's round-1 report file remains on disk.
        let final_reports = checkpoints.load_reports_for_id(&step_id, None).unwrap();
        assert!(
            final_reports
                .iter()
                .any(|r| r.round == 1 && r.stage_index == 1 && r.agent_id == "imp-1"),
            "expected imp-1 round-1 report to remain on disk: {final_reports:?}"
        );
    }

    #[tokio::test]
    async fn reconstruct_step_history_preserves_subset_allocated_implementer_on_resume() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        // (a) Subset-allocated Implementer run after Validator is preserved on resume so
        // `agents_pass_rule` rejects `StepPassed` until a new Validator turn confirms.
        struct ImpValImpThenCancelDriver {
            orch_calls: AtomicUsize,
            cancel_orch_started: Arc<tokio::sync::Notify>,
        }

        #[async_trait::async_trait]
        impl AgentDriver for ImpValImpThenCancelDriver {
            async fn run_turn(
                &self,
                inv: &AgentInvocation,
                _mcp: &McpGatekeeper,
                _stream: &LiveStreamHub,
            ) -> crate::Result<AgentReport> {
                match inv.agent.agent_id.as_str() {
                    "orch" => match self.orch_calls.fetch_add(1, Ordering::SeqCst) {
                        0 => Ok(dispatch_report(1, "imp-1", "Implement step 1")),
                        1 => Ok(dispatch_report(2, "val", "Validate step 1")),
                        2 => Ok(dispatch_report(1, "imp-1", "Follow-up implement step 1")),
                        _ => {
                            self.cancel_orch_started.notify_one();
                            std::future::pending::<()>().await;
                            unreachable!()
                        }
                    },
                    "imp-1" => Ok(complete_report()),
                    "val" => Ok(confirmed_report()),
                    other => panic!("unexpected agent {other}"),
                }
            }
        }

        let dir_a = tempfile::tempdir().unwrap();
        let make_ctx_a = || {
            let mut ctx = test_context(
                dir_a.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp-1", "imp-2"]),
                    (RoleKind::Validator, &["val"]),
                ],
            );
            ctx.project.max_step_retries = 1;
            ctx
        };

        let mut ctx_a1 = make_ctx_a();
        let cancel_ready_a = Arc::new(tokio::sync::Notify::new());
        let driver_a1: Arc<dyn AgentDriver> = Arc::new(ImpValImpThenCancelDriver {
            orch_calls: AtomicUsize::new(0),
            cancel_orch_started: Arc::clone(&cancel_ready_a),
        });
        ctx_a1.drivers = DriverSet {
            chat: Arc::clone(&driver_a1),
            cli: driver_a1,
        };

        let engine_a1 = WorkflowEngine::new(ctx_a1).unwrap();
        let cancel_a = CancellationToken::new();
        let cancel_a_trigger = cancel_a.clone();
        tokio::spawn(async move {
            cancel_ready_a.notified().await;
            cancel_a_trigger.cancel();
        });
        let outcome_a1 = engine_a1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel_a,
            )
            .await
            .unwrap();
        assert_eq!(outcome_a1, RunOutcome::Interrupted);

        let mut ctx_a2 = make_ctx_a();
        let mock_a2 = attach_mock_driver(&mut ctx_a2);
        mock_a2.push("orch", Ok(step_passed_report()));
        mock_a2.push("orch", Ok(dispatch_report(2, "val", "Re-validate step 1")));
        mock_a2.push("val", Ok(confirmed_report()));
        mock_a2.push("orch", Ok(step_passed_report()));

        let engine_a2 = WorkflowEngine::new(ctx_a2).unwrap();
        let outcome_a2 = engine_a2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome_a2, RunOutcome::Completed { steps_passed: 1 });

        let orch_invocations_a2: Vec<_> = mock_a2
            .invocations()
            .into_iter()
            .filter(|inv| inv.agent.agent_id == "orch")
            .collect();
        assert_eq!(orch_invocations_a2.len(), 3);
        assert!(
            orch_invocations_a2[1]
                .user_prompt
                .contains("an implementer stage ran after the last validator stage"),
            "expected agents_pass_rule rejection in prompt, got: {}",
            orch_invocations_a2[1].user_prompt
        );

        // (b) Subset-allocated Implementer run is preserved in `last_stage_run` on resume so
        // re-dispatching stage 1 is classified as Retry and exhausts `max_step_retries = 0`.
        struct SingleSubsetImpThenCancelDriver {
            orch_calls: AtomicUsize,
            cancel_orch_started: Arc<tokio::sync::Notify>,
        }

        #[async_trait::async_trait]
        impl AgentDriver for SingleSubsetImpThenCancelDriver {
            async fn run_turn(
                &self,
                inv: &AgentInvocation,
                _mcp: &McpGatekeeper,
                _stream: &LiveStreamHub,
            ) -> crate::Result<AgentReport> {
                match inv.agent.agent_id.as_str() {
                    "orch" => {
                        if self.orch_calls.fetch_add(1, Ordering::SeqCst) == 0 {
                            Ok(dispatch_report(1, "imp-1", "Implement step 1"))
                        } else {
                            self.cancel_orch_started.notify_one();
                            std::future::pending::<()>().await;
                            unreachable!()
                        }
                    }
                    "imp-1" => Ok(complete_report()),
                    other => panic!("unexpected agent {other}"),
                }
            }
        }

        let dir_b = tempfile::tempdir().unwrap();
        let make_ctx_b = || {
            let mut ctx = test_context(
                dir_b.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp-1", "imp-2"]),
                    (RoleKind::Validator, &["val"]),
                ],
            );
            ctx.project.max_step_retries = 0;
            ctx
        };

        let mut ctx_b1 = make_ctx_b();
        let cancel_ready_b = Arc::new(tokio::sync::Notify::new());
        let driver_b1: Arc<dyn AgentDriver> = Arc::new(SingleSubsetImpThenCancelDriver {
            orch_calls: AtomicUsize::new(0),
            cancel_orch_started: Arc::clone(&cancel_ready_b),
        });
        ctx_b1.drivers = DriverSet {
            chat: Arc::clone(&driver_b1),
            cli: driver_b1,
        };

        let engine_b1 = WorkflowEngine::new(ctx_b1).unwrap();
        let cancel_b = CancellationToken::new();
        let cancel_b_trigger = cancel_b.clone();
        tokio::spawn(async move {
            cancel_ready_b.notified().await;
            cancel_b_trigger.cancel();
        });
        let outcome_b1 = engine_b1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel_b,
            )
            .await
            .unwrap();
        assert_eq!(outcome_b1, RunOutcome::Interrupted);

        let mut ctx_b2 = make_ctx_b();
        let mock_b2 = attach_mock_driver(&mut ctx_b2);
        mock_b2.push("orch", Ok(dispatch_report(1, "imp-1", "Retry step 1")));

        let engine_b2 = WorkflowEngine::new(ctx_b2).unwrap();
        let outcome_b2 = engine_b2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        match outcome_b2 {
            RunOutcome::AwaitingOperator { reason, .. } => {
                assert!(
                    reason.contains("max step retries (0) exhausted"),
                    "expected max step retries (0) exhausted, got: {reason}"
                );
            }
            other => panic!("expected AwaitingOperator, got {other:?}"),
        }
        assert_eq!(
            mock_b2.invocations().len(),
            1,
            "exhausted retry must halt before invoking imp-1 again"
        );
    }

    #[tokio::test]
    async fn reconstruct_step_history_excludes_partial_validator_fanout_on_resume() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct PartialValidatorFanoutThenCancelDriver {
            orch_calls: AtomicUsize,
            cancel_orch_started: Arc<tokio::sync::Notify>,
        }

        #[async_trait::async_trait]
        impl AgentDriver for PartialValidatorFanoutThenCancelDriver {
            async fn run_turn(
                &self,
                inv: &AgentInvocation,
                _mcp: &McpGatekeeper,
                _stream: &LiveStreamHub,
            ) -> crate::Result<AgentReport> {
                match inv.agent.agent_id.as_str() {
                    "orch" => match self.orch_calls.fetch_add(1, Ordering::SeqCst) {
                        0 => Ok(dispatch_report(1, "imp", "Implement step 1")),
                        1 => Ok(dispatch_report(2, "val-1", "Validate step 1")),
                        _ => {
                            self.cancel_orch_started.notify_one();
                            std::future::pending::<()>().await;
                            unreachable!()
                        }
                    },
                    "imp" => Ok(complete_report()),
                    "val-1" => Ok(confirmed_report()),
                    "val-2" => Err(Error::Report {
                        message: "val-2 returned malformed report".to_string(),
                    }),
                    other => panic!("unexpected agent {other}"),
                }
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let make_ctx = || {
            let mut ctx = test_context(
                dir.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp"]),
                    (RoleKind::Validator, &["val-1", "val-2"]),
                ],
            );
            set_max_concurrency(&mut ctx, 2);
            ctx
        };

        let mut ctx1 = make_ctx();
        let step_id = ctx1.plan.steps[0].id.clone();
        let checkpoints = ctx1.checkpoints.clone();
        let cancel_ready = Arc::new(tokio::sync::Notify::new());
        let driver1: Arc<dyn AgentDriver> = Arc::new(PartialValidatorFanoutThenCancelDriver {
            orch_calls: AtomicUsize::new(0),
            cancel_orch_started: Arc::clone(&cancel_ready),
        });
        ctx1.drivers = DriverSet {
            chat: Arc::clone(&driver1),
            cli: driver1,
        };

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let cancel = CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            cancel_ready.notified().await;
            cancel_trigger.cancel();
        });
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel,
            )
            .await
            .unwrap();
        assert_eq!(outcome1, RunOutcome::Interrupted);

        // val-1's round-2 report must be persisted on disk.
        let reports_after_cancel = checkpoints.load_reports_for_id(&step_id, None).unwrap();
        assert!(
            reports_after_cancel
                .iter()
                .any(|r| r.round == 2 && r.stage_index == 2 && r.agent_id == "val-1"),
            "expected val-1 round-2 report on disk: {reports_after_cancel:?}"
        );

        // Resume: StepPassed must be rejected because partial validator fanout is excluded,
        // and re-dispatching Validator with both val-1 and val-2 confirming completes with retry_count == 0.
        let mut ctx2 = make_ctx();
        let mock2 = attach_mock_driver(&mut ctx2);
        mock2.push("orch", Ok(step_passed_report()));
        mock2.push("orch", Ok(dispatch_report(2, "val-1", "Validate step 1")));
        mock2.push("val-1", Ok(confirmed_report()));
        mock2.push("val-2", Ok(confirmed_report()));
        mock2.push("orch", Ok(step_passed_report()));

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });

        let orch_invocations: Vec<_> = mock2
            .invocations()
            .into_iter()
            .filter(|inv| inv.agent.agent_id == "orch")
            .collect();
        assert_eq!(orch_invocations.len(), 3);
        assert!(
            orch_invocations[1]
                .user_prompt
                .contains("no validator stage has run in this step"),
            "expected agents_pass_rule rejection in prompt, got: {}",
            orch_invocations[1].user_prompt
        );

        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(
            final_state.retry_count, 0,
            "resumed validator dispatch after partial validator fanout must be Forward"
        );
    }

    #[tokio::test]
    async fn on_halt_runs_when_step_pass_halts_after_pass_check_or_step_pass_approve() {
        let dir = tempfile::tempdir().unwrap();
        let make_ctx = || {
            let mut ctx = test_context(
                dir.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp"]),
                ],
            );
            ctx.project.validation_mode = ValidationMode::GateAndOperator;
            ctx.project.hooks.on_step_pass = Some(HookConfig {
                tool: "git:commit".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            ctx.project.hooks.on_halt = Some(HookConfig {
                tool: "notify:halt".to_string(),
                on_failure: HookFailure::Warn,
                args: Default::default(),
            });
            let git_transport = Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": "commit failed" }]
                }),
            ));
            let notify_transport = Arc::new(MockMcpTransport::new("notify").with_tool(
                "halt",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "notified" }]
                }),
            ));
            let mut gk = McpGatekeeper::new();
            gk.register("git", git_transport.clone(), Vec::new());
            gk.register("notify", notify_transport.clone(), Vec::new());
            ctx.gatekeeper = Arc::new(gk);
            (ctx, git_transport, notify_transport)
        };

        // (a) Run 1 reaches PassCheck and runs on_halt once.
        let (mut ctx1, git1, notify1) = make_ctx();
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock1.push("imp", Ok(complete_report()));
        mock1.push("orch", Ok(step_passed_report()));

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome1,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: super::PASS_CHECK_AWAITING_REASON.to_string(),
            }
        );
        assert!(git1.calls().is_empty());
        assert_eq!(notify1.calls().len(), 1);
        assert_eq!(notify1.calls()[0].0, "halt");

        // (b) Approve PassCheck -> Run 2 invokes git:commit (fails with Halt) -> AwaitingOperator + on_halt.
        let mut st = checkpoints.load_state().unwrap().unwrap();
        st.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&st).unwrap();

        let (mut ctx2, git2, notify2) = make_ctx();
        let mock2 = attach_mock_driver(&mut ctx2);
        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome2,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: super::STEP_PASS_HOOK_AWAITING_REASON.to_string(),
            }
        );
        assert!(mock2.invocations().is_empty());
        assert_eq!(git2.calls().len(), 1);
        assert_eq!(git2.calls()[0].0, "commit");
        assert_eq!(notify2.calls().len(), 1);
        assert_eq!(notify2.calls()[0].0, "halt");

        // (c) Approve StepPassHook -> Run 3 retries git:commit (fails again) -> AwaitingOperator + on_halt.
        let mut st = checkpoints.load_state().unwrap().unwrap();
        st.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&st).unwrap();

        let (mut ctx3, git3, notify3) = make_ctx();
        let mock3 = attach_mock_driver(&mut ctx3);
        let engine3 = WorkflowEngine::new(ctx3).unwrap();
        let outcome3 = engine3
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome3,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: super::STEP_PASS_HOOK_AWAITING_REASON.to_string(),
            }
        );
        assert!(mock3.invocations().is_empty());
        assert_eq!(git3.calls().len(), 1);
        assert_eq!(git3.calls()[0].0, "commit");
        assert_eq!(notify3.calls().len(), 1);
        assert_eq!(notify3.calls()[0].0, "halt");

        // (d) Run 4 with operator_decision == None re-enters AwaitingOperator without running on_halt.
        let st = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(st.operator_decision, None);

        let (mut ctx4, git4, notify4) = make_ctx();
        let mock4 = attach_mock_driver(&mut ctx4);
        let engine4 = WorkflowEngine::new(ctx4).unwrap();
        let outcome4 = engine4
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome4,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: super::STEP_PASS_HOOK_AWAITING_REASON.to_string(),
            }
        );
        assert!(mock4.invocations().is_empty());
        assert!(git4.calls().is_empty());
        assert!(notify4.calls().is_empty());
    }

    #[tokio::test]
    async fn cancel_during_halt_hook_clears_pending_notes_and_reset_flag() {
        let dir = tempfile::tempdir().unwrap();
        let make_ctx = || {
            let mut ctx = test_context(
                dir.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp"]),
                ],
            );
            ctx.project.validation_mode = ValidationMode::GateAndOperator;
            ctx.project.max_step_retries = 2;
            ctx
        };

        // Run 1: reach PassCheck and halt awaiting operator decision.
        let mut ctx1 = make_ctx();
        let checkpoints = ctx1.checkpoints.clone();
        let mock1 = attach_mock_driver(&mut ctx1);
        mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
        mock1.push("imp", Ok(complete_report()));
        mock1.push("orch", Ok(step_passed_report()));

        let engine1 = WorkflowEngine::new(ctx1).unwrap();
        let outcome1 = engine1
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome1,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: super::PASS_CHECK_AWAITING_REASON.to_string(),
            }
        );

        // Record PassCheck Reject, then resume with orchestrator returning Escalate("stuck")
        // and on_halt blocked via BlockingMcpTransport; cancel during on_halt.
        let mut st = checkpoints.load_state().unwrap().unwrap();
        st.operator_decision = Some(OperatorDecision::Reject {
            feedback: "needs fix".to_string(),
        });
        checkpoints.save_state(&st).unwrap();

        let mut ctx2 = make_ctx();
        ctx2.project.hooks.on_halt = Some(HookConfig {
            tool: "notify:halt".to_string(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });
        let halt_started = Arc::new(tokio::sync::Notify::new());
        let mut gk2 = McpGatekeeper::new();
        gk2.register(
            "notify",
            Arc::new(BlockingMcpTransport {
                started: Arc::clone(&halt_started),
            }),
            Vec::new(),
        );
        ctx2.gatekeeper = Arc::new(gk2);
        let mock2 = attach_mock_driver(&mut ctx2);
        mock2.push("orch", Ok(escalate_report("stuck")));

        let engine2 = WorkflowEngine::new(ctx2).unwrap();
        let cancel2 = CancellationToken::new();
        let cancel2_trigger = cancel2.clone();
        tokio::spawn(async move {
            halt_started.notified().await;
            cancel2_trigger.cancel();
        });
        let outcome2 = engine2
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel2,
            )
            .await
            .unwrap();
        assert_eq!(outcome2, RunOutcome::Interrupted);

        let mut st2 = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(st2.step_statuses[0], StepStatus::AwaitingOperator);
        assert!(
            st2.pending_notes.is_empty(),
            "expected pending_notes to be cleared before on_halt, got: {:?}",
            st2.pending_notes
        );
        assert!(!st2.reset_last_stage_run);

        // Record Approve (HaltOrEscalation -> InProgress), cancel on the next orchestrator turn.
        st2.operator_decision = Some(OperatorDecision::Approve);
        checkpoints.save_state(&st2).unwrap();

        let mut ctx3 = make_ctx();
        let orch_started = Arc::new(tokio::sync::Notify::new());
        let blocking: Arc<dyn AgentDriver> = Arc::new(BlockingOrchDriver {
            started: Arc::clone(&orch_started),
        });
        ctx3.drivers = DriverSet {
            chat: Arc::clone(&blocking),
            cli: blocking,
        };
        let engine3 = WorkflowEngine::new(ctx3).unwrap();
        let cancel3 = CancellationToken::new();
        let cancel3_trigger = cancel3.clone();
        tokio::spawn(async move {
            orch_started.notified().await;
            cancel3_trigger.cancel();
        });
        let outcome3 = engine3
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                cancel3,
            )
            .await
            .unwrap();
        assert_eq!(outcome3, RunOutcome::Interrupted);

        let st3 = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(st3.step_statuses[0], StepStatus::InProgress);
        assert!(
            st3.pending_notes.is_empty(),
            "expected pending_notes to remain empty after cancel, got: {:?}",
            st3.pending_notes
        );
        assert!(!st3.reset_last_stage_run);

        // Resume and verify the orchestrator prompt does not contain the stale "needs fix" note.
        let mut ctx4 = make_ctx();
        let mock4 = attach_mock_driver(&mut ctx4);
        mock4.push("orch", Ok(step_passed_report()));

        let engine4 = WorkflowEngine::new(ctx4).unwrap();
        let outcome4 = engine4
            .run(
                RunOptions {
                    wait_for_operator: false,
                    ..Default::default()
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(
            outcome4,
            RunOutcome::AwaitingOperator {
                step_number: 1,
                reason: super::PASS_CHECK_AWAITING_REASON.to_string(),
            }
        );

        let orch_invocations: Vec<_> = mock4
            .invocations()
            .into_iter()
            .filter(|inv| inv.agent.agent_id == "orch")
            .collect();
        assert_eq!(orch_invocations.len(), 1);
        assert!(
            !orch_invocations[0].user_prompt.contains("needs fix"),
            "resumed orchestrator prompt must not contain stale rejection note: {}",
            orch_invocations[0].user_prompt
        );
    }

    #[tokio::test]
    async fn live_halt_after_pass_check_reject_syncs_last_stage_run() {
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = test_context(
            dir.path(),
            &[
                (RoleKind::Orchestrator, &["orch"]),
                (RoleKind::Implementer, &["imp"]),
            ],
        );
        ctx.project.validation_mode = ValidationMode::GateAndOperator;
        ctx.project.max_step_retries = 2;
        ctx.project.hooks.on_step_retry = Some(HookConfig {
            tool: "git:reset".to_string(),
            on_failure: HookFailure::Halt,
            args: Default::default(),
        });

        let retry_transport = Arc::new(MockMcpTransport::new("git").with_tool(
            "reset",
            serde_json::json!({
                "content": [{ "type": "text", "text": "reset ok" }]
            }),
        ));
        let mut gk = McpGatekeeper::new();
        gk.register("git", Arc::clone(&retry_transport) as _, Vec::new());
        ctx.gatekeeper = Arc::new(gk);

        let checkpoints = ctx.checkpoints.clone();
        let mock = attach_mock_driver(&mut ctx);

        // Initial Stage 1 completion -> PassCheck (receives live Reject("try again")).
        mock.push("orch", Ok(dispatch_report(1, "imp", "Implement initial")));
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(step_passed_report()));
        // After PassCheck Reject, orchestrator escalates before any stage commits
        // -> HaltOrEscalation (receives live Approve).
        mock.push("orch", Ok(escalate_report("need guidance")));
        // After HaltOrEscalation Approve, orchestrator dispatches Stage 1 -> must be Retry.
        mock.push(
            "orch",
            Ok(dispatch_report(1, "imp", "Implement after guidance")),
        );
        mock.push("imp", Ok(complete_report()));
        mock.push("orch", Ok(step_passed_report()));

        let engine = Arc::new(WorkflowEngine::new(ctx).unwrap());
        let mut events_rx = engine.subscribe();
        let op_tx = engine.operator_sender();

        let run_handle = {
            let engine = Arc::clone(&engine);
            tokio::spawn(async move {
                engine
                    .run(
                        RunOptions {
                            wait_for_operator: true,
                            ..Default::default()
                        },
                        CancellationToken::new(),
                    )
                    .await
            })
        };

        let decisions = [
            (
                super::PASS_CHECK_AWAITING_REASON,
                OperatorDecision::Reject {
                    feedback: "try again".to_string(),
                },
            ),
            ("need guidance", OperatorDecision::Approve),
            (super::PASS_CHECK_AWAITING_REASON, OperatorDecision::Approve),
        ];

        for (expected_reason, decision) in decisions {
            loop {
                if let EngineEvent::AwaitingOperator { reason, .. } =
                    events_rx.recv().await.unwrap()
                {
                    assert_eq!(reason, expected_reason);
                    op_tx.send(decision).await.unwrap();
                    break;
                }
            }
        }

        let outcome = run_handle.await.unwrap().unwrap();
        assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });

        let retry_calls = retry_transport.calls();
        assert_eq!(
            retry_calls.len(),
            1,
            "expected Stage 1 dispatch after live HaltOrEscalation Approve to fire on_step_retry once"
        );
        assert_eq!(retry_calls[0].0, "reset");
        assert_eq!(retry_calls[0].1["orrery"]["event"], "step_retry");

        let final_state = checkpoints.load_state().unwrap().unwrap();
        assert_eq!(final_state.retry_count, 1);
        assert_eq!(final_state.step_statuses[0], StepStatus::Passed);
    }

    #[tokio::test]
    async fn max_step_retries_zero_recovers_after_operator_decision_and_rehalts_on_second_retry() {
        let stages = &[
            (RoleKind::Orchestrator, &["orch"][..]),
            (RoleKind::Implementer, &["imp"][..]),
            (RoleKind::Validator, &["val"][..]),
        ];

        // (a) Stored Approve after "max step retries (0) exhausted" + cancel during orchestrator
        // turn preserves allow_recovery_retry across resume, permits one Stage 1 recovery dispatch,
        // clears allow_recovery_retry on commit, and re-halts on a second retry without approval.
        {
            let dir = tempfile::tempdir().unwrap();
            let make_ctx = || {
                let mut ctx = test_context(dir.path(), stages);
                ctx.project.max_step_retries = 0;
                ctx
            };

            let mut ctx1 = make_ctx();
            let checkpoints = ctx1.checkpoints.clone();
            let mock1 = attach_mock_driver(&mut ctx1);
            mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement 1")));
            mock1.push("imp", Ok(complete_report()));
            mock1.push("orch", Ok(dispatch_report(2, "val", "Validate 1")));
            mock1.push("val", Ok(denied_report("initial failure")));
            mock1.push("orch", Ok(dispatch_report(1, "imp", "Retry 1")));

            let engine1 = WorkflowEngine::new(ctx1).unwrap();
            let outcome1 = engine1
                .run(RunOptions::default(), CancellationToken::new())
                .await
                .unwrap();
            match outcome1 {
                RunOutcome::AwaitingOperator {
                    step_number: 1,
                    reason,
                } => assert!(
                    reason.contains("max step retries (0) exhausted"),
                    "unexpected reason: {reason}"
                ),
                other => panic!("expected AwaitingOperator, got {other:?}"),
            }

            let mut st1 = checkpoints.load_state().unwrap().unwrap();
            assert!(!st1.allow_recovery_retry);
            st1.operator_decision = Some(OperatorDecision::Approve);
            checkpoints.save_state(&st1).unwrap();

            // Cancel during the orchestrator turn right after stored Approve is applied.
            let mut ctx2 = make_ctx();
            let orch_started = Arc::new(tokio::sync::Notify::new());
            let blocking: Arc<dyn AgentDriver> = Arc::new(BlockingOrchDriver {
                started: Arc::clone(&orch_started),
            });
            ctx2.drivers = DriverSet {
                chat: Arc::clone(&blocking),
                cli: blocking,
            };
            let engine2 = WorkflowEngine::new(ctx2).unwrap();
            let cancel2 = CancellationToken::new();
            let cancel2_trigger = cancel2.clone();
            tokio::spawn(async move {
                orch_started.notified().await;
                cancel2_trigger.cancel();
            });
            let outcome2 = engine2.run(RunOptions::default(), cancel2).await.unwrap();
            assert_eq!(outcome2, RunOutcome::Interrupted);

            let st2 = checkpoints.load_state().unwrap().unwrap();
            assert_eq!(st2.step_statuses[0], StepStatus::InProgress);
            assert_eq!(st2.retry_count, 0);
            assert!(
                st2.allow_recovery_retry,
                "allow_recovery_retry must persist across cancel before stage commit"
            );

            // Resume: Stage 1 recovery executes and commits (clearing allow_recovery_retry),
            // then Validator denies again and a second Stage 1 retry re-halts.
            let mut ctx3 = make_ctx();
            let mock3 = attach_mock_driver(&mut ctx3);
            mock3.push("orch", Ok(dispatch_report(1, "imp", "Recovery retry")));
            mock3.push("imp", Ok(complete_report()));
            mock3.push("orch", Ok(dispatch_report(2, "val", "Validate 2")));
            mock3.push("val", Ok(denied_report("still broken")));
            mock3.push("orch", Ok(dispatch_report(1, "imp", "Second retry")));

            let engine3 = WorkflowEngine::new(ctx3).unwrap();
            let outcome3 = engine3
                .run(RunOptions::default(), CancellationToken::new())
                .await
                .unwrap();
            match outcome3 {
                RunOutcome::AwaitingOperator {
                    step_number: 1,
                    reason,
                } => assert!(
                    reason.contains("max step retries (0) exhausted"),
                    "unexpected re-halt reason: {reason}"
                ),
                other => panic!("expected re-halt AwaitingOperator, got {other:?}"),
            }

            let st3 = checkpoints.load_state().unwrap().unwrap();
            assert!(!st3.allow_recovery_retry);
            assert!(
                mock3
                    .invocations()
                    .iter()
                    .any(|inv| inv.agent.agent_id == "imp"),
                "expected resumed Stage 1 recovery dispatch to execute"
            );
            assert!(
                mock3
                    .invocations()
                    .iter()
                    .any(|inv| inv.agent.agent_id == "val"),
                "expected Stage 2 validation to execute after recovery commit"
            );
        }

        // (b) Stored HaltOrEscalation Reject { feedback } recovers and passes with max_step_retries = 0.
        {
            let dir = tempfile::tempdir().unwrap();
            let make_ctx = || {
                let mut ctx = test_context(dir.path(), stages);
                ctx.project.max_step_retries = 0;
                ctx
            };

            let mut ctx1 = make_ctx();
            let checkpoints = ctx1.checkpoints.clone();
            let mock1 = attach_mock_driver(&mut ctx1);
            mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement 1")));
            mock1.push("imp", Ok(complete_report()));
            mock1.push("orch", Ok(dispatch_report(2, "val", "Validate 1")));
            mock1.push("val", Ok(denied_report("initial failure")));
            mock1.push("orch", Ok(dispatch_report(1, "imp", "Retry 1")));

            let engine1 = WorkflowEngine::new(ctx1).unwrap();
            let outcome1 = engine1
                .run(RunOptions::default(), CancellationToken::new())
                .await
                .unwrap();
            assert!(matches!(
                outcome1,
                RunOutcome::AwaitingOperator { step_number: 1, .. }
            ));

            let mut st1 = checkpoints.load_state().unwrap().unwrap();
            st1.operator_decision = Some(OperatorDecision::Reject {
                feedback: "apply fix B".to_string(),
            });
            checkpoints.save_state(&st1).unwrap();

            let mut ctx2 = make_ctx();
            let mock2 = attach_mock_driver(&mut ctx2);
            script_passing_step(&mock2, "orch", "imp", "val");

            let engine2 = WorkflowEngine::new(ctx2).unwrap();
            let outcome2 = engine2
                .run(RunOptions::default(), CancellationToken::new())
                .await
                .unwrap();
            assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });

            let final_state = checkpoints.load_state().unwrap().unwrap();
            assert_eq!(final_state.step_statuses[0], StepStatus::Passed);
            assert!(!final_state.allow_recovery_retry);
            assert_eq!(final_state.retry_count, 1);
        }

        // (c) Stored StepPassHook Reject { feedback } runs Stage 1 recovery with max_step_retries = 0
        // and passes once on_step_pass succeeds.
        {
            let dir = tempfile::tempdir().unwrap();

            let mut ctx1 = test_context(dir.path(), stages);
            ctx1.project.max_step_retries = 0;
            ctx1.project.hooks.on_step_pass = Some(HookConfig {
                tool: "git:commit".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            let mut gk1 = McpGatekeeper::new();
            gk1.register(
                "git",
                Arc::new(MockMcpTransport::new("git").with_tool(
                    "commit",
                    serde_json::json!({
                        "isError": true,
                        "content": [{ "type": "text", "text": "commit failed" }]
                    }),
                )),
                Vec::new(),
            );
            ctx1.gatekeeper = Arc::new(gk1);
            let checkpoints = ctx1.checkpoints.clone();
            let mock1 = attach_mock_driver(&mut ctx1);
            script_passing_step(&mock1, "orch", "imp", "val");

            let engine1 = WorkflowEngine::new(ctx1).unwrap();
            let outcome1 = engine1
                .run(RunOptions::default(), CancellationToken::new())
                .await
                .unwrap();
            assert_eq!(
                outcome1,
                RunOutcome::AwaitingOperator {
                    step_number: 1,
                    reason: super::STEP_PASS_HOOK_AWAITING_REASON.to_string(),
                }
            );

            let mut st1 = checkpoints.load_state().unwrap().unwrap();
            st1.operator_decision = Some(OperatorDecision::Reject {
                feedback: "fix hook error".to_string(),
            });
            checkpoints.save_state(&st1).unwrap();

            let mut ctx2 = test_context(dir.path(), stages);
            ctx2.project.max_step_retries = 0;
            ctx2.project.hooks.on_step_pass = Some(HookConfig {
                tool: "git:commit".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            let mut gk2 = McpGatekeeper::new();
            gk2.register(
                "git",
                Arc::new(MockMcpTransport::new("git").with_tool(
                    "commit",
                    serde_json::json!({
                        "content": [{ "type": "text", "text": "committed" }]
                    }),
                )),
                Vec::new(),
            );
            ctx2.gatekeeper = Arc::new(gk2);
            let mock2 = attach_mock_driver(&mut ctx2);
            script_passing_step(&mock2, "orch", "imp", "val");

            let engine2 = WorkflowEngine::new(ctx2).unwrap();
            let outcome2 = engine2
                .run(RunOptions::default(), CancellationToken::new())
                .await
                .unwrap();
            assert_eq!(outcome2, RunOutcome::Completed { steps_passed: 1 });

            let final_state = checkpoints.load_state().unwrap().unwrap();
            assert_eq!(final_state.step_statuses[0], StepStatus::Passed);
            assert!(!final_state.allow_recovery_retry);
            assert_eq!(final_state.retry_count, 1);
        }
    }

    #[tokio::test]
    async fn cancel_during_step_defer_preserves_pass_check_and_step_pass_hook_context() {
        // (a) PassCheck (GateAndOperator) -> OperatorDecision::Defer -> cancel during on_step_defer.
        {
            let dir = tempfile::tempdir().unwrap();
            let stages = &[
                (RoleKind::Orchestrator, &["orch"][..]),
                (RoleKind::Implementer, &["imp"][..]),
            ];

            let mut ctx1 = test_context(dir.path(), stages);
            ctx1.project.validation_mode = ValidationMode::GateAndOperator;
            let checkpoints = ctx1.checkpoints.clone();
            let mock1 = attach_mock_driver(&mut ctx1);
            mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
            mock1.push("imp", Ok(complete_report()));
            mock1.push("orch", Ok(step_passed_report()));

            let engine1 = WorkflowEngine::new(ctx1).unwrap();
            let outcome1 = engine1
                .run(
                    RunOptions {
                        wait_for_operator: false,
                        ..Default::default()
                    },
                    CancellationToken::new(),
                )
                .await
                .unwrap();
            assert_eq!(
                outcome1,
                RunOutcome::AwaitingOperator {
                    step_number: 1,
                    reason: super::PASS_CHECK_AWAITING_REASON.to_string(),
                }
            );

            let mut st = checkpoints.load_state().unwrap().unwrap();
            st.operator_decision = Some(OperatorDecision::Defer {
                reason: "park pass check".to_string(),
            });
            checkpoints.save_state(&st).unwrap();

            let mut ctx2 = test_context(dir.path(), stages);
            ctx2.project.validation_mode = ValidationMode::GateAndOperator;
            ctx2.project.hooks.on_step_defer = Some(HookConfig {
                tool: "git:park".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            ctx2.project.hooks.on_halt = Some(HookConfig {
                tool: "notify:halt".to_string(),
                on_failure: HookFailure::Warn,
                args: Default::default(),
            });
            let started = Arc::new(tokio::sync::Notify::new());
            let notify_transport = Arc::new(MockMcpTransport::new("notify").with_tool(
                "halt",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "notified" }]
                }),
            ));
            let mut gk2 = McpGatekeeper::new();
            gk2.register(
                "git",
                Arc::new(BlockingMcpTransport {
                    started: Arc::clone(&started),
                }),
                Vec::new(),
            );
            gk2.register("notify", notify_transport.clone(), Vec::new());
            ctx2.gatekeeper = Arc::new(gk2);
            let _mock2 = attach_mock_driver(&mut ctx2);

            let engine2 = WorkflowEngine::new(ctx2).unwrap();
            let cancel = CancellationToken::new();
            let cancel_trigger = cancel.clone();
            tokio::spawn(async move {
                started.notified().await;
                cancel_trigger.cancel();
            });

            let outcome2 = engine2.run(RunOptions::default(), cancel).await.unwrap();
            assert_eq!(outcome2, RunOutcome::Interrupted);
            assert!(
                notify_transport.calls().is_empty(),
                "cancelling during on_step_defer from AwaitingOperator must not re-run on_halt"
            );

            let mut st2 = checkpoints.load_state().unwrap().unwrap();
            assert_eq!(st2.step_statuses[0], StepStatus::AwaitingOperator);
            assert_eq!(
                st2.awaiting_reason.as_deref(),
                Some(super::PASS_CHECK_AWAITING_REASON)
            );
            assert_eq!(st2.operator_decision, None);

            st2.operator_decision = Some(OperatorDecision::Approve);
            checkpoints.save_state(&st2).unwrap();

            let mut ctx3 = test_context(dir.path(), stages);
            ctx3.project.validation_mode = ValidationMode::GateAndOperator;
            let mock3 = attach_mock_driver(&mut ctx3);
            let engine3 = WorkflowEngine::new(ctx3).unwrap();
            let outcome3 = engine3
                .run(RunOptions::default(), CancellationToken::new())
                .await
                .unwrap();
            assert_eq!(outcome3, RunOutcome::Completed { steps_passed: 1 });
            assert!(mock3.invocations().is_empty());
        }

        // (b) StepPassHook -> OperatorDecision::Defer -> cancel during on_step_defer.
        {
            let dir = tempfile::tempdir().unwrap();
            let stages = &[
                (RoleKind::Orchestrator, &["orch"][..]),
                (RoleKind::Implementer, &["imp"][..]),
                (RoleKind::Validator, &["val"][..]),
            ];

            let mut ctx1 = test_context(dir.path(), stages);
            ctx1.project.hooks.on_step_pass = Some(HookConfig {
                tool: "git:commit".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            let mut gk1 = McpGatekeeper::new();
            gk1.register(
                "git",
                Arc::new(MockMcpTransport::new("git").with_tool(
                    "commit",
                    serde_json::json!({
                        "isError": true,
                        "content": [{ "type": "text", "text": "commit failed" }]
                    }),
                )),
                Vec::new(),
            );
            ctx1.gatekeeper = Arc::new(gk1);
            let checkpoints = ctx1.checkpoints.clone();
            let mock1 = attach_mock_driver(&mut ctx1);
            script_passing_step(&mock1, "orch", "imp", "val");

            let engine1 = WorkflowEngine::new(ctx1).unwrap();
            let outcome1 = engine1
                .run(
                    RunOptions {
                        wait_for_operator: false,
                        ..Default::default()
                    },
                    CancellationToken::new(),
                )
                .await
                .unwrap();
            assert_eq!(
                outcome1,
                RunOutcome::AwaitingOperator {
                    step_number: 1,
                    reason: super::STEP_PASS_HOOK_AWAITING_REASON.to_string(),
                }
            );

            let mut st = checkpoints.load_state().unwrap().unwrap();
            st.operator_decision = Some(OperatorDecision::Defer {
                reason: "park step pass hook".to_string(),
            });
            checkpoints.save_state(&st).unwrap();

            let mut ctx2 = test_context(dir.path(), stages);
            ctx2.project.hooks.on_step_defer = Some(HookConfig {
                tool: "git:park".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            let started = Arc::new(tokio::sync::Notify::new());
            let mut gk2 = McpGatekeeper::new();
            gk2.register(
                "git",
                Arc::new(BlockingMcpTransport {
                    started: Arc::clone(&started),
                }),
                Vec::new(),
            );
            ctx2.gatekeeper = Arc::new(gk2);
            let _mock2 = attach_mock_driver(&mut ctx2);

            let engine2 = WorkflowEngine::new(ctx2).unwrap();
            let cancel = CancellationToken::new();
            let cancel_trigger = cancel.clone();
            tokio::spawn(async move {
                started.notified().await;
                cancel_trigger.cancel();
            });

            let outcome2 = engine2.run(RunOptions::default(), cancel).await.unwrap();
            assert_eq!(outcome2, RunOutcome::Interrupted);

            let st2 = checkpoints.load_state().unwrap().unwrap();
            assert_eq!(st2.step_statuses[0], StepStatus::AwaitingOperator);
            assert_eq!(
                st2.awaiting_reason.as_deref(),
                Some(super::STEP_PASS_HOOK_AWAITING_REASON)
            );
            assert_eq!(st2.operator_decision, None);

            // Decision-less resume preserves STEP_PASS_HOOK_AWAITING_REASON.
            let mut ctx3 = test_context(dir.path(), stages);
            let _mock3 = attach_mock_driver(&mut ctx3);
            let engine3 = WorkflowEngine::new(ctx3).unwrap();
            let outcome3 = engine3
                .run(
                    RunOptions {
                        wait_for_operator: false,
                        ..Default::default()
                    },
                    CancellationToken::new(),
                )
                .await
                .unwrap();
            assert_eq!(
                outcome3,
                RunOutcome::AwaitingOperator {
                    step_number: 1,
                    reason: super::STEP_PASS_HOOK_AWAITING_REASON.to_string(),
                }
            );
            let mut st3 = checkpoints.load_state().unwrap().unwrap();
            assert_eq!(
                st3.awaiting_reason.as_deref(),
                Some(super::STEP_PASS_HOOK_AWAITING_REASON)
            );

            // Resuming with Approve re-runs on_step_pass without re-running the orchestrator.
            st3.operator_decision = Some(OperatorDecision::Approve);
            checkpoints.save_state(&st3).unwrap();

            let mut ctx4 = test_context(dir.path(), stages);
            ctx4.project.hooks.on_step_pass = Some(HookConfig {
                tool: "git:commit".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            let git_transport = Arc::new(MockMcpTransport::new("git").with_tool(
                "commit",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "committed" }]
                }),
            ));
            let mut gk4 = McpGatekeeper::new();
            gk4.register("git", git_transport.clone(), Vec::new());
            ctx4.gatekeeper = Arc::new(gk4);
            let mock4 = attach_mock_driver(&mut ctx4);

            let engine4 = WorkflowEngine::new(ctx4).unwrap();
            let outcome4 = engine4
                .run(RunOptions::default(), CancellationToken::new())
                .await
                .unwrap();
            assert_eq!(outcome4, RunOutcome::Completed { steps_passed: 1 });
            assert!(mock4.invocations().is_empty());
            assert_eq!(git_transport.calls().len(), 1);
            assert_eq!(git_transport.calls()[0].0, "commit");
        }
    }

    #[tokio::test]
    async fn cancel_during_step_pass_hook_runs_on_halt() {
        // (a) From Agents StepPassed.
        {
            let dir = tempfile::tempdir().unwrap();
            let mut ctx = test_context(
                dir.path(),
                &[
                    (RoleKind::Orchestrator, &["orch"]),
                    (RoleKind::Implementer, &["imp"]),
                    (RoleKind::Validator, &["val"]),
                ],
            );
            ctx.project.hooks.on_step_pass = Some(HookConfig {
                tool: "git:commit".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            ctx.project.hooks.on_halt = Some(HookConfig {
                tool: "notify:halt".to_string(),
                on_failure: HookFailure::Warn,
                args: Default::default(),
            });

            let started = Arc::new(tokio::sync::Notify::new());
            let notify_transport = Arc::new(MockMcpTransport::new("notify").with_tool(
                "halt",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "notified" }]
                }),
            ));
            let mut gk = McpGatekeeper::new();
            gk.register(
                "git",
                Arc::new(BlockingMcpTransport {
                    started: Arc::clone(&started),
                }),
                Vec::new(),
            );
            gk.register("notify", notify_transport.clone(), Vec::new());
            ctx.gatekeeper = Arc::new(gk);

            let checkpoints = ctx.checkpoints.clone();
            let mock = attach_mock_driver(&mut ctx);
            script_passing_step(&mock, "orch", "imp", "val");

            let engine = WorkflowEngine::new(ctx).unwrap();
            let cancel = CancellationToken::new();
            let cancel_trigger = cancel.clone();
            tokio::spawn(async move {
                started.notified().await;
                cancel_trigger.cancel();
            });

            let outcome = engine.run(RunOptions::default(), cancel).await.unwrap();
            assert_eq!(outcome, RunOutcome::Interrupted);
            assert_eq!(notify_transport.calls().len(), 1);
            assert_eq!(notify_transport.calls()[0].0, "halt");

            let state = checkpoints.load_state().unwrap().unwrap();
            assert_eq!(state.step_statuses[0], StepStatus::AwaitingOperator);
            assert_eq!(state.phase, EnginePhase::AwaitingOperator);
            assert_eq!(
                state.awaiting_reason.as_deref(),
                Some(super::STEP_PASS_HOOK_AWAITING_REASON)
            );
        }

        // (b) After GateAndOperator PassCheck Approve.
        {
            let dir = tempfile::tempdir().unwrap();
            let stages = &[
                (RoleKind::Orchestrator, &["orch"][..]),
                (RoleKind::Implementer, &["imp"][..]),
            ];

            let mut ctx1 = test_context(dir.path(), stages);
            ctx1.project.validation_mode = ValidationMode::GateAndOperator;
            let checkpoints = ctx1.checkpoints.clone();
            let mock1 = attach_mock_driver(&mut ctx1);
            mock1.push("orch", Ok(dispatch_report(1, "imp", "Implement step 1")));
            mock1.push("imp", Ok(complete_report()));
            mock1.push("orch", Ok(step_passed_report()));

            let engine1 = WorkflowEngine::new(ctx1).unwrap();
            let outcome1 = engine1
                .run(
                    RunOptions {
                        wait_for_operator: false,
                        ..Default::default()
                    },
                    CancellationToken::new(),
                )
                .await
                .unwrap();
            assert_eq!(
                outcome1,
                RunOutcome::AwaitingOperator {
                    step_number: 1,
                    reason: super::PASS_CHECK_AWAITING_REASON.to_string(),
                }
            );

            let mut st = checkpoints.load_state().unwrap().unwrap();
            st.operator_decision = Some(OperatorDecision::Approve);
            checkpoints.save_state(&st).unwrap();

            let mut ctx2 = test_context(dir.path(), stages);
            ctx2.project.validation_mode = ValidationMode::GateAndOperator;
            ctx2.project.hooks.on_step_pass = Some(HookConfig {
                tool: "git:commit".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            ctx2.project.hooks.on_halt = Some(HookConfig {
                tool: "notify:halt".to_string(),
                on_failure: HookFailure::Warn,
                args: Default::default(),
            });
            let started = Arc::new(tokio::sync::Notify::new());
            let notify_transport = Arc::new(MockMcpTransport::new("notify").with_tool(
                "halt",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "notified" }]
                }),
            ));
            let mut gk2 = McpGatekeeper::new();
            gk2.register(
                "git",
                Arc::new(BlockingMcpTransport {
                    started: Arc::clone(&started),
                }),
                Vec::new(),
            );
            gk2.register("notify", notify_transport.clone(), Vec::new());
            ctx2.gatekeeper = Arc::new(gk2);
            let _mock2 = attach_mock_driver(&mut ctx2);

            let engine2 = WorkflowEngine::new(ctx2).unwrap();
            let cancel = CancellationToken::new();
            let cancel_trigger = cancel.clone();
            tokio::spawn(async move {
                started.notified().await;
                cancel_trigger.cancel();
            });

            let outcome2 = engine2.run(RunOptions::default(), cancel).await.unwrap();
            assert_eq!(outcome2, RunOutcome::Interrupted);
            assert_eq!(notify_transport.calls().len(), 1);
            assert_eq!(notify_transport.calls()[0].0, "halt");

            let state2 = checkpoints.load_state().unwrap().unwrap();
            assert_eq!(state2.step_statuses[0], StepStatus::AwaitingOperator);
            assert_eq!(state2.phase, EnginePhase::AwaitingOperator);
            assert_eq!(
                state2.awaiting_reason.as_deref(),
                Some(super::STEP_PASS_HOOK_AWAITING_REASON)
            );
        }
    }

    #[tokio::test]
    async fn step_defer_hook_halt_runs_on_halt_and_waits_for_operator() {
        let stages = &[
            (RoleKind::Orchestrator, &["orch"][..]),
            (RoleKind::Implementer, &["imp"][..]),
            (RoleKind::Validator, &["val"][..]),
        ];

        // (a) wait_for_operator = false runs on_halt once and returns AwaitingOperator.
        {
            let dir = tempfile::tempdir().unwrap();
            let mut ctx = test_context(dir.path(), stages);
            ctx.project.hooks.on_step_start = Some(HookConfig {
                tool: "git:precheck".to_string(),
                on_failure: HookFailure::Defer,
                args: Default::default(),
            });
            ctx.project.hooks.on_step_defer = Some(HookConfig {
                tool: "git:park".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            ctx.project.hooks.on_halt = Some(HookConfig {
                tool: "notify:halt".to_string(),
                on_failure: HookFailure::Warn,
                args: Default::default(),
            });
            let notify_transport = Arc::new(MockMcpTransport::new("notify").with_tool(
                "halt",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "notified" }]
                }),
            ));
            let mut gk = McpGatekeeper::new();
            gk.register(
                "git",
                Arc::new(
                    MockMcpTransport::new("git")
                        .with_tool(
                            "precheck",
                            serde_json::json!({
                                "isError": true,
                                "content": [{ "type": "text", "text": "precheck failed" }]
                            }),
                        )
                        .with_tool(
                            "park",
                            serde_json::json!({
                                "isError": true,
                                "content": [{ "type": "text", "text": "park failed" }]
                            }),
                        ),
                ),
                Vec::new(),
            );
            gk.register("notify", notify_transport.clone(), Vec::new());
            ctx.gatekeeper = Arc::new(gk);
            let _mock = attach_mock_driver(&mut ctx);

            let engine = WorkflowEngine::new(ctx).unwrap();
            let outcome = engine
                .run(
                    RunOptions {
                        wait_for_operator: false,
                        ..Default::default()
                    },
                    CancellationToken::new(),
                )
                .await
                .unwrap();
            assert_eq!(
                outcome,
                RunOutcome::AwaitingOperator {
                    step_number: 1,
                    reason: "hook step_defer failed".to_string(),
                }
            );
            assert_eq!(notify_transport.calls().len(), 1);
            assert_eq!(notify_transport.calls()[0].0, "halt");
        }

        // (b) wait_for_operator = true runs on_halt once, emits AwaitingOperator,
        // and continues the orchestrator loop in the same run on live Approve.
        {
            let dir = tempfile::tempdir().unwrap();
            let mut ctx = test_context(dir.path(), stages);
            ctx.project.hooks.on_step_start = Some(HookConfig {
                tool: "git:precheck".to_string(),
                on_failure: HookFailure::Defer,
                args: Default::default(),
            });
            ctx.project.hooks.on_step_defer = Some(HookConfig {
                tool: "git:park".to_string(),
                on_failure: HookFailure::Halt,
                args: Default::default(),
            });
            ctx.project.hooks.on_halt = Some(HookConfig {
                tool: "notify:halt".to_string(),
                on_failure: HookFailure::Warn,
                args: Default::default(),
            });
            let notify_transport = Arc::new(MockMcpTransport::new("notify").with_tool(
                "halt",
                serde_json::json!({
                    "content": [{ "type": "text", "text": "notified" }]
                }),
            ));
            let mut gk = McpGatekeeper::new();
            gk.register(
                "git",
                Arc::new(
                    MockMcpTransport::new("git")
                        .with_tool(
                            "precheck",
                            serde_json::json!({
                                "isError": true,
                                "content": [{ "type": "text", "text": "precheck failed" }]
                            }),
                        )
                        .with_tool(
                            "park",
                            serde_json::json!({
                                "isError": true,
                                "content": [{ "type": "text", "text": "park failed" }]
                            }),
                        ),
                ),
                Vec::new(),
            );
            gk.register("notify", notify_transport.clone(), Vec::new());
            ctx.gatekeeper = Arc::new(gk);
            let mock = attach_mock_driver(&mut ctx);
            script_passing_step(&mock, "orch", "imp", "val");

            let engine = Arc::new(WorkflowEngine::new(ctx).unwrap());
            let mut events_rx = engine.subscribe();
            let op_tx = engine.operator_sender();

            let run_handle = {
                let engine = Arc::clone(&engine);
                tokio::spawn(async move {
                    engine
                        .run(
                            RunOptions {
                                wait_for_operator: true,
                                ..Default::default()
                            },
                            CancellationToken::new(),
                        )
                        .await
                })
            };

            loop {
                if let EngineEvent::AwaitingOperator {
                    step_number,
                    reason,
                } = events_rx.recv().await.unwrap()
                {
                    assert_eq!(step_number, 1);
                    assert_eq!(reason, "hook step_defer failed");
                    op_tx.send(OperatorDecision::Approve).await.unwrap();
                    break;
                }
            }

            let outcome = run_handle.await.unwrap().unwrap();
            assert_eq!(outcome, RunOutcome::Completed { steps_passed: 1 });
            assert_eq!(notify_transport.calls().len(), 1);
            assert_eq!(notify_transport.calls()[0].0, "halt");
        }
    }
}
