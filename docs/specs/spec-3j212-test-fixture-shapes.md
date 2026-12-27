# Spec 3j212: clearer fixtures in the attach model, codex and quota tests

## 0. Status

LOCKED. Amendment 1 applies.

Scope: `tests/attach_model/` (files that call `test_model`, and `main.rs`),
`tests/codex/main.rs` and `tests/quota/daemon_limits.rs`. Main checkout, branch `develop`, base `d5ad8d7`. Context:
`a2amx-codescene-triage-2026-12-22`. Reference: `target/scratch/3j212-trial/diffs/`, changed as
§2, §4 and §5 say.

## 1. Why

- E145: `test_model(false, 0, false, None, t0)` passes four unnamed values; a reader cannot tell
  what a call sets up.
- E161: `Case::launch` inlines the wait for the fake app-server's listen socket in the middle of
  the launch.
- E162: each OMP screen script writes to fixed rows and needs a matching terminal size, but the
  two are passed separately.

E159 stays open: the only shape that clears it is a single-caller helper that exists for the line
count. E158 (`the_bridge_relays_the_three_tools`) stays open: the trial split it in two, which
loses the check that four tool calls work in sequence on one bridge connection.

## 2. `tests/attach_model/`

`main.rs`: `#[derive(Default)] struct ModelOptions { in_team, granted_top, viewer, viewer_after }`
with `ModelOptions::team()` (`in_team`, `granted_top: 2`) and `ModelOptions::viewer()`
(`viewer`); `test_model(options: ModelOptions, t0: Instant)`. Every call sets exactly the values
it passes today, including the call that sets both viewer and team values. As
`E145-attach-model.diff`.

One new test in `geometry.rs`: no test fails when `team()`'s `in_team` is false. A team model
with two reserved rows gets `C-b s` twice before any reattach; the test asserts the whole second
`Step`. In a team, the second press wants the two rows it still has, so it contains no
`Intent::Switch` (`src/attach/model.rs`, the `desired_top != granted_top` branch).

## 3. `tests/bridge/main.rs`

Unchanged.

## 4. `tests/codex/main.rs`

Extract only `async fn wait_for_listen_socket(args_file: &Path, created: &mut
JoinHandle<Response>) -> PathBuf`, with the existing comment, `select!` and URL parsing. The fake
executable install stays inline (the trial's `install_fake_codex` is not taken).

## 5. `tests/quota/daemon_limits.rs`

`struct Screen<'a> { script: &'a str, size: Size }`. `status_line_session_sized(admin, name,
harness, screen: Screen<'_>)`. The constants `OMP_EXHAUSTED_SCRIPT` and `OMP_HEALTHY_SCRIPT` are
replaced by `const OMP_EXHAUSTED: Screen<'static>` and `const OMP_HEALTHY: Screen<'static>`, each
holding its script and `OMP_SCREEN`; the four call sites pass one constant.
`status_line_session` keeps its signature and builds the 80 by 24 `Screen`.

## 6. Coverage

The new test of §2 is the only added assertion.

## 7. Out of scope

`src/`, E158, E159, a shared executable-writing helper for the codex tests, other tests, ledger,
changelog.

## 8. Acceptance

- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
- `--list`: `attach_model` gains the one new test; `codex` and `quota` are unchanged.
- Apart from the new test, no assertion is added, removed or weakened.
- CodeScene compare: E145, E161 and E162 are gone, nothing added.
- Mutants, isolated, each in the fixture: `ModelOptions::team()` `granted_top` to 0;
  `ModelOptions::viewer()` `viewer` to false; `team()` `in_team` to false (fails the new test);
  `OMP_EXHAUSTED` size to 80 by 24. Each fails a named test.

## 9. Claims

| claim | where | verified |
| --- | --- | --- |
| a team model that shows the status again before reattaching wants the rows it has; a non-team model wants none | `src/attach/model.rs:46`, `:591` | read by architect |
| `OMP_EXHAUSTED_SCRIPT`, `OMP_HEALTHY_SCRIPT` and `OMP_SCREEN` are used only in `daemon_limits.rs`, at four call sites | grep of `tests/quota/` | read by architect |
| with only `wait_for_listen_socket` extracted, `tests/codex/main.rs` scores 10.00 | scratch copy, `cs check` | probed by architect |
| trial: its targets passed, clippy clean; fixture mutants killed, `in_team` survived | scratch trial | probed by developer |

## Amendment 1

§5 is withdrawn: `tests/quota/daemon_limits.rs` is not edited, and E162 stays open. With the
screen constants of §5 two similar tests are reported as Code Duplication, which §8 forbids. The
trial's inline `Screen { .. }` at four call sites avoids that, but choosing it over the constants
would be for the report only. So §8 expects E145 and E161 gone, `quota` unchanged, and the
`OMP_EXHAUSTED` mutant is dropped. §0 scope no longer includes the quota file.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), no advisor stated; tester opencode-go/deepseek-v4.1-flash
(OMP). BLOCKED cycles: 1. Both changes are tagged `engineering` by the consultant. Final run by
the architect: 2389 passed, 0 failed, 3 ignored; fmt and clippy clean. CodeScene 126 to 124, no
new finding. Architect mutants: `team()` `in_team` false (killed by the new test) and
`desired_top` ignoring the hidden status line (killed by two tests).

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the bridge split was report-driven and lost the four-calls-on-one-connection sequence | dropped before lock |
| draft review | consultant | the surviving `in_team` mutant could be closed rather than recorded | one new test, before lock |
| implementation | developer | §5 screen constants add two Code Duplication findings, which §8 forbids; the architect had not probed that shape | Amendment 1: quota change withdrawn |
| tester pass | tester | an inherited `CARGO_TARGET_DIR` pointed at an older scratch directory | set explicitly |
