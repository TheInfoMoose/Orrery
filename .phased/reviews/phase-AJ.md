# Phase AJ review

Range: `3997919bb3e3804c6318e7c05bfd726ef8b5c934..e5f035e33513fb6593b2a0a7baaa1abf8494816e`

## Independent pass

Changed code files inspected in full:
- `crates/orrery-core/src/plan.rs`
- `scripts/phased-step.sh`
- `scripts/validate-step.sh`

Static & runtime checks run during independent pass:
- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo test --workspace`: pass (all unit & integration tests green)
- `bash -n scripts/phased-step.sh scripts/validate-step.sh`: pass
- Isolated temporary git repo tests exercising `validate-step.sh start 7AB --no-gate`, `phased-step.sh amend`, and malformed `.tracker/**/item.toml` handling in `phased-step.sh new-phase`.

### Findings

1. **`scripts/phased-step.sh:395-437` (interacting with `536-547`) — `amend` writes `.phased/amendments/<ID>.toml` and locks `amend_hash` before validating amendment arguments (`new defect`)**
   - **Trigger:** Run `scripts/phased-step.sh amend <ID> --lapse L1 --reason "fix gate" --post-gate "true"` where `--post-gate` violates `read_amendment` (e.g., drops a required `grep`, omits `Base gate`, contains a newline, or contains `|| true`) or `--reason` is whitespace-only (`"   "`).
   - **Effect:** Lines 410–423 write `.phased/amendments/<ID>.toml` to disk before validating it, then invoke `check`. Inside `check`, line 540 writes the SHA-256 of the invalid file to `.git/phased/steps/<ID>/amend_hash` *before* `read_amendment` rejects it (and `check` also still executes the rejected `post_gate` command via `bash -c` because `read_amendment` prints `POST_GATE\t...` alongside `ERR`). The step is then wedged: re-running `amend --lapse ...` exits 2 (`already exists; refusing to overwrite`), and even manually fixing `.phased/amendments/<ID>.toml` and running `amend <ID>` or `check <ID>` fails with `changed after its first use; one amendment per step` until `.git/phased/steps/<ID>/amend_hash` is manually removed or the step is deferred.

2. **`scripts/phased-step.sh:194-196` and `282-284` — Malformed non-UTF-8 `.tracker/**/item.toml` still leaks a Python traceback with exit 1 (`new defect`)**
   - **Trigger:** Any `.tracker/**/item.toml` contains invalid UTF-8 bytes (e.g., `\xff\xfe`) and `phased-step.sh new-phase`, `check`, `commit`, or `defer` runs.
   - **Effect:** `p.read_text()` raises `UnicodeDecodeError` (a `ValueError` subclass, not `tomllib.TOMLDecodeError` or `OSError`), bypassing the `except (tomllib.TOMLDecodeError, OSError)` handler, printing a raw Python traceback, and exiting `1` instead of the script's documented `exit 2` setup/data error code (same for valid TOML where `item` is non-table, raising `AttributeError`).

3. **`scripts/phased-step.sh:410-423` — New embedded `python3` block added to `phased-step.sh` (`new defect`)**
   - **Trigger:** Inspecting `scripts/phased-step.sh` `amend` implementation against the workspace permanent language policy (`language-priority.md`, which explicitly prohibits embedding `python3` blocks in permanent shell scripts including `phased-step.sh`).
   - **Effect:** Adds a fourth embedded `python3 -I` block to serialize 3–4 flat TOML string assignments (`step`, `lapse`, `reason`, optional `post_gate`), expanding Python dependency inside `phased-step.sh` rather than avoiding new Python blocks.

4. **`crates/orrery-core/src/plan.rs:647` — Word-boundary negative test case does not exercise the boundary guard (`test defect`)**
   - **Trigger:** `docs_use_plain_technical_wording` asserts `assert_eq!(find_banned_doc_term("unlocked_slots and secret"), None);`.
   - **Effect:** Neither `"unlocked_slots"` nor `"secret"` contains any entry of `BANNED_TERMS` as a substring. If the identifier-boundary checks (`before_ok && after_ok` at lines 626–628) were removed or broken, this assertion would still pass. A real boundary test input (e.g., `"retrospective"` or `"my_phosphor_id"`) is needed to actually test word-boundary matching.

5. **`scripts/phased-step.sh:46` (lines `8-18`) — `usage()` truncates the options sentence mid-clause (`old bug`)**
   - **Trigger:** Invoke `scripts/phased-step.sh` with missing or invalid arguments.
   - **Effect:** `sed -n '8,17p'` ends on line 17 (`Options for every mode: --plan <path> (default $PHASED_PLAN, else`), cutting off line 18 (`STEPPED_IMPLEMENTATION_PLAN.md)...`). Shifting `8,16p` to `8,17p` for the new `amend` line preserved the pre-existing mid-sentence truncation.

### Not checked in independent pass
- Documentation diffs (`README.md` and `ORRERY_TECHNICAL_SPECIFICATION.md`), deferred to the post-seal contract pass per blind-review exclusion of docs.
- End-to-end execution of `phased-step.sh amend` against a live `.tracker/` calling `neb close`.
- `shellcheck` static analysis (`shellcheck` is not installed in this environment).
- Untracked `docs/` directory currently present in the working tree.

<!-- SEALED: Independent pass locked -->

## Contract pass

Phase AJ artifacts inspected post-seal:
- `STEPPED_IMPLEMENTATION_PLAN.md` (roadmap header, `### Up Next`, `STEP 241`, `STEP 242`)
- `.orrery/phase.toml`
- `.rocket/components/{scripts,docs,orrery_core}.toml`
- `~/.local/bin/neb --root /srv/devshare/Orrery list --json` (read-only)
- `git log --stat 3997919bb3e3804c6318e7c05bfd726ef8b5c934..HEAD`
- Diffs of `README.md`, `ORRERY_TECHNICAL_SPECIFICATION.md`, and `.tracker/project.toml`
- `.github/workflows/ci.yml`, `crates/orrery-core/src/config.rs` (`SETTABLE_KEYS`), `crates/orrery-tui/src/app.rs` (`Modal::Settings` / `Modal::CatalogList`)

### Contract verification
- **STEP 241 (`TASK-0174`, `4fc7727`)**: All `Contract & Behavior` and `Must still work` items satisfied (`amend` subcommand, `--lapse`/`--reason`/`--post-gate`/`--no-gate`, snapshot check, no-overwrite guard, check-then-commit chaining, `tomllib.TOMLDecodeError`/`OSError` explicit handling in `new-phase` and `find_task`, `# shellcheck disable=SC2053` preserved, `validate-step.sh` `STEP_ID` regex widened to `^[0-9]+[A-Z]*$`).
  - Minor positive deviation: `amend` re-invokes resolved absolute `$SELF` instead of raw `"${BASH_SOURCE[0]}"`, which avoids relative-path breakage after `cd "$ROOT"`.
- **STEP 242 (`TASK-0175`, `7b1fd3c`)**: All `Contract & Behavior` and `Must still work` items satisfied (`README.md` covers `orrery --version`, RON theme layering & `orrery theme list`, TUI `Settings` catalog browser/editor + keychain refs, §9.20.5 `StepKind::User` continuation, `limits.live_stream_max_files` and updated `twelve` settable keys matching `SETTABLE_KEYS`, all 7 `.github/workflows/ci.yml` gates verbatim, `scripts/phased-step.sh amend`, plain technical wording; `docs_use_plain_technical_wording` test added in `crates/orrery-core/src/plan.rs`).
- **`[USER] AJ-1` (`TASK-0090`, `e5f035e`)**: Reconciled `ORRERY_TECHNICAL_SPECIFICATION.md` (§3, §3.1, §4, §4.1, §6.2–§6.5, §7, §8, §9.10, §9.18.5, §9.19.5, §9.19.8, §9.24.3, plus consolidated §9.31 Phases Z–AJ summary) and added `crates/orrery-core/src/theme.rs` to `.tracker/project.toml` (verified complete file inventory parity against `crates/`).
- **Deferrals / Amendments in Phase AJ**: None.
- **Unrequested changes**: None.
- **Validator deviations**: None.

### Origin attribution for independent findings
1. Finding 1 (`scripts/phased-step.sh:395-437`, `536-547`): **`coder`** (interacting with **`pre-existing`** `amend_hash` lock ordering in `check` at line 540).
2. Finding 2 (`scripts/phased-step.sh:194-196`, `282-284`): **`plan`** (STEP 241 specified catching `tomllib.TOMLDecodeError` and `OSError` literally without `UnicodeDecodeError` or non-table `item`).
3. Finding 3 (`scripts/phased-step.sh:410-423`): **`coder`** (added a fourth embedded `python3 -I` block despite `language-priority.md`).
4. Finding 4 (`crates/orrery-core/src/plan.rs:647`): **`plan`** (STEP 242 explicitly gave `"unlocked_slots"` / `"secret"` as negative examples even though neither contains any `BANNED_TERMS` entry as a substring; finding retained per review rules).
5. Finding 5 (`scripts/phased-step.sh:46`): **`pre-existing`** (`8,16p` truncated mid-sentence prior to Phase AJ; shifted to `8,17p`).

## Finding Triage Cards

### Card 1 — `amend` writes file and locks `amend_hash` before validating amendment arguments
- **Class:** `new defect`
- **Origin:** `coder` (interacting with `pre-existing` `check` line 540)
- **Location:** `scripts` — `scripts/phased-step.sh:395-437`, `scripts/phased-step.sh:536-547`
- **Impact:** Concrete runtime defect — a typo in `--post-gate` (or whitespace `--reason`) writes an invalid `.phased/amendments/<ID>.toml`, locks `.git/phased/steps/<ID>/amend_hash` to its hash, executes the rejected `post_gate` anyway, and permanently wedges the step against retrying `amend` or `check` until `amend_hash` is manually removed or the step is deferred.
- **Fix sketch:** Validate candidate amendment fields (trimmed non-empty `reason`, zero `ERR` lines from `read_amendment`) before creating `$AMEND` and before writing `${SNAP}/amend_hash` in `check` (and ignore `POST_GATE` output when `ERR` is present). Blast radius: `scripts/phased-step.sh` (1 file).
- **Recommended disposition:** `[backlog]` (or `[next-phase]` if operator prefers a 1-step `AJ2` fix before Phase AK; see Decision Brief).

### Card 2 — Non-UTF-8 or non-table `.tracker/**/item.toml` leaks Python traceback with exit 1
- **Class:** `new defect`
- **Origin:** `plan`
- **Location:** `scripts` — `scripts/phased-step.sh:194-196`, `scripts/phased-step.sh:282-284`
- **Impact:** Concrete runtime edge case (low severity) — binary/non-UTF-8 bytes or a non-table `item` value in `.tracker/**/item.toml` bypasses `(tomllib.TOMLDecodeError, OSError)` and exits `1` with a Python traceback instead of documented `exit 2`.
- **Fix sketch:** Catch `(tomllib.TOMLDecodeError, OSError, UnicodeDecodeError)` and verify `isinstance(item, dict)` before calling `.get(...)`, printing path + error to stderr and exiting `2`. Blast radius: `scripts/phased-step.sh` (1 file).
- **Recommended disposition:** `[backlog]` — low-severity corruption edge case; invalid TOML syntax already exits `2` cleanly.

### Card 3 — New embedded `python3 -I` block added inside `scripts/phased-step.sh`
- **Class:** `new defect`
- **Origin:** `coder`
- **Location:** `scripts` — `scripts/phased-step.sh:410-423`
- **Impact:** Policy conformance debt against `language-priority.md` (no runtime regression on hosts with `python3`, which `scripts/phased-step.sh` already uses at lines 153, 276, 297).
- **Fix sketch:** Replace the 14-line `python3 -I` TOML writer in `amend` with a POSIX/Bash basic-string escaper (or retire `scripts/phased-step.sh` once Phase AK's native Rust phased lifecycle ships). Blast radius: `scripts/phased-step.sh` (1 file).
- **Recommended disposition:** `[backlog]` (or `[drop]` if `scripts/phased-step.sh` will be retired by Phase AK `FEAT-0008`/`FEAT-0009`).

### Card 4 — `docs_use_plain_technical_wording` boundary negative assertion does not test word boundaries
- **Class:** `test defect`
- **Origin:** `plan`
- **Location:** `orrery_core` — `crates/orrery-core/src/plan.rs:647`
- **Impact:** `synthetic/test-only` — `"unlocked_slots and secret"` contains none of `BANNED_TERMS` as a substring, so deleting the `before_ok && after_ok` boundary checks would not fail the unit assertion.
- **Fix sketch:** Add a boundary-exercising negative assertion such as `assert_eq!(find_banned_doc_term("retrospective and my_phosphor_id"), None);`. Blast radius: `crates/orrery-core/src/plan.rs` (1 line).
- **Recommended disposition:** `[backlog]` — test-only tightening with zero runtime impact.

### Card 5 — `usage()` truncates the options sentence mid-clause
- **Class:** `old bug`
- **Origin:** `pre-existing`
- **Location:** `scripts` — `scripts/phased-step.sh:46`
- **Impact:** Minor cosmetic output truncation (`(default $PHASED_PLAN, else`) on invalid CLI arguments.
- **Fix sketch:** Adjust `sed -n '8,17p'` to `sed -n '8,19p'` (or `8,15p`). Blast radius: `scripts/phased-step.sh` (1 line).
- **Recommended disposition:** `[drop]` — trivial pre-existing cosmetic issue.

## Handoff

- **Verdict:** PASS (`STEP 241`, `STEP 242`, `[USER] AJ-1`; Option A approved)
- **Closed `Advances:` items:** `TASK-0084` (`4fc7727`), `TASK-0090` (`e5f035e`)
- **Filed `next-phase` items:** none
- **Filed `backlog` items (by priority):**
  - `[medium]` `BUG-0096` (`backlog/scripts`): `phased-step.sh amend` writes file and locks `amend_hash` before validating arguments
  - `[low]` `BUG-0097` (`backlog/scripts`): `phased-step.sh` leaks Python traceback (`exit 1`) on non-UTF-8 or non-table `item.toml`
  - `[low]` `TASK-0176` (`backlog/scripts`): remove embedded `python3` block from `phased-step.sh amend`
  - `[low]` `TASK-0177` (`backlog/orrery_core`): exercise word-boundary guard in `docs_use_plain_technical_wording`
- **Deferred steps to re-split:** none
- **Open items / next phase:** `.rocket/` synced via `rktb pull`; proceed directly to Phase AK (`FEAT-0008`/`FEAT-0009`/`FEAT-0010` native phased lifecycle). Optional cleanup: `FEAT-0011` (`scripts`) remains `open` with all phase tasks closed.
