use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, Event, EventStream, KeyEvent, MouseEvent,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use futures_util::StreamExt;
use orrery_core::checkpoint::{
    CheckpointManager, OperatorDecision, StepStatus, WorkflowCheckpoint,
};
use orrery_core::config::{ConfigScope, ConfigStore, InferenceLifecycle, ProjectConfig};
use orrery_core::engine::{Backends, EngineEvent, RunOptions, RunOutcome, build_engine};
use orrery_core::lifecycle::{
    CommandRunner, DEFAULT_PLAN_REVIEW_MODEL, LIFECYCLE_STATE_FILE, LifecycleState, RoleTierPolicy,
    StdCommandRunner, apply_gate2_triage, approve_gate1, default_review_path, execute_review_blind,
    execute_review_contract, load_lifecycle_state, prepare_gate1, record_phase_issue_route,
    reject_gate1, resume_phase_issue,
};
use orrery_core::plan::ImplementationPlan;
use orrery_core::security::{LazySecretStore, SecretStore};
use orrery_core::stream_log::{StreamEvent, StreamEventKind};
use orrery_core::theme::BUILTIN_THEME_NAME;
use orrery_core::{Error, Result};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::app::{App, AppAction, CatalogTab, EDIT_BLOCKED_WHILE_RUNNING, Modal, RunStatus};
use crate::layout::UiLayoutRegions;
use crate::theme::Theme;
use crate::widgets::render;

const CHANNEL_CAPACITY: usize = 256;
const LIFECYCLE_CHANNEL_CAPACITY: usize = 4;
const TICK_INTERVAL_MS: u64 = 250;
const DISK_POLL_INTERVAL: Duration = Duration::from_secs(2);
const LIFECYCLE_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

type LifecycleTaskResult = std::result::Result<(LifecycleState, String), String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeInput {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Engine(EngineEvent),
    Stream(StreamEvent),
    Tick,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Effects {
    pub actions: Vec<AppAction>,
    pub redraw: bool,
    pub quit: bool,
}

pub fn step(app: &mut App, regions: &UiLayoutRegions, input: BridgeInput) -> Effects {
    match input {
        BridgeInput::Key(key) => {
            let actions = app.handle_key_event(key);
            Effects {
                actions,
                redraw: true,
                quit: app.should_quit,
            }
        }
        BridgeInput::Mouse(mouse) => {
            let actions = app.handle_mouse_event(mouse, regions);
            Effects {
                actions,
                redraw: true,
                quit: app.should_quit,
            }
        }
        BridgeInput::Resize(_, _) => Effects {
            actions: Vec::new(),
            redraw: true,
            quit: app.should_quit,
        },
        BridgeInput::Engine(event) => {
            app.apply_engine_event(&event);
            Effects {
                actions: Vec::new(),
                redraw: true,
                quit: app.should_quit,
            }
        }
        BridgeInput::Stream(event) => {
            app.push_stream_event(event);
            Effects {
                actions: Vec::new(),
                redraw: true,
                quit: app.should_quit,
            }
        }
        BridgeInput::Tick => Effects {
            actions: Vec::new(),
            redraw: false,
            quit: app.should_quit,
        },
    }
}

pub struct EngineController {
    store: ConfigStore,
    make_backends: Arc<dyn Fn() -> Result<Backends> + Send + Sync>,
    command_runner: Arc<dyn CommandRunner>,
    cancel: CancellationToken,
    operator_tx: Option<mpsc::Sender<OperatorDecision>>,
    task: Option<JoinHandle<std::result::Result<RunOutcome, String>>>,
    lifecycle_task: Option<JoinHandle<()>>,
    lifecycle_result_tx: mpsc::Sender<LifecycleTaskResult>,
    lifecycle_result_rx: mpsc::Receiver<LifecycleTaskResult>,
    pending_lifecycle_result: Option<LifecycleTaskResult>,
    engine_tx: mpsc::Sender<EngineEvent>,
    engine_rx: mpsc::Receiver<EngineEvent>,
    stream_tx: mpsc::Sender<StreamEvent>,
    stream_rx: mpsc::Receiver<StreamEvent>,
}

pub fn merge_action_into(disk: &mut ProjectConfig, edited: &ProjectConfig, action: &AppAction) {
    match action {
        AppAction::SetMode(_) => {
            disk.execution_mode = edited.execution_mode;
        }
        AppAction::SetCycles(_) => {
            disk.cycle_count = edited.cycle_count;
        }
        AppAction::SetStageCount(_)
        | AppAction::SetStageRole { .. }
        | AppAction::AssignAgent { .. }
        | AppAction::UnassignAgent { .. } => {
            disk.stages = edited.stages.clone();
        }
        AppAction::IngestPlan(_) => {
            disk.plan_path = edited.plan_path.clone();
            disk.step_marker = edited.step_marker.clone();
        }
        AppAction::SetTheme(_) => {
            disk.theme = edited.theme.clone();
        }
        _ => {}
    }
}

impl EngineController {
    pub fn new(
        store: ConfigStore,
        make_backends: Box<dyn Fn() -> Result<Backends> + Send + Sync>,
    ) -> Self {
        let (engine_tx, engine_rx) = mpsc::channel(CHANNEL_CAPACITY);
        let (stream_tx, stream_rx) = mpsc::channel(CHANNEL_CAPACITY);
        let (lifecycle_result_tx, lifecycle_result_rx) = mpsc::channel(LIFECYCLE_CHANNEL_CAPACITY);
        Self {
            store,
            make_backends: Arc::from(make_backends),
            command_runner: Arc::new(StdCommandRunner),
            cancel: CancellationToken::new(),
            operator_tx: None,
            task: None,
            lifecycle_task: None,
            lifecycle_result_tx,
            lifecycle_result_rx,
            pending_lifecycle_result: None,
            engine_tx,
            engine_rx,
            stream_tx,
            stream_rx,
        }
    }

    pub fn with_command_runner(mut self, runner: Arc<dyn CommandRunner>) -> Self {
        self.command_runner = runner;
        self
    }

    pub async fn next_event(&mut self) -> BridgeInput {
        tokio::select! {
            Some(eng_ev) = self.engine_rx.recv() => BridgeInput::Engine(eng_ev),
            Some(stream_ev) = self.stream_rx.recv() => BridgeInput::Stream(stream_ev),
            Some(res) = self.lifecycle_result_rx.recv() => {
                self.pending_lifecycle_result = Some(res);
                BridgeInput::Tick
            }
        }
    }

    pub fn drain_channels(&mut self, app: &mut App, regions: &UiLayoutRegions) -> bool {
        let mut drained = false;
        while let Ok(ev) = self.engine_rx.try_recv() {
            let _ = step(app, regions, BridgeInput::Engine(ev));
            drained = true;
        }
        while let Ok(ev) = self.stream_rx.try_recv() {
            let _ = step(app, regions, BridgeInput::Stream(ev));
            drained = true;
        }
        drained
    }

    fn drain_pending_events(&mut self, app: &mut App) -> bool {
        let mut drained = false;
        while let Ok(ev) = self.engine_rx.try_recv() {
            app.apply_engine_event(&ev);
            drained = true;
        }
        while let Ok(ev) = self.stream_rx.try_recv() {
            app.push_stream_event(ev);
            drained = true;
        }
        drained
    }

    fn apply_task_result(
        app: &mut App,
        res: std::result::Result<std::result::Result<RunOutcome, String>, String>,
    ) -> bool {
        match res {
            Ok(Ok(outcome)) => {
                if matches!(app.status, RunStatus::Running | RunStatus::AwaitingOperator) {
                    app.apply_engine_event(&EngineEvent::RunFinished(outcome));
                    true
                } else {
                    false
                }
            }
            Ok(Err(text)) => {
                app.status = RunStatus::Error;
                app.awaiting_operator = false;
                app.status_message = Some(text);
                true
            }
            Err(join_err) => {
                app.status = RunStatus::Error;
                app.awaiting_operator = false;
                app.status_message = Some(join_err);
                true
            }
        }
    }

    fn apply_lifecycle_task_result(&self, app: &mut App, res: LifecycleTaskResult) {
        match res {
            Ok((state, msg)) => {
                app.lifecycle = state;
                app.status_message = Some(msg);
            }
            Err(err_text) => {
                app.status_message = Some(err_text);
                if let Ok(disk_state) = load_lifecycle_state(&self.store.orrery_dir()) {
                    app.lifecycle = disk_state;
                }
            }
        }
    }

    fn spawn_lifecycle_task<F>(&mut self, work: F)
    where
        F: FnOnce() -> LifecycleTaskResult + Send + 'static,
    {
        let result_tx = self.lifecycle_result_tx.clone();
        self.lifecycle_task = Some(tokio::spawn(async move {
            let res = match tokio::task::spawn_blocking(work).await {
                Ok(inner) => inner,
                Err(join_err) => Err(format!("lifecycle task failed: {join_err}")),
            };
            let _ = result_tx.send(res).await;
        }));
    }

    pub async fn poll_finished(&mut self, app: &mut App) -> bool {
        let mut changed = false;

        if self.task.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(handle) = self.task.take()
        {
            let drained = self.drain_pending_events(app);
            let task_res = handle.await.map_err(|join_err| join_err.to_string());
            let mut lifecycle_changed = false;
            if let Ok(Ok(outcome)) = &task_res
                && matches!(
                    outcome,
                    RunOutcome::Deferred { .. } | RunOutcome::DeferLimitReached { .. }
                )
            {
                match record_phase_issue_route(&self.store.orrery_dir(), outcome) {
                    Ok((_, state)) => {
                        app.lifecycle = state;
                        lifecycle_changed = true;
                    }
                    Err(err) => {
                        app.status_message = Some(orrery_core::render_error(&err));
                        lifecycle_changed = true;
                    }
                }
            }
            let task_changed = Self::apply_task_result(app, task_res);
            changed |= drained || task_changed || lifecycle_changed;
        }

        let lifecycle_res = self
            .pending_lifecycle_result
            .take()
            .or_else(|| self.lifecycle_result_rx.try_recv().ok());

        if let Some(res) = lifecycle_res {
            if let Some(handle) = self.lifecycle_task.take() {
                let _ = handle.await;
            }
            self.apply_lifecycle_task_result(app, res);
            changed = true;
        } else if self
            .lifecycle_task
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
            && let Some(handle) = self.lifecycle_task.take()
        {
            let res = match handle.await {
                Ok(()) => self
                    .lifecycle_result_rx
                    .try_recv()
                    .unwrap_or_else(|_| Err("lifecycle task ended without result".to_string())),
                Err(join_err) => Err(format!("lifecycle task failed: {join_err}")),
            };
            self.apply_lifecycle_task_result(app, res);
            changed = true;
        }

        changed
    }

    pub async fn shutdown(&mut self, app: &mut App) {
        self.cancel.cancel();
        if let Some(mut handle) = self.task.take() {
            let timed = tokio::time::timeout(Duration::from_secs(30), async {
                loop {
                    tokio::select! {
                        res = &mut handle => break res,
                        Some(ev) = self.engine_rx.recv() => {
                            app.apply_engine_event(&ev);
                        }
                        Some(sev) = self.stream_rx.recv() => {
                            app.push_stream_event(sev);
                        }
                    }
                }
            })
            .await;

            match timed {
                Ok(join_res) => {
                    let _ = self.drain_pending_events(app);
                    let _ = Self::apply_task_result(
                        app,
                        join_res.map_err(|join_err| join_err.to_string()),
                    );
                }
                Err(_) => {
                    handle.abort();
                }
            }
        }

        if let Some(mut handle) = self.lifecycle_task.take() {
            match tokio::time::timeout(LIFECYCLE_SHUTDOWN_TIMEOUT, &mut handle).await {
                Ok(_) => {
                    if let Some(res) = self
                        .pending_lifecycle_result
                        .take()
                        .or_else(|| self.lifecycle_result_rx.try_recv().ok())
                    {
                        self.apply_lifecycle_task_result(app, res);
                    }
                }
                Err(_) => {
                    handle.abort();
                }
            }
        }
    }

    fn has_running_task(&self) -> bool {
        self.task.as_ref().is_some_and(|t| !t.is_finished()) || self.lifecycle_task.is_some()
    }

    fn start_run(&mut self, app: &mut App) {
        let (op_tx, mut op_rx) = mpsc::channel::<OperatorDecision>(8);
        self.operator_tx = Some(op_tx);
        self.cancel = CancellationToken::new();
        let child_token = self.cancel.child_token();

        app.status = RunStatus::Running;
        app.awaiting_operator = false;
        app.run_passed = 0;

        let store = self.store.clone();
        let make_backends = Arc::clone(&self.make_backends);
        let eng_tx = self.engine_tx.clone();
        let stream_tx = self.stream_tx.clone();

        self.task = Some(tokio::spawn(async move {
            let backends = (make_backends)().map_err(|e| orrery_core::render_error(&e))?;
            let engine = tokio::select! {
                biased;
                () = child_token.cancelled() => return Ok(RunOutcome::Interrupted),
                res = build_engine(&store, backends) => {
                    res.map_err(|e| orrery_core::render_error(&e))?
                }
            };

            let mut eng_sub = engine.subscribe();
            let mut stream_sub = engine.subscribe_stream();
            let eng_op_tx = engine.operator_sender();
            let stream_tx_reserve = stream_tx.clone();

            let mut dropped: u64 = 0;
            match engine.recent_stream(CHANNEL_CAPACITY) {
                Ok(recent) => {
                    for sev in recent {
                        forward_stream_event(&stream_tx, &mut dropped, sev);
                    }
                }
                Err(err) => {
                    forward_stream_event(
                        &stream_tx,
                        &mut dropped,
                        StreamEvent::notice(engine.redact(&orrery_core::render_error(&err))),
                    );
                }
            }

            let opts = RunOptions {
                wait_for_operator: true,
                ..RunOptions::default()
            };
            let run_fut = engine.run(opts, child_token);
            tokio::pin!(run_fut);

            let mut op_open = true;
            let mut stream_open = true;
            let mut events_open = true;

            let res = loop {
                tokio::select! {
                    biased;
                    maybe_dec = op_rx.recv(), if op_open => {
                        match maybe_dec {
                            Some(dec) => {
                                forward_operator_decision(&eng_op_tx, &stream_tx, dec);
                            }
                            None => {
                                op_open = false;
                            }
                        }
                    }
                    res = stream_sub.recv(), if stream_open => {
                        match res {
                            Ok(sev) => {
                                forward_stream_event(&stream_tx, &mut dropped, sev);
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                                dropped += n;
                                let _ = flush_dropped_notice(&stream_tx, &mut dropped);
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                stream_open = false;
                            }
                        }
                    }
                    Ok(permit) = stream_tx_reserve.reserve(), if dropped > 0 => {
                        let n = std::mem::take(&mut dropped);
                        permit.send(StreamEvent::notice(format!("{n} stream events dropped")));
                    }
                    res = eng_sub.recv(), if events_open => {
                        match res {
                            Ok(ev) => {
                                let _ = eng_tx.send(ev).await;
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                events_open = false;
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                                let _ = stream_tx.try_send(StreamEvent::notice(format!(
                                    "{n} engine events dropped; statuses may be stale"
                                )));
                            }
                        }
                    }
                    res = &mut run_fut => {
                        break res;
                    }
                }
            };

            drain_remaining(
                &mut stream_sub,
                &mut eng_sub,
                &stream_tx,
                &eng_tx,
                &mut dropped,
            )
            .await;

            let res = res.map_err(|err| engine.redact(&orrery_core::render_error(&err)));
            if let Err(ref text) = res {
                let _ = stream_tx.try_send(StreamEvent {
                    kind: StreamEventKind::Error,
                    text: text.clone(),
                    ..StreamEvent::notice("")
                });
            }

            res
        }));
    }

    fn save_merged(&self, action: &AppAction, app: &mut App) -> Result<()> {
        let original = self.store.load_project()?;
        let mut disk = original.clone();
        merge_action_into(&mut disk, &app.config, action);
        if let Err(err) = self.store.save_project(&disk) {
            app.config = original;
            clamp_stage_selection(app);
            app.refresh_warnings();
            return Err(err);
        }
        app.config = disk;
        app.refresh_warnings();
        Ok(())
    }

    fn restore_config_from_disk(&self, app: &mut App) {
        if let Ok(original) = self.store.load_project() {
            app.config = original;
        }
        clamp_stage_selection(app);
        app.refresh_warnings();
    }

    fn restore_catalog_from_disk(&self, app: &mut App) {
        if let Ok(original) = self.store.load_project() {
            app.config = original;
        }
        if let Ok(roles) = self.store.load_roles() {
            let mut role_rules = BTreeMap::new();
            for role in &roles {
                if let Ok(rules) = self.store.load_role_rules(&role.role_id) {
                    role_rules.insert(role.role_id.clone(), rules);
                }
            }
            app.roles = roles;
            app.role_rules = role_rules;
        }
        if let Ok(agents) = self.store.load_agents() {
            app.agents = agents;
        }
        if let Ok(mcp_servers) = self.store.load_mcp_servers() {
            app.mcp_servers = mcp_servers;
        }
        if let Ok(inference) = self.store.load_inference_catalog() {
            app.inference = inference;
        }
        if let Ok(entries) = self.store.catalog_entries() {
            app.catalog_sources = entries
                .into_iter()
                .map(|entry| ((entry.kind, entry.id), entry.source))
                .collect();
        }
        if let Modal::CatalogList(list) = &mut app.modal {
            let len = match list.tab {
                CatalogTab::Roles => app.roles.len(),
                CatalogTab::Agents => app.agents.len(),
                CatalogTab::McpServers => app.mcp_servers.len(),
                CatalogTab::Inference => app.inference.len(),
            };
            if len == 0 {
                list.selected = 0;
                list.scroll = 0;
            } else {
                list.selected = list.selected.min(len - 1);
                list.scroll = list.scroll.min(list.selected);
            }
        }
        clamp_stage_selection(app);
        app.refresh_warnings();
    }

    fn handle_catalog_action(&self, action: &AppAction, app: &mut App) -> Result<bool> {
        let pending_form = app.pending_catalog_form.take();
        let is_save = matches!(
            action,
            AppAction::SaveRole { .. }
                | AppAction::SaveAgent(_)
                | AppAction::SaveMcpServer(_)
                | AppAction::SaveInference(_)
        );

        if self.has_running_task() {
            self.restore_catalog_from_disk(app);
            app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
            if is_save && let Some(mut form) = pending_form {
                form.error = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                app.modal = Modal::CatalogForm(Box::new(form));
            }
            return Ok(false);
        }

        let outcome: Result<String> = match action {
            AppAction::SaveRole {
                role,
                rules_markdown,
            } => self
                .store
                .save_role(role, rules_markdown)
                .map(|()| format!("Saved role '{}'", role.role_id)),
            AppAction::RemoveRole(id) => self
                .store
                .remove_role(id)
                .map(|()| format!("Removed role '{id}'")),
            AppAction::SaveAgent(agent) => self
                .store
                .save_agent(agent)
                .map(|()| format!("Saved agent '{}'", agent.agent_id)),
            AppAction::RemoveAgent(id) => self
                .store
                .remove_agent(id)
                .map(|()| format!("Removed agent '{id}'")),
            AppAction::SaveMcpServer(server) => self
                .store
                .save_mcp_server(server)
                .map(|()| format!("Saved MCP server '{}'", server.server_id)),
            AppAction::RemoveMcpServer(id) => self
                .store
                .remove_mcp_server(id)
                .map(|()| format!("Removed MCP server '{id}'")),
            AppAction::SaveInference(inf) => (|| {
                if let InferenceLifecycle::Compose { file, .. } = &inf.lifecycle {
                    orrery_core::config::resolve_compose_file(
                        file,
                        ConfigScope::Project,
                        self.store.project_root(),
                        None,
                    )?;
                }
                self.store.save_inference(inf)?;
                Ok(format!("Saved inference '{}'", inf.inference_id))
            })(),
            AppAction::RemoveInference(id) => self
                .store
                .remove_inference(id)
                .map(|()| format!("Removed inference '{id}'")),
            _ => unreachable!("handle_catalog_action called with non-catalog action"),
        };

        match outcome {
            Ok(status_msg) => {
                self.restore_catalog_from_disk(app);
                if let Modal::CatalogList(list) = &mut app.modal {
                    let pos = match (action, list.tab) {
                        (AppAction::SaveRole { role, .. }, CatalogTab::Roles) => {
                            app.roles.iter().position(|r| r.role_id == role.role_id)
                        }
                        (AppAction::SaveAgent(agent), CatalogTab::Agents) => {
                            app.agents.iter().position(|a| a.agent_id == agent.agent_id)
                        }
                        (AppAction::SaveMcpServer(server), CatalogTab::McpServers) => app
                            .mcp_servers
                            .iter()
                            .position(|s| s.server_id == server.server_id),
                        (AppAction::SaveInference(inf), CatalogTab::Inference) => app
                            .inference
                            .iter()
                            .position(|i| i.inference_id == inf.inference_id),
                        _ => None,
                    };
                    if let Some(pos) = pos {
                        list.selected = pos;
                        list.scroll = list.scroll.min(pos);
                    }
                }
                app.status_message = Some(status_msg);
                Ok(true)
            }
            Err(err) => {
                self.restore_catalog_from_disk(app);
                if is_save && let Some(mut form) = pending_form {
                    form.error = Some(orrery_core::render_error(&err));
                    app.modal = Modal::CatalogForm(Box::new(form));
                }
                Err(err)
            }
        }
    }

    fn apply_operator_decision(&mut self, decision: OperatorDecision, app: &mut App) -> Result<()> {
        if self.has_running_task() {
            if let Some(tx) = &self.operator_tx {
                match tx.try_send(decision) {
                    Ok(()) => {
                        app.awaiting_operator = false;
                        app.status = RunStatus::Running;
                    }
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        app.status_message = Some("operator decision dropped: channel full".into());
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {
                        app.status_message = Some("engine stopped; decision not sent".into());
                    }
                }
            }
        } else {
            let config = self.store.load_project()?;
            let plan_path = self.store.resolve_safe_path(&config.plan_path)?;
            let plan = orrery_core::phase::load_run_plan(
                &plan_path,
                &config.step_marker,
                &self.store.orrery_dir(),
            )?;
            let _ = reload_app_from_disk(&self.store, app);
            let checkpoints = CheckpointManager::new(self.store.orrery_dir().join("checkpoints"));
            let Some(mut cp) = checkpoints.load_state()? else {
                app.status_message = Some("no step awaiting operator".into());
                return Ok(());
            };
            cp.reconcile(&plan)?;
            if cp.step_statuses.get(cp.current_step_index) != Some(&StepStatus::AwaitingOperator) {
                app.status_message = Some("no step awaiting operator".into());
                return Ok(());
            }
            cp.operator_decision = Some(decision);
            checkpoints.save_state(&cp)?;
            self.start_run(app);
        }
        Ok(())
    }

    pub async fn handle(&mut self, action: &AppAction, app: &mut App) -> Result<()> {
        self.handle_action(action, app).await.map(|_| ())
    }

    /// Executes `action`, returning `Ok(true)` if the action was carried out
    /// (not blocked/skipped by an active running task) and `Ok(false)` if it
    /// was blocked or skipped while a task was running.
    async fn handle_action(&mut self, action: &AppAction, app: &mut App) -> Result<bool> {
        match action {
            AppAction::SetMode(_)
            | AppAction::SetCycles(_)
            | AppAction::SetStageCount(_)
            | AppAction::SetStageRole { .. }
            | AppAction::AssignAgent { .. }
            | AppAction::UnassignAgent { .. } => {
                if self.has_running_task() {
                    self.restore_config_from_disk(app);
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                self.save_merged(action, app)?;
            }
            AppAction::SetTheme(name) => {
                if self.has_running_task() {
                    self.restore_config_from_disk(app);
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let theme_cfg = match self.store.load_theme(name) {
                    Ok(cfg) => cfg,
                    Err(err) => {
                        self.restore_config_from_disk(app);
                        return Err(err);
                    }
                };
                self.save_merged(action, app)?;
                app.theme = Theme::from_config(&theme_cfg);
                app.theme_warning = None;
                let (available_themes, list_warn) = match self.store.list_themes() {
                    Ok(entries) => (entries.into_iter().map(|e| e.name).collect(), None),
                    Err(err) => (
                        vec![BUILTIN_THEME_NAME.to_string()],
                        Some(orrery_core::render_error(&err)),
                    ),
                };
                app.available_themes = available_themes;
                app.theme_list_warning = list_warn;
                app.refresh_warnings();
                app.status_message = Some(format!("Theme set to {name}"));
            }
            AppAction::IngestPlan(path) => {
                if self.has_running_task() {
                    self.restore_config_from_disk(app);
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let resolved = match self.store.resolve_safe_path(path) {
                    Ok(p) => p,
                    Err(err) => {
                        if let Ok(original) = self.store.load_project() {
                            app.config = original;
                        }
                        app.refresh_warnings();
                        return Err(err);
                    }
                };
                let plan = match orrery_core::phase::load_run_plan(
                    &resolved,
                    &app.config.step_marker,
                    &self.store.orrery_dir(),
                ) {
                    Ok(plan) => plan,
                    Err(err) => {
                        if let Ok(original) = self.store.load_project() {
                            app.config = original;
                        }
                        app.refresh_warnings();
                        return Err(err);
                    }
                };
                let step_count = plan.steps.len();
                app.config.plan_path = path.clone();
                if app.config.step_marker.trim().is_empty() {
                    app.config.step_marker = "## Step ".to_string();
                }
                if let Err(err) = self.save_merged(action, app) {
                    if let Ok(original) = self.store.load_project() {
                        app.config = original;
                    }
                    app.refresh_warnings();
                    return Err(err);
                }
                app.step_selected = 0;
                app.step_scroll = 0;
                app.status_message = Some(format!("Ingested {step_count} steps"));
                app.step_statuses = load_step_statuses(&self.store, &plan, app);
                app.plan = Some(plan);
            }
            AppAction::Run => {
                if self.has_running_task() {
                    return Ok(false);
                }
                if let Some(msg) = reload_app_from_disk(&self.store, app) {
                    app.status_message = Some(msg);
                }
                self.start_run(app);
            }
            AppAction::Interrupt => {
                let engine_running = self.task.as_ref().is_some_and(|t| !t.is_finished());
                if !engine_running {
                    if self.lifecycle_task.is_some() {
                        app.status_message = Some(
                            "Lifecycle command in progress; wait for completion or quit".into(),
                        );
                        return Ok(false);
                    }
                    app.status_message = Some(
                        if app.awaiting_operator {
                            "no run in progress; Approve or Reject the waiting step"
                        } else {
                            "no run in progress"
                        }
                        .into(),
                    );
                    return Ok(false);
                }
                self.cancel.cancel();
                app.status_message = Some("Stopping…".into());
            }
            AppAction::Approve => {
                self.apply_operator_decision(OperatorDecision::Approve, app)?;
            }
            AppAction::Reject(feedback) => {
                self.apply_operator_decision(
                    OperatorDecision::Reject {
                        feedback: feedback.clone(),
                    },
                    app,
                )?;
            }
            AppAction::Defer(reason) => {
                self.apply_operator_decision(
                    OperatorDecision::Defer {
                        reason: reason.clone(),
                    },
                    app,
                )?;
            }
            AppAction::Refresh => {
                if self.has_running_task() {
                    app.status_message = Some("refresh skipped: a run is in progress".into());
                    return Ok(false);
                }
                app.status_message = Some(
                    reload_app_from_disk(&self.store, app)
                        .unwrap_or_else(|| "Reloaded from disk".to_string()),
                );
            }
            AppAction::SaveRole { .. }
            | AppAction::RemoveRole(_)
            | AppAction::SaveAgent(_)
            | AppAction::RemoveAgent(_)
            | AppAction::SaveMcpServer(_)
            | AppAction::RemoveMcpServer(_)
            | AppAction::SaveInference(_)
            | AppAction::RemoveInference(_) => {
                return self.handle_catalog_action(action, app);
            }
            AppAction::LifecycleLint => {
                if self.has_running_task() {
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let plan_path = self.store.resolve_safe_path(&app.config.plan_path)?;
                let project_root = self.store.project_root().to_path_buf();
                let orrery_dir = self.store.orrery_dir();
                let runner = Arc::clone(&self.command_runner);
                self.spawn_lifecycle_task(move || {
                    let (lint, _audit, state) =
                        prepare_gate1(&project_root, &orrery_dir, &plan_path, runner.as_ref())
                            .map_err(|e| orrery_core::render_error(&e))?;
                    let msg = format!(
                        "Gate 1 prepared for phase {} ({} agent steps)",
                        state.phase_id, lint.agent_steps
                    );
                    Ok((state, msg))
                });
                app.status_message = Some("Preparing Gate 1…".into());
            }
            AppAction::Gate1Approve => {
                if self.has_running_task() {
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let state = approve_gate1(&self.store.orrery_dir())?;
                app.lifecycle = state;
                app.status_message = Some(format!(
                    "Gate 1 approved for phase {}",
                    app.lifecycle.phase_id
                ));
            }
            AppAction::Gate1Reject(reason) => {
                if self.has_running_task() {
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let state = reject_gate1(&self.store.orrery_dir(), reason)?;
                app.lifecycle = state;
                app.status_message = Some(format!("Gate 1 rejected: {reason}"));
            }
            AppAction::ReviewBlind => {
                if self.has_running_task() {
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let rel_review_path = default_review_path(Path::new(""), &app.lifecycle.phase_id);
                let review_path = self.store.resolve_safe_path(&rel_review_path)?;
                let project_root = self.store.project_root().to_path_buf();
                let orrery_dir = self.store.orrery_dir();
                let runner = Arc::clone(&self.command_runner);
                self.spawn_lifecycle_task(move || {
                    let seal = execute_review_blind(
                        &project_root,
                        &orrery_dir,
                        &review_path,
                        DEFAULT_PLAN_REVIEW_MODEL,
                        RoleTierPolicy::default(),
                        ("true", &[]),
                        runner.as_ref(),
                    )
                    .map_err(|e| orrery_core::render_error(&e))?;
                    let state = load_lifecycle_state(&orrery_dir)
                        .map_err(|e| orrery_core::render_error(&e))?;
                    let msg = format!("Blind review sealed ({})", seal.seal_sha256);
                    Ok((state, msg))
                });
                app.status_message = Some("Running blind review…".into());
            }
            AppAction::ReviewContract => {
                if self.has_running_task() {
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let project_root = self.store.project_root().to_path_buf();
                let orrery_dir = self.store.orrery_dir();
                let runner = Arc::clone(&self.command_runner);
                self.spawn_lifecycle_task(move || {
                    let state = execute_review_contract(
                        &project_root,
                        &orrery_dir,
                        DEFAULT_PLAN_REVIEW_MODEL,
                        RoleTierPolicy::default(),
                        ("true", &[]),
                        runner.as_ref(),
                    )
                    .map_err(|e| orrery_core::render_error(&e))?;
                    let count = state.triage_findings.len();
                    let msg = format!("Contract review complete ({count} triage cards)");
                    Ok((state, msg))
                });
                app.status_message = Some("Running contract review…".into());
            }
            AppAction::Gate2ApplyTriage(decisions) => {
                if self.has_running_task() {
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let project_root = self.store.project_root().to_path_buf();
                let orrery_dir = self.store.orrery_dir();
                let runner = Arc::clone(&self.command_runner);
                let decisions = decisions.clone();
                self.spawn_lifecycle_task(move || {
                    let report =
                        apply_gate2_triage(&project_root, &orrery_dir, &decisions, runner.as_ref())
                            .map_err(|e| orrery_core::render_error(&e))?;
                    let state = load_lifecycle_state(&orrery_dir)
                        .map_err(|e| orrery_core::render_error(&e))?;
                    let msg = format!(
                        "Gate 2 triage applied (next-phase: {}, backlog: {}, drop: {})",
                        report.next_phase_count, report.backlog_count, report.dropped_count
                    );
                    Ok((state, msg))
                });
                app.status_message = Some("Applying Gate 2 triage…".into());
            }
            AppAction::ResumePhaseIssue => {
                if self.has_running_task() {
                    app.status_message = Some(EDIT_BLOCKED_WHILE_RUNNING.into());
                    return Ok(false);
                }
                let state = resume_phase_issue(
                    &self.store.orrery_dir(),
                    DEFAULT_PLAN_REVIEW_MODEL,
                    RoleTierPolicy::default(),
                )?;
                app.lifecycle = state;
                app.status_message = Some("Phase issue resolved; stage restored to Staged".into());
            }
            AppAction::SetMouseCapture(_) | AppAction::Quit => {}
        }
        Ok(true)
    }
}

fn forward_operator_decision(
    eng_op_tx: &mpsc::Sender<OperatorDecision>,
    stream_tx: &mpsc::Sender<StreamEvent>,
    dec: OperatorDecision,
) {
    match eng_op_tx.try_send(dec) {
        Ok(()) | Err(mpsc::error::TrySendError::Closed(_)) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            let _ = stream_tx.try_send(StreamEvent::notice(
                "operator decision dropped: channel full",
            ));
        }
    }
}

fn flush_dropped_notice(stream_tx: &mpsc::Sender<StreamEvent>, dropped: &mut u64) -> bool {
    if *dropped == 0 {
        return true;
    }
    let notice = StreamEvent::notice(format!("{} stream events dropped", *dropped));
    match stream_tx.try_send(notice) {
        Ok(()) => {
            *dropped = 0;
            true
        }
        Err(mpsc::error::TrySendError::Full(_) | mpsc::error::TrySendError::Closed(_)) => false,
    }
}

fn forward_stream_event(
    stream_tx: &mpsc::Sender<StreamEvent>,
    dropped: &mut u64,
    sev: StreamEvent,
) {
    if flush_dropped_notice(stream_tx, dropped) {
        if let Err(mpsc::error::TrySendError::Full(_)) = stream_tx.try_send(sev) {
            *dropped += 1;
        }
    } else {
        *dropped += 1;
    }
}

async fn drain_remaining(
    stream_sub: &mut tokio::sync::broadcast::Receiver<StreamEvent>,
    eng_sub: &mut tokio::sync::broadcast::Receiver<EngineEvent>,
    stream_tx: &mpsc::Sender<StreamEvent>,
    eng_tx: &mpsc::Sender<EngineEvent>,
    dropped: &mut u64,
) {
    loop {
        match stream_sub.try_recv() {
            Ok(sev) => {
                forward_stream_event(stream_tx, dropped, sev);
            }
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(n)) => {
                *dropped += n;
                let _ = flush_dropped_notice(stream_tx, dropped);
            }
            Err(
                tokio::sync::broadcast::error::TryRecvError::Empty
                | tokio::sync::broadcast::error::TryRecvError::Closed,
            ) => break,
        }
    }
    let _ = flush_dropped_notice(stream_tx, dropped);
    loop {
        match eng_sub.try_recv() {
            Ok(ev) => {
                let _ = eng_tx.send(ev).await;
            }
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(
                tokio::sync::broadcast::error::TryRecvError::Empty
                | tokio::sync::broadcast::error::TryRecvError::Closed,
            ) => break,
        }
    }
}

struct TerminalGuard {
    mouse_capture: bool,
}

impl TerminalGuard {
    fn enter(mouse_capture: bool) -> Result<Self> {
        enable_raw_mode().map_err(|source| Error::Io {
            path: PathBuf::from("<terminal>"),
            source,
        })?;
        let mut stdout = std::io::stdout();
        let res = if mouse_capture {
            execute!(stdout, EnterAlternateScreen, EnableMouseCapture)
        } else {
            execute!(stdout, EnterAlternateScreen)
        };
        if let Err(source) = res {
            let _ = disable_raw_mode();
            return Err(Error::Io {
                path: PathBuf::from("<terminal>"),
                source,
            });
        }
        Ok(Self { mouse_capture })
    }

    fn set_mouse_capture(&mut self, enable: bool) -> Result<()> {
        if self.mouse_capture == enable {
            return Ok(());
        }
        let mut stdout = std::io::stdout();
        let res = if enable {
            execute!(stdout, EnableMouseCapture)
        } else {
            execute!(stdout, DisableMouseCapture)
        };
        res.map_err(|source| Error::Io {
            path: PathBuf::from("<terminal>"),
            source,
        })?;
        self.mouse_capture = enable;
        Ok(())
    }

    fn restore_terminal() {
        let mut stdout = std::io::stdout();
        let _ = execute!(stdout, DisableMouseCapture, LeaveAlternateScreen);
        let _ = disable_raw_mode();
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        Self::restore_terminal();
    }
}

fn compute_regions_with_selection(area: Rect, app: &mut App) -> UiLayoutRegions {
    app.clamp_modal_scroll(area);
    let mut regions = UiLayoutRegions::compute(
        area,
        app.config.stages.len(),
        app.stage_scroll,
        app.slot_scroll,
    );
    let prev_stage_scroll = app.stage_scroll;
    let prev_slot_scroll = app.slot_scroll;
    app.keep_selection_visible(&regions);
    if app.stage_scroll != prev_stage_scroll || app.slot_scroll != prev_slot_scroll {
        regions = UiLayoutRegions::compute(
            area,
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
    }
    regions
}

fn load_step_statuses(
    store: &ConfigStore,
    plan: &ImplementationPlan,
    app: &mut App,
) -> Vec<StepStatus> {
    let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
    match checkpoints.load_state() {
        Ok(Some(mut cp)) => match cp.reconcile(plan) {
            Ok(_) => {
                if cp.step_statuses.get(cp.current_step_index)
                    == Some(&StepStatus::AwaitingOperator)
                {
                    app.status = RunStatus::AwaitingOperator;
                    app.awaiting_operator = true;
                    app.status_message = cp.awaiting_reason;
                }
                cp.step_statuses
            }
            Err(e) => {
                app.status_message = Some(orrery_core::render_error(&e));
                WorkflowCheckpoint::new(plan).step_statuses
            }
        },
        Ok(None) => WorkflowCheckpoint::new(plan).step_statuses,
        Err(e) => {
            app.status_message = Some(orrery_core::render_error(&e));
            WorkflowCheckpoint::new(plan).step_statuses
        }
    }
}

fn push_dir_stamps(out: &mut Vec<Option<SystemTime>>, dir: &Path) {
    out.push(std::fs::metadata(dir).and_then(|m| m.modified()).ok());
    if let Ok(entries) = std::fs::read_dir(dir) {
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            out.push(std::fs::metadata(&path).and_then(|m| m.modified()).ok());
        }
    }
}

/// Modified times (None when missing) of the files and catalog directories a
/// reload reads: project.toml, phase.toml, the checkpoint, the plan, and the
/// roles/agents/mcp directories in `.orrery/` and the global config dir.
fn disk_stamp(store: &ConfigStore, plan_path: &Path) -> Vec<Option<SystemTime>> {
    let orrery = store.orrery_dir();
    let mut stamps: Vec<Option<SystemTime>> = [
        orrery.join("project.toml"),
        orrery.join(orrery_core::phase::PHASE_FILE),
        orrery.join(LIFECYCLE_STATE_FILE),
        orrery.join("checkpoints").join("workflow_state.toml"),
        store.project_root().join(plan_path),
        orrery.join("inference.toml"),
    ]
    .iter()
    .map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
    .collect();

    for sub in ["roles", "agents", "mcp", "skills", "themes"] {
        push_dir_stamps(&mut stamps, &orrery.join(sub));
    }
    if let Some(global) = store.global_dir() {
        stamps.push(
            std::fs::metadata(global.join("inference.toml"))
                .and_then(|m| m.modified())
                .ok(),
        );
        for sub in ["roles", "agents", "mcp", "skills", "themes"] {
            push_dir_stamps(&mut stamps, &global.join(sub));
        }
    }
    stamps
}

fn clamp_stage_selection(app: &mut App) {
    let last_stage = app.config.stages.len().saturating_sub(1);
    app.stage_selected = app.stage_selected.min(last_stage);
    app.stage_scroll = app.stage_scroll.min(last_stage);
    let max_slot = app.unlocked_slots(app.stage_selected);
    app.slot_selected = app.slot_selected.min(max_slot);
    app.slot_scroll = if app.slot_selected == 0 {
        0
    } else {
        app.slot_scroll.min(app.slot_selected - 1)
    };
}

/// Re-reads what `load_initial_app` reads and copies it into `app`, keeping
/// focus, modal, the Live Stream and mouse capture. Returns the message to
/// show (a load note, the awaiting reason, or the load error), if any.
fn reload_app_from_disk(store: &ConfigStore, app: &mut App) -> Option<String> {
    let fresh = match load_initial_app(store, store.project_root()) {
        Ok(fresh) => fresh,
        Err(err) => return Some(orrery_core::render_error(&err)),
    };
    app.config = fresh.config;
    app.roles = fresh.roles;
    app.agents = fresh.agents;
    app.mcp_servers = fresh.mcp_servers;
    app.inference = fresh.inference;
    app.role_rules = fresh.role_rules;
    app.catalog_sources = fresh.catalog_sources;
    app.plan = fresh.plan;
    app.step_statuses = fresh.step_statuses;
    app.lifecycle = fresh.lifecycle;
    app.theme = fresh.theme;
    app.available_themes = fresh.available_themes;
    app.theme_warning = fresh.theme_warning;
    app.theme_list_warning = fresh.theme_list_warning;
    if fresh.awaiting_operator {
        app.status = RunStatus::AwaitingOperator;
        app.awaiting_operator = true;
    } else if app.awaiting_operator {
        app.status = RunStatus::Idle;
        app.awaiting_operator = false;
    }
    let last = app.step_statuses.len().saturating_sub(1);
    app.step_selected = app.step_selected.min(last);
    app.step_scroll = app.step_scroll.min(last);
    clamp_stage_selection(app);
    app.refresh_warnings();
    fresh.status_message
}

fn load_initial_app(store: &ConfigStore, project_root: &Path) -> Result<App> {
    let config = store.load_project()?;
    let roles = store.load_roles()?;
    let mut role_rules = BTreeMap::new();
    for role in &roles {
        role_rules.insert(role.role_id.clone(), store.load_role_rules(&role.role_id)?);
    }
    let agents = store.load_agents()?;
    let mcp_servers = store.load_mcp_servers()?;
    let inference = store.load_inference_catalog()?;
    let catalog_sources = store
        .catalog_entries()?
        .into_iter()
        .map(|entry| ((entry.kind, entry.id), entry.source))
        .collect();
    let mut app = App::new(project_root.to_path_buf(), config, roles, agents);
    app.mcp_servers = mcp_servers;
    app.inference = inference;
    app.role_rules = role_rules;
    app.catalog_sources = catalog_sources;
    app.lifecycle = load_lifecycle_state(&store.orrery_dir())?;

    match store
        .resolve_safe_path(&app.config.plan_path)
        .and_then(|plan_path| {
            orrery_core::phase::load_run_plan(
                &plan_path,
                &app.config.step_marker,
                &store.orrery_dir(),
            )
        }) {
        Ok(plan) => {
            app.step_statuses = load_step_statuses(store, &plan, &mut app);
            app.plan = Some(plan);
        }
        Err(e) => {
            app.status_message = Some(format!(
                "plan not loaded: {}",
                orrery_core::render_error(&e)
            ));
        }
    }

    let (available_themes, list_warn) = match store.list_themes() {
        Ok(entries) => (entries.into_iter().map(|e| e.name).collect(), None),
        Err(err) => (
            vec![BUILTIN_THEME_NAME.to_string()],
            Some(orrery_core::render_error(&err)),
        ),
    };
    app.available_themes = available_themes;
    app.theme_list_warning = list_warn;
    let (theme_cfg, theme_warn) = store.load_theme_or_default(app.config.theme.as_deref());
    app.theme = Theme::from_config(&theme_cfg);
    app.theme_warning = theme_warn;
    app.refresh_warnings();
    if app.status_message.is_none() {
        app.status_message = app
            .theme_warning
            .clone()
            .or_else(|| app.theme_list_warning.clone());
    }

    Ok(app)
}

enum LoopWait {
    Input(BridgeInput),
    Ignore,
    Exit,
}

async fn wait_for_next_event<S, F>(
    event_stream: &mut S,
    controller: &mut EngineController,
    tick_interval: &mut tokio::time::Interval,
    shutdown_signal: &mut F,
) -> Result<LoopWait>
where
    S: futures_util::Stream<Item = std::io::Result<Event>> + Unpin,
    F: std::future::Future<Output = ()> + Unpin,
{
    tokio::select! {
        biased;
        () = shutdown_signal => Ok(LoopWait::Exit),
        maybe_evt = event_stream.next() => {
            match maybe_evt {
                Some(Ok(Event::Key(key))) => Ok(LoopWait::Input(BridgeInput::Key(key))),
                Some(Ok(Event::Mouse(mouse))) => Ok(LoopWait::Input(BridgeInput::Mouse(mouse))),
                Some(Ok(Event::Resize(w, h))) => Ok(LoopWait::Input(BridgeInput::Resize(w, h))),
                Some(Ok(_)) => Ok(LoopWait::Ignore),
                Some(Err(source)) => Err(Error::Io {
                    path: PathBuf::from("<terminal>"),
                    source,
                }),
                None => Ok(LoopWait::Exit),
            }
        }
        ctrl_input = controller.next_event() => Ok(LoopWait::Input(ctrl_input)),
        _ = tick_interval.tick() => Ok(LoopWait::Input(BridgeInput::Tick)),
    }
}

fn build_tui_controller(
    project_root: &Path,
    config_home: Option<PathBuf>,
) -> Result<(App, EngineController)> {
    let store = ConfigStore::new(project_root, config_home.clone())?;
    let app = load_initial_app(&store, store.project_root())?;
    let root_for_backends = store.project_root().to_path_buf();
    let config_home_for_backends = config_home;
    let secrets: Arc<dyn SecretStore> = Arc::new(LazySecretStore::os_keyring());
    let controller = EngineController::new(
        store,
        Box::new(move || {
            Backends::real_with_config_home(
                &root_for_backends,
                config_home_for_backends.clone(),
                Arc::clone(&secrets),
            )
        }),
    );
    Ok((app, controller))
}

pub async fn run_tui(project_root: PathBuf) -> Result<()> {
    run_tui_with_config_home(project_root, None).await
}

async fn run_event_loop<B, S, F, M>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    controller: &mut EngineController,
    event_stream: &mut S,
    shutdown_signal: &mut F,
    on_mouse_capture: M,
) -> Result<()>
where
    B: ratatui::backend::Backend,
    B::Error: std::error::Error + Send + Sync + 'static,
    S: futures_util::Stream<Item = std::io::Result<Event>> + Unpin,
    F: std::future::Future<Output = ()> + Unpin,
    M: FnMut(bool) -> Result<()>,
{
    run_event_loop_with_poll_interval(
        terminal,
        app,
        controller,
        event_stream,
        shutdown_signal,
        on_mouse_capture,
        DISK_POLL_INTERVAL,
    )
    .await
}

fn action_refreshes_disk_stamp(action: &AppAction) -> bool {
    matches!(
        action,
        AppAction::SetMode(_)
            | AppAction::SetCycles(_)
            | AppAction::SetStageCount(_)
            | AppAction::SetStageRole { .. }
            | AppAction::AssignAgent { .. }
            | AppAction::UnassignAgent { .. }
            | AppAction::SetTheme(_)
            | AppAction::IngestPlan(_)
            | AppAction::SaveRole { .. }
            | AppAction::RemoveRole(_)
            | AppAction::SaveAgent(_)
            | AppAction::RemoveAgent(_)
            | AppAction::SaveMcpServer(_)
            | AppAction::RemoveMcpServer(_)
            | AppAction::SaveInference(_)
            | AppAction::RemoveInference(_)
            | AppAction::LifecycleLint
            | AppAction::Gate1Approve
            | AppAction::Gate1Reject(_)
            | AppAction::ReviewBlind
            | AppAction::ReviewContract
            | AppAction::Gate2ApplyTriage(_)
            | AppAction::ResumePhaseIssue
            | AppAction::Refresh
    )
}

async fn run_event_loop_with_poll_interval<B, S, F, M>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    controller: &mut EngineController,
    event_stream: &mut S,
    shutdown_signal: &mut F,
    mut on_mouse_capture: M,
    disk_poll_interval: Duration,
) -> Result<()>
where
    B: ratatui::backend::Backend,
    B::Error: std::error::Error + Send + Sync + 'static,
    S: futures_util::Stream<Item = std::io::Result<Event>> + Unpin,
    F: std::future::Future<Output = ()> + Unpin,
    M: FnMut(bool) -> Result<()>,
{
    let tick_period = Duration::from_millis(TICK_INTERVAL_MS)
        .min(disk_poll_interval)
        .max(Duration::from_millis(1));
    let mut tick_interval = tokio::time::interval(tick_period);
    let mut needs_redraw = true;

    let size = terminal.size().map_err(|source| Error::Io {
        path: PathBuf::from("<terminal>"),
        source: std::io::Error::other(source),
    })?;
    let mut area = Rect::new(0, 0, size.width, size.height);
    let mut regions = compute_regions_with_selection(area, app);
    let mut stamp = disk_stamp(&controller.store, &app.config.plan_path);
    let mut last_poll = Instant::now();

    let loop_result: Result<()> = async {
        loop {
            if needs_redraw {
                regions = compute_regions_with_selection(area, app);
                terminal
                    .draw(|frame| render(frame, app, &regions))
                    .map_err(|source| Error::Io {
                        path: PathBuf::from("<terminal>"),
                        source: std::io::Error::other(source),
                    })?;
                needs_redraw = false;
            }

            if app.should_quit {
                break;
            }

            let input = match wait_for_next_event(
                event_stream,
                controller,
                &mut tick_interval,
                shutdown_signal,
            )
            .await?
            {
                LoopWait::Input(BridgeInput::Resize(w, h)) => {
                    area = Rect::new(0, 0, w, h);
                    BridgeInput::Resize(w, h)
                }
                LoopWait::Input(input) => input,
                LoopWait::Ignore => continue,
                LoopWait::Exit => break,
            };

            let effects = step(app, &regions, input);
            let drained = controller.drain_channels(app, &regions);
            if effects.redraw || drained {
                needs_redraw = true;
            }

            for action in &effects.actions {
                if let AppAction::SetMouseCapture(enable) = action {
                    on_mouse_capture(*enable)?;
                }
                if *action == AppAction::Refresh {
                    terminal.clear().map_err(|source| Error::Io {
                        path: PathBuf::from("<terminal>"),
                        source: std::io::Error::other(source),
                    })?;
                }
                match controller.handle_action(action, app).await {
                    Err(err) => {
                        app.status_message = Some(orrery_core::render_error(&err));
                        needs_redraw = true;
                    }
                    Ok(true) if action_refreshes_disk_stamp(action) => {
                        stamp = disk_stamp(&controller.store, &app.config.plan_path);
                    }
                    Ok(_) => {}
                }
            }

            if controller.poll_finished(app).await {
                stamp = disk_stamp(&controller.store, &app.config.plan_path);
                needs_redraw = true;
            }

            if !controller.has_running_task() && last_poll.elapsed() >= disk_poll_interval {
                last_poll = Instant::now();
                let now = disk_stamp(&controller.store, &app.config.plan_path);
                if now != stamp {
                    stamp = now;
                    if let Some(msg) = reload_app_from_disk(&controller.store, app) {
                        app.status_message = Some(msg);
                    }
                    needs_redraw = true;
                }
            }

            if effects.quit || app.should_quit {
                break;
            }
        }
        Ok(())
    }
    .await;

    controller.shutdown(app).await;
    loop_result
}

pub async fn run_tui_with_config_home(
    project_root: PathBuf,
    config_home: Option<PathBuf>,
) -> Result<()> {
    let (mut app, mut controller) = build_tui_controller(&project_root, config_home)?;

    #[cfg(unix)]
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|source| Error::Io {
            path: PathBuf::from("<signal>"),
            source,
        })?;
    let shutdown_signal = async move {
        #[cfg(unix)]
        {
            let _ = sigterm.recv().await;
        }
        #[cfg(not(unix))]
        {
            std::future::pending::<()>().await;
        }
    };
    tokio::pin!(shutdown_signal);

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        TerminalGuard::restore_terminal();
        prev_hook(info);
    }));

    let mut guard = TerminalGuard::enter(app.mouse_capture)?;
    let backend = CrosstermBackend::new(std::io::stdout());
    let mut terminal = Terminal::new(backend).map_err(|source| Error::Io {
        path: PathBuf::from("<terminal>"),
        source,
    })?;
    terminal.clear().map_err(|source| Error::Io {
        path: PathBuf::from("<terminal>"),
        source,
    })?;

    let mut event_stream = EventStream::new();
    run_event_loop(
        &mut terminal,
        &mut app,
        &mut controller,
        &mut event_stream,
        &mut shutdown_signal,
        |enable| guard.set_mouse_capture(enable),
    )
    .await
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use orrery_core::checkpoint::{
        AgentReport, CheckpointManager, EnginePhase, ReportStatus, StepStatus, SubtaskAllocation,
        WorkflowCheckpoint,
    };
    use orrery_core::config::{
        AgentBackend, AgentConfig, ConfigStore, ExecutionMode, InferenceConfig, InferenceLifecycle,
        InferenceMode, ProjectConfig, RoleConfig, RoleKind, StageConfig, ValidationMode,
    };
    use orrery_core::docker::{MockContainerBackend, MockInferenceControl};
    use orrery_core::engine::{Backends, DriverSet, EngineEvent};
    use orrery_core::llm::{AgentDriver, MockAgentDriver};
    use orrery_core::mcp::MockMcpConnector;
    use orrery_core::security::{InMemorySecretStore, SecretStore, SecretValue};
    use orrery_core::stream_log::{StreamEvent, StreamEventKind};
    use ratatui::layout::Rect;
    use tempfile::TempDir;

    use super::*;

    fn sample_app(root: &Path) -> App {
        let mut config = ProjectConfig::default_template("demo");
        config.stages = vec![
            StageConfig {
                role_id: "orchestrator".into(),
                agent_ids: vec!["orch".into()],
            },
            StageConfig {
                role_id: "coder".into(),
                agent_ids: vec!["coder_1".into()],
            },
            StageConfig {
                role_id: "validator".into(),
                agent_ids: vec!["val_1".into()],
            },
        ];
        let roles = vec![
            RoleConfig {
                role_id: "orchestrator".into(),
                display_name: "Orchestrator".into(),
                kind: RoleKind::Orchestrator,
                rules_file: "roles/orchestrator.md".into(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "coder".into(),
                display_name: "Coder".into(),
                kind: RoleKind::Implementer,
                rules_file: "roles/coder.md".into(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "validator".into(),
                display_name: "Validator".into(),
                kind: RoleKind::Validator,
                rules_file: "roles/validator.md".into(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
        ];
        let agents = vec![
            AgentConfig {
                agent_id: "orch".into(),
                display_name: "Orch".into(),
                backend: AgentBackend::LocalModel {
                    inference_id: "inf".into(),
                    model: "m".into(),
                    temperature: 0.0,
                    max_context_tokens: 4096,
                },
            },
            AgentConfig {
                agent_id: "coder_1".into(),
                display_name: "Coder 1".into(),
                backend: AgentBackend::LocalModel {
                    inference_id: "inf".into(),
                    model: "m".into(),
                    temperature: 0.0,
                    max_context_tokens: 4096,
                },
            },
            AgentConfig {
                agent_id: "val_1".into(),
                display_name: "Validator 1".into(),
                backend: AgentBackend::LocalModel {
                    inference_id: "inf".into(),
                    model: "m".into(),
                    temperature: 0.0,
                    max_context_tokens: 4096,
                },
            },
        ];
        App::new(root.to_path_buf(), config, roles, agents)
    }

    fn setup_project_dir(validation_mode: ValidationMode) -> (TempDir, ConfigStore, App) {
        let tmp = TempDir::new().expect("tempdir");
        let global_dir = tmp.path().join("global");
        let project_dir = tmp.path().join("project");
        std::fs::create_dir_all(&project_dir).expect("create project dir");
        std::fs::create_dir_all(&global_dir).expect("create global dir");

        let store = ConfigStore::new(&project_dir, Some(global_dir)).expect("config store");
        store.init_project("demo").expect("init project");

        let plan_md = "## Step 1: First\nbody 1\n";
        std::fs::write(project_dir.join("PLAN.md"), plan_md).expect("write plan");

        let mut app = sample_app(&project_dir);
        app.config.plan_path = PathBuf::from("PLAN.md");
        app.config.step_marker = "## Step ".into();
        app.config.validation_mode = validation_mode;
        if validation_mode == ValidationMode::GateAndOperator {
            app.config.stages.truncate(2);
        }
        app.config.inference = vec![InferenceConfig {
            inference_id: "inf".into(),
            endpoint_url: "http://192.0.2.1:8080".into(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::External,
            unload_after_stage: false,
            startup_timeout_secs: 10,
        }];
        store.save_project(&app.config).expect("save project");
        for role in &app.roles {
            store.save_role(role, "# rules\n").expect("save role");
        }
        for agent in &app.agents {
            store.save_agent(agent).expect("save agent");
        }
        store
            .save_inference(&app.config.inference[0])
            .expect("save inference");

        (tmp, store, app)
    }

    fn make_mock_backends(chat_driver: Arc<dyn AgentDriver>) -> Backends {
        let cli_driver: Arc<dyn AgentDriver> = Arc::new(MockAgentDriver::new());
        Backends {
            secrets: Arc::new(InMemorySecretStore::new()),
            containers: Arc::new(MockContainerBackend::new()),
            inference_control: Arc::new(MockInferenceControl::new()),
            connector: Arc::new(MockMcpConnector::default()),
            drivers: DriverSet {
                chat: chat_driver,
                cli: cli_driver,
            },
        }
    }

    #[tokio::test]
    async fn step_key_returns_actions() {
        let tmp = TempDir::new().expect("tempdir");
        let mut app = sample_app(tmp.path());
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 3, 0, 0);

        let eff_right = step(
            &mut app,
            &regions,
            BridgeInput::Key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE)),
        );
        assert!(eff_right.actions.is_empty());
        assert!(eff_right.redraw);
        assert!(!eff_right.quit);

        let eff_enter = step(
            &mut app,
            &regions,
            BridgeInput::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        );
        assert_eq!(
            eff_enter.actions,
            vec![AppAction::SetMode(ExecutionMode::Loop)]
        );
        assert!(eff_enter.redraw);
        assert!(!eff_enter.quit);

        let eff_tick = step(&mut app, &regions, BridgeInput::Tick);
        assert!(eff_tick.actions.is_empty());
        assert!(!eff_tick.redraw);
        assert!(!eff_tick.quit);

        let eff_resize = step(&mut app, &regions, BridgeInput::Resize(120, 40));
        assert!(eff_resize.redraw);

        let eff_quit = step(
            &mut app,
            &regions,
            BridgeInput::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
        );
        assert_eq!(eff_quit.actions, vec![AppAction::Quit]);
        assert!(eff_quit.redraw);
        assert!(eff_quit.quit);
    }

    #[tokio::test]
    async fn step_engine_event_updates_app() {
        let tmp = TempDir::new().expect("tempdir");
        let mut app = sample_app(tmp.path());
        app.step_statuses = vec![StepStatus::Pending];
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 3, 0, 0);

        let eff = step(
            &mut app,
            &regions,
            BridgeInput::Engine(EngineEvent::PhaseChanged(EnginePhase::OrchestratorTurn)),
        );
        assert!(eff.redraw);
        assert_eq!(app.status, RunStatus::Running);

        let eff2 = step(
            &mut app,
            &regions,
            BridgeInput::Engine(EngineEvent::StepStatusChanged {
                step_number: 1,
                status: StepStatus::Passed,
            }),
        );
        assert!(eff2.redraw);
        assert_eq!(app.step_statuses[0], StepStatus::Passed);
    }

    #[tokio::test]
    async fn step_stream_event_appends() {
        let tmp = TempDir::new().expect("tempdir");
        let mut app = sample_app(tmp.path());
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 3, 0, 0);

        let event = StreamEvent::notice("hello from stream");
        let eff = step(&mut app, &regions, BridgeInput::Stream(event.clone()));
        assert!(eff.redraw);
        assert_eq!(app.stream.len(), 1);
        assert_eq!(app.stream.back(), Some(&event));
    }

    #[tokio::test]
    async fn run_action_starts_engine_status_running() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::GateAndOperator);
        let driver = Arc::new(MockAgentDriver::new());
        driver.set_delay(Duration::from_secs(60));
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "passed".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");
        assert_eq!(app.status, RunStatus::Running);

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("second Run while running is no-op");

        controller
            .handle(&AppAction::Interrupt, &mut app)
            .await
            .expect("clean up running task");
        controller.shutdown(&mut app).await;
        controller.shutdown(&mut app).await;
    }

    #[tokio::test]
    async fn interrupt_cancels_and_saves_checkpoint() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::GateAndOperator);
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 2, 0, 0);
        let driver = Arc::new(MockAgentDriver::new());
        driver.set_delay(Duration::from_secs(60));
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "passed".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
                .await
                .expect("timed out");
            let is_round = matches!(input, BridgeInput::Engine(EngineEvent::RoundStarted { .. }));
            let _ = step(&mut app, &regions, input);
            if is_round {
                break;
            }
        }

        controller
            .handle(&AppAction::Interrupt, &mut app)
            .await
            .expect("handle Interrupt");
        controller.shutdown(&mut app).await;

        assert_eq!(app.status, RunStatus::Idle);
        let cp = checkpoints
            .load_state()
            .expect("load checkpoint")
            .expect("checkpoint exists");
        assert_eq!(cp.step_statuses[0], StepStatus::InProgress);
    }

    #[tokio::test]
    async fn run_build_failure_reported_via_poll() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::GateAndOperator);
        let mut controller = EngineController::new(
            store,
            Box::new(|| {
                Err(Error::Validation {
                    field: "x".into(),
                    message: "no backends".into(),
                })
            }),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");
        assert_eq!(app.status, RunStatus::Running);

        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if controller.poll_finished(&mut app).await {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("poll_finished timed out");

        assert_eq!(app.status, RunStatus::Error);
        assert!(
            app.status_message
                .as_deref()
                .is_some_and(|m| m.contains("no backends")),
            "expected status_message containing 'no backends', got {:?}",
            app.status_message
        );
    }

    #[tokio::test]
    async fn interrupt_returns_without_waiting() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::GateAndOperator);
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 2, 0, 0);
        let driver = Arc::new(MockAgentDriver::new());
        driver.set_delay(Duration::from_secs(10));
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "passed".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
                .await
                .expect("timed out");
            let is_round = matches!(input, BridgeInput::Engine(EngineEvent::RoundStarted { .. }));
            let _ = step(&mut app, &regions, input);
            if is_round {
                break;
            }
        }

        tokio::time::timeout(
            Duration::from_millis(100),
            controller.handle(&AppAction::Interrupt, &mut app),
        )
        .await
        .expect("Interrupt did not return within 100 ms")
        .expect("handle Interrupt");

        assert_eq!(app.status_message.as_deref(), Some("Stopping…"));

        tokio::time::timeout(Duration::from_secs(5), controller.shutdown(&mut app))
            .await
            .expect("shutdown timed out");

        let cp = checkpoints
            .load_state()
            .expect("load checkpoint")
            .expect("checkpoint exists");
        assert_eq!(cp.step_statuses[0], StepStatus::InProgress);
    }

    #[tokio::test]
    async fn defer_reaches_operator_channel_with_reason() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );
        let (op_tx, mut op_rx) = mpsc::channel(1);
        controller.operator_tx = Some(op_tx);
        controller.task = Some(tokio::spawn(std::future::pending::<
            std::result::Result<RunOutcome, String>,
        >()));
        app.awaiting_operator = true;
        controller
            .handle(&AppAction::Defer("re-plan".into()), &mut app)
            .await
            .expect("defer while running");
        assert_eq!(
            op_rx.try_recv().expect("decision sent"),
            OperatorDecision::Defer {
                reason: "re-plan".into()
            }
        );
        assert!(!app.awaiting_operator);
        if let Some(t) = controller.task.take() {
            t.abort();
        }
    }

    #[tokio::test]
    async fn reject_reaches_operator_channel_with_feedback() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );
        let (op_tx, mut op_rx) = mpsc::channel(1);
        controller.operator_tx = Some(op_tx);
        controller.task = Some(tokio::spawn(std::future::pending::<
            std::result::Result<RunOutcome, String>,
        >()));
        app.awaiting_operator = true;
        controller
            .handle(&AppAction::Reject("needs work".into()), &mut app)
            .await
            .expect("reject while running");
        assert_eq!(
            op_rx.try_recv().expect("decision sent"),
            OperatorDecision::Reject {
                feedback: "needs work".into()
            }
        );
        assert!(!app.awaiting_operator);
        if let Some(t) = controller.task.take() {
            t.abort();
        }
    }

    #[tokio::test]
    async fn approve_reaches_operator_channel() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::GateAndOperator);
        app.step_statuses = vec![StepStatus::Pending];
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 2, 0, 0);

        let driver = Arc::new(MockAgentDriver::new());
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "dispatch to coder".into(),
                target_stage: Some(1),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "coder_1".into(),
                    instructions: "do step 1".into(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "coder_1",
            Ok(AgentReport {
                status: ReportStatus::Complete,
                summary: "implemented step 1".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "step 1 ready for operator approval".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
                .await
                .expect("timed out");
            let is_awaiting = matches!(
                input,
                BridgeInput::Engine(EngineEvent::AwaitingOperator { .. })
            );
            let _ = step(&mut app, &regions, input);
            if is_awaiting {
                break;
            }
        }
        assert_eq!(app.status, RunStatus::AwaitingOperator);

        controller
            .handle(&AppAction::Approve, &mut app)
            .await
            .expect("handle Approve");

        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
                .await
                .expect("timed out");
            let is_finished = matches!(input, BridgeInput::Engine(EngineEvent::RunFinished(_)));
            let _ = step(&mut app, &regions, input);
            if is_finished {
                break;
            }
        }
        controller.drain_channels(&mut app, &regions);
        assert!(
            !tokio::time::timeout(Duration::from_secs(5), controller.poll_finished(&mut app))
                .await
                .expect("timed out")
        );

        assert_eq!(app.step_statuses[0], StepStatus::Passed);
        let cp = checkpoints
            .load_state()
            .expect("load state")
            .expect("state exists");
        assert_eq!(cp.step_statuses[0], StepStatus::Passed);
    }

    #[tokio::test]
    async fn config_edit_persists() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let verify_store = store.clone();
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        app.config.set_stage_count(4).expect("set 4 stages");
        controller
            .handle(&AppAction::SetStageCount(4), &mut app)
            .await
            .expect("persist SetStageCount(4)");

        let reloaded = verify_store.load_project().expect("reload project");
        assert_eq!(reloaded.stages.len(), 4);

        controller
            .handle(&AppAction::IngestPlan(PathBuf::from("PLAN.md")), &mut app)
            .await
            .expect("ingest PLAN.md");
        assert_eq!(app.step_statuses.len(), 1);
        assert!(app.plan.is_some());

        // Also test load_initial_app, compute_regions_with_selection, Reject, SetMouseCapture, Quit.
        let loaded_app =
            load_initial_app(&verify_store, verify_store.project_root()).expect("load_initial_app");
        assert!(loaded_app.plan.is_some());
        assert_eq!(loaded_app.step_statuses.len(), 1);

        app.stage_selected = 3;
        app.slot_selected = 1;
        let _ = compute_regions_with_selection(Rect::new(0, 0, 80, 24), &mut app);

        let mouse_eff = step(
            &mut app,
            &UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 4, 0, 0),
            BridgeInput::Mouse(crossterm::event::MouseEvent {
                kind: crossterm::event::MouseEventKind::Moved,
                column: 0,
                row: 0,
                modifiers: KeyModifiers::NONE,
            }),
        );
        assert!(mouse_eff.redraw);

        controller
            .handle(&AppAction::Reject("nope".into()), &mut app)
            .await
            .expect("reject with no active channel");

        let (op_tx, _op_rx) = mpsc::channel(1);
        op_tx
            .try_send(OperatorDecision::Approve)
            .expect("fill 1-slot op channel");
        controller.operator_tx = Some(op_tx);
        controller.task = Some(tokio::spawn(std::future::pending::<
            std::result::Result<RunOutcome, String>,
        >()));
        controller
            .handle(&AppAction::Approve, &mut app)
            .await
            .expect("approve on full channel");
        assert_eq!(
            app.status_message.as_deref(),
            Some("operator decision dropped: channel full")
        );
        app.status_message = None;
        controller
            .handle(&AppAction::Reject("nope".into()), &mut app)
            .await
            .expect("reject on full channel");
        assert_eq!(
            app.status_message.as_deref(),
            Some("operator decision dropped: channel full")
        );
        if let Some(t) = controller.task.take() {
            t.abort();
        }

        let (st_tx, mut st_rx) = mpsc::channel(2);
        let mut dropped = 0;
        forward_stream_event(&st_tx, &mut dropped, StreamEvent::notice("e1"));
        forward_stream_event(&st_tx, &mut dropped, StreamEvent::notice("e2"));
        assert_eq!(dropped, 0);
        forward_stream_event(&st_tx, &mut dropped, StreamEvent::notice("e3"));
        forward_stream_event(&st_tx, &mut dropped, StreamEvent::notice("e4"));
        assert_eq!(dropped, 2);
        assert_eq!(st_rx.try_recv().expect("e1").text, "e1");
        forward_stream_event(&st_tx, &mut dropped, StreamEvent::notice("e5"));
        assert_eq!(dropped, 1);
        assert_eq!(st_rx.try_recv().expect("e2").text, "e2");
        assert_eq!(
            st_rx.try_recv().expect("dropped notice").text,
            "2 stream events dropped"
        );
        assert!(flush_dropped_notice(&st_tx, &mut dropped));
        assert_eq!(dropped, 0);
        assert_eq!(
            st_rx.try_recv().expect("second dropped notice").text,
            "1 stream events dropped"
        );

        controller
            .handle(&AppAction::SetMouseCapture(false), &mut app)
            .await
            .expect("set mouse capture");
        controller
            .handle(&AppAction::Quit, &mut app)
            .await
            .expect("quit");
    }

    #[tokio::test]
    async fn run_error_sets_error_status() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::GateAndOperator);
        app.step_statuses = vec![StepStatus::Pending];
        let driver = Arc::new(MockAgentDriver::new());
        driver.push(
            "orch",
            Err(Error::Agent {
                agent_id: "orch".into(),
                message: "backend boom".into(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if controller.poll_finished(&mut app).await {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("timed out");

        assert_eq!(app.status, RunStatus::Error);
        assert!(!app.awaiting_operator);
        assert!(
            app.status_message
                .as_deref()
                .is_some_and(|m| m.contains("backend boom")),
            "expected error status_message, got {:?}",
            app.status_message
        );
        assert_eq!(app.step_statuses[0], StepStatus::InProgress);
        assert!(!app.step_statuses.contains(&StepStatus::Failed));
        assert!(
            app.stream
                .iter()
                .any(|e| e.kind == StreamEventKind::Error && e.text.contains("backend boom"))
        );
    }

    #[tokio::test]
    async fn run_forwards_hub_stream_events() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        app.step_statuses = vec![StepStatus::Pending];
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 3, 0, 0);

        let driver = Arc::new(MockAgentDriver::new());
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "dispatch to coder".into(),
                target_stage: Some(1),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "coder_1".into(),
                    instructions: "do step 1".into(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "coder_1",
            Ok(AgentReport {
                status: ReportStatus::Complete,
                summary: "implemented step 1".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "dispatch to validator".into(),
                target_stage: Some(2),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "val_1".into(),
                    instructions: "verify step 1".into(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "val_1",
            Ok(AgentReport {
                status: ReportStatus::Confirmed,
                summary: "verified step 1".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "step 1 passed".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
                .await
                .expect("timed out");
            let is_finished = matches!(input, BridgeInput::Engine(EngineEvent::RunFinished(_)));
            let _ = step(&mut app, &regions, input);
            if is_finished {
                break;
            }
        }
        controller.drain_channels(&mut app, &regions);

        assert!(
            app.stream
                .iter()
                .any(|e| e.agent_id.is_some() || e.kind != StreamEventKind::SystemNotice),
            "expected forwarded hub stream events with agent_id or non-SystemNotice kind, got {:?}",
            app.stream
        );
    }

    #[test]
    fn initial_app_shows_awaiting_step() {
        let (_tmp, store, app) = setup_project_dir(ValidationMode::Auto);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[0] = StepStatus::AwaitingOperator;
        cp.phase = EnginePhase::AwaitingOperator;
        cp.awaiting_reason = Some("escalated".into());
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        let loaded = load_initial_app(&store, store.project_root()).expect("load_initial_app");
        assert_eq!(loaded.status, RunStatus::AwaitingOperator);
        assert!(loaded.awaiting_operator);
        assert_eq!(loaded.status_message.as_deref(), Some("escalated"));
        assert_eq!(loaded.step_statuses, vec![StepStatus::AwaitingOperator]);
    }

    #[tokio::test]
    async fn approve_without_running_engine_resumes() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 3, 0, 0);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[0] = StepStatus::AwaitingOperator;
        cp.phase = EnginePhase::AwaitingOperator;
        cp.awaiting_reason = Some("escalated".into());
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        app = load_initial_app(&store, store.project_root()).expect("load_initial_app");
        app.run_passed = 5;
        assert_eq!(app.status, RunStatus::AwaitingOperator);
        assert!(app.awaiting_operator);

        let driver = Arc::new(MockAgentDriver::new());
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "dispatch to coder".into(),
                target_stage: Some(1),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "coder_1".into(),
                    instructions: "do step 1".into(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "coder_1",
            Ok(AgentReport {
                status: ReportStatus::Complete,
                summary: "implemented step 1".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "dispatch to validator".into(),
                target_stage: Some(2),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "val_1".into(),
                    instructions: "verify step 1".into(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "val_1",
            Ok(AgentReport {
                status: ReportStatus::Confirmed,
                summary: "verified step 1".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "step 1 passed".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Approve, &mut app)
            .await
            .expect("handle Approve");

        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
                .await
                .expect("timed out");
            let is_finished = matches!(input, BridgeInput::Engine(EngineEvent::RunFinished(_)));
            let _ = step(&mut app, &regions, input);
            if is_finished {
                break;
            }
        }
        controller.shutdown(&mut app).await;

        let saved = checkpoints
            .load_state()
            .expect("load checkpoint")
            .expect("checkpoint exists");
        assert_eq!(saved.step_statuses[0], StepStatus::Passed);
        assert_eq!(saved.operator_decision, None);
        assert_eq!(app.run_passed, 1);
    }

    #[tokio::test]
    async fn approve_without_awaiting_step_sets_message() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let cp = WorkflowCheckpoint::new(&plan);
        assert_eq!(cp.step_statuses[0], StepStatus::Pending);
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        controller
            .handle(&AppAction::Approve, &mut app)
            .await
            .expect("handle Approve");
        assert_eq!(
            app.status_message.as_deref(),
            Some("no step awaiting operator")
        );
        assert!(controller.task.is_none());
    }

    #[tokio::test]
    async fn failed_ingest_restores_marker() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        assert_eq!(
            store.load_project().expect("load project").step_marker,
            "## Step "
        );

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        app.config.step_marker = "@@ ".into();
        let res = controller
            .handle(
                &AppAction::IngestPlan(PathBuf::from("missing.md")),
                &mut app,
            )
            .await;
        assert!(res.is_err());
        assert_eq!(app.config.step_marker, "## Step ");
    }

    #[tokio::test]
    async fn forward_operator_decision_delivers() {
        let (eng_op_tx, mut eng_op_rx) = mpsc::channel(1);
        let (stream_tx, mut stream_rx) = mpsc::channel(1);

        forward_operator_decision(&eng_op_tx, &stream_tx, OperatorDecision::Approve);

        assert_eq!(eng_op_rx.try_recv().unwrap(), OperatorDecision::Approve);
        assert!(stream_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn forward_operator_decision_full_sends_notice() {
        let (eng_op_tx, mut eng_op_rx) = mpsc::channel(1);
        let (stream_tx, mut stream_rx) = mpsc::channel(1);

        eng_op_tx.try_send(OperatorDecision::Approve).unwrap();
        forward_operator_decision(
            &eng_op_tx,
            &stream_tx,
            OperatorDecision::Reject {
                feedback: "x".into(),
            },
        );

        let sev = stream_rx.try_recv().unwrap();
        assert_eq!(sev.kind, StreamEventKind::SystemNotice);
        assert_eq!(sev.text, "operator decision dropped: channel full");
        assert!(stream_rx.try_recv().is_err());
        assert_eq!(eng_op_rx.try_recv().unwrap(), OperatorDecision::Approve);
        assert!(eng_op_rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn approve_while_running_clears_awaiting() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::GateAndOperator);
        app.step_statuses = vec![StepStatus::Pending];
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 2, 0, 0);

        let driver = Arc::new(MockAgentDriver::new());
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "dispatch to coder".into(),
                target_stage: Some(1),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "coder_1".into(),
                    instructions: "do step 1".into(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "coder_1",
            Ok(AgentReport {
                status: ReportStatus::Complete,
                summary: "implemented step 1".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "step 1 ready for operator approval".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
                .await
                .expect("timed out");
            let is_awaiting = matches!(
                input,
                BridgeInput::Engine(EngineEvent::AwaitingOperator { .. })
            );
            let _ = step(&mut app, &regions, input);
            if is_awaiting {
                break;
            }
        }
        assert_eq!(app.status, RunStatus::AwaitingOperator);
        assert!(app.awaiting_operator);

        controller
            .handle(&AppAction::Approve, &mut app)
            .await
            .expect("handle Approve");
        assert!(!app.awaiting_operator);
        assert_eq!(app.status, RunStatus::Running);

        controller.shutdown(&mut app).await;
    }

    #[tokio::test]
    async fn interrupt_without_task_keeps_awaiting_state() {
        let (_tmp, store, app) = setup_project_dir(ValidationMode::Auto);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[0] = StepStatus::AwaitingOperator;
        cp.phase = EnginePhase::AwaitingOperator;
        cp.awaiting_reason = Some("escalated".into());
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        let mut app = load_initial_app(&store, store.project_root()).expect("load_initial_app");
        assert_eq!(app.status, RunStatus::AwaitingOperator);
        assert!(app.awaiting_operator);

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        controller
            .handle(&AppAction::Interrupt, &mut app)
            .await
            .expect("handle Interrupt");

        assert_eq!(app.status, RunStatus::AwaitingOperator);
        assert!(app.awaiting_operator);
        assert_eq!(
            app.status_message.as_deref(),
            Some("no run in progress; Approve or Reject the waiting step")
        );
        assert!(!controller.cancel.is_cancelled());
    }

    #[test]
    fn initial_load_reconciles_appended_step() {
        let (_tmp, store, app) = setup_project_dir(ValidationMode::Auto);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        std::fs::write(
            &plan_path,
            "## Step 1: One\nbody 1\n## Step 2: Two\nbody 2\n## Step 3: Three\nbody 3\n",
        )
        .expect("write 3-step plan");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[0] = StepStatus::Passed;
        cp.current_step_index = 1;
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        std::fs::write(
            &plan_path,
            "## Step 1: One\nbody 1\n## Step 2: Two\nbody 2\n## Step 3: Three\nbody 3\n## Step 4: Four\nbody 4\n",
        )
        .expect("write 4-step plan");

        let loaded = load_initial_app(&store, store.project_root()).expect("load_initial_app");
        assert_eq!(
            loaded.step_statuses,
            vec![
                StepStatus::Passed,
                StepStatus::Pending,
                StepStatus::Pending,
                StepStatus::Pending,
            ]
        );
    }

    #[test]
    fn initial_load_reports_edited_step() {
        let (_tmp, store, app) = setup_project_dir(ValidationMode::Auto);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        std::fs::write(
            &plan_path,
            "## Step 1: One\nbody 1\n## Step 2: Two\nbody 2\n## Step 3: Three\nbody 3\n",
        )
        .expect("write 3-step plan");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[0] = StepStatus::Passed;
        cp.current_step_index = 1;
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        std::fs::write(
            &plan_path,
            "## Step 1: One\nedited body 1\n## Step 2: Two\nbody 2\n## Step 3: Three\nbody 3\n",
        )
        .expect("write edited plan");

        let loaded = load_initial_app(&store, store.project_root()).expect("load_initial_app");
        assert_eq!(
            loaded.step_statuses,
            vec![
                StepStatus::Pending,
                StepStatus::Pending,
                StepStatus::Pending,
            ]
        );
        assert!(
            loaded
                .status_message
                .as_deref()
                .is_some_and(|m| m.contains("step edited")),
            "expected 'step edited' in status_message, got {:?}",
            loaded.status_message
        );
    }

    #[tokio::test]
    async fn ingest_reconciles_checkpoint() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        std::fs::write(
            &plan_path,
            "## Step 1: One\nbody 1\n## Step 2: Two\nbody 2\n## Step 3: Three\nbody 3\n",
        )
        .expect("write 3-step plan");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[0] = StepStatus::Passed;
        cp.current_step_index = 1;
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        std::fs::write(
            &plan_path,
            "## Step 1: One\nbody 1\n## Step 2: Two\nbody 2\n## Step 3: Three\nbody 3\n## Step 4: Four\nbody 4\n",
        )
        .expect("write 4-step plan");

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        controller
            .handle(&AppAction::IngestPlan(PathBuf::from("PLAN.md")), &mut app)
            .await
            .expect("ingest PLAN.md");

        assert_eq!(
            app.step_statuses,
            vec![
                StepStatus::Passed,
                StepStatus::Pending,
                StepStatus::Pending,
                StepStatus::Pending,
            ]
        );
    }

    #[tokio::test]
    async fn run_error_is_redacted_in_tui() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        store
            .save_agent(&AgentConfig {
                agent_id: "cloud-orch".into(),
                display_name: "Cloud Orch".into(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".into(),
                    model: "cloud-model".into(),
                    temperature: 0.0,
                    max_context_tokens: 8192,
                    keychain_service: "orrery.test".into(),
                    keychain_account: "testuser".into(),
                },
            })
            .expect("save cloud-orch");
        app.config
            .replace_agent(0, 0, "cloud-orch")
            .expect("replace agent");
        store.save_project(&app.config).expect("save project");

        let driver = Arc::new(MockAgentDriver::new());
        driver.push(
            "cloud-orch",
            Err(Error::Agent {
                agent_id: "cloud-orch".into(),
                message: "upstream echoed sk-test-leak-123".into(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            store,
            Box::new(move || {
                let mut backends = make_mock_backends(Arc::clone(&driver_for_factory) as _);
                let secrets = InMemorySecretStore::new();
                secrets
                    .set(
                        "orrery.test",
                        "testuser",
                        &SecretValue::new("sk-test-leak-123"),
                    )
                    .expect("set secret");
                backends.secrets = Arc::new(secrets);
                Ok(backends)
            }),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if controller.poll_finished(&mut app).await {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("timed out");

        assert_eq!(app.status, RunStatus::Error);
        let msg = app.status_message.as_deref().expect("status_message");
        assert!(msg.contains("[REDACTED]"), "got {msg:?}");
        assert!(!msg.contains("sk-test-leak-123"), "leaked in {msg:?}");
        assert!(
            app.stream
                .iter()
                .all(|ev| !ev.text.contains("sk-test-leak-123")),
            "leaked in stream: {:?}",
            app.stream
        );
    }

    #[test]
    fn merge_action_into_copies_only_action_fields() {
        let mut disk = ProjectConfig::default_template("d");
        disk.gate_tools = vec!["srv:gate".into()];

        let mut edited = disk.clone();
        edited.execution_mode = ExecutionMode::Loop;
        edited.cycle_count = 4;
        edited.gate_tools = Vec::new();
        edited.stages[1].agent_ids = vec!["a".into()];

        merge_action_into(&mut disk, &edited, &AppAction::SetMode(ExecutionMode::Loop));
        assert_eq!(disk.execution_mode, ExecutionMode::Loop);
        assert_eq!(disk.cycle_count, 0);
        assert_eq!(disk.gate_tools, vec!["srv:gate".to_string()]);
        assert!(disk.stages[1].agent_ids.is_empty());

        merge_action_into(&mut disk, &edited, &AppAction::SetCycles(4));
        assert_eq!(disk.cycle_count, 4);

        merge_action_into(
            &mut disk,
            &edited,
            &AppAction::AssignAgent {
                stage: 1,
                agent_id: "a".into(),
            },
        );
        assert_eq!(disk.stages[1].agent_ids, vec!["a".to_string()]);
        assert_eq!(disk.gate_tools, vec!["srv:gate".to_string()]);

        let snapshot = disk.clone();
        merge_action_into(&mut disk, &edited, &AppAction::Quit);
        assert_eq!(disk, snapshot);
    }

    #[tokio::test]
    async fn tui_save_keeps_disk_changes() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let verify_store = store.clone();
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        let mut cfg = verify_store.load_project().unwrap();
        cfg.max_step_retries = 9;
        cfg.limits.mcp_call_timeout_secs = 1800;
        verify_store.save_project(&cfg).unwrap();

        app.config.execution_mode = ExecutionMode::Loop;
        controller
            .handle(&AppAction::SetMode(ExecutionMode::Loop), &mut app)
            .await
            .unwrap();

        let reloaded = verify_store.load_project().unwrap();
        assert_eq!(reloaded.execution_mode, ExecutionMode::Loop);
        assert_eq!(reloaded.max_step_retries, 9);
        assert_eq!(reloaded.limits.mcp_call_timeout_secs, 1800);
        assert_eq!(app.config.max_step_retries, 9);
    }

    #[test]
    fn initial_statuses_seed_completed_steps() {
        let tmp = TempDir::new().expect("tempdir");
        let global_dir = tmp.path().join("global");
        let project_dir = tmp.path().join("project");
        std::fs::create_dir_all(&project_dir).expect("create project dir");
        std::fs::create_dir_all(&global_dir).expect("create global dir");

        let store = ConfigStore::new(&project_dir, Some(global_dir)).expect("config store");
        store.init_project("demo").expect("init project");

        std::fs::write(
            project_dir.join("PLAN.md"),
            "### Completed\n| STEP 1 | done |\n### STEP 1: a\nA\n### STEP 2: b\nB\n",
        )
        .expect("write plan");

        let mut cfg = store.load_project().expect("load project");
        cfg.plan_path = PathBuf::from("PLAN.md");
        cfg.step_marker = "### STEP ".into();
        store.save_project(&cfg).expect("save project");

        let app = load_initial_app(&store, &project_dir).expect("load initial app");
        assert_eq!(
            app.step_statuses,
            vec![StepStatus::Passed, StepStatus::Pending]
        );
    }

    #[test]
    fn tui_plan_follows_phase_queue() {
        let tmp = TempDir::new().expect("tempdir");
        let global_dir = tmp.path().join("global");
        let project_dir = tmp.path().join("project");
        std::fs::create_dir_all(&project_dir).expect("create project dir");
        std::fs::create_dir_all(&global_dir).expect("create global dir");

        let store = ConfigStore::new(&project_dir, Some(global_dir)).expect("config store");
        store.init_project("demo").expect("init project");

        std::fs::write(
            project_dir.join("PLAN.md"),
            "### Completed\n| STEP 1 | done |\n### STEP 1: a\nA\n### STEP 2: b\nB\n",
        )
        .expect("write plan");

        let mut cfg = store.load_project().expect("load project");
        cfg.plan_path = PathBuf::from("PLAN.md");
        cfg.step_marker = "### STEP ".into();
        store.save_project(&cfg).expect("save project");

        std::fs::write(
            store.orrery_dir().join("phase.toml"),
            "[[queue]]\nstep = \"2\"\n[[queue]]\nuser = \"U1\"\n",
        )
        .expect("write phase.toml");

        let app = load_initial_app(&store, &project_dir).expect("load initial app");
        let plan = app.plan.expect("plan loaded");
        let step_ids: Vec<&str> = plan.steps.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(step_ids, vec!["2", "U1"]);
        assert_eq!(
            app.step_statuses,
            vec![StepStatus::Pending, StepStatus::Pending]
        );
    }

    #[tokio::test]
    async fn refresh_reloads_phase_queue_from_disk() {
        let tmp = TempDir::new().expect("tempdir");
        let global_dir = tmp.path().join("global");
        let project_dir = tmp.path().join("project");
        std::fs::create_dir_all(&project_dir).expect("create project dir");
        std::fs::create_dir_all(&global_dir).expect("create global dir");

        let store = ConfigStore::new(&project_dir, Some(global_dir.clone())).expect("config store");
        store.init_project("demo").expect("init project");

        std::fs::write(
            project_dir.join("PLAN.md"),
            "### Completed\n| STEP 1 | done |\n### STEP 1: a\nA\n### STEP 2: b\nB\n",
        )
        .expect("write plan");

        let mut cfg = store.load_project().expect("load project");
        cfg.plan_path = PathBuf::from("PLAN.md");
        cfg.step_marker = "### STEP ".into();
        store.save_project(&cfg).expect("save project");

        let mut app = load_initial_app(&store, &project_dir).expect("load initial app");
        let step_ids: Vec<&str> = app
            .plan
            .as_ref()
            .expect("plan loaded")
            .steps
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(step_ids, vec!["1", "2"]);

        std::fs::write(
            store.orrery_dir().join("phase.toml"),
            "[[queue]]\nstep = \"2\"\n",
        )
        .expect("write phase.toml");

        let mut controller = EngineController::new(
            ConfigStore::new(&project_dir, Some(global_dir)).expect("store"),
            Box::new(move || Ok(make_mock_backends(Arc::new(MockAgentDriver::new()) as _))),
        );

        controller
            .handle(&AppAction::Refresh, &mut app)
            .await
            .expect("refresh");

        let step_ids: Vec<&str> = app
            .plan
            .as_ref()
            .expect("plan loaded")
            .steps
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(step_ids, vec!["2"]);
        assert_eq!(app.step_statuses, vec![StepStatus::Pending]);
        assert_eq!(app.status_message, Some("Reloaded from disk".to_string()));
    }

    #[test]
    fn disk_stamp_changes_when_phase_file_appears() {
        let tmp = TempDir::new().expect("tempdir");
        let global_dir = tmp.path().join("global");
        let project_dir = tmp.path().join("project");
        std::fs::create_dir_all(&project_dir).expect("create project dir");
        std::fs::create_dir_all(&global_dir).expect("create global dir");

        let store = ConfigStore::new(&project_dir, Some(global_dir)).expect("config store");
        store.init_project("demo").expect("init project");

        std::fs::write(
            project_dir.join("PLAN.md"),
            "### Completed\n| STEP 1 | done |\n### STEP 1: a\nA\n### STEP 2: b\nB\n",
        )
        .expect("write plan");

        let mut cfg = store.load_project().expect("load project");
        cfg.plan_path = PathBuf::from("PLAN.md");
        cfg.step_marker = "### STEP ".into();
        store.save_project(&cfg).expect("save project");

        let before = disk_stamp(&store, Path::new("PLAN.md"));
        assert!(before.len() >= 4);
        assert!(before[1].is_none());

        std::fs::write(
            store.orrery_dir().join("phase.toml"),
            "[[queue]]\nstep = \"2\"\n",
        )
        .expect("write phase.toml");

        let after = disk_stamp(&store, Path::new("PLAN.md"));
        assert!(after[1].is_some());
        assert_ne!(after, before);
    }

    #[tokio::test]
    async fn run_reloads_plan_before_starting() {
        let tmp = TempDir::new().expect("tempdir");
        let global_dir = tmp.path().join("global");
        let project_dir = tmp.path().join("project");
        std::fs::create_dir_all(&project_dir).expect("create project dir");
        std::fs::create_dir_all(&global_dir).expect("create global dir");

        let store = ConfigStore::new(&project_dir, Some(global_dir.clone())).expect("config store");
        store.init_project("demo").expect("init project");

        std::fs::write(
            project_dir.join("PLAN.md"),
            "### Completed\n| STEP 1 | done |\n### STEP 1: a\nA\n### STEP 2: b\nB\n",
        )
        .expect("write plan");

        let mut cfg = store.load_project().expect("load project");
        cfg.plan_path = PathBuf::from("PLAN.md");
        cfg.step_marker = "### STEP ".into();
        store.save_project(&cfg).expect("save project");

        let mut app = load_initial_app(&store, &project_dir).expect("load initial app");
        let step_ids: Vec<&str> = app
            .plan
            .as_ref()
            .expect("plan loaded")
            .steps
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(step_ids, vec!["1", "2"]);

        std::fs::write(
            store.orrery_dir().join("phase.toml"),
            "[[queue]]\nstep = \"2\"\n",
        )
        .expect("write phase.toml");

        let driver = Arc::new(MockAgentDriver::new());
        driver.set_delay(Duration::from_secs(60));
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "passed".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            ConfigStore::new(&project_dir, Some(global_dir)).expect("store"),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("run");

        let step_ids: Vec<&str> = app
            .plan
            .as_ref()
            .expect("plan loaded")
            .steps
            .iter()
            .map(|s| s.id.as_str())
            .collect();
        assert_eq!(step_ids, vec!["2"]);

        controller
            .handle(&AppAction::Interrupt, &mut app)
            .await
            .expect("stop");
        controller.shutdown(&mut app).await;
    }

    #[test]
    fn tick_without_events_does_not_request_redraw() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );
        let regions = compute_regions_with_selection(Rect::new(0, 0, 120, 40), &mut app);

        let effects = step(&mut app, &regions, BridgeInput::Tick);
        assert!(!effects.redraw);
        assert!(!controller.drain_channels(&mut app, &regions));
    }

    #[tokio::test]
    async fn poll_finished_returns_true_when_draining_final_events() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        app.step_statuses = vec![StepStatus::Pending];
        let driver = Arc::new(MockAgentDriver::new());
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "dispatch to coder".into(),
                target_stage: Some(1),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "coder_1".into(),
                    instructions: "do step 1".into(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "coder_1",
            Ok(AgentReport {
                status: ReportStatus::Complete,
                summary: "implemented step 1".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::Dispatch,
                summary: "dispatch to validator".into(),
                target_stage: Some(2),
                allocations: vec![SubtaskAllocation {
                    target_agent_id: "val_1".into(),
                    instructions: "verify step 1".into(),
                    write_scope: Vec::new(),
                }],
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "val_1",
            Ok(AgentReport {
                status: ReportStatus::Confirmed,
                summary: "verified step 1".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "step 1 done".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        tokio::time::timeout(Duration::from_secs(5), async {
            while !controller
                .task
                .as_ref()
                .is_some_and(JoinHandle::is_finished)
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("engine task timed out");

        assert!(controller.poll_finished(&mut app).await);
        assert_eq!(app.status, RunStatus::Passed);
        assert_eq!(app.step_statuses[0], StepStatus::Passed);
    }

    #[test]
    fn reload_app_from_disk_clamps_stage_and_slot_indices_on_shrink() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        app.config.stages.push(StageConfig {
            role_id: "validator".into(),
            agent_ids: vec!["val_1".into()],
        });
        assert_eq!(app.config.stages.len(), 4);
        app.stage_selected = 3;
        app.stage_scroll = 2;
        app.slot_selected = 2;
        app.slot_scroll = 1;

        let mut shrunk = app.config.clone();
        shrunk.stages.truncate(orrery_core::config::MIN_STAGES);
        shrunk.stages[1].agent_ids.clear();
        store.save_project(&shrunk).expect("save shrunk project");

        let _ = reload_app_from_disk(&store, &mut app);

        assert_eq!(app.stage_selected, 1);
        assert_eq!(app.stage_scroll, 1);
        assert!(app.slot_selected <= app.unlocked_slots(1));
        assert_eq!(app.slot_scroll, 0);
        let regions = compute_regions_with_selection(Rect::new(0, 0, 100, 30), &mut app);
        assert!(!regions.stage_columns.is_empty());
    }

    #[tokio::test]
    async fn shutdown_signal_breaks_event_wait_and_shuts_down_controller() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::GateAndOperator);
        let regions = UiLayoutRegions::compute(Rect::new(0, 0, 100, 30), 2, 0, 0);
        let driver = Arc::new(MockAgentDriver::new());
        driver.set_delay(Duration::from_secs(60));
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "passed".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        loop {
            let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
                .await
                .expect("timed out waiting for engine to start");
            let is_round = matches!(input, BridgeInput::Engine(EngineEvent::RoundStarted { .. }));
            let _ = step(&mut app, &regions, input);
            if is_round {
                break;
            }
        }
        assert!(controller.has_running_task());

        let mut term_events = futures_util::stream::pending::<std::io::Result<Event>>();
        let mut tick_interval = tokio::time::interval(Duration::from_millis(TICK_INTERVAL_MS));
        let (term_tx, term_rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown_signal = async move {
            let _ = term_rx.await;
        };
        tokio::pin!(shutdown_signal);

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            let _ = term_tx.send(());
        });

        let exited = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match wait_for_next_event(
                    &mut term_events,
                    &mut controller,
                    &mut tick_interval,
                    &mut shutdown_signal,
                )
                .await
                .expect("wait_for_next_event failed")
                {
                    LoopWait::Exit => break true,
                    LoopWait::Input(input) => {
                        let _ = step(&mut app, &regions, input);
                    }
                    LoopWait::Ignore => {}
                }
            }
        })
        .await
        .expect("shutdown signal did not break event wait");

        assert!(exited);

        tokio::time::timeout(Duration::from_secs(5), controller.shutdown(&mut app))
            .await
            .expect("controller.shutdown hung after termination signal");

        assert!(!controller.has_running_task());
        assert!(controller.task.is_none());
        assert_eq!(app.status, RunStatus::Idle);
    }

    #[test]
    fn apply_task_result_applies_outcome_when_still_running() {
        let tmp = TempDir::new().expect("tempdir");
        let mut app = sample_app(tmp.path());
        app.status = RunStatus::Running;

        let changed = EngineController::apply_task_result(
            &mut app,
            Ok(Ok(RunOutcome::Completed { steps_passed: 2 })),
        );
        assert!(changed);
        assert_eq!(app.status, RunStatus::Passed);
        assert_eq!(app.run_passed, 2);

        let changed_again = EngineController::apply_task_result(
            &mut app,
            Ok(Ok(RunOutcome::Completed { steps_passed: 5 })),
        );
        assert!(!changed_again);
        assert_eq!(app.status, RunStatus::Passed);
        assert_eq!(app.run_passed, 2);
    }

    #[tokio::test]
    async fn start_run_forwards_recent_stream_startup_notices() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        store
            .save_mcp_server(&orrery_core::config::McpServerConfig {
                server_id: "unused_srv".into(),
                transport: orrery_core::config::McpTransportConfig::Stdio {
                    command: "echo".into(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .expect("save mcp server");

        let driver = Arc::new(MockAgentDriver::new());
        driver.push(
            "orch",
            Ok(AgentReport {
                status: ReportStatus::StepPassed,
                summary: "passed".into(),
                target_stage: None,
                allocations: Vec::new(),
                feedback: None,
                artifacts: Vec::new(),
            }),
        );
        let driver_for_factory = Arc::clone(&driver);

        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_factory) as _))),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");

        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if controller.poll_finished(&mut app).await {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("run did not finish in time");

        assert!(
            app.stream.iter().any(|ev| {
                ev.kind == StreamEventKind::SystemNotice
                    && ev.text.contains("unused_srv")
                    && ev.text.contains("not connected")
            }),
            "expected startup notice for unused_srv in app.stream, got: {:?}",
            app.stream
        );
    }

    struct BlockingMcpConnector {
        entered: Arc<tokio::sync::Notify>,
    }

    impl orrery_core::mcp::McpConnector for BlockingMcpConnector {
        fn connect<'life0, 'life1, 'async_trait>(
            &'life0 self,
            _server: &'life1 orrery_core::config::McpServerConfig,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<Output = Result<Arc<dyn orrery_core::mcp::McpTransport>>>
                    + Send
                    + 'async_trait,
            >,
        >
        where
            'life0: 'async_trait,
            'life1: 'async_trait,
            Self: 'async_trait,
        {
            let entered = Arc::clone(&self.entered);
            Box::pin(async move {
                entered.notify_one();
                std::future::pending().await
            })
        }
    }

    #[tokio::test]
    async fn cancel_during_build_engine_returns_interrupted() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        store
            .save_mcp_server(&orrery_core::config::McpServerConfig {
                server_id: "slow".into(),
                transport: orrery_core::config::McpTransportConfig::Stdio {
                    command: "echo".into(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .expect("save mcp server");

        let mut orch_role = app
            .roles
            .iter()
            .find(|r| r.role_id == "orchestrator")
            .expect("orchestrator role")
            .clone();
        orch_role.allowed_mcp_tools.push("slow:*".into());
        store
            .save_role(&orch_role, "# rules\n")
            .expect("save orchestrator role");

        let entered = Arc::new(tokio::sync::Notify::new());
        let entered_for_factory = Arc::clone(&entered);

        let mut controller = EngineController::new(
            store,
            Box::new(move || {
                let mut backends = make_mock_backends(Arc::new(MockAgentDriver::new()));
                backends.connector = Arc::new(BlockingMcpConnector {
                    entered: Arc::clone(&entered_for_factory),
                });
                Ok(backends)
            }),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");
        assert_eq!(app.status, RunStatus::Running);

        tokio::time::timeout(Duration::from_secs(2), entered.notified())
            .await
            .expect("build_engine did not enter MCP connect");

        controller
            .handle(&AppAction::Interrupt, &mut app)
            .await
            .expect("handle Interrupt");

        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if controller.poll_finished(&mut app).await {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("build_engine did not exit promptly after Interrupt");

        assert!(!controller.has_running_task());
        assert_eq!(app.status, RunStatus::Idle);
    }

    #[tokio::test]
    async fn controller_blocks_edits_while_running() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        store
            .save_mcp_server(&orrery_core::config::McpServerConfig {
                server_id: "slow".into(),
                transport: orrery_core::config::McpTransportConfig::Stdio {
                    command: "echo".into(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .expect("save mcp server");

        let mut orch_role = app
            .roles
            .iter()
            .find(|r| r.role_id == "orchestrator")
            .expect("orchestrator role")
            .clone();
        orch_role.allowed_mcp_tools.push("slow:*".into());
        store
            .save_role(&orch_role, "# rules\n")
            .expect("save orchestrator role");

        let entered = Arc::new(tokio::sync::Notify::new());
        let entered_for_factory = Arc::clone(&entered);

        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || {
                let mut backends = make_mock_backends(Arc::new(MockAgentDriver::new()));
                backends.connector = Arc::new(BlockingMcpConnector {
                    entered: Arc::clone(&entered_for_factory),
                });
                Ok(backends)
            }),
        );

        controller
            .handle(&AppAction::Run, &mut app)
            .await
            .expect("handle Run");
        tokio::time::timeout(Duration::from_secs(2), entered.notified())
            .await
            .expect("engine did not start");

        app.config.execution_mode = ExecutionMode::Loop;
        controller
            .handle(&AppAction::SetMode(ExecutionMode::Loop), &mut app)
            .await
            .expect("blocked edit returns Ok(())");

        assert_eq!(app.config.execution_mode, ExecutionMode::Run);
        assert_eq!(
            store.load_project().expect("load project").execution_mode,
            ExecutionMode::Run
        );
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );

        controller.shutdown(&mut app).await;
    }

    #[tokio::test]
    async fn offline_operator_decision_reconciles_edited_plan() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[0] = StepStatus::AwaitingOperator;
        cp.phase = EnginePhase::AwaitingOperator;
        cp.awaiting_reason = Some("escalated".into());
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        std::fs::write(
            &plan_path,
            "## Step 1: Edited while awaiting\nChanged body\n",
        )
        .expect("edit plan on disk");

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        let err = controller
            .handle(&AppAction::Approve, &mut app)
            .await
            .expect_err("reconcile should reject edited in-progress step");
        assert!(
            matches!(err, Error::Engine { .. }),
            "expected Error::Engine, got: {err:?}"
        );
        assert!(!controller.has_running_task());
        let saved = checkpoints
            .load_state()
            .expect("load checkpoint")
            .expect("checkpoint exists");
        assert_eq!(saved.operator_decision, None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_disk_save_rolls_back_app_config() {
        use std::os::unix::fs::PermissionsExt;

        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        assert_eq!(app.config.execution_mode, ExecutionMode::Run);

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        app.config.execution_mode = ExecutionMode::Loop;

        let orrery_dir = store.orrery_dir();
        std::fs::set_permissions(&orrery_dir, std::fs::Permissions::from_mode(0o555))
            .expect("make .orrery read-only");
        let res = controller
            .handle(&AppAction::SetMode(ExecutionMode::Loop), &mut app)
            .await;
        std::fs::set_permissions(&orrery_dir, std::fs::Permissions::from_mode(0o755))
            .expect("restore .orrery permissions");

        assert!(res.is_err(), "expected disk save to fail on read-only dir");
        assert_eq!(app.config.execution_mode, ExecutionMode::Run);
    }

    #[test]
    fn build_tui_controller_propagates_config_home() {
        let dir = TempDir::new().expect("tempdir");
        let custom_config_home = dir.path().join("custom-config-home");
        let store =
            ConfigStore::new(dir.path(), Some(custom_config_home.clone())).expect("config store");
        store.init_project("demo").expect("init project");

        let agents_dir = custom_config_home.join("orrery").join("agents");
        std::fs::create_dir_all(&agents_dir).expect("create global agents dir");
        std::fs::write(
            agents_dir.join("custom-global.toml"),
            r#"agent_id = "custom-global"
display_name = "Custom Global"

[backend]
type = "LocalModel"
inference_id = "inf"
model = "m"
temperature = 0.0
max_context_tokens = 4096
"#,
        )
        .expect("write custom-global agent");

        let (app, _controller) = build_tui_controller(dir.path(), Some(custom_config_home))
            .expect("build_tui_controller should succeed");
        assert!(
            app.agents.iter().any(|a| a.agent_id == "custom-global"),
            "expected app.agents to contain custom-global, got: {:?}",
            app.agents
        );
    }

    #[tokio::test]
    async fn controller_blocks_edits_while_running_rolls_back_config() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );
        controller.task = Some(tokio::spawn(std::future::pending::<
            std::result::Result<RunOutcome, String>,
        >()));

        app.config.execution_mode = ExecutionMode::Loop;
        app.config.cycle_count = 9;
        app.config.stages.truncate(1);
        app.stage_selected = 2;

        controller
            .handle(&AppAction::SetCycles(9), &mut app)
            .await
            .expect("blocked edit returns Ok(())");

        let disk = store.load_project().expect("load project");
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
        assert_eq!(app.config.execution_mode, disk.execution_mode);
        assert_eq!(app.config.cycle_count, disk.cycle_count);
        assert_eq!(app.config.stages.len(), disk.stages.len());

        app.config.plan_path = PathBuf::from("OTHER.md");
        controller
            .handle(&AppAction::IngestPlan(PathBuf::from("OTHER.md")), &mut app)
            .await
            .expect("blocked ingest returns Ok(())");
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
        assert_eq!(app.config.plan_path, disk.plan_path);

        if let Some(t) = controller.task.take() {
            t.abort();
        }
    }

    #[tokio::test]
    async fn offline_operator_decision_fails_without_saving_when_plan_missing() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let plan_path = store
            .resolve_safe_path(&app.config.plan_path)
            .expect("plan path");
        let plan =
            ImplementationPlan::from_file(&plan_path, &app.config.step_marker).expect("parse plan");
        let mut cp = WorkflowCheckpoint::new(&plan);
        cp.step_statuses[0] = StepStatus::AwaitingOperator;
        cp.phase = EnginePhase::AwaitingOperator;
        cp.awaiting_reason = Some("escalated".into());
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints.save_state(&cp).expect("save checkpoint");

        std::fs::remove_file(&plan_path).expect("delete plan file");

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        let err = controller
            .apply_operator_decision(OperatorDecision::Approve, &mut app)
            .expect_err("missing plan must fail offline operator decision");
        assert!(
            matches!(err, Error::Io { .. }),
            "expected Error::Io for missing plan, got: {err:?}"
        );
        assert!(!controller.has_running_task());
        let reloaded = checkpoints
            .load_state()
            .expect("load checkpoint")
            .expect("checkpoint exists");
        assert_eq!(reloaded.operator_decision, None);
    }

    #[test]
    fn apply_task_result_exits_awaiting_operator_on_interrupted() {
        let tmp = TempDir::new().expect("tempdir");
        let mut app = sample_app(tmp.path());
        app.status = RunStatus::AwaitingOperator;
        app.awaiting_operator = true;

        let changed =
            EngineController::apply_task_result(&mut app, Ok(Ok(RunOutcome::Interrupted)));
        assert!(changed);
        assert_eq!(app.status, RunStatus::Idle);
        assert!(!app.awaiting_operator);
    }

    #[tokio::test]
    async fn drain_remaining_forwards_lagged_stream_and_engine_events() {
        let (stream_btx, mut stream_sub) = tokio::sync::broadcast::channel::<StreamEvent>(2);
        let (eng_btx, mut eng_sub) = tokio::sync::broadcast::channel::<EngineEvent>(4);
        let (stream_tx, mut stream_rx) = mpsc::channel::<StreamEvent>(16);
        let (eng_tx, mut eng_rx) = mpsc::channel::<EngineEvent>(16);

        for i in 1..=5 {
            let _ = stream_btx.send(StreamEvent::notice(format!("msg-{i}")));
        }
        let expected_engine = EngineEvent::RunFinished(RunOutcome::Completed { steps_passed: 1 });
        let _ = eng_btx.send(expected_engine.clone());

        let mut dropped = 0;
        drain_remaining(
            &mut stream_sub,
            &mut eng_sub,
            &stream_tx,
            &eng_tx,
            &mut dropped,
        )
        .await;

        assert_eq!(dropped, 0);
        let mut received_stream = Vec::new();
        while let Ok(sev) = stream_rx.try_recv() {
            received_stream.push(sev);
        }
        assert!(
            received_stream
                .iter()
                .any(|e| e.text.contains("3 stream events dropped")),
            "expected dropped-events notice, got: {received_stream:?}"
        );
        assert!(
            received_stream.iter().any(|e| e.text == "msg-4")
                && received_stream.iter().any(|e| e.text == "msg-5"),
            "expected remaining stream events msg-4 and msg-5, got: {received_stream:?}"
        );
        assert_eq!(
            eng_rx.try_recv().expect("engine event forwarded"),
            expected_engine
        );
    }

    #[tokio::test]
    async fn tui_event_loop_handles_resize_keys_and_shutdown_signal() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("test terminal");

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown_signal = async move {
            let _ = shutdown_rx.await;
        };
        tokio::pin!(shutdown_signal);

        let events = vec![
            Ok(Event::Resize(90, 30)),
            Ok(Event::Key(KeyEvent::new(
                KeyCode::Char('?'),
                KeyModifiers::NONE,
            ))),
        ];
        let event_stream = futures_util::stream::unfold(
            (events.into_iter(), Some(shutdown_tx)),
            |(mut iter, mut tx)| async move {
                if let Some(ev) = iter.next() {
                    Some((ev, (iter, tx)))
                } else {
                    if let Some(sender) = tx.take() {
                        let _ = sender.send(());
                    }
                    std::future::pending().await
                }
            },
        );
        tokio::pin!(event_stream);

        let mut mouse_toggles = Vec::new();
        let res = tokio::time::timeout(
            Duration::from_secs(5),
            run_event_loop(
                &mut terminal,
                &mut app,
                &mut controller,
                &mut event_stream,
                &mut shutdown_signal,
                |enable| {
                    mouse_toggles.push(enable);
                    Ok(())
                },
            ),
        )
        .await
        .expect("event loop timed out");

        assert!(res.is_ok(), "event loop returned error: {res:?}");
        assert_eq!(app.modal, crate::app::Modal::Help);
        assert!(!controller.has_running_task());
    }

    #[test]
    fn disk_stamp_detects_catalog_edits() {
        let (_tmp, store, _app) = setup_project_dir(ValidationMode::Auto);
        let before = disk_stamp(&store, Path::new("PLAN.md"));

        let extra_agent = AgentConfig {
            agent_id: "new_agent".into(),
            display_name: "New Agent".into(),
            backend: AgentBackend::LocalModel {
                inference_id: "inf".into(),
                model: "m".into(),
                temperature: 0.0,
                max_context_tokens: 4096,
            },
        };
        store.save_agent(&extra_agent).expect("save extra agent");

        let after = disk_stamp(&store, Path::new("PLAN.md"));
        assert_ne!(after, before);
    }

    #[test]
    fn terminal_guard_set_mouse_capture_noop_when_unchanged() {
        let mut guard = TerminalGuard {
            mouse_capture: true,
        };
        assert!(guard.set_mouse_capture(true).is_ok());
        assert!(guard.mouse_capture);
        std::mem::forget(guard);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn set_theme_persists_reloads_rolls_back_and_blocks_while_running() {
        use std::os::unix::fs::PermissionsExt;

        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let themes_dir = store.orrery_dir().join("themes");
        std::fs::create_dir_all(&themes_dir).expect("create themes dir");

        let solar_path = themes_dir.join("solar.ron");
        std::fs::write(
            &solar_path,
            "(palette: (primary: (10, 200, 120)), chrome: (border_style: Rounded))\n",
        )
        .expect("write solar theme");
        std::fs::write(themes_dir.join("broken.ron"), "(palette: (").expect("write broken theme");

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        // (a) Valid theme persists to project.toml, updates app.theme, and clears app.theme_warning.
        app.theme_warning = Some("stale warning".into());
        app.refresh_warnings();
        app.config.theme = Some("solar".into());
        controller
            .handle(&AppAction::SetTheme("solar".into()), &mut app)
            .await
            .expect("valid theme should succeed");
        let solar_theme = app.theme.clone();
        assert_eq!(app.config.theme.as_deref(), Some("solar"));
        assert_eq!(
            store.load_project().expect("load project").theme.as_deref(),
            Some("solar")
        );
        assert_eq!(
            solar_theme.primary(),
            ratatui::style::Color::Rgb(10, 200, 120)
        );
        assert_eq!(
            solar_theme.border_type(),
            ratatui::widgets::BorderType::Rounded
        );
        assert_eq!(app.theme_warning, None);
        assert_eq!(app.status_message.as_deref(), Some("Theme set to solar"));

        // (b) Malformed .ron rolls back app.config.theme and leaves app.theme and project.toml untouched.
        let project_toml_before = std::fs::read_to_string(store.orrery_dir().join("project.toml"))
            .expect("read project.toml");
        app.config.theme = Some("broken".into());
        let err = controller
            .handle(&AppAction::SetTheme("broken".into()), &mut app)
            .await;
        assert!(err.is_err(), "expected malformed theme to fail");
        assert_eq!(app.config.theme.as_deref(), Some("solar"));
        assert_eq!(app.theme, solar_theme);
        assert_eq!(
            std::fs::read_to_string(store.orrery_dir().join("project.toml"))
                .expect("read project.toml"),
            project_toml_before
        );

        // (c) Read-only .orrery save failure rolls back app.config.theme and leaves app.theme unchanged.
        app.config.theme = None;
        let orrery_dir = store.orrery_dir();
        std::fs::set_permissions(&orrery_dir, std::fs::Permissions::from_mode(0o555))
            .expect("make .orrery read-only");
        let save_err = controller
            .handle(&AppAction::SetTheme(BUILTIN_THEME_NAME.into()), &mut app)
            .await;
        std::fs::set_permissions(&orrery_dir, std::fs::Permissions::from_mode(0o755))
            .expect("restore .orrery permissions");
        assert!(
            save_err.is_err(),
            "expected save to fail on read-only .orrery"
        );
        assert_eq!(app.config.theme.as_deref(), Some("solar"));
        assert_eq!(app.theme, solar_theme);

        // (d) Running task blocks edit with EDIT_BLOCKED_WHILE_RUNNING.
        controller.task = Some(tokio::spawn(std::future::pending::<
            std::result::Result<RunOutcome, String>,
        >()));
        app.config.theme = None;
        controller
            .handle(&AppAction::SetTheme(BUILTIN_THEME_NAME.into()), &mut app)
            .await
            .expect("blocked edit returns Ok(())");
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );
        assert_eq!(app.config.theme.as_deref(), Some("solar"));
        assert_eq!(app.theme, solar_theme);
        if let Some(t) = controller.task.take() {
            t.abort();
        }

        // (e) disk_stamp changes when .orrery/themes/solar.ron is modified.
        let before = disk_stamp(&store, Path::new("PLAN.md"));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(&solar_path)
            .expect("open solar.ron");
        std::io::Write::write_all(
            &mut file,
            b"(palette: (primary: (50, 220, 140)), chrome: (border_style: Double))\n",
        )
        .expect("rewrite solar.ron");
        file.set_modified(SystemTime::now() + Duration::from_secs(2))
            .expect("bump mtime");
        drop(file);
        let after = disk_stamp(&store, Path::new("PLAN.md"));
        assert_ne!(after, before);
    }

    #[test]
    fn load_initial_app_falls_back_to_default_on_broken_theme() {
        let (_tmp, store, _app) = setup_project_dir(ValidationMode::Auto);
        let themes_dir = store.orrery_dir().join("themes");
        std::fs::create_dir_all(&themes_dir).expect("create themes dir");
        std::fs::write(themes_dir.join("broken.ron"), "(palette: (").expect("write broken theme");

        // Malformed theme in project.toml -> falls back to default with warning.
        let mut cfg = store.load_project().expect("load project");
        cfg.theme = Some("broken".into());
        store
            .save_project(&cfg)
            .expect("save project with broken theme");

        let app_broken = load_initial_app(&store, store.project_root())
            .expect("load_initial_app should succeed on malformed theme");
        assert_eq!(app_broken.theme, Theme::default());
        let warn_broken = app_broken
            .theme_warning
            .as_ref()
            .expect("theme_warning should be populated for malformed theme");
        assert!(
            app_broken.warnings.iter().any(|w| w == warn_broken),
            "expected theme_warning in app.warnings: {:?}",
            app_broken.warnings
        );

        // Missing theme in project.toml -> falls back to default with warning.
        cfg.theme = Some("nonexistent".into());
        store
            .save_project(&cfg)
            .expect("save project with missing theme");

        let app_missing = load_initial_app(&store, store.project_root())
            .expect("load_initial_app should succeed on missing theme");
        assert_eq!(app_missing.theme, Theme::default());
        let warn_missing = app_missing
            .theme_warning
            .as_ref()
            .expect("theme_warning should be populated for missing theme");
        assert!(
            app_missing.warnings.iter().any(|w| w == warn_missing),
            "expected theme_warning in app.warnings: {:?}",
            app_missing.warnings
        );
    }

    #[tokio::test]
    async fn run_event_loop_set_theme_refreshes_disk_stamp_without_spurious_reload() {
        let (_tmp, store, _app) = setup_project_dir(ValidationMode::Auto);
        std::fs::remove_file(store.project_root().join("PLAN.md")).expect("remove PLAN.md");

        let themes_dir = store.orrery_dir().join("themes");
        std::fs::create_dir_all(&themes_dir).expect("create themes dir");
        std::fs::write(
            themes_dir.join("solar.ron"),
            "(palette: (primary: (10, 200, 120)), chrome: (border_style: Rounded))\n",
        )
        .expect("write solar theme");

        let project_toml = store.orrery_dir().join("project.toml");
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&project_toml)
            .expect("open project.toml");
        file.set_modified(SystemTime::now() - Duration::from_secs(10))
            .expect("backdate project.toml");
        drop(file);

        let mut app = load_initial_app(&store, store.project_root()).expect("load initial app");
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store,
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("test terminal");

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown_signal = async move {
            let _ = shutdown_rx.await;
        };
        tokio::pin!(shutdown_signal);

        let keys = vec![
            Ok(Event::Key(KeyEvent::new(
                KeyCode::Char('s'),
                KeyModifiers::NONE,
            ))),
            Ok(Event::Key(KeyEvent::new(
                KeyCode::Char('t'),
                KeyModifiers::NONE,
            ))),
            Ok(Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE))),
            Ok(Event::Key(KeyEvent::new(
                KeyCode::Enter,
                KeyModifiers::NONE,
            ))),
        ];
        let event_stream = futures_util::stream::unfold(
            (keys.into_iter(), Some(shutdown_tx)),
            |(mut iter, mut tx)| async move {
                if let Some(ev) = iter.next() {
                    Some((ev, (iter, tx)))
                } else {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                    if let Some(sender) = tx.take() {
                        let _ = sender.send(());
                    }
                    std::future::pending().await
                }
            },
        );
        tokio::pin!(event_stream);

        let res = tokio::time::timeout(
            Duration::from_secs(5),
            run_event_loop_with_poll_interval(
                &mut terminal,
                &mut app,
                &mut controller,
                &mut event_stream,
                &mut shutdown_signal,
                |_| Ok(()),
                Duration::from_millis(10),
            ),
        )
        .await
        .expect("event loop timed out");

        assert!(res.is_ok(), "event loop returned error: {res:?}");
        assert_eq!(app.config.theme.as_deref(), Some("solar"));
        assert_eq!(
            app.theme.primary(),
            ratatui::style::Color::Rgb(10, 200, 120)
        );
        assert_eq!(app.status_message.as_deref(), Some("Theme set to solar"));
    }

    #[tokio::test]
    async fn run_event_loop_blocked_edit_does_not_mask_external_disk_edits() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        assert_eq!(app.status, RunStatus::Idle);

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        let (task_tx, task_rx) = tokio::sync::oneshot::channel::<()>();
        controller.task = Some(tokio::spawn(async move {
            let _ = task_rx.await;
            Ok(RunOutcome::Completed { steps_passed: 0 })
        }));

        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).expect("test terminal");

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
        let shutdown_signal = async move {
            let _ = shutdown_rx.await;
        };
        tokio::pin!(shutdown_signal);

        let store_for_stream = store.clone();
        let event_stream = futures_util::stream::unfold(
            (0u8, Some(task_tx), Some(shutdown_tx), store_for_stream),
            |(step_idx, mut task_tx, mut shutdown_tx, store)| async move {
                match step_idx {
                    0 => {
                        let external_agent = AgentConfig {
                            agent_id: "external_agent".into(),
                            display_name: "External Agent".into(),
                            backend: AgentBackend::LocalModel {
                                inference_id: "inf".into(),
                                model: "m".into(),
                                temperature: 0.0,
                                max_context_tokens: 4096,
                            },
                        };
                        store
                            .save_agent(&external_agent)
                            .expect("save external_agent");
                        Some((
                            Ok(Event::Key(KeyEvent::new(
                                KeyCode::Char('l'),
                                KeyModifiers::NONE,
                            ))),
                            (1, task_tx, shutdown_tx, store),
                        ))
                    }
                    1 => Some((
                        Ok(Event::Key(KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE))),
                        (2, task_tx, shutdown_tx, store),
                    )),
                    _ => {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        if let Some(tx) = task_tx.take() {
                            let _ = tx.send(());
                        }
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        if let Some(tx) = shutdown_tx.take() {
                            let _ = tx.send(());
                        }
                        std::future::pending().await
                    }
                }
            },
        );
        tokio::pin!(event_stream);

        let res = tokio::time::timeout(
            Duration::from_secs(5),
            run_event_loop_with_poll_interval(
                &mut terminal,
                &mut app,
                &mut controller,
                &mut event_stream,
                &mut shutdown_signal,
                |_| Ok(()),
                Duration::from_millis(10),
            ),
        )
        .await
        .expect("event loop timed out");

        assert!(res.is_ok(), "event loop returned error: {res:?}");
        assert!(
            app.agents.iter().any(|a| a.agent_id == "external_agent"),
            "expected external_agent to be reloaded after running task completed, got: {:?}",
            app.agents.iter().map(|a| &a.agent_id).collect::<Vec<_>>()
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn set_theme_preserves_list_themes_warning() {
        let (tmp, store, _app) = setup_project_dir(ValidationMode::Auto);
        let themes_dir = store.orrery_dir().join("themes");
        std::fs::create_dir_all(&themes_dir).expect("create themes dir");

        let outside_file = tmp.path().join("outside.ron");
        std::fs::write(&outside_file, "(palette: (primary: (1, 2, 3)))\n")
            .expect("write outside theme");
        std::os::unix::fs::symlink(&outside_file, themes_dir.join("escape.ron"))
            .expect("symlink escape.ron");

        let mut app = load_initial_app(&store, store.project_root())
            .expect("load_initial_app should succeed with theme list error");
        let list_warn = app
            .theme_list_warning
            .clone()
            .expect("theme_list_warning should be populated");
        assert!(
            app.warnings.iter().any(|w| w == &list_warn),
            "expected theme_list_warning in app.warnings: {:?}",
            app.warnings
        );

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );
        controller
            .handle(&AppAction::SetTheme(BUILTIN_THEME_NAME.into()), &mut app)
            .await
            .expect("setting default theme should succeed");
        assert_eq!(app.theme_warning, None);
        let list_warn_after = app
            .theme_list_warning
            .clone()
            .expect("theme_list_warning should remain populated after SetTheme");
        assert!(
            app.warnings.iter().any(|w| w == &list_warn_after),
            "expected theme_list_warning to remain in app.warnings: {:?}",
            app.warnings
        );

        let mut cfg = store.load_project().expect("load project");
        cfg.theme = Some("nonexistent".into());
        store
            .save_project(&cfg)
            .expect("save project with missing theme");

        let app_both = load_initial_app(&store, store.project_root())
            .expect("load_initial_app should succeed with both theme and list warnings");
        let theme_warn = app_both
            .theme_warning
            .as_ref()
            .expect("theme_warning should be populated for missing theme");
        let list_warn_both = app_both
            .theme_list_warning
            .as_ref()
            .expect("theme_list_warning should be populated for symlink escape");
        assert!(
            app_both.warnings.iter().any(|w| w == theme_warn),
            "expected theme_warning in app.warnings: {:?}",
            app_both.warnings
        );
        assert!(
            app_both.warnings.iter().any(|w| w == list_warn_both),
            "expected theme_list_warning in app.warnings: {:?}",
            app_both.warnings
        );
    }

    #[tokio::test]
    async fn catalog_actions_persist_preserve_concurrent_edits_and_refresh_stamp() {
        use orrery_core::config::{
            CatalogKind, CatalogSource, McpServerConfig, McpTransportConfig, WriteToolSpec,
        };
        use ratatui::backend::TestBackend;

        let (_tmp, store, _seed) = setup_project_dir(ValidationMode::Auto);

        // Seed a global role so we can test project override and fallback to global on remove.
        let global_roles_dir = store.global_dir().expect("global dir").join("roles");
        std::fs::create_dir_all(&global_roles_dir).expect("create global roles dir");
        std::fs::write(
            global_roles_dir.join("global_reviewer.toml"),
            concat!(
                "role_id = \"global_reviewer\"\n",
                "display_name = \"Global Reviewer\"\n",
                "kind = \"Validator\"\n",
                "rules_file = \"global_reviewer.md\"\n",
                "allowed_mcp_tools = []\n",
            ),
        )
        .expect("write global role toml");
        std::fs::write(
            global_roles_dir.join("global_reviewer.md"),
            "# Global rules\n",
        )
        .expect("write global role rules");

        // Create a valid compose file inside .orrery/ for Compose inference testing.
        std::fs::write(
            store.orrery_dir().join("compose.yml"),
            "services:\n  llm:\n    image: example.com/llm:latest\n",
        )
        .expect("write compose.yml");

        let mut app =
            load_initial_app(&store, store.project_root()).expect("load_initial_app should work");
        assert_eq!(
            app.catalog_sources
                .get(&(CatalogKind::Role, "global_reviewer".into())),
            Some(&CatalogSource::Global)
        );
        assert_eq!(
            app.role_rules.get("global_reviewer").map(String::as_str),
            Some("# Global rules\n")
        );

        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        // Concurrently modify project.toml on disk (execution_mode = Loop).
        let mut external_cfg = store.load_project().expect("load project");
        external_cfg.execution_mode = ExecutionMode::Loop;
        store
            .save_project(&external_cfg)
            .expect("save external project.toml edit");

        // 1. Override the global role in project scope, then remove it to reveal global again.
        let project_override_role = RoleConfig {
            role_id: "global_reviewer".into(),
            display_name: "Project Reviewer".into(),
            kind: RoleKind::Validator,
            rules_file: "global_reviewer.md".into(),
            allowed_mcp_tools: vec!["fs:read".into()],
            skills: vec![],
        };
        controller
            .handle(
                &AppAction::SaveRole {
                    role: project_override_role.clone(),
                    rules_markdown: "# Project override rules\n".into(),
                },
                &mut app,
            )
            .await
            .expect("SaveRole override should succeed");
        assert_eq!(
            app.status_message.as_deref(),
            Some("Saved role 'global_reviewer'")
        );
        assert_eq!(app.config.execution_mode, ExecutionMode::Loop);
        assert_eq!(
            store.load_project().expect("reload project").execution_mode,
            ExecutionMode::Loop
        );
        assert_eq!(
            app.catalog_sources
                .get(&(CatalogKind::Role, "global_reviewer".into())),
            Some(&CatalogSource::ProjectOverridesGlobal)
        );
        assert_eq!(
            app.role_rules.get("global_reviewer").map(String::as_str),
            Some("# Project override rules\n")
        );

        controller
            .handle(&AppAction::RemoveRole("global_reviewer".into()), &mut app)
            .await
            .expect("RemoveRole should succeed");
        assert_eq!(
            app.status_message.as_deref(),
            Some("Removed role 'global_reviewer'")
        );
        assert_eq!(
            app.catalog_sources
                .get(&(CatalogKind::Role, "global_reviewer".into())),
            Some(&CatalogSource::Global)
        );
        assert_eq!(
            app.role_rules.get("global_reviewer").map(String::as_str),
            Some("# Global rules\n")
        );

        // 2. Save, edit, and remove an MCP server.
        let mcp = McpServerConfig {
            server_id: "fs_srv".into(),
            transport: McpTransportConfig::Stdio {
                command: "mcp-fs".into(),
                args: vec!["--ro".into()],
            },
            write_tools: vec![WriteToolSpec {
                tool: "write_file".into(),
                path_args: vec!["path".into()],
            }],
        };
        controller
            .handle(&AppAction::SaveMcpServer(mcp.clone()), &mut app)
            .await
            .expect("SaveMcpServer should succeed");
        assert_eq!(
            app.status_message.as_deref(),
            Some("Saved MCP server 'fs_srv'")
        );
        assert!(app.mcp_servers.iter().any(|s| s.server_id == "fs_srv"));
        assert_eq!(
            app.catalog_sources
                .get(&(CatalogKind::McpServer, "fs_srv".into())),
            Some(&CatalogSource::Project)
        );
        controller
            .handle(&AppAction::RemoveMcpServer("fs_srv".into()), &mut app)
            .await
            .expect("RemoveMcpServer should succeed");
        assert_eq!(
            app.status_message.as_deref(),
            Some("Removed MCP server 'fs_srv'")
        );
        assert!(!app.mcp_servers.iter().any(|s| s.server_id == "fs_srv"));

        // 3. Save a Compose inference server, verify sync, then remove it.
        let compose_inf = InferenceConfig {
            inference_id: "compose_llm".into(),
            endpoint_url: "http://192.0.2.20:8080".into(),
            mode: InferenceMode::Router,
            lifecycle: InferenceLifecycle::Compose {
                file: PathBuf::from("compose.yml"),
                service: Some("llm".into()),
            },
            unload_after_stage: false,
            startup_timeout_secs: 60,
        };
        controller
            .handle(&AppAction::SaveInference(compose_inf.clone()), &mut app)
            .await
            .expect("SaveInference should succeed");
        assert_eq!(
            app.status_message.as_deref(),
            Some("Saved inference 'compose_llm'")
        );
        assert!(
            app.inference
                .iter()
                .any(|i| i.inference_id == "compose_llm")
        );
        assert_eq!(
            app.catalog_sources
                .get(&(CatalogKind::Inference, "compose_llm".into())),
            Some(&CatalogSource::Project)
        );
        controller
            .handle(&AppAction::RemoveInference("compose_llm".into()), &mut app)
            .await
            .expect("RemoveInference should succeed");
        assert_eq!(
            app.status_message.as_deref(),
            Some("Removed inference 'compose_llm'")
        );
        assert!(
            !app.inference
                .iter()
                .any(|i| i.inference_id == "compose_llm")
        );

        // 4. Save an agent, verify stamp refresh flag and event loop idle poll ticks preserve
        //    "Saved agent '...'" without spurious reload.
        let new_agent = AgentConfig {
            agent_id: "helper_1".into(),
            display_name: "Helper 1".into(),
            backend: AgentBackend::LocalModel {
                inference_id: "inf".into(),
                model: "m2".into(),
                temperature: 0.2,
                max_context_tokens: 8192,
            },
        };
        let save_agent_action = AppAction::SaveAgent(new_agent.clone());
        assert!(action_refreshes_disk_stamp(&save_agent_action));
        let stamp_before = disk_stamp(&controller.store, &app.config.plan_path);
        let handled = controller
            .handle_action(&save_agent_action, &mut app)
            .await
            .expect("SaveAgent should succeed");
        assert!(handled);
        assert_eq!(
            app.status_message.as_deref(),
            Some("Saved agent 'helper_1'")
        );
        let stamp_after = disk_stamp(&controller.store, &app.config.plan_path);
        assert_ne!(stamp_before, stamp_after);

        // Confirm execution_mode = Loop survived all catalog mutations.
        assert_eq!(app.config.execution_mode, ExecutionMode::Loop);
        assert_eq!(
            store.load_project().expect("reload project").execution_mode,
            ExecutionMode::Loop
        );

        // Run event loop with fast poll interval and verify "Saved agent 'helper_1'" is preserved
        // across idle poll ticks (no spurious reload).
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("terminal");
        let shutdown_signal = async {
            tokio::time::sleep(Duration::from_millis(60)).await;
        };
        tokio::pin!(shutdown_signal);
        let mut event_stream = futures_util::stream::pending::<std::io::Result<Event>>();

        run_event_loop_with_poll_interval(
            &mut terminal,
            &mut app,
            &mut controller,
            &mut event_stream,
            &mut shutdown_signal,
            |_| Ok(()),
            Duration::from_millis(10),
        )
        .await
        .expect("event loop should exit cleanly");

        assert_eq!(
            app.status_message.as_deref(),
            Some("Saved agent 'helper_1'")
        );

        // Clean up by removing the agent via RemoveAgent.
        controller
            .handle(&AppAction::RemoveAgent("helper_1".into()), &mut app)
            .await
            .expect("RemoveAgent should succeed");
        assert_eq!(
            app.status_message.as_deref(),
            Some("Removed agent 'helper_1'")
        );
        assert!(!app.agents.iter().any(|a| a.agent_id == "helper_1"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn catalog_actions_block_while_running_and_roll_back_on_save_failure() {
        use std::os::unix::fs::PermissionsExt;

        use orrery_core::config::{McpServerConfig, McpTransportConfig};

        let (_tmp, store, _seed) = setup_project_dir(ValidationMode::Auto);
        let mut app =
            load_initial_app(&store, store.project_root()).expect("load_initial_app should work");
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        let disk_agents = app.agents.clone();
        let disk_roles = app.roles.clone();
        let disk_mcp = app.mcp_servers.clone();
        let disk_inference = app.inference.clone();

        // (a) Simulate an active running task.
        controller.task = Some(tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(60)).await;
            Ok(RunOutcome::Interrupted)
        }));

        let optimistic_agent = AgentConfig {
            agent_id: "optimistic_agent".into(),
            display_name: "Optimistic".into(),
            backend: AgentBackend::LocalModel {
                inference_id: "inf".into(),
                model: "m".into(),
                temperature: 0.1,
                max_context_tokens: 4096,
            },
        };
        let optimistic_role = RoleConfig {
            role_id: "optimistic_role".into(),
            display_name: "Optimistic Role".into(),
            kind: RoleKind::Implementer,
            rules_file: "optimistic_role.md".into(),
            allowed_mcp_tools: vec![],
            skills: vec![],
        };
        let optimistic_mcp = McpServerConfig {
            server_id: "optimistic_mcp".into(),
            transport: McpTransportConfig::Stdio {
                command: "mcp-test".into(),
                args: vec![],
            },
            write_tools: vec![],
        };
        let optimistic_inf = InferenceConfig {
            inference_id: "optimistic_inf".into(),
            endpoint_url: "http://192.0.2.30:8080".into(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::External,
            unload_after_stage: true,
            startup_timeout_secs: 30,
        };

        for action in [
            AppAction::SaveAgent(optimistic_agent.clone()),
            AppAction::SaveRole {
                role: optimistic_role.clone(),
                rules_markdown: "# optimistic\n".into(),
            },
            AppAction::SaveMcpServer(optimistic_mcp.clone()),
            AppAction::SaveInference(optimistic_inf.clone()),
        ] {
            app.agents.push(optimistic_agent.clone());
            app.roles.push(optimistic_role.clone());
            app.mcp_servers.push(optimistic_mcp.clone());
            app.inference.push(optimistic_inf.clone());

            let handled = controller
                .handle_action(&action, &mut app)
                .await
                .expect("blocked action should return Ok(false)");
            assert!(!handled, "blocked action must return Ok(false)");
            assert_eq!(
                app.status_message.as_deref(),
                Some(EDIT_BLOCKED_WHILE_RUNNING)
            );
            assert_eq!(app.agents, disk_agents);
            assert_eq!(app.roles, disk_roles);
            assert_eq!(app.mcp_servers, disk_mcp);
            assert_eq!(app.inference, disk_inference);
        }

        // Stop the simulated running task so controller is idle.
        if let Some(handle) = controller.task.take() {
            handle.abort();
            let _ = handle.await;
        }

        // (b) When idle, make .orrery/agents read-only so SaveAgent fails and rolls back.
        let agents_dir = store.orrery_dir().join("agents");
        let orig_perms = std::fs::metadata(&agents_dir)
            .expect("agents dir metadata")
            .permissions();
        std::fs::set_permissions(&agents_dir, std::fs::Permissions::from_mode(0o555))
            .expect("chmod 0o555 agents dir");

        app.agents.push(optimistic_agent.clone());
        let save_res = controller
            .handle(&AppAction::SaveAgent(optimistic_agent), &mut app)
            .await;
        // Restore permissions before asserting so TempDir cleanup always succeeds.
        let _ = std::fs::set_permissions(&agents_dir, orig_perms);

        assert!(
            save_res.is_err(),
            "SaveAgent into read-only directory should fail"
        );
        assert_eq!(app.agents, disk_agents);

        // (c) SaveInference with a missing compose file fails and rolls back app.inference.
        let missing_compose = InferenceConfig {
            inference_id: "missing_compose".into(),
            endpoint_url: "http://192.0.2.31:8080".into(),
            mode: InferenceMode::Single,
            lifecycle: InferenceLifecycle::Compose {
                file: PathBuf::from("does-not-exist.yml"),
                service: None,
            },
            unload_after_stage: true,
            startup_timeout_secs: 30,
        };
        app.inference.push(missing_compose.clone());
        let inf_res = controller
            .handle(&AppAction::SaveInference(missing_compose), &mut app)
            .await;
        assert!(
            inf_res.is_err(),
            "SaveInference with missing compose file should fail"
        );
        assert_eq!(app.inference, disk_inference);
    }

    fn send_key(app: &mut App, code: KeyCode) -> Vec<AppAction> {
        app.handle_key_event(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn type_text(app: &mut App, text: &str) {
        for ch in text.chars() {
            let actions = send_key(app, KeyCode::Char(ch));
            assert!(
                actions.is_empty(),
                "typing '{ch}' should not emit an action"
            );
        }
    }

    #[tokio::test]
    async fn catalog_save_reconciles_sorted_selection_across_key_to_bridge_flow() {
        let (_tmp, store, _seed) = setup_project_dir(ValidationMode::Auto);
        let mut app =
            load_initial_app(&store, store.project_root()).expect("load_initial_app should work");
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        let role_ids: Vec<&str> = app.roles.iter().map(|r| r.role_id.as_str()).collect();
        assert_eq!(role_ids, vec!["coder", "orchestrator", "validator"]);

        // Open Settings -> CatalogList(Roles) -> Add Role "alpha" (sorts before "coder").
        app.modal = Modal::Settings;
        assert!(send_key(&mut app, KeyCode::Char('r')).is_empty());
        assert!(send_key(&mut app, KeyCode::Char('a')).is_empty());

        // Role form fields: RoleId (0), RoleDisplayName (1), RoleKind (2),
        // RoleAllowedMcpTools (3), RoleSkills (4), RoleRulesMarkdown (5).
        type_text(&mut app, "alpha");
        send_key(&mut app, KeyCode::Tab);
        type_text(&mut app, "Alpha Role");
        send_key(&mut app, KeyCode::Tab); // RoleKind (default Implementer)
        send_key(&mut app, KeyCode::Tab); // RoleAllowedMcpTools
        send_key(&mut app, KeyCode::Tab); // RoleSkills
        send_key(&mut app, KeyCode::Tab); // RoleRulesMarkdown
        type_text(&mut app, "# Alpha rules");

        let actions = send_key(&mut app, KeyCode::Enter);
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0], AppAction::SaveRole { .. }));

        let handled = controller
            .handle_action(&actions[0], &mut app)
            .await
            .expect("SaveRole should succeed");
        assert!(handled);

        match &app.modal {
            Modal::CatalogList(list) => {
                assert_eq!(list.tab, CatalogTab::Roles);
                assert_eq!(app.roles[list.selected].role_id, "alpha");
            }
            other => panic!("expected Modal::CatalogList(Roles), got {other:?}"),
        }

        // Pressing 'd' must target the newly saved "alpha" role, not a shifted index.
        let remove_actions = send_key(&mut app, KeyCode::Char('d'));
        assert_eq!(remove_actions, vec![AppAction::RemoveRole("alpha".into())]);
        let removed = controller
            .handle_action(&remove_actions[0], &mut app)
            .await
            .expect("RemoveRole should succeed");
        assert!(removed);

        // Switch to Agents tab ('2') -> Add Agent "aaa-worker" (sorts before existing agents).
        assert!(send_key(&mut app, KeyCode::Char('2')).is_empty());
        assert!(send_key(&mut app, KeyCode::Char('a')).is_empty());

        // Agent form fields (LocalModel): AgentId (0), AgentDisplayName (1),
        // AgentBackendKind (2), AgentInferenceId (3), AgentModel (4),
        // AgentTemperature (5, default 0.1), AgentMaxContextTokens (6, default 32768).
        type_text(&mut app, "aaa-worker");
        send_key(&mut app, KeyCode::Tab);
        type_text(&mut app, "AAA Worker");
        send_key(&mut app, KeyCode::Tab); // AgentBackendKind (default LocalModel)
        send_key(&mut app, KeyCode::Tab); // AgentInferenceId
        type_text(&mut app, "inf");
        send_key(&mut app, KeyCode::Tab); // AgentModel
        type_text(&mut app, "local-model");

        let actions = send_key(&mut app, KeyCode::Enter);
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0], AppAction::SaveAgent(_)));

        let handled = controller
            .handle_action(&actions[0], &mut app)
            .await
            .expect("SaveAgent should succeed");
        assert!(handled);

        match &app.modal {
            Modal::CatalogList(list) => {
                assert_eq!(list.tab, CatalogTab::Agents);
                assert_eq!(app.agents[list.selected].agent_id, "aaa-worker");
            }
            other => panic!("expected Modal::CatalogList(Agents), got {other:?}"),
        }
    }

    #[tokio::test]
    async fn catalog_save_bridge_failure_reopens_form_preserving_inputs() {
        use crate::app::{CatalogFormKind, InferenceLifecycleKind};

        let (_tmp, store, _seed) = setup_project_dir(ValidationMode::Auto);
        let mut app =
            load_initial_app(&store, store.project_root()).expect("load_initial_app should work");
        let driver = Arc::new(MockAgentDriver::new());
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver) as _))),
        );

        // Case 1: missing compose file on SaveInference.
        app.modal = Modal::Settings;
        assert!(send_key(&mut app, KeyCode::Char('i')).is_empty());
        assert!(send_key(&mut app, KeyCode::Char('a')).is_empty());

        // Inference form fields: InferenceId (0), InferenceEndpointUrl (1),
        // InferenceMode (2), InferenceLifecycleKind (3: External -> Container -> Compose),
        // InferenceComposeFile (4), InferenceComposeService (5).
        type_text(&mut app, "bad-compose");
        send_key(&mut app, KeyCode::Tab);
        type_text(&mut app, "http://192.0.2.30:8080");
        send_key(&mut app, KeyCode::Tab); // InferenceMode (default Single)
        send_key(&mut app, KeyCode::Tab); // InferenceLifecycleKind
        send_key(&mut app, KeyCode::Right); // Container
        send_key(&mut app, KeyCode::Right); // Compose
        send_key(&mut app, KeyCode::Tab); // InferenceComposeFile
        type_text(&mut app, "missing-compose.yml");
        send_key(&mut app, KeyCode::Tab); // InferenceComposeService
        type_text(&mut app, "llm");

        let actions = send_key(&mut app, KeyCode::Enter);
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0], AppAction::SaveInference(_)));

        let res = controller.handle_action(&actions[0], &mut app).await;
        assert!(res.is_err(), "missing compose file must fail in bridge");
        assert!(
            !app.inference
                .iter()
                .any(|i| i.inference_id == "bad-compose"),
            "failed SaveInference must not persist bad-compose in app.inference"
        );
        match &app.modal {
            Modal::CatalogForm(form) => {
                assert!(form.error.is_some(), "reopened form must carry error");
                match &form.kind {
                    CatalogFormKind::Inference {
                        inference_id,
                        endpoint_url,
                        lifecycle_kind,
                        compose_file,
                        compose_service,
                        ..
                    } => {
                        assert_eq!(inference_id, "bad-compose");
                        assert_eq!(endpoint_url, "http://192.0.2.30:8080");
                        assert_eq!(*lifecycle_kind, InferenceLifecycleKind::Compose);
                        assert_eq!(compose_file, "missing-compose.yml");
                        assert_eq!(compose_service, "llm");
                    }
                    other => panic!("expected CatalogFormKind::Inference, got {other:?}"),
                }
            }
            other => panic!("expected Modal::CatalogForm, got {other:?}"),
        }

        // Case 2: `..`-traversing compose path "../outside.yml".
        assert!(send_key(&mut app, KeyCode::Esc).is_empty());
        assert!(send_key(&mut app, KeyCode::Char('a')).is_empty());

        type_text(&mut app, "escape-compose");
        send_key(&mut app, KeyCode::Tab);
        type_text(&mut app, "http://192.0.2.31:8080");
        send_key(&mut app, KeyCode::Tab); // InferenceMode
        send_key(&mut app, KeyCode::Tab); // InferenceLifecycleKind
        send_key(&mut app, KeyCode::Right); // Container
        send_key(&mut app, KeyCode::Right); // Compose
        send_key(&mut app, KeyCode::Tab); // InferenceComposeFile
        type_text(&mut app, "../outside.yml");
        send_key(&mut app, KeyCode::Tab); // InferenceComposeService
        type_text(&mut app, "llm");

        let actions = send_key(&mut app, KeyCode::Enter);
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0], AppAction::SaveInference(_)));

        let res = controller.handle_action(&actions[0], &mut app).await;
        assert!(res.is_err(), "parent-traversing compose file must fail");
        assert!(
            !app.inference
                .iter()
                .any(|i| i.inference_id == "escape-compose"),
            "failed SaveInference must not persist escape-compose"
        );
        match &app.modal {
            Modal::CatalogForm(form) => {
                assert!(form.error.is_some(), "reopened form must carry error");
                match &form.kind {
                    CatalogFormKind::Inference {
                        inference_id,
                        endpoint_url,
                        lifecycle_kind,
                        compose_file,
                        compose_service,
                        ..
                    } => {
                        assert_eq!(inference_id, "escape-compose");
                        assert_eq!(endpoint_url, "http://192.0.2.31:8080");
                        assert_eq!(*lifecycle_kind, InferenceLifecycleKind::Compose);
                        assert_eq!(compose_file, "../outside.yml");
                        assert_eq!(compose_service, "llm");
                    }
                    other => panic!("expected CatalogFormKind::Inference, got {other:?}"),
                }
            }
            other => panic!("expected Modal::CatalogForm, got {other:?}"),
        }

        // Case 3: deterministic disk write failure on SaveRole by pre-creating
        // a directory at `.orrery/roles/fail-role.toml` so atomic rename fails.
        let blocking_dir = store.orrery_dir().join("roles").join("fail-role.toml");
        std::fs::create_dir_all(&blocking_dir).expect("create blocking directory");

        assert!(send_key(&mut app, KeyCode::Esc).is_empty());
        assert!(send_key(&mut app, KeyCode::Char('1')).is_empty()); // Roles tab
        assert!(send_key(&mut app, KeyCode::Char('a')).is_empty());

        type_text(&mut app, "fail-role");
        send_key(&mut app, KeyCode::Tab);
        type_text(&mut app, "Fail Role");
        send_key(&mut app, KeyCode::Tab); // RoleKind
        send_key(&mut app, KeyCode::Tab); // RoleAllowedMcpTools
        send_key(&mut app, KeyCode::Tab); // RoleSkills
        send_key(&mut app, KeyCode::Tab); // RoleRulesMarkdown
        type_text(&mut app, "# Keep me");

        let actions = send_key(&mut app, KeyCode::Enter);
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0], AppAction::SaveRole { .. }));

        let res = controller.handle_action(&actions[0], &mut app).await;
        assert!(res.is_err(), "SaveRole onto blocking directory must fail");
        assert!(
            !app.roles.iter().any(|r| r.role_id == "fail-role"),
            "failed SaveRole must not persist fail-role in app.roles"
        );
        match &app.modal {
            Modal::CatalogForm(form) => {
                assert!(form.error.is_some(), "reopened form must carry error");
                match &form.kind {
                    CatalogFormKind::Role {
                        role_id,
                        display_name,
                        rules_markdown,
                        ..
                    } => {
                        assert_eq!(role_id, "fail-role");
                        assert_eq!(display_name, "Fail Role");
                        assert_eq!(rules_markdown, "# Keep me");
                    }
                    other => panic!("expected CatalogFormKind::Role, got {other:?}"),
                }
            }
            other => panic!("expected Modal::CatalogForm, got {other:?}"),
        }
    }

    struct RecordingCommandRunner {
        calls: std::sync::Mutex<Vec<(String, Vec<String>)>>,
    }

    impl RecordingCommandRunner {
        fn new() -> Self {
            Self {
                calls: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Vec<(String, Vec<String>)> {
            self.calls.lock().expect("lock calls").clone()
        }
    }

    impl CommandRunner for RecordingCommandRunner {
        fn run(
            &self,
            program: &str,
            args: &[String],
            _cwd: &Path,
        ) -> Result<orrery_core::lifecycle::CommandOutput> {
            self.calls
                .lock()
                .expect("lock calls")
                .push((program.to_string(), args.to_vec()));
            let stdout = if program == "neb" && args.iter().any(|a| a == "bug") {
                r#"{"id":"BUG-0001"}"#.to_string()
            } else {
                String::new()
            };
            Ok(orrery_core::lifecycle::CommandOutput {
                status_code: 0,
                stdout,
                stderr: String::new(),
            })
        }
    }

    fn valid_phased_plan_markdown() -> &'static str {
        concat!(
            "# Plan\n\n",
            "**Phase goal (Phase AK):** Verify TUI lifecycle bridge.\n",
            "**Base gate:** cargo test\n\n",
            "### Up Next\n\n",
            "| # | Step | Title |\n",
            "| :--- | :--- | :--- |\n",
            "| 1 | **STEP 1** | Implement feature |\n\n",
            "### STEP 1: Implement feature\n\n",
            "```text\n",
            "[STEP_ID]\n",
            "STEP 1: Implement feature.\n\n",
            "[SCOPE_LOCK]\n",
            "ALLOWED_FILES:\n",
            "  - src/lib.rs\n\n",
            "[PRE_GATE]\n",
            "true\n\n",
            "[MUTATION_SPEC]\n",
            "Goal: Build feature.\n",
            "Contract & Behavior:\n",
            "  1. Works.\n",
            "Must still work:\n",
            "  - Existing tests.\n",
            "Drops: none\n",
            "Tests:\n",
            "  - unit_test\n\n",
            "[POST_GATE]\n",
            "cargo test\n\n",
            "[HALT_INVARIANT]\n",
            "Halt after POST_GATE.\n",
            "```\n"
        )
    }

    async fn wait_for_lifecycle_task(controller: &mut EngineController, app: &mut App) {
        let input = tokio::time::timeout(Duration::from_secs(5), controller.next_event())
            .await
            .expect("lifecycle task should complete within timeout");
        assert_eq!(input, BridgeInput::Tick);
        assert!(
            controller.poll_finished(app).await,
            "poll_finished must return true when lifecycle task completes"
        );
        assert!(
            !controller.has_running_task(),
            "has_running_task must be false after lifecycle task is reaped"
        );
    }

    #[tokio::test]
    async fn bridge_lifecycle_actions_respect_edit_lock_and_persist() {
        use orrery_core::lifecycle::{
            BLIND_SEAL_MARKER, FindingDecision, FindingDisposition, LifecycleStage,
        };

        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let project_root = store.project_root().to_path_buf();
        let src_dir = project_root.join("src");
        std::fs::create_dir_all(&src_dir).expect("create src dir");
        std::fs::write(src_dir.join("lib.rs"), "pub fn ok() {}\n").expect("write lib.rs");
        let plan_path = project_root.join(&app.config.plan_path);
        std::fs::write(&plan_path, valid_phased_plan_markdown()).expect("write phased plan");

        let runner = Arc::new(RecordingCommandRunner::new());
        let driver = Arc::new(MockAgentDriver::new());
        let driver_for_cb: Arc<dyn AgentDriver> = driver;
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_cb)))),
        )
        .with_command_runner(runner.clone());

        // 1. While a task is running, all 7 lifecycle actions are blocked with EDIT_BLOCKED_WHILE_RUNNING.
        controller.task = Some(tokio::spawn(async {
            tokio::time::sleep(Duration::from_secs(60)).await;
            Ok(RunOutcome::NoPendingSteps)
        }));
        let blocked_actions = [
            AppAction::LifecycleLint,
            AppAction::Gate1Approve,
            AppAction::Gate1Reject("blocked".into()),
            AppAction::ReviewBlind,
            AppAction::ReviewContract,
            AppAction::Gate2ApplyTriage(vec![FindingDecision {
                card_id: "card-1".into(),
                disposition: FindingDisposition::Backlog,
            }]),
            AppAction::ResumePhaseIssue,
        ];
        for action in &blocked_actions {
            let carried_out = controller
                .handle_action(action, &mut app)
                .await
                .expect("blocked action returns Ok(false)");
            assert!(
                !carried_out,
                "action {action:?} must be blocked while running"
            );
            assert_eq!(
                app.status_message.as_deref(),
                Some(EDIT_BLOCKED_WHILE_RUNNING),
                "action {action:?} must set EDIT_BLOCKED_WHILE_RUNNING"
            );
        }
        assert!(
            !store.orrery_dir().join(LIFECYCLE_STATE_FILE).exists(),
            "blocked actions must not persist lifecycle_state.toml"
        );
        assert!(
            runner.calls().is_empty(),
            "blocked actions must not invoke command_runner"
        );
        if let Some(handle) = controller.task.take() {
            handle.abort();
        }

        // 2. When idle, execute LifecycleLint -> Gate1Reject -> LifecycleLint -> Gate1Approve.
        assert!(
            controller
                .handle_action(&AppAction::LifecycleLint, &mut app)
                .await
                .expect("LifecycleLint")
        );
        wait_for_lifecycle_task(&mut controller, &mut app).await;
        assert_eq!(app.lifecycle.stage, LifecycleStage::Gate1AwaitingApproval);
        assert_eq!(app.lifecycle.phase_id, "AK");
        assert_eq!(
            load_lifecycle_state(&store.orrery_dir()).expect("load"),
            app.lifecycle
        );

        assert!(
            controller
                .handle_action(
                    &AppAction::Gate1Reject("needs clearer drops".into()),
                    &mut app
                )
                .await
                .expect("Gate1Reject")
        );
        assert_eq!(app.lifecycle.stage, LifecycleStage::PlanDrafted);
        assert_eq!(
            app.lifecycle.gate1_rejection.as_deref(),
            Some("needs clearer drops")
        );
        assert_eq!(
            load_lifecycle_state(&store.orrery_dir()).expect("load"),
            app.lifecycle
        );

        assert!(
            controller
                .handle_action(&AppAction::LifecycleLint, &mut app)
                .await
                .expect("LifecycleLint again")
        );
        wait_for_lifecycle_task(&mut controller, &mut app).await;
        assert!(
            controller
                .handle_action(&AppAction::Gate1Approve, &mut app)
                .await
                .expect("Gate1Approve")
        );
        assert!(app.lifecycle.gate1_approved);
        assert_eq!(
            load_lifecycle_state(&store.orrery_dir()).expect("load"),
            app.lifecycle
        );

        // 3. ReviewBlind -> ReviewContract -> Gate2ApplyTriage.
        let review_path = default_review_path(&project_root, &app.lifecycle.phase_id);
        if let Some(parent) = review_path.parent() {
            std::fs::create_dir_all(parent).expect("create review dir");
        }
        let review_md = format!(
            "# Blind Review\n\nLooks solid.\n\n{BLIND_SEAL_MARKER}\n\n## Finding Triage Cards\n\n### Card 1 — Missing timeout check\n- **Class:** bug\n- **Location:** src/lib.rs:1\n- **Recommended disposition:** [backlog]\n"
        );
        std::fs::write(&review_path, review_md).expect("write review file");

        assert!(
            controller
                .handle_action(&AppAction::ReviewBlind, &mut app)
                .await
                .expect("ReviewBlind")
        );
        wait_for_lifecycle_task(&mut controller, &mut app).await;
        assert_eq!(app.lifecycle.stage, LifecycleStage::ReviewBlindSealed);
        assert!(app.lifecycle.blind_seal.is_some());
        assert_eq!(
            load_lifecycle_state(&store.orrery_dir()).expect("load"),
            app.lifecycle
        );

        assert!(
            controller
                .handle_action(&AppAction::ReviewContract, &mut app)
                .await
                .expect("ReviewContract")
        );
        wait_for_lifecycle_task(&mut controller, &mut app).await;
        assert_eq!(app.lifecycle.stage, LifecycleStage::Gate2AwaitingTriage);
        assert_eq!(app.lifecycle.triage_findings.len(), 1);
        assert_eq!(app.lifecycle.triage_findings[0].card_id, "card-1");
        assert_eq!(
            load_lifecycle_state(&store.orrery_dir()).expect("load"),
            app.lifecycle
        );

        assert!(
            controller
                .handle_action(
                    &AppAction::Gate2ApplyTriage(vec![FindingDecision {
                        card_id: "card-1".into(),
                        disposition: FindingDisposition::Backlog,
                    }]),
                    &mut app,
                )
                .await
                .expect("Gate2ApplyTriage")
        );
        wait_for_lifecycle_task(&mut controller, &mut app).await;
        assert_eq!(app.lifecycle.stage, LifecycleStage::Complete);
        assert_eq!(
            app.lifecycle.triage_findings[0].decision,
            Some(FindingDisposition::Backlog)
        );
        assert_eq!(
            load_lifecycle_state(&store.orrery_dir()).expect("load"),
            app.lifecycle
        );
        assert!(
            runner.calls().iter().any(|(prog, _)| prog == "neb"),
            "Gate2ApplyTriage must invoke neb via mock CommandRunner"
        );

        // 4. ResumePhaseIssue from NeedsPhaseIssue -> Staged.
        let (_, issue_state) = record_phase_issue_route(
            &store.orrery_dir(),
            &RunOutcome::Deferred {
                step_number: 1,
                reason: "blocked on scope".into(),
            },
        )
        .expect("record phase issue");
        app.lifecycle = issue_state;
        assert_eq!(app.lifecycle.stage, LifecycleStage::NeedsPhaseIssue);

        assert!(
            controller
                .handle_action(&AppAction::ResumePhaseIssue, &mut app)
                .await
                .expect("ResumePhaseIssue")
        );
        assert_eq!(app.lifecycle.stage, LifecycleStage::Staged);
        assert_eq!(app.lifecycle.last_issue_reason, None);
        assert_eq!(
            load_lifecycle_state(&store.orrery_dir()).expect("load"),
            app.lifecycle
        );
    }

    #[tokio::test]
    async fn bridge_review_blind_rejects_symlink_escape_outside_project_root() {
        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let project_root = store.project_root().to_path_buf();
        app.lifecycle.phase_id = "AK".to_string();

        let external_tmp = TempDir::new().expect("create external tempdir");
        let external_file = external_tmp.path().join("outside-review.md");
        std::fs::write(&external_file, "# External\n").expect("write external file");

        let reviews_dir = project_root.join(".phased/reviews");
        std::fs::create_dir_all(&reviews_dir).expect("create reviews dir");
        let symlink_path = reviews_dir.join("phase-AK.md");
        std::os::unix::fs::symlink(&external_file, &symlink_path).expect("create escape symlink");

        let runner = Arc::new(RecordingCommandRunner::new());
        let driver = Arc::new(MockAgentDriver::new());
        let driver_for_cb: Arc<dyn AgentDriver> = driver;
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_cb)))),
        )
        .with_command_runner(runner.clone());

        let err = controller
            .handle_action(&AppAction::ReviewBlind, &mut app)
            .await
            .expect_err("ReviewBlind must reject symlink escaping project_root");
        assert!(
            matches!(err, Error::PathTraversal { .. }),
            "expected Error::PathTraversal, got {err:?}"
        );
        assert!(
            runner.calls().is_empty(),
            "ReviewBlind symlink escape must not invoke command_runner"
        );
        assert!(
            !controller.has_running_task(),
            "ReviewBlind symlink escape must not spawn a background task"
        );
        assert!(
            !store.orrery_dir().join(LIFECYCLE_STATE_FILE).exists(),
            "ReviewBlind symlink escape must not mutate lifecycle_state.toml"
        );
    }

    struct BlockingCommandRunner {
        entered: tokio::sync::Notify,
        gate: (std::sync::Mutex<bool>, std::sync::Condvar),
    }

    impl BlockingCommandRunner {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                entered: tokio::sync::Notify::new(),
                gate: (std::sync::Mutex::new(false), std::sync::Condvar::new()),
            })
        }

        fn release(&self) {
            let (lock, cvar) = &self.gate;
            let mut released = lock.lock().expect("lock gate");
            *released = true;
            cvar.notify_all();
        }
    }

    impl CommandRunner for BlockingCommandRunner {
        fn run(
            &self,
            _program: &str,
            _args: &[String],
            _cwd: &Path,
        ) -> Result<orrery_core::lifecycle::CommandOutput> {
            self.entered.notify_one();
            let (lock, cvar) = &self.gate;
            let mut released = lock.lock().expect("lock gate");
            while !*released {
                released = cvar.wait(released).expect("wait gate");
            }
            Ok(orrery_core::lifecycle::CommandOutput {
                status_code: 0,
                stdout: String::new(),
                stderr: String::new(),
            })
        }
    }

    #[tokio::test]
    async fn bridge_lifecycle_subprocess_runs_nonblocking_and_wakes_event_loop() {
        use orrery_core::lifecycle::LifecycleStage;

        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let project_root = store.project_root().to_path_buf();
        let src_dir = project_root.join("src");
        std::fs::create_dir_all(&src_dir).expect("create src dir");
        std::fs::write(src_dir.join("lib.rs"), "pub fn ok() {}\n").expect("write lib.rs");
        // Create .rocket/ so prepare_gate1 invokes rktb via CommandRunner.
        std::fs::create_dir_all(project_root.join(".rocket")).expect("create .rocket dir");
        let plan_path = project_root.join(&app.config.plan_path);
        std::fs::write(&plan_path, valid_phased_plan_markdown()).expect("write phased plan");

        let runner = BlockingCommandRunner::new();
        let driver = Arc::new(MockAgentDriver::new());
        let driver_for_cb: Arc<dyn AgentDriver> = driver;
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_cb)))),
        )
        .with_command_runner(runner.clone());

        // 1. handle_action(LifecycleLint) returns immediately while command_runner blocks.
        let started = tokio::time::timeout(
            Duration::from_millis(500),
            controller.handle_action(&AppAction::LifecycleLint, &mut app),
        )
        .await
        .expect("handle_action must return immediately without blocking on subprocess")
        .expect("LifecycleLint dispatch succeeds");
        assert!(started);
        assert!(controller.has_running_task());

        tokio::time::timeout(Duration::from_secs(2), runner.entered.notified())
            .await
            .expect("blocking runner should be invoked in background");

        // 2. Concurrent Gate1Approve is blocked with EDIT_BLOCKED_WHILE_RUNNING.
        let approve_carried_out = controller
            .handle_action(&AppAction::Gate1Approve, &mut app)
            .await
            .expect("blocked Gate1Approve returns Ok(false)");
        assert!(!approve_carried_out);
        assert_eq!(
            app.status_message.as_deref(),
            Some(EDIT_BLOCKED_WHILE_RUNNING)
        );

        // 3. Interrupt reports lifecycle-in-progress status instead of "no run in progress".
        let interrupt_carried_out = controller
            .handle_action(&AppAction::Interrupt, &mut app)
            .await
            .expect("Interrupt returns Ok(false)");
        assert!(!interrupt_carried_out);
        assert_eq!(
            app.status_message.as_deref(),
            Some("Lifecycle command in progress; wait for completion or quit")
        );

        // 4. Event loop wait stays responsive to terminal input while lifecycle task is blocked.
        let key_evt = Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));
        let mut event_stream = futures_util::stream::iter(vec![Ok(key_evt)]);
        let mut tick_interval = tokio::time::interval(Duration::from_secs(60));
        let mut shutdown_sig = std::pin::pin!(std::future::pending::<()>());
        let waited = tokio::time::timeout(
            Duration::from_millis(500),
            wait_for_next_event(
                &mut event_stream,
                &mut controller,
                &mut tick_interval,
                &mut shutdown_sig,
            ),
        )
        .await
        .expect("wait_for_next_event must remain responsive while lifecycle task runs")
        .expect("wait_for_next_event Ok");
        assert!(matches!(waited, LoopWait::Input(BridgeInput::Key(_))));

        // 5. Release barrier -> next_event wakes immediately and poll_finished updates state.
        runner.release();
        let woke = tokio::time::timeout(Duration::from_secs(2), controller.next_event())
            .await
            .expect("next_event must wake upon lifecycle task completion");
        assert_eq!(woke, BridgeInput::Tick);
        assert!(
            controller.poll_finished(&mut app).await,
            "poll_finished must return true on lifecycle completion"
        );
        assert!(!controller.has_running_task());
        assert_eq!(app.lifecycle.stage, LifecycleStage::Gate1AwaitingApproval);

        // 6. Verify shutdown exits within bounded timeout even if a lifecycle task is stuck.
        let stuck_runner = BlockingCommandRunner::new();
        controller.command_runner = stuck_runner.clone();
        assert!(
            controller
                .handle_action(&AppAction::LifecycleLint, &mut app)
                .await
                .expect("dispatch stuck LifecycleLint")
        );
        tokio::time::timeout(Duration::from_secs(2), stuck_runner.entered.notified())
            .await
            .expect("stuck runner entered");

        tokio::time::timeout(Duration::from_secs(8), controller.shutdown(&mut app))
            .await
            .expect("shutdown must exit within bounded timeout for stuck lifecycle task");
        assert!(!controller.has_running_task());

        // Release detached blocking thread so test runtime exits cleanly.
        stuck_runner.release();
    }

    #[tokio::test]
    async fn bridge_poll_finished_routes_deferred_to_needs_phase_issue() {
        use orrery_core::lifecycle::LifecycleStage;

        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        let driver = Arc::new(MockAgentDriver::new());
        let driver_for_cb: Arc<dyn AgentDriver> = driver;
        let mut controller = EngineController::new(
            store.clone(),
            Box::new(move || Ok(make_mock_backends(Arc::clone(&driver_for_cb)))),
        );

        // Simulate EngineEvent::RunFinished already arriving on engine_tx so
        // drain_pending_events transitions app.status to Idle before apply_task_result runs.
        let outcome = RunOutcome::DeferLimitReached {
            deferred: 2,
            limit: 2,
        };
        controller
            .engine_tx
            .try_send(EngineEvent::RunFinished(outcome.clone()))
            .expect("send RunFinished");
        controller.task = Some(tokio::spawn(async move { Ok(outcome) }));
        tokio::task::yield_now().await;
        while !controller
            .task
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let changed = controller.poll_finished(&mut app).await;
        assert!(changed, "poll_finished must report change");
        assert_eq!(app.lifecycle.stage, LifecycleStage::NeedsPhaseIssue);
        let reason = app
            .lifecycle
            .last_issue_reason
            .as_deref()
            .expect("last_issue_reason must be set");
        assert!(
            reason.contains("2 steps deferred (limit 2)"),
            "unexpected last_issue_reason: {reason}"
        );

        let persisted = load_lifecycle_state(&store.orrery_dir()).expect("load persisted");
        assert_eq!(persisted.stage, LifecycleStage::NeedsPhaseIssue);
        assert_eq!(persisted.last_issue_reason.as_deref(), Some(reason));
    }

    #[test]
    fn disk_stamp_and_reload_sync_lifecycle_state() {
        use orrery_core::lifecycle::{LifecycleStage, LifecycleState, save_lifecycle_state};

        let (_tmp, store, mut app) = setup_project_dir(ValidationMode::Auto);
        assert_eq!(app.lifecycle.stage, LifecycleStage::Idle);

        let stamp_before = disk_stamp(&store, &app.config.plan_path);

        let external = LifecycleState {
            phase_id: "AK".to_string(),
            stage: LifecycleStage::Gate1AwaitingApproval,
            gate1_approved: false,
            gate1_plan_sha256: None,
            gate1_rejection: None,
            drops: Vec::new(),
            blind_seal: None,
            triage_findings: Vec::new(),
            last_issue_reason: Some("external update".to_string()),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        };
        save_lifecycle_state(&store.orrery_dir(), &external).expect("save external lifecycle");

        let stamp_after = disk_stamp(&store, &app.config.plan_path);
        assert_ne!(
            stamp_before, stamp_after,
            "disk_stamp must change when .orrery/lifecycle_state.toml is updated"
        );

        let _ = reload_app_from_disk(&store, &mut app);
        assert_eq!(app.lifecycle, external);
    }
}
