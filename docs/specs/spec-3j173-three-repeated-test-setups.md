# Spec 3j173: name the repeated setup in three test files

## 0. Status

LOCKED.

Scope: `tests/quota/agy_status.rs`, `tests/suggest.rs`, `tests/hook.rs`. Nothing else: no production code, no
`tests/common`, no docs.

Main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `9e3e43d`. Public seams unchanged
(`quota::from_agy_status`, the `a2amx` binary). Context `a2amx-repeats-3j173-2026-12-23`.

## 1. Why

In each file several tests spell out the same setup or expectation line by line, so the one thing that differs (the model,
the arguments, the case) is hard to see. This is from the next-fix queue of `docs/cs-false-positive-candidates.md`. It is
a readability change; whether a CodeScene row clears is not a goal and not an acceptance criterion.

Every test keeps its name, its inputs, its literal expected values and every assertion.

## 2. `tests/quota/agy_status.rs`

Add two helpers below `status_with_every_group`:

- `fn selected_at_1000(model_id: &str) -> Option<quota::ClaudeRateLimits>`:
  `quota::from_agy_status(&status_with_every_group(model_id), 1000)`.
- `fn limits(five_hour: Option<(u8, u64)>, weekly: Option<(u8, u64)>) -> quota::ClaudeRateLimits`, each pair being
  `(left, resets_at)` of a `quota::ClaudeWindow`. Say so in its doc comment.

The five tests that call `status_with_every_group` become one `assert_eq!` each of `selected_at_1000(model)` against
`Some(limits(..))`. The other tests of the file are not changed, even where they build a `ClaudeWindow`.

## 3. `tests/suggest.rs`

Add `fn confine_command() -> Command`: the `a2amx` binary (`env!("CARGO_BIN_EXE_a2amx")`) with a cleared environment,
passed through `keep_coverage_env`, with the argument `confine`. Every test that builds this command today uses the
helper and then adds its own environment, directory and arguments, in the order it does today relative to each other
(`env("HOME", ..)`, `current_dir(..)`, `arg("suggest")` or `args(["suggest"])`, `arg(path)`, `--help`). The two
`explain_*` tests that compare literal pairs are not changed: a helper would only hide the expected values.

## 4. `tests/hook.rs`

Add `#[track_caller] fn assert_silent_success(output: &Output)` next to `assert_fail_open`: the status is success, stdout
is empty, stderr is empty. Replace the five places that assert exactly these three lines in a row. Places that assert
anything else about an `Output` are not changed.

## 5. Out of scope

Production code, other test files, renaming or merging tests, the `explain_*` tests, CodeScene results.

## 6. Acceptance

1. `cargo test --test quota --test suggest --test hook`: hook 19, quota 60, suggest 30 passed, 0 failed (the same counts
   as at the base).
2. The list of test names of the three targets is unchanged.
3. The tester reads old against new: same inputs, expected values and assertions, and for the command the same
   environment, working directory and argument order.
4. In a scratch copy with its own `CARGO_TARGET_DIR` (never the checkout's `target/`), at least one production mutant per
   changed file is caught by a changed test: the Agy model-group choice (`src/quota.rs`), the text `confine suggest`
   prints (`src/suggest.rs`), and a silent hook path printing to stdout or stderr (`src/hook.rs`).
5. `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` pass.

## 7. Claims about existing code

| Claim | Where | How verified |
| --- | --- | --- |
| `ClaudeWindow { left: u8, resets_at: u64 }`, `ClaudeRateLimits { five_hour, weekly }` of `Option<ClaudeWindow>` | `src/quota.rs:14-24` | read |
| five tests call `status_with_every_group` with `now` 1000 | `tests/quota/agy_status.rs:18-102` | read |
| the command is built six times | `tests/suggest.rs:255,273,291,312,330,348` | read (`rg CARGO_BIN_EXE`) |
| `keep_coverage_env` takes and returns `&mut Command` | `tests/common/mod.rs:254` | read |
| the three-line silent assertion appears at five places | `tests/hook.rs:247,331,383,412,427` | read |
| baseline: hook 19, quota 60, suggest 30 | the three targets at `9e3e43d` | probed |
