# Spec 3j111: auto-confine tests share one directory fixture that builds and runs the binary

## 0. Status

LOCKED. Context `a2amx-auto-confine-tests-3j111-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `9d96515` (spec 3j110 pushed).

Scope (may edit): `tests/auto_confine/main.rs`, `tests/auto_confine/daemon_use.rs`, `tests/auto_confine/dry_run_reports.rs`, `tests/auto_confine/git_config_limits.rs`, `tests/auto_confine/git_detection.rs`, `tests/auto_confine/consent_prompts.rs`. Does not touch: any file under `src/`, `tests/common/`, any other test directory, `docs/` (the architect adds the review record), `Cargo.toml`.

Public test seams: the `a2amx` binary (`team up`, `confine suggest`, `list`, `team down`) and the daemon through `common`, unchanged. This is a behavior-preserving test refactor: every test keeps its name (a split test gets new names), its inputs and its asserted values. A bug found on the way goes to `docs/backlog.md` and is not fixed here.

## 1. Why

`target/scratch/base-3j110/findings.tsv` (429 findings, tree `a3e280cd`) lists 14 rows in `tests/auto_confine`: `daemon_use.rs` Large Method at L4 (109 lines), L120 (106) and L253 (252); `dry_run_reports.rs` Large Method at L45 (70) and L119 (82); `git_config_limits.rs` Code Duplication at L60, L88, L123, L155, L243; `git_detection.rs` Code Duplication at L35, L145, L199; `main.rs` L16 `run_binary` Excess Number of Function Arguments (5). They are five (path, rule) keys for the compare in section 6.

What the code does today:
- `run_binary(state, cwd, user_home, runtime, args)` (`main.rs:16`) has 55 call sites in the directory (`daemon_use.rs` 20, `dry_run_reports.rs` 14, `git_detection.rs` 11, `git_config_limits.rs` 9, `consent_prompts.rs` 1), nearly all passing the same four paths `state.path(), project.path(), user_home.path(), runtime.path()`; each site spends six lines on it. `git_detection.rs:3` `run_binary_without_home` (one caller, L259) is the same builder with `env_remove("HOME")`.
- 18 to 26 `tempfile::tempdir()` calls per file create the same three or four directories (`state`, `project`, `user_home`, `runtime`) at the top of each test.
- `consent_prompts.rs` already defines `struct Dirs { state, user_home, runtime }` (L11-15, impl L17-89: `new`, `write_team`, `up_pty`, `run(cwd, args) -> io::Result<Output>` at L55, `dry_run` L65, `accepted_file` L86) for the same purpose; no other file reuses it.
- Two tests run the binary on a `'static` thread to pin a 5 s timeout and clone the four paths into owned `PathBuf`s: `dry_run_reports.rs:179-196` (`spawn_blocking` plus `timeout`, FIFO accepted-grants file) and `git_config_limits.rs:213-232` (`std::thread::spawn` plus `recv_timeout`, FIFO git config). A method that borrows `&self` cannot run there; `std::thread::scope` would turn the timeout into a hang if the child hangs, and moving the fixture into the closure would delete the state directory when the thread ends.
- Three tests repeat a hand-made bubblewrap setup (`daemon_use.rs` L5-29 and L254-278, `consent_prompts.rs` L196-208): probe `bwrap --version`, `which bwrap`, symlink into `<state>/bwrap-path`, then `common::start_daemon_in`. `common::start_confined_daemon()` (`tests/common/mod.rs:80`, over `start_confined_daemon_with_limits` at L61) does it: `None` when `a2amx::confine::resolve_bwrap(None)` fails, else a fresh state directory and a daemon with host name `host-a`, default limits and `bwrap_path` set to that symlink directory. The skip conditions differ (`resolve_bwrap` reads `PATH` and checks an executable file; it never runs the binary); the consultant read `src/confine/bwrap.rs:65-117` and found no environment where a test's behavior changes (PATH unset or bubblewrap reachable only through a relative PATH entry, or present but `--version` failing). This difference is accepted.

Alternatives rejected: a macro over `run_binary` (hides the arguments); one table over the duplicated `git_config_limits.rs` tests (each names a different git layout and expected grants); changing `tests/common` (the only users are in this directory); `std::thread::scope` for the two timeout sites (a hang instead of a 5 s failure).

## 2. Target shape

1. `tests/auto_confine/main.rs` owns `struct Dirs { state: TempDir, project: TempDir, user_home: TempDir, runtime: TempDir }` (moved from `consent_prompts.rs`, plus `project`):
   - `Dirs::new()` creates all four; `Dirs::with_state(state: TempDir)` takes the state directory from `common::start_daemon()` or `common::start_confined_daemon()`.
   - `fn command(&self, cwd: &Path, args: &[&str]) -> Command`: the builder of `run_binary` (`--home <state>`, args, `current_dir(cwd)`, `HOME` and `XDG_RUNTIME_DIR`, null stdin). It returns an owned `Command` that holds no borrow, so the two timeout sites build it on the test thread and move it into their closure, which calls `.output()`.
   - `fn run_in(&self, cwd: &Path, args: &[&str]) -> Output` is `command(cwd, args).output()` with a panic naming the arguments and the error (`a2amx {args:?}: {error}`); `fn run(&self, args: &[&str]) -> Output` uses `self.project.path()`.
   - `run_binary` and `run_binary_without_home` are deleted. The one caller of the latter (`git_detection.rs:259`) uses `dirs.command(..)` then `.env_remove("HOME")` (the later `env_remove` wins over the builder's `env`).
   - `global_auto_file(state)` stays. `main.rs` imports what it needs and drops what it no longer uses.
2. `consent_prompts.rs`: `struct Dirs` and its `new` leave the file; `write_team`, `up_pty`, `dry_run` and `accepted_file` stay there in an `impl Dirs` block (their only users are in this file). Its `run(cwd, args) -> io::Result<Output>` is replaced by `run_in`; the 7 call sites change, and the two `dirs.run(project.path(), &["list"])?` sites (L267, L343) lose their `?`; a spawn failure now panics instead of returning an `Err` (accepted, test-only error style). A consent test that makes one `project` directory of its own uses `dirs.project` instead; the test that makes `project_a` and `project_b` (L292-293) keeps them. Imports that become unused (`PathBuf`, `TempDir`) go. In `yes_is_one_run_only` (L194), the hand-made bubblewrap setup and the `bubblewrap_missing` probe are replaced by `common::start_confined_daemon()` (on `None`, print the test's existing skip message and return); `in_process_daemon` and `bubblewrap_missing` stay for the tests that still use them.
3. `daemon_use.rs`: the setups of L4 and L253 use `common::start_confined_daemon()` then `Dirs::with_state(state)`; on `None` the test prints its existing skip message and returns. The 252-line test (L253-514) splits along its independent scenarios into named tests, each named by what it pins. The "manual stays manual" block (L418-505) runs today with an auto worker already running in the same daemon; the split keeps that coexistence (the auto worker is started first, in a named helper), so the check that a manual session is never turned off or auto under a coexisting auto session still runs. The leftover `eprintln!("DEBUG manual_id=..")` at L499 is dropped. A split part that needs the shared first steps (dry run, first up) repeats them through a named helper, not a copy; the developer proves with `cs check` that no function stays over the threshold.
4. `dry_run_reports.rs`, `git_config_limits.rs`, `git_detection.rs`: each test starts with `Dirs::new()` or `Dirs::with_state(..)` and calls `dirs.run(..)` or `dirs.run_in(&other_cwd, ..)` (the subdirectory, non-UTF-8 and worktree tests keep their own cwd). The two timeout sites use `dirs.command(..)` as in item 1. A repeated assertion block (success check plus stdout text) may become one named assert helper in the file where `cs check` still reports a duplicate after the fixture; the developer proposes it in the report, not in advance.
5. Drop order: with `Dirs::with_state(state)` the state directory now drops before the daemon (`Daemon::drop` only signals shutdown, `src/daemon/lifecycle.rs:244-256`). This is accepted; the developer runs the directory twice and reports any teardown flake.
6. `let _ = run_binary(.. "team", "down" ..)` (daemon_use L110, L507) becomes `dirs.run(..)` with the result dropped; a spawn failure now panics (accepted).

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | `run_binary` has 55 callers in the directory and is defined only in `main.rs` | `rg -c "run_binary\(" tests/auto_confine` | probed (architect and consultant) |
| 2 | `Dirs` is defined and used only in `consent_prompts.rs` (struct L11-15, impl L17-89, 12 `Dirs::new()` sites) | `rg -n Dirs tests/auto_confine` | probed |
| 3 | `run_binary_without_home` has one caller | `git_detection.rs:259` | probed |
| 4 | `common::start_daemon()` returns `(TempDir, Daemon)` | `tests/common/mod.rs:358` | read |
| 5 | The hand-made bubblewrap setup appears in `daemon_use.rs` L5-29, L254-278 and `consent_prompts.rs` L196-208 (probe-only copy at L95-102) | `rg -n bwrap tests/auto_confine` | probed |
| 6 | 14 findings in the directory at the base tree | `target/scratch/base-3j110/findings.tsv` | probed (consultant) |
| 7 | `common::start_confined_daemon()` returns `Option<(TempDir, Daemon)>` with host `host-a`, default limits and `bwrap_path` set | `tests/common/mod.rs:61-82` | read |
| 8 | Two sites run the binary on a `'static` thread for a 5 s pin | `dry_run_reports.rs:179-196`, `git_config_limits.rs:213-232` | read (consultant) |
| 9 | `resolve_bwrap(None)` checks `PATH` entries for an executable file and never runs bubblewrap | `src/confine/bwrap.rs:65-117` | read (consultant) |
| 10 | The "manual stays manual" block runs beside a running auto worker | `daemon_use.rs:418-505` | read (consultant) |

## 4. Mutation plan (tester)

All isolated. M1 `Dirs::run` runs in `state` instead of `project`: detection tests fail. M2 `Dirs::command` drops `env("HOME", ..)`: tests that depend on the user home fail. M3 `Dirs::with_state` creates a new state: tests reading the daemon's state fail. M4 a split `daemon_use.rs` test loses its final assertion: that test fails. M5 the "manual stays manual" split does not start the auto worker: the test must still pass, so mutate the production check instead (`src/` rule that keeps a manual session manual) in a scratch copy and require a failure. M6 a timeout site waits without the 5 s limit: the FIFO tests hang or fail (run under `timeout`). M7 `env_remove("HOME")` removed at `git_detection.rs:259`: that test fails.

## 5. Out of scope

Other test directories with a local `run_binary` (`tests/confine_show.rs`, `tests/teams/team_up_remote.rs`, `tests/attach_cli/main.rs`, `tests/explain.rs`, `tests/refs_and_list.rs`, `tests/team/`), the Large Assertion Blocks and Low Cohesion rows elsewhere.

## 6. Acceptance

- `cargo test --test auto_confine` passes twice; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- Per file, `cs check <file>` shows no finding that is new against the base list; the developer reports each of the 14 rows as gone or remaining with the reason.
- The architect runs the whole-tree scan (the developer leaves everything unstaged): `scripts/codescene-count.sh scan --out target/scratch/cand-3j111 <tree>` on the tree of the reviewed diff, then `compare target/scratch/base-3j110 target/scratch/cand-3j111`. The "added" block must be empty and the total must not go up. A row counts as gone when the "changed" block shows its (path, rule) key at 0; a partial drop is read by line in `findings.tsv`.
- Developer and tester report the time of each round.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini Helium (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0. Fix requests after the implementation: 1 (design fixes, below).

Result: six test files, +465 / -1142 lines (net -677); 40 tests became 42 (two splits, no test deleted). Whole-tree CodeScene scan 429 to 417 (tests -12, src and other unchanged), nothing added; 12 of the 14 rows cleared (`main.rs`, `daemon_use.rs`, `dry_run_reports.rs`, `git_detection.rs` fully; `git_config_limits.rs` 5 to 2). The two left, `git_config_limits.rs` L83 and L94 (a worktree git config that is a directory, and one that is a symlink to a directory), are two honest named tests of one shape: false-positive candidate 22 in `docs/cs-false-positive-candidates.md`.

Time: developer 5 min 41 s (implementation) plus 2 min 9 s (fix round); tester 13 min 22 s (round 1), about 8 min (H2 follow-up) and 10 min 2 s (round 2); consultant pre-lock review about 10 min.

Mutants: round 1 (tester): M1, M3, M5 (`src/team/file.rs`, scratch) killed; M2/M7 (HOME not set or removed) and M6 (5 s timeout widened) survived; M4, H5, H6 are deleted assertions in the test itself (unobservable); H4 (worktree `objects` directory not created) is equivalent under the current code; H1, H3 killed (test names not recorded); H2 first reported as a survivor, then found invalid (see table) and killed on the candidate and on the base. Round 2 (tester): H7 to H12 on the new helpers all killed, with the failing test named. M2/M7 and M6 are ledger rows.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft | architect | Claim 5 ("the bubblewrap setup appears in `daemon_use.rs` only") was false: `consent_prompts.rs` has it too, and `common::start_confined_daemon()` already does it | spec reuses the common helper in all three places |
| Draft review | consultant | HIGH: two sites run the binary on a `'static` thread to pin a 5 s timeout; a borrowing `Dirs` method cannot run there and `std::thread::scope` would hang instead of failing | `Dirs::command` returns an owned `Command`; `run_in` and the two timeout sites use it |
| Draft review | consultant | MEDIUM: the spec's `consent_prompts.rs` item named the wrong function, the `?` on two call sites, the per-test project directory | item rewritten; `?` dropped (accepted) |
| Draft review | consultant | MEDIUM: `run_binary_without_home` should be the same builder with `env_remove("HOME")`, not a second copy | folded into `command()`; caller uses `.env_remove("HOME")` |
| Draft review | consultant | MEDIUM: `Dirs::with_state` flips teardown order (state drops before the daemon) | accepted and recorded, then restored for 14 tests by `global_auto_dirs` in the fix round |
| Draft review | consultant | MEDIUM: splitting the 252-line test would drop the check that a manual session stays manual beside a running auto worker | the split keeps the coexistence (`start_auto_worker` first) |
| Draft review | consultant | LOW: per-site `expect` text lost; the scan with `--index` needs staged files, which the developer must not stage | panic message names the args; the architect runs the scan on a temporary-index tree |
| Implementation | developer | Report said `daemon_use.rs` was a clean 10.00 and that the six remaining duplication rows needed a table; the whole-tree scan showed one Large Method (70 lines) at `daemon_use.rs:250` and the rows needed a fixture, not a table. Cause: `cs check` ran before `cargo fmt` and was not rerun | fix round: `global_auto_dirs`, `init_git_dir`, `init_gitdir_target`, `SSH_REMOTE_CONFIG`, `start_manual_worker`; 7 more rows cleared |
| Tester pass, round 1 | tester | H2 reported as a surviving mutant; its replacement regex had not matched the escaped Rust string, so nothing was mutated. The kills of H1 and H3 were reported without test names because the logs were deleted first | corrected in a follow-up: H2 killed on the candidate and the base; round 2 required the applied line to be printed and the names kept |
| Tester pass, round 2 | tester | first H7 run used `--exact` with an incomplete name and ran 0 tests (exit 0) | tester noticed, reran without `--exact`, killed |
| Architect review | architect | The spec let the developer count rows with `cs check`; the developer's `cs check` for `daemon_use.rs` disagreed with the scan. The remedy is to treat the architect's whole-tree scan as the only source | spec section 6 already says so; lesson recorded |

Change tags: all `engineering`. `Dirs` removes 55 six-line path lists, `global_auto_dirs` names a fixture that 14 tests repeated and restores the original teardown order, and the helpers name the git layouts they build. None was made only to clear a finding, and the two rows left were not forced.

