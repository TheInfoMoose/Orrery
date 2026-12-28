use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use orrery_core::config::{
    ExecutionMode, HookEvent, HookFailure, InferenceMode, RoleKind, WorkspaceMount,
};
use orrery_core::lifecycle::DEFAULT_PLAN_REVIEW_MODEL;

#[derive(Debug, Clone, PartialEq, Parser)]
#[command(name = "orrery", version, about)]
pub struct Cli {
    #[arg(long, global = true, default_value = ".")]
    pub project: PathBuf,
    #[command(subcommand)]
    pub command: Option<Command>,
    pub path: Option<PathBuf>,
}

impl Cli {
    pub fn validate(&self) -> Result<(), clap::Error> {
        if self.path.is_some() && self.command.is_some() {
            return Err(<Cli as clap::CommandFactory>::command().error(
                clap::error::ErrorKind::ArgumentConflict,
                "a PATH argument cannot be combined with a subcommand; use --project <PATH>",
            ));
        }
        let non_default_project = self.project != std::path::Path::new(".");
        if non_default_project && self.path.is_some() {
            return Err(<Cli as clap::CommandFactory>::command().error(
                clap::error::ErrorKind::ArgumentConflict,
                "--project cannot be combined with a positional PATH argument",
            ));
        }
        if let Some(cmd) = &self.command {
            match cmd {
                Command::Init { path: Some(_), .. } if non_default_project => {
                    return Err(<Cli as clap::CommandFactory>::command().error(
                        clap::error::ErrorKind::ArgumentConflict,
                        "--project cannot be combined with a positional PATH argument",
                    ));
                }
                Command::Run {
                    r#loop: false,
                    cycles: Some(_),
                    ..
                } => {
                    return Err(<Cli as clap::CommandFactory>::command().error(
                        clap::error::ErrorKind::ArgumentConflict,
                        "--cycles requires --loop",
                    ));
                }
                Command::Workflow {
                    command:
                        WorkflowCmd::Mode {
                            mode: ModeArg::Run,
                            cycles: Some(_),
                        },
                } => {
                    return Err(<Cli as clap::CommandFactory>::command().error(
                        clap::error::ErrorKind::ArgumentConflict,
                        "--cycles is only valid with mode 'loop'",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn into_command(self) -> Command {
        self.command.unwrap_or_else(|| Command::Tui {
            path: self.path.unwrap_or_else(|| PathBuf::from(".")),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Subcommand)]
pub enum Command {
    #[command(skip)]
    Tui {
        path: PathBuf,
    },
    Init {
        path: Option<PathBuf>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        profile: Option<String>,
    },
    Ingest {
        md_file: PathBuf,
        #[arg(long)]
        marker: Option<String>,
    },
    Workflow {
        #[command(subcommand)]
        command: WorkflowCmd,
    },
    Agent {
        #[command(subcommand)]
        command: AgentCmd,
    },
    Inference {
        #[command(subcommand)]
        command: InferenceCmd,
    },
    Secret {
        #[command(subcommand)]
        command: SecretCmd,
    },
    Role {
        #[command(subcommand)]
        command: RoleCmd,
    },
    Mcp {
        #[command(subcommand)]
        command: McpCmd,
    },
    Gate {
        #[command(subcommand)]
        command: GateCmd,
    },
    Hook {
        #[command(subcommand)]
        command: HookCmd,
    },
    Config {
        #[command(subcommand)]
        command: ConfigCmd,
    },
    Profile {
        #[command(subcommand)]
        command: ProfileCmd,
    },
    Theme {
        #[command(subcommand)]
        command: ThemeCmd,
    },
    Run {
        #[arg(long = "loop")]
        r#loop: bool,
        #[arg(long)]
        cycles: Option<usize>,
        #[arg(long)]
        step: Option<String>,
    },
    Approve,
    Reject {
        #[arg(long)]
        feedback: String,
    },
    Defer {
        #[arg(long)]
        reason: String,
    },
    Resume,
    Reset {
        #[arg(long)]
        step: String,
    },
    Mark {
        #[arg(long)]
        step: String,
        #[arg(long, default_value = "")]
        note: String,
    },
    Status {
        #[arg(long)]
        json: bool,
    },
    Logs {
        #[arg(long)]
        tail: Option<usize>,
        #[arg(long)]
        follow: bool,
    },
    #[command(subcommand)]
    Lifecycle(LifecycleCmd),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ModeArg {
    Run,
    Loop,
}

impl From<ModeArg> for ExecutionMode {
    fn from(value: ModeArg) -> Self {
        match value {
            ModeArg::Run => Self::Run,
            ModeArg::Loop => Self::Loop,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum WorkflowCmd {
    Show {
        #[arg(long)]
        json: bool,
    },
    Stages {
        #[arg(value_parser = clap::value_parser!(u8).range(2..=15))]
        count: u8,
    },
    SetRole {
        stage: usize,
        role_id: String,
    },
    Assign {
        stage: usize,
        agent_id: String,
    },
    Unassign {
        stage: usize,
        agent_id: String,
    },
    Clear {
        stage: usize,
    },
    Mode {
        #[arg(value_enum)]
        mode: ModeArg,
        #[arg(long)]
        cycles: Option<usize>,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum MountArg {
    #[default]
    None,
    Ro,
    Rw,
}

impl From<MountArg> for WorkspaceMount {
    fn from(value: MountArg) -> Self {
        match value {
            MountArg::None => Self::None,
            MountArg::Ro => Self::ReadOnly,
            MountArg::Rw => Self::ReadWrite,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Subcommand)]
pub enum AgentCmd {
    AddLocalModel {
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        inference: String,
        #[arg(long)]
        model: String,
        #[arg(long, default_value_t = 0.1)]
        temperature: f64,
        #[arg(long, default_value_t = 32768)]
        context: usize,
    },
    AddCli {
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        image: String,
        #[arg(long, required = true, num_args = 1.., allow_hyphen_values = true, help = "Container command and its arguments; must be the last option")]
        command: Vec<String>,
        #[arg(long, value_enum, default_value_t = MountArg::None)]
        mount: MountArg,
        #[arg(long, default_value_t = 4096)]
        memory_mb: u64,
        #[arg(long, default_value_t = 1800)]
        timeout: u64,
        #[arg(long)]
        secret_env: Option<String>,
        #[arg(long)]
        keychain_service: Option<String>,
        #[arg(long)]
        keychain_account: Option<String>,
        #[arg(long)]
        cargo_cache_dir: Option<PathBuf>,
    },
    AddCloud {
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        endpoint: String,
        #[arg(long)]
        model: String,
        #[arg(long, default_value_t = 0.0)]
        temperature: f64,
        #[arg(long, default_value_t = 65536)]
        max_context_tokens: usize,
        #[arg(long)]
        keychain_service: String,
        #[arg(long)]
        keychain_account: String,
    },
    List {
        #[arg(long)]
        json: bool,
    },
    Show {
        id: String,
    },
    Remove {
        id: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum InferenceModeArg {
    #[default]
    Single,
    Router,
}

impl From<InferenceModeArg> for InferenceMode {
    fn from(value: InferenceModeArg) -> Self {
        match value {
            InferenceModeArg::Single => Self::Single,
            InferenceModeArg::Router => Self::Router,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum InferenceCmd {
    Add {
        #[arg(long)]
        id: String,
        #[arg(long)]
        endpoint: String,
        #[arg(long, value_enum, default_value_t = InferenceModeArg::Single)]
        mode: InferenceModeArg,
        #[arg(long, conflicts_with = "compose")]
        container: Option<String>,
        #[arg(long, conflicts_with = "container")]
        compose: Option<PathBuf>,
        #[arg(long, requires = "compose")]
        service: Option<String>,
        #[arg(long)]
        no_unload: bool,
        #[arg(long, default_value_t = 300)]
        startup_timeout: u64,
    },
    List {
        #[arg(long)]
        json: bool,
    },
    Remove {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum SecretCmd {
    Set {
        #[arg(long)]
        service: String,
        #[arg(long)]
        account: String,
    },
    Delete {
        #[arg(long)]
        service: String,
        #[arg(long)]
        account: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RoleKindArg {
    Orchestrator,
    Implementer,
    Validator,
}

impl From<RoleKindArg> for RoleKind {
    fn from(value: RoleKindArg) -> Self {
        match value {
            RoleKindArg::Orchestrator => Self::Orchestrator,
            RoleKindArg::Implementer => Self::Implementer,
            RoleKindArg::Validator => Self::Validator,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum RoleCmd {
    Add {
        #[arg(long)]
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long, value_enum)]
        kind: RoleKindArg,
        #[arg(long)]
        rules_file: PathBuf,
        #[arg(long = "allow-tool")]
        allow_tools: Vec<String>,
        #[arg(long = "skill")]
        skills: Vec<String>,
    },
    List {
        #[arg(long)]
        json: bool,
    },
    Show {
        id: String,
    },
    Skills {
        id: String,
        names: Vec<String>,
    },
    Remove {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum McpCmd {
    AddStdio {
        #[arg(long)]
        id: String,
        #[arg(long)]
        command: String,
        #[arg(long = "arg", allow_hyphen_values = true)]
        args: Vec<String>,
        #[arg(long = "write-tool")]
        write_tools: Vec<String>,
    },
    AddHttp {
        #[arg(long)]
        id: String,
        #[arg(long)]
        endpoint: String,
        #[arg(long)]
        keychain_service: Option<String>,
        #[arg(long)]
        keychain_account: Option<String>,
        #[arg(long = "write-tool")]
        write_tools: Vec<String>,
    },
    List {
        #[arg(long)]
        json: bool,
    },
    Tools {
        id: String,
    },
    Remove {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum GateCmd {
    Set {
        #[arg(required = true, num_args = 1..)]
        tools: Vec<String>,
    },
    Args {
        tool: String,
        json: String,
    },
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum HookEventArg {
    Start,
    Pass,
    Retry,
    Halt,
    Defer,
}

impl From<HookEventArg> for HookEvent {
    fn from(value: HookEventArg) -> Self {
        match value {
            HookEventArg::Start => Self::StepStart,
            HookEventArg::Pass => Self::StepPass,
            HookEventArg::Retry => Self::StepRetry,
            HookEventArg::Halt => Self::Halt,
            HookEventArg::Defer => Self::StepDefer,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum HookFailureArg {
    #[default]
    Halt,
    Warn,
    Defer,
}

impl From<HookFailureArg> for HookFailure {
    fn from(value: HookFailureArg) -> Self {
        match value {
            HookFailureArg::Halt => Self::Halt,
            HookFailureArg::Warn => Self::Warn,
            HookFailureArg::Defer => Self::Defer,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum HookCmd {
    Set {
        #[arg(value_enum)]
        event: HookEventArg,
        tool: String,
        #[arg(long, value_enum, default_value_t = HookFailureArg::Halt)]
        on_failure: HookFailureArg,
        #[arg(long)]
        args: Option<String>,
    },
    Clear {
        #[arg(value_enum)]
        event: HookEventArg,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum ConfigCmd {
    Set {
        key: String,
        value: String,
    },
    Show {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum ProfileCmd {
    Save {
        name: String,
    },
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum ThemeCmd {
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum LifecycleCmd {
    Lint {
        #[arg(long)]
        plan: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    Gate1Prepare {
        #[arg(long)]
        plan: Option<PathBuf>,
    },
    Gate1Approve,
    Gate1Reject {
        #[arg(long)]
        reason: String,
    },
    Stage {
        #[arg(long)]
        plan: Option<PathBuf>,
        #[arg(long)]
        marker: Option<String>,
    },
    Status {
        #[arg(long)]
        json: bool,
    },
    ReviewBlind {
        #[arg(long)]
        review_file: PathBuf,
        #[arg(long, default_value = DEFAULT_PLAN_REVIEW_MODEL)]
        model: String,
        #[arg(long)]
        allow_weak_override: bool,
        #[arg(long, num_args = 1.., allow_hyphen_values = true)]
        cmd: Vec<String>,
    },
    ReviewContract {
        #[arg(long, default_value = DEFAULT_PLAN_REVIEW_MODEL)]
        model: String,
        #[arg(long)]
        allow_weak_override: bool,
        #[arg(long, num_args = 1.., allow_hyphen_values = true)]
        cmd: Vec<String>,
    },
    Triage {
        #[arg(long = "decision")]
        decision: Vec<String>,
    },
    PhaseIssue {
        #[arg(long, default_value = DEFAULT_PLAN_REVIEW_MODEL)]
        model: String,
        #[arg(long)]
        allow_weak_override: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spec_row_parses() {
        let rows: &[&[&str]] = &[
            &["orrery", "./workspace"],
            &["orrery", "init", "./workspace", "--name", "demo"],
            &["orrery", "ingest", "plan.md", "--marker", "## Step "],
            &["orrery", "workflow", "show", "--json"],
            &["orrery", "workflow", "stages", "3"],
            &["orrery", "workflow", "set-role", "1", "coder"],
            &["orrery", "workflow", "assign", "1", "local-coder"],
            &["orrery", "workflow", "unassign", "1", "local-coder"],
            &["orrery", "workflow", "clear", "1"],
            &["orrery", "workflow", "mode", "loop", "--cycles", "2"],
            &[
                "orrery",
                "agent",
                "add-local-model",
                "--id",
                "local-coder",
                "--name",
                "Local Coder",
                "--inference",
                "coder-14b",
                "--model",
                "qwen-coder",
                "--temperature",
                "0.2",
                "--context",
                "32768",
            ],
            &[
                "orrery",
                "agent",
                "add-cli",
                "--id",
                "cli-val",
                "--name",
                "CLI Validator",
                "--image",
                "registry.example.com/agents/cli@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "--mount",
                "ro",
                "--memory-mb",
                "4096",
                "--timeout",
                "1800",
                "--secret-env",
                "AGENT_TOKEN",
                "--keychain-service",
                "orrery.agent",
                "--keychain-account",
                "testuser",
                "--command",
                "agent-cli",
                "run",
            ],
            &[
                "orrery",
                "agent",
                "add-cloud",
                "--id",
                "cloud-val",
                "--name",
                "Cloud Validator",
                "--endpoint",
                "https://api.example.com/v1/chat/completions",
                "--model",
                "example-model",
                "--keychain-service",
                "orrery.cloud",
                "--keychain-account",
                "testuser",
            ],
            &["orrery", "agent", "list", "--json"],
            &["orrery", "agent", "show", "local-coder"],
            &["orrery", "agent", "remove", "local-coder"],
            &[
                "orrery",
                "inference",
                "add",
                "--id",
                "coder-14b",
                "--endpoint",
                "http://192.0.2.10:8080",
                "--mode",
                "single",
                "--compose",
                "docker-models/compose.yaml",
                "--service",
                "llama",
                "--no-unload",
                "--startup-timeout",
                "120",
            ],
            &["orrery", "inference", "list", "--json"],
            &["orrery", "inference", "remove", "coder-14b"],
            &[
                "orrery",
                "secret",
                "set",
                "--service",
                "orrery.cloud",
                "--account",
                "testuser",
            ],
            &[
                "orrery",
                "secret",
                "delete",
                "--service",
                "orrery.cloud",
                "--account",
                "testuser",
            ],
            &[
                "orrery",
                "role",
                "add",
                "--id",
                "reviewer",
                "--name",
                "Reviewer",
                "--kind",
                "validator",
                "--rules-file",
                "reviewer.md",
                "--allow-tool",
                "fs:read_file",
                "--allow-tool",
                "git:diff",
                "--skill",
                "house-style",
            ],
            &["orrery", "role", "list", "--json"],
            &["orrery", "role", "show", "reviewer"],
            &[
                "orrery",
                "role",
                "skills",
                "coder",
                "house-style",
                "repo-rules",
            ],
            &["orrery", "role", "skills", "coder"],
            &["orrery", "role", "remove", "reviewer"],
            &[
                "orrery",
                "mcp",
                "add-stdio",
                "--id",
                "fs",
                "--command",
                "mcp-fs",
                "--arg",
                "--stdio",
                "--write-tool",
                "write_file:path,dest",
            ],
            &[
                "orrery",
                "mcp",
                "add-http",
                "--id",
                "remote",
                "--endpoint",
                "https://mcp.example.com/v1",
                "--keychain-service",
                "orrery.mcp",
                "--keychain-account",
                "testuser",
                "--write-tool",
                "put_file:path",
            ],
            &["orrery", "mcp", "list", "--json"],
            &["orrery", "mcp", "tools", "fs"],
            &["orrery", "mcp", "remove", "fs"],
            &["orrery", "gate", "set", "fs:test", "fs:lint"],
            &["orrery", "gate", "args", "fs:test", "{\"profile\":\"ci\"}"],
            &["orrery", "gate", "clear"],
            &[
                "orrery",
                "hook",
                "set",
                "start",
                "fs:notify",
                "--on-failure",
                "warn",
            ],
            &[
                "orrery",
                "hook",
                "set",
                "pass",
                "neb:git_commit_documented",
                "--args",
                "{\"dry_run\":false}",
            ],
            &["orrery", "hook", "clear", "start"],
            &["orrery", "config", "set", "max_step_retries", "2"],
            &["orrery", "config", "show"],
            &["orrery", "config", "show", "--json"],
            &["orrery", "init", "--profile", "cloud-cli"],
            &["orrery", "profile", "save", "cloud-cli"],
            &["orrery", "profile", "list", "--json"],
            &["orrery", "run", "--loop", "--cycles", "3", "--step", "1"],
            &["orrery", "run", "--step", "1A"],
            &["orrery", "approve"],
            &["orrery", "reject", "--feedback", "needs test coverage"],
            &["orrery", "resume"],
            &["orrery", "reset", "--step", "2"],
            &["orrery", "reset", "--step", "2A"],
            &[
                "orrery",
                "mark",
                "--step",
                "1A",
                "--note",
                "validated on host",
            ],
            &["orrery", "status", "--json"],
            &["orrery", "logs", "--tail", "100", "--follow"],
        ];

        for argv in rows {
            let parsed = Cli::try_parse_from(*argv);
            assert!(parsed.is_ok(), "failed to parse {argv:?}: {parsed:?}");
        }
    }

    #[test]
    fn bare_orrery_is_tui_dot() {
        let res = Cli::try_parse_from(["orrery"]);
        assert!(res.is_ok());
        if let Ok(cli) = res {
            assert_eq!(cli.project, PathBuf::from("."));
            assert_eq!(
                cli.into_command(),
                Command::Tui {
                    path: PathBuf::from(".")
                }
            );
        }
    }

    #[test]
    fn orrery_path_is_tui_path() {
        let res = Cli::try_parse_from(["orrery", "./some/dir"]);
        assert!(res.is_ok());
        if let Ok(cli) = res {
            assert_eq!(
                cli.into_command(),
                Command::Tui {
                    path: PathBuf::from("./some/dir")
                }
            );
        }
    }

    #[test]
    fn stage_count_out_of_range_rejected() {
        assert!(Cli::try_parse_from(["orrery", "workflow", "stages", "1"]).is_err());
        assert!(Cli::try_parse_from(["orrery", "workflow", "stages", "16"]).is_err());

        let min_ok = Cli::try_parse_from(["orrery", "workflow", "stages", "2"]);
        assert!(min_ok.is_ok());
        if let Ok(cli) = min_ok {
            assert_eq!(
                cli.into_command(),
                Command::Workflow {
                    command: WorkflowCmd::Stages { count: 2 }
                }
            );
        }

        let max_ok = Cli::try_parse_from(["orrery", "workflow", "stages", "15"]);
        assert!(max_ok.is_ok());
        if let Ok(cli) = max_ok {
            assert_eq!(
                cli.into_command(),
                Command::Workflow {
                    command: WorkflowCmd::Stages { count: 15 }
                }
            );
        }
    }

    #[test]
    fn project_flag_is_global() {
        let after = Cli::try_parse_from(["orrery", "status", "--project", "./x"]);
        assert!(after.is_ok(), "after failed: {after:?}");
        if let Ok(cli) = after {
            assert_eq!(cli.project, PathBuf::from("./x"));
            assert_eq!(cli.into_command(), Command::Status { json: false });
        }

        let before = Cli::try_parse_from(["orrery", "--project", "./x", "status"]);
        assert!(before.is_ok(), "before failed: {before:?}");
        if let Ok(cli) = before {
            assert_eq!(cli.project, PathBuf::from("./x"));
            assert_eq!(cli.into_command(), Command::Status { json: false });
        }
    }

    #[test]
    fn path_with_subcommand_is_usage_error() {
        let both = Cli::try_parse_from(["orrery", "./x", "status"]);
        assert!(both.is_ok(), "expected parse ok: {both:?}");
        if let Ok(cli) = both {
            let err = cli.validate();
            assert!(err.is_err());
            if let Err(e) = err {
                assert_eq!(e.kind(), clap::error::ErrorKind::ArgumentConflict);
            }
        }

        let path_only = Cli::try_parse_from(["orrery", "./x"]);
        assert!(path_only.is_ok());
        if let Ok(cli) = path_only {
            assert!(cli.validate().is_ok());
        }

        let sub_only = Cli::try_parse_from(["orrery", "status"]);
        assert!(sub_only.is_ok());
        if let Ok(cli) = sub_only {
            assert!(cli.validate().is_ok());
        }

        let flag_and_sub = Cli::try_parse_from(["orrery", "--project", "./x", "status"]);
        assert!(flag_and_sub.is_ok());
        if let Ok(cli) = flag_and_sub {
            assert!(cli.validate().is_ok());
            assert_eq!(cli.project, PathBuf::from("./x"));
            assert_eq!(cli.into_command(), Command::Status { json: false });
        }
    }

    #[test]
    fn mount_and_inference_flags() {
        let mount_rw = Cli::try_parse_from([
            "orrery",
            "agent",
            "add-cli",
            "--id",
            "a1",
            "--name",
            "Agent",
            "--image",
            "registry.example.com/a@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "--mount",
            "rw",
            "--command",
            "cmd",
        ]);
        assert!(mount_rw.is_ok(), "mount rw failed: {mount_rw:?}");
        if let Ok(cli) = mount_rw {
            assert_eq!(
                cli.into_command(),
                Command::Agent {
                    command: AgentCmd::AddCli {
                        id: "a1".to_string(),
                        name: "Agent".to_string(),
                        image: "registry.example.com/a@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string(),
                        command: vec!["cmd".to_string()],
                        mount: MountArg::Rw,
                        memory_mb: 4096,
                        timeout: 1800,
                        secret_env: None,
                        keychain_service: None,
                        keychain_account: None,
                        cargo_cache_dir: None,
                    }
                }
            );
        }

        let mode_router = Cli::try_parse_from([
            "orrery",
            "inference",
            "add",
            "--id",
            "inf1",
            "--endpoint",
            "http://192.0.2.10:8080",
            "--mode",
            "router",
            "--container",
            "llama-router",
        ]);
        assert!(mode_router.is_ok(), "mode router failed: {mode_router:?}");
        if let Ok(cli) = mode_router {
            assert_eq!(
                cli.into_command(),
                Command::Inference {
                    command: InferenceCmd::Add {
                        id: "inf1".to_string(),
                        endpoint: "http://192.0.2.10:8080".to_string(),
                        mode: InferenceModeArg::Router,
                        container: Some("llama-router".to_string()),
                        compose: None,
                        service: None,
                        no_unload: false,
                        startup_timeout: 300,
                    }
                }
            );
        }

        assert!(
            Cli::try_parse_from([
                "orrery",
                "agent",
                "add-cli",
                "--id",
                "a1",
                "--name",
                "Agent",
                "--image",
                "registry.example.com/a@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "--mount",
                "bad",
                "--command",
                "cmd",
            ])
            .is_err()
        );

        assert!(
            Cli::try_parse_from([
                "orrery",
                "inference",
                "add",
                "--id",
                "inf1",
                "--endpoint",
                "http://192.0.2.10:8080",
                "--mode",
                "other",
            ])
            .is_err()
        );

        assert!(
            Cli::try_parse_from([
                "orrery",
                "inference",
                "add",
                "--id",
                "inf1",
                "--endpoint",
                "http://192.0.2.10:8080",
                "--container",
                "llama-1",
                "--compose",
                "docker-models/compose.yaml",
            ])
            .is_err()
        );

        assert_eq!(ExecutionMode::from(ModeArg::Run), ExecutionMode::Run);
        assert_eq!(ExecutionMode::from(ModeArg::Loop), ExecutionMode::Loop);
        assert_eq!(WorkspaceMount::from(MountArg::None), WorkspaceMount::None);
        assert_eq!(WorkspaceMount::from(MountArg::Ro), WorkspaceMount::ReadOnly);
        assert_eq!(
            WorkspaceMount::from(MountArg::Rw),
            WorkspaceMount::ReadWrite
        );
        assert_eq!(
            InferenceMode::from(InferenceModeArg::Single),
            InferenceMode::Single
        );
        assert_eq!(
            InferenceMode::from(InferenceModeArg::Router),
            InferenceMode::Router
        );
        assert_eq!(
            RoleKind::from(RoleKindArg::Orchestrator),
            RoleKind::Orchestrator
        );
        assert_eq!(
            RoleKind::from(RoleKindArg::Implementer),
            RoleKind::Implementer
        );
        assert_eq!(RoleKind::from(RoleKindArg::Validator), RoleKind::Validator);
        assert_eq!(HookEvent::from(HookEventArg::Start), HookEvent::StepStart);
        assert_eq!(HookEvent::from(HookEventArg::Pass), HookEvent::StepPass);
        assert_eq!(HookEvent::from(HookEventArg::Retry), HookEvent::StepRetry);
        assert_eq!(HookEvent::from(HookEventArg::Halt), HookEvent::Halt);
        assert_eq!(HookEvent::from(HookEventArg::Defer), HookEvent::StepDefer);
        assert_eq!(HookFailure::from(HookFailureArg::Halt), HookFailure::Halt);
        assert_eq!(HookFailure::from(HookFailureArg::Warn), HookFailure::Warn);
        assert_eq!(HookFailure::from(HookFailureArg::Defer), HookFailure::Defer);
    }

    #[test]
    fn add_cli_accepts_hyphenated_command() {
        let cli = Cli::try_parse_from([
            "orrery",
            "agent",
            "add-cli",
            "--id",
            "c1",
            "--name",
            "C1",
            "--image",
            "busybox@sha256:0000000000000000000000000000000000000000000000000000000000000000",
            "--mount",
            "ro",
            "--command",
            "sh",
            "-c",
            "true",
        ])
        .expect("parse add-cli with hyphenated command");
        assert_eq!(
            cli.into_command(),
            Command::Agent {
                command: AgentCmd::AddCli {
                    id: "c1".to_string(),
                    name: "C1".to_string(),
                    image: "busybox@sha256:0000000000000000000000000000000000000000000000000000000000000000".to_string(),
                    command: vec!["sh".to_string(), "-c".to_string(), "true".to_string()],
                    mount: MountArg::Ro,
                    memory_mb: 4096,
                    timeout: 1800,
                    secret_env: None,
                    keychain_service: None,
                    keychain_account: None,
                    cargo_cache_dir: None,
                }
            }
        );
    }

    #[test]
    fn cli_validate_rejects_flag_conflicts() {
        let cases: &[&[&str]] = &[
            &["orrery", "--project", "/tmp/a", "/tmp/b"],
            &["orrery", "--project", "/tmp/a", "init", "/tmp/b"],
            &["orrery", "run", "--cycles", "3"],
            &["orrery", "workflow", "mode", "run", "--cycles", "3"],
        ];
        for argv in cases {
            let cli = Cli::try_parse_from(*argv)
                .unwrap_or_else(|e| panic!("expected parse ok for {argv:?}: {e}"));
            let err = cli
                .validate()
                .expect_err(&format!("expected validate error for {argv:?}"));
            assert_eq!(
                err.kind(),
                clap::error::ErrorKind::ArgumentConflict,
                "unexpected error kind for {argv:?}: {err}"
            );
        }
    }

    #[test]
    fn theme_list_command_parses() {
        let plain = Cli::try_parse_from(["orrery", "theme", "list"]).expect("parse theme list");
        assert_eq!(
            plain.into_command(),
            Command::Theme {
                command: ThemeCmd::List { json: false }
            }
        );

        let json = Cli::try_parse_from(["orrery", "theme", "list", "--json"])
            .expect("parse theme list --json");
        assert_eq!(
            json.into_command(),
            Command::Theme {
                command: ThemeCmd::List { json: true }
            }
        );
    }

    #[test]
    fn lifecycle_subcommands_parse_with_defaults_and_overrides() {
        let lint = Cli::try_parse_from(["orrery", "lifecycle", "lint", "--json"])
            .expect("parse lifecycle lint");
        assert_eq!(
            lint.into_command(),
            Command::Lifecycle(LifecycleCmd::Lint {
                plan: None,
                json: true,
            })
        );

        let g1_prepare = Cli::try_parse_from([
            "orrery",
            "lifecycle",
            "gate1-prepare",
            "--plan",
            "STEPPED_IMPLEMENTATION_PLAN.md",
        ])
        .expect("parse gate1-prepare");
        assert_eq!(
            g1_prepare.into_command(),
            Command::Lifecycle(LifecycleCmd::Gate1Prepare {
                plan: Some(PathBuf::from("STEPPED_IMPLEMENTATION_PLAN.md")),
            })
        );

        let g1_approve = Cli::try_parse_from(["orrery", "lifecycle", "gate1-approve"])
            .expect("parse gate1-approve");
        assert_eq!(
            g1_approve.into_command(),
            Command::Lifecycle(LifecycleCmd::Gate1Approve)
        );

        let g1_reject = Cli::try_parse_from([
            "orrery",
            "lifecycle",
            "gate1-reject",
            "--reason",
            "missing drop rationale",
        ])
        .expect("parse gate1-reject");
        assert_eq!(
            g1_reject.into_command(),
            Command::Lifecycle(LifecycleCmd::Gate1Reject {
                reason: "missing drop rationale".to_string(),
            })
        );

        let stage = Cli::try_parse_from([
            "orrery",
            "lifecycle",
            "stage",
            "--plan",
            "plan.md",
            "--marker",
            "### STEP ",
        ])
        .expect("parse stage");
        assert_eq!(
            stage.into_command(),
            Command::Lifecycle(LifecycleCmd::Stage {
                plan: Some(PathBuf::from("plan.md")),
                marker: Some("### STEP ".to_string()),
            })
        );

        let status =
            Cli::try_parse_from(["orrery", "lifecycle", "status", "--json"]).expect("parse status");
        assert_eq!(
            status.into_command(),
            Command::Lifecycle(LifecycleCmd::Status { json: true })
        );

        let review_blind = Cli::try_parse_from([
            "orrery",
            "lifecycle",
            "review-blind",
            "--review-file",
            ".phased/reviews/phase-AK.md",
            "--cmd",
            "sh",
            "-c",
            "true",
        ])
        .expect("parse review-blind");
        assert_eq!(
            review_blind.into_command(),
            Command::Lifecycle(LifecycleCmd::ReviewBlind {
                review_file: PathBuf::from(".phased/reviews/phase-AK.md"),
                model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
                allow_weak_override: false,
                cmd: vec!["sh".to_string(), "-c".to_string(), "true".to_string()],
            })
        );

        let review_contract = Cli::try_parse_from([
            "orrery",
            "lifecycle",
            "review-contract",
            "--model",
            "gemini-4-carbon-medium",
            "--allow-weak-override",
        ])
        .expect("parse review-contract");
        assert_eq!(
            review_contract.into_command(),
            Command::Lifecycle(LifecycleCmd::ReviewContract {
                model: "gemini-4-carbon-medium".to_string(),
                allow_weak_override: true,
                cmd: Vec::new(),
            })
        );

        let triage = Cli::try_parse_from([
            "orrery",
            "lifecycle",
            "triage",
            "--decision",
            "card-1=next-phase",
            "--decision",
            "card-2=backlog",
        ])
        .expect("parse triage");
        assert_eq!(
            triage.into_command(),
            Command::Lifecycle(LifecycleCmd::Triage {
                decision: vec![
                    "card-1=next-phase".to_string(),
                    "card-2=backlog".to_string()
                ],
            })
        );

        let phase_issue =
            Cli::try_parse_from(["orrery", "lifecycle", "phase-issue"]).expect("parse phase-issue");
        assert_eq!(
            phase_issue.into_command(),
            Command::Lifecycle(LifecycleCmd::PhaseIssue {
                model: DEFAULT_PLAN_REVIEW_MODEL.to_string(),
                allow_weak_override: false,
            })
        );
    }
}
