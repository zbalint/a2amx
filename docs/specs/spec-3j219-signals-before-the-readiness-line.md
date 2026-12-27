# Spec 3j219: handle stop signals before announcing that the daemon is listening

## 0. Status

LOCKED.

**Scope.** Edit `src/commands/daemon.rs` (only the end of `run_daemon`, after `Daemon::start`) and
`tests/daemon_cli/start_stop_pins.rs`. The architect adds one `CHANGELOG.md` line and the review
record at acceptance, and a `docs/verification-debt.md` row if a mutant survives. Does not touch: the background start and its re-exec, `daemon/lifecycle.rs`,
`terminal.rs`, the gateway, `tests/common`, `tests/daemon_cli/state_layout.rs`, `Cargo.toml`.
Location: main checkout, branch `develop`. Test seam: the real `a2amx daemon start --foreground`
process, its stdout pipe, the signals it receives, its exit status and `run/addr`.
Context: `a2amx-codescene-triage-2026-12-22`.

## 1. Why

`run_daemon` (the body of `daemon start --foreground`, which the background start also runs through
its re-exec) writes `listening on <addr>` and only then creates its SIGTERM stream
(and SIGINT is first registered when the `select!` polls `ctrl_c()`). A supervisor that sends a
stop signal as soon as it reads that line can do so before the daemon listens for it.

Observed: a CI job ran into its 45-minute limit in
`state_layout::daemon_start_keeps_old_state_and_uses_default_root`, which sends SIGTERM right after
reading the line. A local loop of that test hung once at run 1422: the daemon was still alive with
its listeners, store and lock, a SIGTERM handler installed and no pending signal, and the test was
reading stderr after sending SIGTERM. Before the handler is installed, a signal kills the process
without cleanup (stale `run/addr`); in the narrow window while the handler is being registered it
is apparently lost (inferred, not probed).

Rejected:

- Only moving the two stream creations above the write. A daemon whose stdout is not being read
  would then ignore stop signals until the write finishes; today they kill it. So the write moves
  inside the `select!` as well.
- Making the test wait or retry after the line. It hides a real daemon defect.
- Creating the streams before `Daemon::start`. A hang during start could then not be stopped with
  SIGTERM; nothing is announced before start returns, so no reader depends on it.

## 2. `src/commands/daemon.rs`, `run_daemon`

The function keeps its name. Replace the lines after `Daemon::start(..).await?` (today lines
44-54) with this order:

1. Create both signal streams: `signal(SignalKind::interrupt())` and
   `signal(SignalKind::terminate())`, each with `?`. `tokio::signal::ctrl_c()` is no longer used
   here.
2. `tokio::select!` over: the SIGINT stream (arm `{}`), the SIGTERM stream (arm `{}`), and
   `result = <future> => result?`, where the future is a non-`move` async block that writes every
   `listening on {addr}` line with `write_stdout(..).await?`, awaits `daemon.stop_requested()` and
   ends `Ok::<(), anyhow::Error>(())`. It may be written inline in the branch or bound to a local.
   A write error still returns early without `shutdown`, as today.
3. `daemon.shutdown().await`, as today.

Add a comment of at most two lines saying why the streams exist before the first line is written.
No new function, type or parameter.

Behaviour that changes: a SIGINT or SIGTERM that arrives after both streams are registered,
including while the announcement is being written, begins the normal shutdown. In that case the
remaining lines are dropped, the line already handed to the blocking writer may still appear after
`run/addr` is gone, and a write error at the same moment may go unreported. If stdout stays
blocked, the process exits only when that write ends, because the runtime waits for its blocking
thread. `daemon stop` is unaffected: its notification is stored (`notify_one`) until awaited.

## 3. `tests/daemon_cli/start_stop_pins.rs`

Three new tests; existing tests stay as they are. Each runs a foreground daemon with a temp
`--home` and `--listen 127.0.0.1:0`, stdin null, stderr piped, and the inherited environment (CI
runs under `cargo llvm-cov`, which needs `LLVM_PROFILE_FILE`). A guard kills and reaps the child
on drop in all three. Every wait has a deadline and a failure message; no unbounded `read` or
`wait`; no assertion of the whole stderr text.

Shared setup of the two signal tests (one helper): make a pipe with `libc::pipe2(.., O_CLOEXEC)`,
shrink it with `fcntl(F_SETPIPE_SZ, 4096)`, write exactly the returned capacity into it, and give
the write end to the child as stdout. Close every copy of the write end in the test process after
spawning (also the one `Command` holds), so draining reaches end of file. Then wait, at most 10 s,
until some `/proc/<pid>/task/<tid>/wchan` contains `pipe_write`: the daemon is blocked writing its
first line. A thread that disappears while being read is skipped; the timeout message lists the
values read (an unreadable or `0` channel shows up there). Then require `run/addr` to exist.

- `sigterm_while_the_readiness_line_is_blocked_shuts_the_daemon_down`: send SIGTERM and check
  `kill` returned 0; wait at most 10 s until `run/addr` is absent (`NotFound`) **while the pipe is
  still full**; then drain the pipe without blocking past a deadline, to end of file; assert the
  drained bytes are the filler followed by text containing `listening on `; wait for the child and
  assert exit status success.
- `sigint_while_the_readiness_line_is_blocked_shuts_the_daemon_down`: the same with SIGINT.
- `a_closed_stdout_makes_the_foreground_daemon_fail`: give the child the write end of a pipe whose
  read end is already closed; wait at most 10 s for exit; assert exit code 1, stderr containing
  `Broken pipe`, and `run/addr` still present. A contract test: it passes on the old code.

The first two fail on the old code: `run/addr` stays (the signal kills the daemon, or, where the
test environment ignores SIGINT, nothing happens and the wait times out).

## 4. Out of scope

- The gateway's signal setup (`src/commands/gateway.rs`, a similar shape): a separate follow-up.
- Bounding the other waits in `state_layout.rs` and the other daemon tests.
- Signals during `Daemon::start` itself.

## 5. Acceptance

1. `cargo test --test daemon_cli` passes; the two signal tests fail with `src` at HEAD (show it).
2. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
3. 50 consecutive runs of
   `cargo test --test daemon_cli _while_the_readiness_line_is_blocked` pass, each reporting
   2 tests passed.
4. Mutants, only in a scratch snapshot under `target/scratch/`, bounded as AGENTS.md says (process
   limit, `timeout`, `pgrep -c -x a2amx` guard), running only the named tests (never
   `state_layout` against a mutant: it can wait for ever). Mutations are confined to the replaced
   lines of `run_daemon`; they touch no dispatch, argument vector or `current_exe`, so none can
   make the binary launch itself again, and each is isolated.
   - M1: SIGTERM stream created inside the writing future after the loop, which then selects it
     against `stop_requested()`; SIGINT stays outside: SIGTERM test fails.
   - M2: the write loop moved above the `select!`, streams still created first: both signal tests
     fail at the `run/addr` wait.
   - M3: SIGTERM arm removed; M4: SIGINT arm removed: the matching test fails.
   - M5: write error swallowed (`let _ =`): the closed-stdout test fails on its own deadline.
   - M6: the announcement removed: both signal tests fail at the `wchan` wait.
   - M7: `stop_requested().await` removed:
     `start_stop_pins::stop_of_an_idle_daemon_needs_no_confirmation` fails.
   - M8: SIGINT arm replaced by `tokio::signal::ctrl_c()`: it registers on first poll, so the
     writer can be polled first. The tests will probably not see it; report what happens. A
     survivor is a timing gap with no deterministic seam and gets a debt row.
5. CodeScene: no new finding in the two files.

## 6. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| The line is written before the SIGTERM stream exists | `src/commands/daemon.rs:44-48` | read |
| `ctrl_c()` is first polled inside the `select!` | same, 49-53 | read |
| `write_stdout` writes on a `spawn_blocking` thread | `src/terminal.rs:37-45` | read |
| The hang: daemon alive, handler installed, test reading stderr | local loop, run 1422 | probed |
| `run/addr` is `Layout::addr()` and `shutdown` removes it | `src/layout.rs:69`, `src/daemon/lifecycle.rs:173-181` | read |
| `libc` is already a dependency and tests call it | `Cargo.toml:14`, `state_layout.rs:34` | read |
| A process blocked writing a full 4096-byte pipe shows `anon_pipe_write` in `wchan` (older kernels name it `pipe_write`) | kernel 6.18 | probed locally; the CI kernel not probed |
| `daemon stop` uses `notify_one`, so an early request is kept | `src/daemon/serve.rs:75-78`, `src/daemon/lifecycle.rs:160-161` | read |
| `ctrl_c()` registers when first polled | tokio 1.54.1 `signal/ctrl_c.rs:59-61` | read by the consultant |
| No test sends SIGINT; only `state_layout.rs` sends SIGTERM to a daemon | `grep -rn 'SIGINT\|SIGTERM' tests` | read |

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex harness (model not stated in its report);
developer Gemini Helium (Medium), single model slot, no advisor; tester
opencode-go/deepseek-v4.1-flash (OMP), advisor model not exposed. BLOCKED cycles: 0.
The change is engineering, a defect fix, as the consultant judged it. CodeScene 98 to 98.
The owner approved the fix through their assistant after it was first held as outside the
refactor. Tester: 2393 passed, 0 failed, 3 ignored; M1-M7 and one extra mutant (dropping the
announce future's result) killed, M8 survived. Architect mutants (bounded, scratch snapshot,
`start_stop_pins`): no shutdown after the select, no SIGINT arm and the write moved before
registration killed; announcing only the first address survived. M8 and that survivor are in
`docs/verification-debt.md`.

| stage | who | problem | resolution |
| --- | --- | --- | --- |
| draft review | consultant | the draft named a function that does not exist (`run_daemon_foreground`); the architect took it from memory | renamed to `run_daemon` |
| draft review | consultant | the signal guarantee and the promptness of cleanup were stated too strongly | claims narrowed |
| draft review | consultant | parts of the mutation list were ambiguous or could pass by luck, and M8 was preclassified too early | list and expected witnesses reworked |
| tester pass | tester | a known paste-gap test flake failed once in the first module run | rerun passed; already in the debt ledger |
| tester pass | tester | the tester's shell had a stale `CARGO_TARGET_DIR` and built under another spec's scratch directory | the tester removed that directory |
| architect review | architect | no test pins that the foreground daemon prints every listening address | debt row |

