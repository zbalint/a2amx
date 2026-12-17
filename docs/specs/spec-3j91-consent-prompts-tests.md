# Spec 3j91: auto-confine consent prompt tests, a `Dirs` fixture and shared prompt steps

## 0. Status

LOCKED. Context `a2amx-consent-prompts-tests-3j91-2026-12-17`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `364724b`.

Scope (may edit): `tests/auto_confine/consent_prompts.rs` only. Does not touch: any `src/` file, `tests/common/`, `tests/auto_confine/main.rs` and the sibling test files (`daemon_use.rs` repeats the same bubblewrap probe; a follow-up may move the probe to `main.rs`), docs other than this spec's review record and the verification ledger.

## 1. Why

CodeScene reports on `tests/auto_confine/consent_prompts.rs` (600 lines, 9 tests): Large Method at L4 (103 lines) and L111 (110 lines), Code Duplication at L284, L342, L462, L507, Low Cohesion and Overall Function Size (target `target/scratch/base-3j90/findings.tsv`). Seven of the nine tests build the same setup by hand: four temp dirs (`state`, `project`, `user_home`, `runtime`), a daemon (`spawn_daemon_process` 5 times, `start_daemon_in` 4), a `config/team.toml` with the same `[confine]` header and `sleep 30` sessions (6 times), the five-element `--home .. team up --detach` argument vector (5 times), and the `PtyHarness::spawn_with_env_in` call with the same two environment pairs (6 times); the bubblewrap probe appears 6 times with a different skip text each time; the three dry-run tests repeat one `run_binary(.., ["team","up","--dry-run","--file", ..])` call and its success assertion.

Alternatives rejected: a macro for the setup (hides what each test arranges); moving fixtures into `tests/common` (other test files do not share this shape; follow-up if a second file needs it); splitting the file by module (Low Cohesion is judged separately, see section 4).

## 2. Target shape

All fixtures are file-local (`use std::path::PathBuf; use tempfile::TempDir;` added to the file, or the names qualified; `common` comes through `use super::*`).

- `struct Dirs { state: TempDir, user_home: TempDir, runtime: TempDir }`, `Dirs::new() -> Dirs` (the three `tempfile::tempdir()` calls). Used by all nine tests. Methods: `write_team(&self, sessions: &[(&str, &Path)])` (writes `config/team.toml`: the `[confine]\nenabled = true\nauto = true\n` header and one `[[session]]` per `(name, cwd)` pair with `command = ["sh", "-c", "sleep 30"]` and `cwd = {:?}`), `up_pty(&self, cwd: &Path) -> anyhow::Result<PtyHarness>` (the `--home <state> team up --detach` vector and the `HOME` and `XDG_RUNTIME_DIR` pairs), `run(&self, cwd: &Path, args: &[&str]) -> std::io::Result<Output>` (calls `run_binary`), `dry_run(&self, cwd: &Path, team_file: &Path) -> Output` (runs `team up --dry-run --file <team_file>` and asserts success with the `stderr: ..` message; returns the `Output` because one test also asserts stdout), `accepted_file(&self) -> PathBuf` (`state/auto-grants.toml`).
- The daemon stays a local of each test, declared after `dirs` (and after any `project` directory) so Rust drops it first, as today: `let _daemon = common::spawn_daemon_process(dirs.state.path(), dirs.user_home.path(), dirs.runtime.path());` for the PTY tests and `let _daemon = in_process_daemon(dirs.state.path()).await;` for the six in-process callers. A struct field `_daemon` is rejected: fields drop in declaration order, and a daemon dropped after `state` cannot run `daemon stop`, so every test would wait the 15 s kill deadline.
- `async fn in_process_daemon(state: &Path) -> common::Daemon`: `common::start_daemon_in(state, Some("host-a"), a2amx::messaging::Limits::default()).await`.
- `async fn bubblewrap_missing(test: &str) -> bool`: runs `bwrap --version`; when it does not succeed, prints `skipping {test}: bubblewrap unavailable` and returns true. Skip texts: the five existing ones stay verbatim (`auto consent start test`, `PTY auto consent test`, `PTY auto refusal test`, `PTY auto dedupe test`, `PTY accepted-grant subtraction test`, `PTY no-new-grants test`: six, one per gated test); a split test reuses its parent's text. The three dry-run tests are not gated and stay ungated.
- `fn accepted_entry(project: &Path, grants: &[&str]) -> String`: `format!("[projects.{:?}]\ngrants = {grants:?}\n", project.to_string_lossy())`; it must not be named `accepted` (test A has a local of that name). Call sites: the five single-entry texts and the two-entry expected text (`accepted_entry(a, ..) + "\n" + &accepted_entry(b, ..)` in sorted order).
- PTY steps repeated 6 and 4 times: `wait_for_consent(pty: &mut PtyHarness) -> anyhow::Result<()>` (`wait_for_text("Accept these for auto mode in this project (", 10 s)`), `accept(pty: &mut PtyHarness) -> anyhow::Result<()>` (`send(b"y\n")` then `assert_eq!(wait_exit(10 s)?, 0)`), and `count_lines(screen: &str, prefix: &str) -> usize` (the three `screen.lines().filter(starts_with(..)).count()` blocks).
- Long team texts and expected stderr (over 100 columns) go in `const`s so rustfmt keeps formatting the calls.

Test changes:
- `refusal_blocks_auto_start_and_yes_is_one_run_only` becomes `refusal_blocks_auto_start_without_writing`, `legacy_auto_grants_file_is_ignored_by_dry_run` and `yes_is_one_run_only` (consultant hand counts about 35, 18 and 32 lines). Each builds its own `Dirs`, project, in-process daemon, `global_auto_file` and `Cargo.toml` marker; the legacy and `--yes` tests seed `state/auto-grants` with `cache\ncargo\n` after the daemon starts. What the split gives up: the base pins one sequence on one state root (refusal, then legacy dry run, then `--yes`); the refusal test's "no `auto-grants.toml`" assertion covers the toml side of that. Accepted. The `which bwrap` symlink (`state/bwrap-path/bwrap`) stays, inline, in `yes_is_one_run_only` only (see Amendment 1).
- `pty_yes_persists_accepted_grants_with_private_mode` becomes project A's test (accept, `list` shows `worker`, file text, mode `0o600`, `.cargo` exists) and `pty_yes_for_a_second_project_appends_in_sorted_order`, which seeds project A's entry with `accepted_entry` and runs one real PTY accept for project B, then asserts the two-entry sorted text. Seeding loses three things the base never asserted: worker A still running during B's run, `.cargo` pre-existing, and the file B rewrites having mode 0600 from a real write. Accepted and recorded.
- The three dry-run tests use `Dirs::dry_run`; `pty_no_and_eof_refuse_without_starting_or_writing` keeps its two inputs (`n\n`, EOT) through a file-scope `async fn refuses(input: &[u8])`.

Behaviour preserved: every assertion, expected string and timeout. Order of effects in every test: dirs, then the daemon (it creates `config/` and `state/`), then seeded files (`team.toml`, `auto-grants.toml`, `Cargo.toml`), then the client run; a seed written before the daemon starts would fail. On a panic, the PTY drops first, then the daemon (stopped through `daemon stop`), then the temp dirs.

## 3. Out of scope

`daemon_use.rs`, `main.rs`, `tests/common`; the Low Cohesion finding if it remains (record evidence); any `src/` change.

## 4. Acceptance

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `git diff --check`.
- `cargo test --test auto_confine -- --list`: the base names, minus `refusal_blocks_auto_start_and_yes_is_one_run_only`, plus the named splits (`refusal_blocks_auto_start_without_writing`, `legacy_auto_grants_file_is_ignored_by_dry_run`, `yes_is_one_run_only`, `pty_yes_for_a_second_project_appends_in_sorted_order`); everything else unchanged. `cargo test --test auto_confine consent_prompts -- --nocapture` shows no `skipping ...: bubblewrap unavailable` line (bwrap is installed here); if it appears, that is BLOCKED, not a pass.
- Staged `scripts/codescene-count.sh compare target/scratch/base-3j90 CAND`: the two Large Methods and the four Code Duplication findings cleared, or named with the remaining pair and evidence; Low Cohesion and Overall Function Size dispositioned on merit with the numbers from the run, not by analogy.
- Full `cargo test` once. Tester mutation check (all isolated, scratch snapshot, AGENTS.md bounds): `--detach` dropped from `up_pty`; `HOME` and `XDG_RUNTIME_DIR` swapped; `write_team` header `auto = true` changed; `accepted_entry` grants order; the `list`-shows-no-worker assertion removed (base and candidate); the mode check; `count_lines` prefix; seeded entry grants changed; `src/`: the consent prompt text, the `0o600` mode of `auto-grants.toml`, dedupe of identical grants across sessions, subtraction of seeded grants. A changed skip text is unobservable where bwrap exists: not a mutant.

## 5. Claims (to verify)

| claim | where | how |
| --- | --- | --- |
| 600 lines, 9 tests, findings at L4, L111, L284, L342, L462, L507 | file, `base-3j90/findings.tsv` | read |
| bwrap probe 6, `spawn_daemon_process` 5, `start_daemon_in` 4, `spawn_with_env_in` 6, `"--home".to_owned()` 5, `sleep 30` 6 | file | probed (`rg -c`) |
| `spawn_daemon_process(state, home, runtime) -> DaemonProcess`; `PtyHarness::spawn_with_env_in(args, home, cwd, env)` | `tests/common/mod.rs` L289, `tests/common/pty.rs` L59 | read |
| the bubblewrap probe also appears in `daemon_use.rs`, `confine_show.rs`, `explain.rs` with other texts | `rg 'bubblewrap unavailable' tests` | probed |
| ~~the `which bwrap` symlink dir is dead setup~~ FALSE: `common::start_daemon_in` creates `<dir>/bwrap-path` and passes it as the daemon's `bwrap_path`; a test that starts a confined session needs the `bwrap` symlink inside it (see Amendment 1) | `tests/common/mod.rs` L369-377, `src/daemon/launch.rs` L118-121 | read (developer, architect) |
| `DaemonProcess::drop` runs `daemon stop` against the state path, so the daemon must drop before the state `TempDir` | `tests/common/mod.rs` L258-286 | read (consultant) |
| four tests use `start_daemon_in` and five `spawn_daemon_process` (the first test counts as one of the four) | file | probed |
| the wait for the consent prompt appears 6 times, `send(b"y\\n")` plus exit 0 4 times, `screen.lines().filter(starts_with).count()` 3 times (L324, L390, L394) | file | read (consultant) |

## Amendment 1 (BLOCKED by the developer, adjudicated by the architect)

The locked text said the `which bwrap` symlink directory is dead setup and deleted it. That claim was wrong: `common::start_daemon_in` sets the daemon's `bwrap_path` to `<state>/bwrap-path`, and `src/daemon/launch.rs` L118-121 resolves bubblewrap there, so a test that starts a confined session through the in-process daemon needs `bwrap` symlinked into that directory. Only `yes_is_one_run_only` starts such a session (the refusal and legacy dry-run tests never launch bwrap; the PTY tests use `spawn_daemon_process`, which passes `PATH`). Decision: the symlink setup stays, written inline in `yes_is_one_run_only` (the `which bwrap` lookup, `create_dir_all`, `symlink`, as in the base L8-22); no helper, since there is one caller. `in_process_daemon` and the daemon-as-local rule are unchanged. Acceptance is unchanged: `yes_is_one_run_only` must pass with no `skipping` line.

## Review record

Models: architect Claude Sonnet 5.5 (`claude-sonnet-5-5`); consultant `claude-opus-5-5`; developer harness `agy`, Gemini 4 Hydrogen (Medium); tester harness `omp`, `openai-codex/gpt-5.6-luna`.

BLOCKED/amend cycles: 1 (developer, Amendment 1).

Result: `tests/auto_confine/consent_prompts.rs` (600 lines, 8 findings) lost all 8: two Large Methods, four Code Duplication, Low Cohesion and Overall Function Size; CodeScene 511 to 503, none added, file score 10.00. Fixtures `Dirs`, `in_process_daemon`, `bubblewrap_missing`, `accepted_entry`, `wait_for_consent`, `accept`, `count_lines`, `refuses` and five consts; the refusal test became three, the persist test two (the second project is seeded), 9 tests became 12 (40 in the `auto_confine` binary). The Low Cohesion finding cleared because every test now shares `Dirs`.

Time: developer about 22 min (with the BLOCKED round); tester about 40 min (19 mutants, two base reruns).

Mutants: tester 14 killed (header, entry order, mode assertion, prefixes, seed, prompt text, `n` for `y`, `--yes` removed, sorted branch, writer mode, dedupe, subtraction, consent text); developer 8 killed; architect 1 (`assert_ne` to `assert_eq` in `refuses`): killed by `pty_no_and_eof_refuse_without_starting_or_writing`. Survivors (gaps, none on a security or delivery path; ledger row in `docs/verification-debt.md`): `--detach` dropped, `HOME`/`XDG_RUNTIME_DIR` swapped (both also survive on base), refusal `list` assertion removed, legacy seed emptied, `write_team` without `cwd`; `src/omp.rs` initial mode is equivalent.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | a `Sandbox` struct owning the daemon drops `state` before the daemon (15 s kill wait per test) and fits only half the file | `Dirs` fixture, daemon a local declared after it (architect miss) |
| Draft review | consultant | free `fn accepted` collides with a local of that name; grants as a quoted string | `accepted_entry(project, &[&str])` (architect miss) |
| Draft review | consultant | dry-run helper defined under two names with five arguments; split-test skip texts unnamed; second PTY run replaceable by a seeded entry (I suspected not) | one `Dirs::dry_run`, parent texts reused, seeded entry with the three lost observations recorded (architect miss) |
| Draft review | consultant | prompt wait, accept and line-count steps repeated and not in the draft; long literals; no-skip check; order of effects | added helpers, consts and acceptance lines (architect miss) |
| Implementation | developer | BLOCKED: the which-bwrap symlink dir is not dead; `common::start_daemon_in` passes it to the daemon, so `yes_is_one_run_only` fails without it | Amendment 1: symlink kept inline in that test (architect and consultant miss: only `src` was probed, not `tests/common`) |
| Tester pass | tester | BLOCKED: the gate on `legacy_auto_grants_file_is_ignored_by_dry_run` read as a violation of "dry-run tests are not gated" | adjudicated: the three base dry-run tests stay ungated, a split keeps its parent's gate; no spec change (tester misread; spec wording ambiguous) |

Change tags: all fixtures and splits: engineering (each removes text repeated 4 to 6 times or gives a long test one behaviour). No cs-driven change.
