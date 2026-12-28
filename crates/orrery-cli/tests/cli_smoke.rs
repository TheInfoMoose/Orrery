use std::fs;
use std::process::Command;

use tempfile::TempDir;

#[test]
fn init_ingest_show_status_exit_zero() {
    let bin = env!("CARGO_BIN_EXE_orrery");
    let dir = TempDir::new().expect("create tempdir");

    let init_out = Command::new(bin)
        .current_dir(dir.path())
        .args(["init", "--name", "smoke"])
        .output()
        .expect("run init");
    assert!(
        init_out.status.success(),
        "init failed: {}",
        String::from_utf8_lossy(&init_out.stderr)
    );
    assert!(dir.path().join(".orrery/project.toml").is_file());

    let plan_path = dir.path().join("plan.md");
    fs::write(
        &plan_path,
        "## Step 1: first\nalpha\n## Step 2: second\nbeta\n",
    )
    .expect("write plan.md");

    let ingest_out = Command::new(bin)
        .current_dir(dir.path())
        .args(["ingest", "plan.md"])
        .output()
        .expect("run ingest");
    assert!(
        ingest_out.status.success(),
        "ingest failed: {}",
        String::from_utf8_lossy(&ingest_out.stderr)
    );
    let ingest_stdout = String::from_utf8_lossy(&ingest_out.stdout);
    assert!(ingest_stdout.contains("1: first"));
    assert!(ingest_stdout.contains("2: second"));

    let show_out = Command::new(bin)
        .current_dir(dir.path())
        .args(["workflow", "show", "--json"])
        .output()
        .expect("run workflow show --json");
    assert!(
        show_out.status.success(),
        "workflow show --json failed: {}",
        String::from_utf8_lossy(&show_out.stderr)
    );
    let parsed: serde_json::Value =
        serde_json::from_slice(&show_out.stdout).expect("parse workflow show json");
    assert_eq!(
        parsed
            .get("stages")
            .and_then(serde_json::Value::as_array)
            .map(Vec::len),
        Some(3)
    );

    let status_out = Command::new(bin)
        .current_dir(dir.path())
        .args(["status"])
        .output()
        .expect("run status");
    assert!(
        status_out.status.success(),
        "status failed: {}",
        String::from_utf8_lossy(&status_out.stderr)
    );
    let status_stdout = String::from_utf8_lossy(&status_out.stdout);
    assert!(status_stdout.contains("1: first"));
    assert!(status_stdout.contains("2: second"));
}

#[test]
fn version_flag_prints_package_version() {
    let bin = env!("CARGO_BIN_EXE_orrery");
    let out = Command::new(bin)
        .arg("--version")
        .output()
        .expect("run --version");
    assert!(
        out.status.success(),
        "--version failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("orrery"), "unexpected stdout: {stdout:?}");
    assert!(
        stdout.contains(env!("CARGO_PKG_VERSION")),
        "unexpected stdout: {stdout:?}"
    );
}

#[test]
fn smoke_flag_conflicts_and_redacted_errors() {
    let bin = env!("CARGO_BIN_EXE_orrery");
    let dir = TempDir::new().expect("create tempdir");
    let config_home = TempDir::new().expect("create config_home");
    let dir_str = dir.path().to_str().expect("utf8 path");

    // 1. Flag conflict: --project <dir> <dir>
    let project_conflict = Command::new(bin)
        .env("XDG_CONFIG_HOME", config_home.path())
        .args(["--project", dir_str, dir_str])
        .output()
        .expect("run --project conflict");
    assert!(!project_conflict.status.success());
    let project_conflict_err = String::from_utf8_lossy(&project_conflict.stderr);
    assert!(
        project_conflict_err.contains("--project cannot be combined"),
        "unexpected stderr: {project_conflict_err:?}"
    );

    // 2. Flag conflict: run --cycles 2 without --loop
    let cycles_conflict = Command::new(bin)
        .env("XDG_CONFIG_HOME", config_home.path())
        .current_dir(dir.path())
        .args(["run", "--cycles", "2"])
        .output()
        .expect("run --cycles conflict");
    assert!(!cycles_conflict.status.success());
    let cycles_conflict_err = String::from_utf8_lossy(&cycles_conflict.stderr);
    assert!(
        cycles_conflict_err.contains("--cycles requires --loop"),
        "unexpected stderr: {cycles_conflict_err:?}"
    );

    // 3. Uninitialized status and logs fail with non-zero exit code
    let uninit_status = Command::new(bin)
        .env("XDG_CONFIG_HOME", config_home.path())
        .current_dir(dir.path())
        .args(["status"])
        .output()
        .expect("run uninitialized status");
    assert!(!uninit_status.status.success());
    assert!(
        !String::from_utf8_lossy(&uninit_status.stderr)
            .trim()
            .is_empty()
    );

    let uninit_logs = Command::new(bin)
        .env("XDG_CONFIG_HOME", config_home.path())
        .current_dir(dir.path())
        .args(["logs"])
        .output()
        .expect("run uninitialized logs");
    assert!(!uninit_logs.status.success());
    assert!(
        !String::from_utf8_lossy(&uninit_logs.stderr)
            .trim()
            .is_empty()
    );

    // 4. Non-run command error carrying a synthetic ghp_ token is redacted on stderr
    let ghp_token = "ghp_test1234567890abcdef1234";
    let missing_ghp_project = dir.path().join(ghp_token);
    let ghp_err_out = Command::new(bin)
        .env("XDG_CONFIG_HOME", config_home.path())
        .args([
            "--project",
            missing_ghp_project.to_str().expect("utf8 path"),
            "status",
        ])
        .output()
        .expect("run status with synthetic ghp token in missing project path");
    assert!(!ghp_err_out.status.success());
    let ghp_stderr = String::from_utf8_lossy(&ghp_err_out.stderr);
    assert!(
        ghp_stderr.contains("[REDACTED]"),
        "expected [REDACTED] in stderr, got: {ghp_stderr:?}"
    );
    assert!(
        !ghp_stderr.contains(ghp_token),
        "raw ghp token leaked into stderr: {ghp_stderr:?}"
    );

    // 5. Non-run command error carrying a Bearer sk- token is redacted on stderr
    let bearer_token = "Bearer sk-test1234567890abcdef";
    let missing_bearer_project = dir.path().join(bearer_token);
    let bearer_err_out = Command::new(bin)
        .env("XDG_CONFIG_HOME", config_home.path())
        .args([
            "--project",
            missing_bearer_project.to_str().expect("utf8 path"),
            "status",
        ])
        .output()
        .expect("run status with synthetic bearer token in missing project path");
    assert!(!bearer_err_out.status.success());
    let bearer_stderr = String::from_utf8_lossy(&bearer_err_out.stderr);
    assert!(
        bearer_stderr.contains("[REDACTED]"),
        "expected [REDACTED] in stderr, got: {bearer_stderr:?}"
    );
    assert!(
        !bearer_stderr.contains("sk-test1234567890abcdef"),
        "raw bearer token leaked into stderr: {bearer_stderr:?}"
    );
}

#[test]
fn smoke_lifecycle_lint_runs_without_project_or_keyring() {
    let bin = env!("CARGO_BIN_EXE_orrery");
    let dir = TempDir::new().expect("create tempdir");
    let config_home = TempDir::new().expect("create config_home");

    fs::create_dir_all(dir.path().join("src")).expect("create src");
    fs::write(dir.path().join("src/lib.rs"), "pub fn smoke() {}\n").expect("write src/lib.rs");

    let valid_plan = "\
# Plan

**Workflow:** phased
**Phase goal (Phase S1):** Smoke lint check
**Base gate:** `cargo test --workspace`

### Up Next

| # | Step | Summary |
| :--- | :--- | :--- |
| 1 | **STEP 1** | Smoke step |

### STEP 1: Smoke step

```text
[STEP_ID]
STEP 1: Smoke step

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/lib.rs

[PRE_GATE]
test -f src/lib.rs

[MUTATION_SPEC]
Goal: Smoke test
Contract & Behavior:
  1. Keep smoke()
Must still work:
  - existing callers
Drops: none
Tests:
  - smoke_ok

[POST_GATE]
cargo test --workspace

[HALT_INVARIANT]
Halt after POST_GATE exits 0.
```
";
    fs::write(
        dir.path().join("STEPPED_IMPLEMENTATION_PLAN.md"),
        valid_plan,
    )
    .expect("write valid plan");

    let ok_out = Command::new(bin)
        .env("XDG_CONFIG_HOME", config_home.path())
        .current_dir(dir.path())
        .args(["lifecycle", "lint"])
        .output()
        .expect("run lifecycle lint on valid plan");
    assert_eq!(
        ok_out.status.code(),
        Some(0),
        "expected exit 0, got stdout={}, stderr={}",
        String::from_utf8_lossy(&ok_out.stdout),
        String::from_utf8_lossy(&ok_out.stderr)
    );
    assert!(!dir.path().join(".orrery/project.toml").exists());

    fs::write(dir.path().join("bad-plan.md"), "# Missing headers\n").expect("write bad plan");
    let bad_out = Command::new(bin)
        .env("XDG_CONFIG_HOME", config_home.path())
        .current_dir(dir.path())
        .args(["lifecycle", "lint", "--plan", "bad-plan.md"])
        .output()
        .expect("run lifecycle lint on invalid plan");
    assert_eq!(
        bad_out.status.code(),
        Some(1),
        "expected exit 1, got stdout={}, stderr={}",
        String::from_utf8_lossy(&bad_out.stdout),
        String::from_utf8_lossy(&bad_out.stderr)
    );
}

#[test]
fn smoke_lifecycle_stage_executes_real_orrery_ingest_and_config_set() {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use orrery_core::config::ProjectConfig;
    use orrery_core::lifecycle::{LifecycleStage, LifecycleState};

    let bin = env!("CARGO_BIN_EXE_orrery");
    let dir = TempDir::new().expect("create tempdir");
    let config_home = TempDir::new().expect("create config_home");
    let home_dir = TempDir::new().expect("create home_dir");

    let stub_bin = dir.path().join("bin");
    let scripts_dir = dir.path().join("scripts");
    fs::create_dir_all(&stub_bin).expect("create bin dir");
    fs::create_dir_all(&scripts_dir).expect("create scripts dir");
    fs::create_dir_all(dir.path().join("src")).expect("create src dir");
    fs::write(dir.path().join("src/lib.rs"), "pub fn smoke() {}\n").expect("write src/lib.rs");

    let stub_log = home_dir.path().join("stub-invocations.log");

    let neb_stub = stub_bin.join("neb");
    fs::write(
        &neb_stub,
        "#!/bin/sh\nprintf 'neb' >> \"$ORRERY_STUB_LOG\"\nfor arg in \"$@\"; do\n  printf ' %s' \"$arg\" >> \"$ORRERY_STUB_LOG\"\ndone\nprintf '\\n' >> \"$ORRERY_STUB_LOG\"\nexit 0\n",
    )
    .expect("write neb stub");
    fs::set_permissions(&neb_stub, fs::Permissions::from_mode(0o755)).expect("chmod neb stub");

    let phased_step_stub = scripts_dir.join("phased-step.sh");
    fs::write(
        &phased_step_stub,
        "#!/bin/sh\nprintf 'scripts/phased-step.sh' >> \"$ORRERY_STUB_LOG\"\nfor arg in \"$@\"; do\n  printf ' %s' \"$arg\" >> \"$ORRERY_STUB_LOG\"\ndone\nprintf '\\n' >> \"$ORRERY_STUB_LOG\"\nexit 0\n",
    )
    .expect("write phased-step.sh stub");
    fs::set_permissions(&phased_step_stub, fs::Permissions::from_mode(0o755))
        .expect("chmod phased-step.sh stub");

    let valid_plan = "\
# Plan

**Workflow:** phased
**Phase goal (Phase S2):** Compiled binary staging smoke test
**Base gate:** `cargo test --workspace`
**Forbidden paths:** `Cargo.lock`

### Up Next

| # | Step | Summary |
| :--- | :--- | :--- |
| 1 | **STEP 1** | First smoke step |
| 2 | **STEP 2** | Second smoke step |

### STEP 1: First smoke step

```text
[STEP_ID]
STEP 1: First smoke step

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/lib.rs

[PRE_GATE]
test -f src/lib.rs

[MUTATION_SPEC]
Goal: Smoke test step 1
Contract & Behavior:
  1. Keep smoke()
Must still work:
  - existing callers
Drops: none
Tests:
  - smoke_1

[POST_GATE]
cargo test --workspace

[HALT_INVARIANT]
Halt after POST_GATE exits 0.
```

### STEP 2: Second smoke step

```text
[STEP_ID]
STEP 2: Second smoke step

[SCOPE_LOCK]
ALLOWED_FILES:
  - src/lib.rs

[PRE_GATE]
test -f src/lib.rs

[MUTATION_SPEC]
Goal: Smoke test step 2
Contract & Behavior:
  1. Keep smoke()
Must still work:
  - existing callers
Drops: none
Tests:
  - smoke_2

[POST_GATE]
cargo test --workspace

[HALT_INVARIANT]
Halt after POST_GATE exits 0.
```
";
    fs::write(
        dir.path().join("STEPPED_IMPLEMENTATION_PLAN.md"),
        valid_plan,
    )
    .expect("write STEPPED_IMPLEMENTATION_PLAN.md");

    let bin_parent = Path::new(bin).parent().expect("orrery binary parent dir");
    let mut path_entries = vec![stub_bin, bin_parent.to_path_buf()];
    if let Some(existing) = std::env::var_os("PATH") {
        path_entries.extend(std::env::split_paths(&existing));
    }
    let test_path = std::env::join_paths(path_entries).expect("join PATH");

    let run_orrery = |args: &[&str]| {
        let out = Command::new(bin)
            .current_dir(dir.path())
            .env("PATH", &test_path)
            .env("XDG_CONFIG_HOME", config_home.path())
            .env("HOME", home_dir.path())
            .env("ORRERY_STUB_LOG", &stub_log)
            .args(args)
            .output()
            .unwrap_or_else(|e| panic!("failed to run orrery {args:?}: {e}"));
        assert_eq!(
            out.status.code(),
            Some(0),
            "orrery {args:?} failed: stdout={}, stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        out
    };

    run_orrery(&["init", "--name", "smoke-stage"]);
    run_orrery(&["lifecycle", "gate1-prepare"]);
    run_orrery(&["lifecycle", "gate1-approve"]);
    run_orrery(&["lifecycle", "stage"]);

    let log_text = fs::read_to_string(&stub_log).expect("read stub invocation log");
    let log_lines: Vec<&str> = log_text.lines().collect();
    let expected_neb = format!(
        "neb --root {} plan import STEPPED_IMPLEMENTATION_PLAN.md --write",
        dir.path().display()
    );
    assert_eq!(
        log_lines,
        vec![
            expected_neb.as_str(),
            "scripts/phased-step.sh new-phase --plan STEPPED_IMPLEMENTATION_PLAN.md",
        ]
    );

    let project_toml =
        fs::read_to_string(dir.path().join(".orrery/project.toml")).expect("read project.toml");
    let project_cfg: ProjectConfig =
        toml::from_str(&project_toml).expect("parse updated project.toml");
    assert_eq!(
        project_cfg.plan_path,
        Path::new("STEPPED_IMPLEMENTATION_PLAN.md")
    );
    assert_eq!(project_cfg.step_marker, "### STEP ");
    assert_eq!(project_cfg.limits.max_deferred_steps, 2);

    let state_toml = fs::read_to_string(dir.path().join(".orrery/lifecycle_state.toml"))
        .expect("read lifecycle_state.toml");
    let state: LifecycleState =
        toml::from_str(&state_toml).expect("parse updated lifecycle_state.toml");
    assert_eq!(state.stage, LifecycleStage::Staged);
    assert!(!state.gate1_approved);
    assert_eq!(state.gate1_plan_sha256, None);
}
