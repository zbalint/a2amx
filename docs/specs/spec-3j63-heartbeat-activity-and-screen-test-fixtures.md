# Spec 3j63: heartbeat, activity and screen CLI tests share the started-daemon fixture

## 0. Status

LOCKED. Context id `a2amx-daemon-cli-fixture-3j63-2026-12-13`. Base: `develop` at the commit that holds this spec (dedd933 or later).
Branch: `develop` (no new branch). Scope (edit): `tests/daemon_cli/main.rs`, `tests/daemon_cli/kill_and_down.rs` (loses its `StartedDaemon`, which moves to `main.rs`),
`tests/daemon_cli/heartbeat_and_activity.rs`, `tests/daemon_cli/screen.rs`. Does not touch `src/`, the other `tests/daemon_cli/*.rs` files, `tests/common`, `AGENTS.md`,
`Cargo.toml`, `docs/verification-debt.md` (unless the tester classes a survivor no seam or gap; then one row). Test-only: no test is
added, removed, renamed or loosened, no sleep, deadline or expected string changes, and no assertion changes meaning. Not a
public-interface change. Fifth spec under the owner's rule "group findings by file or type, several per spec": two files in one
directory, 22 findings (heartbeat_and_activity.rs 16, screen.rs 6), one fixture serving both.

## 1. Why

Baseline `scripts/codescene-count.sh` on `HEAD` (dedd933) reports 745 findings.

- `tests/daemon_cli/screen.rs` (288 lines, see the list below): every one of its ten tests opens with the same
  five lines (temp dir, `home`, `Cleanup`, `daemon start`), and seven of them then spell out the same nine-line
  `new --detach --harness generic -- sh -c <script>` call followed by the same success assertion. Findings: 5 Code Duplication (lines 61, 87, 115, 141, 265), 1 Complex Conditional (line 7).
- `tests/daemon_cli/heartbeat_and_activity.rs` (851 lines, 16 findings: 7 Code Duplication, 4 Large Method, Complex Method, Bumpy
  Road, Complex Conditional, Low Cohesion, Overall Function Size): nine tests open with the same five lines; eight tests spell out
  the same `new --detach --harness generic [flags] -- sh -c <script>` call 17 times; `activity_notices_report_peer_transitions_once_in_order`
  (164 lines, cc 10) writes the "all four notices seen" test as a four-way `&&` of `any` closures, then four copies of the same
  sum-of-counts assertion; three loops poll `screen` or `messages` until a predicate or a deadline.

`tests/daemon_cli/kill_and_down.rs` already has the fixture this spec needs: `StartedDaemon` (spec 3j61) is a temp dir, a `home`,
`start` that builds `Self` before asserting, `Drop` running `daemon stop --yes`, and `detach(command)` running
`new --detach -- sh -c <command>`. A second struct with the same shape in the same test crate would be a copy, so this spec moves
`StartedDaemon` to `main.rs` and gives `detach` the flags the new callers need.

Rejected: a second fixture `StartedHome` (a copy of `StartedDaemon`), a `new_generic` that fixes `--harness generic` in front of the flags (it would reorder `--name` after `--harness` at 17 call sites; flags are passed verbatim so every argv stays byte-identical), a macro for the `new` call (a function says it better), a parameter object for the flags (they are a plain slice), moving
`screen_until` and `screen_contains_until` into one function (their match rules differ, equality against contains, and the second has
eight callers outside scope), extending `Cleanup` (58 uses across nine files; this spec does not touch the others).

## 2. Target shape

All names are the target; the developer may pick better ones with a reason in the report.

`tests/daemon_cli/main.rs` (next to `Cleanup`, which stays for the files that keep it):

```rust
/// A temp a2amx root with its daemon started. Dropping it stops the daemon first; the temp dir is removed after,
/// because a `Drop` impl runs before its fields drop.
struct StartedDaemon {
    dir: tempfile::TempDir,
    home: PathBuf,
}

impl StartedDaemon {
    fn start() -> Self;
    fn detach(&self, flags: &[&str], command: &str) -> String;
}

fn poll_until(home: &Path, args: &[&str], timeout: Duration, done: impl Fn(&str) -> bool) -> Output;
```

- `StartedDaemon`, `start`, and `Drop` move from `kill_and_down.rs` unchanged except that `_dir` is renamed `dir` (screen tests read
  `fixture.dir.path()`). `start` builds `Self` before asserting, so a failed start still stops whatever came up; `Drop` runs
  `run(&self.home, &["daemon", "stop", "--yes"])` and ignores the result.
- `detach(flags, command)` runs `new --detach <flags...> -- sh -c <command>`, asserts success with `"stderr: {}"` of the output
  and returns the trimmed stdout (the session id), as `kill_and_down.rs` does today. The flags are passed verbatim, in the order the
  call site has today, and include `--harness generic` where the call site has it, so every argv stays byte-identical. The four
  `kill_and_down.rs` callers pass `&[]` and nothing else in that file changes. (`sh` infers the generic harness, so a call site that
  has no `--harness` flag behaves as before.)
- `poll_until(home, args, timeout, done)` runs `args` every 100 ms, tests `done` on the stdout, then the deadline, then sleeps, and
  returns the first output that satisfies `done` or the last output at the deadline: the loop the three pollers in
  `heartbeat_and_activity.rs` have today (342, 501, 579). It lives next to `screen_contains_until`; it has no early return on a failed status,
  as the three loops have none.
- Add `PathBuf` to the `use std::path::...` line; `tempfile` is already a dev-dependency. `Cleanup` stays.

`tests/daemon_cli/screen.rs`:

- All ten tests use `StartedDaemon::start()`. The two inference tests (`harness_is_inferred_from_the_command`,
  `explicit_generic_harness_wins_over_inference`) read `fixture.dir.path()` for `fake_claude` and keep their own `new` calls (they
  do not run `sh -c`).
- The seven tests whose `new` call is `--harness generic -- sh -c <script>` (`screen_prints_trimmed_visible_rows`,
  `screen_resolves_session_name`, `screen_rows_keeps_only_the_last_lines`, `screen_reads_the_active_alternate_screen`,
  `screen_does_not_resize_or_detach_an_attached_session`, `screen_reads_the_last_screen_after_exit`,
  `screen_wide_character_is_not_duplicated`) call `detach(&["--harness", "generic"], script)`; `screen_resolves_session_name` passes
  `&["--name", "worker", "--harness", "generic"]`. `screen_unknown_session_matches_kill_error` starts a daemon and runs no `new`.
- `screen_until` (its three-way stop test keeps the Complex Conditional at line 7), `fake_claude` and the exit-wait loop in `screen_reads_the_last_screen_after_exit` stay.

`tests/daemon_cli/heartbeat_and_activity.rs`:

- The nine tests that start a daemon use `StartedDaemon::start()` (`new_activity_validates_interval_and_requires_watch` included; the
  tests with no daemon or with `common::start_daemon` keep their setup).
- `detach` replaces the `new --detach ... -- sh -c` calls; the flags: `--name`, `--deliver`, `--watch`, `--heartbeat`,
  `--activity-working-after`, `--activity-idle-after` stay in the `flags` slice verbatim, `--name` before `--harness` where the call site has it. The two
  `claude` peers in `starting_peers_send_no_activity_notice_until_they_work` keep `run_owned`; the validation tests that expect `new` to
  fail keep `run`.
- `fn activity_notices(screen_text: &str) -> Vec<&str>`: `screen_text.split("peer activity:").skip(1).collect()`. Used for the
  three places that split the screen on `peer activity:` (345, 368, 504).
- The three pollers at 342, 501 and 579 call `poll_until` from `main.rs`; the two assert-never loops (97-106 and 841-850) stay as they are.
- `activity_notices_report_peer_transitions_once_in_order` keeps every assertion and its meaning: four needles (`idle_a`, `idle_p`,
  `working_a`, `working_p`) each appear exactly once across the notices, `a` precedes `p` inside each notice that has both, idle precedes
  working per peer, and `third:` never appears. The four sum-of-counts assertions become one loop over the four needles; the
  four-way `&&` becomes `all` over the same four needles. Its `third` peer and the four-needle list stay.
- `starting_peers_send_no_activity_notice_until_they_work`: the fixture script text moves out of the function body into a
  `const CLAUDE_FIXTURE_SCRIPT: &str`; its two peers still start with `run_owned`.
- No test changes a sleep, a deadline (2 s, 10.5 s, 3 s, 5 s, 15 s, 30 s, 60 s) or an expected string.

## 3. Claims

| Claim | Where | Verified |
| --- | --- | --- |
| `Cleanup` is the only teardown in both files and runs `daemon stop --yes` | `main.rs:78-85` | read |
| `StartedDaemon` has the shape the spec needs and four `detach("..")` callers, all in `kill_and_down.rs` | `kill_and_down.rs:3-29`, `rg "StartedDaemon"` | read, probed |
| `sh` infers the generic harness, so a call without `--harness` is unchanged | `src/harness.rs:55-65` | read (consultant) |
| Nine tests in `heartbeat_and_activity.rs` and ten in `screen.rs` open with `Cleanup` and `daemon start` | `rg "Cleanup\(&home\)"` gives 9 and 10 | probed |
| `common::new_agent` and `Client::connect(&home)` take `&Path`, so `&fixture.home` serves the async queued-idle test | `heartbeat_and_activity.rs:138-146` | read |
| `screen_contains_until` is `main.rs:41`, 10 s deadline, `contains`; `screen_until` is `screen.rs:3`, equality; outside callers of the first: `notice_pins.rs`, `peer_exit_watch.rs`, `daemon_lifecycle.rs`, `activity_start_reset.rs`, `reset.rs` | `rg` | probed |
| A `Drop` impl runs before the fields drop, so the daemon is stopped before `TempDir` removes the home | Rust reference; same ordering as `StartedDaemon` in `kill_and_down.rs` | read |
| No test outside the two files calls `screen_until` or `fake_claude` | `rg` | probed |
| The `claude` peers in the starting-peers test need `run_owned` because the argument list is built from owned strings | `heartbeat_and_activity.rs:478-497` | read |
| Real-time pins in these tests: 10.5 s sleeps (55, 110), 5 s sleeps (199, 533), `--heartbeat 2s`, 30 s and 60 s deadlines | file | read |

## 4. Out of scope

- The other `tests/daemon_cli` files (`reset.rs` 8 findings, `peer_exit_watch.rs`, `daemon_lifecycle.rs`, `notice_pins.rs`) and the
  58-use `Cleanup` preamble in them: a later spec may move them to `StartedDaemon`.
- Moving the other `tests/daemon_cli` files off `Cleanup` and onto `StartedDaemon`.
- Unifying `screen_until` with `screen_contains_until`.
- Any change in `src/` or in a sleep, deadline or expected string. Splitting the two files by topic.
- The Low Cohesion and Overall Function Size findings on `heartbeat_and_activity.rs` if they remain: they describe the file's
  seven topics, and splitting it is a separate decision.

## 5. Acceptance

- `cargo test --test daemon_cli -- --list` prints the same test names before and after (diff empty). Judge: the architect.
- `cargo test --test daemon_cli`, then `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`,
  `git diff --check` all clean. Known flakes: `composed_statusline_reports_before_slow_user_command_even_when_daemon_hangs` and
  `attach_session::client_file_prefix_reaches_attached_session` (rerun once, record as pre-existing).
- `git status --short` lists only the three scope files.
- CodeScene: the architect stages the diff, runs `scripts/codescene-count.sh scan --out <dir> --index`, unstages, and compares with the `base-3j63` scan (745). None added; the per-file result is
  reported. Expected, not a gate: `screen.rs` to 1 (the Complex Conditional in `screen_until`), `heartbeat_and_activity.rs` to between 5 and 8 (Low Cohesion, Overall Function Size, the
  72-line `daemon_new_session_activity_validation_rejects_invalid_requests`, the two near-identical validation tests, the two assert-never loops, possibly the 420 test). A finding that remains is named with its reason.
- Tester mutation pass (mutants in a scratch snapshot, bounded as in AGENTS.md). Production mutants over the code these tests pin
  (heartbeat tick and interval, the one-open-heartbeat rule, activity working/idle transitions, activity validation messages, `screen` trimming,
  `--rows`, the alternate screen, wide characters, exit, and the kill confirmation and `down` paths that `kill_and_down.rs` pins, since that file now calls the moved `detach`), with identical kill sets before and after. Helper mutants: `start` not asserting the daemon started, `detach` without its success assertion, `detach` dropping its flags, `detach` not trimming the id (killed through `kill_and_down.rs`), `Drop` not stopping the daemon (the fixture check: a panicking test leaves no new exact-name `a2amx` process), `activity_notices` keeping the first chunk (`skip(0)`), `poll_until` returning the first output without testing `done`. Every mutant is isolated (none touches `foreground`, `--foreground` or `current_exe`); the plan marks each.
- Every mutant is run against ALL test targets that can reach the mutated line (`cargo test --lib` and every integration target the
  file belongs to), never a name filter alone: a survivor is classified only after the full targets ran. (In spec 3j62 six survivors were filter artifacts.)
- The review record tags each change `engineering` or `cs-driven`; the architect expects `CLAUDE_FIXTURE_SCRIPT` to be tagged `cs-driven` unless the design read finds it clearer.

## Amendment 1 (architect, after the first tester pass)

CodeScene on the developer's diff: 745 to 737. `screen.rs` still has 5 Code Duplication findings (lines 57, 70, 83, 100, 176 of the candidate): six tests end with the same three lines, `screen_until(..)`, `assert!(output.status.success(), "stderr: {}", stderr(&output))`, `assert_eq!(stdout(&output), expected)`. A senior would name that check once. Change, in `tests/daemon_cli/screen.rs` only:

- Replace `screen_until` by `fn assert_screen(home: &Path, args: &[&str], expected: &str)`: it polls exactly as `screen_until` does today (10 s deadline, 20 ms sleep, stops early on a failed status or on `stdout == expected`), then runs the two assertions above with the same messages. It returns nothing. The six callers (`screen_prints_trimmed_visible_rows`, `screen_resolves_session_name`, `screen_rows_keeps_only_the_last_lines`, `screen_reads_the_active_alternate_screen`, `screen_does_not_resize_or_detach_an_attached_session`, `screen_reads_the_last_screen_after_exit`, `screen_wide_character_is_not_duplicated`; seven in all) call it and drop their own two assertions. No caller reads the `Output`.
- `main.rs`, `kill_and_down.rs` and `heartbeat_and_activity.rs` do not change. No sleep, deadline or expected string changes.
- Acceptance additions: list diff still empty; CodeScene `screen.rs` expected to fall to 1 (the Complex Conditional in the helper's stop rule) and the total to about 732, not a gate. Tester: helper mutants (success assertion removed, equality assertion removed, early-return on failed status removed) and a rerun of the screen production mutants (trim, `--rows`, wide character, alternate screen, exit), full targets.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not reported by the harness); developer Gemini 4 Hydrogen (Medium) for planning, working and advisor; tester gpt-5.6-luna for planning and working, advisor model not exposed by its harness.

BLOCKED/amend cycles: 0 BLOCKED. Two amendments after lock: Amendment 1 (first tester pass, in the spec) and the screen amendment (a306914, `assert_screen`), both raised by the architect, not by the developer.

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | The draft added `StartedHome`, a copy of `StartedDaemon` in `kill_and_down.rs`, on the false reason that the latter also owned a fake agy and a log | `StartedDaemon` moves to `main.rs`; `kill_and_down.rs` in scope |
| Draft review | consultant | A `new_generic` with a fixed `--harness generic` prefix would reorder `--name` at 17 call sites, contradicting "same order" | Flags passed verbatim; argv byte-identical |
| Draft review | consultant | Counts wrong: 17 calls in 8 tests (not 15 in 7), 5 Code Duplication in screen.rs (not 6) | Fixed |
| Draft review | consultant | `screen.rs` cannot reach 0 (the Complex Conditional in `screen_until`); heartbeat file "at most 6" optimistic; two assert-never loops unmentioned | Expectations restated (1 and 5 to 8) |
| Draft review | consultant | `main.rs` anchor for `Cleanup` wrong (78-85); the scan needs a stated stager; `poll_until` belongs in `main.rs` | Fixed |
| Draft review | consultant | The mutant "drop `--harness generic`" is equivalent (`sh` infers generic) | Replaced by helper mutants that can be observed |
| Architect review | architect | A draft claim that `screen.rs` would reach 0 findings; the Complex Conditional stays. The five Code Duplication findings only cleared after the amendment folded the poll-and-assert tail into `assert_screen` (a306914) | Amendment; `screen.rs` 6 to 1 |
| Tester pass | tester | The first tester session exited with code 134 during the Drop panic probe and sent no REPORT | Owner restarted it; resume ASSIGN pointing at the retained logs |
| Tester pass | tester (resumed) | Old logs contaminated: stale `.orig` files and cargo runs not in the scratch root | Logs invalidated and rerun with absolute scratch roots and a cargo metadata check |
| Tester pass | tester | Cleanup wiped all of `target/scratch/` (the architect's base scan and plans), not only its own directory | Architect rescanned; deviation recorded; later pass limited to its own directory |
| Tester pass | tester | Production mutant m07 (display offset), m10 (heartbeat cadence) looked like survivors under `--lib` plus `--test daemon_cli` | Full unfiltered suite killed both (attach_cli scroll tests; presence `away_notice` tests); same filter lesson as 3j62 |
| Tester pass | tester | m11 (heartbeat interval text +1 s) survives the full suite | Gap, not delivery path; row in `docs/verification-debt.md` |
| Tester pass | tester | Helper mutants survive: start and detach success assertions (h01, h02), `activity_notices` skip(0) (h05), the two idle-before-working order asserts (h08), `poll_until` ignoring the deadline (h10), and `assert_screen` success, equality, failed-status stop and equality stop (H1 to H4) | h01, h02, h05, h10 and H1 to H4: no seam (helpers that no correct production run can fail); h08: gap; ledger rows for the three groups |
| Architect review | architect | Own checks on the final tree: `cargo test` 75 result blocks ok, rc 0; clippy, fmt, `git diff --check` clean; CodeScene 745 to 732 | none needed |

Change tags: `engineering` for `StartedDaemon` in `main.rs`, `poll_until`, `activity_notices`, `assert_screen` and the loops over the needles (each removes a repeated block a reader had to compare line by line). `CLAUDE_FIXTURE_SCRIPT` as a constant is `cs-driven` only by the finding it clears; it is kept because it names the 25-line script once. Architect miss: the "screen.rs to 0" claim; tester and architect miss: counting a filtered mutation run as the kill set (see 3j62).
