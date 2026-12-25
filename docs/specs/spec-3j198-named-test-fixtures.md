# Spec 3j198: named fixtures for three repeated test setups

## 0. Status

LOCKED.

Scope: `tests/auto_confine/git_config_limits.rs`, `tests/agy_wiring.rs`,
`tests/daemon_cli/peer_exit_watch.rs`. Tests only; no `src/` change. Location: main checkout,
branch `develop`. Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

Sibling tests repeat their setup, so a reader has to diff them to find what each one is about.
Ledger E48, E49, E52, E53, E54, E55. Every test keeps its name, its trigger and its assertions.

Rejected: table-driven tests merging siblings (the names are the pins); fixtures in `tests/common`
(each is used by one file).

## 2. `tests/auto_confine/git_config_limits.rs`

A function `worktree_with_sibling_decoy(dirs: &Dirs) -> PathBuf` makes the worktree gitdir
`meta/worktree` with `init_gitdir_target`, writes `SSH_REMOTE_CONFIG` to `meta/config` (the file a
wrong fallback would read) and returns the gitdir. The directory, symlink-to-directory and FIFO
tests use it, then create their own `config` entry. Everything after that stays: the two dry runs,
and the FIFO test's bounded `confine suggest` with its exact output.

## 3. `tests/agy_wiring.rs`

A small struct for the two trusted-workspace path tests: it owns the temp directory and exposes the
canonical `root` and its created `target` = `root/sub`, with a method
`trusted_workspaces(&self, cwd: &Path) -> Value` that wires `agy` for that `cwd` with the Gemini
directory `root/gemini` and returns the `trustedWorkspaces` setting. Each test builds its own `cwd`
(the symlink, the dot path) and states its own expected array. The inputs stay literal: argv
`["agy"]`, `/x/a2amx`, `root/sub/../sub` and the link path as built, and `root/gemini` is not
created. `wire_settings` (fixed `/work`) is not used.

## 4. `tests/daemon_cli/peer_exit_watch.rs`

A function `start_watcher(daemon: &StartedDaemon, argv: &[&str])` starts the generic session
`watcher` with `--watch peer` running `argv`, through `detach_argv`. The four tests that start
exactly that watcher use it, each passing its current command: `sh -c "sleep 30"` in
`watching_session_receives_a_peer_exit_message` and
`daemon_ended_peer_does_not_trigger_an_exit_message`, `sh -c "exit 0"` in
`exited_watcher_does_not_receive_a_peer_exit_message`, and `sleep 30` in
`team_down_peer_does_not_trigger_an_exit_message`. No test's child command changes. The two-watcher
and non-watching tests keep their own setup.

## 5. Out of scope

Other tests and helpers, the ledger, changelog.

## 6. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- The test names and counts in the three targets are unchanged
  (`cargo test --test <target> -- --list` before and after).
- CodeScene compare as in spec 3j196: the findings for the six ledger rows are gone and no row is
  added.
- Mutants (tester, scratch only, bounded as `AGENTS.md` says, all isolated). Record the unmutated
  result first. Run each named test alone with `--exact`, confirm one test ran, and require the
  intended assertion to fail for every test listed:
  - `src/harness.rs` (the canonical-path append, near line 765) removed: both agy path tests.
  - `src/daemon/notices.rs` (the daemon-ended early return, near line 261) removed:
    `daemon_ended_peer_…` and `team_down_peer_…`.
  - the watcher-liveness filter in the same function removed: `exited_watcher_…`.
  - `src/commands/grants.rs` (near line 133), the non-regular `config` case changed from `None` to
    `std::fs::read_to_string(git_dir.parent()?.join("config")).ok()`: the directory,
    symlink-to-directory and FIFO tests. Never open the FIFO.
  - A survivor is reported, classified and compared with the old code.

## 7. Claims

| claim | where | verified |
| --- | --- | --- |
| the three git tests repeat gitdir target plus decoy | `git_config_limits.rs:72-130` | read |
| the two path tests share temp dir, canonical root, `sub`, and `root/gemini` | `agy_wiring.rs:192-233` region | read |
| four tests start a watcher with identical flags and differing commands; `detach(flags, command)` is `detach_argv` with `sh -c command` | `peer_exit_watch.rs`, `main.rs:173-177` | read |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer planning and working Gemini Helium (Medium), no advisor stated; tester
opencode-go/deepseek-v4.1-flash (OMP, advisor attached, model not shown). BLOCKED/amend cycles: 0.
The three fixtures are tagged `engineering` by the consultant. Final run by the architect: 2387
passed, 0 failed, 3 ignored; CodeScene 176 to 170, nothing added. All mutants caught (tester: the
four of §6; architect: watcher started without `--watch`, literal path not trusted).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft changed one watcher's command to `sh -c`, and the mutant examples were too loose to prove each affected test | `start_watcher` takes the argv; one exact mutant per fixture, every named test required to fail |
| tester pass | tester | its first mutant run started in a directory without a manifest and built the checkout | discarded and rerun from the scratch copy |
| architect review | architect | the architect's first watch mutant replaced the flag with an unknown one, so it could not have failed for the intended reason | rerun with the flag removed |
