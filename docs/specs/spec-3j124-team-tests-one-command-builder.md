# Spec 3j124: the team tests build the `a2amx` command in one place

## 0. Status

LOCKED. Context `a2amx-team-command-builder-3j124-2026-12-19`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `aed1202` (spec 3j123).

Scope (may edit): `tests/team/main.rs`, `tests/team/dry_run.rs` (only `HomeDryRun::run`), `tests/team/parse_and_guards.rs` (only the one call at line 179), `tests/team/team_file_lookup.rs` (only the two helper definitions at lines 278 to 303).

Does not touch: `src/`, `docs/` (the architect adds the review record), `Cargo.toml`, `tests/common/`, every other test file, every test body in `team_file_lookup.rs`, and the other `tests/*/main.rs` command builders (a separate family with its own env, see section 4).

Public test seams, unchanged: the `a2amx` binary through `Command`. Behavior-preserving test refactor: every launched command has the same `--home`, arguments, working directory, environment and stdin as before. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j123/findings.tsv` (370 findings), three rows in `tests/team`:

- Code Duplication at `team_file_lookup.rs:278` (`run_binary_in_with_home`) and `:294` (`run_binary_in`): two helpers that build the same `Command` (binary, `--home`, args, cwd, null stdin) and differ only in one `.env("HOME", ..)` line.
- Excess Number of Function Arguments at `main.rs:28` (`run_binary_in_with_home_and_runtime`, 5): a fourth copy of the same builder with two env lines. It has two callers (`HomeDryRun::run`, `parse_and_guards.rs:179`).

Four builders in `tests/team` (`run_binary` at `main.rs:18`, the runtime one at `main.rs:28`, and the two in `team_file_lookup.rs`) repeat one command shape and vary only the working directory and the extra environment. A reader has to compare four near-identical functions to learn which sets `HOME` and which sets `XDG_RUNTIME_DIR`.

Target: one builder returns the `Command`; helpers that need extra environment add it at the call; the five-argument helper disappears.

Alternatives rejected: a `RunEnv` struct with optional `user_home` and `runtime_dir` (a bag for two callers; the builder plus `.env` says the same thing at the call); moving the builders to `tests/common` (the other binaries' builders differ in env and cwd, and `tests/common` is out of scope; design-heavy and low yield, listed in section 4); inlining `run_binary_in` at its 15 call sites (the senior alternative is two layers, `a2amx_command` plus `run_binary`, with each site writing `a2amx_command(home, &project, args).output()`; that edits 15 test bodies outside this scope and lengthens every line for no clarity gain). The three kept names are defensible: `run_binary` (65 calls in `tests/team`) encodes a default (cwd is the root), `run_binary_in_with_home` (12 calls) adds `HOME`, and `run_binary_in` (15 calls) is the result-returning form of the builder that `run_binary` uses. HOME-only has a named helper and HOME plus `XDG_RUNTIME_DIR` has inline `.env` chains because of 12 callers against 2, one of which is `HomeDryRun::run`, itself the named helper for its file. Spec 3j113 rejected a free `a2amx_command` in `tests/common` for four files passing the same paths; here the builder stays local to `tests/team`.

## 2. Target shape

1. `tests/team/main.rs`:

```rust
/// The `a2amx` binary against the root `home`, run from `cwd` with no stdin; callers add the
/// environment they need before `.output()`.
fn a2amx_command(home: &Path, cwd: &Path, args: &[&str]) -> Command
fn run_binary_in(home: &Path, cwd: &Path, args: &[&str]) -> std::io::Result<Output>  // a2amx_command(home, cwd, args).output()
fn run_binary(home: &Path, args: &[&str]) -> std::io::Result<Output>                 // run_binary_in(home, home, args)
```

   `a2amx_command` is the old body of `run_binary` with the working directory a parameter: `Command::new(env!("CARGO_BIN_EXE_a2amx")).arg("--home").arg(home).args(args).current_dir(cwd).stdin(Stdio::null())`, returned without `.output()`. The explicit null stdin stays: `.output()` already defaults stdin to null, but the builder returns a `Command` a caller could `.spawn()`. `run_binary_in` moves from `team_file_lookup.rs` to `main.rs` with the same signature, so `run_binary` can use it. `run_binary_in_with_home_and_runtime` is deleted.
2. `tests/team/team_file_lookup.rs`: the `run_binary_in` definition is deleted (now in `main.rs`, same name and signature, reached through `use super::*`). `run_binary_in_with_home(home, cwd, user_home, args)` stays here as `a2amx_command(home, cwd, args).env("HOME", user_home).output()`; its 13 callers are unchanged.
3. `HomeDryRun::run` (`dry_run.rs:29`) and the call at `parse_and_guards.rs:179` become `a2amx_command(state, project, args).env("HOME", user_home).env("XDG_RUNTIME_DIR", runtime_dir).output()` (with their own variables), keeping their `unwrap_or_else`/`.unwrap()` handling exactly as today.
4. Nothing else changes; no test body, assertion or helper outside the four named is edited; no `#[allow]`, `NOSONAR` or `nosemgrep`. No import changes are expected: `main.rs` keeps using `Command`, `Output` and `Stdio`, and `team_file_lookup.rs` has only `use super::*` (clippy confirms).
5. Test count unchanged (175 by `cargo test --test team -- --list`; 174 `#[test]` lines in `tests/team` plus one in `tests/common/fake_discord.rs`, which the binary includes through `#[path]`).

## 3. Claims about existing code

| # | Claim | Where | Verified how |
| --- | --- | --- | --- |
| 1 | Code Duplication at `team_file_lookup.rs:278` and `:294`; Excess Number of Function Arguments at `main.rs:28` (5) | `findings.tsv` | probed |
| 2 | four builders: `main.rs:18` (cwd = home), `main.rs:28` (cwd, `HOME`, `XDG_RUNTIME_DIR`), `team_file_lookup.rs:278` (cwd, `HOME`), `:294` (cwd); all set `--home`, args and null stdin; none sets other env | `main.rs:18-45`, `team_file_lookup.rs:278-303` | read |
| 3 | `run_binary_in` is called only in `team_file_lookup.rs` (15 calls); `run_binary_in_with_home` only there (12 calls); `run_binary` has 65 calls in `tests/team`; `run_binary_in_with_home_and_runtime` at `dry_run.rs:29` and `parse_and_guards.rs:179` only (calls counted without the definition lines) | `rg -n` over `tests src` | probed |
| 4 | in every builder the `--home` argument is added before the caller's args and `current_dir` and `env` order does not matter to the child | `Command` semantics | read |
| 5 | old helper names occur in `docs/` only in history (`spec-3ex`, `spec-3bj`, `spec-3j121`, and `spec-3j113:21`, which names `a2amx_command` as a rejected alternative) | `rg -n` over `docs` | probed |
| 6 | `docs/verification-debt.md` has no row for these files' helpers | `rg` | probed |

## 4. Out of scope

The command builders in other test binaries (`tests/attach_cli`, `tests/explain.rs`, `tests/refs_and_list.rs`, and the rest of the `CARGO_BIN_EXE_a2amx` users): they differ in env and cwd, live in other `main.rs` files, and unifying them is design-heavy; the test bodies of `team_file_lookup.rs` (the Large Method at 361 is the next spec); the Low Cohesion rows.

## 5. Acceptance

- `cargo test --test team` passes twice (175 tests, as listed); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`.
- `rg -n "CARGO_BIN_EXE_a2amx" tests/team` finds exactly one line, in `a2amx_command` in `main.rs`; `rg -n "run_binary_in_with_home_and_runtime" tests` finds nothing.
- `git diff -U0` shows only the four named places changed (architect reads it).
- Whole-tree scan against `target/scratch/cand-3j123`: the three rows cleared, nothing added.
- Tester pass in a scratch snapshot (this is test-support code, so the pass checks the helpers are really what the tests run): hand mutants in `tests/team/main.rs` and the helpers (swap `home` and `cwd` in `a2amx_command` (the `run_binary` callers are unaffected, the `run_binary_in` tests in `team_file_lookup.rs` should fail); `run_binary` run from a fresh temp dir instead of the root (shows whether any caller depends on cwd = root); drop either env in `parse_and_guards.rs:179` (isolated; the guard runs before the env is read, expected survivor, pre-existing); drop `.env("HOME", ..)` in `run_binary_in_with_home`; drop `XDG_RUNTIME_DIR` in `HomeDryRun::run`; drop `--home`), the tester names the tests that fail for each and classifies survivors. Dropping `.stdin(Stdio::null())` is an equivalent mutant (`.output()` defaults stdin to null); classify it up front. Survivors that the old helpers also had (for example the `XDG_RUNTIME_DIR` ones recorded in `docs/verification-debt.md` for other binaries) are recorded as such, not as regressions.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not exposed).

BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | F1: caller counts included the definition lines (16 and 13 instead of 15 and 12) | counts corrected, `run_binary` count (65) added |
| draft review | consultant | F2: test count read as 174 from attribute lines; the measured list is 175 (one test comes from `tests/common/fake_discord.rs` through `#[path]`) | spec states the measured 175 and why |
| draft review | consultant | F3: dropping `.stdin(Stdio::null())` is an equivalent mutant (`.output()` defaults stdin to null) | classified up front; the explicit null stays because the builder returns a `Command` a caller could spawn |
| draft review | consultant | F4: the import step looked for an unused import that cannot occur | reworded: no import changes expected |
| draft review | consultant | F7/F9/F10: the pass-through question needed a defense, claim 5 missed `spec-3j113:21`, the tester plan lacked the `parse_and_guards.rs` env and `run_binary` cwd mutants | defense and counts added to section 1, claim 5 completed, mutants added |
| implementation | developer | the spec said "13 callers" in section 2.2 and "12" in claim 3 (my own leftover) | developer noticed and reported it; the true count is 12 calls (13 with the definition); no code effect |
| tester pass | tester | the initial `.stdin` mutant run showed 3 failures that did not reproduce (3 reruns of the restored mutant passed 175/175); a test flake under load, reported honestly | recorded as a flake, not a kill; not a regression of this diff |
| tester pass | tester | ambient probe: with `HOME` unset `lifecycle::team_up_start_validation_precedence` fails with `a2amx: HOME not set` | pre-existing (the old `run_binary` also inherited `HOME`), recorded here, not fixed (the suite is documented to run with the ambient environment) |

Times: not measured for this spec.

Mutants: 10 hand mutants, 7 killed (swap `home`/`cwd` 13 tests, no `--home` 54, no args 54, no `HOME` in `run_binary_in_with_home` 1, no `HOME` in `HomeDryRun::run` 2, `run_binary` from a fresh cwd 31, `run_binary_in` cwd 6), 3 survived: `XDG_RUNTIME_DIR` dropped in `HomeDryRun::run`, and `XDG_RUNTIME_DIR` and `HOME` dropped at `parse_and_guards.rs:179`. All three are gaps the old helper had (the same lines; the guard rejects before the env is read, and no dry-run caller reaches the env-consuming path); they are on no security or delivery path and are recorded in `docs/verification-debt.md`. The `.stdin` mutant is equivalent.

CodeScene: 370 to 367 (Excess Number of Function Arguments at `main.rs:28` and both Code Duplication rows in `team_file_lookup.rs` cleared; nothing added). Tags: `engineering` (four near-identical builders become one; the five-argument helper is replaced by two named `.env` calls at the call).
