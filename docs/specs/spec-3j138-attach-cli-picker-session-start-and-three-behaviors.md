# Spec 3j138: the attach CLI tests start a detached shell session through one helper, and the picker's first test is three tests

## 0. Status

LOCKED. Context `a2amx-attach-cli-picker-3j138-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `8ff3df4` (spec 3j137). Scan baseline: `target/scratch/cand-3j137` (331 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/attach_cli/main.rs` (one new helper beside `run_cli`), `tests/attach_cli/picker.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), the other attach test files (they keep their own `run_cli(["new", ...])` calls; later specs adopt the helper where a finding needs it), `tests/common/`.

Public test seams, unchanged: the `a2amx` binary (`new`, `attach`, `team up`), `PtyHarness`, the picker screen text. Behavior-preserving test-support refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j137/findings.tsv`: two Large Method rows in `tests/attach_cli/picker.rs`: `picker_switches_sessions_and_exit_status_is_reported` (`:4`, 102 lines) and `picker_folds_teams_and_filters` (`:271`, 71 lines; the limit flags 70).

- `:4` pins three independent behaviors in one scenario: (1) the picker lists the current session as the `>s1` row with its fixed cells, and selecting that row redraws the live session; (2) a switch to a session attached elsewhere fails with `attached elsewhere`, the picker stays open, and the same switch succeeds once the holder detaches; (3) a session that exited with code 7 prints `[session s3 exited with code 7]` on attach and appears in the picker as `exited(7)`. They share only the first two sessions.
- Every one of them (and 25 more in the other `tests/attach_cli` files) starts a session with `run_cli(home, ["new", "--detach", ["--name", name,] "--", "sh", "-c", script])` followed by `assert_eq!(code, 0)`: ten to twelve lines of vertical argument list for one operation. `picker.rs` has six such calls today (`:6`, `:20`, `:77`, the scroll test's loop, the team-sections test, and `:273`); after the split it has eight, because the session `aa` is started in all three new tests.

Target shape, in `tests/attach_cli/main.rs` beside `run_cli`:

```rust
/// Starts a detached session running `sh -c script`, with `name` when given, and returns the `new` command's screen text. The command must exit 0.
fn new_detached_shell(home: &Path, name: Option<&str>, script: &str) -> anyhow::Result<String>
```

- It builds `["new", "--detach"]`, then `["--name", name]` when given, then `["--", "sh", "-c", script]`, runs `run_cli`, requires exit 0 with `anyhow::ensure!(code == 0, "a2amx new exited {code}: {screen}")` (the screen text is the diagnostic a failing `new` needs) and returns the screen text. `name` stays optional: the exit-7 session has a generated name and the `cells[1]` check pins that.
- `picker.rs`: every call uses it (the two team tests and the plain-session test use the returned text; callers that did `assert!(created.contains("s1"))` keep that line).
- `picker_switches_sessions_and_exit_status_is_reported` becomes three tests, each with its own daemon:
  - `picker_lists_the_current_session_row_and_selecting_it_redraws_the_live_session` (old `:35-61` plus the reopen at `:64`): one session `aa` (`printf '%s%s' o ne; sleep 30`), attach `s1`, wait `one`, open the picker (`^B w`), wait the six headers, the `>s1` row's cells, Enter, wait `one`; then open the picker a second time in the same client (`^B w`, wait `a2amx sessions:`, `q`), because the old test reopened it after a current-row select and that pin falls between the three tests; then `^B d`, wait `[detached from s1]`, `wait_exit == 0`.
  - `picker_switch_to_a_session_attached_elsewhere_fails_until_the_holder_detaches` (old `:20-38`, `:63-75`): sessions `aa` and `bb` (`printf '%s%s' t wo; sleep 30`); spawn the blocker on `s2` and wait `two`; then spawn `attached` on `s1` and wait `one` (the order matters: without the blocker's wait the Down-Enter can race its attach and the refusal never appears); open the picker; send Down and Enter; wait `attached elsewhere`; the blocker sends `^B d`, waits `[detached from s2]` and exits; `attached` sends Enter, waits `two`, `^B d`, waits `[detached from s2]`, `wait_exit == 0`. This test is the only real-daemon pin of the switch request's `force: false` (spec 3j44's mutant "switch with force true" was killed only by the old test, because the fake daemon ignores `force`); the tester runs that mutant against it.
  - `picker_lists_an_exited_session_with_its_code_after_attach_reports_it` (old `:77-110`): session `aa`, then a session that prints `bye` and exits 7 (`s2` now, `s3` before; `bb` is not started): attach it, wait `[session s2 exited with code 7]`, exit 0 and the alternate-screen restore bytes `\x1b[?1049l` in the raw output; attach `s1`, wait `one`, open the picker, wait `exited(7)`, find the row with `trim_start().starts_with("s2 ")`, its cells (`s2`, a generated name, `generic`, `exited(7)`, `-`), Enter, wait `one`, `^B d`, wait `[detached from s1]`, exit 0. All three `s3` spots become `s2`.
- `picker_folds_teams_and_filters` reaches 65 lines with the helper alone (the `base` call and its `assert_eq!` are 7 lines, `let created = new_detached_shell(dir.path(), Some("base"), "sleep 30")?;` is 1). Hand counts of the new tests: about 32, 23 and 35 lines.

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows at `:4` (102) and `:271` (71); limit flags 70 | `findings.tsv` | probed |
| `run_cli(["new", "--detach", ...])` appears 6 times in `picker.rs` and 40 more in the other attach files | `rg -U 'run_cli\(\s*dir.path\(\),\s*&\[\s*"new"' tests/attach_cli -c` | probed |
| `run_cli` returns `(screen_text, code)` and runs the binary under a PTY with `home` as `A2AMX_HOME` | `main.rs:34-39` | read |
| The three behaviors share no state beyond sessions `s1` and `s2` | `picker.rs:4-110` | read |
| In the old test the `>s1` row and the Down-Enter switch are taken with exactly two live sessions (`s1`, `s2`); the exited session `s3` is started afterwards; the picker opens on the current row, so Down-Enter lands on `s2` | `picker.rs:35-75` | read |
| `run_cli(...["new"...])` outside `picker.rs`: 25 (scroll 9, chunked_input 6, attach_session 6, status_and_team_line 3, list_and_messages 1) | `rg -U -c` | probed |
| The old test name appears only in historical specs and `docs/backlog.md` row I6, no code | consultant `rg` | probed |

## 3. Out of scope

- The other 25 `run_cli(["new", ...])` calls; the `NewSession` literal in `picker_clips_long_cwd_to_narrow_terminal` (a `common::new_session` spread, a later spec).
- The `team.toml` writers in the two team tests.

## 4. Acceptance

- `cargo test --test attach_cli -- --list` before and after: 65 tests before, 67 after (one test becomes three); the old name gone and the three new names present.
- `cargo test --test attach_cli` passes (run twice); `rg -n "fn new_detached_shell" tests/attach_cli` lists one definition.
- Whole-tree scan, `scripts/codescene-count.sh compare target/scratch/cand-3j137 target/scratch/cand-3j138`: the two `picker.rs` Large Method rows gone; no row added anywhere (judged by file, line and category).
- `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression.
- Tester mutation pass: `new_detached_shell` drops `--detach` (killed by a timeout), passes the script without `-c`, drops the `--name` pair (killed only by the scroll test and the team-sections test; tests 1 to 3 accept a generated name), and ignores the exit code (expected to survive: no test makes `new --detach` exit non-zero, `unobservable`); the first new test's `>s1` cell checks; the second test's `attached elsewhere` wait, the blocker's `two` wait, the blocker's detach, and the switch request's `force` (`false` to `true`, which must be killed by the second test); the third test's expected code 7 and `exited(7)` cells.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | Line anchors wrong (`:7`, `:19`, `:78`, old-section ranges) | Corrected in the spec |
| Draft review | consultant | "40 more `run_cli(["new"...])` calls" false by the spec's own command (25) | Corrected to 25 |
| Draft review | consultant | Test 2 did not state the blocker-then-attached wait order | Order written into the spec |
| Draft review | consultant | The second picker open in the same client fell between the three tests | Added to test 1 |
| Draft review | consultant | Test 1's detach steps unnamed; "11 lines to 3" wrong (7 to 1); helper should use `ensure!` with the screen text | Fixed; ensure! adopted |
| Draft review | consultant | Test 2's name vague | Renamed |
| Draft review | consultant | The switch `force: true` mutant was killed only by the old test | Spec names test 2 as its killer; tester ran it, killed |
| Tester pass | tester (gpt-5.6-luna) | Spec predicted the `--name` mutant is killed by two tests; the folds test also kills it | Noted, no change |
| Tester pass | tester | First baseline run invalid (filter was not a regex; inherited `CARGO_TARGET_DIR`); disclosed and redone | Recovered |

Times: not measured for this spec.

Mutants (tester, 15 run, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged): killed: helper without `--detach`, without `-c`, without `--name`; current-row `generic` and activity cells; blocker detach removed; switch `force: true` (killed by test 2); exit code 7 text and `exited(7)` cell; row finder `s3`; base created with a generated name. Survivors, all `unobservable`: helper ignoring the `new` exit code (no test makes `new` fail), dropping the second picker open (a removed step cannot fail), dropping the alternate-screen assertion (assertion deletion), and dropping the blocker's `two` wait (a timing race that passed 5 of 5 runs; no deterministic test can see it). No ledger rows.

CodeScene: 331 to 329, both `picker.rs` Large Method rows cleared, no row added. Tags: `engineering`: one helper for a ten-line argument list used eight times, and a test that pinned three behaviors split along them. Design read: one responsibility per test, the helper is a domain-named operation with a multi-caller use.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.
