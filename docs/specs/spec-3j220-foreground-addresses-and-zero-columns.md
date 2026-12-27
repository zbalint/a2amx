# Spec 3j220: pin the foreground address lines and the zero-column bar

## 0. Status

LOCKED. Tests only. Location: main checkout, branch `develop`, context `a2amx-codescene-triage-2026-12-22`.
Scope: `tests/daemon_cli/start_stop_pins.rs`, `tests/status/styling_and_edges.rs`. Does not touch `src/`,
`tests/common`, `docs/`, `CHANGELOG.md` or `AGENTS.md` (it has the owner's uncommitted edit). The
architect removes the two ledger rows at acceptance.

## 1. Why

Two mutants of committed code survive the suite (`docs/verification-debt.md`): a foreground daemon
that announces only its first address, and `status::render` accepting zero columns with a
full-height terminal. The existing two-address test reads the background parent's output, which
`run_daemon_background` writes itself.

## 2. `tests/daemon_cli/start_stop_pins.rs`

- `spawn_foreground_with_stdout` gets a third parameter `extra_args: &[&str]`, appended to its
  argument list. Its two existing callers pass `&[]`. No other change to existing code or tests.
- New test `a_foreground_daemon_announces_every_listening_address`:
  - temp home `dir/state`; a pipe from `pipe_cloexec()`; spawn with the write end as stdout and
    `extra_args` `["--listen", "127.0.0.1:0"]`, so there are two listeners;
  - a thread reads `std::io::BufReader::new(read_end).lines()` (bring `std::io::BufRead` into
    scope) and sends each item, read errors included, on an mpsc channel; the test receives two
    lines with `recv_timeout(TEST_DEADLINE)` each, fails on a read error, and compares only after
    both arrived. The thread ends at end of file, which the child's exit (or the guard's kill)
    produces; do not join it while the child can still be running;
  - `run/addr` (written before the lines are printed) has exactly two lines, and the two received
    lines equal `listening on ` followed by each of them, in the same order;
  - send `SIGTERM` with `libc::kill` (assert 0), and `wait_exit(TEST_DEADLINE)` is a success.
    The signal is sent only after both lines arrived. The test checks these two lines and does not
    claim there is no further output.

## 3. `tests/status/styling_and_edges.rs`

In `tiny_terminals_do_not_draw_a_bar`, add `(0, 24)` to the `(cols, rows)` list.

## 4. Claims

| claim | file:line or test | verified |
| --- | --- | --- |
| foreground writes one `listening on {addr}` line per bound address | `src/commands/daemon.rs:48-51` | read |
| `run/addr` is written before `Daemon::start` returns, one address per line, in listener order | `src/daemon/lifecycle.rs` `publish` | read |
| `render` returns empty for `rows < 3` or `cols < 2`, then computes `cols - 1` | `src/status/bar.rs:161-168` | read |
| the existing bar test passes today | `cargo test --test status tiny_terminals_do_not_draw_a_bar` | probed |

## 5. Out of scope

Production code, other tests, the flaky tests in the ledger, any new helper beyond the parameter above.

## 6. Acceptance

Both tests pass on the current code (contract tests; there is no red phase).

1. `cargo test --test daemon_cli start_stop_pins` and `cargo test --test status`.
2. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
3. `cargo test --test daemon_cli start_stop_pins::a_foreground_daemon_announces_every_listening_address -- --exact`
   passes 50 times in a row, each run reporting one test, stopping at the first failure.
4. Mutants, in a scratch snapshot, bounded as `AGENTS.md` says; none touches a re-exec path. M1 and
   M2 spawn a real daemon (not isolated; give the run time beyond the 10 s line deadline); M3 is
   isolated:
   M1 `for addr in daemon.addrs().iter().take(1)` in `run_daemon`: the new test fails on the second
   line's timeout.
   M2 `for addr in daemon.addrs().iter().rev()`: the new test fails on the line comparison.
   M3 `cols < 2` becomes `cols == 1` in `render`: `tiny_terminals_do_not_draw_a_bar` fails (subtraction
   overflow at `0x24`).

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), single model slot, no advisor; tester
opencode-go/deepseek-v4.1-flash (OMP), advisor model not exposed. BLOCKED cycles: 0.
Tests only; engineering. CodeScene 98 to 98. Tester: 2394 passed, 0 failed, 3 ignored; M1-M3
and four of its own mutants killed. Architect mutants (bounded, scratch snapshot): printing the
first address twice and printing only the first, both killed. No survivors. The two ledger rows
this spec closes are removed.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft left the `BufRead` import, reader-error handling and the no-join rule unsaid, and named no exact repeat command | clarified before lock |
| implementation | developer | an `env` listing printed the developer's session token into its own tool output | owner told, to replace it by restarting that session |
| tester pass | tester | an early pipe close is reported as a timeout by the new test's message | accepted: the test still fails closed |

