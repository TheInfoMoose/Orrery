# Phase Z review

Range: `7ed082827830d09c4ddb8e0cddca4dd8e68c5066..d8360cbf20957422fa14043240a8e0a147c1b0da` (`7ed0828..d8360cb`)

## Independent pass

### Findings

1. **`crates/orrery-core/src/lib.rs:322-356`** (`test defect`)
   - **Trigger:** `http_client_bypasses_proxy_for_loopback` configures `build_http_client_with_env` with `http://192.0.2.1:9` for `http_proxy`/`https_proxy`/`all_proxy` and sends a single request to `127.0.0.1:<port>`.
   - **Effect:** The test only asserts that loopback bypasses the proxy; it never verifies that non-loopback traffic routes through the configured proxy or respects `no_proxy`. Removing the custom proxy branch in `build_http_client_with_env` (returning `reqwest::Client::builder().no_proxy().build()` unconditionally) would still pass this test.

2. **`crates/orrery-core/src/llm.rs:1349-1360` / `crates/orrery-core/src/llm.rs:3475-3510`** (`test defect`)
   - **Trigger:** `CliContainerDriver::run_turn` switches invalid TOML formatting from `{err}` to `err.message()` specifically to avoid echoing raw file contents into retry prompts, and the existing invalid-TOML test (`llm.rs:3477`) only asserts `prompts[1].contains("Previous report was invalid")`.
   - **Effect:** No test verifies that an invalid regular-file `report.toml` containing sensitive/sentinel content does not leak raw file lines into the retry prompt or returned `Error::Report`.

### What was traced
- All 19 changed/added non-tracker/non-plan files in `7ed0828..d8360cb`: `.gitignore`, `Cargo.toml`, `Cargo.lock`, `LICENSE-APACHE`, `LICENSE-MIT`, `rust-toolchain.toml`, `crates/orrery-cli/Cargo.toml`, `crates/orrery-cli/src/args.rs`, `crates/orrery-cli/tests/cli_smoke.rs`, `crates/orrery-core/Cargo.toml`, `crates/orrery-core/src/checkpoint.rs`, `crates/orrery-core/src/config.rs`, `crates/orrery-core/src/docker.rs`, `crates/orrery-core/src/lib.rs`, `crates/orrery-core/src/llm.rs`, `crates/orrery-core/src/mcp.rs`, `crates/orrery-core/src/plan.rs`, `crates/orrery-core/src/security.rs`, `crates/orrery-tui/Cargo.toml`.
- `build_http_client` / `build_http_client_with_env` / `is_loopback_host` and all `reqwest::Client` construction sites across `crates/` (`docker.rs`, `llm.rs`, `mcp.rs`, `lib.rs` — no remaining unmigrated `reqwest::Client::new()` callers).
- `CliContainerDriver::run_turn`, `remove_report_path`, and `read_cli_report`: non-zero exit handling (immediate `Error::Agent` without retry, cleanup of `report.toml`), symlink/directory/oversized/non-UTF-8 rejection, container removal before host file inspection.
- `SecretRedactor::register` deduplication, `redact_prefixed` alphanumeric boundary check and `xox` pattern, and `config.rs` `check_no_embedded_secret` / `secret_token_match` consistency across all callers.
- `checkpoint.rs` clippy iterator refactor (exact behavioral equivalence).
- Workspace verification: `cargo test --workspace` (629 passed, 0 failed), `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo fmt --all -- --check` all exited 0.
- Sensitive data check across all diff hunks: none found (test proxy uses RFC 5737 `192.0.2.1`; `Cargo.toml` uses public repository URL).

### What was not checked
- Live Docker / live HTTP proxy / live MCP integration tests (`--features live-backends`, ignored tests, or real `cargo publish --dry-run` / `cargo package` verification).
- TUI layout (no `crates/orrery-tui/src/` files changed in this range).
- Release profile build (`cargo build --release` with `strip = true` and `lto = "thin"`).

<!-- SEALED: Independent pass locked -->

## Contract pass

### Step-by-step verification
- **STEP 168 (`TASK-0091`):** Met. `crates/orrery-core/src/plan.rs` updated `167 -> 175` and `1..=167 -> 1..=175`.
- **STEP 169 (`TASK-0092`, advances `BUG-0030`):** Met. `Cargo.lock` updated `url` `2.5.8 -> 2.5.9` (and transitive `form_urlencoded` `1.2.2 -> 1.2.3`) with no manifest changes.
- **STEP 170 (`TASK-0093`, advances `BUG-0031`):** Met. `is_loopback_host`, `build_http_client_with_env`, `build_http_client` added in `lib.rs` and wired into `docker.rs`, `llm.rs`, and `mcp.rs`; public signatures and existing tests preserved.
- **STEP 171 (`TASK-0094`, advances `BUG-0032`):** Met. `MAX_CLI_REPORT_BYTES`, non-zero exit rejection + cleanup, `read_cli_report` symlink/regular-file/size/UTF-8 checks, `err.message()` TOML error sanitization, and all 4 required tests implemented.
- **STEP 172 (`TASK-0095`, advances `BUG-0033`):** Met. `SecretRedactor::register` deduplication, `xox` redaction, pre-prefix alphanumeric boundary checks in `security.rs` and `config.rs`, and all 4 required tests implemented.
- **STEP 173 (`TASK-0096`, advances `TASK-0085`):** Met. `LICENSE-MIT`, `LICENSE-APACHE`, `rust-toolchain.toml`, `.gitignore` (`.agents/`), root `Cargo.toml` metadata + `[profile.release]`, and all 3 crate manifests updated without touching `Cargo.lock`.
- **STEP 174 (`TASK-0097`, advances `TASK-0086`):** Met. `#[command(name = "orrery", version, about)]` added in `crates/orrery-cli/src/args.rs` and `version_flag_prints_package_version` smoke test added in `crates/orrery-cli/tests/cli_smoke.rs`.
- **STEP 175 (`TASK-0098`, advances `TASK-0087`):** **Deferred** (`orrery: env update needed`, `.phased/deferred/175.md`). `.github/workflows/ci.yml` was cleanly restored. The saved patch (`.git/phased/deferred/175.patch`) matches the contract; deferral was caused by missing `cargo-deny` / `cargo-llvm-cov` / `llvm-tools-preview` in the agent container environment required by `POST_GATE`.

### Out-of-plan changes, deferrals, and amendments
- **Unplanned fix (`fdb256b`, `TASK-0099`):** `crates/orrery-core/src/checkpoint.rs` refactored a range loop to `.iter().enumerate().take(old_len).skip(new_len)` to clear `clippy::needless_range_loop` under Rust 1.99.1 that was blocking `POST_GATE` across Phase Z. Behavior is identical; `TASK-0099` remains `pending` in `neb` and is ready to close.
- **Amendments:** None in `.phased/amendments/`. Two `phase-issue` restagings (`a296590`, `ae6e1f3`) occurred during the phase.
- **Working tree note:** Untracked `docs/` directory is present in the working tree (unrelated to Phase Z commits).

### Origins of Independent pass findings
1. **`crates/orrery-core/src/lib.rs:322-356`** (`test defect`) — **Origin: `plan`** (`TASK-0100`). STEP 170's `Tests:` section specified only the loopback bypass test and omitted non-loopback proxy routing / `no_proxy` coverage.
2. **`crates/orrery-core/src/llm.rs:1349-1360` / `3475-3510`** (`test defect`) — **Origin: `plan`** (`TASK-0101`). STEP 171's contract required not echoing raw contents on TOML parse errors, but `Tests:` only tested symlink sentinel non-leakage.

## Handoff

- **Verdict:** Pass with 1 deferred step (`STEP 175` / `TASK-0087`) and 2 low-severity test gaps; zero regressions or production defects in completed steps `168`–`174`.
- **High priority (deferred):**
  - `TASK-0087` / `TASK-0098` (`STEP 175`): Re-run `.github/workflows/ci.yml` upgrade after updating the Orrery agent container image with `cargo-deny`, `cargo-llvm-cov`, and `llvm-tools-preview` (or verify on host).
- **Low priority (new from Phase Z review):**
  - `TASK-0100`: Non-loopback proxy routing / `no_proxy` test for `build_http_client_with_env` (`crates/orrery-core/src/lib.rs`).
  - `TASK-0101`: Invalid regular-file `report.toml` non-leakage test (`crates/orrery-core/src/llm.rs`).
- **Ready to close on approval:** `BUG-0030`, `BUG-0031`, `BUG-0032`, `BUG-0033`, `TASK-0085`, `TASK-0086`, `TASK-0099`.
- **Decisions for user:**
  - Confirm whether to update the Orrery agent container image before re-scheduling `STEP 175` (`TASK-0087`), or split `POST_GATE` for host-only tool checks.
  - Decide whether to keep or remove untracked `docs/` in the working tree.
