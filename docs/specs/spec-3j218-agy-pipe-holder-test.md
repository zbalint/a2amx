# Spec 3j218: the agy pipe-holder test no longer races its own timeouts

## 0. Status

LOCKED.

**Scope.** Developer: `tests/agy_plugin.rs` (only `descendant_pipe_holder_fails_with_pipe_error`),
`tests/fixtures/fake_agy.sh` (only the `pipe-holder` line) and `src/agy.rs` (only a new
`#[cfg(test)] mod tests` at the end of the file). Architect at acceptance:
`docs/verification-debt.md`, `docs/backlog.md` (I27, I29) and the review record. Does not touch:
any production line, any visibility, any other test or fixture line. Location: main checkout,
branch `develop`. Test seams: `agy::install` with the fake `agy` program, and the private
`collect_command_output` (section 4). Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

The test calls `agy::install_with_timeout` with a one-second command timeout and expects
`agy command left its output pipe open`. In loaded runs it failed with
`agy command timed out after 1.000 seconds` (backlog I27, I29): a fake command that had not ended
within one second is reported as timed out, and that takes precedence over the pipe error. The fake
`plugin validate` starts `python3` only to spawn `sleep 5`; the support program that runs before it
is also a Python script, so either could have caused the failure. Which one did was not recorded.

The command timeout is not what the integration test is about: its subject is the separate
one-second drain deadline that applies after the command has ended. Two more load-dependent paths
remain if only the command timeout changes: the `elapsed < 3 s` bound leaves about two seconds of
slack over the drain deadline, and a late enough start lets `sleep 5` end so that `install`
succeeds.

Rejected:

- A longer command timeout literal in the test: it does not exercise the command timeout at all.
- Dropping the elapsed assertion: it is what shows the call returns long before the descendant
  ends.
- Dropping the short-command-timeout case: section 4 keeps it without a race.

## 2. `tests/agy_plugin.rs`, `descendant_pipe_holder_fails_with_pipe_error`

1. Replace the `agy::install_with_timeout(&layout, stub.program.as_os_str(),
   Duration::from_secs(1))` call with `agy::install(&layout, stub.program.as_os_str())`, the entry
   point production uses (30 s command timeout).
2. Change the elapsed bound from `from_secs(3)` to `from_secs(8)`. The descendant now lives 30 s
   (section 3), so the bound still shows the call does not wait for it.
3. After the existing `assert_eq!`, add an assertion that `stub.install_log()` has a line starting
   with `plugin validate `, with the log as the failure message. The support program that runs
   first is held to the same drain deadline, so the error text alone does not show which command
   produced it.

The error-text assertion stays byte for byte.

## 3. `tests/fixtures/fake_agy.sh`

In the `pipe-holder` line, replace
`python3 -c 'import subprocess; subprocess.Popen(["sleep","5"])'; exit 0` with
`sleep 30 & exit 0`. The background `sleep` inherits stdout and stderr, so both pipes stay open
after the script exits, without starting an interpreter first.

## 4. `src/agy.rs`, new test module

This is a unit test of a private function, an exception to the repo's "test through public
interfaces" convention. Through the public entry point a short command timeout always competes with
the command's start-up time, so the case cannot be pinned without racing. **Approved** by the owner
on 2026-12-28, relayed by the owner's assistant, for this one test; the convention is unchanged.

`a_finished_command_with_an_open_pipe_is_not_reported_as_a_command_timeout`: for each of the
command timeouts 1 s (the value the old test used) and 1 ms, with fresh channels, call
`collect_command_output(status, false, timeout, (stdout_rx, stderr_rx))` with
`ExitStatus::from_raw(0)` (`std::os::unix::process::ExitStatusExt`). Keep both senders alive in
named bindings (`_stdout_tx`, `_stderr_tx`; a bare `_` drops them). `CommandOutput` has no
`Debug`, so take the error with `let Err(error) = .. else { panic!(..) }`; `unwrap` and `expect`
are denied by clippy. Assert the text is exactly `agy command left its output pipe open`. About two
seconds in all; no process is involved.

## 5. Out of scope

- Other flaky tests, among them
  `delivering_message_is_marked_daemon_stopped_on_graceful_shutdown` and
  `statusline_reports_quota_before_writing_the_line`: they get their own specs.
- The command timeout path, `install_with_timeout` and its other callers.
- What this spec does not cover, recorded as gaps at acceptance:
  - a short-timeout-only error in how `wait_for_child` sets the timed-out flag or how
    `run_command_inner` passes it on: the unit test passes the flag itself;
  - a drain deadline raised to less than about 8 s passes the elapsed bound (before: less than
    about 3 s).
- Full independence from machine speed: with the 1 s drain, about 7 s of other elapsed time still
  fails on elapsed, and a support program still running after 5 s is reported as timed out.

## 6. Acceptance

1. `cargo test --test agy_plugin` passes.
2. `cargo test --lib agy::tests` passes, 1 test.
3. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
4. 20 consecutive runs of
   `cargo test --test agy_plugin descendant_pipe_holder_fails_with_pipe_error` pass, each
   reporting 1 test passed.
5. Delay probe, in a scratch snapshot under `target/scratch/` only, on an idle machine: add a
   `sleep` in the `pipe-holder` line before the command that starts the descendant. With 1.2 s the
   old test (old code and old fixture) fails with `agy command timed out after 1.000 seconds` and
   the new one passes (the old test polls the child before it checks the deadline, so a late poll
   can miss it); with 4 s the new test passes; with 9 s it fails on the elapsed assertion.
6. Mutants, only in the scratch snapshot, one at a time from a restored baseline, under an outer
   `timeout` of at least 90 s plus build time and the AGENTS.md process guard. None starts
   `a2amx` again, so each is isolated.
   - With `--test agy_plugin descendant_pipe_holder_fails_with_pipe_error`:
     M1 (`src/agy.rs`) the drain deadline in `collect_command_output` raised to 10 s;
     M2 (`src/agy.rs`) only the message of the `Timeout` arm of `receive_output` changed;
     M3 (fixture) `sleep 30 >/dev/null 2>&1 & exit 0`, so the descendant holds no pipe;
     M7 (test file) the support script written by `Stub::layout` also imports `subprocess` and,
     after its log writes, starts `subprocess.Popen(['sleep','30'])` with inherited streams, so the
     first command produces the same error text. M7 fails on the new log assertion, whose message
     shows only `support-` lines.
   - With `--lib agy::tests`, in `collect_command_output`:
     M4 `if timed_out || (timeout <= Duration::from_secs(1) && stdout_result.is_err())`;
     M5 `if timed_out || timeout < Duration::from_secs(1)`;
     M6 `if timed_out || timeout == Duration::from_secs(1)`.
   - All seven fail the named test.
7. 35 s after the last isolated run of this test, no process started by those runs is left
   (attribute by process id; M3 and M7 start their own).
8. `git diff` of `src/agy.rs` contains only the new test module.

## 7. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `install` is `install_with_timeout` with 30 s | `src/agy.rs:45-47` | read |
| The timed-out flag is reported before the drain errors; the drain deadline is its own 1 s, shared by both pipes | `collect_command_output`, `receive_output` | read |
| `wait_for_child` checks for the exit before the deadline | `src/agy.rs`, `wait_for_child` | read |
| The support probe inside `install` is capped at 5 s and runs before `plugin validate` | `prepare_install_target` | read |
| The support program is a Python script that appends to the same log as the fake `agy` | `tests/agy_plugin.rs`, `Stub::layout` | read (`argv.log` for both) |
| Only this test creates the `pipe-holder` marker | `grep -rn 'pipe_holder\|pipe-holder' tests` | read |
| Two other tests still call `install_with_timeout`, so the function keeps its users | `tests/agy_plugin.rs:332,784` | read |
| `src/agy.rs` has no test module yet | `grep -n 'cfg(test)' src/agy.rs` | read |

## Amendment 1: the drain deadline stays pinned at the seam

The 8 s elapsed bound of section 2 no longer catches a drain deadline raised to between about 3 and
8 s. The owner's assistant requires that coverage back without a tight wall-clock assertion. No
behaviour-based test can tell a 1 s deadline from a 3 s one without racing the scheduler (a late
sender was tried on paper and rejected for that reason), so the value gets a name and the unit test
pins it.

**Scope added.** `src/agy.rs`, production: add the private constant
`const DRAIN_TIMEOUT: Duration = Duration::from_secs(1);` beside the other limits of the module, and
use it in `collect_command_output` in place of the literal:
`let deadline = Instant::now() + DRAIN_TIMEOUT;`. No behaviour, visibility or signature changes.
The "no production line" statements of sections 0, 4 and 6 (item 8) are replaced accordingly: the
diff of `src/agy.rs` contains these two changes and the new test module only.

**Section 4.** The senders stay held as written. The test module gets a second test,
`the_output_drain_deadline_is_one_second`: `assert_eq!(DRAIN_TIMEOUT, Duration::from_secs(1));`.
If the collector stopped using the constant, the constant would be unused outside tests and
`cargo clippy --all-targets -- -D warnings` would fail on it.

**Section 5.** The gap "a drain deadline raised to less than about 8 s" becomes: a change of the
deadline that keeps the constant and computes with it at the use site (for example
`DRAIN_TIMEOUT * 3`) passes while it stays under about 8 s.

**Section 6.** Item 2 expects 2 tests. Item 6 gains M8, with `--lib agy::tests`: `DRAIN_TIMEOUT`
raised to 3 s; it fails `the_output_drain_deadline_is_one_second`. M1 is now the constant raised
to 10 s and is also run with `--lib agy::tests`. M8 is expected to pass the integration test.

## Amendment 2: the test reads the drain's real waits

Status: LOCKED. It applies on top of the commit that accepted sections 0-6 and Amendment 1.
Scope: `src/agy.rs` only (developer). The architect updates `docs/verification-debt.md` and the
review record. Production behaviour, limits, error texts, public API and `DRAIN_TIMEOUT`'s value
do not change.

This supersedes Amendment 1's limit on the production diff, the `DRAIN_TIMEOUT` literal test and
section 6 item 8 where they name that test. The acceptance of this amendment is the list below;
the earlier probes are not rerun. The private-function test is allowed by section 4's exception,
extended for this seam by the direction of the owner's assistant (2026-12-29) within the owner's
approval of behaviour-preserving flake fixes; it replaces the literal test, so the module still
has two tests.

**Why.** The old integration test required an elapsed time under 3 s, so a drain that took about
3 s or more failed it, however the delay arose. The new bound is 8 s, and the literal test on
`DRAIN_TIMEOUT` pins only the value: `Instant::now() + DRAIN_TIMEOUT * 3` passes every test.
Separately, no test pins that the two pipes share one deadline. Both can be read without sleeping
if the drain's clock and wait are arguments.

**Correction at acceptance.** The paragraph above and "Remaining gaps" below are wrong about the
suite as a whole: `agy_timeout_kills_a_hanging_subcommand` bounds the drain by wall clock, so
`* 3` and a fresh deadline per pipe already failed it, before and after `dec43b9`. No coverage was
lost. The amendment stands because it pins both without timing.

**Target shape** (private to `src/agy.rs`):

```rust
/// Reads both captured pipes under one drain deadline. The clock and the wait are arguments so
/// that a test can read the durations without sleeping.
fn drain_output(
    receivers: (Receiver<io::Result<CapturedOutput>>, Receiver<io::Result<CapturedOutput>>),
    now: impl Fn() -> Instant,
    mut receive: impl FnMut(
        &Receiver<io::Result<CapturedOutput>>,
        Duration,
    ) -> Result<io::Result<CapturedOutput>, RecvTimeoutError>,
) -> (Result<CapturedOutput>, Result<CapturedOutput>)
```

- A private type alias for `Receiver<io::Result<CapturedOutput>>` may shorten the signatures.
- Each receiver is consumed by value, so the stdout receiver is dropped before the stderr wait,
  as now.
- `drain_output` computes `now() + DRAIN_TIMEOUT` once, then for stdout and then stderr calls
  `receive` with `deadline.saturating_duration_since(now())`. Both pipes are always waited on,
  as now.
- `receive_output` keeps the job of turning one receive result into the existing three outcomes
  and texts. It takes the `Result<io::Result<CapturedOutput>, RecvTimeoutError>` and no longer
  takes the receiver or the deadline. It may be renamed `captured` if that reads better.
- `collect_command_output` keeps its signature and calls
  `drain_output(receivers, Instant::now, Receiver::recv_timeout)`, with the two functions passed
  by name, not wrapped in closures.

**Test** (in the existing `mod tests`): `both_pipes_share_one_one_second_drain_deadline`. A fake
clock is a start instant ten seconds in the past (`Instant::now().checked_sub(..)`, failing the
test if there is none) plus a `Cell<Duration>`, so that a mutant reading the real clock cannot
match it. The fake `receive` records the wait it was given, advances the cell by a scripted time
and returns a scripted result. Two cases in the one test:

1. stdout arrives (bytes `out`) after 400 ms, stderr then times out: the waits are the literals
   `[1 s, 600 ms]`, the stdout result carries `out`, the stderr result is the
   `left its output pipe open` error.
2. stdout times out after 1.2 s: the waits are `[1 s, 0]` and both results are that error.

No sleeping and no elapsed-time assertion. `CapturedOutput` has no `Debug`, so match the results
(as the existing test does) rather than `unwrap_err`. Pass the fake closures inline and import or
qualify `mpsc::RecvTimeoutError`. `the_output_drain_deadline_is_one_second` is removed: the
literals in the new test pin the same value and more.

The test is added and shown to fail to compile before the production change (`drain_output` does
not exist). The other test in the module and the integration tests are unchanged.

**Mutants** (isolated: unit target only, under section 6's scratch guards; each alone,
`cargo test --lib agy::tests`; each must fail the new test by an assertion, not a compile error):
M8 `DRAIN_TIMEOUT` 3 s; M9 `now() + DRAIN_TIMEOUT * 3`; I1 a fresh deadline for stderr; I2 a
fresh deadline for stderr only when stdout succeeded; M10 `receive` given `DRAIN_TIMEOUT` instead
of the remaining time; M11 the remaining time computed from `Instant::now()`; M12 the deadline
computed from `Instant::now()`; M13 the remaining time raised to at least 100 ms.

**Remaining gaps, recorded.** A delay that does not go through the clock or the wait (a sleep in
`drain_output` or in `collect_command_output`, or a closure around `recv_timeout` where the seam
is wired) is not seen by the unit test and is caught by the integration test only from about 8 s.
Computing the deadline at the first wait instead of at entry is not observable, since no work
lies between them.

**Acceptance.** `cargo test --lib agy::tests` (2 tests), `cargo test --test agy_plugin`,
`cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, the mutants above, and no added
CodeScene finding.

| Claim | Where | Verified |
| --- | --- | --- |
| one deadline, stdout then stderr, both waited even when timed out | `collect_command_output` in `src/agy.rs` | read |
| `receive_output` and `collect_command_output` have no other caller outside `src/agy.rs` | grep of `src` and `tests` | probed |
| `Receiver::recv_timeout` and `Instant::now` fit the two arguments, and a fake clock yields `[1 s, 600 ms]` | a standalone `rustc` probe of the shape | probed |

## Review record

Architect: Claude Sonnet 5.6. Consultant: Codex. Developer: Antigravity, Gemini Helium (Medium)
(one model for planning, working and advice). Tester: OMP, opencode-go/deepseek-v4.1-flash, with the
harness advisor. BLOCKED/amend cycles: 0 (one amendment, after lock, before implementation).

| Stage | Found by | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | raising only the command timeout left two other flake paths: the 3 s elapsed bound and the 5 s descendant ending | bound 8 s, descendant 30 s (`engineering`) |
| draft review | consultant | the support program runs first and can produce the same error text, so the test could pass for the wrong command | log assertion for `plugin validate` (`engineering`) |
| draft review | consultant | developer scope did not name `src/agy.rs`; the private-test exception was not stated | scope and approval written into the spec |
| draft review | consultant | a short-timeout-only flag error upstream of the tested function would escape | recorded in the debt ledger |
| draft review, round 2 | consultant | timing arithmetic wrong; mutant M7 lacked an import | corrected |
| after lock | owner's assistant | the 8 s bound dropped coverage of a drain deadline raised to 3-8 s | Amendment 1 (`engineering`) |
| amendment draft | consultant | the architect's first design, a sender 2.5 s late, was still a scheduling race | dropped; `DRAIN_TIMEOUT` constant with a literal pin |
| amendment draft | architect | the constant does not pin arithmetic at its use site | measured: `* 3` survives, `* 9` is caught; recorded |
| tester pass | tester | a separate deadline per pipe survives both targets | recorded in the debt ledger |
| tester pass | tester | the 5 s support probe timed out once right after a cold build | recorded as an open flake; production timeout unchanged |
| after the push | owner's assistant | a use-site drain delay of about 3-8 s was caught by the old test and is not now; measured on `47612fc`: the old test fails `Duration::from_secs(1) * 3`, and passes a fresh deadline per pipe | pushed in `dec43b9`; not accepted as a complete flake fix until Amendment 2 is implemented |
| draft review of Amendment 2 | consultant | a fake clock could share a tick with the real one, one case missed a reset-only-on-success deadline and a wait floor, and the private-test exception did not cover the new test | fake epoch in the past, two cases, exception stated |

No change was made to satisfy CodeScene (98 findings before and after against `origin/develop`).
| acceptance | architect | the "lost coverage" and "survives" results above are false: every mutant run had filtered the integration target to the pipe-holder test. With the whole file, `47612fc` fails `* 3` (two tests) and a fresh deadline per pipe (one), and `dec43b9` plus Amendment 2 fails a `* 3` closure at the wiring | record and ledger corrected |
| implementation | architect | `drain_output` repeated the receive call and called `drop` twice | one closure taking the receiver by value; `receive_output` renamed `captured` (`engineering`) |
| tester pass, Amendment 2 | tester | no problems found | |
