# Spec 3j15: the PTY session spawn and its monitor name their steps

## 0. Status

DRAFT (awaiting consultant pre-lock review). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j15-2026-12-07`. Developer plan file: `target/scratch/3j15/plan.md`.
Developer: senior (process launch, descriptor handling and the teardown kill of a confined child are safety paths: a wrong order leaks a descriptor to the child or leaves a process group running; the pins are the contract).

**Scope (may be edited):** `src/session/spawn.rs` (`monitor_loop`, `Session::spawn`); new test file `tests/session_spawn.rs` (the public `Session::spawn` seam, no daemon).
**Does not touch:** `src/session.rs` (its three findings are later specs), `src/session/exit.rs`, `spawn_on_worker` and the spawn worker, `reader_loop`, `writer_loop`, `mark_inherited_fds_cloexec`, `src/daemon/launch.rs`, `docs/` (no responsibility moves), `CHANGELOG.md`, `Cargo.toml`, `.semgrep/`, `scripts/`, every existing test.
Public test seam: `Session::spawn(id, SessionSpec)`, `Session::exit_code`, dropping a `Session`, the child's own side effects (files it writes, its pid); no private function is tested directly.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/session/spawn.rs` has four: `monitor_loop` (`:119`, Complex Method cc 9, Bumpy Road, Deep Nested Complexity depth 4) and `Session::spawn` (`:222`, Large Method 119 lines). `monitor_loop` mixes four jobs in one loop: poll the child, the three-second grace before a teardown kill, the kill with its "already gone is fine" rule, and the exit bookkeeping after the loop. `spawn` mixes the launch command, the environment, the pty and its three file handles, the shared state literal, the three threads and the `Session` literal.

A senior developer would give the grace timer, the kill, the exit record, the launch command and the initial state a name each. The cs numbers are the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `monitor_loop` polls `pty.next_child_event()` first, then, only when `drop_requested` is set, starts a timer at the first sighting and sends `SIGKILL` to the process group once, when three seconds have elapsed; an `ESRCH` error is ignored and any other is logged at warn. It sleeps 10 ms per pass. After the loop it joins the reader (logs an error on panic), stores the exit code, wakes waiters twice (`notify_waiters`, `notify_one`), sends `None` to the writer and drops the pty last. | `src/session/spawn.rs:119-163` | read |
| `Session::drop` sets `drop_requested` and sends `SIGHUP` to the process group unless `child_done` is set (ignoring `ESRCH`); the monitor's `SIGKILL` after three seconds is the second stage. | `src/session.rs:628-637` | read |
| `exit_code_from_status`: a normal exit gives the exit code, a signal gives `128 + signal`. | `src/session/spawn.rs:165-171` | read |
| `Session::spawn` order: confine plan notice and launch argv, empty-command error, zero-size error, environment (`TERM`, `COLORTERM` forced), pty, three file handles, the reader made blocking, pid, shared state, writer thread, reader thread, monitor thread, the `Session` literal. The two errors are returned before the pty exists. | `src/session/spawn.rs:222-342` | read |
| No test calls `Session::spawn` directly; the daemon suites reach it through `daemon/launch.rs`. The error texts "session command is empty" and "session dimensions must be nonzero" (the latter also at `session.rs:551`) and the exit-code mapping have no direct pin. | grep of `tests/`, `src/` | probed |
| `monitor_loop` and `exit_code_from_status` are private; `Session::spawn` is `pub`, `Session::spawn_confined` is `pub(crate)`. | `src/session/spawn.rs` | read |

The architect re-reads each row against the tree at lock time.

## 3. Target shape

Proposal (the consultant attacks it before the lock):

1. `struct TeardownGrace { since: Option<Instant>, killed: bool }` with `fn new()` and `fn kill_due(&mut self, drop_requested: bool) -> bool`: returns `true` exactly once, at the first call at least three seconds after the first call that saw `drop_requested`; never before; never again. The three-second constant gets a name (`TEARDOWN_GRACE`).
2. `fn kill_group(pid: Pid)`: `kill_process_group(pid, Signal::KILL)`, ignoring `ESRCH`, logging any other error at warn with the existing message.
3. `monitor_loop` becomes: destructure, `let mut grace = TeardownGrace::new();`, the loop (poll event and break, `if grace.kill_due(drop_requested.load(..)) { kill_group(pid) }`, sleep), then `record_exit(&state, status)` (stores the code and wakes waiters twice) and the existing tail (join reader with its error log, stop writer, drop pty). The order of the tail is kept exactly.
4. `fn launch_argv(spec: &SessionSpec) -> anyhow::Result<Vec<String>>` for the confine plan and the empty-command check: the confine notice and `launch_argv` call when a plan exists, otherwise a clone of the original argv; error text unchanged. `Session::spawn` keeps the zero-size check, then the environment step stays inline (it is five lines with the `shortcut:` comment).
5. `fn new_shared(size: Size) -> Arc<Shared>` holds the state literal (it is data and has one caller; it exists so `spawn` reads as steps). If the consultant judges it a single-use wrapper that only clears a finding, it stays inline and the `Session` literal is the accepted remainder.
6. `Session::spawn` keeps: the validations, the pty and its handles, the threads, the `Session` literal. The order of every side effect is unchanged (section 2).

No parameter object beyond `MonitorArgs` (existing) and no trait is added. If after items 1 to 6 `cs check` still flags `spawn` Large Method, the developer reports the number and stops; the architect records the `Session` literal as accepted debt if the remainder is data.

## 4. Pins (written first, shown passing on the unchanged tree)

All in `tests/session_spawn.rs`; the child is `sh -c` writing markers into a temp directory (never the checkout); each pin compares exact values.

1. Exit codes: `exit 0` gives `Some(0)`, `exit 7` gives `Some(7)`, a child that kills itself with `SIGTERM` gives `Some(143)`, with `SIGKILL` gives `Some(137)` (poll `exit_code()` with a bounded wait).
2. The two refused specs: an empty argv gives exactly `session command is empty`; a zero `cols` and a zero `rows` each give exactly `session dimensions must be nonzero`; in all three no child ran (a marker file the command would write is absent).
3. Environment: the child writes `$TERM` and `$COLORTERM` to files: `xterm-256color` and `truecolor`, even when the spec's `env` holds other values for those two keys; another `env` pair arrives unchanged.
4. Working directory: with `cwd: Some(dir)` the child's `pwd -P` equals the directory.
5. Teardown, grace: a child that ignores `SIGHUP` (`trap '' HUP`) and sleeps; after dropping the `Session` it is still alive at about 1.5 seconds and gone by about 5 seconds (bounded polling of the child's pid, written by the child to a file; the three seconds are the contract, the bounds leave room for a loaded machine).
6. Teardown, prompt: a child that exits on `SIGHUP` is gone within 2 seconds of the drop (the `SIGHUP` stage, not the grace).
7. Exit record: after a normal exit, `exit_code()` is set and `notify().notified()` registered before the exit completes returns (waiters woken).

The architect checks each pin's expected literal by hand from the unchanged code before locking.

## 5. Mutation plan (tester)

Scratch snapshot under `target/scratch/3j15-tester/` with `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Mutants: the grace constant 3 s to 1 s and to 10 s; `kill_due` returning `true` every call; `kill_due` never firing; the kill signal `KILL` to `HUP`; the `ESRCH` rule inverted; `exit_code_from_status` `128 +` dropped, `>> 8` dropped, the `& 0x7f` mask changed; the empty-command and zero-size texts altered; `TERM` or `COLORTERM` swapped or dropped; the cwd dropped; the order of the empty-command and zero-size checks swapped; the tail order changed (writer stop before the exit record; pty drop before the reader join); one `notify_*` call dropped; the reader made non-blocking skipped. What the spec does not say: what happens when `drop_requested` is set after the child already exited (the loop breaks first); a session dropped before the first monitor pass. Equivalents are recorded.

## 6. Order of work and acceptance

1. Pins first, run on the unchanged tree and shown passing (with the literal check by hand); then the refactor.
2. `cargo test --test session_spawn`, then the whole `cargo test --no-fail-fast`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite at the same time: a second team shares the machine).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/session/spawn.rs tests/session_spawn.rs`: no warn on the test file; `spawn.rs` loses the four findings or the report says which remain and why.
4. `git status --short` shows only the assigned files; scratch under `target/scratch/3j15*` deleted.

## 7. Out of scope

`session.rs` and `exit.rs` findings, `spawn_on_worker`, the descriptor close-on-exec step, the reader and writer loops, error wording, any change of the teardown timing or signals.
