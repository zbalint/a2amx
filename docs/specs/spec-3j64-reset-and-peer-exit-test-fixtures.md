# Spec 3j64: reset and peer-exit CLI tests share the started-daemon fixture

## 0. Status

LOCKED. Context id `a2amx-daemon-cli-fixture-3j64-2026-12-13`. Base: `develop` at `edb9c6e` or later. Branch: `develop` (no new branch).
Scope (edit): `tests/daemon_cli/main.rs`, `tests/daemon_cli/reset.rs`, `tests/daemon_cli/peer_exit_watch.rs`.
Does not touch `src/`, the other `tests/daemon_cli/*.rs` files, `tests/common`, `AGENTS.md`, `Cargo.toml`, `docs/verification-debt.md`
(unless the tester classes a survivor no seam or gap; then one row). Test-only: no test is added, removed, renamed or loosened, no sleep,
deadline or expected string changes, no assertion changes meaning, and every `new` argv stays byte-identical. Not a public-interface change.
Sixth spec under the owner's rule "group findings by file or type, several per spec": two files, 12 CodeScene findings (reset.rs 8,
peer_exit_watch.rs 4), one fixture serving both.

## 1. Why

Spec 3j63 moved `StartedDaemon` into `tests/daemon_cli/main.rs` (field `dir`, field `home`, `start()`, `detach(flags, command)` over
`sh -c`, a `Drop` that runs `daemon stop --yes`). `reset.rs` (15 tests) and `peer_exit_watch.rs` (7 tests) still open each test with
the older preamble: `tempdir`, `home = dir/state`, `Cleanup(&home)`, `assert!(run(home, [daemon, start]).status.success())`, then
`run(home, [new, --detach, ...])` plus `assert!(created.status.success(), "stderr: {}", ...)`. The preamble and the 11-to-20-line
`new` argv vectors are what CodeScene reports as Code Duplication in both files.

Rejected: (a) a `new_generic` helper with a fixed `--harness generic` prefix, because it reorders `--name` at call sites and the
earlier consultant review showed that `sh` infers the generic harness, so dropping the flag is an equivalent mutant (3j63); flags
stay verbatim. (b) A second fixture type for the "team file" tests: they only need `StartedDaemon::start()` and `home`.
(c) Touching `daemon_lifecycle.rs` (4 findings, all Large Assertion Blocks over exact message strings) and `notice_pins.rs`
(one 72-line method): those are not preamble problems, a fixture would not clear them, and they stay as they are.

## 2. Target shape

`main.rs`:

- `StartedDaemon::detach_argv(&self, rest: &[&str]) -> String` runs `new --detach <rest...>` (Amendment 1: one slice, the full argv after `--detach`, the caller writes the `--`), asserts
  success with the existing `"stderr: {}"` message and returns the trimmed stdout. It is the body of today's `detach`.
- `StartedDaemon::start_with_info_log() -> Self` builds `Self` like `start()` but starts the daemon through the existing
  `start_daemon_with_info_log(&home)` (`RUST_LOG=info`, `NO_COLOR=1`), so `reset_times_out_when_second_step_stays_not_ready` gets the
  same teardown as its neighbours. `start_daemon_with_info_log` stays (`notice_pins.rs` and `reset_audit.rs` still call it). `start`
  and `start_with_info_log` share one private constructor of the temp root; no other new helper.
- `detach(&self, flags, command)` builds `flags` plus `["--", "sh", "-c", command]` and calls `self.detach_argv(&rest)`. Its signature and the argv it sends do
  not change, so `kill_and_down.rs`, `heartbeat_and_activity.rs` and `screen.rs` are untouched.

`peer_exit_watch.rs` and `reset.rs`:

- Every test that starts a daemon uses `let daemon = StartedDaemon::start();` and `daemon.home` in place of the local
  `dir`/`home`/`Cleanup`/start lines. A test that needs a scratch directory for a fixture script writes it to `daemon.dir.path()`.
- Every `run(home, ["new", "--detach", ...])` followed by the success assertion becomes one `daemon.detach_argv(&[flags..., "--", program...])` (or
  `detach` where the program is `sh -c`), with the flags and the program arguments in the same order as before. The returned id is
  ignored where the test does not use it.
- `reset_reports_not_ready_exited_and_unknown_sessions` has two `new` calls that assert success (its expected failures are the
  `reset` calls); both become `detach_argv`. `two_watchers_each_receive_one_peer_exit_message` builds its argv from owned strings in a
  loop and becomes `daemon.detach(&["--name", name, "--harness", "generic", "--watch", "peer"], "sleep 30")`.
- The only `new` calls that expect failure are in `new_rejects_invalid_reset_configuration` (owned argv through `run_owned`); they
  stay, and the test only takes the `StartedDaemon` start.
- The team-file tests write `config/team.toml` after the daemon start instead of before it: `Layout::ensure` creates `config/`
  owner-only at start, and the file is written into the existing directory (`src/layout.rs:138-150`). `team_reset_characterizes_confirm_no_and_attached_preview`
  passes `daemon.dir.path()` where it passed the temp dir.
- `reset_times_out_when_second_step_stays_not_ready` uses `StartedDaemon::start_with_info_log()` and `detach_argv`.
- `peer_exit_watch.rs` has four `list` polls (`peer did not become running` twice, `watcher did not exit` on `exited(0)`, `peer did not
  exit` on `exited(4)`) and four assert-never loops (`peer exited: peer` absent over 20 reads, sessions `watcher`, `watcher`, `silent`,
  `watcher`). Two helpers local to that file replace them, both without new parameters beyond what differs:
  `wait_for_list_line(home, session, state, failure)` (10 s deadline, 20 ms sleep, panics with `failure`) and
  `assert_no_peer_exit_message(home, session)` (20 reads at 50 ms). `poll_until` is not used here: it sleeps 100 ms and returns the
  output without asserting, so reuse would change a sleep.
- `fake_reset_composer` and `fake_timeout_composer` stay as functions (each has its own script); they take `daemon.dir.path()`. They are
  the two Code Duplication findings at `reset.rs:15` and `:34`; merging two scripts would add a parameter to clear a finding, so
  those two are expected to remain and are named in the review record as accepted.

## 3. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| `StartedDaemon` has `dir`, `home`, `start`, `detach`, `Drop` | `tests/daemon_cli/main.rs:111-139` | read |
| `reset.rs` has 15 tests, 15 `Cleanup(&home)`, 14 `daemon start`, 20 `"--detach"` | `grep -c` over the file | read |
| `peer_exit_watch.rs` has 7 tests, 7 `Cleanup`, 7 `daemon start`, 13 `"--detach"` | `grep -c` over the file | read |
| `reset_times_out_when_second_step_stays_not_ready` starts through `start_daemon_with_info_log` (sets `RUST_LOG=info`, `NO_COLOR=1`; `assert_reset_attempt_logged` reads that log), so `start()` cannot serve it | `reset.rs:196,230`, `main.rs:71-76` | read |
| Four polls and four assert-never loops, `poll_until` sleeps 100 ms and does not assert | `peer_exit_watch.rs:156-174,201-232,314-330,371-389`, `main.rs:55-69` | read |
| `peer_exit_watch.rs` programs: `sh -c "sleep 30"`, `sh -c "exit N"`, `sleep 30` (no `sh`) | `peer_exit_watch.rs:7-345` | read |
| CodeScene base: reset.rs 8 (Low Cohesion, 4 Code Duplication, 3 Large Method), peer_exit_watch.rs 4 (Overall Function Size, 3 Code Duplication) | `target/scratch/base-next` scan of `edb9c6e`, total 732 | probed |
| `sh` infers the generic harness, so `--harness generic` is redundant but kept verbatim | `src/harness.rs:55-65` | read (3j63) |

## 4. Out of scope

`daemon_lifecycle.rs`, `notice_pins.rs`, `activity_start_reset.rs`, `reset_audit.rs`, `start_stop_pins.rs` and their `Cleanup`
uses (a later spec may move them); any change to `src/`; any change to a sleep, deadline or expected string; splitting the three
Large Method tests in `reset.rs` by moving their bodies (they stay and are named in the review record if they remain); touching
`Cleanup` (other files still use it).

## 5. Acceptance

- `cargo test --test daemon_cli -- --list` prints the same test names before and after (diff empty). Judge: the architect.
- `cargo test --test daemon_cli`, then `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`,
  `git diff --check` all clean. Known flakes: `composed_statusline_reports_before_slow_user_command_even_when_daemon_hangs` and
  `attach_session::client_file_prefix_reaches_attached_session` (rerun once, record as pre-existing).
- After the lock commit, `git status --short` lists only the three scope files (and `docs/verification-debt.md` if a row is added).
- CodeScene: the architect stages the diff, runs `scripts/codescene-count.sh scan --out <dir> --index`, unstages, and compares with the
  `base-next` scan (732). None added; the per-file result is reported. Expected, not a gate: the Code Duplication findings in `peer_exit_watch.rs` and two of the four in `reset.rs`
  fall (the composer pair at `reset.rs:15` and `:34` stays); Low Cohesion stays; of the three Large Method tests in `reset.rs`, the 70-line one
  should clear, the 74-line one (about 71 after) and the 77-line one stay unless the preamble removal brings them under 70.
- Tester mutation pass in a scratch snapshot, bounded as in AGENTS.md, every mutant run against ALL targets that can reach the line (`cargo test --lib`
  and every integration target; a survivor is classified only after the full targets ran). Production mutants over what these tests pin: the reset
  step sequence and its errors (draft_present, not_ready, busy, timeout), team reset file order and `--except`, the peer-exit message and its
  suppression (daemon-ended peer, exited watcher, non-watching session, `team down`). Helper mutants: `detach_argv` dropping its slice, `detach` dropping its flags, `detach` omitting `-c`, `detach_argv`
  not trimming the id, `detach_argv` without its success assertion, `StartedDaemon` `Drop` not stopping the daemon. Production mutants have identical kill sets before and after; helper mutants are killed.
- The review record tags each change `engineering` or `cs-driven`.

## Amendment 1 (architect, after the implementation scan)

The architect's CodeScene scan of the first implementation (two-slice `detach_argv(flags, program)`) gave 732 to 729 but added one finding, `tests/daemon_cli/main.rs` String Heavy Function Arguments (0 to 1): the file-level share of string-slice arguments crossed its threshold. The owner allowed a design change that keeps behavior. Section 2 and Acceptance now state the one-slice shape `detach_argv(rest: &[&str])` (the full argv after `new --detach`, the caller writes `--`); `detach` keeps its signature and builds the slice. Every `new` argv stays byte-identical, and the three files that call `detach` are untouched. Re-scan of that shape: 732 to 728, none added. Mutation: the earlier tester pass covered the two-slice shape; the helper and the argv byte-identity are re-passed on the one-slice shape. No other rule changes.

## Amendment 2 (architect, owner direction relayed by Majel on 2026-12-14: fix feasible coverage gaps; no commit while P3 is open)

The tester's pass found that `exited_watcher_does_not_receive_a_peer_exit_message` starts its peer with `sleep 30`, which never exits, so
`observe_exit` never runs for it and the filter `watcher.exit_code().is_none()` (`src/daemon/notices.rs:275`) is never evaluated: mutant P3
(drop that filter) survives the whole suite, in the committed tree as well. The consultant's pre-lock review of this change (read in source:
an exited session stays in the registry, `messages --session` resolves it by name, `store::list` has no liveness filter) found the fix sound.

Change (scope stays the same three files plus `docs/verification-debt.md`; test-only): in that one test, the peer program becomes
`exit 4` (`daemon.detach(&["--name", "peer", "--harness", "generic"], "exit 4")`, replacing its `detach_argv` call), and after the peer is
created the test waits `wait_for_list_line(&daemon.home, "peer", "exited(4)", "peer did not exit")` and then calls
`assert_no_peer_exit_message(&daemon.home, "watcher")` as before. The watcher (`--watch peer`, `exit 0`, wait for `exited(0)`) is unchanged.
Order: the watcher exits first and is seen as `exited(0)`; the peer then exits with code 4 and `observe_exit` runs with the watcher already
exited, so with the filter the stored notice list is empty and without it one `peer exited: peer (code 4)` row is stored for the watcher.
The P3 ledger row is not written (the mutant must be killed). Claims: an exited session stays in the registry and only `kill_session`
removes one (`src/daemon/launch.rs:502`); `lookup::resolve_session` resolves the name from the same registry, but a name that failed to
resolve passes through raw and lists nothing with success (`src/lookup.rs:18-22`), so the pin must be shown by the mutant, not assumed
(read by the consultant). Acceptance additions: the tester kills P3 at least with this test and the failure text contains
`peer exited: peer (code 4)`; the control mutant (the filter inverted to `exit_code().is_some()`) is killed by this test and by the watcher
-receives tests; keeping `sleep 30` in the new test fails after 10 s with `peer did not exit`; every mutant runs against all targets that
reach the line and is isolated. No other rule changes.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium) for planning, working and advisor; tester gpt-5.6-luna for planning and working, advisor model not exposed by its harness.

BLOCKED/amend cycles: 1 BLOCKED cycle (Amendment 1, `detach_argv` takes one slice) and one owner-driven amendment (Amendment 2, the exited-watcher test makes its peer exit). The tester reported BLOCKED on it because the architect assigned the one-slice shape before amending the spec; the amendment (918a89b) resolved it.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The draft said `reset_reports_not_ready_exited_and_unknown_sessions` has expected-failure `new` calls; both `new` calls assert success, the failures are the `reset` calls | Spec section 2 rewritten; only `new_rejects_invalid_reset_configuration` keeps `run_owned` |
| Draft review | consultant | The draft counted two polls and two assert-never loops and named `poll_until`; the file has four of each and `poll_until` sleeps 100 ms and does not assert | Two local helpers, `poll_until` dropped from the spec |
| Draft review | consultant | `reset_times_out_when_second_step_stays_not_ready` starts through `start_daemon_with_info_log`, so `start()` cannot serve it; the draft left the choice to the developer | `StartedDaemon::start_with_info_log()` named in the spec |
| Draft review | consultant | Team-file tests now write config after the daemon start; the acceptance status line fails while the spec is untracked; "identical kill sets" cannot hold for helper mutants; two composer-script duplications cannot fall | All stated in the spec |
| Assignment | architect | The first ASSIGN to the developer (m_13018) was sent seconds after `reset_session` and the reset cleared it; the owner saw the developer idle with an empty context | Reset again, waited for idle, resent (m_13021) and confirmed the ACK; the rule (backlog I30) is now followed |
| Architect review | architect | The first implementation scan: total 732 to 729 but `main.rs` String Heavy Function Arguments 0 to 1 (two `&[&str]` parameters on `detach_argv`) | Fix request: one slice; Amendment 1; rescan 732 to 728, none added |
| Tester pass 1 | tester | Production mutant P3 (`watcher.exit_code().is_none()` in `observe_exit`) survives in the committed tree too: `exited_watcher_does_not_receive_a_peer_exit_message` starts its peer with `sleep 30`, which never exits | The owner (via Majel) refused to accept it as open debt and directed a test-only fix; Amendment 2 (eeb873d) makes the peer `exit 4` and waits for `exited(4)`; no ledger row |
| Amendment 2 review | consultant | The draft's line anchors were stale (test at `peer_exit_watch.rs:119-144`, `post_system` to `notices.rs:171`); the registry fact (exited sessions stay until `kill_session`) and the name-resolution fallback (an unresolved name lists nothing with success) were unstated; the control mutant was unnamed and the positive control weak | Draft fixed before it became Amendment 2; acceptance requires the failure text to show the stored `peer exited: peer (code 4)` row |
| Amendment 2 implementation | architect | The architect left a blank line at the end of the spec (`git diff --check` rc 2, found by the developer) | Removed |
| Tester pass 2 (Amendment 2) | tester | Zero-read helper mutant of `assert_no_peer_exit_message` survives; the tester classed it a gap | Kept as the existing no-seam fixture row, with the tester's class noted |
| Tester pass 1 | tester | Helper survivors: `StartedDaemon` Drop not stopping (leaks a process, no assertion), `wait_for_list_line` deadline, `assert_no_peer_exit_message` zero reads | Ledger rows (no seam) |
| Tester re-pass | tester | Survivor: the `detach_argv` success assertion | Ledger row (no seam, same class as 3j61 and 3j63) |
| Architect assignment | architect | The one-slice shape was assigned before the spec was amended; the tester correctly reported BLOCKED | Amendment 1 committed first, tester resumed |

Final checks (architect, one-slice tree): full `cargo test` rc 0 with 75 result blocks ok, clippy, fmt and `git diff --check` clean, `--list` parity 91, CodeScene 732 to 728 with no added finding (peer_exit_watch.rs Code Duplication 3 to 2 and Overall Function Size 1 to 0; reset.rs Large Method 3 to 1; the two composer-script duplications, Low Cohesion and two Large Methods stay as the spec said). The tester's argv probe found 93 `new` records in both trees, byte-identical multiset.

Change tags: `engineering` for `StartedDaemon::new_root`, `start_with_info_log` and `detach_argv`, the local `wait_for_list_line` and `assert_no_peer_exit_message` (each replaces four copies). The single-slice `detach_argv` is `cs-driven` (it removes a String Heavy Function Arguments finding) but it is not harder to read: the `--` is visible at each call site, so the tag is `cs-driven`, confirmed clearer. Architect miss: assigning the changed shape before amending the spec.

Amendment 2 checks: tester pass (m_13077): P3 killed by `exited_watcher_does_not_receive_a_peer_exit_message` with the stored row `peer exited: peer (code 4)` in the failure text; the inverted-filter control killed three tests; `sleep 30` back in the new test fails after 10.8 s with `peer did not exit`; removing the wait still leaves P3 killed (the wait is synchronization only); the `code != 0` mutant is killed by the two watcher-receives tests; `--list` parity 91 against HEAD; five timed runs 6.0 to 6.2 s. The tester's full `daemon_cli` matrix for P3 timed out at its 85 s bound (about 109 s normally), so the kill rests on the focused run; the other targets reaching the line (`--lib`, `claude_channel`, `teams`) passed under P3, which is consistent with P3 being killed only by the new test. Tag: the Amendment 2 change is `engineering` (it makes a test exercise the behavior it names).
