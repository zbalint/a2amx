# Spec 3j67: reset CLI tests split by command and share a composer and team-up fixture; peer-exit watcher setup shared

## 0. Status

LOCKED. Context id `a2amx-reset-peer-exit-fixture-3j67-2026-12-14`. Location: `/home/zbalint/workspace/a2amx`, branch `develop`, base `fbde287`. Test-only (no `src/` change).

Scope (may be edited, created, deleted): `tests/daemon_cli/reset.rs` (edited: single-session tests only), `tests/daemon_cli/team_reset.rs` (new), `tests/daemon_cli/main.rs` (mod list, `fake_reset_composer`), `tests/daemon_cli/peer_exit_watch.rs` (edited), `docs/verification-debt.md` (only if a ledger row concerns moved code).
Does not touch: `src/`, other `tests/` files, `tests/common/`, CodeScene config, the spec files of earlier specs.

## 1. Why

CodeScene findings at `fbde287` (baseline `target/scratch/base-3j67`, 710 total): `reset.rs` Code Duplication x4 (lines 15, 34, 278, 455), Low Cohesion, Large Method (`team_reset_characterizes_confirm_no_and_attached_preview`, 76 lines); `peer_exit_watch.rs` Code Duplication x2 (lines 86, 195). The causes are real repetition a maintainer would also collapse: two Python composer writers that differ by one branch; seven team tests that each write the same `[[session]]` block and run `team up --detach --file`; and watcher sessions detached with the same seven-line flag array. `reset.rs` mixes two responsibilities (reset of one session; reset of a team), which is the Low Cohesion finding.

Rejected: a parameter object for the team file (one use per test, no domain name); changing the Python fixture to take a mode argument (changes the process the daemon runs; a pure source change keeps the fixtures byte-identical).

## 2. Target shape

`main.rs`: `fake_reset_composer(dir: &Path) -> PathBuf` moves here unchanged from `reset.rs` (the only composer both modules use). `fake_timeout_composer` stays in `reset.rs` (one caller, `reset_times_out_when_second_step_stays_not_ready`); the two writers then sit in different files, which removes the clone at `reset.rs:15/34` with no new writer, constant or string-heavy helper (`activity_start_reset.rs:3` has a third writer of the same shape and stays out of scope).
`team_reset.rs` (new, the eight `team_reset_*` tests moved unchanged in name and assertions, in file order): `fn composer_session(name: &str, fixture: &Path) -> String` (the `[[session]]` block with `command = ["python3", "-u", fixture]`) and `fn team_up(daemon: &StartedDaemon, toml: &str) -> String`. Order inside `team_up`: write `config/team.toml` (the parent exists once the daemon started), run `team up --detach --file <that path>`, assert success with the failure text `"stderr: {}"` used today, return the path. A failed assert panics; the file and any partly started sessions stay until `StartedDaemon` drops, as today. `team_up` callers: `team_reset_file_resets_sessions_in_file_order`, `team_reset_continues_after_a_not_ready_session_and_fails`, `team_reset_except_leaves_the_named_session_untouched`, `team_reset_requires_yes_for_nonterminal_invocation`, `team_reset_characterizes_confirm_no_and_attached_preview`, `team_reset_exited_only_skips_confirmation_without_yes`. The callers use `file.as_str()` where they pass `file_arg`. `team_reset_reports_missing_and_exited_before_resetting_ready` (it starts `config/start.toml` and resets with a different `config/team.toml`, whose commands omit `python3`) and `team_reset_accepts_explicit_names_and_rejects_file_name_mix` stay fully inline.
`reset.rs`: keeps `session_diagnostics`, `fake_timeout_composer` and the single-session tests (`reset_uses_default_clear_sequence`, `reset_rejects_a_draft_without_typing`, `reset_reports_not_ready_exited_and_unknown_sessions`, `reset_times_out_when_second_step_stays_not_ready`, `reset_runs_configured_steps_in_order`, `new_rejects_invalid_reset_configuration`, `reset_rejects_a_concurrent_request_as_busy`).
`peer_exit_watch.rs`: the Code Duplication at lines 86 and 195 is the peer setup (`detach_argv` of `peer` with `-- sleep 30`, then `wait_for_list_line(home, "peer", "running", "peer did not become running")`), identical at `:99-113` and `:208-222`; `fn start_running_peer(daemon: &StartedDaemon)` does that (two callers, no string arguments). The watcher detaches differ (`detach` runs `sh -c`, `detach_argv` does not) and stay inline.

## 3. Rules

1. Every test keeps its name, assertions and literals. The `--list` of `cargo test --test daemon_cli` is identical to base modulo the `reset::` to `team_reset::` prefix of eight tests. Exception: `team_reset_characterizes_confirm_no_and_attached_preview` gains the `team_up` failure text on its `team up` success assertion, which had none.
2. No new test, no changed timing, no changed Python, no `src/` change.

## 4. Out of scope

`daemon_lifecycle.rs`, `notice_pins.rs` (`setup_heartbeat_peers`), `screen.rs` and `main.rs` Complex Conditional (the shared 10 s poll loops), `status_reporting.rs`; the 72-line `daemon_new_session_activity_validation_rejects_invalid_requests`.

## 5. Acceptance

Developer, re-run by the architect: `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `git diff --check`; `cargo test --test daemon_cli` (91 tests, list parity as rule 1); full `cargo test`; stage, `scripts/codescene-count.sh scan --out <dir> --index`, `git restore --staged .`, `compare target/scratch/base-3j67 <dir>`. Expected: no finding added; `reset.rs` Code Duplication (lines 15, 34, 278, 455) gone; `peer_exit_watch.rs` Code Duplication gone; `team_reset_characterizes_confirm_no_and_attached_preview` under 70 lines (about 62 by estimate, not measured). Low Cohesion: `reset.rs` may keep it or move to `team_reset.rs` (a split changes the component count; the helper move to `main.rs` may not link); the report states each file's finding or its absence, and the architect accepts a file-level Low Cohesion that the split leaves only if the two files each hold one responsibility (single-session reset, team reset). Tester mutation pass: team reset refusal text, `--except`, skipped-attached line, `not reset`, `composer_session` command, `start_running_peer`; pre-declared survivors: `team_up` success assertion removed (no seam, ledger row for `detach_argv`'s assertion), `start_running_peer` running wait removed (no seam, same class as the `peer_exit_watch.rs` helper row).

## 6. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| The two composers differ by one `elif` and the file name | `reset.rs:15-53` | read |
| Six tests share `team up --detach --file` on `config/team.toml` | `reset.rs:278,370,408,455,651,738` | read |
| `team_reset_reports_missing_and_exited_before_resetting_ready` uses `start.toml` for `up` and a different `team.toml` | `reset.rs:320-350` | read (consultant) |
| `fake_reset_composer` serves single and team tests | `reset.rs:58,85,223,618` and team tests | read |
| The peer setup at `peer_exit_watch.rs:99-113` and `:208-222` is token-identical | `peer_exit_watch.rs` | read (consultant) |
| `StartedDaemon::detach`/`detach_argv` | `main.rs:151,157` | read |

## Amendment 1 (architect, 2026-12-14): the peer-exit duplication that remains is accepted

The developer implemented section 2 exactly and the scan (staged, against `base-3j67`) shows 710 to 704 with nothing added; `reset.rs` Code Duplication 4 to 0, Large Method and Low Cohesion cleared, `team_reset.rs` clean (the preview test is 68 lines), and `peer_exit_watch.rs` still reports Code Duplication at `daemon_ended_peer_does_not_trigger_an_exit_message` and `team_down_peer_does_not_trigger_an_exit_message`. After `start_running_peer`, the two 12-line tests share only their shape: start a `watcher`, start the running peer, end the peer with one command (`kill` or `team down`), assert it succeeded, assert silence. The two watchers differ in how they run (`detach` runs `sh -c`, `detach_argv` does not), and unifying them changes the child process (rule 2). A shared body parameterized by the ending command would hide in each test which command is being pinned; a senior would leave two short tests as they are.

Decision: section 5's "`peer_exit_watch.rs` Code Duplication gone" is replaced by "`peer_exit_watch.rs` Code Duplication: the two findings may remain; accepted, recorded in the review record as a similarity of two short tests that the finding cannot tell from a defect, not contorted". `start_running_peer` stays (it removes the 15 lines the two tests repeated). Tagged `engineering`. Nothing else changes; the developer continues with the full `cargo test` and the report.

## Amendment 2 (architect, 2026-12-14): the `not reset` output is pinned exactly, in its own test

The tester's mutation pass (REPORT m_13193) found a survivor in committed code: changing `not reset` to `not reset MUTATED` at `src/commands/team.rs:825` passes every test, because `team_reset_characterizes_confirm_no_and_attached_preview` only waits for the substring `not reset` on the PTY (`pty.wait_for_text("not reset", wait)`), as it did before this spec. The line is the answer a person sees after declining a destructive reset, so the owner's standing direction applies: the gap is closed in this candidate, not recorded as debt. Read: `team_reset.rs` lines 304-326 (the terminal-`n` section of the preview test).

Change, in `tests/daemon_cli/team_reset.rs` only:
1. Move the terminal-`n` section out of `team_reset_characterizes_confirm_no_and_attached_preview` (the preview test keeps the attached session, the skipped line and the non-terminal preview; its final PTY block and the `attached_pty` shutdown stay with the attached session, so the preview test ends with the `attached_pty.send(&[2, b'd'])` cleanup after the non-terminal assertions, with no `--include-attached` PTY).
2. New test `team_reset_answering_no_prints_not_reset_and_exits_zero`: `StartedDaemon::start()`, `fake_reset_composer`, `team_up` with `team = "cfg"` and one `composer_session("alpha", ...)`, then a `PtyHarness::spawn` of `team reset --file <file>` (nothing is attached, so no `--include-attached`), `wait_for_text` of the prompt `Reset 1 session(s)? This clears their conversations. [y/N]`, `send(b"n\r")`, `wait_for_text("not reset", wait)`, then assert that a line of `pty.screen_text()` trimmed equals exactly `not reset` (message: the screen text), then `assert_eq!(pty.wait_exit(wait).unwrap(), 0)`.
3. The test count becomes 92 (list parity: base plus the one new name, modulo the `reset::` to `team_reset::` prefix). Mutant: `not reset` changed to `not reset MUTATED` must be killed by the new test; the other mutants keep their kill sets (the `include_attached` mutant stays killed by the non-terminal assertion in the preview test, the refusal text mutant by the non-terminal tests).
4. The preview test shrinks and the new test is its own named behavior; no helper is added.

Acceptance as in section 5, with the count 92 and the new mutant killed by the tester. Tagged `engineering` (a named test for a behavior the old test only half pinned). Nothing else changes.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium); tester gpt-5.6-luna.

BLOCKED/amend cycles: 1 BLOCKED (Amendment 1) and 1 owner-driven amendment (Amendment 2, a survivor found by the tester).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The peer-exit duplication at `peer_exit_watch.rs:86/195` is the peer setup, not the watcher: the draft's `detach_watching` could not cover the second watcher (`detach` runs `sh -c`, `detach_argv` does not) and would not have cleared the finding | Draft changed to `start_running_peer`, two callers, no string arguments |
| Draft review | consultant | Moving a shared helper to `main.rs` may worsen Low Cohesion (`super::` calls may not link functions in a file); the Low Cohesion acceptance was unverifiable before implementation | Acceptance states the dependence on the scan; the scan cleared it (`reset.rs` 1 to 0, `team_reset.rs` none) |
| Draft review | consultant | `write_composer(&Path, &str, &str)` repeats the string-heavy argument shape of 3j64/3j66 and a single-caller writer was unnecessary | Dropped; only `fake_reset_composer` moves, `fake_timeout_composer` stays with its one caller |
| Draft review | consultant | The claims row listed `team_reset_reports_missing_and_exited_before_resetting_ready` as a `team_up` caller; it starts `start.toml` and resets with a different `team.toml` | Row corrected; the test and the explicit-names test stay inline |
| Draft review | consultant | Spec omitted `team_up`'s order of side effects and the failure text gain of the preview test, and the estimated line count of the preview test | Order and exception added; the scan measured 68 lines, then 54 after Amendment 2 |
| Implementation | developer | BLOCKED: after `start_running_peer`, `peer_exit_watch.rs` still reports Code Duplication at the two 12-line tests that share only their shape (start watcher, start peer, end peer, assert, assert silence); the spec had claimed the finding would clear | Amendment 1: the two findings are accepted and recorded, not contorted (the two watchers run differently; a shared body parameterized by the ending command would hide which command is pinned) |
| Tester pass 1 | tester | Survivor in committed code: `not reset` -> `not reset MUTATED` (`src/commands/team.rs:825`) passes, because the PTY test only waits for the substring `not reset` (also in the base) | Owner direction: close in the same candidate. Amendment 2: its own test with an exact-line assertion; killed 3 of 3 by the developer and 3 of 3 by the tester; a weakened assertion in scratch survives, so the assertion is what kills |
| Architect design read | architect | After the split the preview test no longer holds the confirm-no block, so `team_reset_characterizes_confirm_no_and_attached_preview` named behavior it no longer pins (the spec's rule 1 kept the name) | Renamed to `team_reset_characterizes_attached_skip_and_preview` before the commit; tagged `engineering`; the tester ran on the old name (no behavior change) |
| Tester pass | tester | Runner setup first blocked on a `ulimit -u` of count plus 300 that the confined shell cannot set (inherited 315, user count 25) | Architect adjudicated the inherited limit with the `pgrep` guard and a start+250 user stop (m_13170); no evidence credited from the failed setup |

Surviving mutants (tester, helper code): `team_up` success assertion removed and `start_running_peer` running wait removed: no seam (ledger row); `composer_session` `python3` to `python`: unobservable (both names run the same Python 3 on the test host), not in the ledger.

Final checks (architect, final tree): fmt, clippy, `git diff --check` clean; full `cargo test` rc 0 (75 `test result: ok` blocks); `--list` parity 92 (91 plus the new test) modulo the `team_reset::` prefix of eight tests; CodeScene 710 to 704 with none added (developer scan; architect scan recorded in the acceptance commit).

Change tags: `engineering` for the split by command (two responsibilities: single-session reset and team reset), `team_up` and `composer_session` (six tests repeated the same text), `start_running_peer`, the exact-line test and the rename. No `cs-driven` change.
