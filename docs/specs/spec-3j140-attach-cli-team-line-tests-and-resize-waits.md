# Spec 3j140: the team-line test is six tests over one team-up helper, and the resize test waits for frames through `wait_for_frame`

## 0. Status

LOCKED. Context `a2amx-attach-cli-team-line-3j140-2026-12-20`. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, base `e1de616` (spec 3j139). Scan baseline: `target/scratch/cand-3j139` (327 findings). `AGENTS.md` carries an uncommitted edit of the owner's, not part of this work: do not touch or stage it.

Scope (may edit): `tests/attach_cli/main.rs` (one helper beside `new_detached_shell`), `tests/attach_cli/status_and_team_line.rs`, `tests/attach_cli/picker.rs` (two adoptions of the helper), `tests/attach_cli/mouse_and_resize.rs`.

Does not touch: `src/`, `docs/` (the architect adds the review record), the other attach test files, `tests/common/`.

Public test seams, unchanged: the `a2amx` binary under a PTY (`attach`, `team up`, `new`), the screen text. Behavior-preserving test-support refactor. A bug found on the way goes to `docs/backlog.md`.

## 1. Why

`target/scratch/cand-3j139/findings.tsv`: Large Method `status_and_team_line.rs:117` `team_line_renders_clicks_switches_and_toggles_for_real_attach` (190 lines) and `mouse_and_resize.rs:85` `resize_in_live_scroll_and_picker_modes_sends_the_pty_rows` (71 lines).

**Team up.** Four places write a team file and run `a2amx team up --detach --file <path>` then assert it succeeded with the stderr in the message (`status_and_team_line.rs:119-135`, `:324-341`, `picker.rs:215-230`, and the loop body at `picker.rs:267-285`). New helper in `tests/attach_cli/main.rs`, after `new_detached_shell`:

```rust
/// Writes `toml` to `file_name` under `home` and brings the team up detached; the command must succeed.
fn team_up(home: &Path, file_name: &str, toml: &str) -> anyhow::Result<()>
```

It writes the file, runs `run_binary(home, ["team", "up", "--detach", "--file", path], [])` and `anyhow::ensure!(output.status.success(), "team up {file_name} output: {stderr}")`. The four places call it (`picker.rs` passes `"config/team.toml"` and `"{team}.toml"`; the demo and silent tests pass `"demo.toml"` and `"silent.toml"`). `picker.rs`'s `picker_groups_sessions_into_team_sections` and `picker_folds_teams_and_filters` shrink as a side effect; no behavior changes.

**The 190-line test** pins six independent behaviors that share one daemon, the `demo` team (alpha prints `ALPHA` and enables mouse reporting then echoes input with `cat -v`; beta prints `BETA`; dead exits) and the session ids `s1`..`s3` (and `s4` for the plain session). It becomes six tests, each with its own daemon, each starting with `common::start_daemon()` and `team_up(dir.path(), "demo.toml", DEMO_TEAM)?` where `DEMO_TEAM` is a module `const &str` holding the exact current TOML text (copy it from `:122`). Old ranges refer to the current file.

1. `team_line_is_drawn_only_when_the_terminal_has_the_rows_for_it` (old `:136-176`): the 4-row terminal has no team line; 5 rows draw the line without the rule; 6 rows draw line and rule.
2. `team_line_click_and_x10_click_switch_the_session` (old `:178-215`): attach `demo-alpha`, wait `ALPHA` and `team demo`, the rule on row 2 and `ALPHA` on row 3 (0-based 1 and 2), the names, `^B 3` shows `demo-alpha@host-a`, the SGR click switches to beta, `^B 1` returns, the X10 click switches to beta, `^B 1` returns, a click at column 18, which is alpha's own cell, keeps alpha; detach `^B d` and `[detached from s1]`.
3. `team_line_drags_and_rule_clicks_stay_with_the_client` (old `:217-246`): attach alpha, wait `ALPHA` and `team demo`; first `^B 2`, wait `BETA`, `^B 1`, wait `ALPHA` and `demo-alpha@host-a` (so that the forwarding below runs on alpha after a switch away and back, as the old test did: it pins that a re-attached session's mouse mode is still in effect); the team-to-rule drag, the rule-to-team drag and the rule click each leave no `^[[<` echo and no picker; a report below the rule is forwarded to the session (`^[[<0;10;1m` then `^[[<0;11;1m` after the wheel); detach.
4. `team_line_mouse_in_the_picker_and_in_scroll_mode_keeps_the_session` (old `:247-264`): attach alpha, `^B 2` switches to beta (wait `BETA` and `demo-beta@host-a`), picker open, wheel and click on the team row do nothing, `q`; scroll mode (`^B [`), click on the team row, `q`; detach with `[detached from s2]`.
5. `status_toggle_hides_and_restores_the_team_line_and_its_rule` (old `:266-290`): attach alpha, `^B s`; the first row is session content (now `ALPHA`, before `BETA`: the first test attached to beta by then) without `team demo`, row 2 is not the rule; `^B s` restores `team demo` and the rule on row 2; detach `[detached from s1]` (before `s2`).
6. `a_plain_session_shows_no_team_line` (old `:296-317`): the plain session started through `new_detached_shell(dir.path(), Some("plain"), "printf PLAIN; sleep 30")`, attach, wait `PLAIN`, no `team demo`; detach `[detached from s4]` (the plain session is `s4` after the team's three).

Tests 2 to 5 each carry the old waits on their way in and a detach on their way out; the old test ended once, tests now end six times. What the old sequence pinned across steps and the split loses: that a status toggle works after a picker and a scroll-mode visit; that test 2 ran after alpha had been attached at 4, 5 and 6 rows (a re-attach at full size draws the right layout). Test 5 pins the toggle on a fresh attach and `status_toggle_clears_team_row_without_session_output` (`:320`) pins it without session output.

**The resize test.** `resize_in_live_scroll_and_picker_modes_sends_the_pty_rows` reaches 44 lines when its three exact-frame waits (`Resize { cols: 60, rows: 8 }`, `{ 61, 8 }`, `{ 62, 8 }`, each nine lines of `eventually`) use `daemon.wait_for_frame(ClientFrame::Resize { cols: .., rows: 8 }).await;` (`FakeDaemon::wait_for_frame` exists since 3j139, `main.rs:213`).

## 2. Claims

| Claim | Where | How |
| --- | --- | --- |
| Rows `status_and_team_line.rs:117` (190) and `mouse_and_resize.rs:85` (71) | `findings.tsv` | probed |
| Four `team up --detach --file` sites in attach_cli | `rg -n '"team", "up"' tests/attach_cli` | probed (3 files) |
| Old ranges `:136-176`, `:178-215`, `:217-246`, `:247-264`, `:266-290`, `:296-317` | `status_and_team_line.rs` | read |
| `wait_for_frame` exists and takes an owned `ClientFrame` | `main.rs:213` | read |
| 69 tests in `attach_cli` today | `--list` | probed after 3j139 |
| Session ids: alpha `s1`, beta `s2`, dead `s3`, plain `s4` | old test's detach lines `:293`, `:316` | read |
| Tests 5 and 6 work without the earlier steps (alpha is `s1`; a plain session is `s4` after the team up) | requires a run | post-implementation check: the developer runs each test alone |

`docs/verification-debt.md:135` names the old test as the killer of the `shell_pty` `-c` mutant; the architect renames it to test 1 in the acceptance commit (outside the developer's scope).

## 3. Out of scope

- The two other tests in `status_and_team_line.rs` (`status_line_toggles_and_shows_the_session_address`, `status_toggle_clears_team_row_without_session_output` keeps its own body except for the `team_up` adoption), the remaining `run_cli(["new"...])` calls.
- `src/`.

## 4. Acceptance

- `cargo test --test attach_cli -- --list`: 69 before, 74 after (one test becomes six); the old name gone, the six new names present.
- `cargo test --test attach_cli` passes (run twice); `rg -n "fn team_up" tests/attach_cli` lists one definition; `rg -n '"team", "up"' tests/attach_cli` matches only inside `team_up`.
- Each new test passes alone: `cargo test --test attach_cli <name>` for the six names.
- Whole-tree scan `scripts/codescene-count.sh compare target/scratch/cand-3j139 target/scratch/cand-3j140`: both Large Method rows gone; no row added anywhere.
- `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` clean; no added suppression.
- Tester mutation pass: `team_up` drops `--detach`, ignores the exit code (unobservable if no test makes it fail); test 1's expected row counts (5 rows vs 6), rule presence; test 2's click column (30 to 18, which must stay on alpha) and the `^B 3` expectation and the X10 click bytes; test 3's expected `^[[<` forwarding string; test 4's expected detach id; test 5's expected rule row and the `ALPHA` first-row check; test 6's `team demo` absence; the resize test's expected `Resize` frame rows (8 to 9). A mutant that deletes an assertion is `unobservable`. Product-side (scratch snapshot, bounded): the team-line click handler selects the wrong session; the status toggle stops clearing row 2.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5; developer Antigravity CLI, Gemini Helium (Medium); tester OMP, openai-codex/gpt-5.6-luna. BLOCKED/amend cycles: 0.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant (Opus 5.5) | A lost pin: the old forwarding checks ran on alpha after a switch away and back, pinning mouse mode on re-attach | Test 3 starts with `^B 2` / `^B 1`; the tester later showed removing that prelude cannot fail the test (`unobservable`, see below) |
| Draft review | consultant | False claim: "the ids after a switch" lost (test 4 keeps `s2`); the real lost pins were different | §1 sentence corrected |
| Draft review | consultant | Test 2's "gap past the names" at column 18 is alpha's own cell; "ALPHA on row 2" was row 3 | Corrected in the spec |
| Draft review | consultant | `docs/verification-debt.md:135` names the old test as a mutant's killer | Renamed to test 1 in the acceptance commit |
| Draft review | consultant | Test names too long for the 100-column limit (105, 109) | Shortened |
| Architect review | architect (Sonnet 5.5) | The spec said the resize test reaches 44 lines; the developer's result is 53 non-blank (the row cleared anyway) | Recorded; the claim counted statements, not lines |
| Tester pass | tester (gpt-5.6-luna) | First baseline used a wrong relative runner path and one mutant omitted an argument; both corrected before any evidence was taken | Disclosed, redone |

Times: not measured for this spec.

Mutants (tester, 20 run, scratch snapshot, soft `ulimit -S -u`, process guard never exceeded, diff checksum unchanged; the tester corrected its own summary from 18 to 17 killed): 17 killed, including both product-side mutants (the team-line click selecting the wrong session, killed by test 2; the status toggle not clearing the rule row, killed by `status_toggle_clears_team_row_without_session_output`). Survivors: `team_up` without `--detach` (`equivalent`: `src/commands/team.rs:731-733` attaches only on a terminal with an attach id, and `run_binary` is not a terminal), `team_up` ignoring the exit status (`unobservable`: no fixture makes team up fail), and test 3 without the `^B 2` / `^B 1` prelude (`unobservable`: a removed step adds a precondition and cannot make the test fail). The last one means the re-attach mouse-mode pin the consultant named is stated in the test but not independently killed: recorded in `docs/verification-debt.md` as a gap with the file and what would close it (a mutant of the client that drops the re-sent mouse mode on re-attach, which needs a product seam). No other removed assertion was found.

CodeScene: 327 to 325; both Large Method rows cleared, no row added. Tags: `engineering`: one `team_up` helper for four copies of the same operation; a 190-line test split into six along its behaviors; three exact frame waits through the existing helper. Design read: one responsibility per test, `DEMO_TEAM` named const, no pass-through helper.

Fresh checks (architect): full `cargo test` exit 0, 75 `test result: ok`, 0 failed; clippy `-D warnings`, `cargo fmt --check` and `git diff --check` clean; no added suppressions.

### Problem found after acceptance (before the push)

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Pre-push Sonar coverage run (instrumented build, slower) | architect (Sonnet 5.5), from the failed run | Test 3 (`team_line_drags_and_rule_clicks_stay_with_the_client`) sent `^B 1` as soon as `BETA` was on screen; under the slow build the switch was not finished and the key was lost, so the wait for `ALPHA` timed out. Test 4 already waited for `demo-beta@host-a` before its next key. The consultant's F1 prelude that I added to test 3 lacked the same wait; the full runs (2), the tester's runs and 8 later runs passed, so only a loaded run showed it | One line: test 3 waits for `demo-beta@host-a` after `BETA`, as test 4 does. Fix commit is the one after `1d4d4bd`; a miss of the architect (spec step list) and of the developer, tester and consultant (none saw it) |
