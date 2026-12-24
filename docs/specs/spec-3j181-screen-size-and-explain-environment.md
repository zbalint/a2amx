# Spec 3j181: a named screen size for quota sessions, named environment for the explain runs

## 0. Status

LOCKED.

Scope: `tests/quota/daemon_limits.rs` and `tests/explain.rs` only. No production code, no other file.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `b29a679`. No public seam changes. Context
`a2amx-screen-size-and-explain-env-3j181-2026-12-24`.

## 1. Why

`status_line_session_sized` takes `cols: u16, rows: u16`, and its four callers each write `169, 51`, unnamed.
`run_binary_with_context` takes four paths in a row (`home`, `cwd`, `user_home`, `runtime`); two can be swapped
silently, and its two callers repeat the same four. Rejected: a params struct for either; hiding one of the helper's
five independent inputs to satisfy a threshold.

## 2. `tests/quota/daemon_limits.rs`

- Add `const OMP_SCREEN: Size = Size { cols: 169, rows: 51 };` beside the script constants, with a one-line doc comment
  saying that this is the screen the OMP fixtures are drawn for (their scripts paint row 41). `Size` arrives through `use super::*;`.
- `status_line_session_sized` takes `size: Size` instead of `cols` and `rows` and fills `NewSession` from it.
- The four sized calls pass `OMP_SCREEN`. `status_line_session` passes `Size { cols: 80, rows: 24 }`.
- The `NewSession` elsewhere in the file and all assertions stay.

The helper keeps five inputs; that is expected.

## 3. `tests/explain.rs`

Replace `run_binary_with_context` with a helper of the same name and the signature
`(home: &Path, cwd: &Path, env: &[(&str, &Path)], args: &[&str]) -> std::io::Result<Output>`, applying the pairs with
`Command::envs(env.iter().copied())`. In `exited_confined_explain_reports_denial_help` define once, after `cwd`,
`let env = [("HOME", user_home.path()), ("XDG_RUNTIME_DIR", runtime.path())];` and pass `&env` in both calls. The command
is otherwise identical: same binary, `--home`, args, current directory, closed stdin.

## 4. Out of scope

Other tests and helpers, expected values, the other `quota` modules, CodeScene results.

## 5. Acceptance

1. `cargo test --test quota` passes 60 and `cargo test --test explain` passes 16, same names as at `b29a679`;
   `exited_confined_explain_reports_denial_help` runs, not skipped.
2. The tester confirms every created session has the same `cols` and `rows` as before and the explain command is built
   the same, both environment variables included.
3. Isolated mutant under `target/scratch/3j181/` with its own `CARGO_TARGET_DIR`: `OMP_SCREEN` with `rows: 53` is
   caught: the painted row 41 then lies above the 12 bottom rows the quota scan reads, so
   `daemon_limits::list_and_list_agents_report_an_omp_limit` times out. (A shorter screen is no mutant: the cursor move
   is clamped to the last row.) Also report, as information, whether dropping the `envs` line from the helper is caught (rename `env` to `_env` in
   that mutant, and check that the confined test ran);
   the old `.env` lines had no assertion of their own, so a survivor there is recorded, not fixed here.
4. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.

## 6. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| all sized calls pass `169, 51`; the only other caller of the sized helper is `status_line_session` with `80, 24` | `tests/quota/daemon_limits.rs:15,112-129,215-231` | read |
| `Size` has public `cols: u16`, `rows: u16` and is imported by the parent module | `src/emulator.rs:23-27`, `tests/quota/main.rs:7` | read |
| `run_binary_with_context` has two callers, both in one test with the same four paths | `rg run_binary_with_context tests` | probed |
| the confined test runs on this host | `cargo test --test explain exited_confined -- --nocapture` | probed |
| baselines 60 and 16 | `cargo test --test quota`, `--test explain` | probed |

## Review record

Models: architect Claude Sonnet 5.6; consultant GPT-6 (Codex); developer planning and working Gemini Helium (Medium), no advisor; tester opencode-go/deepseek-v4.1-flash (OMP, no advisor model exposed). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (GPT-6) | the required mutant (`rows: 24`) could not be caught: the cursor move is clamped to the last row, and "need this screen" was wrong | `rows: 53`, and the doc comment says the screen the fixtures are drawn for, before lock |
| implementation | developer (Gemini), architect | dropping or mispointing the environment pairs of the explain runs survives | gap, older than this spec; `docs/verification-debt.md` |
| tester pass | tester (deepseek) | ignoring `size` in the session helper survives | gap, older than this spec; `docs/verification-debt.md` |

Checks: developer 2 mutants and full suite; tester compared sizes and the command, ran 2 mutants (1 caught, 1 the survivor above); architect 2 mutants (1 caught, 1 the environment survivor). Fresh `cargo fmt --check` and clippy clean, `cargo test` 75 suites, 2373 passed, 0 failed, 3 ignored. CodeScene 205 to 203, none added; the session helper keeps its argument finding. Change tag: `engineering`.

