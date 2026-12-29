# Spec 3j231: the delivering-shutdown test holds the 400 ms paste gap open

## 0. Status

LOCKED. Scope: `Cargo.toml` (one dev-dependency line),
`tests/daemon_cli/delivering_state.rs`, and one row of `docs/verification-debt.md`. Does not
touch `src/`, `tests/common/`, or `Cargo.lock`. Main checkout, branch `develop`, context
`a2amx-codescene-triage-2026-12-22`. Public seams: the client protocol and `Daemon`.

## 1. Why

`delivering_message_is_marked_daemon_stopped_on_graceful_shutdown` has to get its shutdown
request in during the 400 ms PTY paste gap (`src/session.rs:615`, a Tokio sleep). Under load it
misses and reads `submitted`. Running the daemon in the test's own single-threaded runtime with
Tokio time paused keeps that sleep from ever elapsing until the test says so.

Rejected: a Codex recipient with an unanswered `turn/start` (its 10 s call timeout also records
`submitted`, so the race remains); connecting the admin client earlier (narrows it only); a
configurable paste gap (a product seam); the OMP bridge recipient (shutting down with a bridge
attempt open is a separate suspected defect).

## 2. `Cargo.toml`

Under `[dev-dependencies]` add `tokio = { version = "1.53.1", features = ["test-util"] }`.
Nothing in `[dependencies]` changes.

## 3. `tests/daemon_cli/delivering_state.rs`

The test keeps its name, `FakeClaudeRecipient`, its message, its paste length and its three
assertions (`delivering`; `undeliverable`; detail `daemon_stopped`). It stays on the default
current-thread `#[tokio::test]`.

1. Both daemons are in-process: `common::start_daemon_in(&state, None, Limits::default())`.
   The `home` and `runtime` directories go away.
2. After `FakeClaudeRecipient::setup`, and before the send: `tokio::time::pause()`, then the
   guard: a `std::sync::mpsc::channel::<()>()` and a `spawn_blocking` task that returns
   `receiver.recv_timeout(Duration::from_secs(60))`. Nothing is ever sent. While the task runs,
   Tokio does not auto-advance the paused clock, so no timer fires while the test waits on
   sockets and PTYs.
   The guard is also the watchdog, and its expiry must fail the test: restoring timers alone
   would reopen the race, and would not wake an untimed wait such as `stop_requested`. So run
   the whole guarded sequence (steps 3 and 4 and the send) as one future under
   `tokio::select!` against `&mut` the guard's `JoinHandle`: if the guard completes first,
   panic with a message naming the watchdog. A short comment in the test says why the guard
   exists.
3. `wait_paste` must not rely on `common::eventually`: its timeout is frozen and its yield loop
   keeps the runtime busy, so it would spin forever. It polls the paste file length with
   `tokio::task::yield_now()` and panics after 10 s measured by `std::time::Instant`.
4. After the `delivering` assertion: send `Request::Shutdown { now: true }`, expect
   `Response::Ok`, await `daemon.stop_requested()`, then `daemon.shutdown()` and unwrap it.
5. Drop the sender, and assert that the awaited guard (join error unwrapped) returned
   `Err(RecvTimeoutError::Disconnected)`. Then `tokio::time::resume()`, start the second
   daemon, assert as before. On a panic the dropped sender ends the blocking task.

## 4. `docs/verification-debt.md`

Delete the row for this test (line 134). Keep the bridge-shutdown row.

## 5. Out of scope

Any `src/` change or timeout change; the bridge-shutdown defect; other flaky tests; other tests
in this file. The daemon process's own handling of `Shutdown` stays covered by
`tests/daemon_cli/kill_and_down.rs`.

## 6. Acceptance

- Red proof, before the change, in a scratch copy: a 600 ms delay before the old test's
  shutdown request makes it fail with `submitted`. After the change, a 2 s real delay at the
  same point still passes. Make that delay a `std::thread` that sleeps and then signals a
  `tokio::sync::oneshot`, not `spawn_blocking`, which would itself hold the clock.
- `cargo test --test daemon_cli delivering_message_is_marked_daemon_stopped_on_graceful_shutdown`
  runs one test and passes 20 times in a row, and passes with 4 busy CPU loops per core if the
  developer's limits allow it. Build first (`cargo test --no-run`) so a timeout never counts
  compile time.
- Mutants, in a scratch copy, each run under `timeout 300`:
  - remove the `fail_open(.., "daemon_stopped")` block in `src/daemon/lifecycle.rs`: the test
    fails on an assertion;
  - remove `delivery.abort()` in `stop_deliveries`: the test fails. A hang ended by `timeout`
    or by the test's watchdog counts; report which.
- `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass;
  `git diff --exit-code HEAD -- Cargo.lock` passes.
- CodeScene compare of the staged candidate against `origin/develop` shows no new finding:
  `bash scripts/codescene-count.sh scan --out target/codescene-count/base origin/develop >/dev/null && bash scripts/codescene-count.sh scan --out target/codescene-count/cand --index >/dev/null && bash scripts/codescene-count.sh compare target/codescene-count/base target/codescene-count/cand`
  (needs staged files; the architect runs it and reads the added rows, since the exit status
  alone does not mean zero; `origin/develop` is two commits behind `HEAD`).

BLOCKED if delivery does not reach the paste with time paused, or any other step needs a
`src/` change.

## Claims about existing code

| claim | where | verified |
| --- | --- | --- |
| The paste gap is a Tokio sleep | `src/session.rs:615` | read |
| Cooldown uses `std::time::Instant` (no earlier submit here); Claude readiness is read from the screen | `src/delivery.rs:59,136`; `src/session.rs:449-478`, `src/harness.rs:435-441` | read |
| Kill's HUP fallback is a Tokio timer, frozen under the pause | `src/session/exit.rs:30-38` | read (consultant) |
| The delivery loop has no Tokio timer that must fire before the paste (a new message wakes it) | `src/delivery.rs:398-417`, `src/daemon/admission.rs:148` | read |
| A held `spawn_blocking` task stops auto-advance across a real socket wait (Tokio 1.54.1) | throwaway crate: 400 ms sleep unfinished after 1 s | probed |
| `common::eventually` yields in a loop under a Tokio timeout | `tests/common/mod.rs:403-418` | read |
| `Request::Shutdown` stores `now`, then notifies `stop_requested` | `src/daemon/serve.rs:74-80` | read |
| Shutdown aborts and joins deliveries, stops sessions, then `fail_open` | `src/daemon/lifecycle.rs:160-234` | read |
| `FakeClaudeRecipient` and `wait_paste` have this one user | grep of `tests/daemon_cli/` | read |
| The whole design runs end to end | not built | unverified |

## Review record

Architect: Claude Sonnet 5.6. Consultant: Codex. Developer: Antigravity, Gemini Helium (Medium).
Tester: OMP, opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0. The change is
`engineering` (test only).

| Stage | Found by | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review 1 | Consultant | The architect's first design (a Codex recipient with `turn/start` unanswered) only widened the window: its 10 s call timeout also records `submitted` | Replaced by the consultant's paused-clock design |
| Draft review 2 | Consultant | A guard that only let timers resume after 60 s would silently reopen the race | The guard's expiry fails the test |
| Draft review 2 | Consultant | A 2 s delay made with `spawn_blocking` holds the clock itself and proves nothing; readiness claim cited the wrong lines; the `Cargo.lock` check missed staged changes | All corrected before lock |
| Acceptance | Architect | none in the diff. Mutant "stop sessions before deliveries" survives this test and is killed by `graceful_restart_marks_pending_messages_daemon_stopped` | No action |

Developer and tester: no problems found. Final checks by the architect: 2420 passed, 0 failed,
3 ignored; CodeScene 98 before and after.
