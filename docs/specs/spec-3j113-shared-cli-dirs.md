# Spec 3j113: tests that run the `a2amx` binary share one `Dirs` fixture in `tests/common`

## 0. Status

DRAFT. Context `a2amx-shared-cli-dirs-3j113-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `3a51c0b` (spec 3j112 committed).

Scope (may edit): `tests/common/mod.rs` (one `pub mod dirs;` line), new `tests/common/dirs.rs`, `tests/auto_confine/main.rs`, `tests/confine_show.rs`, `tests/teams/team_up_remote.rs`, `tests/teams/main.rs` and `tests/human_inbound/main.rs` (the `use common::dirs::Dirs;` line, and removing the `Command` and `Output` imports that `run_binary` was the only user of, `teams/main.rs:12` and `human_inbound/main.rs:22`), `tests/human_inbound/remote_mode.rs`. Does not touch: any file under `src/`, any other test file (`tests/explain.rs`, `tests/team/`, `tests/refs_and_list.rs`, `tests/attach_cli/` keep their own helpers: other shapes, see section 5), `docs/` (the architect adds the review record), `Cargo.toml`.

Public test seams: the `a2amx` binary and the daemon through `common`, unchanged. Behavior-preserving test refactor: every test keeps its name, inputs and asserted values. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j112b/findings.tsv` (406 findings) has four Excess Number of Function Arguments rows from one cause: `tests/confine_show.rs:8` `run_binary`, `tests/teams/team_up_remote.rs:62` `run_binary` and `:24` `team_up_pty` (6 arguments), `tests/human_inbound/remote_mode.rs:3` `run_binary`. Spec 3j111 added the same four-path fixture, `Dirs { state, project, user_home, runtime }` with `command`, `run_in`, `run`, to `tests/auto_confine/main.rs`, and left `tests/common` alone because only that directory used it. Now four test binaries (`auto_confine`, `confine_show`, `teams`, `human_inbound`) hand-write the same builder (`--home <state>`, args, `current_dir`, `HOME`, `XDG_RUNTIME_DIR`) and the same three tempdirs at the top of tests, so the one copy belongs in `tests/common`.

What the code does today:
- `confine_show.rs` has 17 `run_binary(state.path(), cwd.path(), user_home.path(), runtime.path(), &args)` sites, each a six-line call, plus a tuple helper `test_dirs()` returning four `TempDir`s.
- `teams/team_up_remote.rs` has 5 `run_binary` sites and 3 `team_up_pty(dir, workspace, user_home, runtime, &team_file, detach)` sites; `team_up_pty` passes `HOME` and `XDG_RUNTIME_DIR` to `PtyHarness::spawn_with_env_in`.
- `human_inbound/remote_mode.rs` has 3 `run_binary` sites.
- Three of the four copies leave `stdin` inherited; `auto_confine`'s sets it to null (`Dirs::command`). Moving them to `Dirs` makes their stdin null. `src/terminal.rs:13` `stdin_is_terminal()` exists, so an inherited terminal stdin can differ from null when the suite runs by hand; which of these tests' commands reach it is not verified here (claim 2).

Alternatives rejected: a free `a2amx_command(home)` in `common` that callers chain (the four files all pass the same four paths about 25 times; a type that owns them is the clearer shape, and `auto_confine` already proved it); touching `explain.rs`, `team/`, `attach_cli`, `refs_and_list.rs` (their helpers take `home` only, use the home as cwd, or take an environment slice).

## 2. Target shape

1. `tests/common/dirs.rs` (`pub mod dirs;` in `common/mod.rs`) owns `pub struct Dirs { pub state: TempDir, pub project: TempDir, pub user_home: TempDir, pub runtime: TempDir }` moved verbatim from `auto_confine/main.rs`: `new()`, `with_state(state)`, `command(&self, cwd, args) -> Command` (owned, null stdin), `run_in(&self, cwd, args) -> Output` (panics with `a2amx {args:?}: {error}`), `run(&self, args) -> Output` (cwd = `project`).
2. `auto_confine/main.rs` deletes its `Dirs` and imports `common::dirs::Dirs`; `consent_prompts.rs`'s `impl Dirs` block (an inherent impl in the same crate) keeps compiling.
3. `confine_show.rs`: `run_binary` and `test_dirs()` are deleted; tests build `Dirs::with_state(state)` or `Dirs::new()` and call `dirs.run(&args)`. `run_new_without_daemon` uses `Dirs::new().run(..)`.
4. `teams/team_up_remote.rs`: `run_binary` is deleted; `team_up_pty(dirs: &Dirs, team_file: &Path, detach: bool)` (home = `dirs.state`, workspace = `dirs.project`).
5. `human_inbound/remote_mode.rs`: `run_binary` is deleted; callers use `Dirs`.
6. Mapping of the callers:
   - a test's `cwd`, `workspace`, `fixture` or `project` tempdir becomes `dirs.project`; a test that needs another cwd uses `run_in`.
   - `team_up_remote.rs::team_up_validates_remote_before_start_and_carries_it_to_the_session` starts a second daemon and reuses `workspace`, `user_home` and `runtime`: it builds a second `Dirs::with_state(state2)` for it; every `dir.path()` becomes `dirs.state.path()`.
   - `team_up_pty(dirs, team_file, detach)` passes args `--home <dirs.state>`, spawn home `dirs.user_home`, cwd `dirs.project`, env `HOME` = `dirs.user_home` and `XDG_RUNTIME_DIR` = `dirs.runtime` (what it does today).
   - `confine_show.rs::confine_default_hides_controls_home_visibility` creates all four directories with `tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR"))` on purpose: a confined session gets a private tmpfs on `/tmp` (`src/confine/bwrap.rs:134`), so cwd and HOME under `/tmp` would hide the files the test reads. It builds `Dirs` from a struct literal with those four directories (the fields are `pub`, the cwd directory goes in `project`) and keeps `tempdir_in`. It skips without bwrap: the tester states whether it ran.
   - Drop order: `let dirs = Dirs::with_state(state)` after `let (state, _daemon)` drops `dirs` before the daemon; harmless, `Daemon::drop` only signals shutdown (`src/daemon/lifecycle.rs:244`) and `auto_confine` has run this way since spec 3j111.
7. `auto_confine/main.rs` drops the imports `Dirs` made unused (`Command`, `Stdio`, `TempDir`; `Output` stays for `consent_prompts.rs`); `teams/main.rs` and `human_inbound/main.rs` drop `use std::process::{Command, Output}` and add `use common::dirs::Dirs;`.

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | the four hand-written builders differ only in `expect` text and `stdin` | `confine_show.rs:8`, `team_up_remote.rs:62`, `remote_mode.rs:3`, `auto_confine/main.rs:18-58` (`command` at :39) | read |
| 2 | Null stdin cannot change an asserted outcome: `new --detach` returns before the stdin check (`launch.rs:227-231`), `--yes` skips every confirm (`sessions.rs:177`, `grants.rs:100-103`), `team up --dry-run` and `--detach` do not wait, `terminal::confirm` refuses without a tty; only the PTY size of a hand run could differ | consultant read each caller | read |
| 3 | `common/mod.rs` allows `dead_code` for the whole module, so a helper unused by a binary does not warn | `tests/common/mod.rs:4` | read |
| 4 | the four binaries include `common` with `mod common;` or `#[path]` | `confine_show.rs:3`, `human_inbound/main.rs:4`, `auto_confine/main.rs:4`; `teams/main.rs:3-4`, `human_inbound/main.rs:3-4` | read |

## 4. Out of scope

Row-by-row cleanup of the Large Method rows in the listed files unless the move shortens them below the threshold on its own; `Dirs` for the five other binaries; `common::spawn_daemon_process`.

## 5. Acceptance

- `cargo test --test auto_confine --test confine_show --test teams --test human_inbound` passes twice; `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "fn run_binary|fn test_dirs" tests/confine_show.rs tests/teams tests/human_inbound tests/auto_confine` finds nothing; `rg -n "struct Dirs" tests` shows one hit.
- Whole-tree scan compared with `target/scratch/cand-3j112b`: the four rows cleared, nothing added (architect runs it).
- Tester mutation pass (scratch snapshot; report run or skipped for each bwrap-gated test, `confine_default_hides_controls_home_visibility` in particular): `Dirs::command` without `HOME`, without `XDG_RUNTIME_DIR`, with the wrong `--home`, without null stdin; `run` using `state` as cwd; `team_up_pty` swapping `user_home` and `project`.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini Helium (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 0 (one amendment before assignment, `fe4ebfb`, from the consultant's review). Fix requests after the implementation: 0.

Result: eight test files (seven modified, `tests/common/dirs.rs` new), +148 / -435 lines; test counts unchanged (`auto_confine` 42, `confine_show` 14, `teams` 17, `human_inbound` 51), bwrap-gated tests ran. Whole-tree CodeScene scan 406 to 401 (tests -5), nothing added: `confine_show.rs` Excess Number of Function Arguments and one Large Method, `human_inbound/remote_mode.rs` and `teams/team_up_remote.rs` (two) Excess Number of Function Arguments. The remaining Large Method rows in the touched files are not in this spec.

Time: consultant about 8 min; developer about 9 min; tester about 17 min.

Mutants (tester, scratch snapshot, one named test each): killed: `--home` pointing at `project`, `run` using `state` as cwd, the second daemon using an unrelated state directory, the `CARGO_TARGET_TMPDIR` test with default tempdirs (the test ran and failed after the bwrap launch), `HOME` removed (killed at the bwrap home-visibility test). Survivors, all pre-existing (the replaced builders had the same environment and no test reads it): `XDG_RUNTIME_DIR` removed from `Dirs::command` on the paths the tester chose (the tester notes `team.rs` needs it, so it is not equivalent in general), `team_up_pty` with `user_home` and `project` swapped or `HOME` or `XDG_RUNTIME_DIR` dropped (no seam: the PTY assertions do not observe them), a `remote_mode` caller's cwd changed to `state` (no relative path in that test), inherited instead of null stdin (equivalent under a non-tty harness; claim 2). Ledger rows added for the first two groups.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | HIGH: `confine_default_hides_controls_home_visibility` builds its directories under `CARGO_TARGET_TMPDIR` because bwrap mounts a private `/tmp`; a `Dirs::new()` there would hang or fail only when bwrap runs | struct literal with `tempdir_in`, tester must report run or skipped |
| Draft review | consultant | HIGH: deleting `run_binary` leaves unused `Command` and `Output` imports in `teams/main.rs` and `human_inbound/main.rs`, outside the draft's scope; clippy would fail | both files added to scope |
| Draft review | consultant | MEDIUM: call-site counts included the definition (18, 6, 4 are 17, 5, 3); anchor in the method body | counts and anchors fixed |
| Draft review | consultant | MEDIUM: one test starts a second daemon and needs a second `Dirs`; `team_up_pty`'s home, cwd and env mapping was incomplete; drop order unstated | mapping written in section 2 item 6 |
| Draft review | consultant | claim 2 (null stdin) falsification: every command in these tests returns before a stdin check or passes `--yes` | recorded as read |
| Architect | architect | the first lock commit `0616308` carried the unedited draft: the edit script raised on a wrong anchor and the commit ran in the same command chain | corrected in `fe4ebfb` before assignment; commit only after the script's result is verified |
| Tester pass | tester | none invalid (every kill printed its test count; the CARGO_TARGET_TMPDIR kill shows the test ran) | none |

Change tags: all `engineering`. One builder replaces four, `team_up_pty` loses four path arguments to the fixture that already holds them, and the removed tuple helper `test_dirs()` was the same fixture in another shape.

