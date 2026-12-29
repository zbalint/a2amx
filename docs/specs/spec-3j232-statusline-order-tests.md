# Spec 3j232: the two quota-before-output tests run the reporter on paused time

## 0. Status

LOCKED. Scope: `Cargo.toml` (one `[[test]]` entry), new `tests/statusline_order/main.rs`, new
`tests/statusline/support.rs`, `tests/statusline/{main,cli_modes,composed_command}.rs`, and one
row of `docs/verification-debt.md`. Does not touch `src/` or `Cargo.lock`. Needs spec 3j231
committed first (it adds the Tokio `test-util` dev feature). Main checkout, branch `develop`,
context `a2amx-codescene-triage-2026-12-22`. Public seams: `a2amx::cli::Cli`,
`a2amx::commands::run`, the client protocol, `wire_claude_argv`.

## 1. Why

`statusline_reports_quota_before_writing_the_line` and
`composed_statusline_reports_before_user_output_after_handshake` need the quota report to reach
a fake daemon, but the reporter abandons it after `REPORT_TIMEOUT` = 500 ms
(`src/statusline.rs`, around connect and request). A loaded machine exceeds that. The timeout is
a Tokio timer inside the child process, so it can only be held from inside that process. A test
target without libtest can be both the test and the reporter executable: in child mode it runs
the real `commands::run` on a paused clock.

Rejected: a timeout override by environment or build flag (a production override); retrying
(hides the failure); an in-crate unit test (needs a writer and configuration seam in `run`); a
helper `[[example]]` binary (tests have no supported way to locate it).

## 2. `tests/statusline_order/main.rs` (new, `harness = false`)

`Cargo.toml`: `[[test]] name = "statusline_order"`, `harness = false`.

Child mode is selected by a private environment marker, `A2AMX_TEST_STATUSLINE_CHILD=1`, never
by arguments alone: `cargo test statusline` hands the test target exactly the argument the child
gets. Both cases set the marker on what they launch (after `env_clear` in the direct case; on
the `sh` process in the composed case).

- **Child mode** (marker set): the arguments after the program name must be exactly `statusline`
  or `statusline --report`; anything else exits nonzero (never fall through to test mode, so the
  target cannot recurse). Parse with `Cli::try_parse`, build a current-thread runtime with all
  drivers, and inside it: `tokio::time::pause()`; a `std::sync::mpsc::channel::<()>()` and a
  `spawn_blocking` guard returning `recv_timeout(60 s)`, never sent to (while it runs Tokio does
  not auto-advance, so the 500 ms timer cannot fire); `tokio::select!` the guard against
  `commands::run(cli)`. If the guard finishes first, exit nonzero with a message. Otherwise drop
  the sender and check the guard returned `Disconnected`. Only if `run` returned
  `Ok(ExitCode::SUCCESS)` (not merely `is_ok()`) and the guard did, drop the runtime, then write
  exactly `statusline_order child: done` and a newline to stderr and exit zero; else exit
  nonzero. The
  child writes nothing of its own to stdout.
- **Test mode** (marker unset): run the two cases, moved here with their names, inputs and
  assertions unchanged, using `std::env::current_exe()` where they used
  `CARGO_BIN_EXE_a2amx` (also the executable passed to `wired_statusline`). Each case also
  captures the launched process's stderr and asserts it equals the child's done line: the
  composed shell command joins with `;`, so its exit status hides a failed reporter, and a
  report-failure note would appear there. Drain stderr while the process runs (a thread, or
  `wait_with_output` after taking stdout), so a verbose panic cannot deadlock the pipe.
  Filtering uses the bare function names: a non-flag argument filters by substring (equality
  with `--exact`), flags are ignored (CI and scripts pass none). Print one `test <name> ... ok`
  line per case run and a `test result: ok. N passed; 0 failed; 0 ignored` line. A failed case
  panics, which fails the target. `--list` prints `<name>: test` lines and runs nothing.

## 3. `tests/statusline/`

`spawn_quota_report_server` and `read_first_stdout_byte` move to the new target (the two cases
are their only users). Helpers both targets need (`payload`, `now_unix`, `wired_statusline`,
frame helpers only if both need them) move to `support.rs`, included by both with `#[path]`; none is
copied. No other test changes.

## 4. `docs/verification-debt.md`

Delete the row for `statusline_reports_quota_before_writing_the_line`.

## 5. Limits and out of scope

The two cases no longer pass through the binary's `main` or run the reporter with its timeout
live. Other tests in `tests/statusline/` still run the binary; this spec does not claim any of
them proves the timeout expires (the hung-daemon one drops the accepted stream at once). No
change to `src/`, to any timeout, or to other tests.

## 6. Acceptance

- Red proof in a scratch copy before the change: a 600 ms real delay in the fake daemon before
  its `Hello` reply fails each old case, run one at a time by name. After the change, a 2 s
  delay there passes each, again one at a time.
- `cargo test --test statusline_order` reports 2 passed, 20 times in a row.
  `cargo test --test statusline_order statusline` also runs both; a full case name with
  `-- --exact` runs one.
- Test count: the two names move from `statusline` to `statusline_order`; the suite's total of
  passed tests is unchanged.
- Mutants, in a scratch snapshot with every bound of AGENTS.md (lowered soft process limit,
  `timeout 300`, stop if `pgrep -c -x a2amx` or `pgrep -c -x statusline_orde` passes its start
  plus 40; the second name is cut to Linux's 15 characters, and a zero count exits 1). The
  target re-executes itself, so no mutant touches the launch, the marker check or the dispatch;
  both mutants below are isolated from re-execution. Run each against each case separately by
  name, since the first panic ends the target.
  - in `src/statusline.rs`, delete the `report_quota(limits).await` call: both cases fail;
  - delete `tokio::time::pause` in child mode, with the 2 s delay in place: each case fails.
  A detached-report mutant is not required: the existing first-byte timestamp is taken when the
  parent reads, so its kill is not deterministic.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass;
  `git diff --exit-code HEAD -- Cargo.lock` passes.
- CodeScene compare of the staged candidate against `origin/develop` adds no finding (the
  architect runs it).

BLOCKED if the delivered change would need a `src/` edit (scratch mutants are not that).

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| `run` awaits the report before it writes; the report has a 500 ms Tokio timeout | `src/statusline.rs:25-48,97-103` | read |
| `commands::run` handles `statusline` before resolving a home directory | `src/commands.rs:43-46,109` | read |
| The composed command calls `<exe> statusline --report`, then the user command | `src/harness.rs` `chained_command`, `build_status_line` | read |
| The two helpers have no other user | grep of `tests/statusline/` | read |
| CI and prepush scripts pass no test-harness arguments | `scripts/`, `.github/workflows/ci.yml` | read |
| Paused time plus a held blocking task stops auto-advance | spec 3j231 probe | probed |

## Review record

Architect: Claude Sonnet 5.6. Consultant: Codex. Developer: Antigravity, Gemini Helium (Medium).
Tester: OMP, opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0. The change is
`engineering` (test only); the post-review rework was prompted by CodeScene and is
`engineering`: one error style in child mode and one shared run-and-assert helper.

| Stage | Found by | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | Consultant | Child mode chosen by arguments alone would let a test-name filter skip every test; a shell `;` would hide a failed child; the `pgrep` name was longer than Linux keeps; a detached-report mutant is not deterministic | Environment marker, child done line asserted on stderr, truncated name, mutant dropped; all before lock |
| Implementation | Architect | The developer went idle without a report after a background task was cancelled | One status question; the developer finished and reported |
| Architect review | Architect (CodeScene) | Three new findings in `tests/statusline_order/main.rs`: `run_child` mixed two error styles per step, and the two cases repeated the whole run-and-assert sequence. The developer and tester do not run the comparison, and the spec gave no target shape | Sent back to the developer; 98 findings before and after |
| Acceptance | Architect | A report timeout of zero passes this target, because the paused clock never reaches it. Two tests in `tests/statusline/daemon_reports.rs` fail on it | No action: the suite covers the value |

Tester: no findings; its five mutants were killed. The guard's expiry branch was read, not run,
because mutants may not touch the launch path. On the reworked file the architect re-ran: missing
report, removed pause with a 2 s delay, and a command failing after its output; all killed. Final
checks by the architect: 2420 passed, 0 failed, 3 ignored; clippy and format clean; `Cargo.lock`
unchanged.
