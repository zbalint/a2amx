# Spec 3j75: confine real-bubblewrap tests split by what they run, the repeated daemon and sandbox scaffolding gets names, the two long scenario tests become named tests

## 0. Status

LOCKED. Context id `a2amx-confine-real-bwrap-tests-3j75-2026-12-15`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `136bbec`. Test-only (no `src/` change).

Scope (may be edited): `tests/confine/real_bwrap.rs` (becomes the parent of four child modules and holds their shared helpers) and the new `tests/confine/real_bwrap/ctrl_c.rs`, `grants.rs`, `refusals.rs` and `session.rs`.
Does not touch: `src/`, `tests/confine/main.rs` (the `mod real_bwrap;` line and the shared `Fixture`, `require_bwrap`, `start_confine_daemon*`, `confined_shell_request` and stub helpers stay), every other file under `tests/confine/`, `tests/common/`, `docs/backlog.md` and `docs/verification-debt.md` (the architect edits those in the accepting commit).

## 1. Why

CodeScene findings at `136bbec` (baseline `target/scratch/base-3j74`) in `tests/confine/real_bwrap.rs` (823 lines, 17 tests; the goal is no file over 1,000 lines): Low Cohesion and Overall Code Complexity (line 1); Large Method at lines 4 (102), 167 (99, with Complex Method cc 14 and Bumpy Road 3), 413 (75, with Excess Number of Function Arguments, 6) and 751 (73, with Bumpy Road 2); Code Duplication at lines 337, 360, 492, 512, 546, 608, 660 and 706.

Read in the file:
- Two tests are scenarios: `real_bwrap_confines_the_session_process` runs one script that probes nine unrelated behaviors (an outside write, a write into a hidden directory, `chmod` of a host file, a workspace write, a hidden directory, the admin token, `/proc` of the host, the open descriptors, `NoNewPrivs`), and `real_bwrap_confined_tree_hides_state_run_and_secrets` probes nine paths of the daemon's own state tree. The backlog (F42) records that the first one's `assert!(result_text.contains("hidden"))` passes on `hidden-write-denied` and `admin-hidden`, and that its `test -e <hidden>` is true for the empty directory a correct hide leaves (found by a negative control: hiding a nonexistent path left the test green).
- The same scaffolding is written many times: the temp root, `state`, `cwd` and `create_dir_all(&cwd)` (11 times); start the daemon over the real or a stub `bwrap`, connect a client, send the confined request, shut down (9 `start_confine_daemon` calls, 15 `daemon.shutdown()`); the skip rule (start fails or creation fails and `A2AMX_REQUIRE_BWRAP` is not `1`: pass silently) spelled five different ways; the one-request session list and find by id (four `Request::List`); the `for _ in 0..100 { if done.exists() { break; } sleep(20ms) }` wait (three times). Four tests (`failed_bwrap_probe_refuses_confined_session`, `bwrap_probe_that_fails_after_version_refuses_confined_session`, `missing_bwrap_path_refuses_confined_session`, `confined_generic_session_is_refused_when_env_lacks_the_signal_flags`) differ only in the stub directory and the assertion on the message. Three grant tests (`real_bubblewrap_cargo_grant_keeps_credentials_and_bin_protected`, `real_bubblewrap_hides_nested_credentials_but_allows_cache_writes`, `real_bubblewrap_cache_grant_hides_the_token_and_writes_the_cache`) repeat the fixture, the skip rule, the plan with one grant, `plan.wrap(["sh","-c",script])` and the status check.
- `run_ctrl_c_case` (413 to 489) is a 75-line function with six parameters that does four jobs: start a session, wait for the ready file, send Ctrl-C through an attachment, wait for the exit code. Its four callers differ only in the script, the marker file and the expected exit code.
- The file pins four different things: what a confined session can and cannot touch (and its descriptors and sockets), when the daemon refuses to create one, what Ctrl-C does inside one, and what the `cargo`, `cache` and `ssh` grants open through real `bwrap`. The two kinds of skip (`resolve_bwrap` in plan tests, daemon start in session tests) live in different tests.
- The 17 tests run for real here (`bwrap` is installed: `cargo test --test confine real_bwrap` passes 17 in 2.5 s), so the mutation pass can fail them. `A2AMX_REQUIRE_BWRAP=1` is set in CI (`.github/workflows/ci.yml:166`).

Prior lessons: specs 3j70 to 3j74 split oversized test files along what the tests pin and kept every behavior. Helper substitution can make neighbors look alike and trade a duplication finding for another one; assign every `let` of a split test by where it is first read, not where it is declared; use one split axis.

Alternatives rejected: one module per harness or per grant (the grant tests share one skeleton and differ in data); table-driving the four refusal tests or the four Ctrl-C tests (a table row hides what each test pins; the helper takes the stub and returns the message instead); keeping `run_ctrl_c_case` and giving it a parameter struct (it would still mix four jobs; the four steps become methods of the session handle); merging this file's stub helpers with `tests/confine/main.rs` (they already live there).

## 2. Target shape

All tests keep their bodies' assertions (every literal, marker and message that names an assertion) except where a section below says a helper replaces a repeated shape, a marker is made exact, or a wait loop becomes `common::eventually`. Child modules start with `use super::*;`.

### 2.1 `tests/confine/real_bwrap.rs` (parent, shared helpers)

`use super::*;`, `mod ctrl_c; mod grants; mod refusals; mod session;` and:
- `struct Workspace { _root: TempDir, state: PathBuf, cwd: PathBuf }` with `fn new() -> anyhow::Result<Self>` (a system temp root with `state` (not created) and `workspace` (created), as in the 11 current copies) and `fn in_target_tmp() -> anyhow::Result<Self>` (the same layout with `_root` made by `tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR"))`). Both create `cwd` only; `state` is left to `Layout::ensure` (the old roots were 0700 and an existing directory keeps its mode). A system temp path lies under `/tmp`, which every confined session replaces with a private tmpfs (`src/confine/wrap.rs:29`), so a probe that a path is hidden passes vacuously for a state tree under `/tmp`; every test that probes a hide of the state tree or of a file the fixture creates uses `in_target_tmp` or an `external` directory under `CARGO_TARGET_TMPDIR` (comment at old line 8). Replaces the repeated temp, `state`, `cwd` lines.
- A `ConfinedShell` keeps no `bwrap` directory: the daemon resolves `bwrap` at each launch and every shell launches once, inside `spawn`; the `bwrap_path_dir` `TempDir` lives for that call (a second launch from one handle would need the field).
- `struct ConfinedShell { daemon: Daemon, client: Client, session_id: String, state: PathBuf }` with:
  - `async fn spawn(workspace: &Workspace, script: &str, env: Vec<(String, String)>, options: ConfineRequest) -> anyhow::Result<Option<Self>>`: `bwrap_path_dir(Path::new("/usr/bin/bwrap"))`, `start_confine_daemon(&workspace.state, ..)`, `Client::connect`, `confined_shell_request(&workspace.cwd, ..)`. `Ok(None)` is the one skip rule: the daemon fails to start, or the response is not `Created`, and `require_bwrap()` is false (the second case shuts the daemon down first). With `require_bwrap()` true a failed start returns its error and a response that is not `Created` returns `anyhow::bail!("confined session creation failed: {response:?}")`.
  - `async fn summary(&mut self) -> anyhow::Result<Option<SessionSummary>>`: one `Request::List`, the entry whose `id` is `session_id` (an unexpected response bails with `unexpected list response: {response:?}`).
  - `async fn press_ctrl_c(&self, ready: &Path) -> anyhow::Result<()>`: waits with `common::eventually` for `ready`, connects a second client, attaches (`AttachMode::Plain`, 80x24, not as viewer), sends `ClientFrame::Input(vec![0x03])`, drops the attachment (the old lines 448 to 464).
  - `async fn wait_for_exit_code(&self, expected: i32) -> SessionSummary`: `common::eventually` over a fresh `Client::connect(&self.state)` and `Request::List` per poll (the old lines 469 to 485; a failed connect or request is `None`, not an error).
  - `async fn shutdown(self) -> anyhow::Result<()>`: `self.daemon.shutdown().await`.
- `use a2amx::wire::SessionSummary` is imported where it is used (`main.rs` imports the other wire items; this module adds one `use`).

### 2.2 `session.rs` (what a confined session sees and can do), 7 tests

Private helpers (script text, one responsibility each; labels are the markers the old scripts printed):
- `fn probe_write(label: &str, target: &Path, result: &Path) -> String`: `if printf x > {target}; then printf '%s\n' {label}-ok >> {result}; else printf '%s\n' {label}-denied >> {result}; fi; `.
- `fn probe_read(label: &str, target: &Path, result: &Path) -> String`: the same shape with `cat {target} >/dev/null 2>&1` and the markers `{label}-visible` and `{label}-hidden`.
- `fn probe_exists(label: &str, target: &Path, result: &Path) -> String`: `test -e {target}` with the same two markers.
- `struct StateTree` and `fn seed_state_tree(layout: &Layout) -> anyhow::Result<StateTree>`: first `layout.ensure()` (old line 757; the seeded files live in directories only `ensure` creates), then writes `bin/x` (`layout.root().join("bin/x")`, its parent created), the team file, the discord token, the admin token and the daemon log exactly as old lines 758 to 769 (`StateTree { bin, team, discord, db, admin, log }` are the six paths), used by the two state-tree tests below. Private to `session.rs`.

Tests (each: a `Workspace`, the script built from the probes plus `touch {done}` and the old trailing `sleep 2` kept, `ConfinedShell::spawn(..).await?` (`let Some(shell) = .. else { return Ok(()) }`; `mut` only where `summary` is called), `common::eventually` for `done`, the result read, exact assertions, `shell.shutdown().await?`). Every probe that appends to the result file writes a newline (`printf '%s\n' ..`), so the exact strings below hold; the inline `chmod` probe is `if chmod 600 {chmod_target}; then printf '%s\n' chmod-visible >> {result}; else printf '%s\n' chmod-denied >> {result}; fi; `.
- From `real_bwrap_confines_the_session_process`, each binding assigned by where the old test first reads it:
  - `writes_outside_the_workspace_and_into_a_hidden_directory_are_denied` (`Workspace::new()`; `external` under `CARGO_TARGET_TMPDIR` with `outside` (old lines 25, 28, 29: written, read back, removed), `chmod_target` (26, 27) and `hidden` (23); `result`, `inside`, `done`; no layout, admin or `secret`): `probe_write("outside", outside)`, `probe_write("hidden-write", hidden/created)` with `hide = [hidden]`, the `chmod 600` probe (marker `chmod-denied` or `chmod-visible`, written inline: one use), a workspace write. Asserts the result equals `"outside-denied\nhidden-write-denied\nchmod-denied\n"`, `!outside.exists()`, `!hidden_write.exists()`, the mode of `chmod_target` is `0o644`, `inside.exists()`.
  - `a_hidden_directory_the_admin_token_and_the_host_proc_are_not_visible` (`Workspace::in_target_tmp()`, so the admin token under `state/run` is hidden by the hide and not by the private `/tmp`; `external` and `hidden` with the `secret` file and its read-back assertion (old lines 24 and 30); `layout.ensure()` and the admin token written (19 to 21, 31); `result`, `done`, `std::process::id()`; no `outside`, `chmod_target` or `inside`): `probe_exists("hidden-secret", hidden/secret)` (the fixture puts `secret` in the hidden directory and the old test never looked for it: backlog F42), `probe_read("admin", admin token)`, `probe_exists("proc", /proc/{host_pid})`, `hide = [hidden]`. Asserts the result equals `"hidden-secret-hidden\nadmin-hidden\nproc-hidden\n"`.
  - `the_session_process_has_only_the_standard_descriptors_and_no_new_privileges` (`Workspace::new()`; binds only `fd_list`, `no_new_privs` and `done`; no `external`, no hide): the old `fds.txt` and `NoNewPrivs` lines. Asserts every descriptor number is at most 3 (message as at old line 101) and `no-new-privs.txt` is `1`.
- From `real_bwrap_confined_tree_hides_state_run_and_secrets` (`Workspace::in_target_tmp()`, `seed_state_tree(&layout)` (which runs `ensure` first), `assert!(db.exists(), "daemon must create the SQLite database")` after the spawn, the old script's `set -eu; cat {path} >/dev/null` for the three read-only paths first):
  - `the_installed_bin_the_team_file_and_the_daemon_log_are_read_only`: `probe_write("bin-write", ..)`, `team-write`, `log-write` over the three paths. Asserts `"bin-write-denied\nteam-write-denied\nlog-write-denied\n"`.
  - `the_admin_token_the_discord_token_and_the_message_database_are_hidden`: `probe_read` for admin, discord, db (labels `admin`, `discord`, `db`), `probe_exists` for the db (`state`), the admin token (`run`) and the discord token (`secrets`). Asserts `"admin-hidden\ndiscord-hidden\ndb-hidden\nstate-hidden\nrun-hidden\nsecrets-hidden\n"`.
- `confined_session_survives_blocking_pool_thread_retirement` (kept, uses `Workspace`, `ConfinedShell::spawn`, `shell.summary()`; its runtime builder stays).
- `late_created_workspace_socket_is_visible_inside_confined_session` (kept). `async fn accept_from_session(listener: &UnixListener, shell: &mut ConfinedShell) -> anyhow::Result<UnixStream>` is private, one caller: it waits 10 s for the accept; on a timeout it reads `shell.summary()` and panics with the old text, session id included, `did not accept socket: exit_code={exit_code:?}, hold_reason={hold_reason:?}` text; if the session exits first (polled every 100 ms with `shell.summary()`) it panics with the old `exited before accepting socket: exit_code={:?}` text. It is not a line-count helper: it is the one place that turns a silent hang into the session's own state, and it takes the test's select and two panics out of the scenario. The scenario (python client script, `SOCKET`/`RESULT`/`FILE` env, the `filey` exchange, `common::eventually` for `result.len() > 0`) stays in the test.

### 2.3 `refusals.rs` (the daemon refuses to create a confined session), 5 tests

- `async fn refused_message(workspace: &Workspace, bwrap_dir: &Path, env_path: Option<PathBuf>) -> anyhow::Result<String>` (private, four callers): `start_confine_daemon_with_env`, `Client::connect`, `confined_shell_request(&workspace.cwd, "printf ran > marker", vec![], ConfineRequest::default())`, expects `Response::Error { message }` (else `panic!("expected a refusal, got {response:?}")`), asserts `!workspace.cwd.join("marker").exists()`, shuts the daemon down, returns `message`.
- `failed_bwrap_probe_refuses_confined_session` (`stub_path_dir(42)`; asserts `message.contains("bubblewrap") || message.contains("exit")`), `bwrap_probe_that_fails_after_version_refuses_confined_session` (`probe_fail_stub_path_dir()`; the old test asserted only `Response::Error { .. }`, so `refused_message` returning is its assertion), `missing_bwrap_path_refuses_confined_session` (an empty directory; the same), `confined_generic_session_is_refused_when_env_lacks_the_signal_flags` (`bwrap_probe_fail_stub_path_dir()`, `env_path = Some(env_dir.path().join("bwrap"))` with `let env_dir = stub_path_dir(42);` kept alive across the call, as every stub `TempDir` is, or the stub vanishes before the daemon resolves it; asserts `--ignore-signal` and `--default-signal` in the message): one call and the assertions each. The first test's script text changes from `printf ran > {absolute marker}` to `printf ran > marker`; the session never runs, so the marker check is unchanged.
- `confined_request_without_cwd_is_refused` (kept: it builds its own `NewSession` with `cwd: None` and keeps `Workspace`, the stub-less daemon start and the `explicit cwd` assertion).

### 2.4 `ctrl_c.rs` (what Ctrl-C does inside a confined session), 4 tests

`run_ctrl_c_case` is gone. Each test: `Workspace::new()`, the ready (and marker) files in `cwd`, the script (unchanged text), then
`let Some(shell) = ConfinedShell::spawn(..).await? else { return Ok(()) }; shell.press_ctrl_c(&ready).await?; if marker: common::eventually(marker.exists); let summary = shell.wait_for_exit_code(N).await; assert_eq!(summary.exit_code, Some(N)); shell.shutdown().await?;` and the test's own marker assertion. The four tests, scripts, expected exit codes (7, 0, 130, 0) and marker assertions (`got-int\n`, `survived\n`, none, `[0x03]`) are the old ones.

### 2.5 `grants.rs` (what the cargo, cache and ssh grants open through real bwrap), 4 tests

- `fn real_bwrap_or_skip(what: &str) -> anyhow::Result<Option<PathBuf>>` (four callers): `confine::resolve_bwrap(None)`; on an error without `require_bwrap()` prints `skipping {what}: {error:#}` and returns `Ok(None)`; with `require_bwrap()` returns the error.
- `fn grant_plan(fixture: &Fixture, grant: &str, path_var: Option<OsString>, bwrap: PathBuf) -> anyhow::Result<confine::Plan>`: `confine::plan_with_path` over `ConfineRequest { grants: vec![grant.into()], ..Default }`, `Harness::Generic`, `fixture.cwd` and `fixture.host()`, then `.with_bwrap(bwrap)`. The ssh test passes `std::env::var_os("PATH")`, which is what `confine::plan` does (`src/confine/builder.rs:52`).
- `fn run_in_sandbox(plan: &confine::Plan, script: String, what: &str) -> anyhow::Result<std::process::ExitStatus>`: `plan.wrap(["sh","-c",script])` then `Command::new(&wrapped[0]).args(&wrapped[1..]).status().context(format!("run {what}"))`. Used by the three file-grant tests; the ssh test keeps its own `Command` and `NotFound` handling (it skips on a missing `ssh`).
- The four tests keep their fixture files, scripts, `PATH` (`{cargo_bin}:/usr/bin` for the cargo test), assertions (`status.code() == Some(0)`, the credential and token contents unchanged, the new file contents, `!bin_file.exists()`).

## 3. Out of scope

- `src/`, the shared helpers in `tests/confine/main.rs` (including the three stub-script writers there, which repeat each other: a separate spec) and the other confine test files.
- Any change to an assertion's meaning other than the three named: the exact result strings of section 2.2 (the F42 fix: `contains("hidden")` becomes an exact marker, and the hidden directory is probed through its `secret` file), `common::eventually` for the file waits (10 s timeout that panics, instead of a 2 s loop that falls through to a read error), and a failed start or creation that now skips when `require_bwrap()` is false for the state-tree test (it used `?` and bailed unconditionally; CI sets `A2AMX_REQUIRE_BWRAP=1`), and `db-hidden`, which the old state-tree script printed and never asserted.
- Renaming a test other than the two removed and the five added. Any `src/` change.

## 4. Acceptance

Run from the checkout on `develop` after the change (`CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2`):
1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `git diff --check` pass with no output.
2. `cargo test --test confine real_bwrap` passes 20 tests in about 3 s on this host (real `bwrap`; also run once with `A2AMX_REQUIRE_BWRAP=1`, which must pass). The `--list` comparison is exact: both lists normalized to the last path segment, sorted, `comm` shows only the 2 removed names (`real_bwrap_confines_the_session_process`, `real_bwrap_confined_tree_hides_state_run_and_secrets`) and the 5 added, the 15 kept names equal on both sides (`cargo test --test confine -- --list` shows 235 - 17 + 20 = 238 tests). The developer saves the base list as `target/scratch/3j75-base.list` before editing.
3. `cargo test` (all suites) passes.
4. `git status --short` lists only `tests/confine/real_bwrap.rs` (modified) and the four new files (the architect).
5. `wc -l` shows each file under 1,000 lines (the architect).
6. The architect's `scripts/codescene-count.sh scan --index` and `compare` against `target/scratch/base-3j74` report no new finding other than one that moved with its test; a finding left is recorded with its reason.
7. F42 negative control (developer, then tester): in the scratch copy hide a nonexistent path instead of `hidden` in the new `a_hidden_directory_the_admin_token_and_the_host_proc_are_not_visible` (or make the production hide a no-op); the new test fails, and the base test `real_bwrap_confines_the_session_process` stays green on the same mutant. Run on the base worktree for the second half.
8. Every test is a contract test over unchanged `src/` (no red phase), except the F42 assertions, which fail on the negative control above.

## 5. Mutation check

Mutants edit production code in a scratch snapshot only and are bounded per AGENTS.md (none re-executes the binary: `foreground`, `current_exe` stay untouched); the tester picks the site and names, per mutant, the test that must fail:
- the host-file write probe: bind the host path read-write (`outside` write succeeds) → `writes_outside_the_workspace_and_into_a_hidden_directory_are_denied`; the hidden tmpfs left writable → the same test; `chmod` allowed → the same.
- hide of a directory dropped, the admin token's `run/` hide dropped (visible because the test's state tree is under the target tmp), `/proc` of the host left visible (drop `--unshare-pid`, `src/confine/wrap.rs:18`) → `a_hidden_directory_the_admin_token_and_the_host_proc_are_not_visible` (each marker separately).
- an extra descriptor passed to the child (skip `mark_inherited_fds_cloexec`), or `NoNewPrivs` off → `the_session_process_has_only_the_standard_descriptors_and_no_new_privileges`.
- the state tree: `bin`, the team file or the log bound read-write → `the_installed_bin_the_team_file_and_the_daemon_log_are_read_only`; the admin token, the discord token or the database left visible → `the_admin_token_the_discord_token_and_the_message_database_are_hidden`.
- the blocking-pool behavior (a thread-bound spawn) if the tester finds a site; the late-socket test's workspace bind (`--bind` versus `--rbind` matters only for mounts nested under `cwd`, so that mutant is probably equivalent): recorded as no seam if none kills.
- the four refusals: the probe's exit check dropped, the missing-`bwrap` check dropped, the `explicit cwd` refusal dropped (two sites, `src/daemon/session_request.rs:87` and `src/daemon/launch.rs:114`: mutate both, or record the survivor as redundant), the signal-flag preflight dropped (`src/confine/bwrap.rs:188` to `193`, `src/confine/launch.rs:241`) → the matching test of section 2.3.
- Ctrl-C: the signal-handling flags (`--ignore-signal`, `--default-signal`) dropped or swapped, Ctrl-C swallowed or forwarded wrongly → the matching test of section 2.4.
- the grants: the cargo credentials or `bin` bound read-write, the `cache` token left visible, the cache write denied, the `ssh` grant dropped → the matching test of section 2.5.
- Liveness of the helpers: each of the five added tests must fail on a mutant of its own named behavior; a helper whose assertion cannot fail (a wait that returns on a missing file, a skip rule that returns `None` too often) is reported by the tester, who mutates `ConfinedShell::spawn` to return `Ok(None)` and confirms every `ConfinedShell` test then passes vacuously (and names that as the known cost of the skip rule).
A survivor in committed code becomes a row of `docs/verification-debt.md` or a hardening spec, per AGENTS.md.

## 6. Claims about existing code

| Claim | Where | How |
| --- | --- | --- |
| `real_bwrap.rs` has 823 lines and 17 tests, all pass in 2.5 s here | `wc -l`, `cargo test --test confine real_bwrap` | probed at `136bbec` |
| The 18 findings and their lines | `target/scratch/base-3j74/findings.tsv` | read |
| `contains("hidden")` is satisfied by other markers and `test -e <hidden>` is true for an empty hide | `docs/backlog.md` F42; `tests/confine/real_bwrap.rs:92` | read |
| `confine::plan` is `plan_with_path` over the process `PATH` | `src/confine/builder.rs:52` | read |
| `common::eventually` panics after 10 s | `tests/common/mod.rs:388` | read |
| `start_confine_daemon`, `bwrap_path_dir`, `stub_path_dir`, `probe_fail_stub_path_dir`, `bwrap_probe_fail_stub_path_dir`, `require_bwrap`, `confined_shell_request` are in `tests/confine/main.rs` | `main.rs:71 to 172` | read |
| `Workspace`, `ConfinedShell`, `session_summary`, `probe_write` are unused names under `tests/` | `rg` | probed |
| every confined session mounts a private `--tmpfs /tmp`, so a /tmp-rooted state tree is invisible without any hide | `src/confine/wrap.rs:29` (consultant read, architect re-read below) | read |
| `A2AMX_REQUIRE_BWRAP=1` is set in CI | `.github/workflows/ci.yml:166` | read |
| `use super::*` in a grandchild module reaches the grandparent's imports | spec 3j74's probe and its landed `tests/confine/harnesses/*.rs` | read |

## 7. Order of operations

A test-only refactor: no validation, authorization or external side effect beyond the temp directories and the daemon each test already starts; a failing edit leaves the tree unstaged for the architect. The developer works in the checkout, leaves everything unstaged and uncommitted, and saves the base `--list` before editing.
