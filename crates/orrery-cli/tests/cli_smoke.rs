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
