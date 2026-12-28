use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use orrery_core::checkpoint::{
    CheckpointManager, EnginePhase, OperatorDecision, StepStatus, WorkflowCheckpoint,
};
use orrery_core::config::{
    AgentBackend, AgentConfig, CatalogKind, CatalogSource, ConfigScope, ConfigStore, ExecutionMode,
    HookConfig, HookEvent, HookFailure, InferenceConfig, InferenceLifecycle, InferenceMode,
    McpServerConfig, McpTransportConfig, ProjectConfig, ProjectProfile, RoleConfig, RoleKind,
    ValidationMode, WorkspaceMount, WriteToolSpec, resolve_compose_file,
};
use orrery_core::engine::{Backends, RunOptions, RunOutcome, build_engine};
use orrery_core::lifecycle::{
    CommandRunner, FindingDecision, FindingDisposition, LifecycleRoute, RoleTierPolicy,
    StdCommandRunner, apply_gate2_triage, approve_gate1, execute_review_blind,
    execute_review_contract, exit_code_for_outcome, lint_plan_contract, load_lifecycle_state,
    prepare_gate1, record_phase_issue_route, reject_gate1, resume_phase_issue, run_rktb_audit,
    stage_phase,
};
use orrery_core::mcp::McpConnector;
use orrery_core::phase::load_run_plan;
use orrery_core::plan::{ImplementationPlan, StepKind};
use orrery_core::security::{KeyringBackend, SecretRedactor, SecretStore, SecretValue};
use orrery_core::stream_log::{LogFollower, StreamEvent, StreamEventKind, tail_log};
use orrery_core::theme::ThemeSource;
use orrery_core::{Error, Result};
use tokio_util::sync::CancellationToken;

use crate::args::{
    AgentCmd, Command, ConfigCmd, GateCmd, HookCmd, InferenceCmd, LifecycleCmd, McpCmd, ProfileCmd,
    RoleCmd, SecretCmd, ThemeCmd, WorkflowCmd,
};

pub type ReadSecretFn = Box<dyn FnMut() -> Result<String>>;
pub type MakeBackendsFn = Box<dyn Fn(&Path, Option<&Path>) -> Result<Backends> + Send + Sync>;
pub type MakeMcpConnectorFn = Box<dyn Fn(&Path) -> Result<Arc<dyn McpConnector>> + Send + Sync>;

pub struct CliContext {
    pub out: Box<dyn Write>,
    pub err: Box<dyn Write>,
    pub secrets: Arc<dyn SecretStore>,
    pub read_secret: ReadSecretFn,
    pub make_backends: MakeBackendsFn,
    pub make_mcp_connector: MakeMcpConnectorFn,
    /// XDG config base for the global catalog (`<base>/orrery/`). `None` uses
    /// `dirs::config_dir()`; tests set an empty dir so the operator's real
    /// catalog never leaks in.
    pub config_home: Option<PathBuf>,
}

pub use orrery_core::render_error;

pub fn exit_code_for(err: &Error) -> u8 {
    match err {
        Error::Interrupted => 130,
        _ => 1,
    }
}

fn write_stdout_line(ctx: &mut CliContext, line: &str) -> Result<()> {
    writeln!(ctx.out, "{line}").map_err(|source| Error::Io {
        path: PathBuf::from("<stdout>"),
        source,
    })
}

fn format_validation_mode(mode: ValidationMode) -> &'static str {
    match mode {
        ValidationMode::Auto => "auto",
        ValidationMode::Agents => "agents",
        ValidationMode::GateAndOperator => "gate-and-operator",
    }
}

fn format_execution_mode(mode: ExecutionMode) -> &'static str {
    match mode {
        ExecutionMode::Run => "run",
        ExecutionMode::Loop => "loop",
    }
}

fn format_hook_event(event: HookEvent) -> &'static str {
    match event {
        HookEvent::StepStart => "start",
        HookEvent::StepPass => "pass",
        HookEvent::StepRetry => "retry",
        HookEvent::Halt => "halt",
        HookEvent::StepDefer => "defer",
    }
}

fn format_role_kind(kind: RoleKind) -> &'static str {
    match kind {
        RoleKind::Orchestrator => "orchestrator",
        RoleKind::Implementer => "implementer",
        RoleKind::Validator => "validator",
    }
}

fn format_inference_mode(mode: InferenceMode) -> &'static str {
    match mode {
        InferenceMode::Single => "single",
        InferenceMode::Router => "router",
    }
}

fn format_inference_lifecycle(lifecycle: &InferenceLifecycle) -> String {
    match lifecycle {
        InferenceLifecycle::External => "external".to_string(),
        InferenceLifecycle::Container { name } => format!("container={name}"),
        InferenceLifecycle::Compose { file, service } => match service {
            Some(svc) => format!("compose={}, service={svc}", file.display()),
            None => format!("compose={}", file.display()),
        },
    }
}

fn format_workspace_mount(mount: WorkspaceMount) -> &'static str {
    match mount {
        WorkspaceMount::None => "none",
        WorkspaceMount::ReadOnly => "ro",
        WorkspaceMount::ReadWrite => "rw",
    }
}

fn format_agent_backend(backend: &AgentBackend) -> String {
    match backend {
        AgentBackend::LocalModel {
            inference_id,
            model,
            ..
        } => format!("local-model (inference={inference_id}, model={model})"),
        AgentBackend::CloudApi {
            endpoint_url,
            model,
            ..
        } => format!("cloud-api (endpoint={endpoint_url}, model={model})"),
        AgentBackend::AgentCli {
            image,
            workspace_mount,
            cargo_cache_dir,
            ..
        } => match cargo_cache_dir {
            Some(dir) => format!(
                "agent-cli (image={image}, mount={}, cargo_cache_dir={})",
                format_workspace_mount(*workspace_mount),
                dir.display()
            ),
            None => format!(
                "agent-cli (image={image}, mount={})",
                format_workspace_mount(*workspace_mount)
            ),
        },
    }
}

fn format_mcp_transport(transport: &McpTransportConfig) -> String {
    match transport {
        McpTransportConfig::Stdio { command, .. } => format!("stdio ({command})"),
        McpTransportConfig::StreamableHttp { endpoint_url, .. } => {
            format!("http ({endpoint_url})")
        }
    }
}

fn format_string_list(items: &[String]) -> String {
    if items.is_empty() {
        "(none)".to_string()
    } else {
        items.join(", ")
    }
}

fn format_stream_event_kind(kind: StreamEventKind) -> &'static str {
    match kind {
        StreamEventKind::Output => "Output",
        StreamEventKind::Reasoning => "Reasoning",
        StreamEventKind::SystemNotice => "SystemNotice",
        StreamEventKind::ToolCall => "ToolCall",
        StreamEventKind::ReportSaved => "ReportSaved",
        StreamEventKind::GateResult => "GateResult",
        StreamEventKind::Error => "Error",
    }
}

fn format_engine_phase(phase: EnginePhase) -> &'static str {
    match phase {
        EnginePhase::Idle => "Idle",
        EnginePhase::OrchestratorTurn => "OrchestratorTurn",
        EnginePhase::StageTurn => "StageTurn",
        EnginePhase::Gate => "Gate",
        EnginePhase::AwaitingOperator => "AwaitingOperator",
        EnginePhase::Hook => "Hook",
        EnginePhase::Done => "Done",
    }
}

fn format_step_status(status: StepStatus) -> &'static str {
    match status {
        StepStatus::Pending => "Pending",
        StepStatus::InProgress => "InProgress",
        StepStatus::Passed => "Passed",
        StepStatus::AwaitingOperator => "AwaitingOperator",
        StepStatus::Failed => "Failed",
        StepStatus::Deferred => "Deferred",
    }
}

pub async fn dispatch(command: Command, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    match command {
        Command::Tui { path } => {
            let root = if path == Path::new(".") {
                project.to_path_buf()
            } else {
                path
            };
            orrery_tui::bridge::run_tui_with_config_home(root, ctx.config_home.clone()).await?;
            Ok(0)
        }
        Command::Init {
            path,
            name,
            profile,
        } => {
            let target = path.as_deref().unwrap_or(project);
            let store = ConfigStore::new(target, ctx.config_home.clone())?;
            let project_name = match name {
                Some(n) => n,
                None => store
                    .project_root()
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("orrery-project")
                    .to_string(),
            };
            let cfg = match &profile {
                Some(p) => {
                    let loaded = store.load_profile(p)?;
                    store.init_project_with_profile(project_name, Some(&loaded))?
                }
                None => store.init_project(project_name)?,
            };
            write_stdout_line(
                ctx,
                &format!(
                    "Initialized project '{}' in {}",
                    cfg.project_name,
                    store.orrery_dir().display()
                ),
            )?;
            if let Some(p) = &profile {
                write_stdout_line(ctx, &format!("Applied profile '{p}'"))?;
            }
            Ok(0)
        }
        Command::Ingest { md_file, marker } => {
            let store = ConfigStore::new(project, ctx.config_home.clone())?;
            let mut cfg = store.load_project()?;
            let step_marker = marker.unwrap_or_else(|| cfg.step_marker.clone());
            let resolved = store.resolve_safe_path(&md_file)?;
            let plan = load_run_plan(&resolved, &step_marker, &store.orrery_dir())?;
            cfg.plan_path = md_file;
            cfg.step_marker = step_marker;
            store.save_project(&cfg)?;
            for step in &plan.steps {
                let prefix = if step.kind == StepKind::User {
                    "[USER] "
                } else {
                    ""
                };
                write_stdout_line(ctx, &format!("{prefix}{}", step.title))?;
            }
            Ok(0)
        }
        Command::Workflow { command } => dispatch_workflow(command, project, ctx),
        Command::Agent { command } => dispatch_agent(command, project, ctx),
        Command::Inference { command } => dispatch_inference(command, project, ctx),
        Command::Secret { command } => dispatch_secret(command, ctx),
        Command::Role { command } => dispatch_role(command, project, ctx),
        Command::Mcp { command } => dispatch_mcp(command, project, ctx).await,
        Command::Gate { command } => dispatch_gate(command, project, ctx),
        Command::Hook { command } => dispatch_hook(command, project, ctx),
        Command::Config { command } => dispatch_config(command, project, ctx),
        Command::Profile { command } => dispatch_profile(command, project, ctx),
        Command::Theme { command } => dispatch_theme(command, project, ctx),
        Command::Run {
            r#loop,
            cycles,
            step,
        } => {
            let opts = RunOptions {
                mode: if r#loop {
                    Some(ExecutionMode::Loop)
                } else {
                    None
                },
                cycles,
                start_step: step,
                wait_for_operator: false,
            };
            dispatch_run(opts, project, ctx).await
        }
        Command::Approve => dispatch_operator_decision(OperatorDecision::Approve, project, ctx),
        Command::Reject { feedback } => {
            dispatch_operator_decision(OperatorDecision::Reject { feedback }, project, ctx)
        }
        Command::Defer { reason } => {
            if reason.trim().is_empty() {
                return Err(Error::Validation {
                    field: "reason".into(),
                    message: "--reason must not be empty".into(),
                });
            }
            dispatch_operator_decision(OperatorDecision::Defer { reason }, project, ctx)
        }
        Command::Resume => {
            let opts = RunOptions {
                wait_for_operator: false,
                ..RunOptions::default()
            };
            dispatch_run(opts, project, ctx).await
        }
        Command::Reset { step } => dispatch_reset(step, project, ctx),
        Command::Mark { step, note } => dispatch_mark(step, note, project, ctx),
        Command::Status { json } => dispatch_status(json, project, ctx),
        Command::Logs { tail, follow } => dispatch_logs(tail, follow, project, ctx).await,
        Command::Lifecycle(cmd) => {
            dispatch_lifecycle_with_runner(cmd, project, ctx, &StdCommandRunner)
        }
    }
}

fn dispatch_workflow(command: WorkflowCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        WorkflowCmd::Show { json } => {
            let cfg = store.load_project()?;
            let roles = store.load_roles()?;
            let agents = store.load_agents()?;
            let warnings = cfg.validate(&roles, &agents)?;
            let effective_mode = cfg.effective_validation_mode(&roles);

            if json {
                let stages_json: Vec<serde_json::Value> = cfg
                    .stages
                    .iter()
                    .enumerate()
                    .map(|(index, stage)| {
                        serde_json::json!({
                            "index": index,
                            "role_id": stage.role_id,
                            "agent_ids": stage.agent_ids,
                        })
                    })
                    .collect();
                let warnings_json: Vec<String> = warnings.iter().map(ToString::to_string).collect();
                let payload = serde_json::json!({
                    "validation_mode": effective_mode,
                    "stages": stages_json,
                    "warnings": warnings_json,
                });
                let rendered = serde_json::to_string_pretty(&payload)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                write_stdout_line(
                    ctx,
                    &format!(
                        "Validation mode: {}",
                        format_validation_mode(effective_mode)
                    ),
                )?;
                for (index, stage) in cfg.stages.iter().enumerate() {
                    let agents_str = format_string_list(&stage.agent_ids);
                    write_stdout_line(
                        ctx,
                        &format!("Stage {index}: role={} agents={agents_str}", stage.role_id),
                    )?;
                }
                for warning in &warnings {
                    write_stdout_line(ctx, &format!("Warning: {warning}"))?;
                }
            }
            Ok(0)
        }
        WorkflowCmd::Stages { count } => {
            edit_project(&store, |cfg| cfg.set_stage_count(usize::from(count)))?;
            write_stdout_line(ctx, &format!("Set stage count to {count}"))?;
            Ok(0)
        }
        WorkflowCmd::SetRole { stage, role_id } => {
            edit_project(&store, |cfg| cfg.set_stage_role(stage, &role_id))?;
            write_stdout_line(ctx, &format!("Set stage {stage} role to '{role_id}'"))?;
            Ok(0)
        }
        WorkflowCmd::Assign { stage, agent_id } => {
            edit_project(&store, |cfg| cfg.assign_agent(stage, &agent_id))?;
            write_stdout_line(
                ctx,
                &format!("Assigned agent '{agent_id}' to stage {stage}"),
            )?;
            Ok(0)
        }
        WorkflowCmd::Unassign { stage, agent_id } => {
            edit_project(&store, |cfg| cfg.remove_agent(stage, &agent_id))?;
            write_stdout_line(
                ctx,
                &format!("Unassigned agent '{agent_id}' from stage {stage}"),
            )?;
            Ok(0)
        }
        WorkflowCmd::Clear { stage } => {
            edit_project(&store, |cfg| cfg.clear_stage(stage))?;
            write_stdout_line(ctx, &format!("Cleared agents from stage {stage}"))?;
            Ok(0)
        }
        WorkflowCmd::Mode { mode, cycles } => {
            let exec_mode = ExecutionMode::from(mode);
            if exec_mode == ExecutionMode::Run && cycles.is_some() {
                return Err(Error::Validation {
                    field: "cycles".into(),
                    message: "--cycles is only valid with mode 'loop'".into(),
                });
            }
            edit_project(&store, |cfg| {
                cfg.execution_mode = exec_mode;
                if let Some(c) = cycles {
                    cfg.cycle_count = c;
                }
                Ok(())
            })?;
            write_stdout_line(
                ctx,
                &format!("Set execution mode to {}", format_execution_mode(exec_mode)),
            )?;
            Ok(0)
        }
    }
}

fn parse_tool_args(text: &str, field: &str) -> Result<serde_json::Map<String, serde_json::Value>> {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(map)) => Ok(map),
        Ok(_) => Err(Error::Validation {
            field: field.to_string(),
            message: "expected a JSON object".to_string(),
        }),
        Err(e) => Err(Error::Validation {
            field: field.to_string(),
            message: format!("invalid JSON: {e}"),
        }),
    }
}

fn dispatch_gate(command: GateCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        GateCmd::Set { tools } => {
            edit_project(&store, |cfg| {
                cfg.gate_args.retain(|key, _| tools.contains(key));
                cfg.gate_tools = tools;
                Ok(())
            })?;
            write_stdout_line(ctx, "Updated gate tools")?;
            Ok(0)
        }
        GateCmd::Args { tool, json } => {
            let args = parse_tool_args(&json, "gate args")?;
            let cleared = args.is_empty();
            edit_project(&store, |cfg| {
                if !cfg.gate_tools.contains(&tool) {
                    return Err(Error::Validation {
                        field: "gate args".to_string(),
                        message: format!(
                            "'{tool}' is not in gate_tools; run 'orrery gate set' first"
                        ),
                    });
                }
                if cleared {
                    cfg.gate_args.remove(&tool);
                } else {
                    cfg.gate_args.insert(tool.clone(), args);
                }
                Ok(())
            })?;
            if cleared {
                write_stdout_line(ctx, &format!("Cleared gate args for {tool}"))?;
            } else {
                write_stdout_line(ctx, &format!("Set gate args for {tool}"))?;
            }
            Ok(0)
        }
        GateCmd::Clear => {
            edit_project(&store, |cfg| {
                cfg.gate_tools.clear();
                cfg.gate_args.clear();
                Ok(())
            })?;
            write_stdout_line(ctx, "Cleared gate tools")?;
            Ok(0)
        }
    }
}

fn dispatch_hook(command: HookCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        HookCmd::Set {
            event,
            tool,
            on_failure,
            args,
        } => {
            let args = match args {
                Some(text) => parse_tool_args(&text, "--args")?,
                None => serde_json::Map::new(),
            };
            let hook_event = HookEvent::from(event);
            let hook_cfg = HookConfig {
                tool,
                on_failure: HookFailure::from(on_failure),
                args,
            };
            edit_project(&store, |cfg| {
                cfg.hooks.set(hook_event, hook_cfg);
                Ok(())
            })?;
            write_stdout_line(
                ctx,
                &format!("Set hook for {}", format_hook_event(hook_event)),
            )?;
            Ok(0)
        }
        HookCmd::Clear { event } => {
            let hook_event = HookEvent::from(event);
            edit_project(&store, |cfg| {
                cfg.hooks.clear(hook_event);
                Ok(())
            })?;
            write_stdout_line(
                ctx,
                &format!("Cleared hook for {}", format_hook_event(hook_event)),
            )?;
            Ok(0)
        }
    }
}

fn edit_project<F>(store: &ConfigStore, mutate: F) -> Result<ProjectConfig>
where
    F: FnOnce(&mut ProjectConfig) -> Result<()>,
{
    let mut cfg = store.load_project()?;
    mutate(&mut cfg)?;
    store.save_project(&cfg)?;
    Ok(cfg)
}

fn dispatch_config(command: ConfigCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        ConfigCmd::Set { key, value } => {
            if key == "theme" {
                store.load_theme(&value)?;
            }
            edit_project(&store, |cfg| cfg.set_field(&key, &value))?;
            write_stdout_line(ctx, &format!("Set {key} = {value}"))?;
            Ok(0)
        }
        ConfigCmd::Show { json } => {
            let cfg = store.load_project()?;
            let catalog = store.catalog_entries()?;
            if json {
                let limits = cfg.limits.clone();
                let payload = serde_json::json!({
                    "project": cfg,
                    "limits": limits,
                    "catalog": catalog,
                });
                let rendered = serde_json::to_string_pretty(&payload)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                write_stdout_line(
                    ctx,
                    &format!(
                        "project: {}",
                        store.orrery_dir().join("project.toml").display()
                    ),
                )?;
                let project_toml = toml::to_string_pretty(&cfg)?;
                write_stdout_line(ctx, &project_toml)?;
                write_stdout_line(ctx, "limits (effective):")?;
                let limits_toml = toml::to_string_pretty(&cfg.limits)?;
                write_stdout_line(ctx, &limits_toml)?;
                write_stdout_line(ctx, "catalog:")?;
                for entry in &catalog {
                    let kind_val = serde_json::to_value(entry.kind)?;
                    let source_val = serde_json::to_value(entry.source)?;
                    let kind = kind_val.as_str().unwrap_or_default();
                    let source = source_val.as_str().unwrap_or_default();
                    write_stdout_line(ctx, &format!("  {kind} {} ({source})", entry.id))?;
                }
            }
            Ok(0)
        }
    }
}

fn dispatch_profile(command: ProfileCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        ProfileCmd::Save { name } => {
            let profile =
                ProjectProfile::from_project(&store.load_project()?, &store.load_roles()?);
            let path = store.save_profile(&name, &profile)?;
            write_stdout_line(
                ctx,
                &format!("Saved profile '{name}' to {}", path.display()),
            )?;
            let entries = store.catalog_entries()?;
            let mut project_only: Vec<&str> = profile
                .role_skills
                .values()
                .flatten()
                .map(String::as_str)
                .filter(|skill| {
                    entries.iter().any(|e| {
                        e.kind == CatalogKind::Skill
                            && e.source == CatalogSource::Project
                            && e.id == *skill
                    })
                })
                .collect();
            project_only.sort_unstable();
            project_only.dedup();
            if !project_only.is_empty() {
                writeln!(
                    ctx.err,
                    "warning: profile '{name}' names skills found only in this project: {}; copy them to the global skills directory or into each new project's .orrery/skills/",
                    project_only.join(", ")
                )
                .map_err(|source| Error::Io {
                    path: PathBuf::from("<stderr>"),
                    source,
                })?;
            }
            Ok(0)
        }
        ProfileCmd::List { json } => {
            let names = store.list_profiles()?;
            if json {
                let rendered = serde_json::to_string_pretty(&names)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                for name in &names {
                    write_stdout_line(ctx, name)?;
                }
            }
            Ok(0)
        }
    }
}

fn dispatch_theme(command: ThemeCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        ThemeCmd::List { json } => {
            let entries = store.list_themes()?;
            if json {
                let rendered = serde_json::to_string_pretty(&entries)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                for entry in &entries {
                    let source = match entry.source {
                        ThemeSource::Builtin => "builtin",
                        ThemeSource::Global => "global",
                        ThemeSource::Project => "project",
                    };
                    write_stdout_line(ctx, &format!("{} ({source})", entry.name))?;
                }
            }
            Ok(0)
        }
    }
}

fn dispatch_agent(command: AgentCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        AgentCmd::AddLocalModel {
            id,
            name,
            inference,
            model,
            temperature,
            context,
        } => {
            let agent = AgentConfig {
                agent_id: id,
                display_name: name,
                backend: AgentBackend::LocalModel {
                    inference_id: inference,
                    model,
                    temperature,
                    max_context_tokens: context,
                },
            };
            store.save_agent(&agent)?;
            write_stdout_line(ctx, &format!("Saved agent '{}'", agent.agent_id))?;
            Ok(0)
        }
        AgentCmd::AddCli {
            id,
            name,
            image,
            command,
            mount,
            memory_mb,
            timeout,
            secret_env,
            keychain_service,
            keychain_account,
            cargo_cache_dir,
        } => {
            let agent = AgentConfig {
                agent_id: id,
                display_name: name,
                backend: AgentBackend::AgentCli {
                    image,
                    command,
                    workspace_mount: WorkspaceMount::from(mount),
                    memory_limit_mb: memory_mb,
                    timeout_secs: timeout,
                    keychain_service,
                    keychain_account,
                    secret_env,
                    cargo_cache_dir,
                },
            };
            store.save_agent(&agent)?;
            write_stdout_line(ctx, &format!("Saved agent '{}'", agent.agent_id))?;
            write_stdout_line(
                ctx,
                "Residual risk: anyone with Docker socket access can read container env while it runs (that access is already root-equivalent).",
            )?;
            write_stdout_line(
                ctx,
                "Residual risk: a ReadWrite mount can write .git/hooks, which the host runs at the next git command.",
            )?;
            Ok(0)
        }
        AgentCmd::AddCloud {
            id,
            name,
            endpoint,
            model,
            temperature,
            max_context_tokens,
            keychain_service,
            keychain_account,
        } => {
            let agent = AgentConfig {
                agent_id: id,
                display_name: name,
                backend: AgentBackend::CloudApi {
                    endpoint_url: endpoint,
                    model,
                    temperature,
                    max_context_tokens,
                    keychain_service,
                    keychain_account,
                },
            };
            store.save_agent(&agent)?;
            write_stdout_line(ctx, &format!("Saved agent '{}'", agent.agent_id))?;
            Ok(0)
        }
        AgentCmd::List { json } => {
            let agents = store.load_agents()?;
            if json {
                let rendered = serde_json::to_string_pretty(&agents)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                for agent in &agents {
                    write_stdout_line(
                        ctx,
                        &format!(
                            "{}: {} ({})",
                            agent.agent_id,
                            agent.display_name,
                            format_agent_backend(&agent.backend)
                        ),
                    )?;
                }
            }
            Ok(0)
        }
        AgentCmd::Show { id } => {
            let agents = store.load_agents()?;
            let agent = agents
                .into_iter()
                .find(|a| a.agent_id == id)
                .ok_or_else(|| Error::Validation {
                    field: "agent_id".into(),
                    message: format!("unknown agent_id '{id}'"),
                })?;
            write_stdout_line(ctx, &format!("agent_id: {}", agent.agent_id))?;
            write_stdout_line(ctx, &format!("display_name: {}", agent.display_name))?;
            write_stdout_line(
                ctx,
                &format!("backend: {}", format_agent_backend(&agent.backend)),
            )?;
            if matches!(agent.backend, AgentBackend::AgentCli { .. }) {
                write_stdout_line(ctx, orrery_core::config::AGENT_CLI_GUARDRAIL_NOTE)?;
            }
            Ok(0)
        }
        AgentCmd::Remove { id } => {
            store.remove_agent(&id)?;
            write_stdout_line(ctx, &format!("Removed agent '{id}'"))?;
            Ok(0)
        }
    }
}

fn dispatch_inference(command: InferenceCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        InferenceCmd::Add {
            id,
            endpoint,
            mode,
            container,
            compose,
            service,
            no_unload,
            startup_timeout,
        } => {
            let lifecycle = if let Some(name) = container {
                InferenceLifecycle::Container { name }
            } else if let Some(file) = compose {
                let _ =
                    resolve_compose_file(&file, ConfigScope::Project, store.project_root(), None)?;
                InferenceLifecycle::Compose { file, service }
            } else {
                InferenceLifecycle::External
            };
            let inf = InferenceConfig {
                inference_id: id,
                endpoint_url: endpoint,
                mode: InferenceMode::from(mode),
                lifecycle,
                unload_after_stage: !no_unload,
                startup_timeout_secs: startup_timeout,
            };
            store.save_inference(&inf)?;
            write_stdout_line(ctx, &format!("Saved inference '{}'", inf.inference_id))?;
            Ok(0)
        }
        InferenceCmd::List { json } => {
            let list = store.load_inference()?;
            if json {
                let rendered = serde_json::to_string_pretty(&list)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                for inf in &list {
                    write_stdout_line(
                        ctx,
                        &format!(
                            "{}: {} ({}, {})",
                            inf.inference_id,
                            inf.endpoint_url,
                            format_inference_mode(inf.mode),
                            format_inference_lifecycle(&inf.lifecycle)
                        ),
                    )?;
                }
            }
            Ok(0)
        }
        InferenceCmd::Remove { id } => {
            store.remove_inference(&id)?;
            write_stdout_line(ctx, &format!("Removed inference '{id}'"))?;
            Ok(0)
        }
    }
}

fn dispatch_role(command: RoleCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        RoleCmd::Add {
            id,
            name,
            kind,
            rules_file,
            allow_tools,
            skills,
        } => {
            let source_path = store.resolve_safe_path(&rules_file)?;
            let rules_markdown =
                std::fs::read_to_string(&source_path).map_err(|source| Error::Io {
                    path: source_path,
                    source,
                })?;
            let role = RoleConfig {
                role_id: id.clone(),
                display_name: name,
                kind: RoleKind::from(kind),
                rules_file: format!("{id}.md"),
                allowed_mcp_tools: allow_tools,
                skills,
            };
            store.save_role(&role, &rules_markdown)?;
            write_stdout_line(ctx, &format!("Saved role '{}'", role.role_id))?;
            Ok(0)
        }
        RoleCmd::List { json } => {
            let roles = store.load_roles()?;
            if json {
                let rendered = serde_json::to_string_pretty(&roles)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                for role in &roles {
                    write_stdout_line(
                        ctx,
                        &format!(
                            "{}: {} ({})",
                            role.role_id,
                            role.display_name,
                            format_role_kind(role.kind)
                        ),
                    )?;
                }
            }
            Ok(0)
        }
        RoleCmd::Show { id } => {
            let roles = store.load_roles()?;
            let role =
                roles
                    .into_iter()
                    .find(|r| r.role_id == id)
                    .ok_or_else(|| Error::Validation {
                        field: "role_id".into(),
                        message: format!("unknown role_id '{id}'"),
                    })?;
            let rules = store.load_role_rules(&id)?;
            write_stdout_line(ctx, &format!("role_id: {}", role.role_id))?;
            write_stdout_line(ctx, &format!("display_name: {}", role.display_name))?;
            write_stdout_line(ctx, &format!("kind: {}", format_role_kind(role.kind)))?;
            write_stdout_line(
                ctx,
                &format!(
                    "allowed_mcp_tools: {}",
                    format_string_list(&role.allowed_mcp_tools)
                ),
            )?;
            write_stdout_line(
                ctx,
                &format!("skills: {}", format_string_list(&role.skills)),
            )?;
            write_stdout_line(ctx, &rules)?;
            Ok(0)
        }
        RoleCmd::Skills { id, names } => {
            let roles = store.load_roles()?;
            let mut role =
                roles
                    .into_iter()
                    .find(|r| r.role_id == id)
                    .ok_or_else(|| Error::Validation {
                        field: "role_id".into(),
                        message: format!("unknown role_id '{id}'"),
                    })?;
            let rules = store.load_role_rules(&id)?;
            role.skills = names;
            store.save_role(&role, &rules)?;
            write_stdout_line(
                ctx,
                &format!(
                    "Set skills for role '{id}': {}",
                    format_string_list(&role.skills)
                ),
            )?;
            Ok(0)
        }
        RoleCmd::Remove { id } => {
            store.remove_role(&id)?;
            write_stdout_line(ctx, &format!("Removed role '{id}'"))?;
            Ok(0)
        }
    }
}

fn parse_write_tool_specs(specs: &[String]) -> Result<Vec<WriteToolSpec>> {
    specs
        .iter()
        .map(|raw| orrery_core::config::parse_write_tool_spec(raw))
        .collect()
}

async fn validate_connect_and_save_mcp(
    store: &ConfigStore,
    ctx: &mut CliContext,
    server: McpServerConfig,
) -> Result<u8> {
    server.validate()?;
    server.validate_project_scope()?;
    let connector = (ctx.make_mcp_connector)(store.project_root())?;
    let transport = connector.connect(&server).await?;
    let tools_res = transport.list_tools().await;
    let _ = transport.shutdown().await;
    let tools = tools_res?;
    store.save_mcp_server(&server)?;
    write_stdout_line(ctx, &format!("{}: {} tools", server.server_id, tools.len()))?;
    Ok(0)
}

async fn dispatch_mcp(command: McpCmd, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match command {
        McpCmd::AddStdio {
            id,
            command,
            args,
            write_tools,
        } => {
            let server = McpServerConfig {
                server_id: id,
                transport: McpTransportConfig::Stdio { command, args },
                write_tools: parse_write_tool_specs(&write_tools)?,
            };
            validate_connect_and_save_mcp(&store, ctx, server).await
        }
        McpCmd::AddHttp {
            id,
            endpoint,
            keychain_service,
            keychain_account,
            write_tools,
        } => {
            let server = McpServerConfig {
                server_id: id,
                transport: McpTransportConfig::StreamableHttp {
                    endpoint_url: endpoint,
                    keychain_service,
                    keychain_account,
                },
                write_tools: parse_write_tool_specs(&write_tools)?,
            };
            validate_connect_and_save_mcp(&store, ctx, server).await
        }
        McpCmd::List { json } => {
            let servers = store.load_mcp_servers()?;
            if json {
                let rendered = serde_json::to_string_pretty(&servers)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                for server in &servers {
                    write_stdout_line(
                        ctx,
                        &format!(
                            "{}: {}",
                            server.server_id,
                            format_mcp_transport(&server.transport)
                        ),
                    )?;
                }
            }
            Ok(0)
        }
        McpCmd::Tools { id } => {
            let servers = store.load_mcp_servers()?;
            let server = servers
                .into_iter()
                .find(|s| s.server_id == id)
                .ok_or_else(|| Error::Validation {
                    field: "server_id".into(),
                    message: format!("unknown MCP server '{id}'"),
                })?;
            let connector = (ctx.make_mcp_connector)(store.project_root())?;
            let transport = connector.connect(&server).await?;
            let tools_res = transport.list_tools().await;
            let _ = transport.shutdown().await;
            let tools = tools_res?;
            for tool in &tools {
                write_stdout_line(
                    ctx,
                    &format!("{}:{} - {}", server.server_id, tool.name, tool.description),
                )?;
            }
            Ok(0)
        }
        McpCmd::Remove { id } => {
            store.remove_mcp_server(&id)?;
            write_stdout_line(ctx, &format!("Removed MCP server '{id}'"))?;
            Ok(0)
        }
    }
}

fn validate_secret_id(service: &str, account: &str) -> Result<()> {
    if service.trim().is_empty() {
        return Err(Error::Validation {
            field: "service".into(),
            message: "service must not be empty".into(),
        });
    }
    if account.trim().is_empty() {
        return Err(Error::Validation {
            field: "account".into(),
            message: "account must not be empty".into(),
        });
    }
    Ok(())
}

fn dispatch_secret(command: SecretCmd, ctx: &mut CliContext) -> Result<u8> {
    match command {
        SecretCmd::Set { service, account } => {
            validate_secret_id(&service, &account)?;
            let raw = (ctx.read_secret)()?;
            if raw.is_empty() {
                return Err(Error::Validation {
                    field: "secret".into(),
                    message: "secret value is empty".into(),
                });
            }
            let secret = SecretValue::new(raw);
            ctx.secrets.set(&service, &account, &secret)?;
            write_stdout_line(
                ctx,
                &format!("Stored secret for service '{service}' account '{account}'"),
            )?;
            if ctx.secrets.keyring_backend() == Some(KeyringBackend::Keyutils) {
                write_stdout_line(
                    ctx,
                    "Note: kernel keyutils keyring does not survive reboot; re-run `orrery secret set` after reboot.",
                )?;
            }
            Ok(0)
        }
        SecretCmd::Delete { service, account } => {
            validate_secret_id(&service, &account)?;
            ctx.secrets.delete(&service, &account)?;
            write_stdout_line(
                ctx,
                &format!("Deleted secret for service '{service}' account '{account}'"),
            )?;
            Ok(0)
        }
    }
}

fn format_stream_event(ev: &StreamEvent) -> String {
    let agent = ev.agent_id.as_deref().unwrap_or("-");
    format!(
        "[{}] {agent}: {}",
        format_stream_event_kind(ev.kind),
        ev.text
    )
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        let mut sigterm =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        let ctrl_c = async {
            if tokio::signal::ctrl_c().await.is_err() {
                std::future::pending::<()>().await;
            }
        };
        let term = async {
            match sigterm.as_mut() {
                Some(stream) => {
                    let _ = stream.recv().await;
                }
                None => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            () = ctrl_c => {}
            () = term => {}
        }
    }
    #[cfg(not(unix))]
    {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

fn write_redacted_pre_engine_error(ctx: &mut CliContext, err: &Error) -> Result<u8> {
    let text = SecretRedactor::new().redact(&render_error(err))?;
    writeln!(ctx.err, "{text}").map_err(|source| Error::Io {
        path: PathBuf::from("<stderr>"),
        source,
    })?;
    Ok(exit_code_for(err))
}

async fn dispatch_run(opts: RunOptions, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    dispatch_run_with_cancel(opts, project, ctx, CancellationToken::new()).await
}

async fn dispatch_run_with_cancel(
    opts: RunOptions,
    project: &Path,
    ctx: &mut CliContext,
    cancel: CancellationToken,
) -> Result<u8> {
    let store = match ConfigStore::new(project, ctx.config_home.clone()) {
        Ok(store) => store,
        Err(err) => return write_redacted_pre_engine_error(ctx, &err),
    };
    let backends = match (ctx.make_backends)(project, ctx.config_home.as_deref()) {
        Ok(backends) => backends,
        Err(err) => return write_redacted_pre_engine_error(ctx, &err),
    };
    let engine = match build_engine(&store, backends).await {
        Ok(engine) => engine,
        Err(err) => return write_redacted_pre_engine_error(ctx, &err),
    };
    let mut stream_rx = engine.subscribe_stream();
    let recent = match engine.recent_stream(usize::MAX) {
        Ok(events) => events,
        Err(err) => {
            engine.shutdown().await;
            return Err(err);
        }
    };
    for ev in recent {
        if let Err(write_err) = write_stdout_line(ctx, &format_stream_event(&ev)) {
            engine.shutdown().await;
            return Err(write_err);
        }
    }

    let signal_cancel = cancel.clone();
    let signal_task = tokio::spawn(async move {
        wait_for_shutdown_signal().await;
        signal_cancel.cancel();
    });

    let run_fut = engine.run(opts, cancel.clone());
    tokio::pin!(run_fut);

    let mut write_error: Option<Error> = None;
    let outcome_res = loop {
        tokio::select! {
            biased;
            recv = stream_rx.recv() => {
                match recv {
                    Ok(ev) => {
                        if let Err(write_err) = write_stdout_line(ctx, &format_stream_event(&ev)) {
                            cancel.cancel();
                            let _ = run_fut.as_mut().await;
                            write_error = Some(write_err);
                            break Ok(RunOutcome::Interrupted);
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        if let Err(write_err) = write_stdout_line(
                            ctx,
                            &format!("[SystemNotice] -: {n} stream events dropped"),
                        ) {
                            cancel.cancel();
                            let _ = run_fut.as_mut().await;
                            write_error = Some(write_err);
                            break Ok(RunOutcome::Interrupted);
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        break run_fut.as_mut().await;
                    }
                }
            }
            res = &mut run_fut => {
                break res;
            }
        }
    };

    signal_task.abort();
    if let Some(write_err) = write_error {
        return Err(write_err);
    }
    loop {
        match stream_rx.try_recv() {
            Ok(ev) => write_stdout_line(ctx, &format_stream_event(&ev))?,
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(n)) => {
                write_stdout_line(ctx, &format!("[SystemNotice] -: {n} stream events dropped"))?;
            }
            Err(
                tokio::sync::broadcast::error::TryRecvError::Empty
                | tokio::sync::broadcast::error::TryRecvError::Closed,
            ) => break,
        }
    }

    let outcome = match outcome_res {
        Ok(outcome) => outcome,
        Err(err) => {
            let text = engine.redact(&render_error(&err));
            writeln!(ctx.err, "{text}").map_err(|source| Error::Io {
                path: PathBuf::from("<stderr>"),
                source,
            })?;
            return Ok(exit_code_for(&err));
        }
    };

    let code = exit_code_for_outcome(&outcome);
    match &outcome {
        RunOutcome::Completed { .. } | RunOutcome::NoPendingSteps | RunOutcome::Interrupted => {}
        RunOutcome::AwaitingOperator {
            step_number,
            reason,
        } => {
            write_stdout_line(
                ctx,
                &format!(
                    "Awaiting operator for step {step_number}: {}",
                    engine.redact(reason)
                ),
            )?;
            write_stdout_line(
                ctx,
                "Run 'orrery approve', 'orrery reject --feedback <TEXT>' or 'orrery defer --reason <TEXT>', then 'orrery resume'.",
            )?;
        }
        RunOutcome::Deferred {
            step_number,
            reason,
        } => {
            let (route, _) = record_phase_issue_route(&store.orrery_dir(), &outcome)?;
            write_stdout_line(
                ctx,
                &format!("Step {step_number} deferred: {}", engine.redact(reason)),
            )?;
            if let LifecycleRoute::PhaseIssue {
                recommended_model, ..
            } = route
            {
                write_stdout_line(
                    ctx,
                    &format!(
                        "Run 'orrery lifecycle phase-issue --model {recommended_model}' to diagnose and restage."
                    ),
                )?;
            }
        }
        RunOutcome::DeferLimitReached { deferred, limit } => {
            let (route, _) = record_phase_issue_route(&store.orrery_dir(), &outcome)?;
            write_stdout_line(
                ctx,
                &format!("Stopped: {deferred} steps deferred (limit {limit})."),
            )?;
            if let LifecycleRoute::PhaseIssue {
                recommended_model, ..
            } = route
            {
                write_stdout_line(
                    ctx,
                    &format!(
                        "Run 'orrery lifecycle phase-issue --model {recommended_model}' to diagnose and restage."
                    ),
                )?;
            }
        }
    }
    Ok(code)
}

fn dispatch_operator_decision(
    decision: OperatorDecision,
    project: &Path,
    ctx: &mut CliContext,
) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    let cfg = store.load_project()?;
    let plan = load_cli_plan(&store, &cfg)?;
    let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
    let mut state = checkpoints.load_state()?.ok_or_else(|| Error::Validation {
        field: "checkpoint".into(),
        message: "no step awaiting operator".into(),
    })?;
    state.reconcile(&plan)?;
    if state.step_statuses.get(state.current_step_index) != Some(&StepStatus::AwaitingOperator) {
        return Err(Error::Validation {
            field: "checkpoint".into(),
            message: "no step awaiting operator".into(),
        });
    }
    state.operator_decision = Some(decision);
    checkpoints.save_state(&state)?;
    let id = state
        .step_ids
        .get(state.current_step_index)
        .cloned()
        .unwrap_or_else(|| (state.current_step_index + 1).to_string());
    write_stdout_line(ctx, &format!("Recorded operator decision for step {id}"))?;
    Ok(0)
}

fn load_cli_plan(store: &ConfigStore, cfg: &ProjectConfig) -> Result<ImplementationPlan> {
    let resolved = store.resolve_safe_path(&cfg.plan_path)?;
    load_run_plan(&resolved, &cfg.step_marker, &store.orrery_dir())
}

fn resolve_checkpoint_step(state: &WorkflowCheckpoint, arg: &str) -> Result<usize> {
    if let Some(idx) = state.step_ids.iter().position(|id| id == arg) {
        return Ok(idx);
    }
    if let Ok(pos) = arg.parse::<usize>()
        && (1..=state.step_statuses.len()).contains(&pos)
    {
        return Ok(pos - 1);
    }
    Err(Error::Validation {
        field: "step".into(),
        message: format!("step '{arg}' not found"),
    })
}

fn dispatch_reset(step: String, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
    let cfg = store.load_project()?;
    let plan = load_cli_plan(&store, &cfg)?;
    let mut state = match checkpoints.load_state()? {
        Some(mut cp) => {
            cp.reconcile(&plan)?;
            cp
        }
        None => WorkflowCheckpoint::new(&plan),
    };
    let index = resolve_checkpoint_step(&state, &step)?;
    state.reset_from(index + 1)?;
    let id = state
        .step_ids
        .get(index)
        .cloned()
        .unwrap_or_else(|| (index + 1).to_string());
    checkpoints.save_state(&state)?;
    write_stdout_line(ctx, &format!("Reset steps from step {id} to Pending"))?;
    Ok(0)
}

fn dispatch_mark(step: String, note: String, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
    let cfg = store.load_project()?;
    let plan = load_cli_plan(&store, &cfg)?;
    let mut state = match checkpoints.load_state()? {
        Some(mut cp) => {
            cp.reconcile(&plan)?;
            cp
        }
        None => WorkflowCheckpoint::new(&plan),
    };
    let index = resolve_checkpoint_step(&state, &step)?;
    state.mark_passed(index, note)?;
    let id = state
        .step_ids
        .get(index)
        .cloned()
        .unwrap_or_else(|| (index + 1).to_string());
    checkpoints.save_state(&state)?;
    write_stdout_line(ctx, &format!("Marked step {id} Passed"))?;
    Ok(0)
}

fn dispatch_status(json: bool, project: &Path, ctx: &mut CliContext) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    let cfg = store.load_project()?;
    let resolved = store.resolve_safe_path(&cfg.plan_path)?;
    if !resolved.is_file() {
        return Err(Error::Validation {
            field: "plan_path".into(),
            message: format!(
                "plan file '{}' not found; run `orrery ingest <MD_FILE>` first",
                cfg.plan_path.display()
            ),
        });
    }
    let plan = load_cli_plan(&store, &cfg)?;
    let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
    let state = checkpoints.load_state()?;

    let (run_id, phase, current_step, round, retry_count, awaiting_reason, statuses) = match state {
        Some(mut cp) => {
            cp.reconcile(&plan)?;
            let current = plan
                .steps
                .get(cp.current_step_index)
                .map_or(cp.current_step_index + 1, |s| s.number);
            let step_statuses: Vec<StepStatus> = (0..plan.steps.len())
                .map(|i| {
                    cp.step_statuses
                        .get(i)
                        .copied()
                        .unwrap_or(StepStatus::Pending)
                })
                .collect();
            (
                Some(cp.run_id.to_string()),
                cp.phase,
                current,
                cp.round,
                cp.retry_count,
                cp.awaiting_reason,
                step_statuses,
            )
        }
        None => (
            None,
            EnginePhase::Idle,
            plan.steps.first().map_or(0, |s| s.number),
            0,
            0,
            None,
            WorkflowCheckpoint::new(&plan).step_statuses,
        ),
    };

    if json {
        let steps_json: Vec<serde_json::Value> = plan
            .steps
            .iter()
            .zip(statuses.iter())
            .map(|(step, status)| {
                let kind = match step.kind {
                    StepKind::Agent => "agent",
                    StepKind::User => "user",
                };
                let mut obj = serde_json::json!({
                    "number": step.number,
                    "id": step.id,
                    "kind": kind,
                    "title": step.title,
                    "status": status,
                });
                if let Some(item_id) = &step.item_id
                    && let Some(map) = obj.as_object_mut()
                {
                    map.insert(
                        "item_id".to_string(),
                        serde_json::Value::String(item_id.clone()),
                    );
                }
                obj
            })
            .collect();
        let payload = serde_json::json!({
            "run_id": run_id,
            "phase": phase,
            "current_step": current_step,
            "round": round,
            "retry_count": retry_count,
            "awaiting_reason": awaiting_reason,
            "steps": steps_json,
        });
        let rendered = serde_json::to_string_pretty(&payload)?;
        write_stdout_line(ctx, &rendered)?;
    } else {
        write_stdout_line(
            ctx,
            &format!(
                "Phase: {} | current_step: {current_step} | round: {round} | retries: {retry_count}",
                format_engine_phase(phase)
            ),
        )?;
        if let Some(reason) = &awaiting_reason {
            write_stdout_line(ctx, &format!("Awaiting operator: {reason}"))?;
        }
        for (step, status) in plan.steps.iter().zip(statuses.iter()) {
            let prefix = if step.kind == StepKind::User {
                "[USER] "
            } else {
                ""
            };
            write_stdout_line(
                ctx,
                &format!("[{}] {prefix}{}", format_step_status(*status), step.title),
            )?;
        }
    }
    Ok(0)
}

async fn follow_logs_until<F>(
    follower: &mut LogFollower,
    ctx: &mut CliContext,
    poll_interval: Duration,
    shutdown: F,
) -> Result<u8>
where
    F: std::future::Future<Output = ()>,
{
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            biased;
            () = &mut shutdown => {
                return Ok(130);
            }
            () = tokio::time::sleep(poll_interval) => {
                for line in follower.poll()? {
                    write_stdout_line(ctx, &line)?;
                }
            }
        }
    }
}

async fn dispatch_logs(
    tail: Option<usize>,
    follow: bool,
    project: &Path,
    ctx: &mut CliContext,
) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    let _ = store.load_project()?;
    let log_dir = store.orrery_dir().join("logs");
    let limit = tail.unwrap_or(usize::MAX);
    let lines = tail_log(&log_dir, limit)?;
    let mut follower = if follow {
        Some(LogFollower::new(&log_dir)?)
    } else {
        None
    };
    for line in &lines {
        write_stdout_line(ctx, line)?;
    }
    if let Some(ref mut follower) = follower {
        return follow_logs_until(
            follower,
            ctx,
            Duration::from_millis(500),
            wait_for_shutdown_signal(),
        )
        .await;
    }
    Ok(0)
}

fn resolve_lifecycle_file(store: &ConfigStore, path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        let canonical_root =
            std::fs::canonicalize(store.project_root()).map_err(|source| Error::Io {
                path: store.project_root().to_path_buf(),
                source,
            })?;
        let rel = if let Ok(r) = path.strip_prefix(&canonical_root) {
            r.to_path_buf()
        } else if let Ok(r) = path.strip_prefix(store.project_root()) {
            r.to_path_buf()
        } else {
            let canonical_path = std::fs::canonicalize(path).map_err(|_| Error::PathTraversal {
                path: path.to_path_buf(),
            })?;
            canonical_path
                .strip_prefix(&canonical_root)
                .map_err(|_| Error::PathTraversal {
                    path: path.to_path_buf(),
                })?
                .to_path_buf()
        };
        store.resolve_safe_path(&rel)
    } else {
        store.resolve_safe_path(path)
    }
}

fn resolve_lifecycle_plan_path(store: &ConfigStore, plan: Option<PathBuf>) -> Result<PathBuf> {
    let raw = match plan {
        Some(p) => p,
        None => store
            .load_project()
            .ok()
            .map(|cfg| cfg.plan_path)
            .unwrap_or_else(|| PathBuf::from("STEPPED_IMPLEMENTATION_PLAN.md")),
    };
    resolve_lifecycle_file(store, &raw)
}

fn resolve_lifecycle_marker(store: &ConfigStore, marker: Option<String>) -> String {
    match marker {
        Some(m) => m,
        None => store
            .load_project()
            .ok()
            .map(|cfg| cfg.step_marker)
            .filter(|m| !m.is_empty() && m != "## Step ")
            .unwrap_or_else(|| "### STEP ".to_string()),
    }
}

fn format_finding_disposition(disposition: FindingDisposition) -> &'static str {
    match disposition {
        FindingDisposition::NextPhase => "next-phase",
        FindingDisposition::Backlog => "backlog",
        FindingDisposition::Drop => "drop",
    }
}

fn parse_triage_decision(raw: &str) -> Result<FindingDecision> {
    let (card_id, disp_raw) = raw.split_once('=').ok_or_else(|| Error::Validation {
        field: "decision".into(),
        message: format!(
            "invalid triage decision '{raw}'; expected '<card_id>=<next-phase|backlog|drop>'"
        ),
    })?;
    let card_id = card_id.trim();
    if card_id.is_empty() || card_id.chars().any(char::is_whitespace) {
        return Err(Error::Validation {
            field: "decision".into(),
            message: format!("invalid card_id '{card_id}' in triage decision '{raw}'"),
        });
    }
    let disposition = match disp_raw.trim() {
        "next-phase" => FindingDisposition::NextPhase,
        "backlog" => FindingDisposition::Backlog,
        "drop" => FindingDisposition::Drop,
        other => {
            return Err(Error::Validation {
                field: "decision".into(),
                message: format!(
                    "invalid disposition '{other}' for '{card_id}'; expected 'next-phase', 'backlog', or 'drop'"
                ),
            });
        }
    };
    Ok(FindingDecision {
        card_id: card_id.to_string(),
        disposition,
    })
}

fn split_cmd_args(cmd: &[String]) -> (&str, &[String]) {
    if let Some((first, rest)) = cmd.split_first() {
        (first.as_str(), rest)
    } else {
        ("true", &[])
    }
}

fn dispatch_lifecycle_with_runner(
    cmd: LifecycleCmd,
    project: &Path,
    ctx: &mut CliContext,
    runner: &dyn CommandRunner,
) -> Result<u8> {
    let store = ConfigStore::new(project, ctx.config_home.clone())?;
    match cmd {
        LifecycleCmd::Lint { plan, json } => {
            let plan_path = resolve_lifecycle_plan_path(&store, plan)?;
            let lint = lint_plan_contract(store.project_root(), &plan_path)?;
            let audit = run_rktb_audit(store.project_root(), runner)?;
            let ok = lint.is_ok() && audit.passed;
            if json {
                let payload = serde_json::json!({
                    "ok": ok,
                    "lint": lint,
                    "rktb_audit": audit,
                });
                let rendered = serde_json::to_string_pretty(&payload)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                let phase_label = lint.phase_id.as_deref().unwrap_or("(unknown)");
                write_stdout_line(
                    ctx,
                    &format!(
                        "Phase: {phase_label} (agent_steps={}, user_steps={}, max_deferred_steps={})",
                        lint.agent_steps,
                        lint.user_steps,
                        lint.max_deferred_limit()
                    ),
                )?;
                if lint.is_ok() {
                    write_stdout_line(ctx, "Plan contract lint: OK")?;
                } else {
                    write_stdout_line(
                        ctx,
                        &format!(
                            "Plan contract lint: FAILED ({} diagnostic(s))",
                            lint.diagnostics.len()
                        ),
                    )?;
                    for diag in &lint.diagnostics {
                        match &diag.step_id {
                            Some(step_id) => write_stdout_line(
                                ctx,
                                &format!("  [{}] STEP {}: {}", diag.code, step_id, diag.message),
                            )?,
                            None => write_stdout_line(
                                ctx,
                                &format!("  [{}] {}", diag.code, diag.message),
                            )?,
                        }
                    }
                }
                if audit.skipped {
                    write_stdout_line(ctx, "rktb audit: skipped (no .rocket/)")?;
                } else if audit.passed {
                    write_stdout_line(ctx, "rktb audit: OK")?;
                } else {
                    write_stdout_line(
                        ctx,
                        &format!(
                            "rktb audit: FAILED (exit {}, errors={}, hierarchy_drift={})",
                            audit.exit_code, audit.has_errors, audit.has_hierarchy_drift
                        ),
                    )?;
                    if !audit.output.trim().is_empty() {
                        write_stdout_line(ctx, audit.output.trim())?;
                    }
                }
            }
            Ok(if ok { 0 } else { 1 })
        }
        LifecycleCmd::Gate1Prepare { plan } => {
            let plan_path = resolve_lifecycle_plan_path(&store, plan)?;
            let (lint, _audit, state) = prepare_gate1(
                store.project_root(),
                &store.orrery_dir(),
                &plan_path,
                runner,
            )?;
            write_stdout_line(ctx, &format!("Phase: {}", state.phase_id))?;
            write_stdout_line(ctx, &format!("Stage: {:?}", state.stage))?;
            write_stdout_line(
                ctx,
                &format!(
                    "Steps: {} agent, {} user (max_deferred_steps={})",
                    lint.agent_steps,
                    lint.user_steps,
                    lint.max_deferred_limit()
                ),
            )?;
            for step_drops in &state.drops {
                if step_drops.drops.is_empty() {
                    write_stdout_line(ctx, &format!("STEP {} Drops: none", step_drops.step_id))?;
                } else {
                    write_stdout_line(
                        ctx,
                        &format!(
                            "STEP {} Drops: {}",
                            step_drops.step_id,
                            step_drops.drops.join("; ")
                        ),
                    )?;
                }
            }
            Ok(0)
        }
        LifecycleCmd::Gate1Approve => {
            let state = approve_gate1(&store.orrery_dir())?;
            write_stdout_line(
                ctx,
                &format!(
                    "Gate 1 approved for phase '{}' (stage: {:?}).",
                    state.phase_id, state.stage
                ),
            )?;
            Ok(0)
        }
        LifecycleCmd::Gate1Reject { reason } => {
            let state = reject_gate1(&store.orrery_dir(), &reason)?;
            write_stdout_line(
                ctx,
                &format!(
                    "Gate 1 rejected (stage: {:?}): {}",
                    state.stage,
                    state.gate1_rejection.as_deref().unwrap_or("")
                ),
            )?;
            Ok(0)
        }
        LifecycleCmd::Stage { plan, marker } => {
            let plan_path = resolve_lifecycle_plan_path(&store, plan)?;
            let step_marker = resolve_lifecycle_marker(&store, marker);
            let report = stage_phase(
                store.project_root(),
                &store.orrery_dir(),
                &plan_path,
                &step_marker,
                runner,
            )?;
            write_stdout_line(
                ctx,
                &format!(
                    "Staged phase '{}' (max_deferred_steps={}).",
                    report.phase_id, report.max_deferred_steps
                ),
            )?;
            for cmd_str in &report.commands_run {
                write_stdout_line(ctx, &format!("  ran: {cmd_str}"))?;
            }
            Ok(0)
        }
        LifecycleCmd::Status { json } => {
            let state = load_lifecycle_state(&store.orrery_dir())?;
            if json {
                let rendered = serde_json::to_string_pretty(&state)?;
                write_stdout_line(ctx, &rendered)?;
            } else {
                write_stdout_line(
                    ctx,
                    &format!(
                        "Phase: {}",
                        if state.phase_id.is_empty() {
                            "(none)"
                        } else {
                            &state.phase_id
                        }
                    ),
                )?;
                write_stdout_line(ctx, &format!("Stage: {:?}", state.stage))?;
                write_stdout_line(ctx, &format!("Gate 1 approved: {}", state.gate1_approved))?;
                if let Some(reason) = &state.gate1_rejection {
                    write_stdout_line(ctx, &format!("Gate 1 rejection: {reason}"))?;
                }
                match &state.blind_seal {
                    Some(seal) => {
                        write_stdout_line(
                            ctx,
                            &format!(
                                "Blind seal: {} (verified={}, path={})",
                                seal.seal_sha256,
                                seal.verified,
                                seal.review_path.display()
                            ),
                        )?;
                    }
                    None => write_stdout_line(ctx, "Blind seal: (none)")?,
                }
                let decided = state
                    .triage_findings
                    .iter()
                    .filter(|f| f.decision.is_some())
                    .count();
                write_stdout_line(
                    ctx,
                    &format!(
                        "Triage cards: {} total ({} decided, {} pending)",
                        state.triage_findings.len(),
                        decided,
                        state.triage_findings.len().saturating_sub(decided)
                    ),
                )?;
                if let Some(reason) = &state.last_issue_reason {
                    write_stdout_line(ctx, &format!("Last issue reason: {reason}"))?;
                }
            }
            Ok(0)
        }
        LifecycleCmd::ReviewBlind {
            review_file,
            model,
            allow_weak_override,
            cmd,
        } => {
            let review_path = resolve_lifecycle_file(&store, &review_file)?;
            let policy = RoleTierPolicy {
                allow_weak_override,
            };
            let review_cmd = split_cmd_args(&cmd);
            let seal = execute_review_blind(
                store.project_root(),
                &store.orrery_dir(),
                &review_path,
                &model,
                policy,
                review_cmd,
                runner,
            )?;
            write_stdout_line(
                ctx,
                &format!(
                    "Blind review sealed: {} (verified={}, path={})",
                    seal.seal_sha256,
                    seal.verified,
                    seal.review_path.display()
                ),
            )?;
            Ok(0)
        }
        LifecycleCmd::ReviewContract {
            model,
            allow_weak_override,
            cmd,
        } => {
            let policy = RoleTierPolicy {
                allow_weak_override,
            };
            let contract_cmd = split_cmd_args(&cmd);
            let state = execute_review_contract(
                store.project_root(),
                &store.orrery_dir(),
                &model,
                policy,
                contract_cmd,
                runner,
            )?;
            write_stdout_line(
                ctx,
                &format!(
                    "Contract review complete (stage: {:?}, triage_cards={}).",
                    state.stage,
                    state.triage_findings.len()
                ),
            )?;
            for card in &state.triage_findings {
                write_stdout_line(
                    ctx,
                    &format!(
                        "  {} [{}]: {}",
                        card.card_id,
                        format_finding_disposition(card.recommended),
                        card.title
                    ),
                )?;
            }
            Ok(0)
        }
        LifecycleCmd::Triage { decision } => {
            let decisions: Vec<FindingDecision> = decision
                .iter()
                .map(|raw| parse_triage_decision(raw))
                .collect::<Result<Vec<_>>>()?;
            let report = apply_gate2_triage(
                store.project_root(),
                &store.orrery_dir(),
                &decisions,
                runner,
            )?;
            write_stdout_line(
                ctx,
                &format!(
                    "Gate 2 triage applied: next_phase={}, backlog={}, dropped={}.",
                    report.next_phase_count, report.backlog_count, report.dropped_count
                ),
            )?;
            for cmd_str in &report.commands_run {
                write_stdout_line(ctx, &format!("  ran: {cmd_str}"))?;
            }
            Ok(0)
        }
        LifecycleCmd::PhaseIssue {
            model,
            allow_weak_override,
        } => {
            let prior = load_lifecycle_state(&store.orrery_dir())?;
            let deferred_steps: Vec<String> =
                CheckpointManager::new(store.orrery_dir().join("checkpoints"))
                    .load_state()?
                    .map(|cp| {
                        cp.step_statuses
                            .iter()
                            .enumerate()
                            .filter(|(_, status)| **status == StepStatus::Deferred)
                            .map(|(idx, _)| {
                                cp.step_ids
                                    .get(idx)
                                    .cloned()
                                    .unwrap_or_else(|| (idx + 1).to_string())
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            let policy = RoleTierPolicy {
                allow_weak_override,
            };
            let updated = resume_phase_issue(&store.orrery_dir(), &model, policy)?;
            if let Some(reason) = &prior.last_issue_reason {
                write_stdout_line(ctx, &format!("Prior issue reason: {reason}"))?;
            }
            if deferred_steps.is_empty() {
                write_stdout_line(ctx, "Deferred steps: (none)")?;
            } else {
                write_stdout_line(
                    ctx,
                    &format!("Deferred steps: {}", deferred_steps.join(", ")),
                )?;
            }
            write_stdout_line(
                ctx,
                &format!("Phase-issue resolved; stage is now {:?}.", updated.stage),
            )?;
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use orrery_core::checkpoint::AgentReport;
    use orrery_core::config::{
        ConfigStore, ExecutionMode, HookConfig, HookFailure, ValidationMode,
    };
    use orrery_core::docker::{MockContainerBackend, MockInferenceControl};
    use orrery_core::engine::DriverSet;
    use orrery_core::llm::{AgentDriver, MockAgentDriver};
    use orrery_core::mcp::{McpTransport, MockMcpConnector, MockMcpTransport};
    use orrery_core::security::{InMemorySecretStore, LazySecretStore};
    use tempfile::TempDir;

    use super::*;
    use crate::args::{
        HookEventArg, HookFailureArg, InferenceModeArg, ModeArg, MountArg, RoleKindArg,
    };

    #[derive(Clone, Default)]
    struct SharedVec(Arc<Mutex<Vec<u8>>>);

    impl SharedVec {
        fn as_string(&self) -> String {
            let guard = self.0.lock().expect("buffer lock");
            String::from_utf8_lossy(&guard).into_owned()
        }

        fn clear(&self) {
            self.0.lock().expect("buffer lock").clear();
        }
    }

    impl Write for SharedVec {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("buffer lock").write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.0.lock().expect("buffer lock").flush()
        }
    }

    fn test_ctx() -> (CliContext, SharedVec, SharedVec) {
        let out = SharedVec::default();
        let err = SharedVec::default();
        let secrets = Arc::new(InMemorySecretStore::new());
        let ctx = CliContext {
            out: Box::new(out.clone()),
            err: Box::new(err.clone()),
            secrets,
            read_secret: Box::new(|| Ok(String::new())),
            make_backends: Box::new(|_root: &Path, _config_home: Option<&Path>| {
                Err(Error::Validation {
                    field: "backends".into(),
                    message: "unexpected backends call in Step 34 test".into(),
                })
            }),
            make_mcp_connector: Box::new(|_root: &Path| {
                Err(Error::Validation {
                    field: "mcp".into(),
                    message: "unexpected mcp connector call in test".into(),
                })
            }),
            config_home: Some(test_config_home()),
        };
        (ctx, out, err)
    }

    /// Global-catalog base for tests: a per-process path that is never created,
    /// so every load sees an empty global catalog instead of `~/.config/orrery`.
    fn test_config_home() -> PathBuf {
        std::env::temp_dir().join(format!("orrery-cli-test-xdg-{}", std::process::id()))
    }

    #[tokio::test]
    async fn init_creates_layout_and_template() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        let code = dispatch(
            Command::Init {
                path: None,
                name: Some("demo-app".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init should succeed");
        assert_eq!(code, 0);
        assert!(out.as_string().contains("demo-app"));

        let orrery_dir = dir.path().join(".orrery");
        for sub in ["roles", "agents", "mcp", "checkpoints", "agent_io", "logs"] {
            assert!(orrery_dir.join(sub).is_dir(), "missing subdir {sub}");
        }
        for role_id in ["orchestrator", "coder", "validator"] {
            assert!(
                orrery_dir
                    .join("roles")
                    .join(format!("{role_id}.toml"))
                    .is_file(),
                "missing role toml {role_id}"
            );
            assert!(
                orrery_dir
                    .join("roles")
                    .join(format!("{role_id}.md"))
                    .is_file(),
                "missing role md {role_id}"
            );
        }

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(cfg.project_name, "demo-app");
        assert_eq!(cfg.stages.len(), 3);
        assert_eq!(cfg.stages[0].role_id, "orchestrator");
        assert_eq!(cfg.stages[1].role_id, "coder");
        assert_eq!(cfg.stages[2].role_id, "validator");
        assert_eq!(cfg.execution_mode, ExecutionMode::Run);
        assert_eq!(cfg.validation_mode, ValidationMode::Auto);

        // Also test init with explicit path and default name derived from directory.
        let sub_dir = dir.path().join("nested-proj");
        std::fs::create_dir_all(&sub_dir).expect("create nested dir");
        let code2 = dispatch(
            Command::Init {
                path: Some(sub_dir.clone()),
                name: None,
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init nested should succeed");
        assert_eq!(code2, 0);
        let nested_store =
            ConfigStore::new(&sub_dir, Some(test_config_home())).expect("nested store");
        let nested_cfg = nested_store.load_project().expect("load nested project");
        assert_eq!(nested_cfg.project_name, "nested-proj");
    }

    #[tokio::test]
    async fn ingest_sets_plan_and_prints_steps() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("ingest-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");
        out.clear();

        let plan_path = dir.path().join("roadmap.md");
        std::fs::write(
            &plan_path,
            "# Roadmap\n### Phase 1: Setup\ndo setup\n### Phase 2: Build\ndo build\n",
        )
        .expect("write plan");

        let code = dispatch(
            Command::Ingest {
                md_file: PathBuf::from("roadmap.md"),
                marker: Some("### Phase ".to_string()),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("ingest should succeed");
        assert_eq!(code, 0);

        let printed = out.as_string();
        assert!(printed.contains("1: Setup"), "got: {printed}");
        assert!(printed.contains("2: Build"), "got: {printed}");
        assert!(!printed.contains("Step 1: 1:"), "got: {printed}");

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(cfg.plan_path, PathBuf::from("roadmap.md"));
        assert_eq!(cfg.step_marker, "### Phase ");
    }

    #[tokio::test]
    async fn ingest_bad_plan_exits_1() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("bad-plan-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        std::fs::write(dir.path().join("bad.md"), "just preamble without steps\n")
            .expect("write bad plan");

        let err = dispatch(
            Command::Ingest {
                md_file: PathBuf::from("bad.md"),
                marker: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("bad plan must error");
        assert_eq!(exit_code_for(&err), 1);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(
            cfg.plan_path,
            PathBuf::from("STEPPED_IMPLEMENTATION_PLAN.md")
        );
    }

    #[tokio::test]
    async fn workflow_show_json_shape() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("show-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");
        out.clear();

        let code = dispatch(
            Command::Workflow {
                command: WorkflowCmd::Show { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("workflow show --json");
        assert_eq!(code, 0);

        let val: serde_json::Value =
            serde_json::from_str(&out.as_string()).expect("valid json output");
        assert_eq!(val["validation_mode"], "Agents");
        let stages = val["stages"].as_array().expect("stages array");
        assert_eq!(stages.len(), 3);
        assert_eq!(
            stages[0],
            serde_json::json!({"index": 0, "role_id": "orchestrator", "agent_ids": []})
        );
        assert_eq!(
            stages[1],
            serde_json::json!({"index": 1, "role_id": "coder", "agent_ids": []})
        );
        assert_eq!(
            stages[2],
            serde_json::json!({"index": 2, "role_id": "validator", "agent_ids": []})
        );
        assert_eq!(val["warnings"], serde_json::json!([]));

        // Also check plain-text show and warning emission when no validator stage is present.
        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Stages { count: 2 },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("shrink stages to 2");
        out.clear();

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Show { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("workflow show --json with warning");
        let val_warn: serde_json::Value =
            serde_json::from_str(&out.as_string()).expect("valid json");
        assert_eq!(val_warn["validation_mode"], "GateAndOperator");
        assert_eq!(
            val_warn["warnings"]
                .as_array()
                .expect("warnings array")
                .len(),
            1
        );

        out.clear();
        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Show { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("workflow show text");
        let text = out.as_string();
        assert!(text.contains("Validation mode: gate-and-operator"));
        assert!(text.contains("Stage 0: role=orchestrator"));
        assert!(text.contains("Warning:"));
    }

    #[tokio::test]
    async fn workflow_stages_grows_and_shrinks() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("stages-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let code_grow = dispatch(
            Command::Workflow {
                command: WorkflowCmd::Stages { count: 5 },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("grow stages");
        assert_eq!(code_grow, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(cfg.stages.len(), 5);
        assert_eq!(cfg.stages[3].role_id, "coder");
        assert_eq!(cfg.stages[4].role_id, "coder");

        let code_shrink = dispatch(
            Command::Workflow {
                command: WorkflowCmd::Stages { count: 2 },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("shrink stages");
        assert_eq!(code_shrink, 0);

        let cfg2 = store.load_project().expect("load_project");
        assert_eq!(cfg2.stages.len(), 2);
        assert_eq!(cfg2.stages[0].role_id, "orchestrator");
        assert_eq!(cfg2.stages[1].role_id, "coder");
    }

    #[tokio::test]
    async fn workflow_set_role_assign_unassign_clear() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("edit-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::SetRole {
                    stage: 2,
                    role_id: "coder".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("set-role");

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Assign {
                    stage: 1,
                    agent_id: "coder-a".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("assign a");

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Assign {
                    stage: 1,
                    agent_id: "coder-b".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("assign b");

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(cfg.stages[2].role_id, "coder");
        assert_eq!(
            cfg.stages[1].agent_ids,
            vec!["coder-a".to_string(), "coder-b".to_string()]
        );

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Unassign {
                    stage: 1,
                    agent_id: "coder-a".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("unassign a");

        let cfg2 = store.load_project().expect("load_project");
        assert_eq!(cfg2.stages[1].agent_ids, vec!["coder-b".to_string()]);

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Clear { stage: 1 },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("clear stage 1");

        let cfg3 = store.load_project().expect("load_project");
        assert!(cfg3.stages[1].agent_ids.is_empty());
    }

    #[tokio::test]
    async fn workflow_invalid_edit_exits_1() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("invalid-edit-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let err = dispatch(
            Command::Workflow {
                command: WorkflowCmd::SetRole {
                    stage: 2,
                    role_id: "orchestrator".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("orchestrator on stage 2 must fail");
        assert_eq!(exit_code_for(&err), 1);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(cfg.stages[2].role_id, "validator");
    }

    #[tokio::test]
    async fn workflow_mode_loop_with_cycles() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("mode-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let code = dispatch(
            Command::Workflow {
                command: WorkflowCmd::Mode {
                    mode: ModeArg::Loop,
                    cycles: Some(4),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("set loop mode");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(cfg.execution_mode, ExecutionMode::Loop);
        assert_eq!(cfg.cycle_count, 4);

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Mode {
                    mode: ModeArg::Run,
                    cycles: None,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("set run mode");

        let cfg2 = store.load_project().expect("load_project");
        assert_eq!(cfg2.execution_mode, ExecutionMode::Run);
        assert_eq!(cfg2.cycle_count, 4);
    }

    #[tokio::test]
    async fn gate_set_and_clear() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("gate-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let code_set = dispatch(
            Command::Gate {
                command: GateCmd::Set {
                    tools: vec!["fs:test".to_string(), "fs:lint".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate set");
        assert_eq!(code_set, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(
            cfg.gate_tools,
            vec!["fs:test".to_string(), "fs:lint".to_string()]
        );

        let code_clear = dispatch(
            Command::Gate {
                command: GateCmd::Clear,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate clear");
        assert_eq!(code_clear, 0);

        let cfg2 = store.load_project().expect("load_project");
        assert!(cfg2.gate_tools.is_empty());
    }

    #[tokio::test]
    async fn hook_set_and_clear() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("hook-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let code_set = dispatch(
            Command::Hook {
                command: HookCmd::Set {
                    event: HookEventArg::Start,
                    tool: "fs:notify".to_string(),
                    on_failure: HookFailureArg::Warn,
                    args: None,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("hook set");
        assert_eq!(code_set, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(
            cfg.hooks.on_step_start,
            Some(HookConfig {
                tool: "fs:notify".to_string(),
                on_failure: HookFailure::Warn,
                args: Default::default(),
            })
        );

        let code_clear = dispatch(
            Command::Hook {
                command: HookCmd::Clear {
                    event: HookEventArg::Start,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("hook clear");
        assert_eq!(code_clear, 0);

        let cfg2 = store.load_project().expect("load_project");
        assert!(cfg2.hooks.on_step_start.is_none());

        assert_eq!(exit_code_for(&Error::Interrupted), 130);
    }

    #[tokio::test]
    async fn hook_set_with_args_saves_them() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("hook-args-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let code = dispatch(
            Command::Hook {
                command: HookCmd::Set {
                    event: HookEventArg::Pass,
                    tool: "neb:git_commit_documented".to_string(),
                    on_failure: HookFailureArg::Halt,
                    args: Some(r#"{"summary":"orrery step pass","dry_run":false}"#.to_string()),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("hook set with args");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(
            cfg.hooks.on_step_pass.expect("on_step_pass").args,
            serde_json::json!({"summary": "orrery step pass", "dry_run": false})
                .as_object()
                .expect("object")
                .clone()
        );
    }

    #[tokio::test]
    async fn hook_set_rejects_bad_args() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("hook-bad-args-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let err_reserved = dispatch(
            Command::Hook {
                command: HookCmd::Set {
                    event: HookEventArg::Pass,
                    tool: "neb:git_commit_documented".to_string(),
                    on_failure: HookFailureArg::Halt,
                    args: Some(r#"{"orrery":{}}"#.to_string()),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("reserved key must fail");
        match err_reserved {
            Error::Validation { field, .. } => assert_eq!(field, "hooks.on_step_pass.args"),
            other => panic!("expected Error::Validation, got {other:?}"),
        }

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert!(cfg.hooks.on_step_pass.is_none());

        let err_non_obj = dispatch(
            Command::Hook {
                command: HookCmd::Set {
                    event: HookEventArg::Pass,
                    tool: "neb:git_commit_documented".to_string(),
                    on_failure: HookFailureArg::Halt,
                    args: Some("[1]".to_string()),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("non-object JSON must fail");
        match err_non_obj {
            Error::Validation { field, .. } => assert_eq!(field, "--args"),
            other => panic!("expected Error::Validation, got {other:?}"),
        }

        let err_bad_json = dispatch(
            Command::Hook {
                command: HookCmd::Set {
                    event: HookEventArg::Pass,
                    tool: "neb:git_commit_documented".to_string(),
                    on_failure: HookFailureArg::Halt,
                    args: Some("{bad".to_string()),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("unparsable JSON must fail");
        match err_bad_json {
            Error::Validation { field, .. } => assert_eq!(field, "--args"),
            other => panic!("expected Error::Validation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn gate_args_set_replace_and_clear() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("gate-args-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Gate {
                command: GateCmd::Set {
                    tools: vec!["fs:test".to_string(), "fs:lint".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate set");

        let code = dispatch(
            Command::Gate {
                command: GateCmd::Args {
                    tool: "fs:test".to_string(),
                    json: r#"{"profile":"ci"}"#.to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate args set");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(cfg.gate_args["fs:test"]["profile"], "ci");

        let err_missing = dispatch(
            Command::Gate {
                command: GateCmd::Args {
                    tool: "fs:missing".to_string(),
                    json: "{}".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("missing gate tool must fail");
        match err_missing {
            Error::Validation { field, .. } => assert_eq!(field, "gate args"),
            other => panic!("expected Error::Validation, got {other:?}"),
        }

        dispatch(
            Command::Gate {
                command: GateCmd::Args {
                    tool: "fs:test".to_string(),
                    json: "{}".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate args clear via empty object");
        let cfg = store.load_project().expect("load_project");
        assert!(cfg.gate_args.is_empty());

        dispatch(
            Command::Gate {
                command: GateCmd::Args {
                    tool: "fs:test".to_string(),
                    json: r#"{"profile":"ci"}"#.to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate args set again");

        dispatch(
            Command::Gate {
                command: GateCmd::Set {
                    tools: vec!["fs:lint".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate set drops stale gate_args");
        let cfg = store.load_project().expect("load_project");
        assert!(cfg.gate_args.is_empty());

        dispatch(
            Command::Gate {
                command: GateCmd::Args {
                    tool: "fs:lint".to_string(),
                    json: r#"{"x":1}"#.to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate args set fs:lint");

        dispatch(
            Command::Gate {
                command: GateCmd::Clear,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("gate clear");
        let cfg = store.load_project().expect("load_project");
        assert!(cfg.gate_tools.is_empty());
        assert!(cfg.gate_args.is_empty());
    }

    fn mock_mcp_connector_with_transports(
        transports: HashMap<String, Arc<dyn McpTransport>>,
    ) -> MakeMcpConnectorFn {
        Box::new(move |_root: &Path| {
            Ok(Arc::new(MockMcpConnector {
                transports: transports.clone(),
            }) as Arc<dyn McpConnector>)
        })
    }

    #[tokio::test]
    async fn agent_add_each_backend_and_list_json() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("agents-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Agent {
                command: AgentCmd::AddLocalModel {
                    id: "local-coder".to_string(),
                    name: "Local Coder".to_string(),
                    inference: "coder-14b".to_string(),
                    model: "qwen-coder".to_string(),
                    temperature: 0.2,
                    context: 32768,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add-local-model");

        dispatch(
            Command::Agent {
                command: AgentCmd::AddCli {
                    id: "cli-val".to_string(),
                    name: "CLI Validator".to_string(),
                    image: "registry.example.com/agents/cli@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string(),
                    command: vec!["agent-cli".to_string(), "run".to_string()],
                    mount: MountArg::Ro,
                    memory_mb: 4096,
                    timeout: 1800,
                    secret_env: Some("AGENT_TOKEN".to_string()),
                    keychain_service: Some("orrery.agent".to_string()),
                    keychain_account: Some("testuser".to_string()),
                    cargo_cache_dir: None,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add-cli");

        dispatch(
            Command::Agent {
                command: AgentCmd::AddCloud {
                    id: "cloud-val".to_string(),
                    name: "Cloud Validator".to_string(),
                    endpoint: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "example-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 65536,
                    keychain_service: "orrery.cloud".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add-cloud");

        out.clear();
        let code = dispatch(
            Command::Agent {
                command: AgentCmd::List { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("agent list --json");
        assert_eq!(code, 0);

        let listed: Vec<AgentConfig> =
            serde_json::from_str(&out.as_string()).expect("parse AgentConfig array");
        assert_eq!(listed.len(), 3);
        assert!(
            listed.iter().any(|a| a.agent_id == "local-coder"
                && matches!(a.backend, AgentBackend::LocalModel { .. }))
        );
        assert!(
            listed
                .iter()
                .any(|a| a.agent_id == "cli-val"
                    && matches!(a.backend, AgentBackend::AgentCli { .. }))
        );
        assert!(listed.iter().any(
            |a| a.agent_id == "cloud-val" && matches!(a.backend, AgentBackend::CloudApi { .. })
        ));

        out.clear();
        dispatch(
            Command::Agent {
                command: AgentCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("agent list plain");
        let text = out.as_string();
        assert!(text.contains("local-coder"));
        assert!(text.contains("cli-val"));
        assert!(text.contains("cloud-val"));
    }

    #[tokio::test]
    async fn agent_add_cli_prints_residual_risk() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("risk-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");
        out.clear();

        let code = dispatch(
            Command::Agent {
                command: AgentCmd::AddCli {
                    id: "cli-coder".to_string(),
                    name: "CLI Coder".to_string(),
                    image: "registry.example.com/agents/cli@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string(),
                    command: vec!["agent-cli".to_string()],
                    mount: MountArg::Rw,
                    memory_mb: 4096,
                    timeout: 1800,
                    secret_env: None,
                    keychain_service: None,
                    keychain_account: None,
                    cargo_cache_dir: None,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add-cli");
        assert_eq!(code, 0);

        let printed = out.as_string();
        assert!(
            printed.contains("Docker socket"),
            "missing Docker socket note: {printed}"
        );
        assert!(
            printed.contains(".git/hooks"),
            "missing .git/hooks note: {printed}"
        );
    }

    #[tokio::test]
    async fn agent_add_with_embedded_secret_exits_1() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("secret-reject-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let err = dispatch(
            Command::Agent {
                command: AgentCmd::AddLocalModel {
                    id: "bad-agent".to_string(),
                    name: "Bad Agent".to_string(),
                    inference: "coder-14b".to_string(),
                    model: "sk-ABCDEFGH12345678".to_string(),
                    temperature: 0.1,
                    context: 32768,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("embedded secret must fail");
        assert_eq!(exit_code_for(&err), 1);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        assert!(store.load_agents().expect("load_agents").is_empty());
    }

    #[tokio::test]
    async fn agent_show_and_remove() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("show-remove-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Agent {
                command: AgentCmd::AddCli {
                    id: "cli-agent".to_string(),
                    name: "CLI Agent".to_string(),
                    image: "registry.example.com/agents/cli:1.0.0".to_string(),
                    command: vec!["agent-cli".to_string()],
                    mount: MountArg::Ro,
                    memory_mb: 2048,
                    timeout: 600,
                    secret_env: None,
                    keychain_service: None,
                    keychain_account: None,
                    cargo_cache_dir: None,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add-cli");
        out.clear();

        let code = dispatch(
            Command::Agent {
                command: AgentCmd::Show {
                    id: "cli-agent".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("agent show");
        assert_eq!(code, 0);
        let shown = out.as_string();
        assert!(shown.contains("cli-agent"), "got: {shown}");
        assert!(
            shown.contains("MCP gatekeeper") && shown.contains("workspace_mount"),
            "missing guardrail note: {shown}"
        );

        let rm_code = dispatch(
            Command::Agent {
                command: AgentCmd::Remove {
                    id: "cli-agent".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("agent remove");
        assert_eq!(rm_code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        assert!(store.load_agents().expect("load_agents").is_empty());

        let missing_err = dispatch(
            Command::Agent {
                command: AgentCmd::Show {
                    id: "cli-agent".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("show removed agent must fail");
        assert_eq!(exit_code_for(&missing_err), 1);
    }

    #[tokio::test]
    async fn inference_add_defaults_external_single() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("inf-defaults-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let code = dispatch(
            Command::Inference {
                command: InferenceCmd::Add {
                    id: "ext-model".to_string(),
                    endpoint: "http://192.0.2.10:8080".to_string(),
                    mode: InferenceModeArg::Single,
                    container: None,
                    compose: None,
                    service: None,
                    no_unload: false,
                    startup_timeout: 300,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference add defaults");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let list = store.load_inference().expect("load_inference");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].inference_id, "ext-model");
        assert_eq!(list[0].mode, InferenceMode::Single);
        assert_eq!(list[0].lifecycle, InferenceLifecycle::External);
        assert!(list[0].unload_after_stage);
        assert_eq!(list[0].startup_timeout_secs, 300);
    }

    #[tokio::test]
    async fn inference_add_container_and_compose() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("inf-lifecycle-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Inference {
                command: InferenceCmd::Add {
                    id: "coder-container".to_string(),
                    endpoint: "http://192.0.2.11:8080".to_string(),
                    mode: InferenceModeArg::Single,
                    container: Some("llama-coder-14b".to_string()),
                    compose: None,
                    service: None,
                    no_unload: false,
                    startup_timeout: 300,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference add container");

        let compose_rel = PathBuf::from("docker-models/router/compose.yaml");
        let compose_disk = dir.path().join(".orrery").join(&compose_rel);
        std::fs::create_dir_all(compose_disk.parent().expect("parent")).expect("mkdirs");
        std::fs::write(&compose_disk, "services:\n  llama:\n    image: app:1.0\n")
            .expect("write compose");

        dispatch(
            Command::Inference {
                command: InferenceCmd::Add {
                    id: "router-compose".to_string(),
                    endpoint: "http://192.0.2.12:8080".to_string(),
                    mode: InferenceModeArg::Router,
                    container: None,
                    compose: Some(compose_rel.clone()),
                    service: Some("llama".to_string()),
                    no_unload: true,
                    startup_timeout: 120,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference add compose");

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let raw_project = store.load_project().expect("load_project");
        assert_eq!(raw_project.inference.len(), 2);
        assert_eq!(
            raw_project.inference[0].lifecycle,
            InferenceLifecycle::Container {
                name: "llama-coder-14b".to_string()
            }
        );
        assert_eq!(raw_project.inference[1].mode, InferenceMode::Router);
        assert!(!raw_project.inference[1].unload_after_stage);
        assert_eq!(raw_project.inference[1].startup_timeout_secs, 120);
        assert_eq!(
            raw_project.inference[1].lifecycle,
            InferenceLifecycle::Compose {
                file: compose_rel,
                service: Some("llama".to_string()),
            }
        );

        let loaded = store.load_inference().expect("load_inference");
        assert_eq!(loaded.len(), 2);
    }

    #[tokio::test]
    async fn inference_add_compose_absolute_rejected() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("inf-abs-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let abs_compose = dir.path().join(".orrery").join("compose.yaml");
        std::fs::write(&abs_compose, "services: {}\n").expect("write compose");

        let err = dispatch(
            Command::Inference {
                command: InferenceCmd::Add {
                    id: "bad-compose".to_string(),
                    endpoint: "http://192.0.2.13:8080".to_string(),
                    mode: InferenceModeArg::Single,
                    container: None,
                    compose: Some(abs_compose),
                    service: None,
                    no_unload: false,
                    startup_timeout: 300,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("absolute compose path must fail");
        assert_eq!(exit_code_for(&err), 1);

        out.clear();
        let code = dispatch(
            Command::Inference {
                command: InferenceCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference list");
        assert_eq!(code, 0);
        assert!(out.as_string().is_empty(), "got: {}", out.as_string());

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        assert!(store.load_inference().expect("load_inference").is_empty());
    }

    #[tokio::test]
    async fn inference_list_remove() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("inf-list-rm-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Inference {
                command: InferenceCmd::Add {
                    id: "coder-14b".to_string(),
                    endpoint: "http://192.0.2.10:8080".to_string(),
                    mode: InferenceModeArg::Single,
                    container: None,
                    compose: None,
                    service: None,
                    no_unload: false,
                    startup_timeout: 300,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference add");
        out.clear();

        dispatch(
            Command::Inference {
                command: InferenceCmd::List { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference list --json");
        let parsed: Vec<InferenceConfig> =
            serde_json::from_str(&out.as_string()).expect("parse InferenceConfig array");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].inference_id, "coder-14b");

        out.clear();
        dispatch(
            Command::Inference {
                command: InferenceCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference list plain");
        assert!(out.as_string().contains("coder-14b"));

        let rm_code = dispatch(
            Command::Inference {
                command: InferenceCmd::Remove {
                    id: "coder-14b".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference remove");
        assert_eq!(rm_code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        assert!(store.load_inference().expect("load_inference").is_empty());
    }

    #[tokio::test]
    async fn role_add_reads_rules_file() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("role-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let rules_body = "# Reviewer Rules\n\nVerify all gates pass.\n";
        std::fs::write(dir.path().join("reviewer.md"), rules_body).expect("write reviewer.md");

        let code = dispatch(
            Command::Role {
                command: RoleCmd::Add {
                    id: "reviewer".to_string(),
                    name: "Reviewer".to_string(),
                    kind: RoleKindArg::Validator,
                    rules_file: PathBuf::from("reviewer.md"),
                    allow_tools: vec!["fs:read_file".to_string(), "git:diff".to_string()],
                    skills: Vec::new(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role add");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let loaded_rules = store.load_role_rules("reviewer").expect("load_role_rules");
        assert_eq!(loaded_rules, rules_body);

        out.clear();
        dispatch(
            Command::Role {
                command: RoleCmd::List { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role list --json");
        let roles: Vec<RoleConfig> =
            serde_json::from_str(&out.as_string()).expect("parse RoleConfig array");
        assert!(roles.iter().any(|r| r.role_id == "reviewer"
            && r.kind == RoleKind::Validator
            && r.allowed_mcp_tools == vec!["fs:read_file".to_string(), "git:diff".to_string()]));

        out.clear();
        dispatch(
            Command::Role {
                command: RoleCmd::Show {
                    id: "reviewer".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role show");
        assert!(out.as_string().contains("Verify all gates pass."));

        dispatch(
            Command::Role {
                command: RoleCmd::Remove {
                    id: "reviewer".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role remove");
        assert!(
            !store
                .load_roles()
                .expect("load_roles")
                .iter()
                .any(|r| r.role_id == "reviewer")
        );
    }

    #[tokio::test]
    async fn mcp_add_stdio_and_http_list() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        let mut transports: HashMap<String, Arc<dyn McpTransport>> = HashMap::new();
        transports.insert(
            "fs".to_string(),
            Arc::new(
                MockMcpTransport::new("fs")
                    .with_tool("read_file", serde_json::json!({}))
                    .with_tool("write_file", serde_json::json!({})),
            ),
        );
        transports.insert(
            "remote".to_string(),
            Arc::new(MockMcpTransport::new("remote").with_tool("put_file", serde_json::json!({}))),
        );
        ctx.make_mcp_connector = mock_mcp_connector_with_transports(transports);

        dispatch(
            Command::Init {
                path: None,
                name: Some("mcp-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");
        out.clear();

        let code_stdio = dispatch(
            Command::Mcp {
                command: McpCmd::AddStdio {
                    id: "fs".to_string(),
                    command: "mcp-fs".to_string(),
                    args: vec!["--stdio".to_string()],
                    write_tools: vec!["write_file:path,dest".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp add-stdio");
        assert_eq!(code_stdio, 0);
        assert!(
            out.as_string().contains("fs: 2 tools"),
            "got: {}",
            out.as_string()
        );

        out.clear();
        let code_http = dispatch(
            Command::Mcp {
                command: McpCmd::AddHttp {
                    id: "remote".to_string(),
                    endpoint: "https://mcp.example.com/v1".to_string(),
                    keychain_service: Some("orrery.mcp".to_string()),
                    keychain_account: Some("testuser".to_string()),
                    write_tools: vec!["put_file:path".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp add-http");
        assert_eq!(code_http, 0);
        assert!(
            out.as_string().contains("remote: 1 tools"),
            "got: {}",
            out.as_string()
        );

        out.clear();
        dispatch(
            Command::Mcp {
                command: McpCmd::List { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp list --json");
        let servers: Vec<McpServerConfig> =
            serde_json::from_str(&out.as_string()).expect("parse McpServerConfig array");
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].server_id, "fs");
        assert_eq!(
            servers[0].write_tools,
            vec![WriteToolSpec {
                tool: "write_file".to_string(),
                path_args: vec!["path".to_string(), "dest".to_string()],
            }]
        );
        assert_eq!(servers[1].server_id, "remote");

        out.clear();
        dispatch(
            Command::Mcp {
                command: McpCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp list plain");
        assert!(out.as_string().contains("fs:"));
        assert!(out.as_string().contains("remote:"));

        dispatch(
            Command::Mcp {
                command: McpCmd::Remove {
                    id: "remote".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp remove");
        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        assert_eq!(store.load_mcp_servers().expect("load_mcp_servers").len(), 1);
    }

    #[tokio::test]
    async fn mcp_add_unreachable_server_not_saved() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();
        ctx.make_mcp_connector = mock_mcp_connector_with_transports(HashMap::new());

        dispatch(
            Command::Init {
                path: None,
                name: Some("mcp-unreach-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let err = dispatch(
            Command::Mcp {
                command: McpCmd::AddStdio {
                    id: "unreachable".to_string(),
                    command: "mcp-unreachable".to_string(),
                    args: Vec::new(),
                    write_tools: Vec::new(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("unreachable server must fail");
        assert_eq!(exit_code_for(&err), 1);

        out.clear();
        let code = dispatch(
            Command::Mcp {
                command: McpCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp list");
        assert_eq!(code, 0);
        assert!(out.as_string().is_empty(), "got: {}", out.as_string());

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        assert!(
            store
                .load_mcp_servers()
                .expect("load_mcp_servers")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn mcp_tools_lists_mock_tools() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        let mut transports: HashMap<String, Arc<dyn McpTransport>> = HashMap::new();
        transports.insert(
            "fs".to_string(),
            Arc::new(
                MockMcpTransport::new("fs")
                    .with_tool("read_file", serde_json::json!({}))
                    .with_tool("list_dir", serde_json::json!({})),
            ),
        );
        ctx.make_mcp_connector = mock_mcp_connector_with_transports(transports);

        dispatch(
            Command::Init {
                path: None,
                name: Some("mcp-tools-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Mcp {
                command: McpCmd::AddStdio {
                    id: "fs".to_string(),
                    command: "mcp-fs".to_string(),
                    args: Vec::new(),
                    write_tools: Vec::new(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp add-stdio");
        out.clear();

        let code = dispatch(
            Command::Mcp {
                command: McpCmd::Tools {
                    id: "fs".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp tools");
        assert_eq!(code, 0);

        let listed = out.as_string();
        assert!(listed.contains("fs:read_file"), "got: {listed}");
        assert!(listed.contains("fs:list_dir"), "got: {listed}");
    }

    #[tokio::test]
    async fn secret_set_and_delete() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, err) = test_ctx();
        let raw_secret = "top-secret-token-value-98765";
        ctx.read_secret = Box::new(move || Ok(raw_secret.to_string()));

        let set_code = dispatch(
            Command::Secret {
                command: SecretCmd::Set {
                    service: "orrery.cloud".to_string(),
                    account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("secret set");
        assert_eq!(set_code, 0);

        assert!(!out.as_string().contains(raw_secret));
        assert!(!err.as_string().contains(raw_secret));

        let stored = ctx
            .secrets
            .get("orrery.cloud", "testuser")
            .expect("secret must be stored in InMemorySecretStore");
        assert_eq!(stored.len(), raw_secret.len());
        assert_eq!(format!("{stored}"), "[REDACTED]");

        let del_code = dispatch(
            Command::Secret {
                command: SecretCmd::Delete {
                    service: "orrery.cloud".to_string(),
                    account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("secret delete");
        assert_eq!(del_code, 0);
        assert!(ctx.secrets.get("orrery.cloud", "testuser").is_err());
    }

    struct KeyutilsStore(InMemorySecretStore);

    impl SecretStore for KeyutilsStore {
        fn set(&self, service: &str, account: &str, secret: &SecretValue) -> Result<()> {
            self.0.set(service, account, secret)
        }

        fn get(&self, service: &str, account: &str) -> Result<SecretValue> {
            self.0.get(service, account)
        }

        fn delete(&self, service: &str, account: &str) -> Result<()> {
            self.0.delete(service, account)
        }

        fn keyring_backend(&self) -> Option<KeyringBackend> {
            Some(KeyringBackend::Keyutils)
        }
    }

    #[tokio::test]
    async fn secret_set_keyutils_note_follows_ctx_store() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();
        ctx.read_secret = Box::new(|| Ok("top-secret-token-value-11111".to_string()));

        let first_code = dispatch(
            Command::Secret {
                command: SecretCmd::Set {
                    service: "orrery.cloud".to_string(),
                    account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("secret set with in-memory store");
        assert_eq!(first_code, 0);
        assert!(!out.as_string().contains("does not survive reboot"));

        ctx.secrets = Arc::new(KeyutilsStore(InMemorySecretStore::new()));
        let second_code = dispatch(
            Command::Secret {
                command: SecretCmd::Set {
                    service: "orrery.cloud".to_string(),
                    account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("secret set with keyutils store");
        assert_eq!(second_code, 0);
        assert!(out.as_string().contains("does not survive reboot"));
    }

    #[tokio::test]
    async fn secret_set_empty_rejected() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();
        ctx.read_secret = Box::new(|| Ok(String::new()));

        let err = dispatch(
            Command::Secret {
                command: SecretCmd::Set {
                    service: "orrery.cloud".to_string(),
                    account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("empty secret must fail");
        assert_eq!(exit_code_for(&err), 1);
        assert_eq!(err.to_string(), "invalid secret: secret value is empty");
        assert!(ctx.secrets.get("orrery.cloud", "testuser").is_err());
    }

    fn dispatch_report(target_stage: usize, target_agent_id: &str) -> AgentReport {
        AgentReport {
            status: orrery_core::checkpoint::ReportStatus::Dispatch,
            summary: format!("dispatch to stage {target_stage}"),
            target_stage: Some(target_stage),
            allocations: vec![orrery_core::checkpoint::SubtaskAllocation {
                target_agent_id: target_agent_id.to_string(),
                instructions: "execute subtask".to_string(),
                write_scope: Vec::new(),
            }],
            feedback: None,
            artifacts: Vec::new(),
        }
    }

    fn complete_report() -> AgentReport {
        AgentReport {
            status: orrery_core::checkpoint::ReportStatus::Complete,
            summary: "implementation complete".to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: None,
            artifacts: Vec::new(),
        }
    }

    fn confirmed_report() -> AgentReport {
        AgentReport {
            status: orrery_core::checkpoint::ReportStatus::Confirmed,
            summary: "validation confirmed".to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: None,
            artifacts: Vec::new(),
        }
    }

    fn step_passed_report(summary: &str) -> AgentReport {
        AgentReport {
            status: orrery_core::checkpoint::ReportStatus::StepPassed,
            summary: summary.to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: None,
            artifacts: Vec::new(),
        }
    }

    fn escalate_report(reason: &str) -> AgentReport {
        AgentReport {
            status: orrery_core::checkpoint::ReportStatus::Escalate,
            summary: "escalating to operator".to_string(),
            target_stage: None,
            allocations: Vec::new(),
            feedback: Some(reason.to_string()),
            artifacts: Vec::new(),
        }
    }

    fn push_one_step_pass(driver: &MockAgentDriver, summary: &str) {
        driver.push("orch-1", Ok(dispatch_report(1, "coder-1")));
        driver.push("coder-1", Ok(complete_report()));
        driver.push("orch-1", Ok(dispatch_report(2, "val-1")));
        driver.push("val-1", Ok(confirmed_report()));
        driver.push("orch-1", Ok(step_passed_report(summary)));
    }

    async fn setup_runnable_project(
        dir: &Path,
        plan_markdown: &str,
        chat_driver: Arc<MockAgentDriver>,
        secrets: Arc<InMemorySecretStore>,
    ) -> (CliContext, SharedVec, SharedVec) {
        let (mut ctx, out, err) = test_ctx();
        ctx.secrets = secrets.clone();
        ctx.make_backends = Box::new(move |_root: &Path, _config_home: Option<&Path>| {
            let chat: Arc<dyn AgentDriver> = chat_driver.clone();
            let cli: Arc<dyn AgentDriver> = Arc::new(MockAgentDriver::new());
            Ok(Backends {
                secrets: secrets.clone(),
                containers: Arc::new(MockContainerBackend::new()),
                inference_control: Arc::new(MockInferenceControl::new()),
                connector: Arc::new(MockMcpConnector {
                    transports: HashMap::new(),
                }),
                drivers: DriverSet { chat, cli },
            })
        });

        dispatch(
            Command::Init {
                path: None,
                name: Some("run-proj".to_string()),
                profile: None,
            },
            dir,
            &mut ctx,
        )
        .await
        .expect("init");

        std::fs::write(dir.join("STEPPED_IMPLEMENTATION_PLAN.md"), plan_markdown)
            .expect("write plan");

        dispatch(
            Command::Inference {
                command: InferenceCmd::Add {
                    id: "ext-inf".to_string(),
                    endpoint: "http://192.0.2.10:8080".to_string(),
                    mode: InferenceModeArg::Single,
                    container: None,
                    compose: None,
                    service: None,
                    no_unload: false,
                    startup_timeout: 300,
                },
            },
            dir,
            &mut ctx,
        )
        .await
        .expect("add inference");

        for (id, name) in [
            ("orch-1", "Orchestrator"),
            ("coder-1", "Coder"),
            ("val-1", "Validator"),
        ] {
            dispatch(
                Command::Agent {
                    command: AgentCmd::AddLocalModel {
                        id: id.to_string(),
                        name: name.to_string(),
                        inference: "ext-inf".to_string(),
                        model: "test-model".to_string(),
                        temperature: 0.1,
                        context: 32768,
                    },
                },
                dir,
                &mut ctx,
            )
            .await
            .expect("add agent");
        }

        for (stage, agent_id) in [(0, "orch-1"), (1, "coder-1"), (2, "val-1")] {
            dispatch(
                Command::Workflow {
                    command: WorkflowCmd::Assign {
                        stage,
                        agent_id: agent_id.to_string(),
                    },
                },
                dir,
                &mut ctx,
            )
            .await
            .expect("assign agent");
        }

        out.clear();
        err.clear();
        (ctx, out, err)
    }

    #[tokio::test]
    async fn run_mode_passes_one_step_exit_0() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        push_one_step_pass(&driver, "step 1 done");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nbody 1\n## Step 2: Second\nbody 2\n",
            driver,
            secrets,
        )
        .await;

        let code = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run should succeed");
        assert_eq!(code, 0);

        let printed = out.as_string();
        assert!(
            printed.contains("[ReportSaved] orch-1: StepPassed: step 1 done"),
            "got: {printed}"
        );

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let state = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Passed, StepStatus::Pending]
        );
    }

    #[tokio::test]
    async fn run_loop_cycles_two() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        push_one_step_pass(&driver, "step 1 done");
        push_one_step_pass(&driver, "step 2 done");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n## Step 2: Second\nb2\n## Step 3: Third\nb3\n",
            driver,
            secrets,
        )
        .await;

        let code = dispatch(
            Command::Run {
                r#loop: true,
                cycles: Some(2),
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run --loop --cycles 2");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let state = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Passed, StepStatus::Passed, StepStatus::Pending]
        );
    }

    #[tokio::test]
    async fn escalation_exits_3_then_approve_resume_completes() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        driver.push("orch-1", Ok(escalate_report("ambiguous requirement")));
        push_one_step_pass(&driver, "step 1 resolved");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) =
            setup_runnable_project(dir.path(), "## Step 1: First\nb1\n", driver, secrets).await;

        let code_esc = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run escalates");
        assert_eq!(code_esc, 3);

        let approve_code = dispatch(Command::Approve, dir.path(), &mut ctx)
            .await
            .expect("approve");
        assert_eq!(approve_code, 0);

        let resume_code = dispatch(Command::Resume, dir.path(), &mut ctx)
            .await
            .expect("resume");
        assert_eq!(resume_code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let state = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(state.step_statuses, vec![StepStatus::Passed]);
    }

    #[tokio::test]
    async fn defer_records_reason_and_resume_defers_step() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        driver.push("orch-1", Ok(escalate_report("need guidance")));
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n",
            driver.clone(),
            secrets,
        )
        .await;

        let code_esc = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run escalates");
        assert_eq!(code_esc, 3);

        let err_empty = dispatch(
            Command::Defer {
                reason: "  ".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("empty reason must fail");
        assert_eq!(exit_code_for(&err_empty), 1);

        let defer_code = dispatch(
            Command::Defer {
                reason: "re-plan at phase review".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("defer");
        assert_eq!(defer_code, 0);

        let resume_code = dispatch(Command::Resume, dir.path(), &mut ctx)
            .await
            .expect("resume");
        assert_eq!(resume_code, 4);
        let printed = out.as_string();
        assert!(
            printed.contains("Step 1 deferred: re-plan at phase review"),
            "got: {printed}"
        );
        let state = CheckpointManager::new(dir.path().join(".orrery").join("checkpoints"))
            .load_state()
            .unwrap()
            .unwrap();
        assert_eq!(state.step_statuses[0], StepStatus::Deferred);
    }

    #[tokio::test]
    async fn reject_records_feedback() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        driver.push("orch-1", Ok(escalate_report("need guidance")));
        push_one_step_pass(&driver, "completed after reject");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n",
            driver.clone(),
            secrets,
        )
        .await;

        let code_esc = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run escalates");
        assert_eq!(code_esc, 3);

        let feedback_msg = "use bounded retry backoff";
        let reject_code = dispatch(
            Command::Reject {
                feedback: feedback_msg.to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("reject");
        assert_eq!(reject_code, 0);

        let resume_code = dispatch(Command::Resume, dir.path(), &mut ctx)
            .await
            .expect("resume");
        assert_eq!(resume_code, 0);

        let invs = driver.invocations();
        let second_orch = invs
            .iter()
            .filter(|inv| inv.agent.agent_id == "orch-1")
            .nth(1)
            .expect("second orchestrator invocation");
        assert!(
            second_orch.user_prompt.contains(feedback_msg),
            "expected feedback in prompt, got: {}",
            second_orch.user_prompt
        );
    }

    #[tokio::test]
    async fn approve_without_awaiting_step_exits_1() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        push_one_step_pass(&driver, "done");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) =
            setup_runnable_project(dir.path(), "## Step 1: First\nb1\n", driver, secrets).await;

        // No checkpoint on disk yet.
        let err_no_cp = dispatch(Command::Approve, dir.path(), &mut ctx)
            .await
            .expect_err("approve without checkpoint must fail");
        assert_eq!(exit_code_for(&err_no_cp), 1);
        assert!(err_no_cp.to_string().contains("no step awaiting operator"));

        // Run step to Passed, then try approve/reject when no step is AwaitingOperator.
        dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run");

        let err_passed = dispatch(Command::Approve, dir.path(), &mut ctx)
            .await
            .expect_err("approve on passed step must fail");
        assert_eq!(exit_code_for(&err_passed), 1);

        let err_reject = dispatch(
            Command::Reject {
                feedback: "too late".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("reject on passed step must fail");
        assert_eq!(exit_code_for(&err_reject), 1);
    }

    #[tokio::test]
    async fn operator_decision_reconciles_plan_before_recording() {
        async fn run_to_awaiting(dir: &Path) -> (CliContext, SharedVec) {
            let driver = Arc::new(MockAgentDriver::new());
            driver.push("orch-1", Ok(escalate_report("need guidance")));
            let secrets = Arc::new(InMemorySecretStore::new());
            let (mut ctx, out, _err) =
                setup_runnable_project(dir, "## Step 1: First\nb1\n", driver, secrets).await;
            let code_esc = dispatch(
                Command::Run {
                    r#loop: false,
                    cycles: None,
                    step: None,
                },
                dir,
                &mut ctx,
            )
            .await
            .expect("run escalates");
            assert_eq!(code_esc, 3);
            (ctx, out)
        }

        // (a) Append a new step after the awaiting step -> Approve succeeds and persists
        // reconciled checkpoint (updated step_ids/step_statuses/plan_sha256 + operator_decision).
        let dir_a = TempDir::new().expect("tempdir a");
        let (mut ctx_a, out_a) = run_to_awaiting(dir_a.path()).await;
        let checkpoints_a =
            CheckpointManager::new(dir_a.path().join(".orrery").join("checkpoints"));
        let before_a = checkpoints_a
            .load_state()
            .expect("load_state before")
            .expect("checkpoint before");
        std::fs::write(
            dir_a.path().join("STEPPED_IMPLEMENTATION_PLAN.md"),
            "## Step 1: First\nb1\n## Step 2: Second\nb2\n",
        )
        .expect("append step 2");
        out_a.clear();
        let approve_code = dispatch(Command::Approve, dir_a.path(), &mut ctx_a)
            .await
            .expect("approve after append");
        assert_eq!(approve_code, 0);
        assert!(
            out_a
                .as_string()
                .contains("Recorded operator decision for step 1"),
            "got: {}",
            out_a.as_string()
        );
        let after_a = checkpoints_a
            .load_state()
            .expect("load_state after")
            .expect("checkpoint after");
        assert_eq!(after_a.step_ids, vec!["1".to_string(), "2".to_string()]);
        assert_eq!(
            after_a.step_statuses,
            vec![StepStatus::AwaitingOperator, StepStatus::Pending]
        );
        assert_ne!(after_a.plan_sha256, before_a.plan_sha256);
        assert_eq!(after_a.operator_decision, Some(OperatorDecision::Approve));

        // (b) Modify the awaiting step's body -> Approve fails with "step edited" without
        // recording operator_decision.
        let dir_b = TempDir::new().expect("tempdir b");
        let (mut ctx_b, _out_b) = run_to_awaiting(dir_b.path()).await;
        let checkpoints_b =
            CheckpointManager::new(dir_b.path().join(".orrery").join("checkpoints"));
        std::fs::write(
            dir_b.path().join("STEPPED_IMPLEMENTATION_PLAN.md"),
            "## Step 1: First\nb1 modified\n",
        )
        .expect("modify step 1");
        let err_b = dispatch(Command::Approve, dir_b.path(), &mut ctx_b)
            .await
            .expect_err("approve after editing awaiting step must fail");
        assert!(
            err_b.to_string().contains("step edited"),
            "expected 'step edited' error, got: {err_b}"
        );
        let state_b = checkpoints_b
            .load_state()
            .expect("load_state b")
            .expect("checkpoint b");
        assert_eq!(state_b.operator_decision, None);

        // (c) Remove the plan file -> Approve fails instead of recording a stale decision.
        let dir_c = TempDir::new().expect("tempdir c");
        let (mut ctx_c, _out_c) = run_to_awaiting(dir_c.path()).await;
        let checkpoints_c =
            CheckpointManager::new(dir_c.path().join(".orrery").join("checkpoints"));
        std::fs::remove_file(dir_c.path().join("STEPPED_IMPLEMENTATION_PLAN.md"))
            .expect("remove plan file");
        let _err_c = dispatch(Command::Approve, dir_c.path(), &mut ctx_c)
            .await
            .expect_err("approve with missing plan file must fail");
        let state_c = checkpoints_c
            .load_state()
            .expect("load_state c")
            .expect("checkpoint c");
        assert_eq!(state_c.operator_decision, None);
    }

    #[tokio::test]
    async fn reset_step_one_marks_pending() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        push_one_step_pass(&driver, "step 1 done");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n## Step 2: Second\nb2\n",
            driver,
            secrets,
        )
        .await;

        dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run");

        let reset_code = dispatch(
            Command::Reset {
                step: "1".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("reset --step 1");
        assert_eq!(reset_code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let state = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Pending, StepStatus::Pending]
        );
        assert_eq!(state.current_step_index, 0);
        assert_eq!(state.phase, EnginePhase::Idle);
    }

    #[tokio::test]
    async fn reset_without_checkpoint_creates_one() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n## Step 2: Second\nb2\n",
            driver,
            secrets,
        )
        .await;

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        assert!(checkpoints.load_state().expect("load_state").is_none());

        let code = dispatch(
            Command::Reset {
                step: "2".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("reset --step 2");
        assert_eq!(code, 0);
        assert!(
            out.as_string()
                .contains("Reset steps from step 2 to Pending")
        );

        let state = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Pending, StepStatus::Pending]
        );
    }

    #[tokio::test]
    async fn status_json_shape() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        push_one_step_pass(&driver, "step 1 done");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n## Step 2: Second\nb2\n",
            driver,
            secrets,
        )
        .await;

        // Before any run (no checkpoint on disk yet).
        let pre_code = dispatch(Command::Status { json: true }, dir.path(), &mut ctx)
            .await
            .expect("status --json before run");
        assert_eq!(pre_code, 0);
        let pre_val: serde_json::Value =
            serde_json::from_str(&out.as_string()).expect("parse pre status json");
        assert!(pre_val["run_id"].is_null());
        assert_eq!(pre_val["phase"], "Idle");
        assert_eq!(pre_val["current_step"], 1);
        assert_eq!(pre_val["round"], 0);
        assert_eq!(pre_val["retry_count"], 0);
        assert!(pre_val["awaiting_reason"].is_null());

        dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run");
        out.clear();

        let code = dispatch(Command::Status { json: true }, dir.path(), &mut ctx)
            .await
            .expect("status --json");
        assert_eq!(code, 0);

        let val: serde_json::Value =
            serde_json::from_str(&out.as_string()).expect("parse status json");
        assert!(val["run_id"].is_string());
        assert_eq!(val["phase"], "Done");
        assert_eq!(val["current_step"], 1);
        assert_eq!(val["round"], 3);
        assert_eq!(val["retry_count"], 0);
        assert!(val["awaiting_reason"].is_null());
        let steps = val["steps"].as_array().expect("steps array");
        assert_eq!(steps.len(), 2);
        assert_eq!(
            steps[0],
            serde_json::json!({"number": 1, "id": "1", "kind": "agent", "title": "1: First", "status": "Passed"})
        );
        assert_eq!(
            steps[1],
            serde_json::json!({"number": 2, "id": "2", "kind": "agent", "title": "2: Second", "status": "Pending"})
        );

        out.clear();
        let plain_code = dispatch(Command::Status { json: false }, dir.path(), &mut ctx)
            .await
            .expect("status plain");
        assert_eq!(plain_code, 0);
        let plain = out.as_string();
        assert!(plain.contains("[Passed] 1: First"), "got: {plain}");
        assert!(plain.contains("[Pending] 2: Second"), "got: {plain}");
    }

    #[tokio::test]
    async fn logs_tail_shows_redacted_lines() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        let raw_secret = "super-secret-api-token-778899";
        push_one_step_pass(&driver, &format!("done with token {raw_secret}"));

        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .set("orrery.cloud", "testuser", &SecretValue::new(raw_secret))
            .expect("store secret");

        let (mut ctx, out, _err) =
            setup_runnable_project(dir.path(), "## Step 1: First\nb1\n", driver, secrets).await;

        // Register a CloudApi agent referencing that keychain entry and assign it to an active stage
        // so build_engine queries its keychain entry and registers the secret with SecretRedactor.
        dispatch(
            Command::Agent {
                command: AgentCmd::AddCloud {
                    id: "cloud-helper".to_string(),
                    name: "Cloud Helper".to_string(),
                    endpoint: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "example-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 65536,
                    keychain_service: "orrery.cloud".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add cloud agent");

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Assign {
                    stage: 1,
                    agent_id: "cloud-helper".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("assign cloud agent to stage 1");

        dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run");
        out.clear();

        let code = dispatch(
            Command::Logs {
                tail: Some(5),
                follow: false,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("logs --tail 5");
        assert_eq!(code, 0);

        let logged = out.as_string();
        assert!(!logged.is_empty());
        assert!(!logged.contains(raw_secret), "secret leaked: {logged}");
        assert!(
            logged.contains("[REDACTED]"),
            "expected redaction: {logged}"
        );
    }

    fn cli_equivalent(a: &orrery_tui::app::AppAction) -> Option<Vec<String>> {
        use orrery_tui::app::AppAction;
        match a {
            AppAction::Run => Some(vec!["orrery".into(), "run".into()]),
            AppAction::Approve => Some(vec!["orrery".into(), "approve".into()]),
            AppAction::Reject(f) => Some(vec![
                "orrery".into(),
                "reject".into(),
                "--feedback".into(),
                f.clone(),
            ]),
            AppAction::Defer(r) => Some(vec![
                "orrery".into(),
                "defer".into(),
                "--reason".into(),
                r.clone(),
            ]),
            AppAction::IngestPlan(p) => Some(vec![
                "orrery".into(),
                "ingest".into(),
                p.to_string_lossy().into_owned(),
            ]),
            AppAction::SetMode(mode) => {
                let mode_str = match mode {
                    ExecutionMode::Run => "run",
                    ExecutionMode::Loop => "loop",
                };
                Some(vec![
                    "orrery".into(),
                    "workflow".into(),
                    "mode".into(),
                    mode_str.into(),
                ])
            }
            AppAction::SetCycles(n) => Some(vec![
                "orrery".into(),
                "workflow".into(),
                "mode".into(),
                "loop".into(),
                "--cycles".into(),
                n.to_string(),
            ]),
            AppAction::SetStageCount(n) => Some(vec![
                "orrery".into(),
                "workflow".into(),
                "stages".into(),
                n.to_string(),
            ]),
            AppAction::SetStageRole { stage, role_id } => Some(vec![
                "orrery".into(),
                "workflow".into(),
                "set-role".into(),
                stage.to_string(),
                role_id.clone(),
            ]),
            AppAction::AssignAgent { stage, agent_id } => Some(vec![
                "orrery".into(),
                "workflow".into(),
                "assign".into(),
                stage.to_string(),
                agent_id.clone(),
            ]),
            AppAction::UnassignAgent { stage, agent_id } => Some(vec![
                "orrery".into(),
                "workflow".into(),
                "unassign".into(),
                stage.to_string(),
                agent_id.clone(),
            ]),
            AppAction::SetTheme(name) => Some(vec![
                "orrery".into(),
                "config".into(),
                "set".into(),
                "theme".into(),
                name.clone(),
            ]),
            AppAction::SaveRole { role, .. } => {
                let kind_str = match role.kind {
                    RoleKind::Orchestrator => "orchestrator",
                    RoleKind::Implementer => "implementer",
                    RoleKind::Validator => "validator",
                };
                let mut argv = vec![
                    "orrery".into(),
                    "role".into(),
                    "add".into(),
                    "--id".into(),
                    role.role_id.clone(),
                    "--name".into(),
                    role.display_name.clone(),
                    "--kind".into(),
                    kind_str.into(),
                    "--rules-file".into(),
                    if role.rules_file.is_empty() {
                        format!("{}.md", role.role_id)
                    } else {
                        role.rules_file.clone()
                    },
                ];
                for tool in &role.allowed_mcp_tools {
                    argv.push("--allow-tool".into());
                    argv.push(tool.clone());
                }
                for skill in &role.skills {
                    argv.push("--skill".into());
                    argv.push(skill.clone());
                }
                Some(argv)
            }
            AppAction::RemoveRole(id) => Some(vec![
                "orrery".into(),
                "role".into(),
                "remove".into(),
                id.clone(),
            ]),
            AppAction::SaveAgent(agent) => {
                let mut argv = vec!["orrery".into(), "agent".into()];
                match &agent.backend {
                    AgentBackend::LocalModel {
                        inference_id,
                        model,
                        temperature,
                        max_context_tokens,
                    } => {
                        argv.extend([
                            "add-local-model".into(),
                            "--id".into(),
                            agent.agent_id.clone(),
                            "--name".into(),
                            agent.display_name.clone(),
                            "--inference".into(),
                            inference_id.clone(),
                            "--model".into(),
                            model.clone(),
                            "--temperature".into(),
                            temperature.to_string(),
                            "--context".into(),
                            max_context_tokens.to_string(),
                        ]);
                    }
                    AgentBackend::AgentCli {
                        image,
                        command,
                        workspace_mount,
                        memory_limit_mb,
                        timeout_secs,
                        keychain_service,
                        keychain_account,
                        secret_env,
                        cargo_cache_dir,
                    } => {
                        let mount_str = match workspace_mount {
                            WorkspaceMount::None => "none",
                            WorkspaceMount::ReadOnly => "ro",
                            WorkspaceMount::ReadWrite => "rw",
                        };
                        argv.extend([
                            "add-cli".into(),
                            "--id".into(),
                            agent.agent_id.clone(),
                            "--name".into(),
                            agent.display_name.clone(),
                            "--image".into(),
                            image.clone(),
                            "--mount".into(),
                            mount_str.into(),
                            "--memory-mb".into(),
                            memory_limit_mb.to_string(),
                            "--timeout".into(),
                            timeout_secs.to_string(),
                        ]);
                        if let Some(env) = secret_env {
                            argv.extend(["--secret-env".into(), env.clone()]);
                        }
                        if let Some(svc) = keychain_service {
                            argv.extend(["--keychain-service".into(), svc.clone()]);
                        }
                        if let Some(acct) = keychain_account {
                            argv.extend(["--keychain-account".into(), acct.clone()]);
                        }
                        if let Some(dir) = cargo_cache_dir {
                            argv.extend([
                                "--cargo-cache-dir".into(),
                                dir.to_string_lossy().into_owned(),
                            ]);
                        }
                        argv.push("--command".into());
                        argv.extend(command.iter().cloned());
                    }
                    AgentBackend::CloudApi {
                        endpoint_url,
                        model,
                        temperature,
                        max_context_tokens,
                        keychain_service,
                        keychain_account,
                    } => {
                        argv.extend([
                            "add-cloud".into(),
                            "--id".into(),
                            agent.agent_id.clone(),
                            "--name".into(),
                            agent.display_name.clone(),
                            "--endpoint".into(),
                            endpoint_url.clone(),
                            "--model".into(),
                            model.clone(),
                            "--temperature".into(),
                            temperature.to_string(),
                            "--max-context-tokens".into(),
                            max_context_tokens.to_string(),
                            "--keychain-service".into(),
                            keychain_service.clone(),
                            "--keychain-account".into(),
                            keychain_account.clone(),
                        ]);
                    }
                }
                Some(argv)
            }
            AppAction::RemoveAgent(id) => Some(vec![
                "orrery".into(),
                "agent".into(),
                "remove".into(),
                id.clone(),
            ]),
            AppAction::SaveMcpServer(server) => {
                let mut argv = vec!["orrery".into(), "mcp".into()];
                match &server.transport {
                    McpTransportConfig::Stdio { command, args } => {
                        argv.extend([
                            "add-stdio".into(),
                            "--id".into(),
                            server.server_id.clone(),
                            "--command".into(),
                            command.clone(),
                        ]);
                        for arg in args {
                            argv.extend(["--arg".into(), arg.clone()]);
                        }
                    }
                    McpTransportConfig::StreamableHttp {
                        endpoint_url,
                        keychain_service,
                        keychain_account,
                    } => {
                        argv.extend([
                            "add-http".into(),
                            "--id".into(),
                            server.server_id.clone(),
                            "--endpoint".into(),
                            endpoint_url.clone(),
                        ]);
                        if let Some(svc) = keychain_service {
                            argv.extend(["--keychain-service".into(), svc.clone()]);
                        }
                        if let Some(acct) = keychain_account {
                            argv.extend(["--keychain-account".into(), acct.clone()]);
                        }
                    }
                }
                for wt in &server.write_tools {
                    argv.extend([
                        "--write-tool".into(),
                        format!("{}:{}", wt.tool, wt.path_args.join(",")),
                    ]);
                }
                Some(argv)
            }
            AppAction::RemoveMcpServer(id) => Some(vec![
                "orrery".into(),
                "mcp".into(),
                "remove".into(),
                id.clone(),
            ]),
            AppAction::SaveInference(inf) => {
                let mode_str = match inf.mode {
                    InferenceMode::Single => "single",
                    InferenceMode::Router => "router",
                };
                let mut argv = vec![
                    "orrery".into(),
                    "inference".into(),
                    "add".into(),
                    "--id".into(),
                    inf.inference_id.clone(),
                    "--endpoint".into(),
                    inf.endpoint_url.clone(),
                    "--mode".into(),
                    mode_str.into(),
                    "--startup-timeout".into(),
                    inf.startup_timeout_secs.to_string(),
                ];
                match &inf.lifecycle {
                    InferenceLifecycle::External => {}
                    InferenceLifecycle::Container { name } => {
                        argv.extend(["--container".into(), name.clone()]);
                    }
                    InferenceLifecycle::Compose { file, service } => {
                        argv.extend(["--compose".into(), file.to_string_lossy().into_owned()]);
                        if let Some(svc) = service {
                            argv.extend(["--service".into(), svc.clone()]);
                        }
                    }
                }
                if !inf.unload_after_stage {
                    argv.push("--no-unload".into());
                }
                Some(argv)
            }
            AppAction::RemoveInference(id) => Some(vec![
                "orrery".into(),
                "inference".into(),
                "remove".into(),
                id.clone(),
            ]),
            AppAction::LifecycleLint => Some(vec![
                "orrery".into(),
                "lifecycle".into(),
                "gate1-prepare".into(),
            ]),
            AppAction::Gate1Approve => Some(vec![
                "orrery".into(),
                "lifecycle".into(),
                "gate1-approve".into(),
            ]),
            AppAction::Gate1Reject(reason) => Some(vec![
                "orrery".into(),
                "lifecycle".into(),
                "gate1-reject".into(),
                "--reason".into(),
                reason.clone(),
            ]),
            AppAction::ReviewBlind => Some(vec![
                "orrery".into(),
                "lifecycle".into(),
                "review-blind".into(),
                "--review-file".into(),
                ".phased/reviews/phase-current.md".into(),
                "--model".into(),
                orrery_core::lifecycle::DEFAULT_PLAN_REVIEW_MODEL.into(),
            ]),
            AppAction::ReviewContract => Some(vec![
                "orrery".into(),
                "lifecycle".into(),
                "review-contract".into(),
                "--model".into(),
                orrery_core::lifecycle::DEFAULT_PLAN_REVIEW_MODEL.into(),
            ]),
            AppAction::Gate2ApplyTriage(decisions) => {
                let mut argv = vec!["orrery".into(), "lifecycle".into(), "triage".into()];
                for decision in decisions {
                    let disp = match decision.disposition {
                        orrery_core::lifecycle::FindingDisposition::NextPhase => "next-phase",
                        orrery_core::lifecycle::FindingDisposition::Backlog => "backlog",
                        orrery_core::lifecycle::FindingDisposition::Drop => "drop",
                    };
                    argv.push("--decision".into());
                    argv.push(format!("{}={disp}", decision.card_id));
                }
                Some(argv)
            }
            AppAction::ResumePhaseIssue => Some(vec![
                "orrery".into(),
                "lifecycle".into(),
                "phase-issue".into(),
                "--model".into(),
                orrery_core::lifecycle::DEFAULT_PLAN_REVIEW_MODEL.into(),
            ]),
            AppAction::Interrupt
            | AppAction::SetMouseCapture(_)
            | AppAction::Quit
            | AppAction::Refresh => None,
        }
    }

    #[test]
    fn tui_action_parity() {
        use clap::Parser;
        use orrery_tui::app::AppAction;

        let actions = [
            AppAction::Run,
            AppAction::Interrupt,
            AppAction::Approve,
            AppAction::Reject("needs tests".to_string()),
            AppAction::Defer("re-plan".to_string()),
            AppAction::IngestPlan(PathBuf::from("plan.md")),
            AppAction::SetMode(ExecutionMode::Run),
            AppAction::SetMode(ExecutionMode::Loop),
            AppAction::SetCycles(3),
            AppAction::SetStageCount(4),
            AppAction::SetStageRole {
                stage: 1,
                role_id: "coder".to_string(),
            },
            AppAction::AssignAgent {
                stage: 1,
                agent_id: "coder-1".to_string(),
            },
            AppAction::UnassignAgent {
                stage: 1,
                agent_id: "coder-1".to_string(),
            },
            AppAction::SaveRole {
                role: RoleConfig {
                    role_id: "reviewer".to_string(),
                    display_name: "Reviewer".to_string(),
                    kind: RoleKind::Validator,
                    rules_file: "reviewer.md".to_string(),
                    allowed_mcp_tools: vec!["fs:read".to_string()],
                    skills: vec!["repo-rules".to_string()],
                },
                rules_markdown: "# Reviewer rules\n".to_string(),
            },
            AppAction::RemoveRole("reviewer".to_string()),
            AppAction::SaveAgent(AgentConfig {
                agent_id: "local-1".to_string(),
                display_name: "Local 1".to_string(),
                backend: AgentBackend::LocalModel {
                    inference_id: "inf".to_string(),
                    model: "qwen".to_string(),
                    temperature: 0.1,
                    max_context_tokens: 32768,
                },
            }),
            AppAction::SaveAgent(AgentConfig {
                agent_id: "cli-1".to_string(),
                display_name: "CLI 1".to_string(),
                backend: AgentBackend::AgentCli {
                    image: "example.com/cli:latest".to_string(),
                    command: vec![
                        "agent-cli".to_string(),
                        "--flag".to_string(),
                        "val".to_string(),
                    ],
                    workspace_mount: WorkspaceMount::ReadWrite,
                    memory_limit_mb: 4096,
                    timeout_secs: 900,
                    keychain_service: Some("orrery".to_string()),
                    keychain_account: Some("cli-token".to_string()),
                    secret_env: Some("CLI_TOKEN".to_string()),
                    cargo_cache_dir: Some(PathBuf::from("/tmp/orrery-cargo-cache")),
                },
            }),
            AppAction::SaveAgent(AgentConfig {
                agent_id: "cloud-1".to_string(),
                display_name: "Cloud 1".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1".to_string(),
                    model: "claude-sonnet".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 65536,
                    keychain_service: "orrery".to_string(),
                    keychain_account: "cloud-key".to_string(),
                },
            }),
            AppAction::RemoveAgent("local-1".to_string()),
            AppAction::SaveMcpServer(McpServerConfig {
                server_id: "stdio-1".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "mcp-fs".to_string(),
                    args: vec!["--root".to_string(), "/workspace".to_string()],
                },
                write_tools: vec![WriteToolSpec {
                    tool: "write_file".to_string(),
                    path_args: vec!["path".to_string()],
                }],
            }),
            AppAction::SaveMcpServer(McpServerConfig {
                server_id: "http-1".to_string(),
                transport: McpTransportConfig::StreamableHttp {
                    endpoint_url: "https://mcp.example.com/rpc".to_string(),
                    keychain_service: Some("orrery".to_string()),
                    keychain_account: Some("mcp-token".to_string()),
                },
                write_tools: vec![WriteToolSpec {
                    tool: "patch".to_string(),
                    path_args: vec!["target".to_string(), "backup".to_string()],
                }],
            }),
            AppAction::RemoveMcpServer("stdio-1".to_string()),
            AppAction::SaveInference(InferenceConfig {
                inference_id: "ext-1".to_string(),
                endpoint_url: "http://192.0.2.10:8080".to_string(),
                mode: InferenceMode::Single,
                lifecycle: InferenceLifecycle::External,
                unload_after_stage: true,
                startup_timeout_secs: 300,
            }),
            AppAction::SaveInference(InferenceConfig {
                inference_id: "ctr-1".to_string(),
                endpoint_url: "http://192.0.2.11:8080".to_string(),
                mode: InferenceMode::Router,
                lifecycle: InferenceLifecycle::Container {
                    name: "llama-srv".to_string(),
                },
                unload_after_stage: true,
                startup_timeout_secs: 180,
            }),
            AppAction::SaveInference(InferenceConfig {
                inference_id: "cmp-1".to_string(),
                endpoint_url: "http://192.0.2.12:8080".to_string(),
                mode: InferenceMode::Router,
                lifecycle: InferenceLifecycle::Compose {
                    file: PathBuf::from("compose.yml"),
                    service: Some("llm".to_string()),
                },
                unload_after_stage: false,
                startup_timeout_secs: 120,
            }),
            AppAction::RemoveInference("ext-1".to_string()),
            AppAction::SetMouseCapture(false),
            AppAction::SetTheme("solar".to_string()),
            AppAction::LifecycleLint,
            AppAction::Gate1Approve,
            AppAction::Gate1Reject("needs clearer drops".to_string()),
            AppAction::ReviewBlind,
            AppAction::ReviewContract,
            AppAction::Gate2ApplyTriage(vec![orrery_core::lifecycle::FindingDecision {
                card_id: "card-1".to_string(),
                disposition: orrery_core::lifecycle::FindingDisposition::Backlog,
            }]),
            AppAction::ResumePhaseIssue,
            AppAction::Quit,
            AppAction::Refresh,
        ];

        for action in &actions {
            match cli_equivalent(action) {
                Some(argv) => {
                    let parsed = crate::args::Cli::try_parse_from(&argv);
                    assert!(
                        parsed.is_ok(),
                        "expected {argv:?} from {action:?} to parse: {parsed:?}"
                    );
                }
                None => {
                    assert!(
                        matches!(
                            action,
                            AppAction::Interrupt
                                | AppAction::SetMouseCapture(_)
                                | AppAction::Quit
                                | AppAction::Refresh
                        ),
                        "unexpected None for {action:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn render_error_includes_source() {
        let err = Error::Io {
            path: "plan.md".into(),
            source: io::Error::new(io::ErrorKind::NotFound, "missing"),
        };
        let rendered = render_error(&err);
        assert!(rendered.contains("plan.md"), "rendered: {rendered}");
        assert!(rendered.contains("missing"), "rendered: {rendered}");
    }

    #[tokio::test]
    async fn status_before_ingest_hints_ingest() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("demo".into()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let err = dispatch(Command::Status { json: false }, dir.path(), &mut ctx)
            .await
            .expect_err("status before ingest should fail");
        match err {
            Error::Validation { field, message } => {
                assert_eq!(field, "plan_path");
                assert!(
                    message.contains("orrery ingest"),
                    "unexpected message: {message}"
                );
            }
            other => panic!("expected Error::Validation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn status_reports_edited_step() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        push_one_step_pass(&driver, "step 1 done");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n## Step 2: Second\nb2\n",
            driver,
            secrets,
        )
        .await;

        dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run");

        std::fs::write(
            dir.path().join("STEPPED_IMPLEMENTATION_PLAN.md"),
            "## Step 1: First\nb1 edited\n## Step 2: Second\nb2\n",
        )
        .expect("overwrite plan");

        let err = dispatch(Command::Status { json: false }, dir.path(), &mut ctx)
            .await
            .expect_err("status on edited passed step must fail");
        assert!(
            err.to_string().contains("step edited"),
            "expected 'step edited' in error, got: {err}"
        );
    }

    #[tokio::test]
    async fn run_prints_startup_notices() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        push_one_step_pass(&driver, "step 1 done");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) =
            setup_runnable_project(dir.path(), "## Step 1: First\nb1\n", driver, secrets).await;

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        store
            .save_mcp_server(&McpServerConfig {
                server_id: "unused".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "fake-mcp".to_string(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .expect("save unused mcp server");

        let code = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run");
        assert_eq!(code, 0);

        let stdout = out.as_string();
        assert!(
            stdout.contains("is not used by this workflow"),
            "expected unused server startup notice in stdout, got: {stdout}"
        );
    }

    #[tokio::test]
    async fn run_error_is_redacted() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        let secrets = Arc::new(InMemorySecretStore::new());
        secrets
            .set(
                "orrery.test",
                "testuser",
                &SecretValue::new("sk-test-leak-123"),
            )
            .expect("store secret");

        let (mut ctx, _out, err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n",
            driver.clone(),
            secrets,
        )
        .await;

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        store
            .save_agent(&AgentConfig {
                agent_id: "cloud-orch".to_string(),
                display_name: "Cloud Orchestrator".to_string(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "cloud-model".to_string(),
                    temperature: 0.0,
                    max_context_tokens: 8192,
                    keychain_service: "orrery.test".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            })
            .expect("save cloud-orch");
        let mut project = store.load_project().expect("load project");
        project
            .replace_agent(0, 0, "cloud-orch")
            .expect("replace stage 0 agent");
        store.save_project(&project).expect("save project");

        driver.push(
            "cloud-orch",
            Err(Error::Agent {
                agent_id: "cloud-orch".into(),
                message: "upstream echoed sk-test-leak-123".into(),
            }),
        );

        let res = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await;
        assert_eq!(res.expect("run"), 1);

        let stderr = err.as_string();
        assert!(stderr.contains("[REDACTED]"), "stderr: {stderr}");
        assert!(!stderr.contains("sk-test-leak-123"), "stderr: {stderr}");
    }

    #[tokio::test]
    async fn role_add_with_skills_saves_them() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("role-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let rules_body = "# Reviewer Rules\n\nVerify all gates pass.\n";
        std::fs::write(dir.path().join("reviewer.md"), rules_body).expect("write reviewer.md");

        let code = dispatch(
            Command::Role {
                command: RoleCmd::Add {
                    id: "reviewer".to_string(),
                    name: "Reviewer".to_string(),
                    kind: RoleKindArg::Validator,
                    rules_file: PathBuf::from("reviewer.md"),
                    allow_tools: vec!["fs:read_file".to_string(), "git:diff".to_string()],
                    skills: vec!["house-style".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role add");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let roles = store.load_roles().expect("load_roles");
        let reviewer = roles
            .iter()
            .find(|r| r.role_id == "reviewer")
            .expect("reviewer role");
        assert_eq!(reviewer.skills, vec!["house-style".to_string()]);

        let bad_res = dispatch(
            Command::Role {
                command: RoleCmd::Add {
                    id: "bad-reviewer".to_string(),
                    name: "Bad Reviewer".to_string(),
                    kind: RoleKindArg::Validator,
                    rules_file: PathBuf::from("reviewer.md"),
                    allow_tools: Vec::new(),
                    skills: vec!["../x".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await;
        assert!(
            matches!(bad_res, Err(Error::PathTraversal { .. })),
            "got: {bad_res:?}"
        );
    }

    #[tokio::test]
    async fn awaiting_operator_run_prints_reason_and_next_steps() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        driver.push("orch-1", Ok(escalate_report("ambiguous requirement")));
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) =
            setup_runnable_project(dir.path(), "## Step 1: First\nb1\n", driver, secrets).await;

        let code_esc = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run escalates");
        assert_eq!(code_esc, 3);
        let first_out = out.as_string();
        assert!(
            first_out.contains("Awaiting operator for step 1: "),
            "got: {first_out}"
        );
        assert!(
            first_out.contains(
                "Run 'orrery approve', 'orrery reject --feedback <TEXT>' or 'orrery defer --reason <TEXT>', then 'orrery resume'."
            ),
            "got: {first_out}"
        );

        out.clear();
        let code_esc_again = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run while still awaiting");
        assert_eq!(code_esc_again, 3);
        let second_out = out.as_string();
        assert!(
            second_out.contains("Awaiting operator for step 1: "),
            "got: {second_out}"
        );
    }

    #[tokio::test]
    async fn role_skills_sets_and_clears() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("role-skills-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let before_rules = store.load_role_rules("coder").expect("load_role_rules");

        let code = dispatch(
            Command::Role {
                command: RoleCmd::Skills {
                    id: "coder".to_string(),
                    names: vec!["house-style".to_string(), "repo-rules".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role skills set");
        assert_eq!(code, 0);

        let coder = store
            .load_roles()
            .expect("load_roles")
            .into_iter()
            .find(|r| r.role_id == "coder")
            .expect("coder role");
        assert_eq!(
            coder.skills,
            vec!["house-style".to_string(), "repo-rules".to_string()]
        );
        assert_eq!(
            store.load_role_rules("coder").expect("load_role_rules"),
            before_rules
        );

        let clear_code = dispatch(
            Command::Role {
                command: RoleCmd::Skills {
                    id: "coder".to_string(),
                    names: Vec::new(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role skills clear");
        assert_eq!(clear_code, 0);

        let coder_cleared = store
            .load_roles()
            .expect("load_roles")
            .into_iter()
            .find(|r| r.role_id == "coder")
            .expect("coder role");
        assert!(coder_cleared.skills.is_empty());

        let unknown_res = dispatch(
            Command::Role {
                command: RoleCmd::Skills {
                    id: "nope".to_string(),
                    names: Vec::new(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await;
        assert!(
            matches!(unknown_res, Err(Error::Validation { .. })),
            "got: {unknown_res:?}"
        );

        let bad_res = dispatch(
            Command::Role {
                command: RoleCmd::Skills {
                    id: "coder".to_string(),
                    names: vec!["../x".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await;
        assert!(
            matches!(bad_res, Err(Error::PathTraversal { .. })),
            "got: {bad_res:?}"
        );
    }

    #[tokio::test]
    async fn role_show_prints_skills() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("role-show-skills-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Role {
                command: RoleCmd::Skills {
                    id: "coder".to_string(),
                    names: vec!["house-style".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role skills set");

        out.clear();
        let code = dispatch(
            Command::Role {
                command: RoleCmd::Show {
                    id: "coder".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role show");
        assert_eq!(code, 0);
        assert!(
            out.as_string().contains("skills: house-style"),
            "got: {}",
            out.as_string()
        );
    }

    #[tokio::test]
    async fn config_set_updates_project() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("config-set-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        out.clear();
        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "validation_mode".to_string(),
                    value: "agents".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("set validation_mode");
        assert_eq!(code, 0);
        assert!(
            out.as_string().contains("Set validation_mode = agents"),
            "got: {}",
            out.as_string()
        );

        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "limits.mcp_call_timeout_secs".to_string(),
                    value: "1800".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("set limits.mcp_call_timeout_secs");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), ctx.config_home.clone()).expect("store");
        let cfg = store.load_project().expect("load_project");
        assert_eq!(cfg.validation_mode, ValidationMode::Agents);
        assert_eq!(cfg.limits.mcp_call_timeout_secs, 1800);

        let bogus_res = dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "bogus".to_string(),
                    value: "1".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await;
        assert!(
            matches!(bogus_res, Err(Error::Validation { .. })),
            "got: {bogus_res:?}"
        );

        let cfg_after = store.load_project().expect("load_project after bogus");
        assert_eq!(cfg_after.validation_mode, ValidationMode::Agents);
    }

    #[tokio::test]
    async fn config_show_text_and_json() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("config-show-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        out.clear();
        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Show { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("config show text");
        assert_eq!(code, 0);
        let text = out.as_string();
        assert!(text.contains("project: "), "got: {text}");
        assert!(text.contains("validation_mode = "), "got: {text}");
        assert!(text.contains("catalog:"), "got: {text}");
        assert!(text.contains("  role coder (project)"), "got: {text}");

        out.clear();
        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Show { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("config show json");
        assert_eq!(code, 0);
        let val: serde_json::Value = serde_json::from_str(&out.as_string()).expect("parse json");
        assert!(val["project"]["project_name"].is_string(), "got: {val}");
        let catalog = val["catalog"].as_array().expect("catalog array");
        assert!(
            catalog.contains(&serde_json::json!({
                "kind": "role",
                "id": "coder",
                "source": "project"
            })),
            "got: {catalog:?}"
        );
    }

    #[tokio::test]
    async fn profile_save_then_init_with_profile() {
        let dir_a = TempDir::new().expect("tempdir a");
        let (mut ctx, out, _err) = test_ctx();
        let xdg_dir = dir_a.path().join("xdg");
        ctx.config_home = Some(xdg_dir.clone());

        dispatch(
            Command::Init {
                path: None,
                name: Some("a".to_string()),
                profile: None,
            },
            dir_a.path(),
            &mut ctx,
        )
        .await
        .expect("init a");

        dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "validation_mode".to_string(),
                    value: "agents".to_string(),
                },
            },
            dir_a.path(),
            &mut ctx,
        )
        .await
        .expect("set validation_mode");

        dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "max_step_retries".to_string(),
                    value: "2".to_string(),
                },
            },
            dir_a.path(),
            &mut ctx,
        )
        .await
        .expect("set max_step_retries");

        dispatch(
            Command::Role {
                command: RoleCmd::Skills {
                    id: "coder".to_string(),
                    names: vec!["repo-rules".to_string()],
                },
            },
            dir_a.path(),
            &mut ctx,
        )
        .await
        .expect("set coder skills");

        out.clear();
        let save_code = dispatch(
            Command::Profile {
                command: ProfileCmd::Save {
                    name: "cloud".to_string(),
                },
            },
            dir_a.path(),
            &mut ctx,
        )
        .await
        .expect("profile save");
        assert_eq!(save_code, 0);
        assert!(
            out.as_string().contains("Saved profile 'cloud' to "),
            "got: {}",
            out.as_string()
        );
        assert!(
            xdg_dir
                .join("orrery")
                .join("profiles")
                .join("cloud.toml")
                .is_file()
        );

        let dir_b = TempDir::new().expect("tempdir b");
        out.clear();
        let init_code = dispatch(
            Command::Init {
                path: None,
                name: Some("b".to_string()),
                profile: Some("cloud".to_string()),
            },
            dir_b.path(),
            &mut ctx,
        )
        .await
        .expect("init b with profile");
        assert_eq!(init_code, 0);
        assert!(
            out.as_string().contains("Applied profile 'cloud'"),
            "got: {}",
            out.as_string()
        );

        let store_b = ConfigStore::new(dir_b.path(), ctx.config_home.clone()).expect("store b");
        let cfg_b = store_b.load_project().expect("load project b");
        assert_eq!(cfg_b.validation_mode, ValidationMode::Agents);
        assert_eq!(cfg_b.max_step_retries, 2);
        assert_eq!(cfg_b.project_name, "b");
        let coder_b = store_b
            .load_roles()
            .expect("load roles b")
            .into_iter()
            .find(|r| r.role_id == "coder")
            .expect("coder role in b");
        assert_eq!(coder_b.skills, vec!["repo-rules".to_string()]);

        let dir_c = TempDir::new().expect("tempdir c");
        let missing_res = dispatch(
            Command::Init {
                path: None,
                name: Some("c".to_string()),
                profile: Some("missing".to_string()),
            },
            dir_c.path(),
            &mut ctx,
        )
        .await;
        assert!(
            matches!(missing_res, Err(Error::Validation { .. })),
            "got: {missing_res:?}"
        );
        assert!(!dir_c.path().join(".orrery").exists());
    }

    #[tokio::test]
    async fn profile_list_json() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();
        ctx.config_home = Some(dir.path().join("xdg"));

        dispatch(
            Command::Init {
                path: None,
                name: Some("p".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        for name in ["b", "a"] {
            dispatch(
                Command::Profile {
                    command: ProfileCmd::Save {
                        name: name.to_string(),
                    },
                },
                dir.path(),
                &mut ctx,
            )
            .await
            .expect("save profile");
        }

        out.clear();
        let json_code = dispatch(
            Command::Profile {
                command: ProfileCmd::List { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("profile list json");
        assert_eq!(json_code, 0);
        let listed: Vec<String> = serde_json::from_str(&out.as_string()).expect("parse json array");
        assert_eq!(listed, vec!["a".to_string(), "b".to_string()]);

        out.clear();
        let text_code = dispatch(
            Command::Profile {
                command: ProfileCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("profile list text");
        assert_eq!(text_code, 0);
        assert_eq!(out.as_string(), "a\nb\n");
    }

    #[tokio::test]
    async fn status_seeds_completed_steps() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("seed-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let plan_md = "### Completed\n| STEP 1A | done |\n### STEP 1A: a\nA\n### STEP 1B: b\nB\n";
        std::fs::write(dir.path().join("PLAN.md"), plan_md).expect("write PLAN.md");

        dispatch(
            Command::Ingest {
                md_file: PathBuf::from("PLAN.md"),
                marker: Some("### STEP ".into()),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("ingest");

        out.clear();
        let code = dispatch(Command::Status { json: true }, dir.path(), &mut ctx)
            .await
            .expect("status --json");
        assert_eq!(code, 0);

        let val: serde_json::Value =
            serde_json::from_str(&out.as_string()).expect("parse status json");
        let steps = val["steps"].as_array().expect("steps array");
        assert_eq!(steps.len(), 2);
        assert_eq!(
            (&steps[0]["id"], &steps[0]["kind"], &steps[0]["status"]),
            (
                &serde_json::json!("1A"),
                &serde_json::json!("agent"),
                &serde_json::json!("Passed")
            )
        );
        assert_eq!(
            (&steps[1]["id"], &steps[1]["kind"], &steps[1]["status"]),
            (
                &serde_json::json!("1B"),
                &serde_json::json!("agent"),
                &serde_json::json!("Pending")
            )
        );
    }

    #[tokio::test]
    async fn mark_and_reset_take_step_ids() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("mark-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let plan_md = "### STEP 1A: a\nA\n### STEP 1B: b\nB\n";
        std::fs::write(dir.path().join("PLAN.md"), plan_md).expect("write PLAN.md");

        dispatch(
            Command::Ingest {
                md_file: PathBuf::from("PLAN.md"),
                marker: Some("### STEP ".into()),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("ingest");

        out.clear();
        let mark_code = dispatch(
            Command::Mark {
                step: "1B".to_string(),
                note: "host ok".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mark 1B");
        assert_eq!(mark_code, 0);
        assert!(
            out.as_string().contains("Marked step 1B Passed"),
            "got: {}",
            out.as_string()
        );

        let store = ConfigStore::new(dir.path(), ctx.config_home.clone()).expect("store");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let state = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Pending, StepStatus::Passed]
        );
        assert_eq!(state.operator_passes[0].note, "host ok");

        out.clear();
        let reset_code = dispatch(
            Command::Reset {
                step: "1A".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("reset 1A");
        assert_eq!(reset_code, 0);
        assert!(
            out.as_string()
                .contains("Reset steps from step 1A to Pending"),
            "got: {}",
            out.as_string()
        );

        let state_after = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(
            state_after.step_statuses,
            vec![StepStatus::Pending, StepStatus::Pending]
        );

        let bad_mark = dispatch(
            Command::Mark {
                step: "9Z".to_string(),
                note: String::new(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("mark 9Z should fail");
        match bad_mark {
            Error::Validation { field, .. } => assert_eq!(field, "step"),
            other => panic!("expected Error::Validation, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn ingest_and_status_follow_phase_queue() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("queue-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let plan_md = "### STEP 1A: First\nA\n### STEP 1B: Second\nB\n### STEP 2: Third\nC\n";
        std::fs::write(dir.path().join("PLAN.md"), plan_md).expect("write PLAN.md");
        std::fs::write(
            dir.path().join(".orrery").join("phase.toml"),
            "[[queue]]\nstep = \"2\"\nitem = \"TASK-0001\"\n[[queue]]\nuser = \"U1\"\ntitle = \"Check\"\n[[queue]]\nstep = \"1A\"\n",
        )
        .expect("write phase.toml");

        out.clear();
        let ingest_code = dispatch(
            Command::Ingest {
                md_file: PathBuf::from("PLAN.md"),
                marker: Some("### STEP ".into()),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("ingest");
        assert_eq!(ingest_code, 0);
        assert_eq!(out.as_string(), "2: Third\n[USER] U1: Check\n1A: First\n");

        out.clear();
        let json_code = dispatch(Command::Status { json: true }, dir.path(), &mut ctx)
            .await
            .expect("status --json");
        assert_eq!(json_code, 0);
        let val: serde_json::Value =
            serde_json::from_str(&out.as_string()).expect("parse status json");
        let steps = val["steps"].as_array().expect("steps array");
        let ids: Vec<&str> = steps
            .iter()
            .map(|s| s["id"].as_str().expect("id"))
            .collect();
        let kinds: Vec<&str> = steps
            .iter()
            .map(|s| s["kind"].as_str().expect("kind"))
            .collect();
        assert_eq!(ids, vec!["2", "U1", "1A"]);
        assert_eq!(kinds, vec!["agent", "user", "agent"]);
        assert_eq!(steps[0]["item_id"], "TASK-0001");

        out.clear();
        let text_code = dispatch(Command::Status { json: false }, dir.path(), &mut ctx)
            .await
            .expect("status text");
        assert_eq!(text_code, 0);
        assert!(
            out.as_string().contains("[Pending] [USER] U1: Check"),
            "got: {}",
            out.as_string()
        );
    }

    #[tokio::test]
    async fn config_show_prints_effective_limits() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("limits-show-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        out.clear();
        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Show { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("config show text");
        assert_eq!(code, 0);
        let text = out.as_string();
        assert!(text.contains("limits (effective):"), "got: {text}");
        assert!(text.contains("mcp_call_timeout_secs = "), "got: {text}");

        out.clear();
        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Show { json: true },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("config show json");
        assert_eq!(code, 0);
        let val: serde_json::Value = serde_json::from_str(&out.as_string()).expect("parse json");
        assert!(
            val["limits"]["mcp_call_timeout_secs"].is_number(),
            "got: {val}"
        );
    }

    #[tokio::test]
    async fn profile_save_warns_on_project_only_skills() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, err) = test_ctx();
        let xdg_dir = dir.path().join("xdg");
        ctx.config_home = Some(xdg_dir.clone());

        dispatch(
            Command::Init {
                path: None,
                name: Some("warn-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let project_skills = dir.path().join(".orrery").join("skills");
        std::fs::create_dir_all(&project_skills).expect("create project skills dir");
        std::fs::write(project_skills.join("repo-rules.md"), "# Repo rules\n")
            .expect("write project skill");

        dispatch(
            Command::Role {
                command: RoleCmd::Skills {
                    id: "coder".to_string(),
                    names: vec!["repo-rules".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("set coder skills");

        let code = dispatch(
            Command::Profile {
                command: ProfileCmd::Save {
                    name: "p".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("profile save project-only");
        assert_eq!(code, 0);
        assert!(
            err.as_string().contains(
                "warning: profile 'p' names skills found only in this project: repo-rules"
            ),
            "got: {}",
            err.as_string()
        );
        assert!(
            xdg_dir
                .join("orrery")
                .join("profiles")
                .join("p.toml")
                .is_file()
        );

        err.clear();
        let global_skills = xdg_dir.join("orrery").join("skills");
        std::fs::create_dir_all(&global_skills).expect("create global skills dir");
        std::fs::write(global_skills.join("repo-rules.md"), "# Global repo rules\n")
            .expect("write global skill");

        let code = dispatch(
            Command::Profile {
                command: ProfileCmd::Save {
                    name: "p".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("profile save override");
        assert_eq!(code, 0);
        assert!(
            !err.as_string().contains("warning:"),
            "got: {}",
            err.as_string()
        );
    }

    #[tokio::test]
    async fn non_secret_commands_do_not_initialize_keyring() {
        let dir = TempDir::new().expect("tempdir");
        let init_calls = Arc::new(AtomicUsize::new(0));
        let init_calls_for_store = Arc::clone(&init_calls);

        let (mut ctx, _out, _err) = test_ctx();
        ctx.secrets = Arc::new(LazySecretStore::new(move || {
            init_calls_for_store.fetch_add(1, Ordering::SeqCst);
            Ok(Arc::new(InMemorySecretStore::new()) as Arc<dyn SecretStore>)
        }));

        let code = dispatch(
            Command::Init {
                path: None,
                name: Some("lazy-keyring-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");
        assert_eq!(code, 0);

        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Show { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("config show");
        assert_eq!(code, 0);

        let code = dispatch(
            Command::Mcp {
                command: McpCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp list");
        assert_eq!(code, 0);

        let code = dispatch(
            Command::Workflow {
                command: WorkflowCmd::Show { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("workflow show");
        assert_eq!(code, 0);

        assert_eq!(init_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn mcp_add_and_tools_work_without_project_toml_or_backends() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        assert!(
            !dir.path().join(".orrery").join("project.toml").exists(),
            "test requires no .orrery/project.toml"
        );

        let mut transports: HashMap<String, Arc<dyn McpTransport>> = HashMap::new();
        transports.insert(
            "fs".to_string(),
            Arc::new(
                MockMcpTransport::new("fs")
                    .with_tool("read_file", serde_json::json!({}))
                    .with_tool("list_dir", serde_json::json!({})),
            ),
        );
        ctx.make_backends = Box::new(|_root: &Path, _config_home: Option<&Path>| {
            Err(Error::Validation {
                field: "backends".into(),
                message: "make_backends must not be called for orrery mcp".into(),
            })
        });
        ctx.make_mcp_connector = mock_mcp_connector_with_transports(transports);

        let code_add = dispatch(
            Command::Mcp {
                command: McpCmd::AddStdio {
                    id: "fs".to_string(),
                    command: "mcp-fs".to_string(),
                    args: Vec::new(),
                    write_tools: Vec::new(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp add-stdio");
        assert_eq!(code_add, 0);
        assert!(
            out.as_string().contains("fs: 2 tools"),
            "got: {}",
            out.as_string()
        );

        out.clear();
        let code_tools = dispatch(
            Command::Mcp {
                command: McpCmd::Tools {
                    id: "fs".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp tools");
        assert_eq!(code_tools, 0);
        let printed = out.as_string();
        assert!(printed.contains("fs:read_file"), "got: {printed}");
        assert!(printed.contains("fs:list_dir"), "got: {printed}");
    }

    #[tokio::test]
    async fn dispatch_run_propagates_config_home_to_make_backends() {
        let dir = TempDir::new().expect("tempdir");
        let custom_home_dir = TempDir::new().expect("custom config home");
        let custom_home = custom_home_dir.path().to_path_buf();

        let (mut ctx, _out, _err) = test_ctx();
        ctx.config_home = Some(custom_home.clone());

        let captured: Arc<Mutex<Option<Option<PathBuf>>>> = Arc::new(Mutex::new(None));
        let captured_for_backends = Arc::clone(&captured);
        ctx.make_backends = Box::new(move |_root: &Path, config_home: Option<&Path>| {
            *captured_for_backends.lock().expect("capture lock") =
                Some(config_home.map(Path::to_path_buf));
            Err(Error::Validation {
                field: "backends".into(),
                message: "stop after capturing config_home".into(),
            })
        });

        let _ = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await;

        let seen = captured
            .lock()
            .expect("capture lock")
            .clone()
            .expect("make_backends should have been called");
        assert_eq!(seen, Some(custom_home));
    }

    #[tokio::test]
    async fn logs_follow_exits_130_on_shutdown_signal() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();
        let mut follower = LogFollower::new(dir.path()).expect("follower");

        let log_path = dir.path().join(orrery_core::stream_log::LOG_FILE);
        std::fs::write(&log_path, "followed-line-from-test\n").expect("write log line");

        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let out_watch = out.clone();
        let trigger = tokio::spawn(async move {
            for _ in 0..200 {
                if out_watch.as_string().contains("followed-line-from-test") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let _ = tx.send(());
        });

        let code = follow_logs_until(&mut follower, &mut ctx, Duration::from_millis(10), async {
            let _ = rx.await;
        })
        .await
        .expect("follow_logs_until");
        trigger.await.expect("trigger task");

        assert_eq!(code, 130);
        assert!(
            out.as_string().contains("followed-line-from-test"),
            "stdout: {}",
            out.as_string()
        );
    }

    #[tokio::test]
    async fn dispatch_run_stdout_write_error_cancels_and_cleans_up() {
        struct BrokenPipeWriter;

        impl Write for BrokenPipeWriter {
            fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "broken pipe"))
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        struct RecordingShutdownTransport {
            shutdown_calls: Arc<AtomicUsize>,
        }

        impl McpTransport for RecordingShutdownTransport {
            fn list_tools<'life0, 'async_trait>(
                &'life0 self,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = Result<Vec<orrery_core::mcp::McpToolSchema>>>
                        + Send
                        + 'async_trait,
                >,
            >
            where
                'life0: 'async_trait,
                Self: 'async_trait,
            {
                Box::pin(async { Ok(Vec::new()) })
            }

            fn call_tool<'life0, 'life1, 'async_trait>(
                &'life0 self,
                _name: &'life1 str,
                _args: serde_json::Value,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = Result<serde_json::Value>>
                        + Send
                        + 'async_trait,
                >,
            >
            where
                'life0: 'async_trait,
                'life1: 'async_trait,
                Self: 'async_trait,
            {
                Box::pin(async { Ok(serde_json::json!({})) })
            }

            fn shutdown<'life0, 'async_trait>(
                &'life0 self,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<()>> + Send + 'async_trait>,
            >
            where
                'life0: 'async_trait,
                Self: 'async_trait,
            {
                let shutdown_calls = Arc::clone(&self.shutdown_calls);
                Box::pin(async move {
                    shutdown_calls.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })
            }
        }

        struct WaitingDriver;

        impl AgentDriver for WaitingDriver {
            fn run_turn<'life0, 'life1, 'life2, 'life3, 'async_trait>(
                &'life0 self,
                _inv: &'life1 orrery_core::llm::AgentInvocation,
                _mcp: &'life2 orrery_core::mcp::McpGatekeeper,
                stream: &'life3 orrery_core::stream_log::LiveStreamHub,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<AgentReport>> + Send + 'async_trait>,
            >
            where
                'life0: 'async_trait,
                'life1: 'async_trait,
                'life2: 'async_trait,
                'life3: 'async_trait,
                Self: 'async_trait,
            {
                let _ = stream.emit(StreamEvent::notice("streaming line before broken pipe"));
                Box::pin(std::future::pending())
            }
        }

        let dir = TempDir::new().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n",
            Arc::new(MockAgentDriver::new()),
            Arc::clone(&secrets),
        )
        .await;

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        store
            .save_mcp_server(&McpServerConfig {
                server_id: "test-mcp".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "mock-mcp".to_string(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .expect("save mcp server");
        let mut role = store
            .load_roles()
            .expect("load roles")
            .into_iter()
            .find(|r| r.role_id == "orchestrator")
            .expect("orchestrator role");
        role.allowed_mcp_tools.push("test-mcp:ping".to_string());
        let rules = store.load_role_rules("orchestrator").expect("load rules");
        store.save_role(&role, &rules).expect("save role");

        let shutdown_calls = Arc::new(AtomicUsize::new(0));
        let shutdown_calls_for_backends = Arc::clone(&shutdown_calls);
        let secrets_for_backends = Arc::clone(&secrets);
        ctx.make_backends = Box::new(move |_root: &Path, _config_home: Option<&Path>| {
            let mut transports: HashMap<String, Arc<dyn McpTransport>> = HashMap::new();
            transports.insert(
                "test-mcp".to_string(),
                Arc::new(RecordingShutdownTransport {
                    shutdown_calls: Arc::clone(&shutdown_calls_for_backends),
                }),
            );
            Ok(Backends {
                secrets: secrets_for_backends.clone(),
                containers: Arc::new(MockContainerBackend::new()),
                inference_control: Arc::new(MockInferenceControl::new()),
                connector: Arc::new(MockMcpConnector { transports }),
                drivers: DriverSet {
                    chat: Arc::new(WaitingDriver),
                    cli: Arc::new(MockAgentDriver::new()),
                },
            })
        });
        ctx.out = Box::new(BrokenPipeWriter);

        let err = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("stdout broken pipe should return Err");

        match err {
            Error::Io { source, .. } => assert_eq!(source.kind(), io::ErrorKind::BrokenPipe),
            other => panic!("expected Error::Io(BrokenPipe), got {other:?}"),
        }
        assert_eq!(
            shutdown_calls.load(Ordering::SeqCst),
            1,
            "MCP transport shutdown() must run before dispatch_run returns on stdout write error"
        );
    }

    #[tokio::test]
    async fn dispatch_run_redacts_pre_engine_errors() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, err) = test_ctx();
        ctx.make_backends = Box::new(|_root: &Path, _config_home: Option<&Path>| {
            Err(Error::Agent {
                agent_id: "setup".into(),
                message: "failed with sk-preengine-secret-999 and xoxb-1234567890-abcdef".into(),
            })
        });

        let code = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("pre-engine error should return Ok(exit_code)");

        assert_eq!(code, 1);
        let stderr = err.as_string();
        assert!(stderr.contains("[REDACTED]"), "stderr: {stderr}");
        assert!(
            !stderr.contains("sk-preengine-secret-999"),
            "stderr leaked sk- secret: {stderr}"
        );
        assert!(
            !stderr.contains("xoxb-1234567890-abcdef"),
            "stderr leaked xoxb- secret: {stderr}"
        );
    }

    #[tokio::test]
    async fn dispatch_run_shuts_down_mcp_on_recent_stream_write_error() {
        struct BrokenPipeWriter;

        impl Write for BrokenPipeWriter {
            fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "broken pipe"))
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        struct RecordingShutdownTransport {
            shutdown_calls: Arc<AtomicUsize>,
        }

        impl McpTransport for RecordingShutdownTransport {
            fn list_tools<'life0, 'async_trait>(
                &'life0 self,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = Result<Vec<orrery_core::mcp::McpToolSchema>>>
                        + Send
                        + 'async_trait,
                >,
            >
            where
                'life0: 'async_trait,
                Self: 'async_trait,
            {
                Box::pin(async { Ok(Vec::new()) })
            }

            fn call_tool<'life0, 'life1, 'async_trait>(
                &'life0 self,
                _name: &'life1 str,
                _args: serde_json::Value,
            ) -> std::pin::Pin<
                Box<
                    dyn std::future::Future<Output = Result<serde_json::Value>>
                        + Send
                        + 'async_trait,
                >,
            >
            where
                'life0: 'async_trait,
                'life1: 'async_trait,
                Self: 'async_trait,
            {
                Box::pin(async { Ok(serde_json::json!({})) })
            }

            fn shutdown<'life0, 'async_trait>(
                &'life0 self,
            ) -> std::pin::Pin<
                Box<dyn std::future::Future<Output = Result<()>> + Send + 'async_trait>,
            >
            where
                'life0: 'async_trait,
                Self: 'async_trait,
            {
                let shutdown_calls = Arc::clone(&self.shutdown_calls);
                Box::pin(async move {
                    shutdown_calls.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })
            }
        }

        let dir = TempDir::new().expect("tempdir");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n",
            Arc::new(MockAgentDriver::new()),
            Arc::clone(&secrets),
        )
        .await;

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        store
            .save_mcp_server(&McpServerConfig {
                server_id: "test-mcp".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "mock-mcp".to_string(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .expect("save used mcp server");
        store
            .save_mcp_server(&McpServerConfig {
                server_id: "unused-notice".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "unused-mcp".to_string(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .expect("save unused mcp server to emit startup notice");
        let mut role = store
            .load_roles()
            .expect("load roles")
            .into_iter()
            .find(|r| r.role_id == "orchestrator")
            .expect("orchestrator role");
        role.allowed_mcp_tools.push("test-mcp:ping".to_string());
        let rules = store.load_role_rules("orchestrator").expect("load rules");
        store.save_role(&role, &rules).expect("save role");

        let shutdown_calls = Arc::new(AtomicUsize::new(0));
        let shutdown_calls_for_backends = Arc::clone(&shutdown_calls);
        let secrets_for_backends = Arc::clone(&secrets);
        ctx.make_backends = Box::new(move |_root: &Path, _config_home: Option<&Path>| {
            let mut transports: HashMap<String, Arc<dyn McpTransport>> = HashMap::new();
            transports.insert(
                "test-mcp".to_string(),
                Arc::new(RecordingShutdownTransport {
                    shutdown_calls: Arc::clone(&shutdown_calls_for_backends),
                }),
            );
            Ok(Backends {
                secrets: secrets_for_backends.clone(),
                containers: Arc::new(MockContainerBackend::new()),
                inference_control: Arc::new(MockInferenceControl::new()),
                connector: Arc::new(MockMcpConnector { transports }),
                drivers: DriverSet {
                    chat: Arc::new(MockAgentDriver::new()),
                    cli: Arc::new(MockAgentDriver::new()),
                },
            })
        });
        ctx.out = Box::new(BrokenPipeWriter);

        let err = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("recent_stream stdout broken pipe should return Err");

        match err {
            Error::Io { source, .. } => assert_eq!(source.kind(), io::ErrorKind::BrokenPipe),
            other => panic!("expected Error::Io(BrokenPipe), got {other:?}"),
        }
        assert_eq!(
            shutdown_calls.load(Ordering::SeqCst),
            1,
            "MCP transport shutdown() must run when recent_stream flush fails before engine.run()"
        );
    }

    #[tokio::test]
    async fn agent_add_cloud_applies_temperature_and_context_tokens() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();
        dispatch(
            Command::Init {
                path: None,
                name: Some("cloud-demo".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let code = dispatch(
            Command::Agent {
                command: AgentCmd::AddCloud {
                    id: "cloud-custom".to_string(),
                    name: "Cloud Custom".to_string(),
                    endpoint: "https://api.example.com/v1/chat/completions".to_string(),
                    model: "example-model".to_string(),
                    temperature: 0.4,
                    max_context_tokens: 32768,
                    keychain_service: "orrery.cloud".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add-cloud");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let agent = store
            .load_agents()
            .expect("load_agents")
            .into_iter()
            .find(|a| a.agent_id == "cloud-custom")
            .expect("saved cloud-custom agent");
        match agent.backend {
            AgentBackend::CloudApi {
                temperature,
                max_context_tokens,
                ..
            } => {
                assert_eq!(temperature, 0.4);
                assert_eq!(max_context_tokens, 32768);
            }
            other => panic!("expected CloudApi backend, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn secret_cmd_rejects_empty_service_or_account() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();
        let read_calls = Arc::new(AtomicUsize::new(0));
        let read_calls_clone = Arc::clone(&read_calls);
        ctx.read_secret = Box::new(move || {
            read_calls_clone.fetch_add(1, Ordering::SeqCst);
            Ok("should-not-be-read".to_string())
        });
        ctx.secrets
            .set(
                "orrery.existing",
                "testuser",
                &SecretValue::new("existing-secret-value"),
            )
            .expect("seed secret");

        let invalid_pairs = [
            ("", "testuser"),
            ("   ", "testuser"),
            ("orrery.svc", ""),
            ("orrery.svc", " \t "),
        ];

        for (service, account) in invalid_pairs {
            let err = dispatch(
                Command::Secret {
                    command: SecretCmd::Set {
                        service: service.to_string(),
                        account: account.to_string(),
                    },
                },
                dir.path(),
                &mut ctx,
            )
            .await
            .expect_err("empty/whitespace service or account should fail Set");
            assert!(
                matches!(err, Error::Validation { .. }),
                "expected Validation error for Set({service:?}, {account:?}), got {err:?}"
            );

            let err = dispatch(
                Command::Secret {
                    command: SecretCmd::Delete {
                        service: service.to_string(),
                        account: account.to_string(),
                    },
                },
                dir.path(),
                &mut ctx,
            )
            .await
            .expect_err("empty/whitespace service or account should fail Delete");
            assert!(
                matches!(err, Error::Validation { .. }),
                "expected Validation error for Delete({service:?}, {account:?}), got {err:?}"
            );
        }

        assert_eq!(
            read_calls.load(Ordering::SeqCst),
            0,
            "read_secret must not be invoked when service/account validation fails"
        );
        assert!(
            ctx.secrets.get("orrery.existing", "testuser").is_ok(),
            "existing secret must remain untouched"
        );
        for (service, account) in invalid_pairs {
            assert!(
                ctx.secrets.get(service, account).is_err(),
                "invalid secret ({service:?}, {account:?}) must not have been stored"
            );
        }
    }

    #[tokio::test]
    async fn mark_and_reset_reconcile_edited_plan_and_operator_prints_step_id() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();
        dispatch(
            Command::Init {
                path: None,
                name: Some("reconcile-demo".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        let plan_path = dir.path().join("plan.md");
        std::fs::write(&plan_path, "## Step 1: First\nbody 1\n").expect("write initial plan");
        dispatch(
            Command::Ingest {
                md_file: PathBuf::from("plan.md"),
                marker: Some("## Step ".to_string()),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("ingest");

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let cfg = store.load_project().expect("load project");
        let initial_plan = load_cli_plan(&store, &cfg).expect("load initial plan");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        checkpoints
            .save_state(&WorkflowCheckpoint::new(&initial_plan))
            .expect("save initial checkpoint");

        // Edit the plan to add a lettered step ID after the checkpoint was created.
        std::fs::write(
            &plan_path,
            "## Step 1: First\nbody 1\n## Step 12A: Lettered\nbody 12A\n",
        )
        .expect("write edited plan");

        let code = dispatch(
            Command::Mark {
                step: "12A".to_string(),
                note: "verified".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mark 12A after plan edit");
        assert_eq!(code, 0);
        let cp = checkpoints
            .load_state()
            .expect("load after mark")
            .expect("checkpoint");
        assert_eq!(cp.step_ids, vec!["1".to_string(), "12A".to_string()]);
        assert_eq!(cp.step_statuses[1], StepStatus::Passed);

        let code = dispatch(
            Command::Reset {
                step: "12A".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("reset 12A after plan edit");
        assert_eq!(code, 0);
        let mut cp = checkpoints
            .load_state()
            .expect("load after reset")
            .expect("checkpoint");
        assert_eq!(cp.step_statuses[1], StepStatus::Pending);

        // Set step 12A to AwaitingOperator and verify operator decision prints step ID "12A".
        cp.current_step_index = 1;
        cp.step_statuses[1] = StepStatus::AwaitingOperator;
        checkpoints
            .save_state(&cp)
            .expect("save awaiting checkpoint");

        out.clear();
        let code = dispatch(Command::Approve, dir.path(), &mut ctx)
            .await
            .expect("approve 12A");
        assert_eq!(code, 0);
        let stdout = out.as_string();
        assert!(
            stdout.contains("Recorded operator decision for step 12A"),
            "expected step ID 12A in stdout, got: {stdout}"
        );
    }

    #[tokio::test]
    async fn dispatch_logs_fails_on_uninitialized_project() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();
        let err = dispatch(
            Command::Logs {
                tail: None,
                follow: false,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("logs must fail on uninitialized project");
        assert_ne!(exit_code_for(&err), 0);
    }

    #[tokio::test]
    async fn plain_text_outputs_avoid_rust_debug_syntax() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("plain-text-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");

        dispatch(
            Command::Inference {
                command: InferenceCmd::Add {
                    id: "ext-inf".to_string(),
                    endpoint: "http://127.0.0.1:8080/v1".to_string(),
                    mode: InferenceModeArg::Single,
                    container: None,
                    compose: None,
                    service: None,
                    no_unload: false,
                    startup_timeout: 30,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add external inference");

        dispatch(
            Command::Inference {
                command: InferenceCmd::Add {
                    id: "ctr-inf".to_string(),
                    endpoint: "http://127.0.0.1:8081/v1".to_string(),
                    mode: InferenceModeArg::Router,
                    container: Some("llm-box".to_string()),
                    compose: None,
                    service: None,
                    no_unload: true,
                    startup_timeout: 60,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add container inference");

        dispatch(
            Command::Agent {
                command: AgentCmd::AddLocalModel {
                    id: "local-1".to_string(),
                    name: "Local Coder".to_string(),
                    inference: "ext-inf".to_string(),
                    model: "qwen-test".to_string(),
                    temperature: 0.1,
                    context: 32768,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add local agent");

        dispatch(
            Command::Agent {
                command: AgentCmd::AddCloud {
                    id: "cloud-1".to_string(),
                    name: "Cloud Validator".to_string(),
                    endpoint: "https://api.example.com/v1".to_string(),
                    model: "gpt-test".to_string(),
                    temperature: 0.2,
                    max_context_tokens: 65536,
                    keychain_service: "orrery-test".to_string(),
                    keychain_account: "testuser".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add cloud agent");

        dispatch(
            Command::Agent {
                command: AgentCmd::AddCli {
                    id: "cli-1".to_string(),
                    name: "CLI Worker".to_string(),
                    image: "ghcr.io/example/cli:1".to_string(),
                    command: vec!["agent".to_string()],
                    mount: MountArg::Rw,
                    memory_mb: 1024,
                    timeout: 300,
                    keychain_service: None,
                    keychain_account: None,
                    secret_env: None,
                    cargo_cache_dir: None,
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add cli agent");

        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Assign {
                    stage: 0,
                    agent_id: "local-1".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("assign stage 0");

        let mut transports: HashMap<String, Arc<dyn McpTransport>> = HashMap::new();
        transports.insert(
            "stdio-srv".to_string(),
            Arc::new(MockMcpTransport::new("stdio-srv")),
        );
        transports.insert(
            "http-srv".to_string(),
            Arc::new(MockMcpTransport::new("http-srv")),
        );
        ctx.make_mcp_connector = Box::new(move |_root: &Path| {
            Ok(Arc::new(MockMcpConnector {
                transports: transports.clone(),
            }) as Arc<dyn McpConnector>)
        });

        dispatch(
            Command::Mcp {
                command: McpCmd::AddStdio {
                    id: "stdio-srv".to_string(),
                    command: "mcp-bin".to_string(),
                    args: vec![],
                    write_tools: vec![],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add stdio mcp");

        dispatch(
            Command::Mcp {
                command: McpCmd::AddHttp {
                    id: "http-srv".to_string(),
                    endpoint: "https://mcp.example.com/rpc".to_string(),
                    keychain_service: None,
                    keychain_account: None,
                    write_tools: vec![],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("add http mcp");

        let assert_no_debug = |label: &str, text: &str| {
            for forbidden in [
                "{ ",
                "[",
                "CloudApi {",
                "LocalModel {",
                "AgentCli {",
                "Stdio {",
                "StreamableHttp {",
            ] {
                assert!(
                    !text.contains(forbidden),
                    "{label} contained Rust Debug syntax '{forbidden}': {text}"
                );
            }
        };

        out.clear();
        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Show { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("workflow show");
        let wf_show = out.as_string();
        assert!(
            wf_show.contains("Validation mode: agents"),
            "got: {wf_show}"
        );
        assert!(
            wf_show.contains("Stage 0: role=orchestrator agents=local-1"),
            "got: {wf_show}"
        );
        assert_no_debug("workflow show", &wf_show);

        out.clear();
        dispatch(
            Command::Workflow {
                command: WorkflowCmd::Mode {
                    mode: ModeArg::Loop,
                    cycles: Some(2),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("workflow mode loop");
        let wf_mode = out.as_string();
        assert!(
            wf_mode.contains("Set execution mode to loop"),
            "got: {wf_mode}"
        );
        assert_no_debug("workflow mode loop", &wf_mode);

        out.clear();
        dispatch(
            Command::Agent {
                command: AgentCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("agent list");
        let agent_list = out.as_string();
        assert!(
            agent_list.contains("local-model (inference=ext-inf, model=qwen-test)"),
            "got: {agent_list}"
        );
        assert!(
            agent_list.contains("cloud-api (endpoint=https://api.example.com/v1, model=gpt-test)"),
            "got: {agent_list}"
        );
        assert!(
            agent_list.contains("agent-cli (image=ghcr.io/example/cli:1, mount=rw)"),
            "got: {agent_list}"
        );
        assert_no_debug("agent list", &agent_list);

        for (id, expected) in [
            (
                "local-1",
                "backend: local-model (inference=ext-inf, model=qwen-test)",
            ),
            (
                "cloud-1",
                "backend: cloud-api (endpoint=https://api.example.com/v1, model=gpt-test)",
            ),
            (
                "cli-1",
                "backend: agent-cli (image=ghcr.io/example/cli:1, mount=rw)",
            ),
        ] {
            out.clear();
            dispatch(
                Command::Agent {
                    command: AgentCmd::Show { id: id.to_string() },
                },
                dir.path(),
                &mut ctx,
            )
            .await
            .expect("agent show");
            let agent_show = out.as_string();
            assert!(agent_show.contains(expected), "got: {agent_show}");
            assert_no_debug(&format!("agent show {id}"), &agent_show);
        }

        out.clear();
        dispatch(
            Command::Inference {
                command: InferenceCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("inference list");
        let inf_list = out.as_string();
        assert!(
            inf_list.contains("ext-inf: http://127.0.0.1:8080/v1 (single, external)"),
            "got: {inf_list}"
        );
        assert!(
            inf_list.contains("ctr-inf: http://127.0.0.1:8081/v1 (router, container=llm-box)"),
            "got: {inf_list}"
        );
        assert_no_debug("inference list", &inf_list);

        out.clear();
        dispatch(
            Command::Role {
                command: RoleCmd::Skills {
                    id: "coder".to_string(),
                    names: vec!["rust".to_string(), "testing".to_string()],
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role skills");
        let role_skills = out.as_string();
        assert!(
            role_skills.contains("Set skills for role 'coder': rust, testing"),
            "got: {role_skills}"
        );
        assert_no_debug("role skills", &role_skills);

        out.clear();
        dispatch(
            Command::Role {
                command: RoleCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role list");
        let role_list = out.as_string();
        assert!(role_list.contains("(orchestrator)"), "got: {role_list}");
        assert!(role_list.contains("(implementer)"), "got: {role_list}");
        assert!(role_list.contains("(validator)"), "got: {role_list}");
        assert_no_debug("role list", &role_list);

        out.clear();
        dispatch(
            Command::Role {
                command: RoleCmd::Show {
                    id: "coder".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("role show");
        let role_show = out.as_string();
        assert!(role_show.contains("kind: implementer"), "got: {role_show}");
        assert!(
            role_show.contains("allowed_mcp_tools: (none)"),
            "got: {role_show}"
        );
        assert!(
            role_show.contains("skills: rust, testing"),
            "got: {role_show}"
        );
        assert_no_debug("role show", &role_show);

        out.clear();
        dispatch(
            Command::Mcp {
                command: McpCmd::List { json: false },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("mcp list");
        let mcp_list = out.as_string();
        assert!(
            mcp_list.contains("stdio-srv: stdio (mcp-bin)"),
            "got: {mcp_list}"
        );
        assert!(
            mcp_list.contains("http-srv: http (https://mcp.example.com/rpc)"),
            "got: {mcp_list}"
        );
        assert_no_debug("mcp list", &mcp_list);

        let mut ev = StreamEvent::notice("passed");
        ev.step_number = Some(1);
        ev.stage_index = Some(0);
        ev.agent_id = Some("local-1".to_string());
        ev.kind = StreamEventKind::GateResult;
        assert_eq!(format_stream_event(&ev), "[GateResult] local-1: passed");
    }

    #[tokio::test]
    async fn logs_follow_streams_appended_lines_until_stopped() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("logs-follow-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");
        out.clear();

        let log_dir = dir.path().join(".orrery").join("logs");
        let log_path = log_dir.join(orrery_core::stream_log::LOG_FILE);
        std::fs::write(&log_path, "initial-before-follow\n").expect("write initial log");

        let mut follower = LogFollower::new(&log_dir).expect("follower");

        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let out_watch = out.clone();
        let append_path = log_path.clone();
        let writer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(15)).await;
            {
                let mut file = std::fs::OpenOptions::new()
                    .append(true)
                    .open(&append_path)
                    .expect("open log for append");
                writeln!(file, "streamed-line-1").expect("append line 1");
                writeln!(file, "streamed-line-2").expect("append line 2");
                file.flush().expect("flush");
            }
            for _ in 0..200 {
                let text = out_watch.as_string();
                if text.contains("streamed-line-1") && text.contains("streamed-line-2") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let _ = tx.send(());
        });

        let code = follow_logs_until(&mut follower, &mut ctx, Duration::from_millis(10), async {
            let _ = rx.await;
        })
        .await
        .expect("follow_logs_until");
        writer.await.expect("writer task");

        assert_eq!(code, 130);
        let captured = out.as_string();
        assert!(captured.contains("streamed-line-1"), "stdout: {captured}");
        assert!(captured.contains("streamed-line-2"), "stdout: {captured}");
        assert!(
            !captured.contains("initial-before-follow"),
            "follower should only emit lines appended after start: {captured}"
        );
    }

    #[tokio::test]
    async fn dispatch_run_step_starts_at_requested_step() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        push_one_step_pass(&driver, "step 2 done");
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nbody 1\n## Step 2: Second\nbody 2\n",
            driver,
            secrets,
        )
        .await;

        let code = dispatch(
            Command::Run {
                r#loop: false,
                cycles: None,
                step: Some("2".to_string()),
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("run --step 2 should succeed");
        assert_eq!(code, 0);

        let printed = out.as_string();
        assert!(
            printed.contains("[ReportSaved] orch-1: StepPassed: step 2 done"),
            "got: {printed}"
        );

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        let checkpoints = CheckpointManager::new(store.orrery_dir().join("checkpoints"));
        let state = checkpoints
            .load_state()
            .expect("load_state")
            .expect("checkpoint");
        assert_eq!(
            state.step_statuses,
            vec![StepStatus::Pending, StepStatus::Passed]
        );
    }

    #[tokio::test]
    async fn dispatch_run_interrupted_returns_exit_130() {
        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, _out, _err) =
            setup_runnable_project(dir.path(), "## Step 1: First\nbody 1\n", driver, secrets).await;

        let cancel = CancellationToken::new();
        cancel.cancel();

        let code = dispatch_run_with_cancel(RunOptions::default(), dir.path(), &mut ctx, cancel)
            .await
            .expect("dispatch_run_with_cancel should return Ok(130) on interrupt");
        assert_eq!(code, 130);
    }

    #[tokio::test]
    async fn theme_list_plain_and_json_work_without_project_toml() {
        let project = TempDir::new().expect("project tempdir");
        let config_home = TempDir::new().expect("config_home tempdir");

        let global_themes = config_home.path().join("orrery").join("themes");
        std::fs::create_dir_all(&global_themes).expect("create global themes dir");
        std::fs::write(global_themes.join("alpha.ron"), "()").expect("write global alpha");
        std::fs::write(global_themes.join("solar.ron"), "()").expect("write global solar");

        let project_themes = project.path().join(".orrery").join("themes");
        std::fs::create_dir_all(&project_themes).expect("create project themes dir");
        std::fs::write(project_themes.join("solar.ron"), "()").expect("write project solar");
        assert!(!project.path().join(".orrery/project.toml").exists());

        let (mut ctx, out, _err) = test_ctx();
        ctx.config_home = Some(config_home.path().to_path_buf());

        let code = dispatch(
            Command::Theme {
                command: ThemeCmd::List { json: false },
            },
            project.path(),
            &mut ctx,
        )
        .await
        .expect("theme list plain should succeed without project.toml");
        assert_eq!(code, 0);
        assert_eq!(
            out.as_string(),
            "default (builtin)\nalpha (global)\nsolar (project)\n"
        );

        out.clear();
        let code = dispatch(
            Command::Theme {
                command: ThemeCmd::List { json: true },
            },
            project.path(),
            &mut ctx,
        )
        .await
        .expect("theme list --json should succeed without project.toml");
        assert_eq!(code, 0);

        let parsed: serde_json::Value =
            serde_json::from_str(&out.as_string()).expect("valid json output");
        assert_eq!(
            parsed,
            serde_json::json!([
                { "name": "default", "source": "builtin" },
                { "name": "alpha", "source": "global" },
                { "name": "solar", "source": "project" },
            ])
        );
    }

    #[tokio::test]
    async fn config_set_theme_validates_persists_and_resets_to_default() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        dispatch(
            Command::Init {
                path: None,
                name: Some("theme-demo".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init should succeed");

        let themes_dir = dir.path().join(".orrery").join("themes");
        std::fs::create_dir_all(&themes_dir).expect("create themes dir");
        std::fs::write(themes_dir.join("broken.ron"), "not valid ron {{{").expect("write broken");
        std::fs::write(
            themes_dir.join("solar.ron"),
            "(palette: (primary: (255, 176, 0)))",
        )
        .expect("write solar");

        let project_toml_path = dir.path().join(".orrery").join("project.toml");
        let before = std::fs::read_to_string(&project_toml_path).expect("read project.toml");

        let err = dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "theme".to_string(),
                    value: "missing".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("missing theme must fail");
        assert!(matches!(err, Error::Validation { ref field, .. } if field == "theme"));
        assert_eq!(
            std::fs::read_to_string(&project_toml_path).expect("read project.toml"),
            before
        );

        let err = dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "theme".to_string(),
                    value: "broken".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect_err("malformed theme must fail");
        assert!(matches!(err, Error::RonDe { .. }));
        assert_eq!(
            std::fs::read_to_string(&project_toml_path).expect("read project.toml"),
            before
        );

        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "theme".to_string(),
                    value: "solar".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("valid theme should succeed");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), Some(test_config_home())).expect("store");
        assert_eq!(
            store.load_project().expect("load project").theme.as_deref(),
            Some("solar")
        );

        let code = dispatch(
            Command::Config {
                command: ConfigCmd::Set {
                    key: "theme".to_string(),
                    value: "default".to_string(),
                },
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("resetting theme to default should succeed");
        assert_eq!(code, 0);
        assert_eq!(store.load_project().expect("load project").theme, None);
    }

    #[tokio::test]
    async fn agent_add_cli_persists_and_formats_cargo_cache_dir() {
        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();
        ctx.config_home = Some(dir.path().join("xdg-config"));

        dispatch(
            Command::Init {
                path: None,
                name: Some("cargo-cache-proj".to_string()),
                profile: None,
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("init");
        out.clear();

        let cache_dir = dir.path().join("cargo-cache");
        let expected_field = format!("cargo_cache_dir={}", cache_dir.display());

        let code = dispatch_agent(
            AgentCmd::AddCli {
                id: "cli-cached".to_string(),
                name: "CLI Cached".to_string(),
                image: "registry.example.com/agents/cli:1.0.0".to_string(),
                command: vec!["agent-cli".to_string()],
                mount: MountArg::Rw,
                memory_mb: 2048,
                timeout: 600,
                secret_env: None,
                keychain_service: None,
                keychain_account: None,
                cargo_cache_dir: Some(cache_dir.clone()),
            },
            dir.path(),
            &mut ctx,
        )
        .expect("add-cli with cargo_cache_dir");
        assert_eq!(code, 0);

        let store = ConfigStore::new(dir.path(), ctx.config_home.clone()).expect("store");
        let agents = store.load_agents().expect("load_agents");
        let cached_agent = agents
            .iter()
            .find(|a| a.agent_id == "cli-cached")
            .expect("saved cli-cached agent");
        match &cached_agent.backend {
            AgentBackend::AgentCli {
                cargo_cache_dir, ..
            } => assert_eq!(cargo_cache_dir.as_ref(), Some(&cache_dir)),
            other => panic!("expected AgentCli backend, got {other:?}"),
        }

        out.clear();
        let code = dispatch_agent(AgentCmd::List { json: false }, dir.path(), &mut ctx)
            .expect("agent list");
        assert_eq!(code, 0);
        let listed = out.as_string();
        assert!(
            listed.contains(&expected_field),
            "list output missing {expected_field}: {listed}"
        );

        out.clear();
        let code = dispatch_agent(
            AgentCmd::Show {
                id: "cli-cached".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .expect("agent show cli-cached");
        assert_eq!(code, 0);
        let shown = out.as_string();
        assert!(
            shown.contains(&expected_field),
            "show output missing {expected_field}: {shown}"
        );

        out.clear();
        let code = dispatch_agent(
            AgentCmd::AddCli {
                id: "cli-plain".to_string(),
                name: "CLI Plain".to_string(),
                image: "registry.example.com/agents/cli:1.0.0".to_string(),
                command: vec!["agent-cli".to_string()],
                mount: MountArg::Ro,
                memory_mb: 2048,
                timeout: 600,
                secret_env: None,
                keychain_service: None,
                keychain_account: None,
                cargo_cache_dir: None,
            },
            dir.path(),
            &mut ctx,
        )
        .expect("add-cli without cargo_cache_dir");
        assert_eq!(code, 0);

        let agents = store.load_agents().expect("load_agents");
        let plain_agent = agents
            .iter()
            .find(|a| a.agent_id == "cli-plain")
            .expect("saved cli-plain agent");
        match &plain_agent.backend {
            AgentBackend::AgentCli {
                cargo_cache_dir, ..
            } => assert_eq!(*cargo_cache_dir, None),
            other => panic!("expected AgentCli backend, got {other:?}"),
        }

        out.clear();
        let code = dispatch_agent(AgentCmd::List { json: false }, dir.path(), &mut ctx)
            .expect("agent list both");
        assert_eq!(code, 0);
        let listed = out.as_string();
        let cached_line = listed
            .lines()
            .find(|line| line.starts_with("cli-cached:"))
            .expect("cli-cached line in list output");
        assert!(
            cached_line.contains(&expected_field),
            "cli-cached list line missing {expected_field}: {cached_line}"
        );
        let plain_line = listed
            .lines()
            .find(|line| line.starts_with("cli-plain:"))
            .expect("cli-plain line in list output");
        assert!(
            !plain_line.contains("cargo_cache_dir="),
            "cli-plain list line should omit cargo_cache_dir=: {plain_line}"
        );

        out.clear();
        let code = dispatch_agent(
            AgentCmd::Show {
                id: "cli-plain".to_string(),
            },
            dir.path(),
            &mut ctx,
        )
        .expect("agent show cli-plain");
        assert_eq!(code, 0);
        let shown = out.as_string();
        assert!(
            !shown.contains("cargo_cache_dir="),
            "cli-plain show output should omit cargo_cache_dir=: {shown}"
        );
    }

    type MockRunnerHook = Box<
        dyn Fn(&str, &[String], &Path) -> Result<orrery_core::lifecycle::CommandOutput>
            + Send
            + Sync,
    >;

    struct ScriptedCommandRunner {
        trace: Arc<Mutex<Vec<String>>>,
        hook: MockRunnerHook,
    }

    impl ScriptedCommandRunner {
        fn new(
            hook: impl Fn(&str, &[String], &Path) -> Result<orrery_core::lifecycle::CommandOutput>
            + Send
            + Sync
            + 'static,
        ) -> (Self, Arc<Mutex<Vec<String>>>) {
            let trace = Arc::new(Mutex::new(Vec::new()));
            (
                Self {
                    trace: Arc::clone(&trace),
                    hook: Box::new(hook),
                },
                trace,
            )
        }
    }

    impl CommandRunner for ScriptedCommandRunner {
        fn run(
            &self,
            program: &str,
            args: &[String],
            cwd: &Path,
        ) -> Result<orrery_core::lifecycle::CommandOutput> {
            let entry = if args.is_empty() {
                program.to_string()
            } else {
                format!("{program} {}", args.join(" "))
            };
            self.trace.lock().expect("lock trace").push(entry);
            (self.hook)(program, args, cwd)
        }
    }

    fn write_valid_lifecycle_plan(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir.join("src")).expect("create src");
        std::fs::write(dir.join("src/lib.rs"), "pub fn ok() {}\n").expect("write src/lib.rs");
        let plan_path = dir.join("STEPPED_IMPLEMENTATION_PLAN.md");
        let content = "\
# Plan

**Workflow:** phased
**Phase goal (Phase AK):** Native lifecycle integration
**Base gate:** `cargo test --workspace`
**Forbidden paths:** `Cargo.lock`

### Up Next

| # | Step | Summary |
| :--- | :--- | :--- |
| 1 | **STEP 1** | First step |

### STEP 1: First step

```text
[STEP_ID]
STEP 1: First step

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/lib.rs

[PRE_GATE]
test -f src/lib.rs

[MUTATION_SPEC]
Goal: Update lib.rs
Contract & Behavior:
  1. Keep ok()
Must still work:
  - existing callers
Drops: none
Tests:
  - unit_ok

[POST_GATE]
cargo test --workspace && test -f src/lib.rs

[HALT_INVARIANT]
Halt after POST_GATE exits 0.
```
";
        std::fs::write(&plan_path, content).expect("write plan");
        plan_path
    }

    #[test]
    fn lifecycle_cli_end_to_end_mock_runner_flow() {
        use orrery_core::lifecycle::{
            BLIND_SEAL_MARKER, CommandOutput, DEFAULT_PLAN_REVIEW_MODEL, LifecycleStage,
            LifecycleState,
        };

        let dir = TempDir::new().expect("tempdir");
        write_valid_lifecycle_plan(dir.path());
        std::fs::create_dir_all(dir.path().join(".rocket")).expect("create .rocket");
        std::fs::create_dir_all(dir.path().join(".tracker")).expect("create .tracker");
        std::fs::write(
            dir.path().join(".tracker/state.toml"),
            "stage = \"production\"\n",
        )
        .expect("write tracker file");

        let review_rel = PathBuf::from(".phased/reviews/phase-AK.md");
        let review_abs = dir.path().join(&review_rel);
        let review_for_hook = review_abs.clone();

        let (runner, trace) = ScriptedCommandRunner::new(move |program, args, _cwd| {
            if program == "mock-blind" {
                if let Some(parent) = review_for_hook.parent() {
                    std::fs::create_dir_all(parent).expect("create review dir");
                }
                std::fs::write(
                    &review_for_hook,
                    format!("# Blind Review\n\nIndependent findings.\n\n{BLIND_SEAL_MARKER}\n"),
                )
                .expect("write blind review");
            } else if program == "mock-contract" {
                let mut existing =
                    std::fs::read_to_string(&review_for_hook).expect("read blind review");
                existing.push_str(
                    "\n## Finding Triage Cards\n\n\
                     ### Card 1 — Missing edge check\n\
                     - **Class:** bug\n\
                     - **Location:** src/lib.rs:1\n\
                     - **Recommended disposition:** [backlog]\n",
                );
                std::fs::write(&review_for_hook, existing).expect("append contract review");
            } else if program == "rktb" && args.iter().any(|a| a == "audit") {
                return Ok(CommandOutput {
                    status_code: 0,
                    stdout: "audit ok\n".to_string(),
                    stderr: String::new(),
                });
            } else if program == "neb" && args.iter().any(|a| a == "bug") {
                return Ok(CommandOutput {
                    status_code: 0,
                    stdout: r#"{"id":"BUG-0001"}"#.to_string(),
                    stderr: String::new(),
                });
            }
            Ok(CommandOutput {
                status_code: 0,
                stdout: String::new(),
                stderr: String::new(),
            })
        });

        let (mut ctx, out, _err) = test_ctx();

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Lint {
                    plan: None,
                    json: false,
                },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("lint"),
            0
        );

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Gate1Prepare { plan: None },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("gate1-prepare"),
            0
        );

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Gate1Approve,
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("gate1-approve"),
            0
        );

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Stage {
                    plan: None,
                    marker: None,
                },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("stage"),
            0
        );

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::ReviewBlind {
                    review_file: review_rel,
                    model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
                    allow_weak_override: false,
                    cmd: vec!["mock-blind".to_string()],
                },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("review-blind"),
            0
        );

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::ReviewContract {
                    model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
                    allow_weak_override: false,
                    cmd: vec!["mock-contract".to_string()],
                },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("review-contract"),
            0
        );

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Triage {
                    decision: vec!["card-1=backlog".to_string()],
                },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("triage"),
            0
        );

        out.clear();
        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Status { json: true },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("status --json"),
            0
        );

        let status: LifecycleState =
            serde_json::from_str(&out.as_string()).expect("parse lifecycle status json");
        assert_eq!(status.stage, LifecycleStage::Complete);
        assert_eq!(status.phase_id, "AK");
        assert!(!status.gate1_approved);
        let seal = status.blind_seal.expect("blind seal recorded");
        assert!(seal.verified);
        assert_eq!(seal.seal_sha256.len(), 64);

        let commands = trace.lock().expect("lock trace").clone();
        let stage_idx = commands
            .iter()
            .position(|c| c.starts_with("neb ") && c.contains("plan import"))
            .expect("neb plan import ran");
        let new_phase_idx = commands
            .iter()
            .position(|c| {
                c == "scripts/phased-step.sh new-phase --plan STEPPED_IMPLEMENTATION_PLAN.md"
            })
            .expect("new-phase ran with --plan <rel>");
        let ingest_idx = commands
            .iter()
            .position(|c| c.starts_with("orrery ingest STEPPED_IMPLEMENTATION_PLAN.md"))
            .expect("orrery ingest ran");
        let config_idx = commands
            .iter()
            .position(|c| c.starts_with("orrery config set limits.max_deferred_steps "))
            .expect("orrery config set ran");
        let blind_idx = commands
            .iter()
            .position(|c| c == "mock-blind")
            .expect("mock-blind ran");
        let contract_idx = commands
            .iter()
            .position(|c| c == "mock-contract")
            .expect("mock-contract ran");
        let triage_bug_idx = commands
            .iter()
            .position(|c| {
                c.starts_with("neb ") && c.contains("bug ") && c.contains("--phase backlog")
            })
            .expect("neb bug --phase backlog ran");
        let triage_status_idx = commands
            .iter()
            .position(|c| c.starts_with("neb ") && c.contains("status BUG-0001 pending"))
            .expect("neb status BUG-0001 pending ran");
        let rktb_pull_idx = commands
            .iter()
            .position(|c| c.starts_with("rktb ") && c.ends_with("pull"))
            .expect("rktb pull ran");

        assert!(stage_idx < new_phase_idx);
        assert!(new_phase_idx < ingest_idx);
        assert!(ingest_idx < config_idx);
        assert!(config_idx < blind_idx);
        assert!(blind_idx < contract_idx);
        assert!(contract_idx < triage_bug_idx);
        assert!(triage_bug_idx < triage_status_idx);
        assert!(triage_status_idx < rktb_pull_idx);
    }

    #[test]
    fn lifecycle_cli_rejects_weak_model_and_seal_tamper() {
        use orrery_core::lifecycle::{BLIND_SEAL_MARKER, CommandOutput, DEFAULT_PLAN_REVIEW_MODEL};

        let dir = TempDir::new().expect("tempdir");
        let review_rel = PathBuf::from(".phased/reviews/phase-AK.md");
        let review_abs = dir.path().join(&review_rel);
        std::fs::create_dir_all(review_abs.parent().expect("parent")).expect("mkdir reviews");
        std::fs::write(
            &review_abs,
            format!("# Blind Pass\n\nOriginal finding.\n\n{BLIND_SEAL_MARKER}\n"),
        )
        .expect("write review");

        let tamper_path = review_abs.clone();
        let (runner, _) = ScriptedCommandRunner::new(move |program, _args, _cwd| {
            if program == "tamper-contract" {
                std::fs::write(
                    &tamper_path,
                    format!("# Blind Pass\n\nTAMPERED finding.\n\n{BLIND_SEAL_MARKER}\n"),
                )
                .expect("tamper review");
            }
            Ok(CommandOutput {
                status_code: 0,
                stdout: String::new(),
                stderr: String::new(),
            })
        });

        let (mut ctx, _out, _err) = test_ctx();

        let weak_err = dispatch_lifecycle_with_runner(
            LifecycleCmd::ReviewBlind {
                review_file: review_rel.clone(),
                model: "flash".to_string(),
                allow_weak_override: false,
                cmd: Vec::new(),
            },
            dir.path(),
            &mut ctx,
            &runner,
        )
        .expect_err("weak model must be rejected");
        assert!(matches!(weak_err, Error::Validation { .. }));

        let override_code = dispatch_lifecycle_with_runner(
            LifecycleCmd::ReviewBlind {
                review_file: review_rel,
                model: "flash".to_string(),
                allow_weak_override: true,
                cmd: Vec::new(),
            },
            dir.path(),
            &mut ctx,
            &runner,
        )
        .expect("allow_weak_override must permit weak model");
        assert_eq!(override_code, 0);

        let tamper_err = dispatch_lifecycle_with_runner(
            LifecycleCmd::ReviewContract {
                model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
                allow_weak_override: false,
                cmd: vec!["tamper-contract".to_string()],
            },
            dir.path(),
            &mut ctx,
            &runner,
        )
        .expect_err("tampering above blind seal must fail with security error");
        assert!(matches!(tamper_err, Error::Security { .. }));
    }

    #[tokio::test]
    async fn dispatch_run_disambiguates_defer_limit_exit_5() {
        use orrery_core::lifecycle::LifecycleStage;

        let dir = TempDir::new().expect("tempdir");
        let driver = Arc::new(MockAgentDriver::new());
        let secrets = Arc::new(InMemorySecretStore::new());
        let (mut ctx, out, _err) = setup_runnable_project(
            dir.path(),
            "## Step 1: First\nb1\n## Step 2: Second\nb2\n## Step 3: Third\nb3\n",
            driver.clone(),
            secrets.clone(),
        )
        .await;

        let store = ConfigStore::new(dir.path(), ctx.config_home.clone()).expect("store");
        let mut cfg = store.load_project().expect("load_project");
        cfg.execution_mode = ExecutionMode::Loop;
        cfg.limits.max_deferred_steps = 1;
        cfg.hooks.on_step_start = Some(HookConfig {
            tool: "git:check".to_string(),
            on_failure: HookFailure::Defer,
            args: serde_json::Map::new(),
        });
        store.save_project(&cfg).expect("save_project");
        store
            .save_mcp_server(&McpServerConfig {
                server_id: "git".to_string(),
                transport: McpTransportConfig::Stdio {
                    command: "mock-git".to_string(),
                    args: Vec::new(),
                },
                write_tools: Vec::new(),
            })
            .expect("save_mcp_server");

        ctx.make_backends = Box::new(move |_root: &Path, _config_home: Option<&Path>| {
            let mut transports: HashMap<String, Arc<dyn McpTransport>> = HashMap::new();
            transports.insert(
                "git".to_string(),
                Arc::new(MockMcpTransport::new("git").with_tool(
                    "check",
                    serde_json::json!({
                        "isError": true,
                        "content": [{ "type": "text", "text": "PRE_GATE failed" }]
                    }),
                )),
            );
            Ok(Backends {
                secrets: secrets.clone(),
                containers: Arc::new(MockContainerBackend::new()),
                inference_control: Arc::new(MockInferenceControl::new()),
                connector: Arc::new(MockMcpConnector { transports }),
                drivers: DriverSet {
                    chat: driver.clone(),
                    cli: Arc::new(MockAgentDriver::new()),
                },
            })
        });

        let code = dispatch_run(
            RunOptions {
                mode: Some(ExecutionMode::Loop),
                ..RunOptions::default()
            },
            dir.path(),
            &mut ctx,
        )
        .await
        .expect("dispatch_run completes with defer limit");
        assert_eq!(code, 5);
        let printed = out.as_string();
        assert!(
            printed.contains("phase-issue"),
            "expected phase-issue guidance in stdout: {printed}"
        );

        let lifecycle_state =
            load_lifecycle_state(&store.orrery_dir()).expect("load lifecycle state");
        assert_eq!(lifecycle_state.stage, LifecycleStage::NeedsPhaseIssue);
        let reason = lifecycle_state
            .last_issue_reason
            .expect("last_issue_reason persisted");
        assert!(
            reason.contains("limit 1"),
            "unexpected last_issue_reason: {reason}"
        );
    }

    #[test]
    fn lifecycle_phase_issue_validates_tier_and_resumes_staged() {
        use orrery_core::lifecycle::{
            CommandOutput, DEFAULT_PLAN_REVIEW_MODEL, LifecycleStage, LifecycleState,
            save_lifecycle_state,
        };

        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, out, _err) = test_ctx();
        let store = ConfigStore::new(dir.path(), ctx.config_home.clone()).expect("store");
        std::fs::create_dir_all(store.orrery_dir().join("checkpoints")).expect("mkdir checkpoints");

        let seeded_lifecycle = LifecycleState {
            phase_id: "AK".to_string(),
            stage: LifecycleStage::NeedsPhaseIssue,
            gate1_approved: true,
            last_issue_reason: Some("step 2 deferred: PRE_GATE failed".to_string()),
            ..LifecycleState::default()
        };
        save_lifecycle_state(&store.orrery_dir(), &seeded_lifecycle).expect("save lifecycle");

        let plan =
            ImplementationPlan::parse("## Step 1: First\nb1\n## Step 2: Second\nb2\n", "## Step ")
                .expect("parse plan");
        let mut checkpoint = WorkflowCheckpoint::new(&plan);
        checkpoint.step_ids = vec!["251".to_string(), "252".to_string()];
        checkpoint.step_statuses = vec![StepStatus::Passed, StepStatus::Deferred];
        CheckpointManager::new(store.orrery_dir().join("checkpoints"))
            .save_state(&checkpoint)
            .expect("save checkpoint");

        let (runner, _) = ScriptedCommandRunner::new(|_, _, _| {
            Ok(CommandOutput {
                status_code: 0,
                stdout: String::new(),
                stderr: String::new(),
            })
        });

        let weak_err = dispatch_lifecycle_with_runner(
            LifecycleCmd::PhaseIssue {
                model: "flash".to_string(),
                allow_weak_override: false,
            },
            dir.path(),
            &mut ctx,
            &runner,
        )
        .expect_err("weak model must be rejected for phase-issue");
        assert!(matches!(weak_err, Error::Validation { .. }));

        out.clear();
        let code = dispatch_lifecycle_with_runner(
            LifecycleCmd::PhaseIssue {
                model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
                allow_weak_override: false,
            },
            dir.path(),
            &mut ctx,
            &runner,
        )
        .expect("phase-issue resumes staged");
        assert_eq!(code, 0);

        let printed = out.as_string();
        assert!(
            printed.contains("252"),
            "expected deferred step ID in output: {printed}"
        );
        assert!(
            printed.contains("PRE_GATE failed"),
            "expected prior issue reason in output: {printed}"
        );

        let updated = load_lifecycle_state(&store.orrery_dir()).expect("reload lifecycle");
        assert_eq!(updated.stage, LifecycleStage::Staged);
        assert_eq!(updated.last_issue_reason, None);
    }

    #[test]
    fn resolve_lifecycle_marker_defaults_phased_marker_over_template_default() {
        let dir = TempDir::new().expect("tempdir");
        let (ctx, _out, _err) = test_ctx();
        let store = ConfigStore::new(dir.path(), ctx.config_home.clone()).expect("store");
        store.init_project("demo").expect("init project");

        // Freshly initialized repo has default template step_marker "## Step " -> defaults to "### STEP ".
        let cfg = store.load_project().expect("load default project");
        assert_eq!(cfg.step_marker, "## Step ");
        assert_eq!(resolve_lifecycle_marker(&store, None), "### STEP ");

        // Explicit --marker override wins over default template.
        assert_eq!(
            resolve_lifecycle_marker(&store, Some("## CUSTOM ".to_string())),
            "## CUSTOM "
        );

        // Non-default custom cfg.step_marker is preserved when --marker is omitted.
        let mut custom_cfg = cfg;
        custom_cfg.step_marker = "#### TASK ".to_string();
        store
            .save_project(&custom_cfg)
            .expect("save custom project");
        assert_eq!(resolve_lifecycle_marker(&store, None), "#### TASK ");

        // Explicit --marker still overrides custom cfg.step_marker.
        assert_eq!(
            resolve_lifecycle_marker(&store, Some("### OVERRIDE ".to_string())),
            "### OVERRIDE "
        );
    }

    #[test]
    fn lifecycle_stage_executes_real_orrery_ingest_and_config_set() {
        use clap::Parser;
        use orrery_core::lifecycle::{CommandOutput, LifecycleStage};

        use crate::args::Cli;

        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();

        let init_rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let init_code = init_rt
            .block_on(dispatch(
                Command::Init {
                    path: None,
                    name: Some("stage-real".to_string()),
                    profile: None,
                },
                dir.path(),
                &mut ctx,
            ))
            .expect("init project");
        assert_eq!(init_code, 0);

        let store = ConfigStore::new(dir.path(), ctx.config_home.clone()).expect("store");
        let initial_cfg = store.load_project().expect("load initial project");
        assert_eq!(initial_cfg.step_marker, "## Step ");

        std::fs::create_dir_all(dir.path().join("src")).expect("create src");
        std::fs::write(dir.path().join("src/lib.rs"), "pub fn ok() {}\n")
            .expect("write src/lib.rs");
        std::fs::create_dir_all(dir.path().join("docs")).expect("create docs");
        let custom_plan_rel = PathBuf::from("docs/custom-plan.md");
        let custom_plan_content = "\
# Custom Plan

**Workflow:** phased
**Phase goal (Phase AK2):** Real staging integration test
**Base gate:** `cargo test --workspace`
**Forbidden paths:** `Cargo.lock`

### Up Next

| # | Step | Summary |
| :--- | :--- | :--- |
| 1 | **STEP 1** | First step |
| 2 | **STEP 2** | Second step |

### STEP 1: First step

```text
[STEP_ID]
STEP 1: First step

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/lib.rs

[PRE_GATE]
test -f src/lib.rs

[MUTATION_SPEC]
Goal: Update lib.rs
Contract & Behavior:
  1. Keep ok()
Must still work:
  - existing callers
Drops: none
Tests:
  - unit_ok

[POST_GATE]
cargo test --workspace && test -f src/lib.rs

[HALT_INVARIANT]
Halt after POST_GATE exits 0.
```

### STEP 2: Second step

```text
[STEP_ID]
STEP 2: Second step

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/lib.rs

[PRE_GATE]
test -f src/lib.rs

[MUTATION_SPEC]
Goal: Verify second step
Contract & Behavior:
  1. Keep ok()
Must still work:
  - existing callers
Drops: none
Tests:
  - unit_ok_2

[POST_GATE]
cargo test --workspace && test -f src/lib.rs

[HALT_INVARIANT]
Halt after POST_GATE exits 0.
```
";
        std::fs::write(dir.path().join(&custom_plan_rel), custom_plan_content)
            .expect("write custom plan");

        type RecordedCall = (String, Vec<String>);
        let recorded: Arc<Mutex<Vec<RecordedCall>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded_for_hook = Arc::clone(&recorded);
        let (runner, _trace) = ScriptedCommandRunner::new(move |program, args, cwd| {
            recorded_for_hook
                .lock()
                .expect("lock recorded")
                .push((program.to_string(), args.to_vec()));

            match program {
                "neb" | "scripts/phased-step.sh" => Ok(CommandOutput {
                    status_code: 0,
                    stdout: String::new(),
                    stderr: String::new(),
                }),
                "orrery" => {
                    let argv: Vec<String> = std::iter::once("orrery".to_string())
                        .chain(args.iter().cloned())
                        .collect();
                    let cli = Cli::try_parse_from(&argv)
                        .expect("stage_phase orrery invocation must parse");
                    cli.validate()
                        .expect("stage_phase orrery invocation must validate");
                    let subcmd = cli.command.expect("orrery subcommand required");
                    assert!(
                        matches!(
                            subcmd,
                            Command::Ingest { .. }
                                | Command::Config {
                                    command: ConfigCmd::Set { .. }
                                }
                        ),
                        "unexpected orrery subcommand during stage_phase: {argv:?}"
                    );
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .expect("runner tokio runtime");
                    let (mut sub_ctx, sub_out, sub_err) = test_ctx();
                    let exit_code = rt.block_on(dispatch(subcmd, cwd, &mut sub_ctx))?;
                    Ok(CommandOutput {
                        status_code: i32::from(exit_code),
                        stdout: sub_out.as_string(),
                        stderr: sub_err.as_string(),
                    })
                }
                other => panic!("unexpected external program during stage_phase: {other}"),
            }
        });

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Gate1Prepare {
                    plan: Some(custom_plan_rel.clone()),
                },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("gate1-prepare"),
            0
        );

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Gate1Approve,
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("gate1-approve"),
            0
        );

        assert_eq!(
            dispatch_lifecycle_with_runner(
                LifecycleCmd::Stage {
                    plan: Some(custom_plan_rel.clone()),
                    marker: None,
                },
                dir.path(),
                &mut ctx,
                &runner,
            )
            .expect("stage must succeed without PathTraversal"),
            0
        );

        let root_str = dir.path().to_string_lossy().into_owned();
        let calls = recorded.lock().expect("lock recorded").clone();
        assert_eq!(
            calls,
            vec![
                (
                    "neb".to_string(),
                    vec![
                        "--root".to_string(),
                        root_str,
                        "plan".to_string(),
                        "import".to_string(),
                        "docs/custom-plan.md".to_string(),
                        "--write".to_string(),
                    ],
                ),
                (
                    "scripts/phased-step.sh".to_string(),
                    vec![
                        "new-phase".to_string(),
                        "--plan".to_string(),
                        "docs/custom-plan.md".to_string(),
                    ],
                ),
                (
                    "orrery".to_string(),
                    vec![
                        "ingest".to_string(),
                        "docs/custom-plan.md".to_string(),
                        "--marker".to_string(),
                        "### STEP ".to_string(),
                    ],
                ),
                (
                    "orrery".to_string(),
                    vec![
                        "config".to_string(),
                        "set".to_string(),
                        "limits.max_deferred_steps".to_string(),
                        "2".to_string(),
                    ],
                ),
            ]
        );

        let updated_cfg = store.load_project().expect("reload project.toml");
        assert_eq!(updated_cfg.plan_path, custom_plan_rel);
        assert_eq!(updated_cfg.step_marker, "### STEP ");
        assert_eq!(updated_cfg.limits.max_deferred_steps, 2);

        let state = load_lifecycle_state(&store.orrery_dir()).expect("reload lifecycle state");
        assert_eq!(state.stage, LifecycleStage::Staged);
        assert!(!state.gate1_approved);
        assert_eq!(state.gate1_plan_sha256, None);
    }

    #[test]
    fn lifecycle_triage_verifies_neb_bug_json_and_status_arg_contract() {
        use orrery_core::lifecycle::{
            CommandOutput, FindingDisposition, LifecycleStage, LifecycleState, TriageFinding,
            save_lifecycle_state,
        };

        let dir = TempDir::new().expect("tempdir");
        let (mut ctx, _out, _err) = test_ctx();
        let store = ConfigStore::new(dir.path(), ctx.config_home.clone()).expect("store");
        std::fs::create_dir_all(store.orrery_dir()).expect("mkdir .orrery");

        let seeded = LifecycleState {
            phase_id: "AK2".to_string(),
            stage: LifecycleStage::Gate2AwaitingTriage,
            triage_findings: vec![
                TriageFinding {
                    card_id: "card-1".to_string(),
                    title: "-m option parsed as flag".to_string(),
                    class: "bug".to_string(),
                    location: "crates/orrery-cli/src/args.rs:10".to_string(),
                    recommended: FindingDisposition::NextPhase,
                    decision: None,
                },
                TriageFinding {
                    card_id: "card-2".to_string(),
                    title: "-v verbose flag leaks token".to_string(),
                    class: "bug".to_string(),
                    location: "crates/orrery-cli/src/commands.rs:20".to_string(),
                    recommended: FindingDisposition::Backlog,
                    decision: None,
                },
                TriageFinding {
                    card_id: "card-3".to_string(),
                    title: "Cosmetic spacing nit".to_string(),
                    class: "nit".to_string(),
                    location: "src/lib.rs:1".to_string(),
                    recommended: FindingDisposition::Drop,
                    decision: None,
                },
            ],
            ..LifecycleState::default()
        };
        save_lifecycle_state(&store.orrery_dir(), &seeded).expect("save seeded lifecycle");

        type RecordedCall = (String, Vec<String>);
        let recorded: Arc<Mutex<Vec<RecordedCall>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded_for_hook = Arc::clone(&recorded);
        let next_bug_num = Arc::new(AtomicUsize::new(101));
        let (runner, _trace) = ScriptedCommandRunner::new(move |program, args, _cwd| {
            recorded_for_hook
                .lock()
                .expect("lock recorded")
                .push((program.to_string(), args.to_vec()));

            if program == "neb" && args.iter().any(|a| a == "bug") {
                let id_num = next_bug_num.fetch_add(1, Ordering::SeqCst);
                return Ok(CommandOutput {
                    status_code: 0,
                    stdout: format!(r#"{{"id":"BUG-{id_num:04}"}}"#),
                    stderr: String::new(),
                });
            }
            Ok(CommandOutput {
                status_code: 0,
                stdout: String::new(),
                stderr: String::new(),
            })
        });

        let code = dispatch_lifecycle_with_runner(
            LifecycleCmd::Triage {
                decision: vec![
                    "card-1=next-phase".to_string(),
                    "card-2=backlog".to_string(),
                    "card-3=drop".to_string(),
                ],
            },
            dir.path(),
            &mut ctx,
            &runner,
        )
        .expect("triage succeeds");
        assert_eq!(code, 0);

        let root_str = dir.path().to_string_lossy().into_owned();
        let calls = recorded.lock().expect("lock recorded").clone();
        assert_eq!(
            calls.len(),
            4,
            "Drop must invoke zero neb commands; expected 2 bug + 2 status calls, got {calls:?}"
        );

        for (prog, args) in &calls {
            assert_eq!(prog, "neb");
            if args.iter().any(|a| a == "bug") {
                assert!(
                    !args.iter().any(|a| a == "--status"),
                    "neb bug must never receive --status: {args:?}"
                );
            }
        }

        assert_eq!(
            calls[0],
            (
                "neb".to_string(),
                vec![
                    "--root".to_string(),
                    root_str.clone(),
                    "bug".to_string(),
                    "--json".to_string(),
                    "--".to_string(),
                    "-m option parsed as flag".to_string(),
                ],
            )
        );
        assert_eq!(
            calls[1],
            (
                "neb".to_string(),
                vec![
                    "--root".to_string(),
                    root_str.clone(),
                    "status".to_string(),
                    "BUG-0101".to_string(),
                    "pending".to_string(),
                ],
            )
        );
        assert_eq!(
            calls[2],
            (
                "neb".to_string(),
                vec![
                    "--root".to_string(),
                    root_str.clone(),
                    "bug".to_string(),
                    "--phase".to_string(),
                    "backlog".to_string(),
                    "--json".to_string(),
                    "--".to_string(),
                    "-v verbose flag leaks token".to_string(),
                ],
            )
        );
        assert_eq!(
            calls[3],
            (
                "neb".to_string(),
                vec![
                    "--root".to_string(),
                    root_str,
                    "status".to_string(),
                    "BUG-0102".to_string(),
                    "pending".to_string(),
                ],
            )
        );

        let updated = load_lifecycle_state(&store.orrery_dir()).expect("reload lifecycle state");
        assert_eq!(updated.stage, LifecycleStage::Complete);
        assert_eq!(
            updated.triage_findings[0].decision,
            Some(FindingDisposition::NextPhase)
        );
        assert_eq!(
            updated.triage_findings[1].decision,
            Some(FindingDisposition::Backlog)
        );
        assert_eq!(
            updated.triage_findings[2].decision,
            Some(FindingDisposition::Drop)
        );
    }
}
