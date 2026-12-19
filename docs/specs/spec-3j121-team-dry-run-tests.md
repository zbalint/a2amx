# Spec 3j121: team dry-run tests share one home-and-daemon fixture and one stdout helper

## 0. Status

LOCKED. Context `a2amx-team-dry-run-3j121-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `8f36585` (spec 3j120).

Scope (may edit): `tests/team/dry_run.rs` only.

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, `tests/common/`, `tests/team/main.rs`, every other test file, and every dry-run test not named below.

Public test seams, unchanged: the `a2amx` binary (`team up --dry-run`) through `run_binary` and `run_binary_in_with_home_and_runtime`, and `common::start_daemon`. Behavior-preserving test refactor: every input file, argument vector, assertion and expected string is kept. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j120/findings.tsv` (379 findings), three rows in `tests/team/dry_run.rs`:

- Large Method at line 64 (103 lines), `dry_run_expands_home_relative_confine_paths`: a daemon, three temp directories and four directory-creates (setup), a team file, one dry run with assertions on writable, hidden and unresolved lines, then a second team file and second dry run (a manual-confinement team prints no `grants:` line). Two behaviors, one of them 40 lines of setup and file text.
- Code Duplication at 451 and 476, `dry_run_prints_working_only_activity_detail` and `dry_run_prints_idle_only_activity_detail`: the same daemon start, file write, `run_binary`, success assertion, stdout read; only the team text and the expected `activity:` line differ. The file already has `dry_run_team(body) -> (dir, stdout)` (line 500) doing exactly that start-write-run-assert-read sequence for four other tests (it will have six).
- The four tests that run the binary with a private user home and runtime directory (`dry_run_expands_home_relative_confine_paths`, `dry_run_reports_auto_grants_and_skipped_tool_directories`, `dry_run_rejects_unknown_keep_env`, `dry_run_prefixes_confine_prompt_option_errors_with_session_name`) each build the same four-line setup (a daemon plus three `tempfile::tempdir()`s) and call `run_binary_in_with_home_and_runtime` with the same four path arguments.

Target: (a) the two activity tests use the existing `dry_run_team`; (b) a small fixture holds the daemon and the three directories those four tests share, and runs the binary against them; (c) the tilde test is split in two.

Alternatives rejected: a table over the two activity tests (they are separate named behaviors; `dry_run_team` already removes the copy); a helper wrapping `run_binary` plus the success assertion for every test (each test asserts something different on success and failure paths, and a one-line wrapper over `run_binary` is a pass-through); moving the fixture to `tests/common` (used only here; the sibling `tests/confine` has its own `Fixture` for the same reason); a fixture that also writes the team file (the four tests write different texts to different locations: project or state).

## 2. Target shape

1. In `dry_run.rs`, one private fixture:

```rust
/// A daemon-backed root plus a private user home, runtime directory and project directory,
/// for dry runs whose output names paths under that home. Fields drop in order: the daemon
/// before its state directory, the directories it served after.
struct HomeDryRun { _daemon: Daemon, state: tempfile::TempDir, project: tempfile::TempDir, user_home: tempfile::TempDir, runtime_dir: tempfile::TempDir }

impl HomeDryRun {
    async fn start() -> Self       // common::start_daemon() plus the three tempdirs, as today
    fn run(&self, args: &[&str]) -> Output   // run_binary_in_with_home_and_runtime(state, project, user_home, runtime_dir, args).unwrap()
    fn dry_run(&self, args: &[&str]) -> String   // run(args), asserts success with stderr in the message, returns stdout as String
}
```

   `Daemon` is `a2amx::daemon::Daemon` (the type `common::start_daemon` returns); `dry_run.rs` gains the line `use a2amx::daemon::Daemon;` (the `use super::*` glob does not bring it). The field order is deliberate and matches the old drop order: the old locals `let (state, _daemon)`, then `project`, `user_home`, `runtime_dir` dropped runtime_dir, user_home, project, _daemon, state; struct fields drop in declaration order, so `_daemon` is declared before `state` (the daemon must not outlive its state directory; the other three directories are independent of it). The fixture's field names are the old local variable names, so the test bodies read as before. It is used by the four tests above and the new one in 2.3; the local `state`, `project`, `user_home`, `runtime_dir` bindings become `fixture.state.path()` and so on. `run` unwraps the `io::Result` as the old call sites did (the panic location moves into the helper; the message text is the same). `dry_run` mirrors the existing free helper `dry_run_team` (run, assert success, read stdout) and is used by the three success tests (tilde, manual, auto grants); the two failure tests (`dry_run_rejects_unknown_keep_env`, `dry_run_prefixes_confine_prompt_option_errors_with_session_name`) use `run` and assert on the failure.
2. `dry_run_prints_working_only_activity_detail` and `dry_run_prints_idle_only_activity_detail` call `dry_run_team(<the same team text>)` and assert the same `contains` line on the returned stdout. The team text, the expected line and the success assertion (now inside `dry_run_team`) are unchanged; the file name `dry-working.toml` / `dry-idle.toml` becomes `team.toml`.
3. `dry_run_expands_home_relative_confine_paths` keeps its first half (tilde expansion, the unresolved line, the skipped-missing default hide, the `~/` negatives). The second half becomes `dry_run_manual_confinement_omits_the_grants_line`: its own `HomeDryRun`, creating only `~/.tool-cache` (the one directory its `write` entry needs), the `dry-plain.toml` text unchanged, asserting `confinement: manual` and no `grants: ` line. Test count in `dry_run.rs` 17 to 18.
4. No assertion is removed, weakened or merged; no `#[allow]`, `NOSONAR` or `nosemgrep` is added.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at `dry_run.rs:64` (103), Code Duplication at 451 and 476 | `findings.tsv` | probed |
| 2 | `dry_run_team(body)` starts a daemon, writes `team.toml`, runs `team up --dry-run --file team.toml`, asserts success and returns `(dir, stdout)`; four tests use it (lines 518, 526, 541, 549); the two activity tests do not depend on the file name, the cwd (`run_binary` sets it to the dir) or the dir | `dry_run.rs:500-562` | read |
| 3 | the four tests build the same setup and call `run_binary_in_with_home_and_runtime(state, project, user_home, runtime_dir, ..)`; `parse_and_guards.rs:179` also calls it in a non-async test with no daemon and stays unchanged | `rg -n` | probed |
| 4 | `common::start_daemon()` returns `(TempDir, Daemon)` with `Daemon` from `a2amx::daemon` | `tests/common/mod.rs:14, 359` | read |
| 5 | `confinement: manual` comes only from the plan's `auto` flag and the `grants:` line only from its grants (`src/confine/launch.rs:103-118`); a missing `~/.tool-cache` would only add an `unresolved:` line the plain test does not assert. The new test still creates `~/.tool-cache` so it keeps the old input (a resolved write path, no unresolved line). The old second run also had `~/.tool-hide`, `~/.ssh` and `<state>/.tool-cache` present; none affects the two asserted lines (the plain team file has only `write = ["~/.tool-cache"]`) | `dry_run.rs:131-167`, `src/confine/launch.rs` | read |
| 6 | no test is renamed; the new test name has no prior use; the old names occur in `docs/` only in history (`spec-3ex` range row, `spec-3bk-confine-config-layout.md:271`) | `rg -n` over `docs tests` | probed |
| 7 | `tests/team` runs 168 tests; `dry_run.rs` has 17 | `-- --list`, `rg -c` | probed |

## 4. Out of scope

The other dry-run tests (they use `run_binary` with one directory and have no repeated setup); the verification-debt rows that concern this file (the dead `omp` path in `dry_run_prints_wired_commands_without_starting_or_installing` and two others) stay open and unchanged; `dry_run_prints_exact_all_optional_details_in_order` (it could use `dry_run_team` but is not flagged and asserts a whole-output string); the Low Cohesion row; every other `tests/team` file.

## 5. Acceptance

- `cargo test --test team` passes twice (168 to 169); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "run_binary_in_with_home_and_runtime" tests/team/dry_run.rs` finds exactly one call, inside `HomeDryRun::run`; the struct declares `_daemon` before `state`.
- Every input text, argument vector and asserted string of the old tests is present in the new ones (architect compares from `git diff -U0`); the two activity tests lose only their file names.
- Whole-tree scan against `target/scratch/cand-3j120`: the three rows cleared, nothing added (the architect runs it).
- Tester mutation pass in a scratch snapshot, with explicit hand mutants in `src/` (no `cargo-mutants` bulk run): dry-run output for the tilde expansion (a `~` write entry left unexpanded; a missing write entry no longer printed as unresolved; the default skipped-missing hide line dropped; the grants line printed for a manual team), the working-only and idle-only activity lines (each dropped, and swapped), the auto-grants line and the skipped `.cargo` / `.cache` hides, the `keep_env` rejection text, the prompt-option error prefix; plus mutants the spec does not name. The tester names the killing test for each and classifies survivors. Known flaky: none named for this file; rerun a red test once alone and record.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna with its advisor.

BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | HIGH: the draft's `HomeDryRun` declared `state` before `_daemon`, so the state directory would drop before its daemon, reversing the old drop order (fourth recurrence of this trap) | fields reordered, reason stated in the spec, order made an acceptance check |
| draft review | consultant | `dry_run_team` has four callers, not five | spec corrected |
| draft review | consultant | claim 5 gave a false reason for creating `~/.tool-cache` (manual confinement does not depend on it) and cited a developer run before lock | claim rewritten from `src/confine/launch.rs:103-118` |
| draft review | consultant | a likely new Code Duplication row across three success tests | `HomeDryRun::dry_run` added, mirroring `dry_run_team`; scan confirmed no new row |
| draft review | consultant | `Daemon` is not in scope through `use super::*`; claim 6 was moot; verification-debt rows for this file not mentioned | explicit import, claim reworded, rows named out of scope |
| implementation | developer | `unwrap()` in helper methods failed `clippy::unwrap_used` (the test allowance covers only test functions) | `unwrap_or_else(panic!)` with context, no suppression; clearer failure messages than before |
| tester pass | tester | survivor: suppressing `auto_reason_lines` survives the 18 dry-run tests; read, not run: `tests/auto_confine/dry_run_reports.rs:44` pins `not yet accepted: cargo, cache`, which only that function prints | no ledger row: pinned by a test outside this file |
| tester pass | tester | `ulimit -u` cannot be applied in the confined shell (hard max 306); the pgrep guard stayed under the threshold (count 1 to 1) | recorded |

Times: not measured for this spec.

Mutants: 14 required plus 3 extra, 16 killed, 1 survivor (above). The consultant's question is answered: `dry_run_manual_confinement_omits_the_grants_line` is the sole killer of both the grants-line and the manual-label mutants, so the split pins new behavior.

CodeScene: 379 to 375 (Large Method at `dry_run.rs:64`, two Code Duplication rows, and the file's Low Cohesion row cleared; nothing added). Tags: `HomeDryRun` and the activity move are `engineering` (four copies of one four-line setup and two copies of the file's own helper); the tilde split is `engineering` (two behaviors, one was 40 lines of setup). Tests 168 to 169.
