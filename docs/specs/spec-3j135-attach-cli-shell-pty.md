# Spec 3j135: the attach CLI tests spawn a shell script under a PTY through one helper

## 0. Status

LOCKED. Context `a2amx-attach-cli-shell-pty-3j135-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `040db38` (spec 3j134). Scan baseline: `target/scratch/cand-3j134` (338 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/attach_cli/main.rs` (one new helper), `tests/attach_cli/scroll_and_mouse.rs` (three tests), `tests/attach_cli/status_and_team_line.rs` (the two spawn sites at `:141` and `:163`, both in `team_line_renders_clicks_switches_and_toggles_for_real_attach`, `:117`).

Does not touch: `src/`, `docs/` (the architect adds the review record), the other test files, `tests/common/` (including `PtyHarness`), the two `spawn_program` sites in `attach_session.rs` (`:192` runs `env`; `:209` is an `sh -c` spawn that passes a non-empty environment, which `shell_pty` does not take; no finding on either).

Public test seams, unchanged: `PtyHarness::spawn_program` and the harness's `wait_for_text`, `wait_for_raw_contains`, `send`, `screen_text`, `wait_exit`. Behavior-preserving test-support refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j134/findings.tsv:74-75`: two Code Duplication rows in `tests/attach_cli/scroll_and_mouse.rs` at `:30` and `:58`, the first and third of the three `raw_wait_*` tests. Each builds a temp directory, a two-element `["-c", script]` vector and a `PtyHarness::spawn_program("sh", &args, dir.path(), &[])`, differing only in the script. The same spawn is written twice more in `status_and_team_line.rs` (`:141`, `:163`, with a script built by `format!`).

One operation, repeated five times: run `sh -c <script>` under a PTY in a given directory. Target shape, in `tests/attach_cli/main.rs` beside `run_cli` and `run_binary`:

```rust
/// Runs `sh -c script` under a PTY with `home` as its `A2AMX_HOME`; the child's working directory is the test process's.
fn shell_pty(home: &Path, script: &str) -> anyhow::Result<PtyHarness> {
    let args = ["-c".to_owned(), script.to_owned()];
    PtyHarness::spawn_program("sh", &args, home, &[])
}
```

- The three `raw_wait_*` tests keep their `let dir = tempfile::tempdir()?;` line and call `shell_pty(dir.path(), "<script>")?`; the `args` vectors are removed. Scripts, waits and assertions are unchanged.
- The two `status_and_team_line.rs` sites call `shell_pty(dir.path(), &small_command)?` and `shell_pty(dir.path(), &command)?`; the `small_args` and `args` vectors are removed.
- `Path` is already imported in `main.rs` (`use std::path::Path;`).

Alternatives rejected: a helper that also creates the temp directory (the two status sites reuse a directory that holds a started daemon's state); a macro; moving the helper into `tests/common` (one test crate uses it; a later spec if another crate does); folding the three self-tests of the PTY harness into one parameterized test (they pin three different behaviors by name).

## 2. Claims about existing code

| # | Claim | Where | Verified |
| --- | --- | --- | --- |
| 1 | the two rows | `findings.tsv:74-75` (lines 30 and 58 are the `#[test]` lines of `raw_wait_observes_late_bytes` and `raw_wait_accepts_empty_needle`) | read |
| 2 | `spawn_program("sh"` with an empty environment appears at five sites: `scroll_and_mouse.rs:36`, `:46`, `:61`, `status_and_team_line.rs:141`, `:163`. A sixth `sh` spawn, `attach_session.rs:209-211`, is split over lines by rustfmt and passes four environment pairs; a single-line `rg` misses it | `rg -U 'spawn_program\(\s*"sh"' tests` (multi-line) | probed |
| 3 | no other test crate spawns `sh` through `spawn_program` | same multi-line `rg` over `tests` | probed |
| 4 | the other `spawn_program` sites in `tests/attach_cli` are `attach_session.rs:192` (`env`) and `:209` (`sh` with a non-empty environment); neither has a finding | `rg -n "spawn_program" tests/attach_cli`, read | probed |
| 4a | `home` of `spawn_program` is the child's `A2AMX_HOME` only; `cwd` is `None`, set only by `spawn_with_env_in` | `tests/common/pty.rs:80`, `:94-99` | read |
| 5 | `PtyHarness::spawn_program(program, args: &[String], home: &Path, environment: &[(&str, &str)])` | `tests/common/pty.rs:74` | read |
| 6 | the `raw_wait_*` test names occur only in `scroll_and_mouse.rs`; the diagnostics they assert come from `tests/common/pty.rs:275-279` (`timed out waiting for raw output to contain`, `needle.escape_ascii()`, `self.diagnostics()`; `raw output:` is inside `diagnostics()` at `:250`, shared with other waits) | `rg -n raw_wait tests`, `rg -n "timed out\|raw output:" tests/common/pty.rs` | probed |
| 7 | `tests/attach_cli` lists 64 tests (the consultant's attribute count of 63 misses a test the `--list` run counts); the change keeps the `--list` count the developer takes before it starts | `cargo test --test attach_cli -- --list` | probed in spec 3j134 |
| 8 | `main.rs` imports `std::path::Path` and `common::pty::PtyHarness` | `main.rs:7`, `:23` | read |

## 3. Out of scope

The nine attach tests in `scroll_and_mouse.rs` (they repeat a daemon-plus-attach prefix and detach suffix without a finding), the Large Method rows in the other attach files (a later spec, with a session fixture), `PtyHarness`, the `env` spawn sites.

## 4. Acceptance

- `cargo test --test attach_cli` passes twice (64 tests, names unchanged); `cargo clippy --all-targets -- -D warnings`; `cargo fmt --check`; `git diff --check`; no added `#[allow`, `NOSONAR` or `nosemgrep` in `tests/attach_cli`.
- `rg -U -c 'spawn_program\(\s*"sh"' tests/attach_cli` reports `main.rs:1` and `attach_session.rs:1` (the excluded non-empty-environment spawn) and no other file; `rg -n "fn shell_pty" tests/attach_cli` lists one definition.
- Whole-tree scan against `cand-3j134`: the two `scroll_and_mouse.rs` Code Duplication rows cleared, nothing added. "Nothing added" is judged by file, line and category (the Large Method at `status_and_team_line.rs:117` stays and only its line count changes). A new row is fixed or the spec reverted before any push (3j131 lesson). Pre-check for the developer: run `cs review --output-format json tests/attach_cli/scroll_and_mouse.rs` after the edit. Fallback if the two duplication rows survive (the three bodies stay near-identical in structure after the helper, which the consultant could not rule out): do not contort them; revert nothing, report it, and the architect records the two rows as one false-positive candidate in `docs/cs-false-positive-candidates.md` (three named self-tests of the PTY harness, each pinning a different behavior, which the rejected parameterized test would merge). The helper stays: it removes the repeated spawn from five sites.
- Tester pass in a scratch snapshot, mutants of the helper and of the pinned harness behavior: `shell_pty` drops the `-c` argument; passes an empty script; ignores `home` and passes another directory as `A2AMX_HOME` (expected killed by `team_line_renders_clicks_switches_and_toggles_for_real_attach`, since the child's `a2amx attach` finds the daemon through `A2AMX_HOME`; unobservable for the `raw_wait_*` tests); `wait_for_raw_contains` in `tests/common/pty.rs` drops one part of its timeout error, one mutant per part (`timed out` at `:276`, the escaped needle at `:277`, `self.diagnostics()` at `:278`; never edit `:250`, which other waits share), each pinned by an assert of `raw_wait_times_out_with_diagnostics`; `wait_for_raw_contains` returns an error for an empty needle (deleting `needle.is_empty() ||` at `:265` panics in `windows(0)` and is still killed). `shell_pty` passing extra arguments or a non-empty environment is unobservable for these scripts and is not run. Name the killing test of each or classify the survivor. Each converted test (`raw_wait_*` x3, the status test) passes alone twice. The tester uses `ulimit -S -u` only, runs from inside the scratch snapshot (`touch` the mutated file), deletes only paths it created, and leaves the owner's `AGENTS.md` alone.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna (advisor model not disclosed). BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (Opus 5.5) | False claim: `home` of `spawn_program` is the child's `A2AMX_HOME`, not its working directory (`pty.rs:80`, `:94-99`); the helper's doc comment and the home-ignored mutant rationale were wrong | doc comment and mutant corrected; claim 4a added; the mutant is killable by the team-line test |
| draft review | consultant | claims 3 and 4 said no other `sh` spawn exists; `attach_session.rs:209` is an `sh -c` spawn split over lines by rustfmt, missed by the single-line `rg` | claims corrected (non-empty environment is the reason it stays out); acceptance uses a multi-line `rg -U` |
| draft review | consultant | no fallback if the two duplication rows survive; anchor for the timeout-message lines off (`:275-279`, not `:276-297`) | fallback named (one false-positive candidate); anchors and the `:278` mutant site fixed |
| tester pass | tester (luna) | the first `needle.is_empty() ||` deletion was a no-op (empty diff); disclosed and not credited, redone | corrected delta killed by `raw_wait_accepts_empty_needle` |
| architect review | architect | no problems found; whole-tree scan 338 to 336 (two Code Duplication rows in `scroll_and_mouse.rs` cleared), nothing added, so the named fallback was not needed | |

Times: not measured for this spec.

Mutants (tester, 11 run, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged): 7 killed (empty script; `home` ignored; the three timeout-message parts; `is_empty` deletion; and `command` for `small_command`, killed by compilation; dropping `-c` is killed by the team-line test). Survivors, all gaps in the existing `raw_wait_*` tests and none on a product path: dropping `-c` survives `raw_wait_observes_late_bytes` (the shell's missing-file error contains both words), and removing `sleep 1` from the late-bytes script, `sleep 30` to `true`, and `printf first; sleep 30` to `printf first` all survive. One ledger row in `docs/verification-debt.md`.

CodeScene: `engineering` change (one named helper for five identical spawns). Design read: `shell_pty` is four lines with five callers and a doc comment that states what `home` means; the two `attach_session.rs` spawns stay out because they pass an environment.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
