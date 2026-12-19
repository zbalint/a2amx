# Spec 3j125: the team-file lookup notice, parse and symlink-loop pins are six named tests

## 0. Status

LOCKED. Context `a2amx-team-file-lookup-3j125-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `40240e0` (spec 3j124).

Scope (may edit): `tests/team/team_file_lookup.rs` only (the test at lines 345 to 476 is replaced and one private fixture is added above it).

Does not touch: `src/`, `docs/` (the architect adds the review record), `tests/team/main.rs`, `tests/common/`, every other test in `team_file_lookup.rs` (including the sync `team_file_lookup_characterizes_exact_error_texts_and_global_notice` at 289, which CodeScene does not flag), and the helpers `run_binary_in_with_home`, `a2amx_command`.

Public test seams, unchanged: the `a2amx` binary through `run_binary_in_with_home`, and the real daemon from `common::start_daemon`. Behavior-preserving test refactor: every launched command keeps its arguments, working directory, `HOME`, expected stderr text and exit status. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j124/findings.tsv` (367 findings) has one row left in the lookup tests that this spec owns: Large Method at `team_file_lookup.rs:346` (`team_file_lookup_characterizes_global_notice_parse_and_eloop`, 119 lines). The test runs the binary six times in six scenarios, each with its own stderr assertion, in one body, with one daemon and one temp state. Two scenarios depend on the order of the others (the global file is rewritten and finally replaced by a symlink), which the body hides in comments: a reader cannot tell which scenario needs which file state.

Target: each scenario is a named test that sets up exactly the file state it needs, over a small fixture that owns the daemon, the state directory, the user home, the project directory and the global file path. The same pattern as `HomeDryRun` (3j121) and the conflict tests (3j123).

Alternatives rejected: a table of scenarios (they differ in setup, cwd and expected text, so a row would be a closure bag); leaving the test as one body and splitting only the assertions (does not clear the row and keeps the hidden order); moving the fixture to `tests/common` (one file uses it).

## 2. Target shape

All in `tests/team/team_file_lookup.rs`. One private fixture, six tests.

1. Import: `use a2amx::daemon::Daemon;` below `use super::*;` (`main.rs` has no `Daemon` import; `dry_run.rs` has its own).

2. Fixture, defined just above the first of the six tests:

```rust
/// A daemon-backed root plus a private user home and a project directory `my-proj` under it,
/// for `team up --dry-run` runs whose output names the global team file. Fields drop in order:
/// the daemon before its state directory.
struct GlobalLookup {
    _daemon: Daemon,
    state: tempfile::TempDir,
    user_home: tempfile::TempDir,
    project: PathBuf,
    global_file: PathBuf,   // canonical state dir + "config/team.toml"
}
impl GlobalLookup {
    async fn start() -> Self
    fn run(&self, cwd: &Path, args: &[&str]) -> Output          // run_binary_in_with_home(self.state.path(), cwd, self.user_home.path(), args); panics naming args on an io error (clippy denies unwrap in a non-test fn)
    fn failure_stderr(&self, cwd: &Path, args: &[&str]) -> String // run, assert the exit status is a failure (printing the output otherwise), return stderr as a String
}
```

   `start` calls `common::start_daemon()` (the old test started `common::start_daemon_in(state.path(), Some("host-a"), Default::default())` on its own temp dir: identical), canonicalizes the state path, creates `config/` and `<user_home>/my-proj`, and does not write the global file. `PathBuf` is not in scope (`main.rs` imports only `Path`): add `use std::path::PathBuf;` next to the `Daemon` import. `run` passes the non-canonical `state.path()` as `--home`, as the old test did; only `global_file` uses the canonical path. `run` binds two fixture paths and panics with the arguments named, as `HomeDryRun::run` does; `failure_stderr` is the shape `HomeDryRun::dry_run` has for success. Tests 2 to 6 end with `assert_eq!(fx.failure_stderr(..), format!(..))`; test 1 uses `run` and asserts success.

3. The six tests, each over `GlobalLookup::start().await`, each with a `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]` attribute, replacing the old test one for one (expected strings are the old literals, with the old `format!` arguments):

| # | Name | Setup | Run | Asserts (old literals) |
| --- | --- | --- | --- | --- |
| 1 | `global_team_file_notice_names_the_file_and_the_directory_team` | write `[[session]]\nname = 'worker'\ncommand = ['cat']\n` to `global_file` | `team up --dry-run` in `project` | success; stderr `using global team file {global_file} as team my-proj\n` |
| 2 | `global_team_file_in_a_non_derivable_directory_prints_the_derive_remedy` | same global file as 1 (without one the lookup fails with `no a2amx.toml ...` before the notice); directory `<user_home>/---` | `team up --dry-run` in it | failure; stderr `a2amx: cannot derive a valid team name "" from directory {dir}: invalid name "": expected [a-z0-9][a-z0-9-]{0,62}; create an a2amx.toml here, or pass --file\n` |
| 3 | `global_team_file_that_sets_team_is_rejected_after_the_notice` | write `team = 'forbidden'\n[[session]]\nname = 'worker'\ncommand = ['cat']\n` to `global_file` | `team up --dry-run` in `project` | failure; stderr is the notice line then `a2amx: team file {global_file}: the global team file must not set team; the team is named after the directory\n` |
| 4 | `explicit_team_file_that_fails_to_parse_names_the_file` | write `team = 'ok'\n` to `<user_home>/bad.toml`; no global file | `team up --file {bad.toml}` in `project` | failure; stderr `a2amx: team file {bad.toml}: team must contain at least one session\n` |
| 5 | `global_team_file_symlink_loop_reports_the_inspect_error` | symlink `global_file` -> `team.toml` | `team up --dry-run` in `project` | failure; stderr `a2amx: cannot inspect global team file {global_file}: Too many levels of symbolic links (os error 40)\n` |
| 6 | `local_team_file_symlink_loop_is_reported_before_the_global_file_is_consulted` | symlink `global_file` -> `team.toml` AND symlink `project/a2amx.toml` -> `a2amx.toml` | `team up --dry-run` in `project` | failure; stderr `a2amx: cannot inspect team file {project/a2amx.toml}: Too many levels of symbolic links (os error 40)\n` |

   Test 4 deliberately omits the old forbidden global file: the old body left the `team =` global file from scenario 3 in place, but an explicit `--file` never reads the global file (pinned by `explicit_team_file_bypasses_global_fallback_and_guard`). Test 6 keeps the global self-symlink from the old scenario 5 on purpose: it is what makes the test pin the order (the local file is inspected before the global one; if the order were reversed, the stderr would name the global file).
4. The old test is deleted; nothing else in the file changes. No `#[allow]`, `NOSONAR` or `nosemgrep`. Test count 175 to 180 (six tests replace one).
5. Helper style: `unwrap_or_else(|err| panic!(..))` in the non-test fixture methods (clippy denies `unwrap` outside `#[test]` fns); the test bodies may use `.unwrap()` as the old one did.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Large Method at `team_file_lookup.rs:346`, LoC 119; no other row remains in this file after 3j124 except what the scan lists | `findings.tsv` | probed (`rg team_file_lookup`) |
| 2 | the old test is at lines 345 to 476 (attribute included), starts a daemon with `start_daemon_in(state.path(), Some("host-a"), Default::default())` on its own `tempdir`, and `common::start_daemon()` does exactly that with its own tempdir | `team_file_lookup.rs:345-352`, `tests/common/mod.rs:359-363` | read |
| 3 | the old scenarios and their literals are those in the table; scenario 4 ran with the forbidden global file in place, scenario 6 with the global self-symlink in place | `team_file_lookup.rs:361-476` | read |
| 4 | every run uses `run_binary_in_with_home(state, cwd, user_home, args)` | same | read |
| 5 | no other test or source names `team_file_lookup_characterizes_global_notice_parse_and_eloop` (docs: only the history in `spec-3gu:58` and this spec) | `rg -n` over `docs tests src` | probed |
| 6 | in `tests`, the derive remedy, both `cannot inspect` ELOOP texts and the `team must contain at least one session` parse context appear only in this test; `tests/team/parse_and_guards.rs:241` asserts the substring `must not set team` on `team::parse` (not the CLI text), `tests/gateway_file_errors.rs:249` is the unrelated gateway file | `rg -n "must not set team\|cannot derive a valid team name\|cannot inspect\|team must contain at least one session" tests` | probed |
| 7 | `team up --dry-run` connects to the daemon (`Client::connect`, `client.sessions()`) after the team file is loaded and before the dry-run report, so test 1 (success) needs the daemon; tests 2 to 6 fail inside `load_team_up_inputs` before the connect and would pass without one. Keep the daemon in every test (behavior-preserving; one fixture) | `src/commands/team.rs:540-565` | read |
| 8 | `read_team`'s source lookup inspects the local `a2amx.toml` before the global file (ELOOP on either surfaces as `cannot inspect [global ]team file`) | `src/commands/team.rs:123-157` | read |

## 4. Out of scope

The sync test at 289; the Low Cohesion row of this file; moving the fixture to `tests/common`; making the daemon optional.

## 5. Acceptance

- `cargo test --test team` passes twice (180 tests by `-- --list`); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn team_file_lookup_characterizes_global_notice" tests` matches nothing; `rg -n "^async fn (global_team_file_notice|global_team_file_in_a_non|global_team_file_that_sets|explicit_team_file_that_fails|global_team_file_symlink_loop|local_team_file_symlink_loop)" tests/team/team_file_lookup.rs` finds six lines.
- Every string literal of the old test is in the new ones (architect compares `git diff -U0`); the only setup removed that the old scenario had on its lookup path is test 4's global file (section 2.3); the others, the unused `---` directory and `bad.toml` next to the other scenarios and the regular file replaced by the symlink in test 5, are inert for those lookups.
- Whole-tree scan against `target/scratch/cand-3j124`: the Large Method row cleared, nothing added (a Low Cohesion or Duplication row appearing is a finding to read, not to hide).
- Tester pass in a scratch snapshot, hand mutants in `src/` only (no `cargo-mutants` bulk run; none touches `foreground`, `--foreground` or `current_exe`): the notice text, the notice's `as team` name, the derive-remedy text, the `must not set team` text, the explicit-file parse context, the global ELOOP text, the local ELOOP text, and the order (inspect the global file before the local one); name the test that fails for each (extra: drop the failure return on the derive error in the global notice). A mutant that only the old combined test would have killed and no new test kills is a finding. The tester also runs each new test alone (`cargo test --test team <name>`) to show it does not depend on another test's state.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed).

BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F1: claim 7 was false: `team up --dry-run` connects to the daemon before the report, so test 1 (success) needs it (read at `src/commands/team.rs:540-565`, not recalled by me) | claim rewritten; the daemon stays in every test |
| draft review | consultant | F2: the `PathBuf` import was left undecided ("if clippy asks") | spec says to add `use std::path::PathBuf;` |
| draft review | consultant | F3: tests 2 to 6 would repeat the run, assert-failure and stderr-to-string shape (likely new Duplication row) | `failure_stderr` fixture method added before lock (as `HomeDryRun::dry_run`) |
| draft review | consultant | F4/F5/F6: which `--home` path `run` passes, the acceptance sentence on changed setup was not literally true, claim rows misnumbered | reworded; the numbering nit (row 7 after 7a) fixed at acceptance |
| implementation | developer | the developer noticed the spec's base sha line (`40240e0`) differs from the lock commit | harmless; base was the tree before the lock commit |

Times: not measured for this spec.

Mutants: 11 hand mutants in `src/` (notice text, notice team name, derive remedy, derive failure return, `must not set team` text, read_team parse context, global ELOOP arm, local ELOOP arm, lookup order, two inspect labels), all killed by the new tests; the same 11 also fail the old combined test, so the split loses no kill and (as the spec says) pins nothing new beyond naming. The six new tests each pass alone twice. No survivors.

CodeScene: 367 to 366 (Large Method at `team_file_lookup.rs:346` cleared; nothing added). Tags: `engineering` (six scenarios named by behavior, each with the file state it needs; the hidden order between scenarios is gone).
